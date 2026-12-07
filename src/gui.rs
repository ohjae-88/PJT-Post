//! 등기우편 배송조회 GUI
//! - 엑셀(우체국 발송내역 / 기본 양식) 등록 → 여러 리스트 관리
//! - [업데이트] 일괄 조회 → 상단 현황 + 변경 내역 표시


use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use post_tracker::api::{Client, TrackInfo, split_status};
use post_tracker::excel;
use post_tracker::store::Store;
use post_tracker::tracker::{self, Category};
use post_tracker::now_string;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("등기우편 배송조회")
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "등기우편 배송조회",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
}

/// 한글 표시를 위해 Windows 기본 글꼴(맑은 고딕) 사용
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for p in [r"C:\Windows\Fonts\malgun.ttf", r"C:\Windows\Fonts\gulim.ttc"] {
        if let Ok(bytes) = std::fs::read(p) {
            fonts.font_data.insert("kr".into(), Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().insert(0, "kr".into());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn cat_color(c: Category) -> Color32 {
    match c {
        Category::Delivered => Color32::from_rgb(0x2E, 0x9E, 0x4F),
        Category::InProgress => Color32::from_rgb(0x2F, 0x7E, 0xD8),
        Category::Problem => Color32::from_rgb(0xE0, 0x8A, 0x1E),
        Category::Error => Color32::from_rgb(0xD6, 0x45, 0x45),
        Category::NotQueried => Color32::GRAY,
    }
}

struct Job {
    list_id: u64,
    total: usize,
    progress: Arc<AtomicUsize>,
    rx: mpsc::Receiver<Vec<Result<TrackInfo, String>>>,
}

enum Action {
    AddFiles,
    DownloadTemplate,
    Select(u64),
    Update(u64),
    Export(u64),
    AskDelete(u64),
    Delete(u64),
    Detail(u64, String),
    OpenKey,
    SaveKey,
}

/// 검증용 환경변수 훅 (일반 사용 시에는 모두 비활성)
/// - POST_TRACKER_DATA: 데이터 파일 경로 지정
/// - POST_TRACKER_IMPORT / POST_TRACKER_LIMIT: 시작 시 엑셀 등록(리스트가 없을 때)
/// - POST_TRACKER_AUTOUPDATE=1: 시작 시 업데이트 실행
/// - POST_TRACKER_DETAIL=1: 첫 번째 건 상세 창 열기
/// - POST_TRACKER_SCREENSHOT: 화면을 BMP로 저장하고 종료
#[derive(Default)]
struct Hooks {
    shot: Option<PathBuf>,
    auto_update: bool,
    detail: bool,
    frames: u32,
    started: bool,
    shot_requested: bool,
    shot_done: Arc<std::sync::atomic::AtomicBool>,
}

fn save_bmp(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let [w, h] = img.size;
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(h as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let p = img.pixels[y * w + x];
            b.extend_from_slice(&[p.b(), p.g(), p.r()]);
        }
        b.extend(std::iter::repeat_n(0u8, row - w * 3));
    }
    std::fs::write(path, b)
}

struct App {
    hooks: Hooks,
    store: Store,
    path: PathBuf,
    env_key: Option<String>,
    selected: Option<u64>,
    job: Option<Job>,
    msg: Option<(String, bool)>,
    detail: Option<(u64, String)>,
    filter: Option<Category>,
    search: String,
    key_open: bool,
    key_input: String,
    delete_confirm: Option<u64>,
}

impl App {
    fn new() -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let path = env("POST_TRACKER_DATA").map(PathBuf::from).unwrap_or_else(Store::default_path);
        let (mut store, msg) = match Store::load(&path) {
            Ok(s) => (s, None),
            Err(e) => (Store::default(), Some((format!("{e:#}"), true))),
        };
        if let (Some(p), true) = (env("POST_TRACKER_IMPORT"), store.lists.is_empty()) {
            let p = PathBuf::from(p);
            if let Ok((fmt, mut items)) = excel::read_items(&p) {
                if let Some(n) = env("POST_TRACKER_LIMIT").and_then(|n| n.parse().ok()) {
                    items.truncate(n);
                }
                let name = p.file_stem().unwrap().to_string_lossy().into_owned();
                store.add_list(name, p.display().to_string(), fmt, items, &now_string());
                let _ = store.save(&path);
            }
        }
        let hooks = Hooks {
            shot: env("POST_TRACKER_SCREENSHOT").map(PathBuf::from),
            auto_update: env("POST_TRACKER_AUTOUPDATE").is_some(),
            detail: env("POST_TRACKER_DETAIL").is_some(),
            ..Default::default()
        };
        let env_key = tracker::load_service_key();
        let selected = store.lists.first().map(|l| l.id);
        let key_open = store.service_key.is_none() && env_key.is_none();
        App {
            hooks,
            store,
            path,
            env_key,
            selected,
            job: None,
            msg,
            detail: None,
            filter: None,
            search: String::new(),
            key_open,
            key_input: String::new(),
            delete_confirm: None,
        }
    }

    fn service_key(&self) -> Option<String> {
        self.store.service_key.clone().or_else(|| self.env_key.clone())
    }

    fn save(&mut self) {
        if let Err(e) = self.store.save(&self.path) {
            self.msg = Some((format!("저장 실패: {e:#}"), true));
        }
    }

    fn import(&mut self, paths: Vec<PathBuf>) {
        let mut ok = Vec::new();
        let mut errs = Vec::new();
        for p in paths {
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "목록".into());
            match excel::read_items(&p) {
                Ok((fmt, items)) => {
                    let n = items.len();
                    let id = self.store.add_list(name.clone(), p.display().to_string(), fmt, items, &now_string());
                    self.selected = Some(id);
                    ok.push(format!("{name} ({}, {n}건)", fmt.label()));
                }
                Err(e) => errs.push(format!("{name}: {e:#}")),
            }
        }
        if !ok.is_empty() {
            self.save();
            self.filter = None;
        }
        self.msg = Some(if errs.is_empty() {
            (format!("등록 완료: {}", ok.join(", ")), false)
        } else {
            (format!("등록 실패 — {}", errs.join(" / ")), true)
        });
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        match job.rx.try_recv() {
            Ok(results) => {
                let id = job.list_id;
                self.job = None;
                if let Some(l) = self.store.get_mut(id) {
                    l.apply_results(results, &now_string());
                    let u = l.last_update.as_ref().unwrap();
                    let mut m = format!("업데이트 완료: 변경 {}건", u.changes.len());
                    if u.first_checked > 0 {
                        m += &format!(", 최초 조회 {}건", u.first_checked);
                    }
                    if u.failed > 0 {
                        m += &format!(", 실패 {}건", u.failed);
                    }
                    let err = u.failed == l.entries.len();
                    self.msg = Some((m, err));
                }
                self.save();
            }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(150)),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.job = None;
                self.msg = Some(("조회 작업이 비정상 종료되었습니다".into(), true));
            }
        }
    }

    fn run(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            Action::AddFiles => {
                if let Some(files) = rfd::FileDialog::new()
                    .set_title("등기 목록 엑셀 선택 (우체국 발송내역 / 기본 양식)")
                    .add_filter("Excel", &["xlsx", "xls"])
                    .pick_files()
                {
                    self.import(files);
                }
            }
            Action::DownloadTemplate => {
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name("등기목록_기본양식.xlsx")
                    .add_filter("Excel", &["xlsx"])
                    .save_file()
                {
                    self.msg = Some(match excel::write_template(&p) {
                        Ok(()) => (format!("기본 양식 저장: {}", p.display()), false),
                        Err(e) => (format!("{e:#}"), true),
                    });
                }
            }
            Action::Select(id) => {
                if self.selected != Some(id) {
                    self.selected = Some(id);
                    self.filter = None;
                    self.search.clear();
                }
            }
            Action::Update(id) => {
                if self.job.is_some() {
                    return;
                }
                let Some(key) = self.service_key() else {
                    self.key_open = true;
                    self.msg = Some(("서비스키를 먼저 입력하세요".into(), true));
                    return;
                };
                let Some(l) = self.store.get(id) else { return };
                let regs: Vec<String> = l.entries.iter().map(|e| e.item.regi_no.clone()).collect();
                let total = regs.len();
                let progress = Arc::new(AtomicUsize::new(0));
                let (tx, rx) = mpsc::channel();
                let (p, ctx2) = (progress.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let r = tracker::track_all(Arc::new(Client::new(&key)), regs, 8, p);
                    let _ = tx.send(r);
                    ctx2.request_repaint();
                });
                self.job = Some(Job { list_id: id, total, progress, rx });
                self.msg = None;
            }
            Action::Export(id) => {
                let Some(l) = self.store.get(id) else { return };
                let name = format!("{}_배송조회_{}.xlsx", l.name, chrono::Local::now().format("%Y%m%d_%H%M"));
                if let Some(p) = rfd::FileDialog::new().set_file_name(&name).add_filter("Excel", &["xlsx"]).save_file() {
                    self.msg = Some(match excel::write_results(&p, &l.export_rows()) {
                        Ok(()) => (format!("내보내기 완료: {}", p.display()), false),
                        Err(e) => (format!("{e:#}"), true),
                    });
                }
            }
            Action::AskDelete(id) => self.delete_confirm = Some(id),
            Action::Delete(id) => {
                self.delete_confirm = None;
                if self.job.as_ref().is_some_and(|j| j.list_id == id) {
                    self.msg = Some(("업데이트 중인 리스트는 삭제할 수 없습니다".into(), true));
                    return;
                }
                self.store.lists.retain(|l| l.id != id);
                if self.selected == Some(id) {
                    self.selected = self.store.lists.first().map(|l| l.id);
                }
                self.save();
            }
            Action::Detail(id, regi) => self.detail = Some((id, regi)),
            Action::OpenKey => {
                self.key_input = self.store.service_key.clone().unwrap_or_default();
                self.key_open = true;
            }
            Action::SaveKey => {
                let k = self.key_input.trim().to_string();
                self.store.service_key = if k.is_empty() { None } else { Some(k) };
                self.key_open = false;
                self.save();
                self.msg = Some((
                    if self.service_key().is_some() { "서비스키 저장됨".into() } else { "서비스키가 없습니다".into() },
                    self.service_key().is_none(),
                ));
            }
        }
    }

    // ───────────────────────── 화면 ─────────────────────────

    fn top_bar(&self, ui: &mut egui::Ui, act: &mut Vec<Action>) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading(RichText::new("📮 등기우편 배송조회").strong());
            ui.add_space(16.0);
            if ui.button(RichText::new("📂 엑셀 등록").size(15.0)).on_hover_text("우체국 발송내역 또는 기본 양식 엑셀 (창에 끌어다 놓아도 됩니다)").clicked() {
                act.push(Action::AddFiles);
            }
            if ui.button("📄 기본 양식 다운로드").clicked() {
                act.push(Action::DownloadTemplate);
            }
            if ui.button("🔑 서비스키").clicked() {
                act.push(Action::OpenKey);
            }
            if let Some((m, err)) = &self.msg {
                ui.add_space(12.0);
                let c = if *err { Color32::from_rgb(0xD6, 0x45, 0x45) } else { Color32::from_rgb(0x2E, 0x9E, 0x4F) };
                ui.label(RichText::new(m).color(c));
            }
        });
        ui.add_space(6.0);
    }

    fn side(&self, ui: &mut egui::Ui, act: &mut Vec<Action>) {
        ui.add_space(6.0);
        ui.label(RichText::new(format!("등록된 리스트 ({})", self.store.lists.len())).strong());
        ui.separator();
        if self.store.lists.is_empty() {
            ui.label("[📂 엑셀 등록]으로\n리스트를 추가하세요.");
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for l in &self.store.lists {
                let sel = self.selected == Some(l.id);
                let counts = l.counts();
                let total = l.entries.len();
                let done = counts[&Category::Delivered];
                ui.horizontal(|ui| {
                    let r = ui.selectable_label(sel, RichText::new(&l.name).strong());
                    if r.clicked() {
                        act.push(Action::Select(l.id));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("🗑").on_hover_text("리스트 삭제").clicked() {
                            act.push(Action::AskDelete(l.id));
                        }
                    });
                });
                let sub = match &l.last_update {
                    Some(u) => format!("{} · {total}건 · 완료 {done} · {}", l.format.label(), &u.at[..16.min(u.at.len())]),
                    None => format!("{} · {total}건 · 미조회", l.format.label()),
                };
                ui.label(RichText::new(sub).small().weak());
                if self.job.as_ref().is_some_and(|j| j.list_id == l.id) {
                    ui.label(RichText::new("⏳ 업데이트 중…").small().color(cat_color(Category::InProgress)));
                }
                ui.add_space(4.0);
                ui.separator();
            }
        });
    }

    fn main_view(&mut self, ui: &mut egui::Ui, act: &mut Vec<Action>) {
        let Some(id) = self.selected else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("엑셀 파일을 이 창에 끌어다 놓거나 [📂 엑셀 등록]을 누르세요.\n\n지원 양식: 우체국 등기우편 발송내역 / 기본 양식").size(16.0));
            });
            return;
        };
        let Some(l) = self.store.get(id) else { return };
        let running = self.job.as_ref().filter(|j| j.list_id == id);
        let busy = self.job.is_some();

        // 제목 + 버튼
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading(RichText::new(&l.name).strong());
            ui.label(RichText::new(format!("[{}]", l.format.label())).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("📤 엑셀 내보내기").clicked() {
                    act.push(Action::Export(id));
                }
                let upd = egui::Button::new(RichText::new("🔄 업데이트").size(17.0).strong()).min_size(egui::vec2(120.0, 32.0));
                if ui.add_enabled(!busy, upd).clicked() {
                    act.push(Action::Update(id));
                }
            });
        });
        ui.label(RichText::new(format!("원본: {}  ·  등록: {}", l.source, l.created_at)).small().weak());

        if let Some(j) = running {
            let n = j.progress.load(Ordering::SeqCst);
            ui.add(egui::ProgressBar::new(n as f32 / j.total.max(1) as f32).text(format!("조회 중… {n} / {}", j.total)).animate(true));
        }
        ui.add_space(6.0);

        // ── 현황 ──
        let counts = l.counts();
        let total = l.entries.len();
        egui::Frame::group(ui.style()).inner_margin(10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // 증감은 이전에 조회한 적이 있는 업데이트에서만 표시 (최초 조회 제외)
            let prev = l
                .last_update
                .as_ref()
                .filter(|u| u.before_counts.get(Category::NotQueried.label()).copied().unwrap_or(0) < total);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("총 {total}건 중")).size(19.0).strong());
                let shown: Vec<Category> = Category::ALL
                    .into_iter()
                    .filter(|c| counts[c] > 0 || matches!(c, Category::Delivered | Category::InProgress))
                    .collect();
                for (i, c) in shown.into_iter().enumerate() {
                    let n = counts[&c];
                    if i > 0 {
                        ui.label(RichText::new("·").size(19.0).weak());
                    }
                    let delta = prev
                        .and_then(|u| u.before_counts.get(c.label()))
                        .map(|b| n as i64 - *b as i64)
                        .filter(|d| *d != 0);
                    let mut text = format!("{} {n}건", c.label());
                    if let Some(d) = delta {
                        text += &format!(" ({d:+})");
                    }
                    let sel = self.filter == Some(c);
                    let r = ui
                        .selectable_label(sel, RichText::new(text).size(19.0).strong().color(cat_color(c)))
                        .on_hover_text("클릭하면 목록을 이 상태로 거릅니다");
                    if r.clicked() {
                        self.filter = if sel { None } else { Some(c) };
                    }
                }
            });
            let done = counts[&Category::Delivered];
            ui.add(
                egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                    .fill(cat_color(Category::Delivered))
                    .text(format!("배달완료율 {:.1}%", done as f32 * 100.0 / total.max(1) as f32)),
            );
            match &l.last_update {
                Some(u) => ui.label(RichText::new(format!("마지막 업데이트: {}", u.at)).weak()),
                None => ui.label(RichText::new("아직 조회하지 않았습니다. [🔄 업데이트]를 누르세요.").weak()),
            };
        });

        // ── 업데이트로 변경된 내역 ──
        let changed: HashSet<&str> = l
            .last_update
            .as_ref()
            .map(|u| u.changes.iter().map(|c| c.regi_no.as_str()).collect())
            .unwrap_or_default();
        if let Some(u) = &l.last_update {
            ui.add_space(4.0);
            egui::CollapsingHeader::new(RichText::new(format!("🔔 업데이트되어 변경된 내역 ({}건)", u.changes.len())).strong().size(15.0))
                .id_salt(("changes", id))
                .default_open(true)
                .show(ui, |ui| {
                    if u.changes.is_empty() {
                        let t = if u.first_checked > 0 {
                            format!("최초 조회 {}건 — 비교할 이전 내역이 없습니다. 다음 업데이트부터 변경 내역이 표시됩니다.", u.first_checked)
                        } else {
                            "이전 업데이트 대비 변경된 건이 없습니다.".into()
                        };
                        ui.label(RichText::new(t).weak());
                        return;
                    }
                    egui::ScrollArea::vertical().id_salt(("chg_scroll", id)).max_height(190.0).show(ui, |ui| {
                        egui::Grid::new(("chg_grid", id)).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                            for h in ["연번", "등기번호", "수취인", "이전 단계", "", "최종처리단계", "처리상세", "처리일시", "처리위치"] {
                                ui.label(RichText::new(h).strong());
                            }
                            ui.end_row();
                            for c in &u.changes {
                                ui.label(&c.seq);
                                if ui.link(&c.regi_no).clicked() {
                                    act.push(Action::Detail(id, c.regi_no.clone()));
                                }
                                ui.label(&c.receiver);
                                ui.label(RichText::new(format!("{} ({})", c.before.state, c.before.datetime)).weak());
                                ui.label("→");
                                let cc = l.entries.iter().find(|e| e.item.regi_no == c.regi_no).map(|e| e.category()).unwrap_or(Category::InProgress);
                                ui.label(RichText::new(&c.after.state).strong().color(cat_color(cc)));
                                ui.label(&c.after.detail);
                                ui.label(&c.after.datetime);
                                ui.label(&c.after.location);
                                ui.end_row();
                            }
                        });
                    });
                });
        }

        // ── 목록 ──
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("🔍");
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("등기번호 / 수취인 / 우편번호 검색").desired_width(260.0));
            if let Some(f) = self.filter {
                ui.label(RichText::new(format!("필터: {}", f.label())).color(cat_color(f)));
                if ui.small_button("✖ 필터 해제").clicked() {
                    self.filter = None;
                }
            }
        });
        let q = self.search.trim().to_string();
        let rows: Vec<usize> = l
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.filter.is_none_or(|f| e.category() == f))
            .filter(|(_, e)| {
                q.is_empty() || e.item.regi_no.contains(&q) || e.item.receiver.contains(&q) || e.item.zip.contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        ui.label(RichText::new(format!("{}건 표시 · 행을 클릭하면 상세 이력 · 강조된 행은 이번 업데이트로 변경된 건", rows.len())).small().weak());

        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(egui::Sense::click())
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::initial(44.0))
            .column(Column::initial(118.0))
            .column(Column::initial(70.0))
            .column(Column::initial(62.0))
            .column(Column::initial(96.0))
            .column(Column::initial(250.0).clip(true))
            .column(Column::initial(122.0))
            .column(Column::initial(120.0).clip(true))
            .column(Column::remainder().clip(true))
            .header(24.0, |mut h| {
                for t in ["연번", "등기번호", "수취인", "우편번호", "최종처리단계", "처리상세", "최종처리일시", "처리위치", "비고"] {
                    h.col(|ui| {
                        ui.strong(t);
                    });
                }
            })
            .body(|body| {
                body.rows(24.0, rows.len(), |mut row| {
                    let e = &l.entries[rows[row.index()]];
                    let cat = e.category();
                    let step = e.last_step().unwrap_or_default();
                    row.set_selected(changed.contains(e.item.regi_no.as_str()));
                    row.col(|ui| {
                        ui.label(&e.item.seq);
                    });
                    row.col(|ui| {
                        ui.label(&e.item.regi_no);
                    });
                    row.col(|ui| {
                        ui.label(&e.item.receiver);
                    });
                    row.col(|ui| {
                        ui.label(&e.item.zip);
                    });
                    row.col(|ui| {
                        let t = match cat {
                            Category::Error if step.state.is_empty() => "조회실패".to_string(),
                            Category::NotQueried => "미조회".to_string(),
                            _ => step.state.clone(),
                        };
                        let r = ui.label(RichText::new(t).strong().color(cat_color(cat)));
                        if let Some(err) = &e.error {
                            r.on_hover_text(format!("최근 조회 실패: {err}"));
                        }
                    });
                    row.col(|ui| {
                        ui.label(&step.detail);
                    });
                    row.col(|ui| {
                        ui.label(&step.datetime);
                    });
                    row.col(|ui| {
                        ui.label(&step.location);
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(e.error.as_deref().unwrap_or(&e.item.note)).weak());
                    });
                    if row.response().clicked() {
                        act.push(Action::Detail(id, e.item.regi_no.clone()));
                    }
                });
            });
    }

    fn windows(&mut self, ctx: &egui::Context, act: &mut Vec<Action>) {
        // 상세 이력
        if let Some((id, regi)) = self.detail.clone() {
            let mut open = true;
            let entry = self.store.get(id).and_then(|l| l.entries.iter().find(|e| e.item.regi_no == regi));
            egui::Window::new(format!("상세 이력 — {regi}"))
                .open(&mut open)
                .default_width(760.0)
                .collapsible(false)
                .show(ctx, |ui| {
                    let Some(e) = entry else {
                        ui.label("항목을 찾을 수 없습니다");
                        return;
                    };
                    ui.label(format!("수취인: {}   우편번호: {}   비고: {}", e.item.receiver, e.item.zip, e.item.note));
                    if let Some(err) = &e.error {
                        ui.label(RichText::new(format!("최근 조회 실패: {err}")).color(cat_color(Category::Error)));
                    }
                    let Some(t) = &e.info else {
                        ui.label("조회 결과가 없습니다. [🔄 업데이트]를 누르세요.");
                        return;
                    };
                    ui.label(format!("보낸분: {} ({})   받는분: {} ({})", t.sender_name, t.sender_date, t.receive_name, t.receive_date));
                    ui.label(RichText::new(format!("배달상태: {}", t.track_state)).strong().color(cat_color(e.category())));
                    if let Some(c) = &e.checked_at {
                        ui.label(RichText::new(format!("확인 시각: {c}")).small().weak());
                    }
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        egui::Grid::new("detail_grid").striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                            for h in ["처리일자", "처리시간", "처리상태", "처리상세", "처리위치", "비고"] {
                                ui.label(RichText::new(h).strong());
                            }
                            ui.end_row();
                            for ev in &t.events {
                                let (s, d) = split_status(&ev.status);
                                ui.label(&ev.date);
                                ui.label(&ev.time);
                                ui.label(RichText::new(s).strong());
                                ui.label(d);
                                ui.label(&ev.location);
                                ui.label(RichText::new(&ev.remark).small());
                                ui.end_row();
                            }
                        });
                    });
                });
            if !open {
                self.detail = None;
            }
        }

        // 서비스키
        if self.key_open {
            let mut open = true;
            egui::Window::new("🔑 서비스키 설정").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label("공공데이터포털(data.go.kr) '우체국 종적조회' 서비스키 (Encoding/Decoding 모두 가능)");
                let src = if self.store.service_key.is_some() {
                    "현재: 이 화면에서 입력한 키 사용"
                } else if self.env_key.is_some() {
                    "현재: .env 파일의 키 사용 (여기에 입력하면 이 키가 우선)"
                } else {
                    "현재: 서비스키 없음"
                };
                ui.label(RichText::new(src).weak());
                ui.add(egui::TextEdit::singleline(&mut self.key_input).password(true).desired_width(460.0).hint_text("서비스키 붙여넣기 (비우고 저장하면 .env 키 사용)"));
                ui.horizontal(|ui| {
                    if ui.button("저장").clicked() {
                        act.push(Action::SaveKey);
                    }
                });
            });
            if !open {
                self.key_open = false;
            }
        }

        // 삭제 확인
        if let Some(id) = self.delete_confirm {
            let name = self.store.get(id).map(|l| l.name.clone()).unwrap_or_default();
            egui::Window::new("리스트 삭제").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(format!("'{name}' 리스트와 조회 기록을 삭제할까요? (원본 엑셀 파일은 지워지지 않습니다)"));
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("삭제").color(cat_color(Category::Error))).clicked() {
                        act.push(Action::Delete(id));
                    }
                    if ui.button("취소").clicked() {
                        self.delete_confirm = None;
                    }
                });
            });
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_job(&ctx);

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect());
        if !dropped.is_empty() {
            self.import(dropped);
        }

        let mut act = Vec::new();
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui, &mut act));
        egui::Panel::left("lists").resizable(true).default_size(270.0).show(ui, |ui| self.side(ui, &mut act));
        egui::CentralPanel::default().show(ui, |ui| self.main_view(ui, &mut act));
        self.windows(&ctx, &mut act);
        self.run_hooks(&ctx, &mut act);
        for a in act {
            self.run(a, &ctx);
        }
    }
}

impl App {
    fn run_hooks(&mut self, ctx: &egui::Context, act: &mut Vec<Action>) {
        let h = &mut self.hooks;
        if h.shot.is_none() && !h.auto_update && !h.detail {
            return;
        }
        h.frames += 1;
        ctx.request_repaint_after(Duration::from_millis(50));
        if h.frames == 3 {
            if let Some(id) = self.selected {
                if h.auto_update {
                    act.push(Action::Update(id));
                }
                if h.detail {
                    if let Some(e) = self.store.get(id).and_then(|l| l.entries.first()) {
                        act.push(Action::Detail(id, e.item.regi_no.clone()));
                    }
                }
            }
            h.started = true;
        }
        if h.shot_done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if let Some(path) = h.shot.clone() {
            if h.started && self.job.is_none() && h.frames > 15 && !h.shot_requested {
                h.shot_requested = true;
                let done = h.shot_done.clone();
                let ctx2 = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let _ = save_bmp(&path, &img);
                    done.store(true, Ordering::SeqCst);
                    ctx2.request_repaint();
                });
            }
        }
    }
}
