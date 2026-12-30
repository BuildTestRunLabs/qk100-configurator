//! Start with Windows. The registry is the only record of it, so a change made in Task Manager
//! shows in the app.

use std::io;
use std::path::Path;

use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Registry::*;

use crate::transport::wide;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager notes the programs it turned off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "QK100 Configurator";

/// Starts in the tray, without a window.
pub const MINIMIZED: &str = "--minimized";

fn command_line(exe: &Path) -> String {
    format!("\"{}\" {MINIMIZED}", exe.display())
}

/// Task Manager's note starts with an odd number if the program is turned off.
fn turned_off(note: Option<u8>) -> bool {
    note.is_some_and(|first| first % 2 == 1)
}

pub fn enabled() -> bool {
    first_byte(RUN, RRF_RT_REG_SZ).is_some() && !turned_off(first_byte(APPROVED, RRF_RT_REG_BINARY))
}

pub fn set(on: bool) -> io::Result<()> {
    if on {
        write_command()?;
    } else {
        delete(RUN)?;
    }
    delete(APPROVED)
}

/// Points an existing entry at this program, in case it was moved.
pub fn update_path() {
    if first_byte(RUN, RRF_RT_REG_SZ).is_some() {
        let _ = write_command();
    }
}

fn write_command() -> io::Result<()> {
    let command = wide(&command_line(&std::env::current_exe()?));
    let (key, name) = (wide(RUN), wide(NAME));
    // SAFETY: the strings are NUL-terminated and outlive the call; the size is that of `command`.
    let result = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, command.as_ptr().cast(), (command.len() * 2) as u32)
    };
    check(result)
}

fn delete(key: &str) -> io::Result<()> {
    let (key, name) = (wide(key), wide(NAME));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        result => check(result),
    }
}

/// The start of this program's value, or None if there is none.
fn first_byte(key: &str, kind: REG_ROUTINE_FLAGS) -> Option<u8> {
    let (key, name) = (wide(key), wide(NAME));
    let mut data = [0u8; 2048];
    let mut size = data.len() as u32;
    // SAFETY: the strings are NUL-terminated, and `size` is the length of `data`.
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), kind, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size)
    };
    (result == 0 && size > 0).then_some(data[0])
}

fn check(result: u32) -> io::Result<()> {
    if result == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(result as i32)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_quotes_the_path_and_starts_hidden() {
        assert_eq!(command_line(Path::new(r"C:\My Apps\qk100.exe")), r#""C:\My Apps\qk100.exe" --minimized"#);
    }

    #[test]
    fn task_manager_can_turn_it_off() {
        assert!(!turned_off(None));
        assert!(!turned_off(Some(2)));
        assert!(turned_off(Some(3)));
    }
}
