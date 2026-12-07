pub mod api;
pub mod excel;
pub mod store;
pub mod tracker;

/// 현재 시각 (로컬) "YYYY-MM-DD HH:MM:SS"
pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
