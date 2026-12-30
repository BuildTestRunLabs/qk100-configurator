pub mod backup;
pub mod device;
pub mod keymap;
pub mod protocol;
#[cfg(test)]
mod sim;
pub mod transport;
pub mod worker;

use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};

use serde::Serialize;
use tauri::{Emitter, Manager, State};

use transport::{HidTransport, LinkError, Transport};
use worker::{Connection, Host, Snapshot, Worker};

struct ThisPc;

impl Host for ThisPc {
    fn vendor_app_running(&self) -> bool {
        transport::vendor_app_running()
    }
    fn present(&self) -> bool {
        transport::keyboard_present()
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
    refresh: Sender<()>,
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
    let _ = shared.refresh.send(());
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_state, get_layout, refresh])
        .setup(|app| {
            let (refresh, requests) = channel();
            app.manage(Shared {
                state: Mutex::new(AppState { connection: Connection::Disconnected, snapshot: None }),
                refresh,
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                Worker::new(ThisPc).run(requests, |w| {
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
