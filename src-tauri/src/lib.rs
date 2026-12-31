pub mod apply;
mod autostart;
pub mod backup;
pub mod device;
pub mod keymap;
pub mod lights;
mod preferences;
pub mod protocol;
pub mod screen;
#[cfg(test)]
mod sim;
pub mod transport;
mod tray;
pub mod worker;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

use transport::{HidTransport, LinkError, Transport};
use apply::{BACKUPS, KeyEdit};
use backup::BackupInfo;
use preferences::Preferences;
use worker::{Connection, Host, Request, SUPPORTED_REVISION, Snapshot, Worker};

struct ThisPc;

impl Host for ThisPc {
    fn vendor_app_running(&self) -> bool {
        transport::vendor_app_running()
    }
    fn present(&self) -> bool {
        transport::keyboard_present()
    }
    fn off_cable(&self) -> Connection {
        transport::on_bluetooth().map_or(Connection::Disconnected, |battery| Connection::Bluetooth { battery })
    }
    fn clock(&self) -> protocol::Payload {
        transport::pc_clock()
    }
    fn open(&self) -> Result<Box<dyn Transport>, LinkError> {
        Ok(Box::new(HidTransport::open()?))
    }
}

/// What the UI shows. Sent whole on every change, and on request at start-up.
#[derive(Clone, Serialize)]
struct AppState {
    connection: Connection,
    snapshot: Option<Snapshot>,
}

struct Shared {
    state: Mutex<AppState>,
    requests: Sender<Request>,
    /// Ends an upload.
    stop: Arc<AtomicBool>,
    preferences: Mutex<Preferences>,
    /// The page listens to the tray. Cleared by Exit until the page answers.
    page_alive: AtomicBool,
    /// What went wrong while there was no window.
    notice: Mutex<Option<String>>,
    /// The page let go of its window, so the app stays.
    let_go: AtomicBool,
    /// Whether there is a tray icon to come back from.
    tray: AtomicBool,
    /// App data folder.
    dir: PathBuf,
}

#[tauri::command]
fn get_state(shared: State<Shared>) -> AppState {
    shared.state.lock().unwrap().clone()
}

#[tauri::command]
fn get_layout() -> Vec<keymap::KeyShape> {
    keymap::layout()
}

#[tauri::command]
fn refresh(shared: State<Shared>) {
    // The worker outlives the window, so this only fails while the app is closing.
    let _ = shared.requests.send(Request::Refresh);
}

/// Returns once the edits are on the keyboard, or with the reason they are not.
#[tauri::command(async)]
fn apply_keys(shared: State<Shared>, edits: Vec<KeyEdit>) -> Result<(), String> {
    ask(&shared, |reply| Request::Apply { edits, reply })
}

/// Returns once the keyboard's clock shows this PC's time, or with the reason it does not.
#[tauri::command(async)]
fn set_clock(shared: State<Shared>) -> Result<(), String> {
    ask(&shared, |reply| Request::SetClock { reply })
}

/// Returns once the picture is on the keyboard, or with the reason it is not.
/// The body is the raw picture, as for `screen::Picture::parse`.
#[tauri::command(async)]
fn send_picture(shared: State<Shared>, request: tauri::ipc::Request) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(raw) = request.body() else {
        return Err("The picture could not be handed over.".into());
    };
    shared.stop.store(false, Relaxed);
    ask(&shared, |reply| Request::Upload { raw: raw.clone(), reply })
}

#[tauri::command]
fn stop_picture(shared: State<Shared>) {
    shared.stop.store(true, Relaxed);
}

/// The picture last sent to a slot: one byte 1 if all of it arrived, else 0, then the raw picture.
/// Empty if there is none.
#[tauri::command(async)]
fn kept_picture(shared: State<Shared>, slot: u8) -> tauri::ipc::Response {
    let kept = screen::kept(&screen::folder(&shared.dir), slot);
    tauri::ipc::Response::new(kept.map_or(Vec::new(), |(mut raw, whole)| {
        raw.insert(0, whole.into());
        raw
    }))
}

#[derive(Serialize)]
struct Library {
    /// File names, newest first.
    saved: Vec<String>,
    /// Which of the two pictures the keyboard came with are on this PC.
    originals: Vec<u8>,
}

#[tauri::command(async)]
fn list_pictures(shared: State<Shared>) -> Library {
    let dir = screen::folder(&shared.dir);
    Library {
        originals: (0..2).filter(|&n| screen::original(&dir, n).is_some()).collect(),
        saved: screen::saved(&dir),
    }
}

#[tauri::command(async)]
fn open_picture(shared: State<Shared>, name: String) -> Result<tauri::ipc::Response, String> {
    screen::open(&screen::folder(&shared.dir), &name)
        .map(tauri::ipc::Response::new)
        .map_err(|e| format!("This picture could not be opened: {e}"))
}

#[tauri::command(async)]
fn open_original(shared: State<Shared>, number: u8) -> Result<tauri::ipc::Response, String> {
    screen::original(&screen::folder(&shared.dir), number)
        .and_then(|path| std::fs::read(path).ok())
        .map(tauri::ipc::Response::new)
        .ok_or("This picture could not be opened.".into())
}

/// Adds a picture to the library and returns its name there. The body is the length of the name in two bytes, low byte first,
/// the name, then the file.
#[tauri::command(async)]
fn save_picture(shared: State<Shared>, request: tauri::ipc::Request) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err("The picture could not be handed over.".into());
    };
    let (name, data) = named(body).ok_or("The picture could not be handed over.")?;
    screen::save(&screen::folder(&shared.dir), name, data).map_err(|e| format!("The picture could not be added to the library: {e}"))
}

fn named(body: &[u8]) -> Option<(&str, &[u8])> {
    let (length, rest) = body.split_first_chunk()?;
    let (name, data) = rest.split_at_checked(u16::from_le_bytes(*length).into())?;
    Some((std::str::from_utf8(name).ok()?, data))
}

/// Sends a request to the worker and waits for its answer.
fn ask(shared: &Shared, request: impl FnOnce(Sender<Result<(), String>>) -> Request) -> Result<(), String> {
    let (reply, result) = channel();
    let closed = "The app is closing.";
    shared.requests.send(request(reply)).map_err(|_| closed)?;
    result.recv().map_err(|_| closed)?
}

#[tauri::command]
fn get_factory() -> [Vec<u8>; 4] {
    std::array::from_fn(|i| keymap::factory(i).0.to_vec())
}

#[tauri::command(async)]
fn list_backups(shared: State<Shared>) -> Vec<BackupInfo> {
    backup::list(&shared.dir.join(BACKUPS))
}

/// What was in effect when the backup was made: four layers, lighting, settings.
#[tauri::command(async)]
fn load_backup(shared: State<Shared>, file: String) -> Result<[Vec<u8>; 6], String> {
    let saved = backup::load_named(&shared.dir.join(BACKUPS), &file)
        .map_err(|_| "This backup cannot be read.")?;
    if saved.revision != SUPPORTED_REVISION {
        return Err("This backup is from other firmware.".into());
    }
    let [a, b, c, d] = saved.layers;
    let stored = [a, b, c, d, saved.lighting, saved.settings];
    Ok(std::array::from_fn(|i| apply::effective(i as u8, &stored[i]).expect("load checks sizes")))
}

#[tauri::command(async)]
fn get_unfinished(shared: State<Shared>) -> Option<Vec<KeyEdit>> {
    apply::unfinished(&shared.dir).map(|u| u.edits)
}

#[tauri::command]
fn dismiss_unfinished(shared: State<Shared>) {
    let _ = shared.requests.send(Request::Dismiss);
}

#[tauri::command]
fn show_window(app: AppHandle) {
    tray::show(&app);
}

/// Lets go of the window, which frees most of the memory. The app stays in the tray.
#[tauri::command]
fn close_window(app: AppHandle) {
    app.state::<Shared>().page_alive.store(false, Relaxed);
    if let Some(window) = app.get_webview_window("main") {
        app.state::<Shared>().let_go.store(true, Relaxed);
        let _ = window.destroy();
    }
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn page_alive(shared: State<Shared>) {
    shared.page_alive.store(true, Relaxed);
}

#[tauri::command]
fn take_notice(shared: State<Shared>) -> Option<String> {
    shared.notice.lock().unwrap().take()
}

/// The choices on the Settings page that are about the app.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Options {
    #[serde(flatten)]
    preferences: Preferences,
    start_with_windows: bool,
    /// Whether there is a tray icon.
    tray: bool,
}

#[tauri::command]
fn get_options(shared: State<Shared>) -> Options {
    Options {
        preferences: shared.preferences.lock().unwrap().clone(),
        start_with_windows: autostart::enabled(),
        tray: shared.tray.load(Relaxed),
    }
}

#[tauri::command(async)]
fn set_preferences(shared: State<Shared>, preferences: Preferences) -> Result<(), String> {
    if preferences.keep_backups.is_some_and(|n| !(1..=999).contains(&n)) {
        return Err("Keep between 1 and 999 backups.".into());
    }
    {
        let mut current = shared.preferences.lock().unwrap();
        preferences::save(&shared.dir, &preferences).map_err(|e| format!("This choice could not be saved: {e}"))?;
        *current = preferences.clone();
    }
    ask(&shared, |reply| Request::Preferences { preferences, reply })
}

/// File Explorer by its full path. By name alone, a file next to this app would be started first.
fn explorer() -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is writable and its length is given.
    let length = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    let windows = std::ffi::OsString::from_wide(&buffer[..length.min(buffer.len())]);
    std::path::Path::new(&windows).join("explorer.exe")
}

/// Shows the backups in File Explorer.
#[tauri::command(async)]
fn open_backups(shared: State<Shared>) -> Result<(), String> {
    show_folder(&shared.dir.join(BACKUPS))
}

/// Shows the library in File Explorer.
#[tauri::command(async)]
fn open_pictures(shared: State<Shared>) -> Result<(), String> {
    show_folder(&screen::folder(&shared.dir))
}

fn show_folder(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .and_then(|()| std::process::Command::new(explorer()).arg(dir).spawn())
        .map(drop)
        .map_err(|e| format!("The folder could not be opened: {e}"))
}

#[tauri::command(async)]
fn set_start_with_windows(on: bool) -> Result<(), String> {
    autostart::set(on).map_err(|e| format!("Windows did not accept this change: {e}"))
}

/// Shows the copy that is already running, or explains why this one closes.
fn show_running_copy() {
    if !tray::show_running() {
        explain("Another program is using the keyboard. Close it, then try again.");
    }
}

/// A message for when there is no window to show it in.
fn explain(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MessageBoxW};

    let title = transport::wide("QK100 Configurator");
    let text = transport::wide(text);
    // SAFETY: both strings are NUL-terminated and outlive the call; a null window is allowed.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONINFORMATION) };
}

pub fn run() {
    let minimized = std::env::args().any(|a| a == autostart::MINIMIZED);
    let Some(_claim) = transport::claim() else {
        if !minimized {
            show_running_copy();
        }
        return;
    };
    let signal = tray::show_signal();
    // Not from a development build, which would take the entry over.
    if !cfg!(debug_assertions) {
        autostart::update_path();
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_layout,
            refresh,
            apply_keys,
            set_clock,
            send_picture,
            stop_picture,
            kept_picture,
            list_pictures,
            open_picture,
            open_original,
            save_picture,
            open_pictures,
            get_factory,
            list_backups,
            load_backup,
            get_unfinished,
            dismiss_unfinished,
            show_window,
            close_window,
            quit,
            page_alive,
            take_notice,
            get_options,
            set_preferences,
            open_backups,
            set_start_with_windows,
        ])
        .on_window_event(|window, event| {
            let shared = window.state::<Shared>();
            if matches!(event, WindowEvent::Resized(_))
                && window.is_minimized().unwrap_or(false)
                && shared.tray.load(Relaxed)
                && shared.preferences.lock().unwrap().minimise_to_tray
            {
                let _ = window.emit("tray", "minimise");
            }
        })
        .setup(move |app| {
            let (sender, requests) = channel();
            let dir = app.path().app_data_dir()?;
            let preferences = preferences::load(&dir);
            let worker = Worker::new(ThisPc, dir.clone(), preferences.clone());
            app.manage(Shared {
                stop: worker.stop.clone(),
                state: Mutex::new(AppState { connection: Connection::Disconnected, snapshot: None }),
                requests: sender,
                preferences: Mutex::new(preferences),
                page_alive: AtomicBool::new(false),
                notice: Mutex::new(None),
                let_go: AtomicBool::new(false),
                tray: AtomicBool::new(false),
                dir,
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                worker.run(requests, |w| {
                    let state = AppState {
                        connection: w.connection().clone(),
                        snapshot: w.snapshot().cloned(),
                    };
                    *handle.state::<Shared>().state.lock().unwrap() = state.clone();
                    let _ = handle.emit("state", state);
                });
            });
            let app = app.handle();
            let tray = tray::add(app).is_ok();
            app.state::<Shared>().tray.store(tray, Relaxed);
            tray::listen(app.clone(), signal);
            if !(minimized && tray) {
                tray::show(app);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            // Without a code, the last window has gone.
            if let RunEvent::ExitRequested { code: None, api, .. } = event {
                let shared = app.state::<Shared>();
                let close_to_tray = shared.preferences.lock().unwrap().close_to_tray;
                if stays_in_tray(shared.tray.load(Relaxed), shared.let_go.swap(false, Relaxed), close_to_tray) {
                    api.prevent_exit();
                }
            }
        });
}

/// Whether the app goes on without a window. A window closed before its page had loaded was not let
/// go of by the page, so the user's choice decides.
fn stays_in_tray(tray: bool, let_go: bool, close_to_tray: bool) -> bool {
    tray && (let_go || close_to_tray)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_is_started_from_the_windows_folder() {
        assert!(explorer().is_absolute(), "{:?}", explorer());
        assert!(explorer().is_file(), "{:?}", explorer());
    }

    #[test]
    fn a_name_and_a_file_travel_together() {
        assert_eq!(named(b"\x03\0a.bGIF8"), Some(("a.b", &b"GIF8"[..])));
        assert_eq!(named(b"\x09\0a.b"), None);
        assert_eq!(named(b"\x01"), None);
        assert_eq!(named(b"\x01\0\xFF"), None);
    }

    #[test]
    fn a_closed_window_leaves_the_app_in_the_tray_only_if_wanted() {
        for (tray, let_go, close_to_tray, stays) in [
            (true, false, true, true),
            (true, false, false, false),
            (true, true, false, true),
            (false, true, true, false),
        ] {
            assert_eq!(stays_in_tray(tray, let_go, close_to_tray), stays, "{tray} {let_go} {close_to_tray}");
        }
    }

    /// The TypeScript file holds this JSON, and `npm run check` checks it against the UI's types.
    #[test]
    fn the_state_sent_to_the_ui_matches_its_types() {
        let snapshot = Snapshot {
            revision: 0x0127,
            writable: true,
            layers: std::array::from_fn(|i| vec![i as u8]),
            programmed: [false, true, false, false],
            lighting: None,
            lighting_saved: false,
            settings: None,
        };
        let later = Snapshot { lighting: Some(vec![4]), lighting_saved: true, settings: Some(vec![5]), ..snapshot.clone() };
        let states = [
            AppState { connection: Connection::Disconnected, snapshot: None },
            AppState { connection: Connection::Bluetooth { battery: Some(80) }, snapshot: None },
            AppState { connection: Connection::Bluetooth { battery: None }, snapshot: None },
            AppState { connection: Connection::VendorAppRunning, snapshot: None },
            AppState { connection: Connection::Reading, snapshot: None },
            AppState { connection: Connection::Ready, snapshot: Some(snapshot) },
            AppState { connection: Connection::Ready, snapshot: Some(later) },
            AppState { connection: Connection::Applying { done: 1, total: 2 }, snapshot: None },
            AppState { connection: Connection::Uploading { done: 3, total: 32 }, snapshot: None },
            AppState { connection: Connection::Failed { message: "Why.".into() }, snapshot: None },
        ];
        let file = include_str!("../../src/lib/state.fixture.ts");
        let json = file.split_once(" = ").unwrap().1.trim_end().trim_end_matches(';');
        let expected: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_value(states).unwrap(), expected);
    }
}
