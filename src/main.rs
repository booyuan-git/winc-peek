//! Lightweight Windows Spacebar quick-preview launcher for Winc.
//!
//! Features:
//! - Low-level keyboard hook (`WH_KEYBOARD_LL`) for bare `Space` in File Explorer and Desktop.
//! - Active-tab detection for Windows 11 tabbed File Explorer via `ShellTabWindowClass`.
//! - Clipboard-free COM `IShellWindows` selection lookup.
//! - System tray icon with context menu and native Win32 settings dialog.
//! - Configurable file extension associations, auto-start on boot, and Start Menu registration.
//! - Relaunching when already running opens the Settings window.

#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(windows, allow(unsafe_code))]

mod config;

#[cfg(windows)]
mod registry;

#[cfg(windows)]
mod settings;

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    let _cfg = config::Config::load();
    eprintln!("winc-peek is only supported on Windows.");
}
