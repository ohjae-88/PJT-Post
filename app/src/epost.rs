//! 우체국(우정사업본부) 공공데이터 배송조회 API.
//!
//! 1순위: 우체국 통합배송조회(PostTrackInfo) — 기술문서 "기술문서양식_우정사업본부_통합배송조회_20190311"
//!   http://openapi.epost.go.kr/trace/retrieveLongitudinalCombinedService/retrieveLongitudinalCombinedService/getLongitudinalCombinedList
//!   인자: serviceKey, rgist(등기번호)
//!   응답: <response><header>requestRegiNo·responseTime·successYN·errorMessage</header>
//!         <trackInfo>regiNo·senderName·senderData(보낸 날)·receiveName·receiveDate·trackState·expressType
//!           <detaileTrackList>sortNo·date·time·statue(처리상태)·locaiont(처리장소, 명세 표기는 location)·remark</detaileTrackList>…
//! 2순위: 국내우편물 종적조회(getLongitudinalDomesticList). 공공데이터포털 키는 서비스마다 따로라,
//!   한쪽에서 "등록되지 않은 서비스키"가 나오면 다른 쪽에 한 번 더 물어본다. 맞은 쪽을 기억해 다음부터 그쪽을 먼저 쓴다.
//! 칸 이름이 조금 달라도 읽히게, 이름 목록 중 처음 맞는 것을 쓴다.

use serde::{Deserialize, Serialize};
use std::time::Duration;

const URLS: [&str; 2] = [
    "http://openapi.epost.go.kr/trace/retrieveLongitudinalCombinedService/retrieveLongitudinalCombinedService/getLongitudinalCombinedList",
    "http://openapi.epost.go.kr/trace/retrieveLongitudinalService/retrieveLongitudinalService/getLongitudinalDomesticList",
];

/// 지난번에 키가 맞았던 서비스(URLS 번호)
static PREFERRED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn is_key_error(msg: &str) -> bool {
    let u = msg.to_uppercase();
    msg.contains("서비스키") || u.contains("SERVICE_KEY") || u.contains("SERVICE KEY") || u.contains("SERVICE_ACCESS_DENIED") || msg.contains("접근거부")
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub date: String,
    pub time: String,
    pub location: String,
    pub status: String,
    pub detail: String,
}

/// 진행 단계: 화면 배지·엑셀 결과에 쓴다.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    /// 배달 완료(수령)
    Delivered,
    /// 접수·이동·배달 준비 중
    #[default]
    Moving,
    /// 반송·미배달 등 사람이 확인할 것
    Problem,
    /// 조회 실패(키 오류, 번호 없음, 연결 실패)
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    pub rgist: String,
    pub ok: bool,
    pub error: String,
    pub stage: Stage,
    /// 배달 상태(예: 배달완료, 배달준비)
    pub status: String,
    /// 배달완료일 때 어떻게 전했는지: "배달"(사람에게) 또는 "수취인투함"(선택등기, 우편함). 그 밖에는 빈칸.
    pub delivered_how: String,
    pub delivered_date: String,
    /// 보낸 날(통합배송조회 senderData). 접수일로 쓴다.
    pub sent_date: String,
    pub kind: String,
    pub sender: String,
    pub receiver: String,
    pub events: Vec<Event>,
    /// 조회한 시각(이 PC 기준, YYYY-MM-DD HH:MM)
    pub checked_at: String,
}

impl Track {
    pub fn last(&self) -> Option<&Event> {
        self.events.last()
    }
    fn failed(rgist: &str, msg: impl Into<String>) -> Self {
        Track {
            rgist: rgist.to_string(),
            ok: false,
            error: msg.into(),
            stage: Stage::Error,
            checked_at: now(),
            ..Default::default()
        }
    }
    /// 화면·엑셀에 쓰는 상태 이름. 배달완료는 (배달완료-배달)/(배달완료-수취인투함)으로 나눈다.
    pub fn stage_label(&self) -> &'static str {
        match self.stage {
            Stage::Delivered if self.delivered_how == "수취인투함" => "배달완료-수취인투함",
            Stage::Delivered => "배달완료-배달",
            Stage::Moving => "배송중",
            Stage::Problem => "미배달·반송",
            Stage::Error => "조회 실패",
        }
    }
}

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// 글에서 등기번호(숫자 13자리)를 뽑는다. 하이픈·공백은 무시하고, 같은 번호는 한 번만.
pub fn extract_numbers(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.split(|c: char| c == '\n' || c == ',' || c == ';' || c == '\t') {
        let digits: String = line.chars().filter(|c| c.is_ascii_digit()).collect();
        // 한 줄에 여러 번호가 붙어 있으면 13자리씩 자른다
        if digits.len() >= 13 && digits.len() % 13 == 0 {
            for i in (0..digits.len()).step_by(13) {
                let n = digits[i..i + 13].to_string();
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    }
    out
}

/// 엑셀에서 복사한 줄(예: "1  9876543210000  홍길동")에서 등기번호와 이름을 함께 뽑는다.
/// 번호가 아닌 글자 덩어리를 이름으로 본다(순번 같은 짧은 숫자는 버림). 같은 번호는 한 번만.
pub fn extract_pairs(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let tokens: Vec<&str> = line.split(|c: char| c == '\t' || c == ',' || c == ';' || c == '|').map(str::trim).filter(|t| !t.is_empty()).collect();
        let mut no = None;
        let mut names = Vec::new();
        for t in &tokens {
            if no.is_none() {
                if let Some(n) = normalize(t) {
                    no = Some(n);
                    continue;
                }
            }
            // 중량(202g)·요금 같은 "숫자+단위"는 이름이 아니다
            let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
            let unit_like = digits > 0 && t.trim_end_matches(|c: char| c.is_alphabetic()).chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',');
            if !unit_like && t.chars().any(|c| c.is_alphabetic()) {
                names.push(*t);
            }
        }
        match no {
            Some(n) => {
                if !out.iter().any(|(o, _)| o == &n) {
                    out.push((n, names.first().map(|s| s.to_string()).unwrap_or_default()));
                }
            }
            None => {
                // 한 줄에 번호만 여러 개(공백으로 구분) 있는 경우
                for n in extract_numbers(line).into_iter().chain(line.split_whitespace().filter_map(normalize)) {
                    if !out.iter().any(|(o, _)| o == &n) {
                        out.push((n, String::new()));
                    }
                }
            }
        }
    }
    out
}

/// 처음 접수된 날(처리 단계에 '접수'가 있으면 그날, 없으면 첫 단계의 날)
pub fn accept_date(t: &Track) -> String {
    if !t.sent_date.is_empty() {
        return t.sent_date.clone();
    }
    t.events
        .iter()
        .find(|e| e.status.contains("접수"))
        .or(t.events.first())
        .map(|e| e.date.clone())
        .unwrap_or_default()
}

pub fn normalize(s: &str) -> Option<String> {
    let d: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    (d.len() == 13).then_some(d)
}

/// 키 그대로(인코딩 키, %가 들어 있음) 또는 디코딩 키 모두 받는다.
fn encode_key(key: &str) -> String {
    let key = key.trim();
    if key.contains('%') {
        return key.to_string();
    }
    let mut s = String::new();
    for b in key.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => s.push(b as char),
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .expect("http client")
}

pub async fn track(http: &reqwest::Client, key: &str, rgist: &str) -> Track {
    let Some(no) = normalize(rgist) else {
        return Track::failed(rgist, "등기번호는 숫자 13자리입니다");
    };
    if key.trim().is_empty() {
        return Track::failed(&no, "서비스키가 없습니다. 오른쪽 위 열쇠 단추에서 먼저 넣어 주세요");
    }
    use std::sync::atomic::Ordering;
    let first = PREFERRED.load(Ordering::Relaxed);
    let mut key_err = None;
    for idx in [first, 1 - first] {
        let t = track_at(http, URLS[idx], key, &no).await;
        if !t.ok && is_key_error(&t.error) {
            key_err.get_or_insert(t);
            continue;
        }
        if idx != first {
            PREFERRED.store(idx, Ordering::Relaxed);
        }
        return t;
    }
    let mut t = key_err.unwrap_or_else(|| Track::failed(&no, "조회 실패"));
    t.error = format!(
        "{} — 공공데이터포털에서 '우정사업본부_우체국 통합배송조회' 활용 승인을 받은 키인지 확인하세요(승인 직후에는 1~2시간 뒤부터 됩니다)",
        t.error
    );
    t
}

async fn track_at(http: &reqwest::Client, base: &str, key: &str, no: &str) -> Track {
    let url = format!("{base}?serviceKey={}&rgist={no}", encode_key(key));
    let mut last_err = String::new();
    // 잠깐 끊긴 경우를 위해 두 번까지 다시 해 본다
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(600 * attempt)).await;
        }
        match http.get(&url).send().await {
            Ok(resp) => match resp.text().await {
                Ok(body) => return parse(no, &body),
                Err(e) => last_err = format!("응답을 읽지 못했습니다: {e}"),
            },
            Err(e) => last_err = format!("우체국 서버에 연결하지 못했습니다: {e}"),
        }
    }
    Track::failed(no, last_err)
}

fn text_of(node: roxmltree::Node, names: &[&str]) -> String {
    for n in names {
        if let Some(c) = node.children().find(|c| c.is_element() && c.tag_name().name() == *n) {
            // 응답 글 안의 줄바꿈·겹친 빈칸은 한 칸으로(예: "배달완료 (배달)\n (수령인:김**님 - 본인)")
            let t = c.text().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
            if !t.is_empty() {
                return t;
            }
        }
    }
    String::new()
}

pub fn parse(rgist: &str, body: &str) -> Track {
    let doc = match roxmltree::Document::parse(body.trim_start_matches('\u{feff}')) {
        Ok(d) => d,
        Err(_) => {
            let short: String = body.chars().take(120).collect();
            return Track::failed(rgist, format!("알 수 없는 응답입니다: {short}"));
        }
    };
    let root = doc.root_element();
    // 머리(cmmMsgHeader 또는 header)
    let header = root
        .descendants()
        .find(|n| n.is_element() && matches!(n.tag_name().name(), "cmmMsgHeader" | "header"));
    if let Some(h) = header {
        let yn = text_of(h, &["successYN"]);
        let code = text_of(h, &["returnCode", "resultCode"]);
        let msg = text_of(h, &["errMsg", "errorMessage", "resultMsg", "returnAuthMsg"]);
        let ok = yn.eq_ignore_ascii_case("Y") || (yn.is_empty() && (code == "00" || code == "0"));
        if !ok {
            let m = if msg.is_empty() { format!("조회 실패(코드 {code})") } else { msg };
            return Track::failed(rgist, m);
        }
    }

    // 요약 칸은 뿌리 바로 아래(또는 body/item 아래)에 있다
    let summary = root
        .descendants()
        .find(|n| n.is_element() && n.children().any(|c| c.is_element() && matches!(c.tag_name().name(), "trackState" | "senderName" | "receiveName" | "regiNo" | "dlvySttus" | "applcntNm" | "addrseNm")))
        .unwrap_or(root);

    let has = |n: &roxmltree::Node, name: &str| n.children().any(|c| c.is_element() && c.tag_name().name() == name);
    let mut rows: Vec<(Option<i64>, Event)> = root
        .descendants()
        .filter(|n| n.is_element() && (has(n, "dlvyDate") || (has(n, "date") && (has(n, "statue") || has(n, "Statue") || has(n, "status")))))
        .map(|n| {
            let sort = text_of(n, &["sortNo"]).parse::<i64>().ok();
            let ev = Event {
                date: text_of(n, &["dlvyDate", "date"]),
                time: text_of(n, &["dlvyTime", "time"]),
                location: text_of(n, &["nowLc", "dlvyPlace", "locaiont", "location"]),
                status: text_of(n, &["processSttus", "trtmntSttus", "statue", "Statue", "status"]),
                detail: text_of(n, &["detailDc", "detailDesc", "remark"]),
            };
            (sort, ev)
        })
        .collect();
    // 오래된 것 → 최근 것 순서. sortNo가 모두 있으면 그것을 따른다(국제우편은 현지 시각이라 시각 순서가 어긋날 수 있음)
    if rows.iter().all(|(s, _)| s.is_some()) {
        rows.sort_by_key(|(s, _)| s.unwrap_or(0));
    } else {
        rows.sort_by(|a, b| (a.1.date.as_str(), a.1.time.as_str()).cmp(&(b.1.date.as_str(), b.1.time.as_str())));
    }
    let events: Vec<Event> = rows.into_iter().map(|(_, e)| e).collect();

    let status = text_of(summary, &["trackState", "dlvySttus", "trtmntSttus"]);
    let mut t = Track {
        rgist: {
            let r = text_of(summary, &["regiNo", "rgist"]);
            if r.is_empty() { rgist.to_string() } else { r }
        },
        ok: true,
        error: String::new(),
        stage: Stage::Moving,
        status: status.clone(),
        delivered_how: String::new(),
        delivered_date: text_of(summary, &["receiveDate", "dlvyDe", "dlvyDate"]),
        sent_date: text_of(summary, &["senderData", "senderDate"]),
        kind: text_of(summary, &["expressType", "pstmtrKnd", "mailKndNm", "trtmntSe"]),
        sender: text_of(summary, &["senderName", "applcntNm", "sndrNm"]),
        receiver: text_of(summary, &["receiveName", "addrseNm", "rcvrNm"]),
        events,
        checked_at: now(),
    };
    if t.events.is_empty() && t.status.is_empty() {
        return Track::failed(rgist, "조회 결과가 없습니다(번호를 확인하거나 접수 직후라면 잠시 뒤 다시 조회)");
    }
    let last = t.last().map(|e| e.status.clone()).unwrap_or_default();
    let last_detail = t.last().map(|e| e.detail.clone()).unwrap_or_default();
    let (stage, how) = classify(&status, &last, &last_detail);
    t.stage = stage;
    t.delivered_how = how.to_string();
    if t.status.is_empty() {
        t.status = last;
    }
    t
}

/// 진행 단계를 가른다.
/// "수취인투함"(선택등기를 우편함에 넣음)은 배달이 끝난 것이다. 처리현황이나 상세 설명, 배달 상태 어디에 나와도 완료로 본다.
fn classify(status: &str, last: &str, last_detail: &str) -> (Stage, &'static str) {
    let all = format!("{status} {last} {last_detail}");
    if all.contains("투함") {
        return (Stage::Delivered, "수취인투함");
    }
    // "미배달 익일(영업일 기준)배달 예정"은 다시 배달하러 가는 중이라 배송중으로 본다
    if ["배달 예정", "배달예정", "익일"].iter().any(|k| last.contains(k)) {
        return (Stage::Moving, "");
    }
    let s = format!("{status} {last}");
    if ["반송", "미배달", "폐기", "주소불명", "수취인불명", "이사불명", "수취거절"].iter().any(|k| s.contains(k)) {
        (Stage::Problem, "")
    } else if ["배달완료", "수령", "교부"].iter().any(|k| s.contains(k)) {
        (Stage::Delivered, "배달")
    } else {
        (Stage::Moving, "")
    }
}

/// 여러 건을 한 번에(동시에 4건씩) 조회한다. 결과는 넣은 순서 그대로. progress(끝난 수, 전체 수).
pub async fn track_many<F>(key: &str, list: &[String], progress: F) -> Vec<Track>
where
    F: Fn(usize, usize) + Send + Sync + 'static,
{
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let http = client();
    let sem = Arc::new(tokio::sync::Semaphore::new(4));
    let done = Arc::new(AtomicUsize::new(0));
    let progress = Arc::new(progress);
    let total = list.len();
    let mut set = tokio::task::JoinSet::new();
    for (i, no) in list.iter().enumerate() {
        let (http, sem, done, progress) = (http.clone(), sem.clone(), done.clone(), progress.clone());
        let (key, no) = (key.to_string(), no.clone());
        set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let t = track(&http, &key, &no).await;
            let n = done.fetch_add(1, Ordering::SeqCst) + 1;
            progress(n, total);
            (i, t)
        });
    }
    let mut out: Vec<Option<Track>> = vec![None; total];
    while let Some(r) = set.join_next().await {
        if let Ok((i, t)) = r {
            out[i] = Some(t);
        }
    }
    out.into_iter()
        .zip(list)
        .map(|(t, no)| t.unwrap_or_else(|| Track::failed(no, "조회 중 오류가 났습니다")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<LongitudinalDomesticListResponse><cmmMsgHeader><successYN>Y</successYN><returnCode>00</returnCode><errMsg></errMsg></cmmMsgHeader>
<addrseNm>홍*동</addrseNm><applcntNm>테스트상사</applcntNm><dlvyDe>2026.11.28</dlvyDe><dlvySttus>배달완료</dlvySttus><pstmtrKnd>등기통상</pstmtrKnd><rgist>1234567890123</rgist>
<longitudinalDomesticList><detailDc></detailDc><dlvyDate>2026.11.28</dlvyDate><dlvyTime>11:20</dlvyTime><nowLc>강남우체국</nowLc><processSttus>배달완료</processSttus></longitudinalDomesticList>
<longitudinalDomesticList><dlvyDate>2026.11.27</dlvyDate><dlvyTime>14:05</dlvyTime><nowLc>서울중앙우체국</nowLc><processSttus>접수</processSttus></longitudinalDomesticList>
</LongitudinalDomesticListResponse>"#;

    /// 기술문서(통합배송조회 20190311)의 응답 예제 모양
    const COMBINED: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<response><header><requestRegiNo>9876543210000</requestRegiNo><responseTime>2026-12-01 09:09:08</responseTime><successYN>Y</successYN><errorMessage /></header>
<trackInfo><regiNo>9876543210000</regiNo><senderName>테**상사</senderName><senderData>2026-11-27</senderData><receiveName>홍*동</receiveName><receiveDate>2026-11-29</receiveDate><trackState>배달완료</trackState><expressType>선택등기</expressType>
<detaileTrackList><sortNo>0</sortNo><date>2026-11-27</date><time>14:05</time><statue>접수</statue><locaiont>강남우체국</locaiont><remark /></detaileTrackList>
<detaileTrackList><sortNo>1</sortNo><date>2026-11-28</date><time>06:10</time><statue>발송</statue><locaiont>서울우편집중국</locaiont><remark /></detaileTrackList>
<detaileTrackList><sortNo>2</sortNo><date>2026-11-29</date><time>11:20</time><statue>배달완료</statue><locaiont>서초우체국</locaiont><remark>수취인투함</remark></detaileTrackList>
</trackInfo></response>"#;

    #[test]
    fn parses_combined() {
        let t = parse("9876543210000", COMBINED);
        assert!(t.ok, "{}", t.error);
        assert_eq!(t.events.len(), 3);
        assert_eq!(t.events[0].status, "접수");
        assert_eq!(t.last().unwrap().location, "서초우체국");
        assert_eq!(t.sender, "테**상사");
        assert_eq!(t.receiver, "홍*동");
        assert_eq!(t.sent_date, "2026-11-27");
        assert_eq!(accept_date(&t), "2026-11-27");
        assert_eq!(t.stage_label(), "배달완료-수취인투함");
        let t = parse("9876543210001", &COMBINED.replace("<remark>수취인투함</remark>", "<remark />"));
        assert_eq!(t.stage_label(), "배달완료-배달");
    }

    #[test]
    fn combined_errors() {
        let body = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?><response><header><responseTime>2026-12-01 21:30:42</responseTime><successYN>N</successYN><errorMessage>등록되지 않은 서비스키</errorMessage></header></response>"#;
        let t = parse("9876543210000", body);
        assert!(!t.ok);
        assert!(is_key_error(&t.error));
        let body = body.replace("등록되지 않은 서비스키", "조회 결과가 없습니다.");
        let t = parse("9876543210000", &body);
        assert!(!t.ok && !is_key_error(&t.error));
    }

    #[test]
    fn parses_sample() {
        let t = parse("1234567890123", SAMPLE);
        assert!(t.ok, "{}", t.error);
        assert_eq!(t.stage, Stage::Delivered);
        assert_eq!(t.events.len(), 2);
        assert_eq!(t.events[0].status, "접수");
        assert_eq!(t.last().unwrap().location, "강남우체국");
        assert_eq!(t.sender, "테스트상사");
    }

    #[test]
    fn mailbox_drop_is_done() {
        // 선택등기: 처리현황에 "수취인투함"만 나오는 경우
        let body = SAMPLE.replace("<dlvySttus>배달완료</dlvySttus>", "<dlvySttus>배달준비</dlvySttus>")
            .replace("<processSttus>배달완료</processSttus>", "<processSttus>수취인투함</processSttus>");
        let t = parse("1234567890123", &body);
        assert_eq!(t.stage, Stage::Delivered);
        assert_eq!(t.stage_label(), "배달완료-수취인투함");
        // 배달완료(수취인투함)처럼 괄호로 붙은 경우
        let body = SAMPLE.replace("<dlvySttus>배달완료</dlvySttus>", "<dlvySttus>배달완료(수취인투함)</dlvySttus>");
        assert_eq!(parse("1234567890123", &body).stage_label(), "배달완료-수취인투함");
        // 사람에게 전한 경우
        assert_eq!(parse("1234567890123", SAMPLE).stage_label(), "배달완료-배달");
    }

    #[test]
    fn parses_error() {
        let body = r#"<?xml version="1.0"?><LongitudinalDomesticListResponse><cmmMsgHeader><successYN>N</successYN><returnCode>30</returnCode><errMsg>등록되지 않은 서비스키</errMsg></cmmMsgHeader></LongitudinalDomesticListResponse>"#;
        let t = parse("1234567890123", body);
        assert!(!t.ok);
        assert_eq!(t.error, "등록되지 않은 서비스키");
    }

    #[test]
    fn extracts() {
        let v = extract_numbers("1234-5678-90123\n 9876543210987, 1234567890123\nabc");
        assert_eq!(v, vec!["1234567890123", "9876543210987"]);
    }

    #[test]
    fn pairs_from_excel_copy() {
        let v = extract_pairs("1	9876543210000	3470	202g		12345	홍길동
2	9876543210001	3470	202g		12346	김철수
9876543210002
9876543210003 9876543210004");
        assert_eq!(v.len(), 5);
        assert_eq!(v[0], ("9876543210000".to_string(), "홍길동".to_string()));
        assert_eq!(v[1].1, "김철수");
        assert_eq!(v[2].1, "");
        assert_eq!(v[4].0, "9876543210004");
    }

    #[test]
    fn key_encoding() {
        assert_eq!(encode_key("ab+c/="), "ab%2Bc%2F%3D");
        assert_eq!(encode_key("ab%2Bc"), "ab%2Bc");
    }
}
