//! 이 PC에 남기는 것: 서비스키(Windows DPAPI로 잠금, 이 Windows 사용자만 풀 수 있음)와 등록한 등기 목록.
//! 위치: %APPDATA%\post-tracker\  (key.bin, items.json)

use crate::epost::Track;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("post-tracker");
    let _ = std::fs::create_dir_all(&d);
    d
}

// ───────────── 서비스키 ─────────────

/// 저장한 키. 환경 변수 POST_SERVICE_KEY가 있으면 그것을 먼저 쓴다(시험용).
pub fn load_key() -> Option<String> {
    if let Ok(k) = std::env::var("POST_SERVICE_KEY") {
        if !k.trim().is_empty() {
            return Some(k.trim().to_string());
        }
    }
    let saved = std::fs::read(dir().join("key.bin"))
        .ok()
        .and_then(|raw| dpapi::unprotect(&raw))
        .and_then(|plain| String::from_utf8(plain).ok())
        .filter(|s| !s.is_empty());
    // 이 PC에 저장한 키가 없으면 빌드할 때 넣은 기본 키(service-key.txt)를 쓴다
    saved.or_else(|| BUILT_IN_KEY.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()))
}

/// 빌드 때 프로젝트 폴더의 service-key.txt에서 넣은 기본 서비스키(없으면 None). build.rs 참고.
const BUILT_IN_KEY: Option<&str> = option_env!("POST_BUILTIN_KEY");

/// 지금 쓰는 키가 빌드에 넣은 기본 키인지
pub fn using_built_in() -> bool {
    BUILT_IN_KEY.is_some_and(|k| !k.trim().is_empty()) && !dir().join("key.bin").exists() && std::env::var("POST_SERVICE_KEY").map(|k| k.trim().is_empty()).unwrap_or(true)
}

pub fn save_key(key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("서비스키가 비어 있습니다".into());
    }
    let sealed = dpapi::protect(key.as_bytes()).ok_or("키를 잠그지 못했습니다")?;
    std::fs::write(dir().join("key.bin"), sealed).map_err(|e| format!("키를 저장하지 못했습니다: {e}"))
}

pub fn clear_key() {
    let _ = std::fs::remove_file(dir().join("key.bin"));
}

/// 화면에 보일 가린 키(앞 4·뒤 4자만)
pub fn masked(key: &str) -> String {
    let c: Vec<char> = key.chars().collect();
    if c.len() <= 10 {
        return "•".repeat(c.len());
    }
    format!("{}••••••{}", c[..4].iter().collect::<String>(), c[c.len() - 4..].iter().collect::<String>())
}

#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB};

    fn run(data: &[u8], protect: bool) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = unsafe {
            if protect {
                CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut out)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut out)
            }
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
        unsafe { LocalFree(out.pbData as _) };
        Some(v)
    }
    pub fn protect(d: &[u8]) -> Option<Vec<u8>> {
        run(d, true)
    }
    pub fn unprotect(d: &[u8]) -> Option<Vec<u8>> {
        run(d, false)
    }
}

#[cfg(not(windows))]
mod dpapi {
    pub fn protect(d: &[u8]) -> Option<Vec<u8>> {
        Some(d.to_vec())
    }
    pub fn unprotect(d: &[u8]) -> Option<Vec<u8>> {
        Some(d.to_vec())
    }
}

// ───────────── 등록한 목록 ─────────────
//
// 등기번호는 여러 "목록"(예: 11월 고지서 발송분) 중 하나에 들어간다. 화면의 [통합]은 모든 목록을 함께 본다.
// 같은 등기번호는 한 번만 등록된다(어느 목록이든).

pub const DEFAULT_LIST: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub rgist: String,
    #[serde(default = "default_list")]
    pub list: String,
    /// 수취인(사람이 넣은 이름. 우체국 응답의 받는 분과 따로 둔다)
    #[serde(default)]
    pub receiver: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub added_at: String,
    #[serde(default)]
    pub last: Option<Track>,
}

fn default_list() -> String {
    DEFAULT_LIST.into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    #[serde(default)]
    pub lists: Vec<ListInfo>,
    #[serde(default)]
    pub items: Vec<Item>,
    /// 마지막 [선택 조회]에서 고른 배송상태 이름들(다음에 같은 것이 골라져 있게)
    #[serde(default)]
    pub select: Vec<String>,
    /// 최근 조회 기록(새것이 앞). 조회 때 처리단계·처리상세가 바뀐 건을 남긴다.
    #[serde(default)]
    pub history: Vec<RefreshLog>,
    /// 자동 조회 설정
    #[serde(default)]
    pub auto: AutoSetting,
}

/// 자동 조회: 프로그램이 켜져 있는 동안 정해진 간격마다 배달완료가 아닌 건을 다시 조회한다.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoSetting {
    pub enabled: bool,
    /// 간격(분)
    pub minutes: u32,
    /// 처리단계가 바뀐 건이 있으면 Windows 알림
    pub notify: bool,
}

impl Default for AutoSetting {
    fn default() -> Self {
        Self { enabled: false, minutes: 60, notify: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RefreshLog {
    pub at: String,
    /// 몇 건을 조회했는지
    pub total: usize,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub rgist: String,
    pub list: String,
    pub receiver: String,
    /// 전 처리단계(처음 조회면 "미조회")
    pub from: String,
    pub to: String,
    /// 지금 처리상세(최종 처리현황 · 위치 · 일시)
    pub detail: String,
}

pub const HISTORY_KEEP: usize = 30;

/// 처리단계 이름(조회 전이면 미조회)
pub fn label_of(t: Option<&Track>) -> String {
    t.map(|t| t.stage_label().to_string()).unwrap_or_else(|| "미조회".into())
}

/// 처리상세 한 줄
pub fn detail_of(t: Option<&Track>) -> String {
    let Some(t) = t else { return String::new() };
    if !t.ok {
        return t.error.clone();
    }
    match t.last() {
        Some(e) => {
            let d = if e.detail.is_empty() { String::new() } else { format!(" ({})", e.detail) };
            format!("{}{} · {} · {} {}", e.status, d, e.location, e.date, e.time)
        }
        None => t.status.clone(),
    }
}

impl Data {
    /// 목록이 하나도 없으면 기본 목록을 만들고, 목록이 없는 항목은 기본 목록으로 옮긴다.
    fn fix(mut self) -> Self {
        if self.lists.is_empty() {
            self.lists.push(ListInfo { id: DEFAULT_LIST.into(), name: "기본 목록".into(), created_at: crate::epost::now() });
        }
        if self.select.is_empty() {
            self.select = vec!["배송중".into(), "미배달·반송".into(), "조회 실패".into(), "미조회".into()];
        }
        let first = self.lists[0].id.clone();
        for it in &mut self.items {
            if !self.lists.iter().any(|l| l.id == it.list) {
                it.list = first.clone();
            }
        }
        self
    }
    pub fn new_list_id(&self) -> String {
        let base = chrono::Local::now().format("L%Y%m%d%H%M%S").to_string();
        let mut id = base.clone();
        let mut n = 1;
        while self.lists.iter().any(|l| l.id == id) {
            n += 1;
            id = format!("{base}-{n}");
        }
        id
    }
}

pub fn load() -> Data {
    let d = dir();
    if let Some(data) = std::fs::read_to_string(d.join("data.json")).ok().and_then(|s| serde_json::from_str::<Data>(&s).ok()) {
        return data.fix();
    }
    // 처음 판(items.json만 있던 때)에서 옮겨 온다
    let items: Vec<Item> = std::fs::read_to_string(d.join("items.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    Data { items, ..Default::default() }.fix()
}

pub fn save(data: &Data) -> Result<(), String> {
    let path = dir().join("data.json");
    let tmp = dir().join("data.json.tmp");
    let s = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, s).map_err(|e| format!("목록을 저장하지 못했습니다: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("목록을 저장하지 못했습니다: {e}"))
}
