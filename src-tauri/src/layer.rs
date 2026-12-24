//! Keeps an unpinned widget on the desktop, behind every app window.

use crate::store::ManagedState;
use crate::window::main_window;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};

/// Where the settings put it: at the bottom when unpinned.
const RESTING: u8 = 0;
/// Brought to the front by the hotkey or tray, until it loses focus.
const SUMMONED: u8 = 1;
/// Held above the desktop because Show Desktop drew over it.
const LIFTED: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(RESTING);
static SUMMONED_AT: AtomicI64 = AtomicI64::new(0);
static SUMMON_FOCUSED: AtomicBool = AtomicBool::new(false);
/// How long a summoned widget stays up if Windows never hands it the focus.
const UNFOCUSED_STAY_MS: i64 = 5000;
const POLL: Duration = Duration::from_millis(300);

/// Whether the widget belongs behind the apps right now.
pub fn on_desktop(app: &AppHandle) -> bool {
    app.try_state::<ManagedState>().is_some_and(|state| {
        let data = state.data.lock().expect("state mutex poisoned");
        data.desktop_layer && !data.pinned
    })
}

/// Puts the window where the pin and desktop settings say. A focused widget stays up
/// until the user turns to something else, so it does not vanish under the cursor.
pub fn apply(app: &AppHandle) {
    let Some(window) = main_window(app) else { return };
    let pinned = app
        .try_state::<ManagedState>()
        .is_some_and(|state| state.data.lock().expect("state mutex poisoned").pinned);
    MODE.store(RESTING, Ordering::SeqCst);
    if on_desktop(app) {
        if window.is_focused().unwrap_or(false) {
            summon(&window);
        } else {
            system::release();
            let _ = window.set_always_on_top(false);
            system::send_behind(&window);
        }
    } else {
        system::release();
        let _ = window.set_always_on_top(pinned);
    }
}

/// Brings a desktop widget in front of the apps for as long as it keeps focus.
pub fn summon(window: &WebviewWindow) {
    if !on_desktop(window.app_handle()) {
        return;
    }
    MODE.store(SUMMONED, Ordering::SeqCst);
    SUMMONED_AT.store(crate::quota::now_millis(), Ordering::SeqCst);
    SUMMON_FOCUSED.store(false, Ordering::SeqCst);
    system::release();
    let _ = window.set_always_on_top(true);
}

/// Watches for the two moments the window has to change layer on its own.
/// Call once, on the thread that owns the window.
pub fn watch(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        system::install(&window);
    }
    let handle = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(POLL);
        let app = handle.clone();
        let _ = handle.run_on_main_thread(move || tick(&app));
    });
}

fn tick(app: &AppHandle) {
    let Some(window) = main_window(app) else { return };
    if !on_desktop(app) || !window.is_visible().unwrap_or(false) {
        return;
    }
    let mode = MODE.load(Ordering::SeqCst);
    if mode == SUMMONED {
        if system::has_focus(&window) {
            SUMMON_FOCUSED.store(true, Ordering::SeqCst);
        } else {
            let waited = crate::quota::now_millis() - SUMMONED_AT.load(Ordering::SeqCst);
            if SUMMON_FOCUSED.load(Ordering::SeqCst) || waited > UNFOCUSED_STAY_MS {
                apply(app);
            }
        }
    } else if system::desktop_over(&window) {
        // Repeated on each tick until the widget shows through.
        MODE.store(LIFTED, Ordering::SeqCst);
        system::lift(&window);
    } else if mode == LIFTED && system::app_in_front(&window) {
        apply(app);
    }
}

/// True when another window hides the middle of the widget.
pub fn covered(window: &WebviewWindow) -> bool {
    system::covered(window)
}

#[cfg(windows)]
mod system {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::WebviewWindow;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetAncestor, GetClassNameW, GetForegroundWindow, GetShellWindow,
        GetWindow, GetWindowLongW, GetWindowRect, SetWindowPos, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, GW_HWNDPREV,
        HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        WINDOWPOS, WM_WINDOWPOSCHANGING, WS_EX_TOPMOST,
    };

    /// While set, every change of stacking order lands the window right above the desktop.
    static BEHIND: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn keep_behind(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        if message == WM_WINDOWPOSCHANGING && BEHIND.load(Ordering::SeqCst) {
            let pos = &mut *(lparam as *mut WINDOWPOS);
            if pos.flags & SWP_NOZORDER == 0 {
                match above_desktop() {
                    Some(above) if above == hwnd => pos.flags |= SWP_NOZORDER,
                    Some(above) => pos.hwndInsertAfter = above,
                    None => pos.hwndInsertAfter = HWND_BOTTOM,
                }
            }
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn holds_icons(hwnd: HWND) -> bool {
        let view = wide("SHELLDLL_DefView");
        let found = unsafe { FindWindowExW(hwnd, std::ptr::null_mut(), view.as_ptr(), std::ptr::null()) };
        !found.is_null()
    }

    /// The top level window that draws the desktop icons. Windows 11 24H2 and later keep
    /// them in the shell window, earlier versions in one of the WorkerW windows above it.
    fn icon_host() -> Option<HWND> {
        let shell = unsafe { GetShellWindow() };
        if !shell.is_null() && holds_icons(shell) {
            return Some(shell);
        }
        let class = wide("WorkerW");
        let mut worker = std::ptr::null_mut();
        loop {
            worker = unsafe {
                FindWindowExW(std::ptr::null_mut(), worker, class.as_ptr(), std::ptr::null())
            };
            if worker.is_null() {
                return (!shell.is_null()).then_some(shell);
            }
            if holds_icons(worker) {
                return Some(worker);
            }
        }
    }

    /// The window to insert after so as to sit on the desktop. HWND_BOTTOM would go under it.
    fn above_desktop() -> Option<HWND> {
        let desktop = icon_host()?;
        let above = unsafe { GetWindow(desktop, GW_HWNDPREV) };
        // Following a topmost window would make this one topmost too.
        let topmost = !above.is_null()
            && unsafe { GetWindowLongW(above, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0;
        Some(if above.is_null() || topmost { HWND_TOP } else { above })
    }

    pub fn install(window: &WebviewWindow) {
        if let Some(hwnd) = own(window) {
            unsafe { SetWindowSubclass(hwnd, Some(keep_behind), 1, 0) };
        }
    }

    pub fn send_behind(window: &WebviewWindow) {
        BEHIND.store(true, Ordering::SeqCst);
        if let Some(hwnd) = own(window) {
            unsafe {
                SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)
            };
        }
    }

    pub fn release() {
        BEHIND.store(false, Ordering::SeqCst);
    }

    /// Puts the window above the desktop that Show Desktop raised. Asking for topmost alone
    /// is ignored then; dropping it again is what brings the window through.
    pub fn lift(window: &WebviewWindow) {
        release();
        if let Some(hwnd) = own(window) {
            for after in [HWND_TOPMOST, HWND_NOTOPMOST] {
                unsafe { SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            }
        }
    }

    const DESKTOP_CLASSES: [&str; 2] = ["Progman", "WorkerW"];
    /// Taskbar, Start, tray flyouts and task switching. None of them ends Show Desktop.
    const SHELL_CLASSES: [&str; 7] = [
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "TopLevelWindowForOverflowXamlIsland",
        "NotifyIconOverflowWindow",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostIslandWindow",
        "ForegroundStaging",
    ];

    fn own(window: &WebviewWindow) -> Option<HWND> {
        window.hwnd().ok().map(|h| h.0 as HWND)
    }

    fn class_of(hwnd: HWND) -> String {
        let mut name = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..len.max(0) as usize])
    }

    /// The top level window drawn at the middle of the widget.
    fn at_centre(hwnd: HWND) -> Option<HWND> {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return None;
        }
        let centre = POINT { x: (rect.left + rect.right) / 2, y: (rect.top + rect.bottom) / 2 };
        let found = unsafe { WindowFromPoint(centre) };
        (!found.is_null()).then(|| unsafe { GetAncestor(found, GA_ROOT) })
    }

    pub fn covered(window: &WebviewWindow) -> bool {
        own(window).is_some_and(|hwnd| at_centre(hwnd).is_some_and(|top| top != hwnd))
    }

    pub fn desktop_over(window: &WebviewWindow) -> bool {
        own(window).is_some_and(|hwnd| {
            at_centre(hwnd)
                .is_some_and(|top| top != hwnd && DESKTOP_CLASSES.contains(&class_of(top).as_str()))
        })
    }

    pub fn has_focus(window: &WebviewWindow) -> bool {
        own(window).is_some_and(|hwnd| unsafe { GetForegroundWindow() } == hwnd)
    }

    pub fn app_in_front(window: &WebviewWindow) -> bool {
        let front = unsafe { GetForegroundWindow() };
        if front.is_null() || own(window) == Some(front) {
            return false;
        }
        let class = class_of(front);
        !DESKTOP_CLASSES.contains(&class.as_str()) && !SHELL_CLASSES.contains(&class.as_str())
    }
}

#[cfg(not(windows))]
mod system {
    use tauri::WebviewWindow;

    pub fn install(_: &WebviewWindow) {}
    pub fn send_behind(window: &WebviewWindow) {
        let _ = window.set_always_on_bottom(true);
    }
    pub fn release() {}
    pub fn lift(window: &WebviewWindow) {
        let _ = window.set_always_on_top(true);
    }
    pub fn covered(_: &WebviewWindow) -> bool {
        false
    }
    pub fn desktop_over(_: &WebviewWindow) -> bool {
        false
    }
    pub fn has_focus(window: &WebviewWindow) -> bool {
        window.is_focused().unwrap_or(false)
    }
    pub fn app_in_front(_: &WebviewWindow) -> bool {
        false
    }
}
