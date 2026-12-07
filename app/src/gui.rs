//! 화면(Tauri). 화면이 부르는 명령만 여기 둔다.

use crate::excel::Summary;
use crate::store::{self, Data, Item, ListInfo};
use crate::{epost, excel};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;

/// 목록 파일을 고치는 동안 다른 명령이 끼어들지 않게 잠근다.
#[derive(Default)]
struct Lock(Mutex<()>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    version: String,
    key_set: bool,
    key_masked: String,
    /// 빌드에 넣은 기본 키를 쓰는 중
    built_in: bool,
    data_dir: String,
}

#[derive(Serialize, Clone)]
struct Progress {
    done: usize,
    total: usize,
}

fn info() -> Info {
    let key = store::load_key();
    Info {
        version: env!("CARGO_PKG_VERSION").into(),
        key_set: key.is_some(),
        key_masked: key.as_deref().map(store::masked).unwrap_or_default(),
        built_in: store::using_built_in(),
        data_dir: store::dir().display().to_string(),
    }
}

#[tauri::command]
fn get_info() -> Info {
    info()
}

/// 키를 저장하기 전에 우체국에 한 번 물어 본다. 등록 안 된 키면 저장하지 않는다.
#[tauri::command]
async fn set_key(key: String) -> Result<Info, String> {
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err("서비스키를 넣어 주세요".into());
    }
    let t = epost::track(&epost::client(), &key, "1000000000000").await;
    if !t.ok && epost::is_key_error(&t.error) {
        return Err(format!("우체국에서 키를 받지 않았습니다: {}", t.error));
    }
    if !t.ok && t.error.contains("연결하지 못했습니다") {
        return Err(t.error);
    }
    store::save_key(&key)?;
    Ok(info())
}

#[tauri::command]
fn clear_key() -> Info {
    store::clear_key();
    info()
}

#[tauri::command]
fn get_data() -> Data {
    store::load()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Added {
    /// 새로 넣은 목록(엑셀에서 만든 경우)
    list: String,
    added: Vec<String>,
    /// 이미 어느 목록에 있어서 건너뛴 번호
    already: Vec<String>,
    data: Data,
}

#[tauri::command]
async fn add_items(lock: State<'_, Lock>, text: String, receiver: String, memo: String, list: String) -> Result<Added, String> {
    let _g = lock.0.lock().await;
    let found = epost::extract_pairs(&text);
    if found.is_empty() {
        return Err("등기번호(숫자 13자리)를 찾지 못했습니다".into());
    }
    let mut data = store::load();
    if !data.lists.iter().any(|l| l.id == list) {
        return Err("넣을 목록을 골라 주세요".into());
    }
    let mut added = Vec::new();
    let mut already = Vec::new();
    for (n, name) in found {
        // 줄에 이름이 함께 있으면 그 이름, 없으면 칸에 적은 수취인
        let receiver = if name.is_empty() { receiver.trim().to_string() } else { name };
        if data.items.iter().any(|i| i.rgist == n) {
            already.push(n);
            continue;
        }
        data.items.push(Item {
            rgist: n.clone(),
            list: list.clone(),
            receiver,
            memo: memo.trim().to_string(),
            added_at: epost::now(),
            last: None,
        });
        added.push(n);
    }
    store::save(&data)?;
    Ok(Added { list, added, already, data })
}

#[tauri::command]
async fn remove_items(lock: State<'_, Lock>, rgists: Vec<String>) -> Result<Data, String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    data.items.retain(|i| !rgists.contains(&i.rgist));
    store::save(&data)?;
    Ok(data)
}

#[tauri::command]
async fn move_items(lock: State<'_, Lock>, rgists: Vec<String>, list: String) -> Result<Data, String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    if !data.lists.iter().any(|l| l.id == list) {
        return Err("옮길 목록이 없습니다".into());
    }
    for i in data.items.iter_mut().filter(|i| rgists.contains(&i.rgist)) {
        i.list = list.clone();
    }
    store::save(&data)?;
    Ok(data)
}

/// 한 건 고치기: 등기번호·수취인·메모. 번호를 바꾸면 지난 조회 결과는 지운다.
#[tauri::command]
async fn update_item(lock: State<'_, Lock>, rgist: String, new_rgist: String, receiver: String, memo: String) -> Result<Data, String> {
    let _g = lock.0.lock().await;
    let no = epost::normalize(&new_rgist).ok_or("등기번호는 숫자 13자리입니다")?;
    let mut data = store::load();
    if no != rgist && data.items.iter().any(|i| i.rgist == no) {
        return Err(format!("{no}는 이미 등록되어 있습니다"));
    }
    let i = data.items.iter_mut().find(|i| i.rgist == rgist).ok_or("고칠 등기를 찾지 못했습니다")?;
    if i.rgist != no {
        i.rgist = no;
        i.last = None;
    }
    i.receiver = receiver.trim().to_string();
    i.memo = memo.trim().to_string();
    store::save(&data)?;
    Ok(data)
}

#[tauri::command]
async fn set_memo(lock: State<'_, Lock>, rgist: String, memo: String) -> Result<Data, String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    if let Some(i) = data.items.iter_mut().find(|i| i.rgist == rgist) {
        i.memo = memo.trim().to_string();
    }
    store::save(&data)?;
    Ok(data)
}

fn clean_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("목록 이름을 넣어 주세요".into());
    }
    Ok(n.chars().take(40).collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Created {
    id: String,
    data: Data,
}

#[tauri::command]
async fn create_list(lock: State<'_, Lock>, name: String) -> Result<Created, String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    let id = data.new_list_id();
    data.lists.push(ListInfo { id: id.clone(), name: clean_name(&name)?, created_at: epost::now() });
    store::save(&data)?;
    Ok(Created { id, data })
}

#[tauri::command]
async fn rename_list(lock: State<'_, Lock>, id: String, name: String) -> Result<Data, String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    let name = clean_name(&name)?;
    if let Some(l) = data.lists.iter_mut().find(|l| l.id == id) {
        l.name = name;
    }
    store::save(&data)?;
    Ok(data)
}

/// 목록을 지운다. 안의 등기도 함께 지운다(마지막 하나는 지우지 않는다).
#[tauri::command]
async fn delete_list(lock: State<'_, Lock>, id: String) -> Result<Data, String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    if data.lists.len() <= 1 {
        return Err("목록이 하나뿐이라 지울 수 없습니다. 이름을 바꿔 쓰세요".into());
    }
    data.lists.retain(|l| l.id != id);
    data.items.retain(|i| i.list != id);
    store::save(&data)?;
    Ok(data)
}

/// 마지막 [선택 조회]에서 고른 상태를 기억한다.
#[tauri::command]
async fn set_select(lock: State<'_, Lock>, labels: Vec<String>) -> Result<(), String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    data.select = labels;
    store::save(&data)
}

/// 자동 조회 설정을 저장한다. 간격은 10분~24시간.
#[tauri::command]
async fn set_auto(lock: State<'_, Lock>, enabled: bool, minutes: u32, notify: bool) -> Result<Data, String> {
    let _g = lock.0.lock().await;
    let mut data = store::load();
    data.auto = store::AutoSetting { enabled, minutes: minutes.clamp(10, 24 * 60), notify };
    store::save(&data)?;
    Ok(data)
}

/// 받은 등기번호들을 다시 조회해 저장한다. 진행은 "refresh-progress"로 알린다.
/// 무엇을 조회할지(전체 / 상태를 골라서)는 화면이 정해 번호 목록으로 넘긴다.
#[tauri::command]
async fn refresh(app: AppHandle, lock: State<'_, Lock>, rgists: Vec<String>) -> Result<Data, String> {
    let key = store::load_key().ok_or("서비스키가 없습니다. 오른쪽 위 열쇠 단추에서 먼저 넣어 주세요")?;
    if rgists.is_empty() {
        return Ok(store::load());
    }
    let a = app.clone();
    let results = epost::track_many(&key, &rgists, move |done, total| {
        let _ = a.emit("refresh-progress", Progress { done, total });
    })
    .await;
    let _g = lock.0.lock().await;
    let mut data = store::load();
    let mut changes = Vec::new();
    for t in results {
        if let Some(i) = data.items.iter_mut().find(|i| i.rgist == t.rgist) {
            // 연결이 끊겨 실패했으면 지난 결과를 남긴다
            if !t.ok && i.last.as_ref().is_some_and(|l| l.ok) && t.error.contains("연결") {
                continue;
            }
            let (from, from_d) = (store::label_of(i.last.as_ref()), store::detail_of(i.last.as_ref()));
            let (to, to_d) = (store::label_of(Some(&t)), store::detail_of(Some(&t)));
            if from != to || from_d != to_d {
                changes.push(store::Change { rgist: i.rgist.clone(), list: i.list.clone(), receiver: i.receiver.clone(), from, to, detail: to_d });
            }
            i.last = Some(t);
        }
    }
    data.history.insert(0, store::RefreshLog { at: epost::now(), total: rgists.len(), changes });
    data.history.truncate(store::HISTORY_KEEP);
    store::save(&data)?;
    Ok(data)
}

#[tauri::command]
async fn batch(app: AppHandle, path: String) -> Result<Summary, String> {
    let key = store::load_key().ok_or("서비스키가 없습니다. 오른쪽 위 열쇠 단추에서 먼저 넣어 주세요")?;
    let a = app.clone();
    excel::run_batch(&key, &PathBuf::from(path), None, move |done, total| {
        let _ = a.emit("batch-progress", Progress { done, total });
    })
    .await
}

/// 엑셀을 고르면 몇 건인지 미리 본다.
#[tauri::command]
fn peek_excel(path: String) -> Result<usize, String> {
    excel::read(&PathBuf::from(path)).map(|s| s.numbers().len())
}

/// 엑셀의 등기번호를 새 목록으로 등록한다. 수취인·비고 열이 있으면 함께 넣는다.
#[tauri::command]
async fn import_excel(lock: State<'_, Lock>, path: String, name: String) -> Result<Added, String> {
    let sheet = excel::read(&PathBuf::from(&path))?;
    let memo_col = sheet.header.and_then(|h| {
        sheet.rows[h].iter().position(|c| {
            let t = c.text();
            t.contains("수취인") || t.contains("받는")
        })
    });
    let note_col = sheet.header.and_then(|h| sheet.rows[h].iter().position(|c| c.text().contains("비고") || c.text().contains("메모")));
    let _g = lock.0.lock().await;
    let mut data = store::load();
    let id = data.new_list_id();
    data.lists.push(ListInfo { id: id.clone(), name: clean_name(&name)?, created_at: epost::now() });
    let mut added = Vec::new();
    let mut already = Vec::new();
    for (r, n) in sheet.numbers() {
        if data.items.iter().any(|i| i.rgist == n) {
            already.push(n);
            continue;
        }
        let receiver = memo_col.and_then(|c| sheet.rows[r].get(c)).map(|c| c.text().trim().to_string()).unwrap_or_default();
        let memo = note_col.and_then(|c| sheet.rows[r].get(c)).map(|c| c.text().trim().to_string()).unwrap_or_default();
        data.items.push(Item { rgist: n.clone(), list: id.clone(), receiver, memo, added_at: epost::now(), last: None });
        added.push(n);
    }
    store::save(&data)?;
    Ok(Added { list: id, added, already, data })
}

#[tauri::command]
fn make_template(path: String) -> Result<(), String> {
    excel::write_template(&PathBuf::from(path))
}

/// 등록 목록(마지막 조회 결과 포함)을 엑셀로 저장한다. rgists: 화면에 보이는 것(그 순서대로).
#[tauri::command]
fn export_items(path: String, rgists: Vec<String>) -> Result<Summary, String> {
    use excel::{Cell, Sheet};
    let data = store::load();
    let list_name = |id: &str| data.lists.iter().find(|l| l.id == id).map(|l| l.name.clone()).unwrap_or_default();
    let mut rows = vec![["순번", "목록", "등기번호", "수취인", "메모", "등록일시"].iter().map(|s| Cell::Text(s.to_string())).collect::<Vec<_>>()];
    let mut tracks = BTreeMap::new();
    for no in &rgists {
        let Some(i) = data.items.iter().find(|i| &i.rgist == no) else { continue };
        let n = rows.len();
        rows.push(vec![
            Cell::Num(n as f64),
            Cell::Text(list_name(&i.list)),
            Cell::Text(i.rgist.clone()),
            Cell::Text(i.receiver.clone()),
            Cell::Text(i.memo.clone()),
            Cell::Text(i.added_at.clone()),
        ]);
        let t = i.last.clone().unwrap_or_else(|| epost::Track {
            rgist: i.rgist.clone(),
            error: "아직 조회하지 않았습니다".into(),
            stage: epost::Stage::Error,
            ..Default::default()
        });
        tracks.insert(n, t);
    }
    let sheet = Sheet { name: "등기목록".into(), rows, header: Some(0), col: 2 };
    excel::write_result(&sheet, &tracks, &PathBuf::from(path))
}

/// 탐색기에서 파일을 골라 보여 준다.
#[tauri::command]
fn reveal(path: String) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn();
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            // 지난번 창 크기·위치·최대화 상태로 되돌린다(플러그인이 저장한 것)
            use tauri::Manager;
            use tauri_plugin_window_state::{StateFlags, WindowExt};
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.restore_state(StateFlags::all());
            }
            // Windows 알림이 뜨려면 앱 ID를 단 시작 메뉴 바로가기가 있어야 한다(shortcut.rs)
            crate::shortcut::ensure(&app.config().identifier, "등기 우편 추적");
            Ok(())
        })
        .manage(Lock::default())
        .invoke_handler(tauri::generate_handler![
            get_info,
            set_key,
            clear_key,
            get_data,
            add_items,
            remove_items,
            move_items,
            update_item,
            set_memo,
            create_list,
            rename_list,
            delete_list,
            set_select,
            set_auto,
            refresh,
            batch,
            peek_excel,
            import_excel,
            make_template,
            export_items,
            reveal
        ])
        .run(tauri::generate_context!())
        .expect("화면을 열지 못했습니다");
}
