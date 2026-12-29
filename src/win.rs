//! Windows daemon for `winc-peek`:
//! - Single-instance enforcement (relaunching opens the WinUI 3 Settings app).
//! - Low-level keyboard hook (`WH_KEYBOARD_LL`) for bare `Space`.
//! - Windows 11 active-tab detection (`ShellTabWindowClass`) + COM `IShellWindows`.
//! - System tray icon with context menu (`Shell_NotifyIconW`).
//! - Live config reload IPC (`WM_APP_RELOAD_CONFIG`) & quit IPC (`WM_APP_QUIT_DAEMON`).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    DVASPECT_CONTENT, FORMATETC, IDataObject, IServiceProvider, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    DragQueryFileW, ExtractIconExW, HDROP, IShellBrowser, IShellWindows, IWebBrowserApp, NIF_ICON,
    NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, SID_STopLevelBrowser,
    SVGIO_SELECTION, SWC_DESKTOP, SWFO_NEEDDISPATCH, Shell_NotifyIconW, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DispatchMessageW, FindWindowExW, FindWindowW, GUITHREADINFO, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindowThreadProcessId, HICON,
    IDI_APPLICATION, IsWindowVisible, KBDLLHOOKSTRUCT, LoadIconW, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage, PostThreadMessageW,
    RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetWindowsHookExW,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDBLCLK,
    WM_NULL, WM_RBUTTONUP, WM_SYSKEYDOWN, WNDCLASSW,
};
use windows::core::{Interface, PCWSTR, w};

use crate::config::Config;
use crate::registry;

const MAIN_CLASS: PCWSTR = w!("WincPeekMainWindow");

const WM_APP_TOGGLE_PREVIEW: u32 = WM_APP + 1;
const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 2;
const WM_APP_TRAY: u32 = WM_APP + 3;
const WM_APP_RELOAD_CONFIG: u32 = WM_APP + 4;
const WM_APP_QUIT_DAEMON: u32 = WM_APP + 5;

const TRAY_ICON_ID: u32 = 1;

const ID_TRAY_SETTINGS: usize = 1001;
const ID_TRAY_TOGGLE: usize = 1002;
const ID_TRAY_AUTOSTART: usize = 1003;
const ID_TRAY_EXIT: usize = 1004;

static MAIN_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static PREVIEW_PID: AtomicU32 = AtomicU32::new(0);
static HOOK_ENABLED: AtomicBool = AtomicBool::new(true);
static HOOK_EXPLORER: AtomicBool = AtomicBool::new(true);
static HOOK_DESKTOP: AtomicBool = AtomicBool::new(true);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct AppState {
    config: Config,
    main_hwnd: HWND,
    tray_icon: HICON,
    tray_added: bool,
    preview_child: Option<Child>,
    settings_child: Option<Child>,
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
            let _ = unsafe {
                PostMessageW(Some(existing), WM_APP_SHOW_SETTINGS, WPARAM(0), LPARAM(0))
            };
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

    // SAFETY: Registering `TaskbarCreated` to restore tray icon after Explorer restarts.
    TASKBAR_CREATED_MSG.store(
        unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        Ordering::Release,
    );

    let cfg = Config::load();
    sync_hook_flags(&cfg);

    let tray_icon = load_app_icon(hinst);
    register_main_window_class(hinst, tray_icon);

    // SAFETY: Creating a hidden top-level message window to own the tray icon and receive IPC.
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

    if com_ok {
        // SAFETY: Paired with successful `CoInitializeEx`.
        unsafe { CoUninitialize() };
    }
}

fn register_main_window_class(hinst: HINSTANCE, app_icon: HICON) {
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

fn reload_config() {
    let cfg = Config::load();
    sync_hook_flags(&cfg);
    STATE.with(|st| {
        st.borrow_mut().config = cfg;
    });
    update_tray_icon();
}

fn open_settings_app() {
    // Reap exited settings process if closed.
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        if let Some(c) = st.settings_child.as_mut()
            && !matches!(c.try_wait(), Ok(None))
        {
            st.settings_child = None;
        }
    });

    // Try focusing an already-open Settings window by title.
    let titles = [w!("Winc Peek 设置"), w!("Winc Peek Settings")];
    for title in titles {
        // SAFETY: Looking up top-level window by title.
        if let Ok(hwnd) = unsafe { FindWindowW(None, title) }
            && !hwnd.is_invalid()
        {
            // SAFETY: Bringing existing Settings window to the foreground.
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
            return;
        }
    }

    let settings_exe = std::env::current_exe().ok().and_then(|p| {
        let dir = p.parent()?;
        let nested = dir.join("settings").join("WincPeek.Settings.exe");
        if nested.is_file() {
            return Some(nested);
        }
        let sibling = dir.join("WincPeek.Settings.exe");
        sibling.is_file().then_some(sibling)
    });

    if let Some(exe) = settings_exe
        && let Ok(child) = Command::new(exe).spawn()
    {
        STATE.with(|st| {
            st.borrow_mut().settings_child = Some(child);
        });
    }
}

fn show_tray_menu(hwnd: HWND) {
    // SAFETY: Creating a popup context menu.
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let (enabled, autostart) =
        STATE.with(|st| (st.borrow().config.enabled, registry::is_auto_start_enabled()));

    let s_settings = utf16_null(t("设置...", "Settings..."));
    let s_toggle = utf16_null(t("启用空格预览", "Enable Spacebar Preview"));
    let s_auto = utf16_null(t("开机自动启动", "Start with Windows"));
    let s_exit = utf16_null(t("退出 Winc Peek", "Exit Winc Peek"));

    // SAFETY: Appending valid null-terminated UTF-16 menu items.
    unsafe {
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            ID_TRAY_SETTINGS,
            PCWSTR::from_raw(s_settings.as_ptr()),
        );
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
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            ID_TRAY_EXIT,
            PCWSTR::from_raw(s_exit.as_ptr()),
        );
    }

    let mut pt = POINT::default();
    // SAFETY: Retrieving cursor position and displaying the tray popup menu.
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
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
            open_settings_app();
            LRESULT(0)
        }
        WM_APP_RELOAD_CONFIG => {
            reload_config();
            LRESULT(0)
        }
        WM_APP_QUIT_DAEMON => {
            // SAFETY: Exiting the background daemon cleanly.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONDBLCLK => open_settings_app(),
                WM_RBUTTONUP => show_tray_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            match id {
                ID_TRAY_SETTINGS => open_settings_app(),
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

/// Spawns `winc.exe --preview "<path>"` from the sibling directory or `PATH`
/// with isolated `APPDATA` / `LOCALAPPDATA` so it never touches an installed Winc.
fn spawn_preview(path: &Path) -> Option<Child> {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("winc.exe")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("winc.exe"));

    let mut cmd = Command::new(exe);
    cmd.arg("--preview").arg(path);

    let appdata = Config::config_dir();
    let _ = std::fs::create_dir_all(&appdata);
    cmd.env("APPDATA", &appdata);

    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
        let isolated_local = PathBuf::from(local_appdata).join("WincPeek");
        let _ = std::fs::create_dir_all(&isolated_local);
        cmd.env("LOCALAPPDATA", isolated_local);
    }

    cmd.spawn().ok()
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
