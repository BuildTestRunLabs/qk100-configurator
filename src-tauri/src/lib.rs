pub mod device;
pub mod keymap;
pub mod protocol;
#[cfg(test)]
mod sim;
pub mod transport;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
