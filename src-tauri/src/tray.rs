//! The tray icon, and showing the window again.

use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewWindowBuilder};

use crate::transport::wide;
use crate::{Shared, explain};

/// Signalled when the app is started a second time.
const SHOW: &str = "qk100-configurator-show";

pub fn add(app: &AppHandle) -> tauri::Result<()> {
    let item = |id, text| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(app, &[&item("open", "Open")?, &item("clock", "Set the clock now")?, &item("exit", "Exit")?])?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("QK100 Configurator")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show(app),
            "clock" if app.state::<Shared>().page_alive.load(Relaxed) => drop(app.emit("tray", "clock")),
            "clock" => set_clock(app.clone()),
            _ => exit(app.clone()),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(drop)
}

/// Shows the window, and makes it first if it was let go of.
pub fn show(app: &AppHandle) {
    let app = app.clone();
    // Making a window inside an event handler would block for ever on Windows.
    std::thread::spawn(move || {
        let window = app.get_webview_window("main").or_else(|| {
            let config = app.config().app.windows.first()?;
            app.state::<Shared>().page_alive.store(false, Relaxed);
            match WebviewWindowBuilder::from_config(&app, config).and_then(|b| b.build()) {
                Ok(window) => Some(window),
                Err(e) => {
                    // Another click may have made it meanwhile.
                    let made = app.get_webview_window("main");
                    if made.is_none() {
                        explain(&format!("The window cannot be opened: {e}"));
                        if !app.state::<Shared>().tray.load(Relaxed) {
                            app.exit(1);
                        }
                    }
                    made
                }
            }
        });
        if let Some(window) = window {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    });
}

/// Sets the clock while there is no window. A failure makes one to show the reason.
fn set_clock(app: AppHandle) {
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        if let Err(reason) = crate::set_clock(shared.clone()) {
            *shared.notice.lock().unwrap() = Some(reason);
            // A window opened meanwhile has already looked for a notice.
            let _ = app.emit("tray", "notice");
            show(&app);
        }
    });
}

/// Leaves it to the page, which asks about unsaved changes. Quits by itself if no page answers.
fn exit(app: AppHandle) {
    std::thread::spawn(move || {
        let alive = &app.state::<Shared>().page_alive;
        if alive.swap(false, Relaxed) {
            let _ = app.emit("tray", "exit");
            std::thread::sleep(Duration::from_secs(3));
        }
        if !alive.load(Relaxed) {
            app.exit(0);
        }
    });
}

/// What a second start signals. Made before anything slow, and never closed.
pub fn show_signal() -> usize {
    // SAFETY: the name is NUL-terminated and outlives the call.
    unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, wide(SHOW).as_ptr()) as usize }
}

/// Shows the window whenever the app is started again.
pub fn listen(app: AppHandle, signal: usize) {
    use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};

    // SAFETY: the handle comes from `show_signal`. A null one makes the wait fail.
    std::thread::spawn(move || unsafe {
        while WaitForSingleObject(signal as _, INFINITE) == 0 {
            show(&app);
        }
    });
}

/// Asks the running app to show its window. False if none is running.
pub fn show_running() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

    // SAFETY: the name is NUL-terminated, and the handle is checked and closed once.
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, wide(SHOW).as_ptr());
        if event.is_null() {
            return false;
        }
        AllowSetForegroundWindow(ASFW_ANY);
        SetEvent(event);
        CloseHandle(event);
    }
    true
}
