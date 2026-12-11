//! Roblox's own files told apart from ones another program changed (their Authenticode signer), and Roblox's installer
//! fetched for a PC that has no Roblox Bloxkeep can open.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use windows_sys::Win32::Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows_sys::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE,
    WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT, WTD_REVOKE_NONE, WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};

use crate::core::base::{Cancel, Fail, Res};
use crate::core::roblox_installs::{dir_name, file_name};
use crate::core::{log, roblox_api};

/// The signer of Roblox's client, its installer and its launcher.
pub const ROBLOX_SIGNER: &str = "Roblox Corporation";
/// The file has no signature (WinVerifyTrust).
const TRUST_E_NOSIGNATURE: i32 = 0x800B_0100_u32 as i32;
/// The file was changed after it was signed.
const TRUST_E_BAD_DIGEST: i32 = 0x8009_6010_u32 as i32;
/// The signature isn't valid for this file (another program's signature pasted in, say).
const TRUST_E_SUBJECT_FORM_UNKNOWN: i32 = 0x800B_0003_u32 as i32;
const CRYPT_E_FILE_ERROR: i32 = 0x8009_2003_u32 as i32;

/// WinVerifyTrust's answer for the file's own (embedded) signature, 0 when trusted, and the name on the signer's
/// certificate it checked (read from its own state, never from the file's unchecked certificates). `online`: revocation
/// asked of the network for the whole chain but its root (a file just downloaded); off, nothing goes on the network.
fn trust(path: &str, online: bool) -> (i32, Option<String>) {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut file = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: wide.as_ptr(), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: if online { WTD_REVOKE_WHOLECHAIN } else { WTD_REVOKE_NONE },
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: if online { WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT } else { WTD_CACHE_ONLY_URL_RETRIEVAL },
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // No window to ask anything in: never any UI.
    let hwnd = INVALID_HANDLE_VALUE as HWND;
    // SAFETY: `data` points at `file`, whose path is the live NUL-terminated `wide`; all three outlive both calls. The
    // signer read in between belongs to the state the first call left in `data`, used before the second call frees it.
    unsafe {
        let status = WinVerifyTrust(hwnd, &mut action, (&raw mut data).cast());
        let name = if status == 0 { signer_of_state(data.hWVTStateData) } else { None };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(hwnd, &mut action, (&raw mut data).cast());
        (status, name)
    }
}

/// The first signer's certificate name from a verify call's state.
///
/// # Safety
/// `state` is the live state of a WTD_STATEACTION_VERIFY call, not yet closed.
unsafe fn signer_of_state(state: HANDLE) -> Option<String> {
    // SAFETY: see the contract; each pointer is checked before it is read. CertGetNameStringW's first call asks only
    // the length (with its NUL), the second writes at most that many characters.
    unsafe {
        let prov = WTHelperProvDataFromStateData(state);
        if prov.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(prov, 0, 0, 0);
        if signer.is_null() {
            return None;
        }
        let cert = WTHelperGetProvCertFromChain(signer, 0);
        if cert.is_null() || (*cert).pCert.is_null() {
            return None;
        }
        let n = CertGetNameStringW((*cert).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), std::ptr::null_mut(), 0);
        let mut name = vec![0u16; n.max(1) as usize];
        let written = CertGetNameStringW((*cert).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), name.as_mut_ptr(), name.len() as u32);
        name.truncate(written.saturating_sub(1) as usize);
        Some(String::from_utf16_lossy(&name)).filter(|n| !n.is_empty())
    }
}

/// Answers kept per file as it is (its size and last write): reading a 137 MB client takes about a second.
static SIGNED: LazyLock<Mutex<HashMap<(String, u64, Option<SystemTime>), bool>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn file_key(exe: &str) -> Option<(String, u64, Option<SystemTime>)> {
    let meta = std::fs::metadata(exe).ok()?;
    Some((exe.to_lowercase(), meta.len(), meta.modified().ok()))
}

/// Already known to be another program's file in Roblox's name: no signature, changed after Roblox signed it, or signed
/// by someone else (cheat tools put their own client in Roblox's place). Never reads the file: an answer
/// `check_roblox_file` gave before, so it costs nothing on any thread; a file not checked yet counts as Roblox's.
pub fn known_not_roblox(exe: &str) -> bool {
    let Some(key) = file_key(exe) else { return false };
    SIGNED.lock().unwrap_or_else(|e| e.into_inner()).get(&key).is_some_and(|ok| !ok)
}

/// Whether a Roblox file (RobloxPlayerBeta.exe, its launcher or installer) is Roblox's own, kept for `known_not_roblox`.
/// Reads the whole file (about a second for the client): on a worker only. Only a clear answer counts against a file
/// (none, a changed one, another signer): a PC that can't check signatures at all (its root certificates out of date,
/// say) still opens its Roblox, and says so once.
pub fn check_roblox_file(exe: &str) -> bool {
    let Some(key) = file_key(exe) else { return true };
    if let Some(known) = SIGNED.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return *known;
    }
    let (status, name) = trust(exe, false);
    let ok = match status {
        0 => name.as_deref().is_none_or(|n| n == ROBLOX_SIGNER),
        TRUST_E_NOSIGNATURE | TRUST_E_BAD_DIGEST | TRUST_E_SUBJECT_FORM_UNKNOWN => false,
        // The file couldn't be read now (open elsewhere, say): asked again next time.
        CRYPT_E_FILE_ERROR => return true,
        other => {
            log::note(&format!(
                "Roblox installs: {} in {} couldn't be checked for Roblox's signature (0x{:08X}); used as it is.",
                file_name(exe),
                file_name(&dir_name(exe).unwrap_or_default()),
                other as u32
            ));
            true
        }
    };
    if !ok {
        log::note(&format!(
            "Roblox installs: {} in {} isn't Roblox's own ({}); it isn't used.",
            file_name(exe),
            file_name(&dir_name(exe).unwrap_or_default()),
            match (status, name.as_deref()) {
                (0, Some(n)) => format!("signed by \"{n}\""),
                (TRUST_E_NOSIGNATURE, _) => "no signature".to_string(),
                (TRUST_E_BAD_DIGEST, _) => "changed after Roblox signed it".to_string(),
                _ => "its signature isn't for this file".to_string(),
            }
        ));
    }
    SIGNED.lock().unwrap_or_else(|e| e.into_inner()).insert(key, ok);
    ok
}

/// Roblox's installer for the build Roblox serves now, downloaded into Bloxkeep's spot in %TEMP%, its signature checked
/// online (Roblox Corporation's, the file unchanged, no certificate revoked): never run otherwise. Blocks for the
/// download (a few seconds): on a worker.
pub fn download_installer(ct: &Cancel) -> Res<String> {
    let latest = roblox_api::get_latest_client_version(ct)?.ok_or_else(|| Fail::other("Roblox didn't say which build it serves"))?;
    let folder = latest.folder;
    // "version-" and 16 hex digits: nothing else goes into the address or the file's folder.
    let hex = folder.strip_prefix("version-").unwrap_or_default();
    if hex.len() != 16 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Fail::other(format!("Roblox named an unexpected build ({folder})")));
    }
    let dir = std::env::temp_dir().join("Bloxkeep Roblox installer");
    std::fs::create_dir_all(&dir).map_err(Fail::other)?;
    let path = dir.join("RobloxPlayerInstaller.exe");
    let part = dir.join("RobloxPlayerInstaller.download");
    let url = format!("https://setup.rbxcdn.com/{folder}-RobloxPlayerInstaller.exe");
    let got = (|| -> Res<()> {
        // (net.rs: Windows' proxy and certificates, as every call of Bloxkeep's.)
        let res = crate::net::builder()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .build()
            .get(&url)
            .call()
            .map_err(|e| Fail::other(format!("the download failed ({})", e.kind())))?;
        let mut body = res.into_reader().take(200 * 1024 * 1024);
        let mut file = std::fs::File::create(&part).map_err(Fail::other)?;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            ct.check()?;
            let n = body.read(&mut buf).map_err(Fail::other)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(Fail::other)?;
        }
        drop(file);
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&part, &path).map_err(Fail::other)
    })();
    let _ = std::fs::remove_file(&part);
    got?;
    let shown = path.to_string_lossy().into_owned();
    let (status, name) = trust(&shown, true);
    if status != 0 || name.as_deref() != Some(ROBLOX_SIGNER) {
        let _ = std::fs::remove_file(&path);
        return Err(Fail::other(format!(
            "the installer's signature didn't check out (0x{:08X}, {})",
            status as u32,
            name.as_deref().unwrap_or("no signer")
        )));
    }
    Ok(shown)
}
