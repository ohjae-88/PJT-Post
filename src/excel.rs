//! 엑셀 입출력
//! - 등록 양식 2가지: ① 우체국 등기우편 발송내역  ② 프로그램 기본 양식
//! - 조회 결과 내보내기

use crate::api::{TrackInfo, split_status};
use anyhow::{Context, Result, anyhow, bail};
use calamine::{Data, Reader, open_workbook_auto};
use rust_xlsxwriter::{Color, Format, FormatBorder, Workbook};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 등기 목록 1행
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Item {
    pub seq: String,
    pub regi_no: String,
    pub receiver: String,
    pub zip: String,
    pub note: String,
}

/// 등록 양식 종류
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceFormat {
    /// 우체국(epost) 등기우편 발송내역
    Epost,
    /// 프로그램 기본 양식
    Basic,
}

impl SourceFormat {
    pub fn label(self) -> &'static str {
        match self {
            SourceFormat::Epost => "우체국 발송내역",
            SourceFormat::Basic => "기본 양식",
        }
    }
}

/// 기본 양식 헤더 (첫 행)
pub const TEMPLATE_HEADERS: [&str; 5] = ["연번", "등기번호", "수취인", "우편번호", "비고"];

fn cell_str(c: &Data) -> String {
    match c {
        Data::Float(f) if f.fract() == 0.0 => format!("{}", *f as i64),
        Data::Int(i) => i.to_string(),
        Data::Empty => String::new(),
        other => other.to_string().trim().to_string(),
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 엑셀을 읽어 양식을 판별하고 등기 목록을 반환한다.
/// 두 양식 모두 '등기번호' 헤더 행을 기준으로 아래 행을 읽는다.
pub fn read_items(path: &Path) -> Result<(SourceFormat, Vec<Item>)> {
    let mut wb = open_workbook_auto(path).with_context(|| format!("엑셀 열기 실패: {}", path.display()))?;
    let sheet = wb.sheet_names().first().cloned().ok_or_else(|| anyhow!("시트가 없습니다"))?;
    let range = wb.worksheet_range(&sheet)?;

    let rows: Vec<Vec<String>> = range.rows().map(|r| r.iter().map(cell_str).collect()).collect();
    let (hdr_idx, hdr) = rows
        .iter()
        .enumerate()
        .take(30)
        .find(|(_, r)| r.iter().any(|c| norm(c) == "등기번호"))
        .ok_or_else(|| {
            anyhow!("지원하지 않는 양식입니다. '등기번호' 열이 있는 우체국 발송내역 또는 기본 양식을 사용하세요.")
        })?;
    let hdr: Vec<String> = hdr.iter().map(|c| norm(c)).collect();
    let col = |name: &str| hdr.iter().position(|c| c == name);

    // 양식 판별: 우체국 발송내역은 상단 제목(우체국/epost)과 요금·중량 열이 있다
    let above = rows[..hdr_idx].iter().flatten().any(|c| c.contains("우체국") || c.contains("epost"));
    let format = if above || (col("요금").is_some() && col("중량").is_some()) {
        SourceFormat::Epost
    } else {
        SourceFormat::Basic
    };

    let c_regi = col("등기번호").unwrap();
    let (c_seq, c_recv, c_zip, c_note) = (col("연번"), col("수취인"), col("우편번호"), col("비고"));
    let get = |r: &Vec<String>, c: Option<usize>| c.and_then(|i| r.get(i)).cloned().unwrap_or_default();

    let mut items = Vec::new();
    for r in &rows[hdr_idx + 1..] {
        let Some(raw) = r.get(c_regi) else { continue };
        let regi: String = raw.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
        // 등기번호: 숫자 13자리 또는 국제우편(EM123456789KR 등)
        if regi.len() != 13 || !regi.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let mut seq = get(r, c_seq);
        if seq.is_empty() {
            seq = (items.len() + 1).to_string();
        }
        items.push(Item {
            seq,
            regi_no: regi.to_uppercase(),
            receiver: get(r, c_recv),
            zip: get(r, c_zip),
            note: get(r, c_note),
        });
    }
    if items.is_empty() {
        bail!("유효한 등기번호(13자리)가 없습니다");
    }
    Ok((format, items))
}

/// 기본 양식(빈 템플릿) 생성
pub fn write_template(path: &Path) -> Result<()> {
    let mut wb = Workbook::new();
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xD9E1F2))
        .set_border(FormatBorder::Thin);
    let text = Format::new().set_num_format("@");

    let ws = wb.add_worksheet().set_name("등기목록")?;
    for (i, h) in TEMPLATE_HEADERS.iter().enumerate() {
        ws.write_string_with_format(0, i as u16, *h, &head)?;
        // 등기번호가 숫자(지수표기)로 바뀌지 않도록 텍스트 서식
        ws.set_column_format(i as u16, &text)?;
    }
    ws.set_column_width(0, 6)?;
    ws.set_column_width(1, 18)?;
    ws.set_column_width(2, 12)?;
    ws.set_column_width(3, 10)?;
    ws.set_column_width(4, 30)?;
    ws.set_freeze_panes(1, 0)?;

    let ws = wb.add_worksheet().set_name("작성방법")?;
    let lines = [
        "■ 기본 양식 작성 방법",
        "",
        "1. '등기목록' 시트의 2행부터 한 줄에 한 건씩 입력합니다.",
        "2. 등기번호(필수): 13자리 숫자 (국제우편은 EM123456789KR 형식). 하이픈(-)과 공백은 무시됩니다.",
        "3. 연번·수취인·우편번호·비고는 선택 항목입니다. 연번이 비어 있으면 자동으로 매겨집니다.",
        "4. 첫 행(헤더) 이름은 바꾸지 마세요. 열 순서는 바뀌어도 됩니다.",
        "5. 우체국에서 받은 '등기우편 발송내역' 엑셀은 그대로 등록할 수 있습니다.",
    ];
    for (i, l) in lines.iter().enumerate() {
        ws.write_string(i as u32, 0, *l)?;
    }
    ws.set_column_width(0, 100)?;

    wb.save(path).with_context(|| format!("저장 실패: {}", path.display()))?;
    Ok(())
}

pub type RowResult = (Item, Result<TrackInfo, String>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_template_roundtrip() {
        let dir = std::env::temp_dir().join(format!("post_tracker_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        // 빈 양식은 등록 불가
        let empty = dir.join("empty.xlsx");
        write_template(&empty).unwrap();
        assert!(read_items(&empty).unwrap_err().to_string().contains("유효한 등기번호"));

        // 기본 양식 작성 (열 순서 바뀜, 연번 비움, 숫자형 등기번호, 하이픈 포함)
        let filled = dir.join("filled.xlsx");
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        for (i, h) in ["등기번호", "수취인", "연번", "우편번호", "비고"].iter().enumerate() {
            ws.write_string(0, i as u16, *h).unwrap();
        }
        ws.write_number(1, 0, 1234567890120.0).unwrap();
        ws.write_string(1, 1, "홍길동").unwrap();
        ws.write_string(2, 0, "1234-5678-90121").unwrap();
        ws.write_string(2, 1, "김철수").unwrap();
        ws.write_string(3, 0, "잘못된번호").unwrap();
        wb.save(&filled).unwrap();

        let (fmt, items) = read_items(&filled).unwrap();
        assert_eq!(fmt, SourceFormat::Basic);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].regi_no, "1234567890120");
        assert_eq!(items[0].seq, "1");
        assert_eq!(items[1].regi_no, "1234567890121");
        assert_eq!(items[1].receiver, "김철수");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 우체국 '등기우편 발송내역'과 같은 배치(제목 행 → 헤더 → 데이터 → 합계 행)
    #[test]
    fn epost_layout() {
        let dir = std::env::temp_dir().join(format!("post_tracker_epost_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("epost.xlsx");
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "우 체 국 <www.epost.go.kr>").unwrap();
        ws.write_string(1, 0, "<별지>  OO우체국").unwrap();
        ws.write_string(1, 6, "NO :").unwrap();
        for (i, h) in ["연번", "등기번호", "요금", "중량", "부피", "우편번호", "수취인", "비고"].iter().enumerate() {
            ws.write_string(2, i as u16, *h).unwrap();
        }
        for n in 0..3u32 {
            let r = 3 + n;
            ws.write_string(r, 0, (n + 1).to_string()).unwrap();
            ws.write_string(r, 1, format!("123456789012{n}")).unwrap();
            ws.write_string(r, 2, "3470").unwrap();
            ws.write_string(r, 5, "12345").unwrap();
            ws.write_string(r, 6, format!("수취인{n}")).unwrap();
            ws.write_string(r, 7, "반송불요 선택등기 통상").unwrap();
        }
        ws.write_string(6, 0, "총").unwrap();
        wb.save(&p).unwrap();

        let (fmt, items) = read_items(&p).unwrap();
        assert_eq!(fmt, SourceFormat::Epost);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].regi_no, "1234567890120");
        assert_eq!(items[2].seq, "3");
        assert_eq!(items[2].receiver, "수취인2");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 실제 우체국 발송내역 파일로 확인: POST_TRACKER_TEST_EPOST=<파일 경로> cargo test
    #[test]
    fn epost_real_file() {
        let Ok(p) = std::env::var("POST_TRACKER_TEST_EPOST") else { return };
        let (fmt, items) = read_items(Path::new(&p)).unwrap();
        assert_eq!(fmt, SourceFormat::Epost);
        assert!(!items.is_empty());
        assert!(items.iter().all(|i| i.regi_no.len() == 13));
    }
}

pub fn write_results(path: &Path, results: &[RowResult]) -> Result<()> {
    let mut wb = Workbook::new();
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xD9E1F2))
        .set_border(FormatBorder::Thin);
    let done = Format::new().set_font_color(Color::RGB(0x1E7B34));
    let pending = Format::new().set_font_color(Color::RGB(0xB45F06));
    let error = Format::new().set_font_color(Color::RGB(0xC00000));

    // ---- 요약 시트 ----
    let ws = wb.add_worksheet().set_name("배송현황")?;
    let cols = [
        "연번", "등기번호", "수취인", "우편번호", "최종처리단계", "처리상세",
        "최종처리일시", "최종처리위치", "접수일", "배달일", "비고/오류",
    ];
    for (i, h) in cols.iter().enumerate() {
        ws.write_string_with_format(0, i as u16, *h, &head)?;
    }
    for (r, (item, res)) in results.iter().enumerate() {
        let row = r as u32 + 1;
        ws.write_string(row, 0, &item.seq)?;
        ws.write_string(row, 1, &item.regi_no)?;
        ws.write_string(row, 2, &item.receiver)?;
        ws.write_string(row, 3, &item.zip)?;
        match res {
            Ok(t) => {
                let last = t.last_event();
                let full = last.map(|e| e.status.clone()).unwrap_or_else(|| t.track_state.clone());
                let (state, detail) = split_status(&full);
                let fmt = if state.contains("배달완료") { &done } else { &pending };
                ws.write_string_with_format(row, 4, if state.is_empty() { "-" } else { &state }, fmt)?;
                ws.write_string(row, 5, &detail)?;
                if let Some(e) = last {
                    ws.write_string(row, 6, format!("{} {}", e.date, e.time).trim())?;
                    ws.write_string(row, 7, &e.location)?;
                }
                ws.write_string(row, 8, &t.sender_date)?;
                ws.write_string(row, 9, &t.receive_date)?;
                ws.write_string(row, 10, &item.note)?;
            }
            Err(msg) => {
                ws.write_string_with_format(row, 4, "조회실패", &error)?;
                ws.write_string_with_format(row, 10, msg, &error)?;
            }
        }
    }
    ws.set_freeze_panes(1, 0)?;
    ws.autofilter(0, 0, results.len() as u32, cols.len() as u16 - 1)?;
    ws.autofit();

    // ---- 상세이력 시트 ----
    let ws = wb.add_worksheet().set_name("상세이력")?;
    let cols = ["등기번호", "수취인", "순번", "처리일자", "처리시간", "처리상태", "처리상세", "처리위치", "비고"];
    for (i, h) in cols.iter().enumerate() {
        ws.write_string_with_format(0, i as u16, *h, &head)?;
    }
    let mut row = 1u32;
    for (item, res) in results {
        if let Ok(t) = res {
            for e in &t.events {
                let (state, detail) = split_status(&e.status);
                ws.write_string(row, 0, &item.regi_no)?;
                ws.write_string(row, 1, &item.receiver)?;
                ws.write_number(row, 2, e.sort_no as f64)?;
                ws.write_string(row, 3, &e.date)?;
                ws.write_string(row, 4, &e.time)?;
                ws.write_string(row, 5, &state)?;
                ws.write_string(row, 6, &detail)?;
                ws.write_string(row, 7, &e.location)?;
                ws.write_string(row, 8, &e.remark)?;
                row += 1;
            }
        }
    }
    ws.set_freeze_panes(1, 0)?;
    if row > 1 {
        ws.autofilter(0, 0, row - 1, cols.len() as u16 - 1)?;
    }
    ws.autofit();

    wb.save(path).with_context(|| format!("저장 실패 (파일이 열려 있는지 확인): {}", path.display()))?;
    Ok(())
}
