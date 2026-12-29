//! Lightweight native Win32 + DWM Fluent Settings window for `winc-peek`.
//!
//! Zero external runtime dependencies, ~2–4 MB total RAM, instant startup.
//! All changes take effect immediately in memory and on disk — no Save button needed.

use std::cell::RefCell;
use std::path::PathBuf;

use serde_json::{Map, Value};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, CreateSolidBrush, DIB_RGB_COLORS, DT_CALCRECT, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, EndPaint, ExcludeClipRect, FW_NORMAL,
    FW_SEMIBOLD, HBRUSH, HFONT, HGDIOBJ, InvalidateRect, PAINTSTRUCT, SRCCOPY, SelectObject,
    SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DI_NORMAL, DrawIconEx, ES_AUTOHSCROLL, GetClientRect, GetWindowTextLengthW, GetWindowTextW,
    HICON, IDC_ARROW, IDC_HAND, LoadCursorW, LoadIconW, MF_CHECKED, MF_STRING, MF_UNCHECKED,
    MoveWindow, PostMessageW, RegisterClassW, SPI_GETWORKAREA, SW_HIDE, SW_SHOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW, SetCursor, SetForegroundWindow,
    SetWindowTextW, ShowWindow, SystemParametersInfoW, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN,
    TrackPopupMenu, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WM_SETFONT, WM_SIZE,
    WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
    WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

use crate::config::{
    Config, IMAGE_EXTS, MARKDOWN_EXTS, OFFICE_EXTS, PDF_EXTS, TEXT_EXTS, WINC_CODE_EXTS,
    WINC_SPECIAL_NAMES,
};
use crate::registry;

const SETTINGS_CLASS: PCWSTR = w!("WincPeekSettingsWindow");
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const WM_APP_SETTINGS_CHANGED: u32 = WM_APP + 10;
const WM_APP_QUIT_FROM_SETTINGS: u32 = WM_APP + 11;
const EN_CHANGE_CODE: u32 = 0x0300;
const EM_SETCUEBANNER_MSG: u32 = 0x1501;

const ID_EDIT_CUSTOM_EXT: isize = 2001;
const ID_EDIT_FORMAT_SEARCH: isize = 2002;

const LIGHT_THEMES: &[(&str, &str, &str)] = &[
    ("winc-day", "Winc 晴昼", "Winc Daylight"),
    ("winc-paper", "Winc 宣纸", "Winc Rice Paper"),
    ("sky", "晴空", "Clear Sky"),
    ("paper", "素纸", "Plain Paper"),
    ("vermilion", "朱砂", "Vermilion"),
    ("mist", "晨雾", "Morning Mist"),
    ("veil-snow", "雪幕", "Snow Veil"),
    ("veil-linen", "纱幕", "Linen Veil"),
    ("vscode-light-plus", "VS Code Light+", "VS Code Light+"),
    ("warm-cream", "暖米", "Warm Cream"),
];

const DARK_THEMES: &[(&str, &str, &str)] = &[
    ("winc-night", "Winc 夜航", "Winc Night Flight"),
    ("winc-slate", "Winc 远山", "Winc Distant Hills"),
    ("ink", "墨蓝", "Ink Blue"),
    ("ember", "炭火", "Ember"),
    ("midnight", "深夜", "Midnight"),
    ("dusk", "暮紫", "Dusk"),
    ("veil-night", "夜幕", "Night Veil"),
    ("veil-umber", "檀幕", "Umber Veil"),
    ("vscode-dark-plus", "VS Code Dark+", "VS Code Dark+"),
    ("warm-charcoal", "暖炭", "Warm Charcoal"),
];

const APPEARANCE_MODES: &[(&str, &str, &str)] = &[
    ("auto", "跟随系统", "Follow system"),
    ("light", "浅色", "Light"),
    ("dark", "深色", "Dark"),
];

const EDITOR_FONTS: &[(&str, &str, &str)] = &[
    ("", "默认", "Default"),
    ("Cascadia Mono", "Cascadia Mono", "Cascadia Mono"),
    ("Cascadia Code", "Cascadia Code", "Cascadia Code"),
    ("JetBrains Mono", "JetBrains Mono", "JetBrains Mono"),
    ("Consolas", "Consolas", "Consolas"),
    ("Fira Code", "Fira Code", "Fira Code"),
    ("Source Code Pro", "Source Code Pro", "Source Code Pro"),
    ("Sarasa Mono SC", "更纱黑体 (Sarasa Mono SC)", "Sarasa Mono SC"),
];

const FONT_SIZES: &[(&str, &str, &str)] = &[
    ("", "默认", "Default"),
    ("12", "12 px", "12 px"),
    ("13", "13 px", "13 px"),
    ("14", "14 px", "14 px"),
    ("15", "15 px", "15 px"),
    ("16", "16 px", "16 px"),
    ("18", "18 px", "18 px"),
    ("20", "20 px", "20 px"),
    ("22", "22 px", "22 px"),
    ("24", "24 px", "24 px"),
];

const LINE_HEIGHTS: &[(&str, &str, &str)] = &[
    ("", "默认", "Default"),
    ("1.2", "1.2", "1.2"),
    ("1.3", "1.3", "1.3"),
    ("1.4", "1.4", "1.4"),
    ("1.5", "1.5", "1.5"),
    ("1.6", "1.6", "1.6"),
    ("1.8", "1.8", "1.8"),
    ("2.0", "2.0", "2.0"),
];

#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    bg: u32,
    card: u32,
    card_border: u32,
    text: u32,
    secondary: u32,
    divider: u32,
    accent: u32,
    accent_hover: u32,
    control_bg: u32,
    control_hover: u32,
    control_border: u32,
    toggle_off_bg: u32,
    toggle_off_border: u32,
    toggle_knob_off: u32,
    footer_bg: u32,
    thumb: u32,
}

impl Palette {
    fn for_theme(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                bg: 0x202020,
                card: 0x2B2B2B,
                card_border: 0x3A3A3A,
                text: 0xF5F5F5,
                secondary: 0xAEAEAE,
                divider: 0x383838,
                accent: 0x4CC2FF,
                accent_hover: 0x62CAFF,
                control_bg: 0x353535,
                control_hover: 0x404040,
                control_border: 0x4A4A4A,
                toggle_off_bg: 0x2B2B2B,
                toggle_off_border: 0x9A9A9A,
                toggle_knob_off: 0xCECECE,
                footer_bg: 0x1C1C1C,
                thumb: 0x5C5C5C,
            }
        } else {
            Self {
                dark: false,
                bg: 0xF3F3F3,
                card: 0xFFFFFF,
                card_border: 0xE5E5E5,
                text: 0x1A1A1A,
                secondary: 0x5F5F5F,
                divider: 0xECECEC,
                accent: 0x0067C0,
                accent_hover: 0x1674C7,
                control_bg: 0xFBFBFB,
                control_hover: 0xF2F2F2,
                control_border: 0xD1D1D1,
                toggle_off_bg: 0xF5F5F5,
                toggle_off_border: 0x868686,
                toggle_knob_off: 0x5C5C5C,
                footer_bg: 0xEDEDED,
                thumb: 0xB8B8B8,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitId {
    ToggleEnabled,
    ToggleExplorer,
    ToggleDesktop,
    ToggleTray,
    ToggleAutoStart,
    ToggleAllFiles,
    CheckMarkdown,
    CheckCode,
    CheckText,
    CheckImages,
    CheckPdf,
    CheckOffice,
    ExpandFormats,
    ComboMode,
    ComboLight,
    ComboDark,
    ComboFont,
    ComboFontSize,
    ComboLineHeight,
    BtnOpenConfig,
    BtnExit,
}

#[derive(Clone, Copy)]
struct HitRect {
    id: HitId,
    rect: RECT,
    footer: bool,
}

struct SettingsState {
    owner_hwnd: HWND,
    hwnd: HWND,
    hinst: HINSTANCE,
    app_icon: HICON,
    palette: Palette,
    scale: f32,
    is_zh: bool,
    config: Config,
    autostart: bool,
    winc_mode: String,
    winc_light: String,
    winc_dark: String,
    winc_font: String,
    winc_font_size: String,
    winc_line_height: String,
    formats_expanded: bool,
    format_search: String,
    scroll_y: i32,
    content_h: i32,
    hover: Option<HitId>,
    hits: Vec<HitRect>,
    custom_ext_hwnd: HWND,
    search_hwnd: HWND,
    edit_brush: HBRUSH,
    font_title: HFONT,
    font_section: HFONT,
    font_body: HFONT,
    font_caption: HFONT,
    updating_edits: bool,
    saved_notice: bool,
    tracking_mouse: bool,
}

thread_local! {
    static SETTINGS: RefCell<Option<SettingsState>> = const { RefCell::new(None) };
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

pub fn notify_settings_changed_msg() -> u32 {
    WM_APP_SETTINGS_CHANGED
}

pub fn notify_quit_msg() -> u32 {
    WM_APP_QUIT_FROM_SETTINGS
}

fn is_zh() -> bool {
    // SAFETY: `GetUserDefaultUILanguage` has no preconditions.
    let lang = unsafe { GetUserDefaultUILanguage() };
    (lang & 0x03FF) == 0x0004
}

fn is_system_dark() -> bool {
    let mut hkey = HKEY::default();
    let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    // SAFETY: Read-only lookup of Windows theme preference.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_READ, &mut hkey) }.is_err() {
        return false;
    }
    let mut val: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            w!("AppsUseLightTheme"),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
    }
    .is_ok();
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    ok && val == 0
}

fn utf16_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn colorref(rgb: u32) -> COLORREF {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    COLORREF(r | (g << 8) | (b << 16))
}

fn px(v: i32, scale: f32) -> i32 {
    ((v as f32) * scale).round() as i32
}

fn winc_config_path() -> PathBuf {
    Config::config_dir().join("winc").join("config.json")
}

fn load_winc_themes() -> (String, String, String) {
    let Ok(text) = std::fs::read_to_string(winc_config_path()) else {
        return ("auto".into(), "winc-day".into(), "winc-night".into());
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return ("auto".into(), "winc-day".into(), "winc-night".into());
    };
    let mode = val
        .get("theme")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase)
        .filter(|m| matches!(m.as_str(), "auto" | "light" | "dark"))
        .unwrap_or_else(|| "auto".into());
    let light = val
        .get("lightTheme")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("winc-day")
        .to_owned();
    let dark = val
        .get("darkTheme")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("winc-night")
        .to_owned();
    (mode, light, dark)
}

fn save_winc_themes(mode: &str, light: &str, dark: &str) {
    let path = winc_config_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut obj = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_else(Map::new);
    obj.insert("theme".into(), Value::String(mode.to_owned()));
    obj.insert("lightTheme".into(), Value::String(light.to_owned()));
    obj.insert("darkTheme".into(), Value::String(dark.to_owned()));
    if let Ok(json) = serde_json::to_string_pretty(&Value::Object(obj)) {
        let _ = std::fs::write(&path, json);
    }
}

fn load_winc_fonts() -> (String, String, String) {
    let Ok(text) = std::fs::read_to_string(winc_config_path()) else {
        return (String::new(), String::new(), String::new());
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return (String::new(), String::new(), String::new());
    };
    let Some(editor) = val.get("editor").and_then(Value::as_object) else {
        return (String::new(), String::new(), String::new());
    };
    let font = editor
        .get("font")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let size = editor
        .get("size")
        .and_then(Value::as_f64)
        .map(|n| if n.fract() == 0.0 { format!("{}", n as i64) } else { format!("{n}") })
        .unwrap_or_default();
    let lh = editor
        .get("lineHeight")
        .and_then(Value::as_f64)
        .map(|n| format!("{n:.1}"))
        .unwrap_or_default();
    (font, size, lh)
}

fn save_winc_fonts(font: &str, size: &str, line_height: &str) {
    let path = winc_config_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut obj = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_else(Map::new);
    let mut editor = obj
        .get("editor")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);
    if font.is_empty() {
        editor.remove("font");
    } else {
        editor.insert("font".into(), Value::String(font.to_owned()));
    }
    if let Ok(n) = size.parse::<f64>() {
        editor.insert("size".into(), serde_json::json!(n));
    } else {
        editor.remove("size");
    }
    if let Ok(n) = line_height.parse::<f64>() {
        editor.insert("lineHeight".into(), serde_json::json!(n));
    } else {
        editor.remove("lineHeight");
    }
    if editor.is_empty() {
        obj.remove("editor");
    } else {
        obj.insert("editor".into(), Value::Object(editor));
    }
    if let Ok(json) = serde_json::to_string_pretty(&Value::Object(obj)) {
        let _ = std::fs::write(&path, json);
    }
}

fn theme_label(list: &[(&str, &str, &str)], id: &str, zh: bool) -> String {
    list.iter()
        .find(|(tid, _, _)| tid.eq_ignore_ascii_case(id))
        .map(|(_, z, e)| if zh { *z } else { *e }.to_owned())
        .unwrap_or_else(|| id.to_owned())
}

/// Opens the native Settings window, or focuses it if already open.
pub fn open(owner_hwnd: HWND, current_cfg: Config) {
    let existing = SETTINGS.with(|s| s.borrow().as_ref().map(|st| st.hwnd));
    if let Some(hwnd) = existing
        && !hwnd.is_invalid()
    {
        SETTINGS.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.config = current_cfg;
                st.autostart = registry::is_auto_start_enabled();
                st.updating_edits = true;
                let w = utf16_null(&st.config.custom_extensions);
                unsafe {
                    let _ = SetWindowTextW(st.custom_ext_hwnd, PCWSTR::from_raw(w.as_ptr()));
                }
                st.updating_edits = false;
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
        });
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }

    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    let hinst: HINSTANCE = module.into();
    let app_icon = unsafe { LoadIconW(Some(hinst), PCWSTR(1 as *const u16)) }.unwrap_or_default();

    CLASS_REGISTERED.with(|reg| {
        if !*reg.borrow() {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinst,
                hIcon: app_icon,
                hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
                lpszClassName: SETTINGS_CLASS,
                ..Default::default()
            };
            unsafe {
                let _ = RegisterClassW(&wc);
            }
            *reg.borrow_mut() = true;
        }
    });

    let zh = is_zh();
    let title = if zh {
        w!("Winc Peek 设置")
    } else {
        w!("Winc Peek Settings")
    };
    let style = WS_OVERLAPPED | WS_SYSMENU | WS_MINIMIZEBOX | WS_THICKFRAME | WS_CLIPCHILDREN;

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            SETTINGS_CLASS,
            title,
            style,
            100,
            100,
            680,
            760,
            None,
            None,
            Some(hinst),
            None,
        )
    }
    .unwrap_or_default();

    if hwnd.is_invalid() {
        return;
    }

    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };

    // Apply Windows 11 DWM rounded corners, dark/light title bar, and Mica frame.
    let dark = is_system_dark();
    let palette = Palette::for_theme(dark);
    let dark_val: i32 = if dark { 1 } else { 0 };
    let corner_round: i32 = 2; // DWMWCP_ROUND
    let backdrop_mica: i32 = 2; // DWMSBT_MAINWINDOW
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(20),
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(33),
            &corner_round as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(38),
            &backdrop_mica as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }

    // Size & center window on monitor work area.
    let mut work = RECT::default();
    let has_work = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    let (wx, wy, ww, wh) = if has_work {
        (work.left, work.top, work.right - work.left, work.bottom - work.top)
    } else {
        (0, 0, 1280, 800)
    };
    let target_w = px(680, scale).min((ww - 40).max(480));
    let target_h = px(760, scale).min((wh - 40).max(480));
    let x = wx + ((ww - target_w) / 2).max(0);
    let y = wy + ((wh - target_h) / 2).max(0);
    unsafe {
        let _ = MoveWindow(hwnd, x, y, target_w, target_h, false);
    }

    let font_face = if zh {
        "Microsoft YaHei UI"
    } else {
        "Segoe UI Variable Text"
    };
    let font_title = create_font(font_face, px(24, scale), true);
    let font_section = create_font(font_face, px(14, scale), true);
    let font_body = create_font(font_face, px(14, scale), false);
    let font_caption = create_font(font_face, px(12, scale), false);
    let edit_brush = unsafe { CreateSolidBrush(colorref(palette.control_bg)) };

    // Native child EDIT controls for IME-friendly text input.
    let custom_ext_hwnd = create_edit(hwnd, hinst, ID_EDIT_CUSTOM_EXT, font_body);
    let search_hwnd = create_edit(hwnd, hinst, ID_EDIT_FORMAT_SEARCH, font_caption);

    let ext_cue = utf16_null(if zh {
        "例如：vue, svelte, zig"
    } else {
        "vue, svelte, zig"
    });
    let search_cue = utf16_null(if zh {
        "输入扩展名或文件名筛选，例如：zig, Dockerfile"
    } else {
        "Filter extensions or filenames, e.g. zig, Dockerfile"
    });
    unsafe {
        let _ = SendMessageW(
            custom_ext_hwnd,
            EM_SETCUEBANNER_MSG,
            Some(WPARAM(1)),
            Some(LPARAM(ext_cue.as_ptr() as isize)),
        );
        let _ = SendMessageW(
            search_hwnd,
            EM_SETCUEBANNER_MSG,
            Some(WPARAM(1)),
            Some(LPARAM(search_cue.as_ptr() as isize)),
        );
    }

    let ext_init = utf16_null(&current_cfg.custom_extensions);
    unsafe {
        let _ = SetWindowTextW(custom_ext_hwnd, PCWSTR::from_raw(ext_init.as_ptr()));
        let _ = ShowWindow(search_hwnd, SW_HIDE);
    }

    let (winc_mode, winc_light, winc_dark) = load_winc_themes();
    let (winc_font, winc_font_size, winc_line_height) = load_winc_fonts();

    let state = SettingsState {
        owner_hwnd,
        hwnd,
        hinst,
        app_icon,
        palette,
        scale,
        is_zh: zh,
        config: current_cfg,
        autostart: registry::is_auto_start_enabled(),
        winc_mode,
        winc_light,
        winc_dark,
        winc_font,
        winc_font_size,
        winc_line_height,
        formats_expanded: false,
        format_search: String::new(),
        scroll_y: 0,
        content_h: px(900, scale),
        hover: None,
        hits: Vec::new(),
        custom_ext_hwnd,
        search_hwnd,
        edit_brush,
        font_title,
        font_section,
        font_body,
        font_caption,
        updating_edits: false,
        saved_notice: false,
        tracking_mouse: false,
    };

    SETTINGS.with(|s| {
        *s.borrow_mut() = Some(state);
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn create_font(face: &str, height: i32, bold: bool) -> HFONT {
    let wide = utf16_null(face);
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            if bold { FW_SEMIBOLD.0 } else { FW_NORMAL.0 } as i32,
            0,
            0,
            0,
            windows::Win32::Graphics::Gdi::FONT_CHARSET(1), // DEFAULT_CHARSET
            windows::Win32::Graphics::Gdi::FONT_OUTPUT_PRECISION(0),
            windows::Win32::Graphics::Gdi::FONT_CLIP_PRECISION(0),
            windows::Win32::Graphics::Gdi::FONT_QUALITY(5), // CLEARTYPE_QUALITY
            0,
            PCWSTR::from_raw(wide.as_ptr()),
        )
    }
}

fn create_edit(parent: HWND, hinst: HINSTANCE, id: isize, font: HFONT) -> HWND {
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            100,
            24,
            Some(parent),
            Some(windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut _)),
            Some(hinst),
            None,
        )
    }
    .unwrap_or_default();
    if !hwnd.is_invalid() {
        unsafe {
            let _ = SendMessageW(hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        }
    }
    hwnd
}

fn read_edit_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let got = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..got as usize])
}

fn persist_and_notify(st: &mut SettingsState) {
    let _ = st.config.save();
    st.saved_notice = true;
    unsafe {
        let _ = PostMessageW(
            Some(st.owner_hwnd),
            WM_APP_SETTINGS_CHANGED,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

fn open_config_folder() {
    let dir = Config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let wdir = utf16_null(&dir.to_string_lossy());
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR::from_raw(wdir.as_ptr()),
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

fn show_theme_menu(
    hwnd: HWND,
    anchor: RECT,
    items: &[(&str, &str, &str)],
    current_id: &str,
    zh: bool,
) -> Option<String> {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return None;
    };
    for (idx, (id, z, e)) in items.iter().enumerate() {
        let label = utf16_null(if zh { *z } else { *e });
        let flag = if id.eq_ignore_ascii_case(current_id) {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        unsafe {
            let _ = AppendMenuW(menu, flag, idx + 1, PCWSTR::from_raw(label.as_ptr()));
        }
    }
    let mut pt = POINT {
        x: anchor.left,
        y: anchor.bottom,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        let selected = cmd.0 as usize;
        if selected >= 1 && selected <= items.len() {
            Some(items[selected - 1].0.to_owned())
        } else {
            None
        }
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_CTLCOLOREDIT => {
            let ret = SETTINGS.with(|s| {
                let b = s.borrow();
                let st = b.as_ref()?;
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
                unsafe {
                    SetTextColor(hdc, colorref(st.palette.text));
                    SetBkColor(hdc, colorref(st.palette.control_bg));
                }
                Some(LRESULT(st.edit_brush.0 as isize))
            });
            ret.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
        }
        WM_SIZE => {
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32;
            SETTINGS.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    let mut rc = RECT::default();
                    unsafe {
                        let _ = GetClientRect(hwnd, &mut rc);
                    }
                    let footer_h = px(58, st.scale);
                    let view_h = (rc.bottom - footer_h).max(1);
                    let max_scroll = (st.content_h - view_h).max(0);
                    let step = (delta / 120.0 * px(56, st.scale) as f32).round() as i32;
                    st.scroll_y = (st.scroll_y - step).clamp(0, max_scroll);
                }
            });
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let need_redraw = SETTINGS.with(|s| {
                let mut b = s.borrow_mut();
                let Some(st) = b.as_mut() else {
                    return false;
                };
                if !st.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    st.tracking_mouse = true;
                }
                let hit = hit_test(st, x, y, hwnd);
                if hit != st.hover {
                    st.hover = hit;
                    true
                } else {
                    false
                }
            });
            if need_redraw {
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            let need_redraw = SETTINGS.with(|s| {
                let mut b = s.borrow_mut();
                if let Some(st) = b.as_mut() {
                    st.tracking_mouse = false;
                    if st.hover.is_some() {
                        st.hover = None;
                        return true;
                    }
                }
                false
            });
            if need_redraw {
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let is_pointer = SETTINGS.with(|s| {
                s.borrow()
                    .as_ref()
                    .is_some_and(|st| st.hover.is_some())
            });
            if is_pointer && (lparam.0 & 0xFFFF) as u32 == 1 {
                unsafe {
                    if let Ok(cur) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            handle_click(hwnd, x, y);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as isize;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if code == EN_CHANGE_CODE {
                let redraw = SETTINGS.with(|s| {
                    let mut b = s.borrow_mut();
                    let Some(st) = b.as_mut() else {
                        return false;
                    };
                    if st.updating_edits {
                        return false;
                    }
                    if id == ID_EDIT_CUSTOM_EXT {
                        let text = read_edit_text(st.custom_ext_hwnd);
                        st.config.custom_extensions = text.trim().to_owned();
                        persist_and_notify(st);
                        return true;
                    }
                    if id == ID_EDIT_FORMAT_SEARCH {
                        st.format_search = read_edit_text(st.search_hwnd);
                        return true;
                    }
                    false
                });
                if redraw {
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_window(hwnd);
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            SETTINGS.with(|s| {
                if let Some(st) = s.borrow_mut().take() {
                    unsafe {
                        let _ = DeleteObject(st.edit_brush.into());
                        let _ = DeleteObject(st.font_title.into());
                        let _ = DeleteObject(st.font_section.into());
                        let _ = DeleteObject(st.font_body.into());
                        let _ = DeleteObject(st.font_caption.into());
                    }
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn hit_test(st: &SettingsState, x: i32, y: i32, hwnd: HWND) -> Option<HitId> {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let footer_top = rc.bottom - px(58, st.scale);
    for h in st.hits.iter().rev() {
        if !h.footer && y >= footer_top {
            continue;
        }
        if x >= h.rect.left && x < h.rect.right && y >= h.rect.top && y < h.rect.bottom {
            return Some(h.id);
        }
    }
    None
}

fn handle_click(hwnd: HWND, x: i32, y: i32) {
    enum Action {
        None,
        ComboMode(RECT, String, bool),
        ComboLight(RECT, String, bool),
        ComboDark(RECT, String, bool),
        ComboFont(RECT, String, bool),
        ComboFontSize(RECT, String, bool),
        ComboLineHeight(RECT, String, bool),
        OpenConfig,
        Exit(HWND),
    }

    let action = SETTINGS.with(|s| {
        let mut b = s.borrow_mut();
        let Some(st) = b.as_mut() else {
            return Action::None;
        };
        let Some(hit) = hit_test(st, x, y, hwnd) else {
            return Action::None;
        };
        let rect = st
            .hits
            .iter()
            .find(|h| h.id == hit)
            .map(|h| h.rect)
            .unwrap_or_default();

        match hit {
            HitId::ToggleEnabled => {
                st.config.enabled = !st.config.enabled;
                persist_and_notify(st);
            }
            HitId::ToggleExplorer => {
                st.config.explorer = !st.config.explorer;
                persist_and_notify(st);
            }
            HitId::ToggleDesktop => {
                st.config.desktop = !st.config.desktop;
                persist_and_notify(st);
            }
            HitId::ToggleTray => {
                st.config.show_tray_icon = !st.config.show_tray_icon;
                persist_and_notify(st);
            }
            HitId::ToggleAutoStart => {
                let next = !st.autostart;
                if registry::set_auto_start(next) {
                    st.autostart = next;
                    st.saved_notice = true;
                }
            }
            HitId::ToggleAllFiles => {
                st.config.all_files = !st.config.all_files;
                persist_and_notify(st);
            }
            HitId::CheckMarkdown if !st.config.all_files => {
                st.config.preview_markdown = !st.config.preview_markdown;
                persist_and_notify(st);
            }
            HitId::CheckCode if !st.config.all_files => {
                st.config.preview_code = !st.config.preview_code;
                persist_and_notify(st);
            }
            HitId::CheckText if !st.config.all_files => {
                st.config.preview_text = !st.config.preview_text;
                persist_and_notify(st);
            }
            HitId::CheckImages if !st.config.all_files => {
                st.config.preview_images = !st.config.preview_images;
                persist_and_notify(st);
            }
            HitId::CheckPdf if !st.config.all_files => {
                st.config.preview_pdf = !st.config.preview_pdf;
                persist_and_notify(st);
            }
            HitId::CheckOffice if !st.config.all_files => {
                st.config.preview_office = !st.config.preview_office;
                persist_and_notify(st);
            }
            HitId::ExpandFormats => {
                st.formats_expanded = !st.formats_expanded;
            }
            HitId::ComboMode => return Action::ComboMode(rect, st.winc_mode.clone(), st.is_zh),
            HitId::ComboLight => return Action::ComboLight(rect, st.winc_light.clone(), st.is_zh),
            HitId::ComboDark => return Action::ComboDark(rect, st.winc_dark.clone(), st.is_zh),
            HitId::ComboFont => return Action::ComboFont(rect, st.winc_font.clone(), st.is_zh),
            HitId::ComboFontSize => return Action::ComboFontSize(rect, st.winc_font_size.clone(), st.is_zh),
            HitId::ComboLineHeight => return Action::ComboLineHeight(rect, st.winc_line_height.clone(), st.is_zh),
            HitId::BtnOpenConfig => return Action::OpenConfig,
            HitId::BtnExit => return Action::Exit(st.owner_hwnd),
            _ => {}
        }
        Action::None
    });

    match action {
        Action::ComboMode(rect, cur, zh) => {
            if let Some(chosen) = show_theme_menu(hwnd, rect, APPEARANCE_MODES, &cur, zh) {
                SETTINGS.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.winc_mode = chosen;
                        save_winc_themes(&st.winc_mode, &st.winc_light, &st.winc_dark);
                        st.saved_notice = true;
                    }
                });
            }
        }
        Action::ComboLight(rect, cur, zh) => {
            if let Some(chosen) = show_theme_menu(hwnd, rect, LIGHT_THEMES, &cur, zh) {
                SETTINGS.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.winc_light = chosen;
                        save_winc_themes(&st.winc_mode, &st.winc_light, &st.winc_dark);
                        st.saved_notice = true;
                    }
                });
            }
        }
        Action::ComboDark(rect, cur, zh) => {
            if let Some(chosen) = show_theme_menu(hwnd, rect, DARK_THEMES, &cur, zh) {
                SETTINGS.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.winc_dark = chosen;
                        save_winc_themes(&st.winc_mode, &st.winc_light, &st.winc_dark);
                        st.saved_notice = true;
                    }
                });
            }
        }
        Action::ComboFont(rect, cur, zh) => {
            if let Some(chosen) = show_theme_menu(hwnd, rect, EDITOR_FONTS, &cur, zh) {
                SETTINGS.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.winc_font = chosen;
                        save_winc_fonts(&st.winc_font, &st.winc_font_size, &st.winc_line_height);
                        st.saved_notice = true;
                    }
                });
            }
        }
        Action::ComboFontSize(rect, cur, zh) => {
            if let Some(chosen) = show_theme_menu(hwnd, rect, FONT_SIZES, &cur, zh) {
                SETTINGS.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.winc_font_size = chosen;
                        save_winc_fonts(&st.winc_font, &st.winc_font_size, &st.winc_line_height);
                        st.saved_notice = true;
                    }
                });
            }
        }
        Action::ComboLineHeight(rect, cur, zh) => {
            if let Some(chosen) = show_theme_menu(hwnd, rect, LINE_HEIGHTS, &cur, zh) {
                SETTINGS.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.winc_line_height = chosen;
                        save_winc_fonts(&st.winc_font, &st.winc_font_size, &st.winc_line_height);
                        st.saved_notice = true;
                    }
                });
            }
        }
        Action::OpenConfig => open_config_folder(),
        Action::Exit(owner) => unsafe {
            let _ = PostMessageW(Some(owner), WM_APP_QUIT_FROM_SETTINGS, WPARAM(0), LPARAM(0));
            let _ = DestroyWindow(hwnd);
            return;
        },
        Action::None => {}
    }

    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

// ---------- Software anti-aliased 32-bit DIB canvas ----------

struct Canvas {
    w: i32,
    h: i32,
    pixels: *mut u32,
}

impl Canvas {
    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, rgb: u32, alpha: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || alpha <= 0.004 {
            return;
        }
        let a = alpha.clamp(0.0, 1.0);
        let inv = 1.0 - a;
        // SAFETY: Bounds checked above.
        let p = unsafe { self.pixels.add((y * self.w + x) as usize) };
        let dst = unsafe { *p };
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let sr = ((rgb >> 16) & 0xFF) as f32;
        let sg = ((rgb >> 8) & 0xFF) as f32;
        let sb = (rgb & 0xFF) as f32;
        let r = (sr * a + dr * inv).round() as u32;
        let g = (sg * a + dg * inv).round() as u32;
        let b = (sb * a + db * inv).round() as u32;
        unsafe { *p = (r << 16) | (g << 8) | b };
    }

    fn fill(&mut self, rgb: u32) {
        let len = (self.w * self.h) as usize;
        for i in 0..len {
            unsafe { *self.pixels.add(i) = rgb };
        }
    }

    fn fill_rect(&mut self, rect: RECT, rgb: u32) {
        let x0 = rect.left.max(0);
        let y0 = rect.top.max(0);
        let x1 = rect.right.min(self.w);
        let y1 = rect.bottom.min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                unsafe { *self.pixels.add((y * self.w + x) as usize) = rgb };
            }
        }
    }

    fn rounded_rect(&mut self, rect: RECT, radius: f32, fill: u32, border: Option<u32>, bw: f32) {
        let x0 = rect.left.max(0);
        let y0 = rect.top.max(0);
        let x1 = rect.right.min(self.w);
        let y1 = rect.bottom.min(self.h);
        let hw = (rect.right - rect.left) as f32 * 0.5;
        let hh = (rect.bottom - rect.top) as f32 * 0.5;
        let cx = rect.left as f32 + hw;
        let cy = rect.top as f32 + hh;
        let r = radius.min(hw).min(hh);

        for y in y0..y1 {
            let py = (y as f32 + 0.5 - cy).abs() - (hh - r);
            for x in x0..x1 {
                let px = (x as f32 + 0.5 - cx).abs() - (hw - r);
                let qx = px.max(0.0);
                let qy = py.max(0.0);
                let dist = (qx * qx + qy * qy).sqrt() + px.max(py).min(0.0) - r;
                let outer_a = (0.5 - dist).clamp(0.0, 1.0);
                if outer_a <= 0.004 {
                    continue;
                }
                if let Some(bc) = border {
                    let inner_a = (0.5 - (dist + bw)).clamp(0.0, 1.0);
                    let border_a = (outer_a - inner_a).clamp(0.0, 1.0);
                    if inner_a > 0.004 {
                        self.blend_pixel(x, y, fill, inner_a);
                    }
                    if border_a > 0.004 {
                        self.blend_pixel(x, y, bc, border_a);
                    }
                } else {
                    self.blend_pixel(x, y, fill, outer_a);
                }
            }
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, rgb: u32) {
        let x0 = ((cx - r - 1.5).floor() as i32).max(0);
        let y0 = ((cy - r - 1.5).floor() as i32).max(0);
        let x1 = ((cx + r + 1.5).ceil() as i32).min(self.w);
        let y1 = ((cy + r + 1.5).ceil() as i32).min(self.h);
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let d = (dx * dx + dy * dy).sqrt() - r;
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a > 0.004 {
                    self.blend_pixel(x, y, rgb, a);
                }
            }
        }
    }

    fn line_aa(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, rgb: u32) {
        let pad = thickness + 1.5;
        let min_x = (x0.min(x1) - pad).floor() as i32;
        let max_x = (x0.max(x1) + pad).ceil() as i32;
        let min_y = (y0.min(y1) - pad).floor() as i32;
        let max_y = (y0.max(y1) + pad).ceil() as i32;
        let vx = x1 - x0;
        let vy = y1 - y0;
        let vv = vx * vx + vy * vy;
        let hr = thickness * 0.5;
        for y in min_y.max(0)..max_y.min(self.h) {
            for x in min_x.max(0)..max_x.min(self.w) {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = if vv > 0.0 {
                    (((px - x0) * vx + (py - y0) * vy) / vv).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = px - (x0 + t * vx);
                let dy = py - (y0 + t * vy);
                let d = (dx * dx + dy * dy).sqrt() - hr;
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a > 0.004 {
                    self.blend_pixel(x, y, rgb, a);
                }
            }
        }
    }
}

fn draw_text(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    font: HFONT,
    rgb: u32,
    rect: RECT,
    text: &str,
    flags: u32,
) {
    let mut rc = rect;
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let old = SelectObject(hdc, font.into());
        SetTextColor(hdc, colorref(rgb));
        let _ = DrawTextW(
            hdc,
            &mut wide.clone(),
            &mut rc,
            windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(flags | DT_NOPREFIX.0),
        );
        SelectObject(hdc, old);
    }
}

fn measure_wrapped_height(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    font: HFONT,
    width: i32,
    text: &str,
) -> i32 {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: width.max(40),
        bottom: 0,
    };
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let old = SelectObject(hdc, font.into());
        let _ = DrawTextW(hdc, &mut wide, &mut rc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(hdc, old);
    }
    rc.bottom - rc.top
}

fn draw_toggle(canvas: &mut Canvas, p: &Palette, rect: RECT, on: bool, hovered: bool, s: f32) {
    let h = rect.bottom - rect.top;
    let radius = h as f32 * 0.5;
    if on {
        let bg = if hovered { p.accent_hover } else { p.accent };
        canvas.rounded_rect(rect, radius, bg, None, 0.0);
        let knob_r = h as f32 * 0.30;
        let knob_c = if p.dark { 0x1A1A1A } else { 0xFFFFFF };
        canvas.circle(
            rect.right as f32 - h as f32 * 0.5,
            rect.top as f32 + h as f32 * 0.5,
            knob_r,
            knob_c,
        );
    } else {
        canvas.rounded_rect(
            rect,
            radius,
            p.toggle_off_bg,
            Some(p.toggle_off_border),
            1.2 * s,
        );
        let knob_r = h as f32 * (if hovered { 0.32 } else { 0.27 });
        canvas.circle(
            rect.left as f32 + h as f32 * 0.5,
            rect.top as f32 + h as f32 * 0.5,
            knob_r,
            p.toggle_knob_off,
        );
    }
}

fn draw_checkbox(canvas: &mut Canvas, p: &Palette, rect: RECT, checked: bool, enabled: bool, s: f32) {
    let r = 4.0 * s;
    if checked {
        let fill = if enabled { p.accent } else { p.toggle_off_border };
        canvas.rounded_rect(rect, r, fill, None, 0.0);
        let c = if p.dark { 0x1A1A1A } else { 0xFFFFFF };
        let w = (rect.right - rect.left) as f32;
        let h = (rect.bottom - rect.top) as f32;
        let x0 = rect.left as f32 + w * 0.24;
        let y0 = rect.top as f32 + h * 0.52;
        let x1 = rect.left as f32 + w * 0.43;
        let y1 = rect.top as f32 + h * 0.72;
        let x2 = rect.left as f32 + w * 0.77;
        let y2 = rect.top as f32 + h * 0.30;
        canvas.line_aa(x0, y0, x1, y1, 1.8 * s, c);
        canvas.line_aa(x1, y1, x2, y2, 1.8 * s, c);
    } else {
        let border = if enabled { p.toggle_off_border } else { p.divider };
        canvas.rounded_rect(rect, r, p.control_bg, Some(border), 1.2 * s);
    }
}

fn draw_chevron_down(canvas: &mut Canvas, cx: f32, cy: f32, sz: f32, rgb: u32, s: f32) {
    canvas.line_aa(cx - sz, cy - sz * 0.45, cx, cy + sz * 0.45, 1.4 * s, rgb);
    canvas.line_aa(cx, cy + sz * 0.45, cx + sz, cy - sz * 0.45, 1.4 * s, rgb);
}

fn draw_chevron_up(canvas: &mut Canvas, cx: f32, cy: f32, sz: f32, rgb: u32, s: f32) {
    canvas.line_aa(cx - sz, cy + sz * 0.45, cx, cy - sz * 0.45, 1.4 * s, rgb);
    canvas.line_aa(cx, cy - sz * 0.45, cx + sz, cy + sz * 0.45, 1.4 * s, rgb);
}

fn draw_button(
    canvas: &mut Canvas,
    hdc: windows::Win32::Graphics::Gdi::HDC,
    p: &Palette,
    font: HFONT,
    rect: RECT,
    label: &str,
    hovered: bool,
    s: f32,
) {
    let bg = if hovered {
        p.control_hover
    } else {
        p.control_bg
    };
    canvas.rounded_rect(rect, 5.0 * s, bg, Some(p.control_border), 1.0);
    draw_text(
        hdc,
        font,
        p.text,
        rect,
        label,
        DT_SINGLELINE.0 | DT_VCENTER.0 | windows::Win32::Graphics::Gdi::DT_CENTER.0,
    );
}

fn draw_combo(
    canvas: &mut Canvas,
    hdc: windows::Win32::Graphics::Gdi::HDC,
    p: &Palette,
    font: HFONT,
    rect: RECT,
    label: &str,
    hovered: bool,
    s: f32,
) {
    let bg = if hovered {
        p.control_hover
    } else {
        p.control_bg
    };
    canvas.rounded_rect(rect, 5.0 * s, bg, Some(p.control_border), 1.0);
    let tr = RECT {
        left: rect.left + px(12, s),
        top: rect.top,
        right: rect.right - px(28, s),
        bottom: rect.bottom,
    };
    draw_text(
        hdc,
        font,
        p.text,
        tr,
        label,
        DT_SINGLELINE.0 | DT_VCENTER.0 | DT_LEFT.0 | DT_END_ELLIPSIS.0,
    );
    draw_chevron_down(
        canvas,
        (rect.right - px(16, s)) as f32,
        ((rect.top + rect.bottom) / 2) as f32,
        4.0 * s,
        p.secondary,
        s,
    );
}

fn paint_window(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut client);
    }
    let w = client.right.max(1);
    let h = client.bottom.max(1);

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let mem_dc = unsafe { CreateCompatibleDC(Some(hdc)) };
    if mem_dc.is_invalid() {
        unsafe {
            let _ = EndPaint(hwnd, &ps);
        }
        return;
    }
    let Ok(dib) = (unsafe { CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }) else {
        unsafe {
            let _ = DeleteDC(mem_dc);
            let _ = EndPaint(hwnd, &ps);
        }
        return;
    };
    let old_bmp: HGDIOBJ = unsafe { SelectObject(mem_dc, dib.into()) };
    let _ = unsafe { SetBkMode(mem_dc, TRANSPARENT) };

    let mut canvas = Canvas {
        w,
        h,
        pixels: bits as *mut u32,
    };

    SETTINGS.with(|s_cell| {
        let mut borrow = s_cell.borrow_mut();
        let Some(st) = borrow.as_mut() else {
            return;
        };
        let p = st.palette;
        let s = st.scale;
        let zh = st.is_zh;
        st.hits.clear();

        canvas.fill(p.bg);

        let footer_h = px(58, s);
        let view_h = (h - footer_h).max(1);
        let pad_x = px(28, s);
        let content_w = (w - pad_x * 2).min(px(624, s)).max(px(300, s));
        let left = (w - content_w) / 2;
        let right = left + content_w;
        let mut y = px(22, s) - st.scroll_y;

        let t = |z: &'static str, e: &'static str| if zh { z } else { e };

        // --- Header ---
        let icon_sz = px(44, s);
        if !st.app_icon.is_invalid() && y + icon_sz > 0 && y < view_h {
            unsafe {
                let _ = DrawIconEx(mem_dc, left, y, st.app_icon, icon_sz, icon_sz, 0, None, DI_NORMAL);
            }
        }
        draw_text(
            mem_dc,
            st.font_title,
            p.text,
            RECT {
                left: left + icon_sz + px(14, s),
                top: y - px(2, s),
                right,
                bottom: y + px(28, s),
            },
            "Winc Peek",
            DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0,
        );
        draw_text(
            mem_dc,
            st.font_body,
            p.secondary,
            RECT {
                left: left + icon_sz + px(14, s),
                top: y + px(26, s),
                right,
                bottom: y + px(48, s),
            },
            t(
                "基于 Winc 的轻量级空格快速预览工具",
                "Lightweight Spacebar quick preview powered by Winc",
            ),
            DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
        );
        y += px(64, s);

        let draw_section_title = |title: &str, yy: &mut i32| {
            draw_text(
                mem_dc,
                st.font_section,
                p.text,
                RECT {
                    left: left + px(2, s),
                    top: *yy,
                    right,
                    bottom: *yy + px(22, s),
                },
                title,
                DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0,
            );
            *yy += px(26, s);
        };

        let draw_toggle_row =
            |canvas: &mut Canvas,
             hits: &mut Vec<HitRect>,
             row_y: i32,
             row_h: i32,
             title: &str,
             desc: Option<&str>,
             on: bool,
             id: HitId,
             hover: Option<HitId>| {
                let text_r = right - px(74, s);
                if let Some(d) = desc {
                    draw_text(
                        mem_dc,
                        st.font_body,
                        p.text,
                        RECT {
                            left: left + px(18, s),
                            top: row_y + px(8, s),
                            right: text_r,
                            bottom: row_y + px(30, s),
                        },
                        title,
                        DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
                    );
                    draw_text(
                        mem_dc,
                        st.font_caption,
                        p.secondary,
                        RECT {
                            left: left + px(18, s),
                            top: row_y + px(29, s),
                            right: text_r,
                            bottom: row_y + px(48, s),
                        },
                        d,
                        DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
                    );
                } else {
                    draw_text(
                        mem_dc,
                        st.font_body,
                        p.text,
                        RECT {
                            left: left + px(18, s),
                            top: row_y,
                            right: text_r,
                            bottom: row_y + row_h,
                        },
                        title,
                        DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
                    );
                }
                let tw = px(40, s);
                let th = px(20, s);
                let tr = RECT {
                    left: right - px(18, s) - tw,
                    top: row_y + (row_h - th) / 2,
                    right: right - px(18, s),
                    bottom: row_y + (row_h + th) / 2,
                };
                draw_toggle(canvas, &p, tr, on, hover == Some(id), s);
                hits.push(HitRect {
                    id,
                    rect: RECT {
                        left,
                        top: row_y,
                        right,
                        bottom: row_y + row_h,
                    },
                    footer: false,
                });
            };

        let card_r = 8.0 * s;

        // --- General ---
        draw_section_title(t("常规", "General"), &mut y);
        let gen_h1 = px(56, s);
        canvas.rounded_rect(
            RECT {
                left,
                top: y,
                right,
                bottom: y + gen_h1,
            },
            card_r,
            p.card,
            Some(p.card_border),
            1.0,
        );
        draw_toggle_row(
            &mut canvas,
            &mut st.hits,
            y,
            gen_h1,
            t("启用空格快速预览", "Enable Spacebar quick preview"),
            Some(t(
                "选中文件按空格即可预览，不记录会话和最近历史",
                "Press Space on a selected file without recording history",
            )),
            st.config.enabled,
            HitId::ToggleEnabled,
            st.hover,
        );
        y += gen_h1 + px(8, s);

        let r_h = px(44, s);
        let r_tall = px(54, s);
        let gen_h2 = r_h + r_h + r_tall;
        canvas.rounded_rect(
            RECT {
                left,
                top: y,
                right,
                bottom: y + gen_h2,
            },
            card_r,
            p.card,
            Some(p.card_border),
            1.0,
        );
        draw_toggle_row(
            &mut canvas,
            &mut st.hits,
            y,
            r_h,
            t("在文件资源管理器中生效", "Enable in File Explorer"),
            None,
            st.config.explorer,
            HitId::ToggleExplorer,
            st.hover,
        );
        canvas.fill_rect(
            RECT {
                left,
                top: y + r_h,
                right,
                bottom: y + r_h + 1,
            },
            p.divider,
        );
        draw_toggle_row(
            &mut canvas,
            &mut st.hits,
            y + r_h,
            r_h,
            t("在桌面中生效", "Enable on Desktop"),
            None,
            st.config.desktop,
            HitId::ToggleDesktop,
            st.hover,
        );
        canvas.fill_rect(
            RECT {
                left,
                top: y + r_h * 2,
                right,
                bottom: y + r_h * 2 + 1,
            },
            p.divider,
        );
        draw_toggle_row(
            &mut canvas,
            &mut st.hits,
            y + r_h * 2,
            r_tall,
            t("显示系统托盘图标", "Show system tray icon"),
            Some(t(
                "关闭后可随时再次启动 Winc Peek 打开设置界面",
                "Relaunch Winc Peek anytime to open Settings",
            )),
            st.config.show_tray_icon,
            HitId::ToggleTray,
            st.hover,
        );
        y += gen_h2 + px(8, s);

        canvas.rounded_rect(
            RECT {
                left,
                top: y,
                right,
                bottom: y + gen_h1,
            },
            card_r,
            p.card,
            Some(p.card_border),
            1.0,
        );
        draw_toggle_row(
            &mut canvas,
            &mut st.hits,
            y,
            gen_h1,
            t("开机自动启动", "Start with Windows"),
            Some(t(
                "登录 Windows 后在后台静默运行",
                "Automatically launch silently on sign-in",
            )),
            st.autostart,
            HitId::ToggleAutoStart,
            st.hover,
        );
        y += gen_h1 + px(20, s);

        // --- File Types ---
        draw_section_title(t("文件关联（允许预览的类型）", "Preview File Types"), &mut y);
        canvas.rounded_rect(
            RECT {
                left,
                top: y,
                right,
                bottom: y + gen_h1,
            },
            card_r,
            p.card,
            Some(p.card_border),
            1.0,
        );
        draw_toggle_row(
            &mut canvas,
            &mut st.hits,
            y,
            gen_h1,
            t("预览全部文件", "Preview all files"),
            Some(t(
                "忽略下方扩展名过滤，对所有文件响应空格预览",
                "Ignore the extension filter list below",
            )),
            st.config.all_files,
            HitId::ToggleAllFiles,
            st.hover,
        );
        y += gen_h1 + px(8, s);

        let filter_enabled = !st.config.all_files;
        let filter_h = px(182, s);
        canvas.rounded_rect(
            RECT {
                left,
                top: y,
                right,
                bottom: y + filter_h,
            },
            card_r,
            p.card,
            Some(p.card_border),
            1.0,
        );

        let col_w = (content_w - px(36, s)) / 2;
        let checks = [
            (
                0,
                0,
                st.config.preview_markdown,
                t("Markdown (.md, .mdx, ...)", "Markdown (.md, .mdx, ...)"),
                HitId::CheckMarkdown,
            ),
            (
                0,
                1,
                st.config.preview_code,
                t(
                    "代码与配置 (.c, .cpp, .js, .py, ...)",
                    "Code & config (.c, .cpp, .js, .py, ...)",
                ),
                HitId::CheckCode,
            ),
            (
                1,
                0,
                st.config.preview_text,
                t(
                    "文本与数据 (.txt, .log, .csv, ...)",
                    "Text & data (.txt, .log, .csv, ...)",
                ),
                HitId::CheckText,
            ),
            (
                1,
                1,
                st.config.preview_images,
                t(
                    "图片与 SVG (.png, .jpg, .svg, ...)",
                    "Images & SVG (.png, .jpg, .svg, ...)",
                ),
                HitId::CheckImages,
            ),
            (
                2,
                0,
                st.config.preview_pdf,
                t("PDF 文档 (.pdf)", "PDF (.pdf)"),
                HitId::CheckPdf,
            ),
            (
                2,
                1,
                st.config.preview_office,
                t(
                    "Office / 电子书 (.docx, .xlsx, ...)",
                    "Office & EPUB (.docx, .xlsx, ...)",
                ),
                HitId::CheckOffice,
            ),
        ];
        let cb_sz = px(18, s);
        for (row, col, checked, label, id) in checks {
            let cx = left + px(18, s) + col * col_w;
            let cy = y + px(14, s) + row * px(32, s);
            let box_rc = RECT {
                left: cx,
                top: cy + px(3, s),
                right: cx + cb_sz,
                bottom: cy + px(3, s) + cb_sz,
            };
            draw_checkbox(&mut canvas, &p, box_rc, checked, filter_enabled, s);
            let txt_c = if filter_enabled { p.text } else { p.secondary };
            draw_text(
                mem_dc,
                st.font_body,
                txt_c,
                RECT {
                    left: cx + cb_sz + px(8, s),
                    top: cy,
                    right: cx + col_w - px(8, s),
                    bottom: cy + px(24, s),
                },
                label,
                DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
            );
            st.hits.push(HitRect {
                id,
                rect: RECT {
                    left: cx,
                    top: cy,
                    right: cx + col_w - px(8, s),
                    bottom: cy + px(26, s),
                },
                footer: false,
            });
        }

        draw_text(
            mem_dc,
            st.font_caption,
            p.secondary,
            RECT {
                left: left + px(18, s),
                top: y + px(114, s),
                right: right - px(18, s),
                bottom: y + px(132, s),
            },
            t(
                "自定义扩展名（逗号或空格分隔）",
                "Custom extensions (comma or space separated)",
            ),
            DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0,
        );

        let ext_box_rc = RECT {
            left: left + px(18, s),
            top: y + px(136, s),
            right: right - px(18, s),
            bottom: y + px(168, s),
        };
        canvas.rounded_rect(
            ext_box_rc,
            5.0 * s,
            p.control_bg,
            Some(p.control_border),
            1.0,
        );
        // Position native EDIT control inside the rounded frame.
        let ext_visible = ext_box_rc.bottom > 0 && ext_box_rc.top < view_h;
        unsafe {
            let _ = ShowWindow(
                st.custom_ext_hwnd,
                if ext_visible { SW_SHOW } else { SW_HIDE },
            );
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                st.custom_ext_hwnd,
                filter_enabled,
            );
            if ext_visible {
                let _ = MoveWindow(
                    st.custom_ext_hwnd,
                    ext_box_rc.left + px(8, s),
                    ext_box_rc.top + px(6, s),
                    (ext_box_rc.right - ext_box_rc.left - px(16, s)).max(20),
                    (ext_box_rc.bottom - ext_box_rc.top - px(12, s)).max(16),
                    true,
                );
            }
        }
        y += filter_h + px(8, s);

        // Collapsible "View all supported formats"
        let header_h = px(44, s);
        let q = st
            .format_search
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        let format_summary = if st.formats_expanded {
            let filter_list = |items: &[&str], dot: bool| -> String {
                let matched: Vec<String> = items
                    .iter()
                    .filter(|i| q.is_empty() || i.to_ascii_lowercase().contains(&q))
                    .map(|i| {
                        if dot {
                            format!(".{i}")
                        } else {
                            (*i).to_owned()
                        }
                    })
                    .collect();
                matched.join("  ")
            };
            let mut parts = Vec::new();
            let code_s = filter_list(WINC_CODE_EXTS, true);
            if !code_s.is_empty() {
                parts.push(format!(
                    "{}\n{code_s}",
                    t("代码与配置", "Code & config")
                ));
            }
            let spec_s = filter_list(WINC_SPECIAL_NAMES, false);
            if !spec_s.is_empty() {
                parts.push(format!(
                    "{}\n{spec_s}",
                    t("特殊文件名", "Special filenames")
                ));
            }
            let mut other = Vec::new();
            other.extend_from_slice(MARKDOWN_EXTS);
            other.extend_from_slice(TEXT_EXTS);
            other.extend_from_slice(IMAGE_EXTS);
            other.extend_from_slice(PDF_EXTS);
            other.extend_from_slice(OFFICE_EXTS);
            let other_s = filter_list(&other, true);
            if !other_s.is_empty() {
                parts.push(format!(
                    "{}\n{other_s}",
                    t("文档、图片、PDF 与 Office", "Docs, Images, PDF & Office")
                ));
            }
            if parts.is_empty() {
                t("未找到匹配的扩展名或文件名", "No matching extensions or filenames")
                    .to_owned()
            } else {
                parts.join("\n\n")
            }
        } else {
            String::new()
        };

        let body_text_h = if st.formats_expanded {
            measure_wrapped_height(mem_dc, st.font_caption, content_w - px(36, s), &format_summary)
        } else {
            0
        };
        let exp_h = if st.formats_expanded {
            header_h + px(48, s) + body_text_h + px(16, s)
        } else {
            header_h
        };
        canvas.rounded_rect(
            RECT {
                left,
                top: y,
                right,
                bottom: y + exp_h,
            },
            card_r,
            p.card,
            Some(p.card_border),
            1.0,
        );
        draw_text(
            mem_dc,
            st.font_body,
            p.text,
            RECT {
                left: left + px(18, s),
                top: y,
                right: right - px(44, s),
                bottom: y + header_h,
            },
            &if zh {
                format!(
                    "查看全部支持格式（130 种语言 / {} 扩展名 / {} 特殊文件名）",
                    WINC_CODE_EXTS.len(),
                    WINC_SPECIAL_NAMES.len()
                )
            } else {
                format!(
                    "View all supported formats (130 languages / {} extensions / {} filenames)",
                    WINC_CODE_EXTS.len(),
                    WINC_SPECIAL_NAMES.len()
                )
            },
            DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
        );
        if st.formats_expanded {
            draw_chevron_up(
                &mut canvas,
                (right - px(24, s)) as f32,
                (y + header_h / 2) as f32,
                4.5 * s,
                p.secondary,
                s,
            );
        } else {
            draw_chevron_down(
                &mut canvas,
                (right - px(24, s)) as f32,
                (y + header_h / 2) as f32,
                4.5 * s,
                p.secondary,
                s,
            );
        }
        st.hits.push(HitRect {
            id: HitId::ExpandFormats,
            rect: RECT {
                left,
                top: y,
                right,
                bottom: y + header_h,
            },
            footer: false,
        });

        if st.formats_expanded {
            canvas.fill_rect(
                RECT {
                    left,
                    top: y + header_h,
                    right,
                    bottom: y + header_h + 1,
                },
                p.divider,
            );
            let search_rc = RECT {
                left: left + px(18, s),
                top: y + header_h + px(10, s),
                right: right - px(18, s),
                bottom: y + header_h + px(40, s),
            };
            canvas.rounded_rect(
                search_rc,
                5.0 * s,
                p.control_bg,
                Some(p.control_border),
                1.0,
            );
            let search_visible = search_rc.bottom > 0 && search_rc.top < view_h;
            unsafe {
                let _ = ShowWindow(st.search_hwnd, if search_visible { SW_SHOW } else { SW_HIDE });
                if search_visible {
                    let _ = MoveWindow(
                        st.search_hwnd,
                        search_rc.left + px(8, s),
                        search_rc.top + px(5, s),
                        (search_rc.right - search_rc.left - px(16, s)).max(20),
                        (search_rc.bottom - search_rc.top - px(10, s)).max(16),
                        true,
                    );
                }
            }
            draw_text(
                mem_dc,
                st.font_caption,
                p.secondary,
                RECT {
                    left: left + px(18, s),
                    top: y + header_h + px(48, s),
                    right: right - px(18, s),
                    bottom: y + exp_h - px(12, s),
                },
                &format_summary,
                DT_LEFT.0 | DT_WORDBREAK.0,
            );
        } else {
            unsafe {
                let _ = ShowWindow(st.search_hwnd, SW_HIDE);
            }
        }
        y += exp_h + px(20, s);

        // --- Winc Appearance ---
        draw_section_title(t("Winc 外观与预览", "Winc Appearance"), &mut y);
        let app_h = r_tall + r_h * 5;
        canvas.rounded_rect(
            RECT {
                left,
                top: y,
                right,
                bottom: y + app_h,
            },
            card_r,
            p.card,
            Some(p.card_border),
            1.0,
        );

        let combo_w = px(154, s);
        let combo_h = px(32, s);
        let draw_combo_row = |canvas: &mut Canvas,
                              hits: &mut Vec<HitRect>,
                              row_y: i32,
                              row_h: i32,
                              title: &str,
                              desc: Option<&str>,
                              value: &str,
                              id: HitId,
                              hover: Option<HitId>| {
            let text_r = right - px(28, s) - combo_w;
            if let Some(d) = desc {
                draw_text(
                    mem_dc,
                    st.font_body,
                    p.text,
                    RECT {
                        left: left + px(18, s),
                        top: row_y + px(8, s),
                        right: text_r,
                        bottom: row_y + px(30, s),
                    },
                    title,
                    DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
                );
                draw_text(
                    mem_dc,
                    st.font_caption,
                    p.secondary,
                    RECT {
                        left: left + px(18, s),
                        top: row_y + px(29, s),
                        right: text_r,
                        bottom: row_y + px(48, s),
                    },
                    d,
                    DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
                );
            } else {
                draw_text(
                    mem_dc,
                    st.font_body,
                    p.text,
                    RECT {
                        left: left + px(18, s),
                        top: row_y,
                        right: text_r,
                        bottom: row_y + row_h,
                    },
                    title,
                    DT_SINGLELINE.0 | DT_LEFT.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0,
                );
            }
            let cr = RECT {
                left: right - px(18, s) - combo_w,
                top: row_y + (row_h - combo_h) / 2,
                right: right - px(18, s),
                bottom: row_y + (row_h + combo_h) / 2,
            };
            draw_combo(canvas, mem_dc, &p, st.font_body, cr, value, hover == Some(id), s);
            hits.push(HitRect {
                id,
                rect: cr,
                footer: false,
            });
        };

        let mode_lbl = theme_label(APPEARANCE_MODES, &st.winc_mode, zh);
        let light_lbl = theme_label(LIGHT_THEMES, &st.winc_light, zh);
        let dark_lbl = theme_label(DARK_THEMES, &st.winc_dark, zh);

        draw_combo_row(
            &mut canvas,
            &mut st.hits,
            y,
            r_tall,
            t("外观模式", "Appearance mode"),
            Some(t(
                "独立配置，不影响已安装的 Winc",
                "Stored separately from installed Winc",
            )),
            &mode_lbl,
            HitId::ComboMode,
            st.hover,
        );
        canvas.fill_rect(
            RECT {
                left,
                top: y + r_tall,
                right,
                bottom: y + r_tall + 1,
            },
            p.divider,
        );
        draw_combo_row(
            &mut canvas,
            &mut st.hits,
            y + r_tall,
            r_h,
            t("浅色主题", "Light theme"),
            None,
            &light_lbl,
            HitId::ComboLight,
            st.hover,
        );
        canvas.fill_rect(
            RECT {
                left,
                top: y + r_tall + r_h,
                right,
                bottom: y + r_tall + r_h + 1,
            },
            p.divider,
        );
        draw_combo_row(
            &mut canvas,
            &mut st.hits,
            y + r_tall + r_h,
            r_h,
            t("深色主题", "Dark theme"),
            None,
            &dark_lbl,
            HitId::ComboDark,
            st.hover,
        );
        canvas.fill_rect(
            RECT {
                left,
                top: y + r_tall + r_h * 2,
                right,
                bottom: y + r_tall + r_h * 2 + 1,
            },
            p.divider,
        );

        let font_lbl = theme_label(EDITOR_FONTS, &st.winc_font, zh);
        let size_lbl = theme_label(FONT_SIZES, &st.winc_font_size, zh);
        let lh_lbl = theme_label(LINE_HEIGHTS, &st.winc_line_height, zh);

        draw_combo_row(
            &mut canvas,
            &mut st.hits,
            y + r_tall + r_h * 2,
            r_h,
            t("代码字体", "Editor font"),
            None,
            &font_lbl,
            HitId::ComboFont,
            st.hover,
        );
        canvas.fill_rect(
            RECT {
                left,
                top: y + r_tall + r_h * 3,
                right,
                bottom: y + r_tall + r_h * 3 + 1,
            },
            p.divider,
        );
        draw_combo_row(
            &mut canvas,
            &mut st.hits,
            y + r_tall + r_h * 3,
            r_h,
            t("字号", "Font size"),
            None,
            &size_lbl,
            HitId::ComboFontSize,
            st.hover,
        );
        canvas.fill_rect(
            RECT {
                left,
                top: y + r_tall + r_h * 4,
                right,
                bottom: y + r_tall + r_h * 4 + 1,
            },
            p.divider,
        );
        draw_combo_row(
            &mut canvas,
            &mut st.hits,
            y + r_tall + r_h * 4,
            r_h,
            t("行高", "Line height"),
            None,
            &lh_lbl,
            HitId::ComboLineHeight,
            st.hover,
        );
        y += app_h + px(24, s);

        st.content_h = y + st.scroll_y;
        let max_scroll = (st.content_h - view_h).max(0);
        if st.scroll_y > max_scroll {
            st.scroll_y = max_scroll;
        }

        // Scrollbar thumb
        if st.content_h > view_h {
            let track_h = view_h - px(8, s);
            let thumb_h = ((view_h as f32 / st.content_h as f32) * track_h as f32)
                .round()
                .max(px(28, s) as f32) as i32;
            let thumb_y = px(4, s)
                + ((st.scroll_y as f32 / max_scroll.max(1) as f32) * (track_h - thumb_h) as f32)
                    .round() as i32;
            canvas.rounded_rect(
                RECT {
                    left: w - px(8, s),
                    top: thumb_y,
                    right: w - px(3, s),
                    bottom: thumb_y + thumb_h,
                },
                2.5 * s,
                p.thumb,
                None,
                0.0,
            );
        }

        // --- Sticky Footer Bar (No Save & Apply button — instant live save) ---
        canvas.fill_rect(
            RECT {
                left: 0,
                top: view_h,
                right: w,
                bottom: h,
            },
            p.footer_bg,
        );
        canvas.fill_rect(
            RECT {
                left: 0,
                top: view_h,
                right: w,
                bottom: view_h + 1,
            },
            p.card_border,
        );
        let fb_h = px(32, s);
        let fb_y = view_h + (footer_h - fb_h) / 2;
        let cfg_w = px(108, s);
        let cfg_rc = RECT {
            left,
            top: fb_y,
            right: left + cfg_w,
            bottom: fb_y + fb_h,
        };
        draw_button(
            &mut canvas,
            mem_dc,
            &p,
            st.font_body,
            cfg_rc,
            t("打开配置目录", "Open Config"),
            st.hover == Some(HitId::BtnOpenConfig),
            s,
        );
        st.hits.push(HitRect {
            id: HitId::BtnOpenConfig,
            rect: cfg_rc,
            footer: true,
        });

        let exit_w = px(92, s);
        let exit_rc = RECT {
            left: cfg_rc.right + px(10, s),
            top: fb_y,
            right: cfg_rc.right + px(10, s) + exit_w,
            bottom: fb_y + fb_h,
        };
        draw_button(
            &mut canvas,
            mem_dc,
            &p,
            st.font_body,
            exit_rc,
            t("退出程序", "Exit Peek"),
            st.hover == Some(HitId::BtnExit),
            s,
        );
        st.hits.push(HitRect {
            id: HitId::BtnExit,
            rect: exit_rc,
            footer: true,
        });
    });

    // Exclude visible child EDIT boxes to avoid flicker over native controls.
    SETTINGS.with(|s| {
        if let Some(st) = s.borrow().as_ref() {
            for child in [st.custom_ext_hwnd, st.search_hwnd] {
                if unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(child) }
                    .as_bool()
                {
                    let mut r = RECT::default();
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(child, &mut r);
                        let mut pt1 = POINT { x: r.left, y: r.top };
                        let mut pt2 = POINT { x: r.right, y: r.bottom };
                        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt1);
                        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt2);
                        let _ = ExcludeClipRect(hdc, pt1.x, pt1.y, pt2.x, pt2.y);
                    }
                }
            }
        }
    });

    unsafe {
        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        let _ = EndPaint(hwnd, &ps);
    }
}
