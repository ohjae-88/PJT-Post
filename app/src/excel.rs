//! 엑셀 읽기·쓰기.
//!
//! 읽기: 첫 시트에서 "등기번호"가 적힌 머리 줄을 찾는다(우체국 "등기발송내역" 양식은 3행).
//!       못 찾으면 A열을 등기번호로 보고 1행부터 읽는다. 숫자 13자리가 아닌 줄(제목·합계)은 건너뛴다.
//! 결과: 원래 시트를 그대로 옮기고 머리 줄 오른쪽에 조회 결과 열을 붙인다.
//!       시트 "요약"(상태별 건수)과 "처리이력"(단계별 전체 이력)을 함께 만든다.

use crate::epost::{Stage, Track};
use calamine::{open_workbook_auto, Data, Reader};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum Cell {
    Empty,
    Text(String),
    Num(f64),
}

impl Cell {
    pub fn text(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(s) => s.clone(),
            Cell::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
            Cell::Num(n) => n.to_string(),
        }
    }
}

pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
    /// 머리 줄 번호(없으면 None)
    pub header: Option<usize>,
    /// 등기번호 열
    pub col: usize,
}

impl Sheet {
    pub fn width(&self) -> usize {
        self.rows.iter().map(|r| r.len()).max().unwrap_or(0)
    }
    /// (줄 번호, 등기번호) 목록
    pub fn numbers(&self) -> Vec<(usize, String)> {
        let start = self.header.map(|h| h + 1).unwrap_or(0);
        (start..self.rows.len())
            .filter_map(|r| {
                let v = self.rows[r].get(self.col).map(|c| c.text()).unwrap_or_default();
                crate::epost::normalize(&v).map(|n| (r, n))
            })
            .collect()
    }
}

pub fn read(path: &Path) -> Result<Sheet, String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("엑셀을 열지 못했습니다: {e}"))?;
    let name = wb.sheet_names().first().cloned().ok_or("시트가 없습니다")?;
    let range = wb.worksheet_range(&name).map_err(|e| format!("시트를 읽지 못했습니다: {e}"))?;
    let (r0, c0) = range.start().unwrap_or((0, 0));
    let (r1, c1) = range.end().unwrap_or((0, 0));
    let mut rows: Vec<Vec<Cell>> = vec![Vec::new(); r0 as usize];
    for r in r0..=r1 {
        let mut row: Vec<Cell> = vec![Cell::Empty; c0 as usize];
        for c in c0..=c1 {
            let cell = match range.get_value((r, c)) {
                None | Some(Data::Empty) => Cell::Empty,
                Some(Data::String(s)) => Cell::Text(s.clone()),
                Some(Data::Int(i)) => Cell::Num(*i as f64),
                Some(Data::Float(f)) => Cell::Num(*f),
                Some(Data::Bool(b)) => Cell::Text(if *b { "TRUE" } else { "FALSE" }.into()),
                Some(other) => Cell::Text(other.to_string()),
            };
            row.push(cell);
        }
        while matches!(row.last(), Some(Cell::Empty)) {
            row.pop();
        }
        rows.push(row);
    }
    // 머리 줄: 처음 20줄 안에서 "등기번호"가 들어간 칸
    let mut header = None;
    let mut col = 0;
    'find: for (r, row) in rows.iter().enumerate().take(20) {
        for (c, cell) in row.iter().enumerate() {
            if cell.text().replace(' ', "").contains("등기번호") {
                header = Some(r);
                col = c;
                break 'find;
            }
        }
    }
    let sheet = Sheet { name, rows, header, col };
    if sheet.numbers().is_empty() {
        return Err("등기번호(숫자 13자리)를 찾지 못했습니다. '등기번호' 머리가 있는 열에 번호를 넣어 주세요".into());
    }
    Ok(sheet)
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub output: String,
    pub total: usize,
    /// 상태 이름별 건수(배달완료-배달, 배달완료-수취인투함, 배송중, 미배달·반송, 조회 실패)
    pub counts: BTreeMap<String, usize>,
}

const RESULT_COLS: [(&str, f64); 8] = [
    ("배송상태", 20.0),
    ("접수일", 11.0),
    ("배달일자", 11.0),
    ("최종 처리일시", 17.0),
    ("최종 처리위치", 18.0),
    ("최종 처리현황", 16.0),
    ("받는 분(우체국)", 12.0),
    ("조회 결과", 28.0),
];

pub fn output_path(input: &Path) -> PathBuf {
    let stem = input.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "등기".into());
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M");
    input.with_file_name(format!("{stem}_조회결과_{stamp}.xlsx"))
}

fn stage_color(t: &Track) -> u32 {
    match t.stage {
        Stage::Delivered if t.delivered_how == "수취인투함" => 0xE0F3F1,
        Stage::Delivered => 0xE8F1EA,
        Stage::Moving => 0xEAF0F8,
        Stage::Problem => 0xFFF4CC,
        Stage::Error => 0xFDECEA,
    }
}

pub fn write_result(sheet: &Sheet, tracks: &BTreeMap<usize, Track>, out: &Path) -> Result<Summary, String> {
    let e = |err: rust_xlsxwriter::XlsxError| format!("결과 엑셀을 만들지 못했습니다: {err}");
    let mut wb = Workbook::new();
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xF3EEE6))
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xDDD6CB))
        .set_align(FormatAlign::Center);
    let plain = Format::new().set_border(FormatBorder::Thin).set_border_color(Color::RGB(0xECE8E0));
    let text_fmt = plain.clone().set_num_format("@");

    // 1. 원래 시트 + 결과 열
    let ws = wb.add_worksheet();
    ws.set_name(sheet.name.chars().take(31).collect::<String>()).map_err(e)?;
    let w = sheet.width().max(sheet.col + 1) as u16;
    for (r, row) in sheet.rows.iter().enumerate() {
        let is_head = Some(r) == sheet.header;
        for (c, cell) in row.iter().enumerate() {
            let (r, c) = (r as u32, c as u16);
            match cell {
                Cell::Empty => {}
                Cell::Text(s) if is_head => {
                    ws.write_string_with_format(r, c, s, &head).map_err(e)?;
                }
                Cell::Text(s) => {
                    ws.write_string(r, c, s).map_err(e)?;
                }
                Cell::Num(n) => {
                    ws.write_number(r, c, *n).map_err(e)?;
                }
            }
        }
    }
    let head_row = sheet.header.unwrap_or(0) as u32;
    let data_start = sheet.header.map(|h| h + 1).unwrap_or(0) as u32;
    if sheet.header.is_some() {
        for (i, (name, width)) in RESULT_COLS.iter().enumerate() {
            ws.write_string_with_format(head_row, w + i as u16, *name, &head).map_err(e)?;
            ws.set_column_width(w + i as u16, *width).map_err(e)?;
        }
        ws.set_freeze_panes(data_start, 0).map_err(e)?;
    } else {
        for (i, (_, width)) in RESULT_COLS.iter().enumerate() {
            ws.set_column_width(w + i as u16, *width).map_err(e)?;
        }
    }
    ws.set_column_width(sheet.col as u16, 16.0).map_err(e)?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (row, t) in tracks {
        let r = *row as u32;
        let mark = plain.clone().set_bold().set_background_color(Color::RGB(stage_color(t)));
        let last = t.last().cloned().unwrap_or_default();
        let vals = [
            t.stage_label().to_string(),
            crate::epost::accept_date(t),
            t.delivered_date.clone(),
            format!("{} {}", last.date, last.time).trim().to_string(),
            last.location.clone(),
            if last.detail.is_empty() { last.status.clone() } else { format!("{} ({})", last.status, last.detail) },
            t.receiver.clone(),
            if t.ok { format!("정상 · {}", t.checked_at) } else { t.error.clone() },
        ];
        for (i, v) in vals.iter().enumerate() {
            let f = if i == 0 { &mark } else { &text_fmt };
            ws.write_string_with_format(r, w + i as u16, v, f).map_err(e)?;
        }
        *counts.entry(t.stage_label().to_string()).or_default() += 1;
    }

    // 2. 요약
    let ws = wb.add_worksheet();
    ws.set_name("요약").map_err(e)?;
    ws.write_string_with_format(0, 0, "배송상태", &head).map_err(e)?;
    ws.write_string_with_format(0, 1, "건수", &head).map_err(e)?;
    ws.set_column_width(0, 22.0).map_err(e)?;
    let order = ["배달완료-배달", "배달완료-수취인투함", "배송중", "미배달·반송", "조회 실패"];
    for (i, k) in order.iter().enumerate() {
        ws.write_string_with_format(1 + i as u32, 0, *k, &plain).map_err(e)?;
        ws.write_number_with_format(1 + i as u32, 1, *counts.get(*k).unwrap_or(&0) as f64, &plain).map_err(e)?;
    }
    let n = order.len() as u32 + 1;
    ws.write_string_with_format(n, 0, "합계", &head).map_err(e)?;
    ws.write_number_with_format(n, 1, tracks.len() as f64, &head).map_err(e)?;
    ws.write_string(n + 2, 0, &format!("조회 시각 {}", crate::epost::now())).map_err(e)?;

    // 3. 처리이력
    let ws = wb.add_worksheet();
    ws.set_name("처리이력").map_err(e)?;
    let cols = [("등기번호", 16.0), ("배송상태", 20.0), ("일자", 11.0), ("시각", 7.0), ("위치", 20.0), ("처리현황", 16.0), ("상세", 30.0)];
    for (i, (name, width)) in cols.iter().enumerate() {
        ws.write_string_with_format(0, i as u16, *name, &head).map_err(e)?;
        ws.set_column_width(i as u16, *width).map_err(e)?;
    }
    ws.set_freeze_panes(1, 0).map_err(e)?;
    let mut r = 1u32;
    for t in tracks.values() {
        if t.events.is_empty() {
            for (i, v) in [t.rgist.as_str(), t.stage_label(), "", "", "", "", t.error.as_str()].iter().enumerate() {
                ws.write_string(r, i as u16, *v).map_err(e)?;
            }
            r += 1;
            continue;
        }
        for ev in &t.events {
            let vals = [&t.rgist, &t.stage_label().to_string(), &ev.date, &ev.time, &ev.location, &ev.status, &ev.detail];
            for (i, v) in vals.iter().enumerate() {
                ws.write_string(r, i as u16, v.as_str()).map_err(e)?;
            }
            r += 1;
        }
    }

    wb.save(out).map_err(|err| {
        if out.exists() {
            format!("결과 파일이 열려 있어 저장하지 못했습니다. 엑셀에서 닫고 다시 해 주세요 ({err})")
        } else {
            format!("결과 엑셀을 저장하지 못했습니다: {err}")
        }
    })?;
    Ok(Summary { output: out.display().to_string(), total: tracks.len(), counts })
}

/// 빈 입력 양식. 우체국 "등기발송내역"과 같은 열 이름을 쓴다(그 파일을 그대로 넣어도 된다).
pub fn write_template(out: &Path) -> Result<(), String> {
    let e = |err: rust_xlsxwriter::XlsxError| format!("양식을 만들지 못했습니다: {err}");
    let mut wb = Workbook::new();
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xF3EEE6))
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xDDD6CB))
        .set_align(FormatAlign::Center);
    let text = Format::new().set_num_format("@");
    let ws = wb.add_worksheet();
    ws.set_name("등기목록").map_err(e)?;
    let cols = [("연번", 6.0), ("등기번호", 17.0), ("수취인", 12.0), ("우편번호", 10.0), ("비고", 28.0)];
    for (i, (name, width)) in cols.iter().enumerate() {
        ws.write_string_with_format(0, i as u16, *name, &head).map_err(e)?;
        ws.set_column_width(i as u16, *width).map_err(e)?;
    }
    // 등기번호·우편번호는 글자 칸(앞자리 0, 지수 표기 방지)
    ws.set_column_format(1, &text).map_err(e)?;
    ws.set_column_format(3, &text).map_err(e)?;
    ws.set_freeze_panes(1, 0).map_err(e)?;
    let ws = wb.add_worksheet();
    ws.set_name("사용법").map_err(e)?;
    ws.set_column_width(0, 90.0).map_err(e)?;
    let lines = [
        "1. '등기목록' 시트의 등기번호 열에 13자리 번호를 넣습니다(하이픈은 있어도 됩니다).",
        "2. 우체국에서 받은 '등기발송내역' 엑셀은 고치지 않고 그대로 넣어도 됩니다.",
        "3. 프로그램 [엑셀 일괄 조회]에서 이 파일을 고르면 같은 폴더에 '_조회결과_날짜' 파일이 생깁니다.",
        "4. 배송상태: 배달완료-배달 / 배달완료-수취인투함(선택등기, 우편함) / 배송중 / 미배달·반송(반송 등) / 조회 실패",
    ];
    for (i, l) in lines.iter().enumerate() {
        ws.write_string(i as u32, 0, *l).map_err(e)?;
    }
    wb.save(out).map_err(|err| format!("양식을 저장하지 못했습니다: {err}"))
}

/// 엑셀 하나를 통째로 조회해 결과 파일을 만든다(화면·명령줄 공용).
pub async fn run_batch<F>(key: &str, input: &Path, out: Option<PathBuf>, progress: F) -> Result<Summary, String>
where
    F: Fn(usize, usize) + Send + Sync + 'static,
{
    let sheet = read(input)?;
    let found = sheet.numbers();
    let mut uniq: Vec<String> = Vec::new();
    for (_, n) in &found {
        if !uniq.contains(n) {
            uniq.push(n.clone());
        }
    }
    let results = crate::epost::track_many(key, &uniq, progress).await;
    let by_no: BTreeMap<String, Track> = results.into_iter().map(|t| (t.rgist.clone(), t)).collect();
    let tracks: BTreeMap<usize, Track> = found
        .iter()
        .filter_map(|(r, n)| by_no.get(n).map(|t| (*r, t.clone())))
        .collect();
    let out = out.unwrap_or_else(|| output_path(input));
    write_result(&sheet, &tracks, &out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_epost_export() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../등기우편_발송내역_15602712.xlsx");
        if !p.exists() {
            return;
        }
        let s = read(&p).unwrap();
        assert_eq!(s.header, Some(2));
        assert_eq!(s.col, 1);
        let n = s.numbers();
        assert_eq!(n.len(), 316);
        assert!(n[0].1.len() == 13 && n[0].1.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn writes_result_and_template() {
        let dir = std::env::temp_dir().join("post-tracker-test");
        let _ = std::fs::create_dir_all(&dir);
        let sheet = Sheet {
            name: "시험".into(),
            rows: vec![
                vec![Cell::Text("연번".into()), Cell::Text("등기번호".into())],
                vec![Cell::Num(1.0), Cell::Text("1234567890123".into())],
            ],
            header: Some(0),
            col: 1,
        };
        let mut t = Track { rgist: "1234567890123".into(), ok: true, stage: Stage::Delivered, delivered_how: "수취인투함".into(), ..Default::default() };
        t.checked_at = "2026-12-01 10:00".into();
        let mut m = BTreeMap::new();
        m.insert(1usize, t);
        let s = write_result(&sheet, &m, &dir.join("r.xlsx")).unwrap();
        assert_eq!(s.counts.get("배달완료-수취인투함"), Some(&1));
        write_template(&dir.join("t.xlsx")).unwrap();
        let back = read(&dir.join("r.xlsx")).unwrap();
        assert_eq!(back.numbers().len(), 1);
    }
}
