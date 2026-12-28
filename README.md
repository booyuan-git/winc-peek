# Winc Peek

[English](README.md) | [简体中文](README.zh-CN.md)

A lightweight Windows Spacebar quick-preview launcher powered by [Winc](https://github.com/DEEIX-AI/Winc) (`vendor/Winc`, pinned to a stable release tag with a minimal `--preview` patch).

## Features

- **Stateless preview (`winc.exe --preview`)**: no session restore/save, no recent files, no plugins, no backups; `Esc` or second `Space` closes the preview immediately.
- **Windows 11 multi-tab Explorer support**: detects the active `ShellTabWindowClass` tab via `IShellBrowser::GetWindow()`.
- **Clipboard-free selection reading**: reads selected file paths via COM `IShellWindows` without touching the clipboard.
- **Native Win32 Settings UI** (auto-matches `zh-CN` / `en-US`):
  - Enable/pause Spacebar preview, toggle File Explorer / Desktop scope
  - File type filters (Markdown, Code, Text, Images/SVG, PDF, Office/EPUB/ZIP, All files, or custom extensions)
  - Auto-start on Windows boot (`HKCU\...\Run\WincPeek`)
  - Start Menu shortcut & `App Paths` registration
- **System tray icon**: custom Fluent-style Winc Peek icon embedded in `winc-peek.exe`, double-click to open Settings, right-click for quick menu.
- **Single instance**: relaunching `winc-peek.exe` while already running brings up the Settings window.

## Usage

1. Download `winc-peek-windows-x64` from the latest GitHub Actions run and extract all files into one folder.
2. Run `winc-peek.exe`.
3. Select a file in File Explorer or on the Desktop and press `Space` to preview; press `Space` or `Esc` to close.

## Architecture

- `src/`: standalone `winc-peek` crate (zero dependency on Winc crates).
- `vendor/Winc`: upstream `DEEIX-AI/Winc` git submodule pinned to a stable tag (`v0.4.0`).
- `patches/0001-preview-mode.patch`: minimal patch adding `--preview` mode to Winc.

## License

GPL-3.0-or-later (matching [Winc](https://github.com/DEEIX-AI/Winc)). Author: booyuan.
