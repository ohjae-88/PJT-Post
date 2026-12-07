//! 명령줄. 예)
//!   post-tracker track 1234567890123 [더 많은 번호…]
//!   post-tracker batch 등기발송내역.xlsx [-o 결과.xlsx]
//!   post-tracker template 양식.xlsx
//!   post-tracker key <서비스키>      (key --clear 로 지움)

use crate::{epost, excel, store};
use std::path::PathBuf;

pub fn attach_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    // 부른 콘솔의 프롬프트 뒤에 붙지 않게 한 줄 띄운다
    println!();
}

const HELP: &str = "등기 우편 추적 (post-tracker)

  post-tracker                         화면을 연다
  post-tracker track <등기번호…>       한 건 이상 바로 조회
  post-tracker batch <파일.xlsx> [-o 결과.xlsx]
                                       엑셀의 '등기번호' 열을 모두 조회해 결과 엑셀을 만든다
  post-tracker template <파일.xlsx>    빈 입력 양식을 만든다
  post-tracker key <서비스키>          우체국 서비스키를 이 PC에 저장 (key --clear: 지움)

서비스키는 화면의 오른쪽 위 열쇠 단추에서 넣어도 됩니다(한 번만 넣으면 이 PC에 남습니다).";

fn need_key() -> Result<String, i32> {
    store::load_key().ok_or_else(|| {
        eprintln!("서비스키가 없습니다. 먼저 'post-tracker key <서비스키>'를 하거나 화면의 오른쪽 위 열쇠 단추에서 넣어 주세요.");
        2
    })
}

pub fn run(args: Vec<String>) -> i32 {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio");
    let cmd = args[0].as_str();
    let rest = &args[1..];
    match cmd {
        "track" | "t" => {
            let key = match need_key() { Ok(k) => k, Err(c) => return c };
            let list = epost::extract_numbers(&rest.join("\n"));
            if list.is_empty() {
                eprintln!("등기번호(숫자 13자리)를 넣어 주세요.");
                return 1;
            }
            let tracks = rt.block_on(epost::track_many(&key, &list, |_, _| {}));
            let mut fail = 0;
            for t in &tracks {
                if !t.ok {
                    fail += 1;
                    println!("{}  [조회 실패] {}", t.rgist, t.error);
                    continue;
                }
                println!("{}  [{}]  보낸 분 {} → 받는 분 {}  {}", t.rgist, t.stage_label(), t.sender, t.receiver, t.kind);
                for e in &t.events {
                    let d = if e.detail.is_empty() { String::new() } else { format!(" ({})", e.detail) };
                    println!("    {} {}  {:<14} {}{}", e.date, e.time, e.location, e.status, d);
                }
                println!();
            }
            if fail > 0 { 1 } else { 0 }
        }
        "batch" | "b" => {
            let key = match need_key() { Ok(k) => k, Err(c) => return c };
            let Some(input) = rest.first() else {
                eprintln!("엑셀 파일을 넣어 주세요. 예) post-tracker batch 등기발송내역.xlsx");
                return 1;
            };
            let out = rest.iter().position(|a| a == "-o").and_then(|i| rest.get(i + 1)).map(PathBuf::from);
            let r = rt.block_on(excel::run_batch(&key, &PathBuf::from(input), out, |n, total| {
                if n == total || n % 20 == 0 {
                    println!("  조회 {n}/{total}");
                }
            }));
            match r {
                Ok(s) => {
                    println!("\n{}건 조회를 마쳤습니다.", s.total);
                    for (k, v) in &s.counts {
                        println!("  {k}: {v}건");
                    }
                    println!("결과: {}", s.output);
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "template" => {
            let out = rest.first().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("등기조회_양식.xlsx"));
            match excel::write_template(&out) {
                Ok(()) => {
                    println!("양식을 만들었습니다: {}", out.display());
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        "key" => match rest.first().map(|s| s.as_str()) {
            Some("--clear") => {
                store::clear_key();
                println!("저장한 서비스키를 지웠습니다.");
                0
            }
            Some(k) => match store::save_key(k) {
                Ok(()) => {
                    println!("서비스키를 저장했습니다: {}", store::masked(k));
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            },
            None => {
                match store::load_key() {
                    Some(k) => println!("저장한 서비스키: {}", store::masked(&k)),
                    None => println!("저장한 서비스키가 없습니다."),
                }
                0
            }
        },
        "help" | "-h" | "--help" | "/?" => {
            println!("{HELP}");
            0
        }
        "--version" | "-V" => {
            println!("post-tracker {}", env!("CARGO_PKG_VERSION"));
            0
        }
        other => {
            eprintln!("모르는 명령입니다: {other}\n\n{HELP}");
            1
        }
    }
}
