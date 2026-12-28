//! Windows registry and Start Menu registration helpers for `winc-peek`.

use std::path::PathBuf;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR, w};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("WincPeek");
const APP_PATHS_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\winc-peek.exe");

/// Encodes a Rust string as a null-terminated UTF-16 byte slice for `REG_SZ`.
fn utf16_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Encodes a Rust string as a null-terminated UTF-16 buffer.
fn utf16_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Returns the quoted command line for launching the current executable.
fn exe_path_quoted() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", exe.display()))
}

/// Returns the per-user Start Menu shortcut path (`Winc Peek.lnk`).
pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Winc Peek.lnk"),
    )
}

/// Returns `true` if `WincPeek` is registered in `HKCU\...\Run`.
pub fn is_auto_start_enabled() -> bool {
    let mut hkey = HKEY::default();
    // SAFETY: Opening a well-known HKCU subkey for read-only inspection.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, Some(0), KEY_READ, &mut hkey) }.is_err() {
        return false;
    }
    // SAFETY: Querying whether the value exists without reading data.
    let exists = unsafe { RegQueryValueExW(hkey, RUN_VALUE, None, None, None, None) }.is_ok();
    // SAFETY: Closing the key handle returned by `RegOpenKeyExW`.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    exists
}

/// Enables or disables automatic startup in `HKCU\...\Run`.
pub fn set_auto_start(enabled: bool) -> bool {
    let mut hkey = HKEY::default();
    // SAFETY: Opening/creating the per-user Run key for write access.
    let opened = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if opened.is_err() {
        return false;
    }
    let ok = if enabled {
        if let Some(cmd) = exe_path_quoted() {
            let bytes = utf16_bytes(&cmd);
            // SAFETY: `bytes` is a valid null-terminated UTF-16 `REG_SZ` payload.
            unsafe { RegSetValueExW(hkey, RUN_VALUE, Some(0), REG_SZ, Some(&bytes)) }.is_ok()
        } else {
            false
        }
    } else {
        // SAFETY: Deleting the per-user Run value if present.
        let _ = unsafe { RegDeleteValueW(hkey, RUN_VALUE) };
        true
    };
    // SAFETY: Closing the key handle returned by `RegCreateKeyExW`.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    ok
}

/// Returns `true` if the Start Menu shortcut exists.
pub fn is_registered() -> bool {
    start_menu_shortcut_path().is_some_and(|p| p.is_file())
}

/// Registers or removes the Start Menu shortcut and `App Paths` entry.
pub fn set_registered(enabled: bool) -> bool {
    if enabled {
        let shortcut_ok = create_start_menu_shortcut();
        let app_paths_ok = set_app_paths(true);
        shortcut_ok || app_paths_ok
    } else {
        if let Some(lnk) = start_menu_shortcut_path() {
            let _ = std::fs::remove_file(lnk);
        }
        set_app_paths(false);
        true
    }
}

/// Creates `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Winc Peek.lnk` using COM `IShellLinkW`.
fn create_start_menu_shortcut() -> bool {
    let Some(exe) = std::env::current_exe().ok() else {
        return false;
    };
    let Some(lnk_path) = start_menu_shortcut_path() else {
        return false;
    };
    if let Some(parent) = lnk_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let exe_str = exe.to_string_lossy();
    let dir_str = exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let icon_source = exe
        .parent()
        .map(|p| p.join("winc.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| exe.clone());
    let icon_str = icon_source.to_string_lossy();
    let lnk_str = lnk_path.to_string_lossy();

    let exe_w = utf16_null(&exe_str);
    let dir_w = utf16_null(&dir_str);
    let icon_w = utf16_null(&icon_str);
    let lnk_w = utf16_null(&lnk_str);

    // SAFETY: STA COM is initialized on the main thread.
    let Ok(link) = (unsafe { CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) }) else {
        return false;
    };
    // SAFETY: Setting null-terminated UTF-16 properties on a valid `IShellLinkW`.
    unsafe {
        if link.SetPath(PCWSTR::from_raw(exe_w.as_ptr())).is_err() {
            return false;
        }
        let _ = link.SetWorkingDirectory(PCWSTR::from_raw(dir_w.as_ptr()));
        let _ = link.SetDescription(w!("Winc Peek - Spacebar Quick Preview"));
        let _ = link.SetIconLocation(PCWSTR::from_raw(icon_w.as_ptr()), 0);
    }
    let Ok(persist) = link.cast::<IPersistFile>() else {
        return false;
    };
    // SAFETY: Saving shortcut file to disk.
    unsafe { persist.Save(PCWSTR::from_raw(lnk_w.as_ptr()), true) }.is_ok()
}

/// Writes or removes `HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\winc-peek.exe`.
fn set_app_paths(enabled: bool) -> bool {
    if !enabled {
        // SAFETY: Removing the per-user App Paths entry.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, APP_PATHS_KEY) };
        return true;
    }
    let Some(exe) = std::env::current_exe().ok() else {
        return false;
    };
    let mut hkey = HKEY::default();
    // SAFETY: Creating the per-user App Paths key.
    let opened = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            APP_PATHS_KEY,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if opened.is_err() {
        return false;
    }
    let exe_bytes = utf16_bytes(&exe.to_string_lossy());
    let dir_bytes = utf16_bytes(
        &exe.parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    // SAFETY: Writing null-terminated UTF-16 `REG_SZ` values.
    let ok = unsafe { RegSetValueExW(hkey, None, Some(0), REG_SZ, Some(&exe_bytes)) }.is_ok();
    // SAFETY: Writing `Path` directory value.
    unsafe {
        let _ = RegSetValueExW(hkey, w!("Path"), Some(0), REG_SZ, Some(&dir_bytes));
        let _ = RegCloseKey(hkey);
    }
    ok
}
