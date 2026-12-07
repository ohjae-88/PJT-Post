fn main() {
    // 배포판에 넣을 기본 서비스키: 프로젝트 폴더의 service-key.txt(한 줄). 없으면 넣지 않는다.
    // 이 파일은 저장소에 올리지 않는다(.gitignore).
    let key_file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../service-key.txt");
    println!("cargo:rerun-if-changed={}", key_file.display());
    if let Ok(k) = std::fs::read_to_string(&key_file) {
        let k = k.trim();
        if !k.is_empty() {
            println!("cargo:rustc-env=POST_BUILTIN_KEY={k}");
        }
    }
    tauri_build::build()
}
