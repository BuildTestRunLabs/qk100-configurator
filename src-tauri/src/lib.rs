pub mod apply;
pub mod backup;
pub mod device;
pub mod keymap;
pub mod lights;
pub mod protocol;
#[cfg(test)]
mod sim;
pub mod transport;
pub mod worker;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};

use serde::Serialize;
use tauri::{Emitter, Manager, State};

use transport::{HidTransport, LinkError, Transport};
use apply::{BACKUPS, KeyEdit};
use backup::BackupInfo;
use worker::{Connection, Host, Request, SUPPORTED_REVISION, Snapshot, Worker};

struct ThisPc;

impl Host for ThisPc {
    fn vendor_app_running(&self) -> bool {
        transport::vendor_app_running()
    }
    fn present(&self) -> bool {
        transport::keyboard_present()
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

/// Brings the open window forward, or explains why this copy closes.
fn show_running_copy() {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    let title = transport::wide("QK100 Configurator");
    // Explorer has a window with the same title for each taskbar button.
    let class = transport::wide("Tauri Window");
    let text = transport::wide("Another program is using the keyboard. Close it, then try again.");
    // SAFETY: both strings are NUL-terminated and outlive the calls; null is allowed elsewhere.
    unsafe {
        let window = FindWindowW(class.as_ptr(), title.as_ptr());
        if window.is_null() {
            MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONINFORMATION);
            return;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

pub fn run() {
    let Some(_claim) = transport::claim() else {
        return show_running_copy();
    };
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_layout,
            refresh,
            apply_keys,
            set_clock,
            get_factory,
            list_backups,
            load_backup,
            get_unfinished,
            dismiss_unfinished,
        ])
        .setup(|app| {
            let (sender, requests) = channel();
            let dir = app.path().app_data_dir()?;
            app.manage(Shared {
                state: Mutex::new(AppState { connection: Connection::Disconnected, snapshot: None }),
                requests: sender,
                dir: dir.clone(),
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                Worker::new(ThisPc, dir).run(requests, |w| {
                    let state = AppState {
                        connection: w.connection().clone(),
                        snapshot: w.snapshot().cloned(),
                    };
                    *handle.state::<Shared>().state.lock().unwrap() = state.clone();
                    let _ = handle.emit("state", state);
                });
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The TypeScript file holds this JSON, and `npm run check` checks it against the UI's types.
    #[test]
    fn the_state_sent_to_the_ui_matches_its_types() {
        let snapshot = Snapshot {
            revision: 0x0127,
            writable: true,
            layers: std::array::from_fn(|i| vec![i as u8]),
            programmed: [false, true, false, false],
            lighting: None,
            settings: None,
        };
        let later = Snapshot { lighting: Some(vec![4]), settings: Some(vec![5]), ..snapshot.clone() };
        let states = [
            AppState { connection: Connection::Disconnected, snapshot: None },
            AppState { connection: Connection::VendorAppRunning, snapshot: None },
            AppState { connection: Connection::Reading, snapshot: None },
            AppState { connection: Connection::Ready, snapshot: Some(snapshot) },
            AppState { connection: Connection::Ready, snapshot: Some(later) },
            AppState { connection: Connection::Applying { done: 1, total: 2 }, snapshot: None },
            AppState { connection: Connection::Failed { message: "Why.".into() }, snapshot: None },
        ];
        let file = include_str!("../../src/lib/state.fixture.ts");
        let json = file.split_once(" = ").unwrap().1.trim_end().trim_end_matches(';');
        let expected: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_value(states).unwrap(), expected);
    }
}
