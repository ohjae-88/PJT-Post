//! Windows 알림이 뜨게 하는 시작 메뉴 바로가기.
//!
//! 설치 없이 exe만 실행하면 Windows는 알림을 보낸 앱(앱 ID)을 모른다며 화면에 띄우지 않는다.
//! 시작 메뉴에 이 exe를 가리키고 앱 ID(tauri.conf.json의 identifier)를 단 바로가기가 있어야 알림이 뜬다.
//! 켤 때마다 확인해서, 없거나 exe 위치가 바뀌었으면 새로 만든다.

#[cfg(windows)]
pub fn ensure(app_id: &str, name: &str) {
    let (app_id, name) = (app_id.to_string(), name.to_string());
    // 화면 스레드의 COM 설정과 섞이지 않게 따로 돈다
    std::thread::spawn(move || {
        if let Err(e) = imp::ensure(&app_id, &name) {
            eprintln!("시작 메뉴 바로가기를 만들지 못했습니다: {e}");
        }
    });
}

#[cfg(not(windows))]
pub fn ensure(_app_id: &str, _name: &str) {}

#[cfg(windows)]
mod imp {
    use std::path::{Path, PathBuf};
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    pub fn ensure(app_id: &str, name: &str) -> windows::core::Result<()> {
        let Ok(exe) = std::env::current_exe() else { return Ok(()) };
        // 개발 빌드(target\debug·release)는 플러그인이 앱 ID 없이 알림을 보내므로 바로가기가 필요 없다
        let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        if dir.ends_with("target/debug") || dir.ends_with("target/release") {
            return Ok(());
        }
        let Some(appdata) = std::env::var_os("APPDATA") else { return Ok(()) };
        let lnk: PathBuf = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs").join(format!("{name}.lnk"));

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;

            // 이미 이 exe를 가리키고 있으면 그대로 둔다
            if lnk.exists() && file.Load(&HSTRING::from(lnk.as_path()), STGM_READ).is_ok() {
                let mut buf = [0u16; 1024];
                if link.GetPath(&mut buf, std::ptr::null_mut(), 0).is_ok() {
                    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    let cur = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
                    if same_file(&cur, &exe) {
                        return Ok(());
                    }
                }
            }

            link.SetPath(&HSTRING::from(exe.as_path()))?;
            link.SetWorkingDirectory(&HSTRING::from(dir.as_path()))?;
            link.SetDescription(&HSTRING::from(name))?;

            // 앱 ID(System.AppUserModel.ID)를 단다. 문자열은 이 함수 안에서만 쓰므로 직접 붙든다.
            let mut wide: Vec<u16> = app_id.encode_utf16().chain(std::iter::once(0)).collect();
            let pv = PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_LPWSTR,
                        Anonymous: PROPVARIANT_0_0_0 { pwszVal: PWSTR(wide.as_mut_ptr()) },
                        ..Default::default()
                    }),
                },
            };
            let store: IPropertyStore = link.cast()?;
            store.SetValue(&PKEY_AppUserModel_ID, &pv)?;
            store.Commit()?;
            drop(wide);

            file.Save(&HSTRING::from(lnk.as_path()), true)?;
        }
        Ok(())
    }

    fn same_file(a: &Path, b: &Path) -> bool {
        match (a.canonicalize(), b.canonicalize()) {
            (Ok(x), Ok(y)) => x == y,
            _ => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        }
    }
}
