//! The tray icon, and showing the window again.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::transport::wide;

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
            // The window knows about unsaved changes and shows errors.
            id => drop(app.emit("tray", id)),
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

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Shows the window whenever the app is started again.
pub fn listen(app: AppHandle) {
    use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};

    // SAFETY: the name is NUL-terminated. The handle is checked, and used until the program ends.
    std::thread::spawn(move || unsafe {
        let event = CreateEventW(std::ptr::null(), 0, 0, wide(SHOW).as_ptr());
        while !event.is_null() && WaitForSingleObject(event, INFINITE) == 0 {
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
