//! 우체국 종적조회(통합배송조회) OpenAPI 클라이언트
//!
//! 기술문서: 우정사업본부 통합배송조회 (PostTrackInfo / getLongitudinalCombinedList)
//! 요청:  GET {ENDPOINT}?serviceKey=...&rgist=등기번호
//! 응답:  XML (header + trackInfo + detaileTrackList*)

use anyhow::{Context, Result, anyhow, bail};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// 처리상태 문자열을 '상태'와 '상세'로 분리
/// 예) "배달완료 (배달) (수령인:김**님 - 본인)" → ("배달완료", "(배달) (수령인:김**님 - 본인)")
pub fn split_status(s: &str) -> (String, String) {
    // API 응답에 줄바꿈이 섞여 있어 공백 하나로 정리 ("(배달)\n (수령인:…)")
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.as_str();
    match s.find(" (") {
        Some(i) => (s[..i].trim().to_string(), s[i..].trim().to_string()),
        None => (s.to_string(), String::new()),
    }
}

pub const ENDPOINT: &str = "http://openapi.epost.go.kr/trace/retrieveLongitudinalCombinedService/retrieveLongitudinalCombinedService/getLongitudinalCombinedList";

/// 배송 상세 이력 1건 (detaileTrackList)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackEvent {
    pub sort_no: u32,
    pub date: String,
    pub time: String,
    pub status: String,
    pub location: String,
    pub remark: String,
}

/// 조회 결과 (trackInfo)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackInfo {
    pub regi_no: String,
    pub sender_name: String,
    pub sender_date: String,
    pub receive_name: String,
    pub receive_date: String,
    /// 배달 상태 (예: 배달완료, 미배달)
    pub track_state: String,
    /// 우편물 종류 (EMS 등)
    pub express_type: String,
    pub events: Vec<TrackEvent>,
}

impl TrackInfo {
    /// 가장 마지막 처리 단계
    pub fn last_event(&self) -> Option<&TrackEvent> {
        self.events.iter().max_by_key(|e| e.sort_no)
    }
}

pub struct Client {
    agent: ureq::Agent,
    encoded_key: String,
}

impl Client {
    /// 서비스키는 공공데이터포털의 Encoding 키(%포함) / Decoding 키 둘 다 허용.
    pub fn new(service_key: &str) -> Self {
        let key = service_key.trim();
        let encoded_key = if key.contains('%') {
            key.to_string()
        } else {
            utf8_percent_encode(key, NON_ALPHANUMERIC).to_string()
        };
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build();
        Self { agent, encoded_key }
    }

    /// 등기번호 1건 조회 (네트워크 오류 시 최대 3회 시도)
    pub fn track(&self, regi_no: &str) -> Result<TrackInfo> {
        let url = format!(
            "{ENDPOINT}?serviceKey={}&rgist={}",
            self.encoded_key,
            utf8_percent_encode(regi_no.trim(), NON_ALPHANUMERIC)
        );
        let mut last_err = None;
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(700 * attempt));
            }
            match self.agent.get(&url).call() {
                Ok(resp) => {
                    let body = resp.into_string().context("응답 본문 읽기 실패")?;
                    return parse_response(&body);
                }
                Err(ureq::Error::Status(code, resp)) => {
                    let body = resp.into_string().unwrap_or_default();
                    // 게이트웨이 오류(XML)일 경우 의미 있는 메시지로 변환
                    if let Err(e) = parse_response(&body) {
                        last_err = Some(anyhow!("HTTP {code}: {e}"));
                    } else {
                        last_err = Some(anyhow!("HTTP {code}"));
                    }
                    if code < 500 {
                        break;
                    }
                }
                Err(e) => last_err = Some(anyhow!("네트워크 오류: {e}")),
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow!("알 수 없는 오류")))
    }
}

fn child_text(node: Node, names: &[&str]) -> String {
    node.children()
        .find(|c| c.is_element() && names.iter().any(|n| c.tag_name().name().eq_ignore_ascii_case(n)))
        .and_then(|c| c.text())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn find<'a, 'i>(doc: &'a Document<'i>, name: &str) -> Option<Node<'a, 'i>> {
    doc.descendants()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(name))
}

/// 게이트웨이 에러 코드 설명 (기술문서 2장)
pub fn error_code_desc(code: &str) -> &'static str {
    match code {
        "1" => "어플리케이션 에러",
        "10" => "잘못된 요청 파라메터 에러",
        "12" => "해당 오픈API서비스가 없거나 폐기됨",
        "20" => "서비스 접근거부 (활용신청 승인 여부 확인)",
        "22" => "서비스 요청제한횟수 초과",
        "30" => "등록되지 않은 서비스키",
        "31" => "기한만료된 서비스키",
        "32" => "등록되지 않은 IP",
        _ => "기타에러",
    }
}

pub fn parse_response(xml: &str) -> Result<TrackInfo> {
    let xml = xml.trim_start_matches('\u{feff}').trim();
    if xml.is_empty() {
        bail!("빈 응답");
    }
    let doc = Document::parse(xml).with_context(|| {
        let preview: String = xml.chars().take(200).collect();
        format!("XML 파싱 실패: {preview}")
    })?;

    // 1) 공공데이터포털 게이트웨이 오류 (OpenAPI_ServiceResponse / cmmMsgHeader)
    if let Some(h) = find(&doc, "cmmMsgHeader") {
        let code = child_text(h, &["returnReasonCode"]);
        let auth = child_text(h, &["returnAuthMsg"]);
        let msg = child_text(h, &["errMsg"]);
        bail!("[{code}] {auth} - {} ({msg})", error_code_desc(&code));
    }

    // 2) 서비스 헤더
    if let Some(h) = find(&doc, "header") {
        let ok = child_text(h, &["successYN"]);
        if ok.eq_ignore_ascii_case("N") {
            let msg = child_text(h, &["errorMessage"]);
            bail!("{}", if msg.is_empty() { "조회 실패".into() } else { msg });
        }
    }

    let info = find(&doc, "trackInfo").ok_or_else(|| anyhow!("조회 결과가 없습니다"))?;
    let mut t = TrackInfo {
        regi_no: child_text(info, &["regiNo"]),
        sender_name: child_text(info, &["senderName"]),
        sender_date: child_text(info, &["senderData", "senderDate"]),
        receive_name: child_text(info, &["receiveName"]),
        receive_date: child_text(info, &["receiveDate"]),
        track_state: child_text(info, &["trackState"]),
        express_type: child_text(info, &["expressType"]),
        events: Vec::new(),
    };
    // 문서 상 태그명 오타(detaileTrackList, statue, locaiont)를 그대로 따르되 정상 철자도 허용
    for (i, d) in info
        .children()
        .filter(|c| {
            c.is_element()
                && matches!(c.tag_name().name(), "detaileTrackList" | "detailTrackList")
        })
        .enumerate()
    {
        t.events.push(TrackEvent {
            sort_no: child_text(d, &["sortNo"]).parse().unwrap_or(i as u32),
            date: child_text(d, &["date"]),
            time: child_text(d, &["time"]),
            status: child_text(d, &["statue", "status"]),
            location: child_text(d, &["locaiont", "location"]),
            remark: child_text(d, &["remark"]),
        });
    }
    t.events.sort_by_key(|e| e.sort_no);
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<response>
<header><requestRegiNo>EM430859672KR</requestRegiNo><responseTime>2019-03-06 09:09:08</responseTime><successYN>Y</successYN><errorMessage/></header>
<trackInfo>
<regiNo>EM430859672KR</regiNo><senderName>J*** ***** **o</senderName><senderData>2019-01-24</senderData>
<receiveName>R****** ****g</receiveName><receiveDate>2019-01-28</receiveDate><trackState>배달완료</trackState><expressType>EMS</expressType>
<detaileTrackList><sortNo>1</sortNo><date>2019-01-24</date><time>18:13</time><statue>발송</statue><locaiont>동해우체국</locaiont><remark/></detaileTrackList>
<detaileTrackList><sortNo>0</sortNo><date>2019-01-24</date><time>11:40</time><statue>접수</statue><locaiont>동해우체국</locaiont><remark>비고</remark></detaileTrackList>
<detaileTrackList><sortNo>15</sortNo><date>2019-01-28</date><time>14:50</time><statue>배달완료</statue><locaiont>77055</locaiont><remark/></detaileTrackList>
</trackInfo></response>"#;

    #[test]
    fn parses_sample() {
        let t = parse_response(SAMPLE).unwrap();
        assert_eq!(t.regi_no, "EM430859672KR");
        assert_eq!(t.track_state, "배달완료");
        assert_eq!(t.sender_date, "2019-01-24");
        assert_eq!(t.events.len(), 3);
        assert_eq!(t.events[0].status, "접수");
        assert_eq!(t.events[0].remark, "비고");
        assert_eq!(t.last_event().unwrap().location, "77055");
    }

    #[test]
    fn gateway_error() {
        let x = r#"<OpenAPI_ServiceResponse><cmmMsgHeader><errMsg>SERVICE ERROR</errMsg><returnAuthMsg>SERVICE_KEY_IS_NOT_REGISTERED_ERROR</returnAuthMsg><returnReasonCode>30</returnReasonCode></cmmMsgHeader></OpenAPI_ServiceResponse>"#;
        let e = parse_response(x).unwrap_err().to_string();
        assert!(e.contains("등록되지 않은 서비스키"), "{e}");
    }

    #[test]
    fn service_error() {
        let x = r#"<response><header><successYN>N</successYN><errorMessage>조회 결과가 없습니다.</errorMessage></header></response>"#;
        assert!(parse_response(x).unwrap_err().to_string().contains("조회 결과가 없습니다"));
    }

    #[test]
    fn split() {
        assert_eq!(
            split_status("배달완료 (배달) (수령인:김**님 - 본인)"),
            ("배달완료".into(), "(배달) (수령인:김**님 - 본인)".into())
        );
        assert_eq!(
            split_status("배달완료 (배달)\n (수령인:김**님 - 본인)"),
            ("배달완료".into(), "(배달) (수령인:김**님 - 본인)".into())
        );
        assert_eq!(split_status("배달준비"), ("배달준비".into(), "".into()));
        assert_eq!(
            split_status("미배달 익일(영업일 기준)배달 예정"),
            ("미배달 익일(영업일 기준)배달 예정".into(), "".into())
        );
    }

    #[test]
    fn key_encoding() {
        assert_eq!(Client::new("a+b/c=").encoded_key, "a%2Bb%2Fc%3D");
        assert_eq!(Client::new("a%2Bb").encoded_key, "a%2Bb");
    }
}
