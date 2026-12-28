//! Windows implementation of `winc-peek`:
//! - Single-instance enforcement (relaunching opens the Settings window).
//! - Low-level keyboard hook (`WH_KEYBOARD_LL`) for bare `Space`.
//! - Windows 11 active-tab detection (`ShellTabWindowClass`) + COM `IShellWindows`.
//! - System tray icon with context menu (`Shell_NotifyIconW`).
//! - Native Win32 Settings dialog (file associations, auto-start, Start Menu registration).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Foundation::{
    COLORREF, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::{
    CLIP_DEFAULT_PRECIS, COLOR_WINDOW, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DEFAULT_QUALITY, DeleteObject, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC, HFONT,
    OUT_DEFAULT_PRECIS, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    DVASPECT_CONTENT, FORMATETC, IDataObject, IServiceProvider, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    DragQueryFileW, ExtractIconExW, HDROP, IShellBrowser, IShellWindows, IWebBrowserApp, NIF_ICON,
    NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, SID_STopLevelBrowser,
    SVGIO_SELECTION, SWC_DESKTOP, SWFO_NEEDDISPATCH, Shell_NotifyIconW, ShellExecuteW,
    ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW, GUITHREADINFO,
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetMessageW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, HICON, IDC_ARROW,
    IDI_APPLICATION, IsWindow, IsWindowVisible, KBDLLHOOKSTRUCT, LoadCursorW, LoadIconW,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage,
    PostThreadMessageW, RegisterClassW, RegisterWindowMessageW, SW_RESTORE, SW_SHOW,
    SendMessageW, SetForegroundWindow, SetWindowsHookExW, ShowWindow, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP,
    WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP,
    WM_SETFONT, WM_SYSKEYDOWN, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_EX_CLIENTEDGE, WS_MINIMIZEBOX,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{Interface, PCWSTR, w};

use crate::config::Config;
use crate::registry;

const MAIN_CLASS: PCWSTR = w!("WincPeekMainWindow");
const SETTINGS_CLASS: PCWSTR = w!("WincPeekSettingsWindow");

const WM_APP_TOGGLE_PREVIEW: u32 = WM_APP + 1;
const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 2;
const WM_APP_TRAY: u32 = WM_APP + 3;

const WM_CTLCOLORSTATIC: u32 = 0x0138;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: usize = 1;
const BST_UNCHECKED: usize = 0;

const BS_PUSHBUTTON: u32 = 0x0000;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const BS_GROUPBOX: u32 = 0x0007;
const ES_AUTOHSCROLL: u32 = 0x0080;

const TRAY_ICON_ID: u32 = 1;

// Tray menu command IDs.
const ID_TRAY_SETTINGS: usize = 1001;
const ID_TRAY_TOGGLE: usize = 1002;
const ID_TRAY_AUTOSTART: usize = 1003;
const ID_TRAY_EXIT: usize = 1004;

// Settings dialog control IDs.
const ID_CHK_ENABLED: isize = 2001;
const ID_CHK_EXPLORER: isize = 2002;
const ID_CHK_DESKTOP: isize = 2003;
const ID_CHK_TRAY: isize = 2004;
const ID_CHK_AUTOSTART: isize = 2005;
const ID_CHK_REGISTER: isize = 2006;
const ID_CHK_ALL_FILES: isize = 2010;
const ID_CHK_MARKDOWN: isize = 2011;
const ID_CHK_CODE: isize = 2012;
const ID_CHK_TEXT: isize = 2013;
const ID_CHK_IMAGES: isize = 2014;
const ID_CHK_PDF: isize = 2015;
const ID_CHK_OFFICE: isize = 2016;
const ID_EDIT_CUSTOM: isize = 2020;
const ID_BTN_SAVE: isize = 2030;
const ID_BTN_CANCEL: isize = 2031;
const ID_BTN_OPEN_DIR: isize = 2032;
const ID_BTN_EXIT: isize = 2033;

static MAIN_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static PREVIEW_PID: AtomicU32 = AtomicU32::new(0);
static HOOK_ENABLED: AtomicBool = AtomicBool::new(true);
static HOOK_EXPLORER: AtomicBool = AtomicBool::new(true);
static HOOK_DESKTOP: AtomicBool = AtomicBool::new(true);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

struct AppState {
    config: Config,
    main_hwnd: HWND,
    settings_hwnd: HWND,
    tray_icon: HICON,
    tray_added: bool,
    font_regular: HFONT,
    font_bold: HFONT,
    preview_child: Option<Child>,
    // Settings control handles.
    chk_enabled: HWND,
    chk_explorer: HWND,
    chk_desktop: HWND,
    chk_tray: HWND,
    chk_autostart: HWND,
    chk_register: HWND,
    chk_all_files: HWND,
    chk_markdown: HWND,
    chk_code: HWND,
    chk_text: HWND,
    chk_images: HWND,
    chk_pdf: HWND,
    chk_office: HWND,
    edit_custom: HWND,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            config: Config::default(),
            main_hwnd: HWND::default(),
            settings_hwnd: HWND::default(),
            tray_icon: HICON::default(),
            tray_added: false,
            font_regular: HFONT::default(),
            font_bold: HFONT::default(),
            preview_child: None,
            chk_enabled: HWND::default(),
            chk_explorer: HWND::default(),
            chk_desktop: HWND::default(),
            chk_tray: HWND::default(),
            chk_autostart: HWND::default(),
            chk_register: HWND::default(),
            chk_all_files: HWND::default(),
            chk_markdown: HWND::default(),
            chk_code: HWND::default(),
            chk_text: HWND::default(),
            chk_images: HWND::default(),
            chk_pdf: HWND::default(),
            chk_office: HWND::default(),
            edit_custom: HWND::default(),
        }
    }
}

thread_local! {
    static STATE: RefCell<AppState> = RefCell::new(AppState::default());
}

fn is_zh() -> bool {
    // SAFETY: `GetUserDefaultUILanguage` has no preconditions.
    let lang = unsafe { GetUserDefaultUILanguage() };
    (lang & 0x03FF) == 0x0004
}

fn t(zh: &'static str, en: &'static str) -> &'static str {
    if is_zh() { zh } else { en }
}

fn utf16_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn sync_hook_flags(cfg: &Config) {
    HOOK_ENABLED.store(cfg.enabled, Ordering::Release);
    HOOK_EXPLORER.store(cfg.explorer, Ordering::Release);
    HOOK_DESKTOP.store(cfg.desktop, Ordering::Release);
}

/// Starts the single-instance Spacebar quick-preview daemon.
pub fn run() {
    // SAFETY: Creating a named mutex for single-instance enforcement.
    let _mutex = unsafe { CreateMutexW(None, false, w!("Local\\WincPeekSingleton")) };
    // SAFETY: Checking `GetLastError` immediately after `CreateMutexW`.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // Relaunching while already running brings up the Settings window.
        // SAFETY: Looking up the existing hidden main window by class name.
        if let Ok(existing) = unsafe { FindWindowW(MAIN_CLASS, None) }
            && !existing.is_invalid()
        {
            // SAFETY: Posting our custom show-settings message to the running instance.
            let _ = unsafe { PostMessageW(Some(existing), WM_APP_SHOW_SETTINGS, WPARAM(0), LPARAM(0)) };
        }
        return;
    }

    // SAFETY: Initializing STA COM on the main thread for `IShellWindows` and `IShellLinkW`.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let com_ok = com_hr.is_ok();

    // SAFETY: `GetCurrentThreadId` has no preconditions.
    let thread_id = unsafe { GetCurrentThreadId() };
    MAIN_THREAD_ID.store(thread_id, Ordering::Release);

    // SAFETY: `GetModuleHandleW(None)` returns the current executable module handle.
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
        if com_ok {
            // SAFETY: Paired with `CoInitializeEx`.
            unsafe { CoUninitialize() };
        }
        return;
    };
    let hinst: HINSTANCE = module.into();

    // SAFETY: Registering the standard `TaskbarCreated` message to restore the tray icon after Explorer restarts.
    TASKBAR_CREATED_MSG.store(
        unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        Ordering::Release,
    );

    let cfg = Config::load();
    sync_hook_flags(&cfg);

    let tray_icon = load_app_icon(hinst);
    register_window_classes(hinst, tray_icon);
    let (font_regular, font_bold) = create_ui_fonts();

    // SAFETY: Creating a hidden top-level message window to own the tray icon and receive relaunch messages.
    let main_hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            MAIN_CLASS,
            w!("Winc Peek"),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        )
    }
    .unwrap_or_default();

    if main_hwnd.is_invalid() {
        if com_ok {
            // SAFETY: Paired with `CoInitializeEx`.
            unsafe { CoUninitialize() };
        }
        return;
    }

    STATE.with(|st| {
        let mut st = st.borrow_mut();
        st.config = cfg;
        st.main_hwnd = main_hwnd;
        st.tray_icon = tray_icon;
        st.font_regular = font_regular;
        st.font_bold = font_bold;
    });

    update_tray_icon();

    // SAFETY: Installing a process-owned low-level keyboard hook on this message-loop thread.
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(hinst), 0) };

    let mut msg = MSG::default();
    // SAFETY: Standard Win32 message loop.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        if msg.message == WM_APP_TOGGLE_PREVIEW {
            let fg = HWND(msg.wParam.0 as *mut _);
            handle_toggle_preview(fg);
            continue;
        }
        // SAFETY: Dispatching retrieved message.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    if let Ok(hook) = hook {
        // SAFETY: Removing the installed keyboard hook.
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
    remove_tray_icon();

    STATE.with(|st| {
        let st = st.borrow();
        // SAFETY: Releasing GDI fonts created by `CreateFontW`.
        unsafe {
            if !st.font_regular.is_invalid() {
                let _ = DeleteObject(st.font_regular.into());
            }
            if !st.font_bold.is_invalid() {
                let _ = DeleteObject(st.font_bold.into());
            }
        }
    });

    if com_ok {
        // SAFETY: Paired with successful `CoInitializeEx`.
        unsafe { CoUninitialize() };
    }
}

fn register_window_classes(hinst: HINSTANCE, app_icon: HICON) {
    // SAFETY: `LoadCursorW` for standard arrow cursor.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    let bg = HBRUSH((COLOR_WINDOW.0 + 1) as *mut _);

    let main_wc = WNDCLASSW {
        lpfnWndProc: Some(main_wnd_proc),
        hInstance: hinst,
        hIcon: app_icon,
        lpszClassName: MAIN_CLASS,
        ..Default::default()
    };
    // SAFETY: Registering the hidden main window class.
    unsafe {
        let _ = RegisterClassW(&main_wc);
    }

    let settings_wc = WNDCLASSW {
        lpfnWndProc: Some(settings_wnd_proc),
        hInstance: hinst,
        hIcon: app_icon,
        hCursor: cursor,
        hbrBackground: bg,
        lpszClassName: SETTINGS_CLASS,
        ..Default::default()
    };
    // SAFETY: Registering the settings dialog window class.
    unsafe {
        let _ = RegisterClassW(&settings_wc);
    }
}

fn load_app_icon(hinst: HINSTANCE) -> HICON {
    // Load Winc Peek's own embedded icon resource (ID 1 from build.rs).
    // SAFETY: Integer resource ID 1 matches `res.set_icon_with_id("assets/winc-peek.ico", "1")`.
    if let Ok(icon) = unsafe { LoadIconW(Some(hinst), PCWSTR(1 as *const u16)) }
        && !icon.is_invalid()
    {
        return icon;
    }
    // Fallback: extract small icon directly from our own executable.
    if let Ok(exe) = std::env::current_exe() {
        let wide = utf16_null(&exe.to_string_lossy());
        let mut small = HICON::default();
        // SAFETY: Extracting the first small icon from `winc-peek.exe`.
        let count = unsafe {
            ExtractIconExW(
                PCWSTR::from_raw(wide.as_ptr()),
                0,
                None,
                Some(&mut small),
                1,
            )
        };
        if count > 0 && !small.is_invalid() {
            return small;
        }
    }
    // SAFETY: Fallback to standard application icon.
    unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default()
}

fn create_ui_fonts() -> (HFONT, HFONT) {
    let face = if is_zh() {
        w!("Microsoft YaHei UI")
    } else {
        w!("Segoe UI")
    };
    // SAFETY: Creating standard UI fonts.
    let regular = unsafe {
        CreateFontW(
            -13,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
            face,
        )
    };
    // SAFETY: Creating semibold UI font for section labels.
    let bold = unsafe {
        CreateFontW(
            -13,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
            face,
        )
    };
    (regular, bold)
}

fn add_tray_icon() {
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        if st.tray_added || st.main_hwnd.is_invalid() {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: st.main_hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: st.tray_icon,
            ..Default::default()
        };
        let tip = if st.config.enabled {
            t("Winc Peek - 空格快速预览（已启用）", "Winc Peek - Quick Preview (On)")
        } else {
            t("Winc Peek - 空格快速预览（已暂停）", "Winc Peek - Quick Preview (Paused)")
        };
        for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = src;
        }
        // SAFETY: `nid` is fully initialized with a valid window handle and icon.
        if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
            st.tray_added = true;
        }
    });
}

fn remove_tray_icon() {
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        if !st.tray_added {
            return;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: st.main_hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        // SAFETY: Deleting the tray icon owned by `main_hwnd`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        st.tray_added = false;
    });
}

fn update_tray_icon() {
    let should_show = STATE.with(|st| st.borrow().config.show_tray_icon);
    remove_tray_icon();
    if should_show {
        add_tray_icon();
    }
}

fn show_tray_menu(hwnd: HWND) {
    // SAFETY: Creating a popup context menu.
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let (enabled, autostart) = STATE.with(|st| {
        (st.borrow().config.enabled, registry::is_auto_start_enabled())
    });

    let s_settings = utf16_null(t("设置...", "Settings..."));
    let s_toggle = utf16_null(t("启用空格预览", "Enable Spacebar Preview"));
    let s_auto = utf16_null(t("开机自动启动", "Start with Windows"));
    let s_exit = utf16_null(t("退出 Winc Peek", "Exit Winc Peek"));

    // SAFETY: Appending valid null-terminated UTF-16 menu items.
    unsafe {
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_SETTINGS, PCWSTR::from_raw(s_settings.as_ptr()));
        let _ = AppendMenuW(
            menu,
            MF_STRING | if enabled { MF_CHECKED } else { MF_UNCHECKED },
            ID_TRAY_TOGGLE,
            PCWSTR::from_raw(s_toggle.as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if autostart { MF_CHECKED } else { MF_UNCHECKED },
            ID_TRAY_AUTOSTART,
            PCWSTR::from_raw(s_auto.as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, PCWSTR::from_raw(s_exit.as_ptr()));
    }

    let mut pt = POINT::default();
    // SAFETY: Retrieving cursor position and displaying the tray popup menu.
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, Some(0), hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_msg = TASKBAR_CREATED_MSG.load(Ordering::Acquire);
    if taskbar_msg != 0 && msg == taskbar_msg {
        update_tray_icon();
        return LRESULT(0);
    }

    match msg {
        WM_APP_SHOW_SETTINGS => {
            open_settings_window();
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONDBLCLK => open_settings_window(),
                WM_RBUTTONUP => show_tray_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            match id {
                ID_TRAY_SETTINGS => open_settings_window(),
                ID_TRAY_TOGGLE => {
                    STATE.with(|st| {
                        let mut st = st.borrow_mut();
                        st.config.enabled = !st.config.enabled;
                        sync_hook_flags(&st.config);
                        let _ = st.config.save();
                    });
                    update_tray_icon();
                }
                ID_TRAY_AUTOSTART => {
                    let next = !registry::is_auto_start_enabled();
                    registry::set_auto_start(next);
                }
                ID_TRAY_EXIT => {
                    // SAFETY: Exiting the background daemon cleanly.
                    unsafe { PostQuitMessage(0) };
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: Exiting message loop when main window is destroyed.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: Forwarding unhandled messages to default window procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn open_settings_window() {
    let existing = STATE.with(|st| st.borrow().settings_hwnd);
    // SAFETY: Checking if the Settings window is already open.
    if !existing.is_invalid() && unsafe { IsWindow(Some(existing)) }.as_bool() {
        load_controls_from_state();
        // SAFETY: Restoring and focusing the existing Settings window.
        unsafe {
            let _ = ShowWindow(existing, SW_RESTORE);
            let _ = SetForegroundWindow(existing);
        }
        return;
    }

    // SAFETY: Getting current executable module handle.
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    let hinst: HINSTANCE = module.into();
    let title = utf16_null(t("Winc Peek 设置", "Winc Peek Settings"));

    // SAFETY: Creating the Settings top-level window.
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            Default::default(),
            SETTINGS_CLASS,
            PCWSTR::from_raw(title.as_ptr()),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            240,
            160,
            490,
            515,
            None,
            None,
            Some(hinst),
            None,
        )
    }) else {
        return;
    };

    let (font_reg, font_bold) = STATE.with(|st| {
        let mut st = st.borrow_mut();
        st.settings_hwnd = hwnd;
        (st.font_regular, st.font_bold)
    });

    let mk_ctrl = |class: PCWSTR, text: &str, style: u32, ex: u32, x: i32, y: i32, w: i32, h: i32, id: isize, font: HFONT| -> HWND {
        let txt = utf16_null(text);
        // SAFETY: Creating child controls inside the Settings window.
        let ctrl = unsafe {
            CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(ex),
                class,
                PCWSTR::from_raw(txt.as_ptr()),
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(style | WS_CHILD.0 | WS_VISIBLE.0),
                x,
                y,
                w,
                h,
                Some(hwnd),
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut _)),
                Some(hinst),
                None,
            )
        }
        .unwrap_or_default();
        if !ctrl.is_invalid() && !font.is_invalid() {
            // SAFETY: Applying UI font to child control.
            unsafe {
                SendMessageW(ctrl, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            }
        }
        ctrl
    };

    // Group 1: General
    mk_ctrl(
        w!("BUTTON"),
        t("常规", "General"),
        BS_GROUPBOX,
        0,
        16,
        12,
        442,
        178,
        0,
        font_bold,
    );
    let chk_enabled = mk_ctrl(
        w!("BUTTON"),
        t("启用空格快速预览", "Enable Spacebar quick preview"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        36,
        400,
        22,
        ID_CHK_ENABLED,
        font_reg,
    );
    let chk_explorer = mk_ctrl(
        w!("BUTTON"),
        t("在文件资源管理器中生效", "Enable in File Explorer"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        60,
        200,
        22,
        ID_CHK_EXPLORER,
        font_reg,
    );
    let chk_desktop = mk_ctrl(
        w!("BUTTON"),
        t("在桌面中生效", "Enable on Desktop"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        244,
        60,
        196,
        22,
        ID_CHK_DESKTOP,
        font_reg,
    );
    let chk_tray = mk_ctrl(
        w!("BUTTON"),
        t("显示系统托盘图标（关闭后可再次双击 exe 拉起本界面）", "Show system tray icon (relaunch exe to open Settings)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        86,
        412,
        22,
        ID_CHK_TRAY,
        font_reg,
    );
    let chk_autostart = mk_ctrl(
        w!("BUTTON"),
        t("开机自动启动 (HKCU\\...\\Run)", "Start with Windows (HKCU\\...\\Run)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        114,
        400,
        22,
        ID_CHK_AUTOSTART,
        font_reg,
    );
    let chk_register = mk_ctrl(
        w!("BUTTON"),
        t("添加到 Windows 开始菜单与 App Paths 注册入口", "Register in Start Menu and Windows App Paths"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        142,
        410,
        22,
        ID_CHK_REGISTER,
        font_reg,
    );

    // Group 2: File associations / extensions
    mk_ctrl(
        w!("BUTTON"),
        t("文件关联（允许空格预览的文件类型）", "File Types (Extensions Previewed on Space)"),
        BS_GROUPBOX,
        0,
        16,
        204,
        442,
        214,
        0,
        font_bold,
    );
    let chk_all_files = mk_ctrl(
        w!("BUTTON"),
        t("预览全部文件（不限制扩展名）", "Preview all files (ignore extension filter)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        228,
        400,
        22,
        ID_CHK_ALL_FILES,
        font_reg,
    );
    let chk_markdown = mk_ctrl(
        w!("BUTTON"),
        t("Markdown (.md, .markdown, .mdx)", "Markdown (.md, .markdown, .mdx)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        254,
        400,
        22,
        ID_CHK_MARKDOWN,
        font_reg,
    );
    let chk_code = mk_ctrl(
        w!("BUTTON"),
        t("代码与配置 (.rs, .py, .js, .ts, .json, .toml, ...)", "Code & config (.rs, .py, .js, .ts, .json, .toml, ...)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        278,
        400,
        22,
        ID_CHK_CODE,
        font_reg,
    );
    let chk_text = mk_ctrl(
        w!("BUTTON"),
        t("文本与数据 (.txt, .log, .csv, .tsv, .tex)", "Text & data (.txt, .log, .csv, .tsv, .tex)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        302,
        400,
        22,
        ID_CHK_TEXT,
        font_reg,
    );
    let chk_images = mk_ctrl(
        w!("BUTTON"),
        t("图片与 SVG (.png, .jpg, .webp, .gif, .svg, ...)", "Images & SVG (.png, .jpg, .webp, .gif, .svg, ...)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        326,
        215,
        22,
        ID_CHK_IMAGES,
        font_reg,
    );
    let chk_pdf = mk_ctrl(
        w!("BUTTON"),
        t("PDF 文档 (.pdf)", "PDF (.pdf)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        258,
        326,
        180,
        22,
        ID_CHK_PDF,
        font_reg,
    );
    let chk_office = mk_ctrl(
        w!("BUTTON"),
        t("Office / 电子书 / 压缩包 (.docx, .xlsx, .pptx, .epub, .zip)", "Office / EPUB / ZIP (.docx, .xlsx, .pptx, .epub, .zip)"),
        BS_AUTOCHECKBOX | WS_TABSTOP.0,
        0,
        32,
        350,
        412,
        22,
        ID_CHK_OFFICE,
        font_reg,
    );
    mk_ctrl(
        w!("STATIC"),
        t("自定义扩展名:", "Custom exts:"),
        0,
        0,
        32,
        382,
        96,
        22,
        0,
        font_reg,
    );
    let edit_custom = mk_ctrl(
        w!("EDIT"),
        "",
        ES_AUTOHSCROLL | WS_TABSTOP.0,
        WS_EX_CLIENTEDGE.0,
        132,
        379,
        308,
        24,
        ID_EDIT_CUSTOM,
        font_reg,
    );

    // Bottom buttons
    mk_ctrl(
        w!("BUTTON"),
        t("打开配置目录", "Open Config"),
        BS_PUSHBUTTON | WS_TABSTOP.0,
        0,
        16,
        432,
        106,
        30,
        ID_BTN_OPEN_DIR,
        font_reg,
    );
    mk_ctrl(
        w!("BUTTON"),
        t("退出程序", "Exit Peek"),
        BS_PUSHBUTTON | WS_TABSTOP.0,
        0,
        130,
        432,
        90,
        30,
        ID_BTN_EXIT,
        font_reg,
    );
    mk_ctrl(
        w!("BUTTON"),
        t("取消", "Cancel"),
        BS_PUSHBUTTON | WS_TABSTOP.0,
        0,
        282,
        432,
        82,
        30,
        ID_BTN_CANCEL,
        font_reg,
    );
    mk_ctrl(
        w!("BUTTON"),
        t("保存", "Save"),
        BS_DEFPUSHBUTTON | WS_TABSTOP.0,
        0,
        374,
        432,
        84,
        30,
        ID_BTN_SAVE,
        font_reg,
    );

    STATE.with(|st| {
        let mut st = st.borrow_mut();
        st.chk_enabled = chk_enabled;
        st.chk_explorer = chk_explorer;
        st.chk_desktop = chk_desktop;
        st.chk_tray = chk_tray;
        st.chk_autostart = chk_autostart;
        st.chk_register = chk_register;
        st.chk_all_files = chk_all_files;
        st.chk_markdown = chk_markdown;
        st.chk_code = chk_code;
        st.chk_text = chk_text;
        st.chk_images = chk_images;
        st.chk_pdf = chk_pdf;
        st.chk_office = chk_office;
        st.edit_custom = edit_custom;
    });

    load_controls_from_state();

    // SAFETY: Showing and focusing the newly created Settings window.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

fn set_checked(ctrl: HWND, checked: bool) {
    let val = if checked { BST_CHECKED } else { BST_UNCHECKED };
    // SAFETY: Setting checkbox state via `BM_SETCHECK`.
    unsafe {
        SendMessageW(ctrl, BM_SETCHECK, Some(WPARAM(val)), Some(LPARAM(0)));
    }
}

fn is_checked(ctrl: HWND) -> bool {
    // SAFETY: Querying checkbox state via `BM_GETCHECK`.
    unsafe { SendMessageW(ctrl, BM_GETCHECK, Some(WPARAM(0)), Some(LPARAM(0))) }.0 as usize
        == BST_CHECKED
}

fn get_edit_text(ctrl: HWND) -> String {
    // SAFETY: Querying text length of the edit control.
    let len = unsafe { GetWindowTextLengthW(ctrl) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    // SAFETY: Reading edit control text into `buf`.
    let written = unsafe { GetWindowTextW(ctrl, &mut buf) };
    String::from_utf16_lossy(&buf[..written as usize])
}

fn set_edit_text(ctrl: HWND, text: &str) {
    let wide = utf16_null(text);
    // SAFETY: Setting text on an edit control via `WM_SETTEXT` (0x000C).
    unsafe {
        SendMessageW(
            ctrl,
            0x000C,
            Some(WPARAM(0)),
            Some(LPARAM(wide.as_ptr() as isize)),
        );
    }
}

fn update_extension_controls_enabled() {
    STATE.with(|st| {
        let st = st.borrow();
        let enable_specific = !is_checked(st.chk_all_files);
        for ctrl in [
            st.chk_markdown,
            st.chk_code,
            st.chk_text,
            st.chk_images,
            st.chk_pdf,
            st.chk_office,
            st.edit_custom,
        ] {
            // SAFETY: Updating enabled state of child controls.
            unsafe {
                let _ = EnableWindow(ctrl, enable_specific);
            }
        }
    });
}

fn load_controls_from_state() {
    let autostart = registry::is_auto_start_enabled();
    let registered = registry::is_registered();
    STATE.with(|st| {
        let st = st.borrow();
        set_checked(st.chk_enabled, st.config.enabled);
        set_checked(st.chk_explorer, st.config.explorer);
        set_checked(st.chk_desktop, st.config.desktop);
        set_checked(st.chk_tray, st.config.show_tray_icon);
        set_checked(st.chk_autostart, autostart);
        set_checked(st.chk_register, registered);
        set_checked(st.chk_all_files, st.config.all_files);
        set_checked(st.chk_markdown, st.config.preview_markdown);
        set_checked(st.chk_code, st.config.preview_code);
        set_checked(st.chk_text, st.config.preview_text);
        set_checked(st.chk_images, st.config.preview_images);
        set_checked(st.chk_pdf, st.config.preview_pdf);
        set_checked(st.chk_office, st.config.preview_office);
        set_edit_text(st.edit_custom, &st.config.custom_extensions);
    });
    update_extension_controls_enabled();
}

fn save_settings_from_controls() {
    let (autostart, registered) = STATE.with(|st| {
        let mut st = st.borrow_mut();
        st.config.enabled = is_checked(st.chk_enabled);
        st.config.explorer = is_checked(st.chk_explorer);
        st.config.desktop = is_checked(st.chk_desktop);
        st.config.show_tray_icon = is_checked(st.chk_tray);
        st.config.all_files = is_checked(st.chk_all_files);
        st.config.preview_markdown = is_checked(st.chk_markdown);
        st.config.preview_code = is_checked(st.chk_code);
        st.config.preview_text = is_checked(st.chk_text);
        st.config.preview_images = is_checked(st.chk_images);
        st.config.preview_pdf = is_checked(st.chk_pdf);
        st.config.preview_office = is_checked(st.chk_office);
        st.config.custom_extensions = get_edit_text(st.edit_custom).trim().to_owned();
        sync_hook_flags(&st.config);
        let _ = st.config.save();
        (is_checked(st.chk_autostart), is_checked(st.chk_register))
    });
    registry::set_auto_start(autostart);
    registry::set_registered(registered);
    update_tray_icon();
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wparam.0 as *mut _);
            // SAFETY: Setting clean white background for static labels and checkboxes.
            unsafe {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(0x0020_2020));
            }
            LRESULT((COLOR_WINDOW.0 + 1) as isize)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as isize;
            match id {
                ID_CHK_ALL_FILES => update_extension_controls_enabled(),
                ID_BTN_SAVE => {
                    save_settings_from_controls();
                    // SAFETY: Closing only the Settings window; daemon stays alive.
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
                ID_BTN_CANCEL => {
                    // SAFETY: Closing only the Settings window.
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
                ID_BTN_OPEN_DIR => {
                    let dir = Config::config_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let wide = utf16_null(&dir.to_string_lossy());
                    // SAFETY: Opening the config folder in File Explorer.
                    unsafe {
                        ShellExecuteW(
                            Some(hwnd),
                            w!("open"),
                            PCWSTR::from_raw(wide.as_ptr()),
                            None,
                            None,
                            SW_SHOW,
                        );
                    }
                }
                ID_BTN_EXIT => {
                    // SAFETY: Quitting the entire `winc-peek` process.
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                        PostQuitMessage(0);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: Closing Settings destroys only the dialog, keeping the tray daemon running.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            STATE.with(|st| {
                st.borrow_mut().settings_hwnd = HWND::default();
            });
            LRESULT(0)
        }
        // SAFETY: Forwarding unhandled messages to default window procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Low-level keyboard hook callback.
///
/// Only performs fast window-class and focus-control checks so Windows never
/// times out the hook; COM selection lookup and process spawning run on the
/// main message loop thread via `WM_APP_TOGGLE_PREVIEW`.
unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: For `code >= 0`, `lparam` points to a valid `KBDLLHOOKSTRUCT`.
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if kb.vkCode == u32::from(VK_SPACE.0) && !any_modifier_down() {
            // SAFETY: `GetForegroundWindow` is safe to call from a hook.
            let fg = unsafe { GetForegroundWindow() };
            if !fg.is_invalid() && should_intercept(fg) {
                let tid = MAIN_THREAD_ID.load(Ordering::Acquire);
                if tid != 0 {
                    // SAFETY: Posting a custom message to the main loop thread.
                    let _ = unsafe {
                        PostThreadMessageW(
                            tid,
                            WM_APP_TOGGLE_PREVIEW,
                            WPARAM(fg.0 as usize),
                            LPARAM(0),
                        )
                    };
                    return LRESULT(1);
                }
            }
        }
    }
    // SAFETY: Forwarding unhandled events down the hook chain.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Returns `true` if Ctrl, Alt, Shift, or Win is currently pressed.
fn any_modifier_down() -> bool {
    let keys = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN];
    keys.iter().any(|vk| {
        // SAFETY: `GetAsyncKeyState` accepts any virtual key code.
        (unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000) != 0
    })
}

/// Returns `true` when bare Space should toggle or close the Winc preview.
fn should_intercept(fg: HWND) -> bool {
    let active_pid = window_pid(fg);
    let preview_pid = PREVIEW_PID.load(Ordering::Acquire);
    if preview_pid != 0 && active_pid == preview_pid {
        return true;
    }

    if !HOOK_ENABLED.load(Ordering::Acquire) {
        return false;
    }

    let class = window_class(fg);
    let is_explorer = matches!(class.as_str(), "CabinetWClass" | "ExploreWClass");
    let is_desktop = matches!(class.as_str(), "Progman" | "WorkerW");
    let allowed = (is_explorer && HOOK_EXPLORER.load(Ordering::Acquire))
        || (is_desktop && HOOK_DESKTOP.load(Ordering::Acquire));
    if !allowed {
        return false;
    }

    // Do not hijack Space while the user is renaming a file or typing in a search box.
    !focus_is_text_input(fg)
}

/// Returns the owning process ID for `hwnd`.
fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid mutable pointer.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

/// Returns the Win32 class name of `hwnd`.
fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is a writable UTF-16 buffer of length `buf.len()`.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// Returns `true` if the focused child control in `hwnd`'s thread accepts text input.
fn focus_is_text_input(hwnd: HWND) -> bool {
    // SAFETY: Passing `None` for the PID pointer is allowed.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, None) };
    if tid == 0 {
        return false;
    }
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is properly initialized.
    if unsafe { GetGUIThreadInfo(tid, &mut info) }.is_err() {
        return false;
    }
    if info.hwndFocus.is_invalid() {
        return false;
    }
    let focus_class = window_class(info.hwndFocus);
    matches!(
        focus_class.as_str(),
        "Edit" | "ComboBox" | "RichEdit" | "RichEdit20W" | "RICHEDIT50W" | "SearchEditBox" | "Scintilla"
    )
}

/// Handles a toggle request on the main thread.
fn handle_toggle_preview(fg: HWND) {
    // Reap exited preview process if it already closed.
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        if let Some(c) = st.preview_child.as_mut()
            && !matches!(c.try_wait(), Ok(None))
        {
            st.preview_child = None;
            PREVIEW_PID.store(0, Ordering::Release);
        }
    });

    // If the preview window itself is foreground, close it cleanly on Space.
    let preview_pid = PREVIEW_PID.load(Ordering::Acquire);
    if preview_pid != 0 && window_pid(fg) == preview_pid {
        // SAFETY: Posting `WM_CLOSE` politely asks the preview window to exit.
        let _ = unsafe { PostMessageW(Some(fg), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        return;
    }

    let Some(path) = selected_path_for_window(fg) else {
        return;
    };
    if !path.is_file() {
        return;
    }

    let should_open = STATE.with(|st| st.borrow().config.should_preview(&path));
    if !should_open {
        return;
    }

    // Replace any previous preview instance so only one quick-preview window stays open.
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        if let Some(mut prev) = st.preview_child.take() {
            let _ = prev.kill();
            let _ = prev.wait();
            PREVIEW_PID.store(0, Ordering::Release);
        }
        if let Some(proc) = spawn_preview(&path) {
            PREVIEW_PID.store(proc.id(), Ordering::Release);
            st.preview_child = Some(proc);
        }
    });
}

/// Spawns `winc.exe --preview "<path>"` from the sibling directory or `PATH`.
fn spawn_preview(path: &Path) -> Option<Child> {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("winc.exe")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("winc.exe"));

    Command::new(exe).arg("--preview").arg(path).spawn().ok()
}

/// Finds the active `ShellTabWindowClass` child window inside a Windows 11 tabbed Explorer window.
fn find_active_explorer_tab(fg: HWND) -> Option<HWND> {
    let mut prev: Option<HWND> = None;
    let mut first: Option<HWND> = None;
    loop {
        // SAFETY: Enumerating child windows of `fg` matching `ShellTabWindowClass`.
        let Ok(child) = (unsafe { FindWindowExW(Some(fg), prev, w!("ShellTabWindowClass"), None) })
        else {
            break;
        };
        if child.is_invalid() {
            break;
        }
        if first.is_none() {
            first = Some(child);
        }
        // SAFETY: Checking visibility of a valid child window handle.
        if unsafe { IsWindowVisible(child) }.as_bool() {
            return Some(child);
        }
        prev = Some(child);
    }
    first
}

/// Queries the first selected file path in File Explorer or on the Desktop via COM.
fn selected_path_for_window(fg: HWND) -> Option<PathBuf> {
    let class = window_class(fg);
    let is_desktop = matches!(class.as_str(), "Progman" | "WorkerW");

    // SAFETY: COM is initialized on this thread as STA.
    let shell_windows: IShellWindows =
        unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL) }.ok()?;

    if is_desktop {
        let empty = VARIANT::default();
        let mut hwnd_out = 0i32;
        // SAFETY: Valid `VARIANT` pointers and output HWND pointer.
        let dispatch = unsafe {
            shell_windows.FindWindowSW(
                &empty,
                &empty,
                SWC_DESKTOP,
                &mut hwnd_out,
                SWFO_NEEDDISPATCH,
            )
        }
        .ok()?;
        let browser: IWebBrowserApp = dispatch.cast().ok()?;
        return first_selected_file(&browser);
    }

    let active_tab = find_active_explorer_tab(fg);

    // SAFETY: Calling `Count` on a valid `IShellWindows` interface.
    let count = unsafe { shell_windows.Count() }.ok()?;
    for index in 0..count {
        let idx = VARIANT::from(index);
        // SAFETY: Passing a valid `VT_I4` `VARIANT`.
        let Ok(dispatch) = (unsafe { shell_windows.Item(&idx) }) else {
            continue;
        };
        let Ok(browser) = dispatch.cast::<IWebBrowserApp>() else {
            continue;
        };
        // SAFETY: Querying the top-level window handle for this Explorer window.
        let Ok(handle) = (unsafe { browser.HWND() }) else {
            continue;
        };
        if handle.0 != fg.0 as isize {
            continue;
        }
        let Ok(provider) = browser.cast::<IServiceProvider>() else {
            continue;
        };
        // SAFETY: Querying `IShellBrowser` via `SID_STopLevelBrowser`.
        let Ok(shell_browser) =
            (unsafe { provider.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) })
        else {
            continue;
        };
        if let Some(active_tab) = active_tab {
            // SAFETY: Valid `IShellBrowser`.
            let Ok(tab_hwnd) = (unsafe { shell_browser.GetWindow() }) else {
                continue;
            };
            if tab_hwnd != active_tab {
                continue;
            }
        }
        return first_selected_file_from_browser(&shell_browser);
    }

    None
}

/// Extracts the first selected file path from an `IWebBrowserApp` shell view.
fn first_selected_file(browser: &IWebBrowserApp) -> Option<PathBuf> {
    let provider: IServiceProvider = browser.cast().ok()?;
    // SAFETY: Querying `IShellBrowser` via `SID_STopLevelBrowser`.
    let shell_browser: IShellBrowser =
        unsafe { provider.QueryService(&SID_STopLevelBrowser) }.ok()?;
    first_selected_file_from_browser(&shell_browser)
}

/// Extracts the first selected file path from an `IShellBrowser`.
fn first_selected_file_from_browser(shell_browser: &IShellBrowser) -> Option<PathBuf> {
    // SAFETY: Valid `IShellBrowser`.
    let view = unsafe { shell_browser.QueryActiveShellView() }.ok()?;
    // SAFETY: Valid `IShellView`.
    let data: IDataObject = unsafe { view.GetItemObject(SVGIO_SELECTION) }.ok()?;

    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };

    // SAFETY: Calling `GetData` with a valid `FORMATETC`.
    let mut medium: STGMEDIUM = unsafe { data.GetData(&format) }.ok()?;
    let path = {
        // SAFETY: `tymed` was requested as `TYMED_HGLOBAL`.
        let hglobal = unsafe { medium.u.hGlobal };
        let hdrop = HDROP(hglobal.0);
        // SAFETY: Querying file count in the `HDROP`.
        let file_count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) };
        if file_count == 0 {
            None
        } else {
            // SAFETY: Querying required buffer length for index 0.
            let len = unsafe { DragQueryFileW(hdrop, 0, None) };
            let mut buf = vec![0u16; len as usize + 1];
            // SAFETY: Reading the file path into `buf`.
            let written = unsafe { DragQueryFileW(hdrop, 0, Some(&mut buf)) };
            if written == 0 {
                None
            } else {
                Some(PathBuf::from(String::from_utf16_lossy(
                    &buf[..written as usize],
                )))
            }
        }
    };

    // SAFETY: Releasing the `STGMEDIUM` returned by `GetData`.
    unsafe { ReleaseStgMedium(&mut medium) };
    path
}
