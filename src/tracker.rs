//! 일괄 조회, 상태 분류, 서비스키 로딩

use crate::api::{Client, TrackInfo, split_status};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 등기번호 목록을 병렬 조회 (입력 순서대로 결과 반환). `progress`에 완료 건수가 누적된다.
pub fn track_all(
    client: Arc<Client>,
    regi_nos: Vec<String>,
    jobs: usize,
    progress: Arc<AtomicUsize>,
) -> Vec<Result<TrackInfo, String>> {
    let total = regi_nos.len();
    let regi_nos = Arc::new(regi_nos);
    let next = Arc::new(AtomicUsize::new(0));
    let results: Arc<Mutex<Vec<Option<Result<TrackInfo, String>>>>> = Arc::new(Mutex::new(vec![None; total]));

    let handles: Vec<_> = (0..jobs.clamp(1, 20))
        .map(|_| {
            let (client, regi_nos, next, results, progress) =
                (client.clone(), regi_nos.clone(), next.clone(), results.clone(), progress.clone());
            std::thread::spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= regi_nos.len() {
                        break;
                    }
                    let r = client.track(&regi_nos[i]).map_err(|e| e.to_string());
                    results.lock().unwrap()[i] = Some(r);
                    progress.fetch_add(1, Ordering::SeqCst);
                    // 초당 요청 제한(30 tps) 준수
                    std::thread::sleep(Duration::from_millis(250));
                }
            })
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
    let v = std::mem::take(&mut *results.lock().unwrap());
    v.into_iter().map(|r| r.unwrap_or_else(|| Err("미조회".into()))).collect()
}

/// 배송 상태 분류
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Delivered,
    InProgress,
    Problem,
    Error,
    NotQueried,
}

impl Category {
    pub const ALL: [Category; 5] =
        [Category::Delivered, Category::InProgress, Category::Problem, Category::Error, Category::NotQueried];

    pub fn label(self) -> &'static str {
        match self {
            Category::Delivered => "배달완료",
            Category::InProgress => "진행중",
            Category::Problem => "미배달·반송",
            Category::Error => "조회실패",
            Category::NotQueried => "미조회",
        }
    }

    /// 조회 결과로 분류 (마지막 처리단계 기준)
    pub fn of(info: &TrackInfo) -> Category {
        let last = info.last_event().map(|e| e.status.as_str()).unwrap_or(&info.track_state);
        let (state, _) = split_status(last);
        if state.contains("배달완료") || (info.track_state.contains("배달완료") && !state.contains("반송")) {
            Category::Delivered
        } else if ["미배달", "반송", "보관", "반환", "폐기"].iter().any(|k| state.contains(k)) {
            Category::Problem
        } else {
            Category::InProgress
        }
    }
}

/// 서비스키 찾기: 환경변수 → 현재 폴더 .env → 실행파일 폴더와 상위 폴더들의 .env
pub fn load_service_key() -> Option<String> {
    let get = || std::env::var("EPOST_SERVICE_KEY").ok().filter(|k| !k.trim().is_empty());
    if let Some(k) = get() {
        return Some(k);
    }
    let _ = dotenvy::dotenv();
    if let Some(k) = get() {
        return Some(k);
    }
    let exe = std::env::current_exe().ok()?;
    for dir in exe.ancestors().skip(1).take(4) {
        if dotenvy::from_path(dir.join(".env")).is_ok() {
            if let Some(k) = get() {
                return Some(k);
            }
        }
    }
    None
}
