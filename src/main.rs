//! 등기우편 배송조회 — 하나의 실행 파일
//! - 인자 없이 실행(더블클릭): 화면 프로그램
//! - 명령 인자와 함께 실행: 명령줄 도구 (batch / track / template)

mod gui;

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use post_tracker::api::{Client, TrackInfo, split_status};
use post_tracker::excel::{self, RowResult};
use post_tracker::tracker::{self, Category};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// 우체국 등기우편 배송 추적 (공공데이터포털 우체국 종적조회 OpenAPI)
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// 공공데이터포털 서비스키 (미지정 시 환경변수/.env 의 EPOST_SERVICE_KEY)
    #[arg(long, short = 'k', global = true)]
    key: Option<String>,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 등기번호를 직접 입력하여 상세 배송이력 조회
    Track {
        #[arg(required = true)]
        regi_nos: Vec<String>,
    },
    /// 엑셀(우체국 발송내역 또는 기본 양식)의 모든 등기번호를 조회하여 결과 엑셀 저장
    Batch {
        input: PathBuf,
        /// 결과 파일 (기본: <입력파일명>_배송조회_YYYYMMDD_HHMM.xlsx)
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// 동시 요청 수 (API 한도 30 tps)
        #[arg(long, short = 'j', default_value_t = 8)]
        jobs: usize,
        /// 처음 N건만 조회 (테스트용)
        #[arg(long)]
        limit: Option<usize>,
    },
    /// 기본 등록 양식(빈 엑셀) 만들기
    Template {
        #[arg(default_value = "등기목록_기본양식.xlsx")]
        output: PathBuf,
    },
}

fn client(key: Option<String>) -> Result<Client> {
    let key = key.or_else(tracker::load_service_key).ok_or_else(|| {
        anyhow!(
            "서비스키가 없습니다. --key 옵션 또는 .env 파일에 EPOST_SERVICE_KEY=발급받은키 를 지정하세요.\n\
             (공공데이터포털 https://www.data.go.kr 에서 '우체국 종적조회' 활용신청)"
        )
    })?;
    Ok(Client::new(&key))
}

fn print_detail(t: &TrackInfo) {
    println!("──────────────────────────────────────────────────────────");
    println!(" 등기번호 : {}{}", t.regi_no, if t.express_type.is_empty() { String::new() } else { format!(" ({})", t.express_type) });
    println!(" 보낸분   : {}  ({})", t.sender_name, t.sender_date);
    println!(" 받는분   : {}  ({})", t.receive_name, t.receive_date);
    println!(" 배달상태 : {}", if t.track_state.is_empty() { "-" } else { &t.track_state });
    println!("──────────────────────────────────────────────────────────");
    for e in &t.events {
        let (state, detail) = split_status(&e.status);
        println!(" {} {}  {:<10} {:<16} {}", e.date, e.time, state, e.location, detail);
        if !e.remark.is_empty() {
            println!("                   └ {}", e.remark);
        }
    }
    println!();
}

fn run_batch(client: Client, input: PathBuf, output: Option<PathBuf>, jobs: usize, limit: Option<usize>) -> Result<()> {
    let (format, mut items) = excel::read_items(&input)?;
    if let Some(n) = limit {
        items.truncate(n);
    }
    let total = items.len();
    eprintln!("{} [{}] 에서 등기번호 {total}건을 읽었습니다. 조회를 시작합니다...", input.display(), format.label());

    let output = output.unwrap_or_else(|| {
        let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let ts = chrono::Local::now().format("%Y%m%d_%H%M");
        input.with_file_name(format!("{stem}_배송조회_{ts}.xlsx"))
    });

    let progress = Arc::new(AtomicUsize::new(0));
    let regs = items.iter().map(|i| i.regi_no.clone()).collect();
    let p = progress.clone();
    let worker = std::thread::spawn(move || tracker::track_all(Arc::new(client), regs, jobs, p));
    while !worker.is_finished() {
        eprint!("\r  진행: {}/{total} ", progress.load(Ordering::SeqCst));
        std::thread::sleep(Duration::from_millis(200));
    }
    let results = worker.join().map_err(|_| anyhow!("조회 스레드 오류"))?;
    eprintln!("\r  진행: {total}/{total} ");

    let rows: Vec<RowResult> = items.into_iter().zip(results).collect();

    let mut stats: BTreeMap<Category, usize> = BTreeMap::new();
    for (_, r) in &rows {
        let c = match r {
            Ok(t) => Category::of(t),
            Err(_) => Category::Error,
        };
        *stats.entry(c).or_default() += 1;
    }
    let summary: Vec<String> = stats.iter().map(|(c, n)| format!("{} {n}건", c.label())).collect();
    println!("\n=== 총 {total}건 중 {} ===", summary.join(", "));

    let not_done: Vec<&RowResult> = rows
        .iter()
        .filter(|(_, r)| !matches!(r, Ok(t) if Category::of(t) == Category::Delivered))
        .collect();
    if !not_done.is_empty() {
        println!("\n=== 배달완료 외 {}건 ===", not_done.len());
        for (item, r) in not_done.iter().take(50) {
            let desc = match r {
                Ok(t) => t
                    .last_event()
                    .map(|e| format!("{} {} {} @{}", e.date, e.time, e.status, e.location))
                    .unwrap_or_else(|| t.track_state.clone()),
                Err(e) => format!("실패: {e}"),
            };
            println!("  {:>4} {} {:<6} {}", item.seq, item.regi_no, item.receiver, desc);
        }
        if not_done.len() > 50 {
            println!("  ... 외 {}건 (결과 엑셀 참조)", not_done.len() - 50);
        }
    }

    excel::write_results(&output, &rows)?;
    println!("\n결과 저장: {}", output.display());
    if stats.get(&Category::Error) == Some(&total) {
        if let Some((_, Err(e))) = rows.first() {
            anyhow::bail!("전체 조회 실패: {e}");
        }
    }
    Ok(())
}

/// 더블클릭으로 실행되어 이 프로그램만을 위한 콘솔 창이 생긴 경우 그 창을 닫는다.
/// (터미널에서 실행한 경우에는 터미널을 그대로 둔다)
#[cfg(windows)]
fn release_own_console() {
    unsafe extern "system" {
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        fn FreeConsole() -> i32;
    }
    let mut pids = [0u32; 2];
    unsafe {
        if GetConsoleProcessList(pids.as_mut_ptr(), 2) == 1 {
            FreeConsole();
        }
    }
}
#[cfg(not(windows))]
fn release_own_console() {}

fn main() -> Result<()> {
    if std::env::args_os().len() <= 1 {
        release_own_console();
        return gui::run().map_err(|e| anyhow!("화면 실행 실패: {e}"));
    }
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Track { regi_nos } => {
            let client = client(cli.key)?;
            let mut failed = 0;
            for no in regi_nos {
                let no: String = no.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
                match client.track(&no).with_context(|| format!("{no} 조회 실패")) {
                    Ok(t) => print_detail(&t),
                    Err(e) => {
                        failed += 1;
                        eprintln!("{e:#}\n");
                    }
                }
            }
            if failed > 0 {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::Batch { input, output, jobs, limit } => run_batch(client(cli.key)?, input, output, jobs, limit),
        Cmd::Template { output } => {
            excel::write_template(&output)?;
            println!("기본 양식 저장: {}", output.display());
            Ok(())
        }
    }
}
