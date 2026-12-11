// The data folder (vault.rs's, moved here so every part finds the same one: the core's vault and settings, game
// stats, the pictures kept, the interface's own choices), and %LOCALAPPDATA% (the core's base.rs).
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

static DATA_DIR: LazyLock<PathBuf> = LazyLock::new(resolve_data_dir);

/// %LOCALAPPDATA%\Bloxkeep by default, apart from the program (%LOCALAPPDATA%\BloxkeepApp, which uninstalling
/// deletes), so accounts survive an uninstall. The portable zip, or a "data" folder next to the exe, keeps data beside
/// the app; BLOXKEEP_DATA overrides all of these.
pub fn data_dir() -> &'static Path {
    &DATA_DIR
}

/// The data folder set with BLOXKEEP_DATA (or its old name), or None.
pub fn data_dir_variable() -> Option<String> {
    let custom = std::env::var("BLOXKEEP_DATA").ok().or_else(|| std::env::var("ROBLOXMANAGER_DATA").ok())?;
    if custom.is_empty() { None } else { Some(custom) }
}

fn resolve_data_dir() -> PathBuf {
    if let Some(custom) = data_dir_variable() {
        return PathBuf::from(custom);
    }
    // The portable zip keeps the app in "<folder>\current", which every update replaces; data sits beside it.
    // (AppContext.BaseDirectory: the program's own folder.)
    let app_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)).unwrap_or_default();
    if file_name(&app_dir).eq_ignore_ascii_case("current") {
        if let Some(root) = app_dir.parent() {
            if root.join(".portable").is_file() {
                return root.join("data");
            }
        }
    }
    let portable = app_dir.join("data");
    if portable.is_dir() {
        return portable;
    }
    let local = local_app_data();
    let dir = local.join("Bloxkeep");
    copy_from_old_name(&local.join("RobloxManager"), &dir);
    dir
}

/// Early builds were called "Roblox Manager"; carry their vault over once (the old copy is left in place).
fn copy_from_old_name(old_dir: &Path, new_dir: &Path) {
    // Start with an empty vault rather than failing to start.
    let _ = (|| -> std::io::Result<()> {
        if new_dir.join("vault.rmv").is_file() || !old_dir.join("vault.rmv").is_file() {
            return Ok(());
        }
        fs::create_dir_all(new_dir)?;
        for name in ["vault.rmv", "vault.rmv.bak", "prefs.json"] {
            let source = old_dir.join(name);
            let target = new_dir.join(name);
            if source.is_file() {
                // File.Copy(…, overwrite: false): an existing file is an error, not overwritten.
                if target.exists() {
                    return Err(std::io::Error::from_raw_os_error(windows_sys::Win32::Foundation::ERROR_FILE_EXISTS as i32));
                }
                fs::copy(&source, &target)?;
            }
        }
        Ok(())
    })();
}

/// Environment.GetFolderPath(LocalApplicationData): %LOCALAPPDATA%, else the known folder Windows keeps for it, so a
/// process started without that variable still finds the data instead of a folder relative to wherever it runs.
pub fn local_app_data() -> std::path::PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return local.into();
    }
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};
    let mut path: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: FOLDERID_LocalAppData is a valid known-folder id; `path` receives a CoTaskMemAlloc'd string freed below.
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, std::ptr::null_mut(), &mut path) };
    let mut text = std::ffi::OsString::new();
    if hr >= 0 && !path.is_null() {
        use std::os::windows::ffi::OsStringExt;
        // SAFETY: `path` is a NUL-terminated wide string from the call above.
        text = unsafe {
            let mut n = 0usize;
            while *path.add(n) != 0 {
                n += 1;
            }
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, n))
        };
    }
    if !path.is_null() {
        // SAFETY: freed once, as SHGetKnownFolderPath asks (even when it failed).
        unsafe { CoTaskMemFree(path as *const std::ffi::c_void) };
    }
    text.into()
}

/// Where a part keeps what it writes beside the data: BLOXKEEP_KEPT (a hidden shot's own folder, so a shot never
/// touches real data), else the data folder.
pub fn kept_or_data() -> PathBuf {
    std::env::var_os("BLOXKEEP_KEPT").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| data_dir().to_path_buf())
}
