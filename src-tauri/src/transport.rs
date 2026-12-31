//! Moving packets to and from a keyboard.

use std::ffi::CString;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use crate::protocol::{self, Payload};
use crate::screen::CHUNK;

const VID: u16 = 0x05AC;
const PID: u16 = 0x024F;
const PRODUCT: &str = "QK100";
const BLUETOOTH_NAME: &str = "QK100 BT";
/// Usage page and usage of the interface that takes commands.
const COMMANDS: (u16, u16) = (0xFF13, 0x01);
/// Longest wait for the keyboard to store one chunk of a picture.
const CHUNK_ANSWER: Duration = Duration::from_millis(1500);
/// Usage page and usage of the interface that takes screen data.
const SCREEN: (u16, u16) = (0xFF68, 0x61);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    Disconnected,
    /// Plugged in, but Windows would not open it.
    Unopenable,
    /// The keyboard did not accept a command, even after a rest.
    Rejected,
    /// Data kept arriving with a wrong checksum.
    Corrupt,
}

pub trait Transport: Send {
    fn send(&mut self, p: &Payload) -> Result<(), LinkError>;
    fn receive(&mut self) -> Result<Payload, LinkError>;
    fn pause(&mut self, ms: u64);
    /// Sends one chunk of a picture and waits until the keyboard has stored it.
    fn send_chunk(&mut self, chunk: &[u8; CHUNK]) -> Result<(), LinkError>;
}

/// One HID interface as listed by the system.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub usage_page: u16,
    pub usage: u16,
    pub path: CString,
}

fn find(all: &[Candidate], usage: (u16, u16)) -> Option<&Candidate> {
    all.iter()
        .find(|c| (c.vid, c.pid) == (VID, PID) && c.product == PRODUCT && (c.usage_page, c.usage) == usage)
}

/// Other QK models share the USB ID, so the product name and both interfaces must match too.
pub fn pick_command_interface(all: &[Candidate]) -> Option<&Candidate> {
    find(all, SCREEN).and(find(all, COMMANDS))
}

fn list(api: &HidApi) -> Vec<Candidate> {
    api.device_list()
        .map(|d| Candidate {
            vid: d.vendor_id(),
            pid: d.product_id(),
            product: d.product_string().unwrap_or_default().to_owned(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            path: d.path().to_owned(),
        })
        .collect()
}

/// Whether a QK100 is plugged in. Sends nothing to it.
pub fn keyboard_present() -> bool {
    HidApi::new().is_ok_and(|api| pick_command_interface(&list(&api)).is_some())
}

/// Whether a QK100 is connected over Bluetooth, and its battery level in percent if known.
/// Asks Windows only, and sends nothing to the keyboard.
pub fn on_bluetooth() -> Option<Option<u8>> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows_sys::Win32::Devices::Properties::DEVPKEY_NAME;
    use windows_sys::Win32::Foundation::DEVPROPKEY;
    use windows_sys::core::GUID;

    // Windows keeps a paired keyboard in its list, so being there does not mean it is connected.
    const CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29), pid: 15 };
    const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };

    let property = |device: u32, key: &DEVPROPKEY| {
        let (mut kind, mut data, mut size) = (0, [0u8; 128], 128);
        // SAFETY: `size` is the length of `data`, and the call writes no more than that.
        let result = unsafe { CM_Get_DevNode_PropertyW(device, key, &mut kind, data.as_mut_ptr(), &mut size, 0) };
        (result == CR_SUCCESS).then(|| data[..size as usize].to_vec())
    };

    let (kind, flags) = (wide("BTHLE"), CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT);
    let mut size = 0;
    // SAFETY: the filter is NUL-terminated and outlives the call.
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut size, kind.as_ptr(), flags) } != CR_SUCCESS {
        return None;
    }
    let mut ids = vec![0u16; size as usize];
    // SAFETY: as above, and `size` is the length of `ids`.
    if unsafe { CM_Get_Device_ID_ListW(kind.as_ptr(), ids.as_mut_ptr(), size, flags) } != CR_SUCCESS {
        return None;
    }
    let name: Vec<u8> = wide(BLUETOOTH_NAME).into_iter().flat_map(u16::to_le_bytes).collect();
    // Each ID keeps its closing NUL.
    ids.split_inclusive(|c| *c == 0).filter(|id| id.len() > 1).find_map(|id| {
        let mut device = 0;
        // SAFETY: the ID is NUL-terminated and outlives the call.
        let found = unsafe { CM_Locate_DevNodeW(&mut device, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) } == CR_SUCCESS;
        let connected = found && property(device, &DEVPKEY_NAME)? == name && property(device, &CONNECTED)? != [0];
        connected.then(|| property(device, &BATTERY).and_then(|level| level.first().copied()))
    })
}

pub struct HidTransport {
    device: HidDevice,
    /// Opened when the first picture is sent.
    screen: Option<HidDevice>,
}

impl HidTransport {
    pub fn open() -> Result<HidTransport, LinkError> {
        let api = HidApi::new().map_err(|_| LinkError::Disconnected)?;
        let all = list(&api);
        let found = pick_command_interface(&all).ok_or(LinkError::Disconnected)?;
        let device = api
            .open_path(&found.path)
            .map_err(|_| LinkError::Unopenable)?;
        Ok(HidTransport { device, screen: None })
    }

    fn screen(&mut self) -> Result<&HidDevice, LinkError> {
        if self.screen.is_none() {
            let api = HidApi::new().map_err(|_| LinkError::Disconnected)?;
            let all = list(&api);
            let found = find(&all, SCREEN).ok_or(LinkError::Disconnected)?;
            self.screen = Some(api.open_path(&found.path).map_err(|_| LinkError::Unopenable)?);
        }
        Ok(self.screen.as_ref().expect("opened above"))
    }
}

impl Transport for HidTransport {
    fn send(&mut self, p: &Payload) -> Result<(), LinkError> {
        let mut report = [0; 65];
        report[1..].copy_from_slice(p);
        self.device
            .send_feature_report(&report)
            .map_err(|_| LinkError::Disconnected)
    }

    fn receive(&mut self) -> Result<Payload, LinkError> {
        let mut report = [0; 65];
        self.device
            .get_feature_report(&mut report)
            .map_err(|_| LinkError::Disconnected)?;
        Ok(std::array::from_fn(|i| report[i + 1]))
    }

    fn pause(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn send_chunk(&mut self, chunk: &[u8; CHUNK]) -> Result<(), LinkError> {
        let screen = self.screen()?;
        let mut answer = [0; 65];
        // An answer that came too late for an earlier chunk must not count for this one.
        while screen.read_timeout(&mut answer, 0).map_err(|_| LinkError::Disconnected)? > 0 {}
        let mut report = [0; CHUNK + 1];
        report[1..].copy_from_slice(chunk);
        screen.write(&report).map_err(|_| LinkError::Disconnected)?;
        let end = Instant::now() + CHUNK_ANSWER;
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
            if left == 0 {
                return Err(LinkError::Rejected);
            }
            let n = screen.read_timeout(&mut answer, left).map_err(|_| LinkError::Disconnected)?;
            if answer[..n].starts_with(&[0x01, 0x5A, 0x02]) {
                return Ok(());
            }
        }
    }
}

/// Held while a program may talk to the keyboard. Two at once would disturb each other.
pub struct Claim(windows_sys::Win32::Foundation::HANDLE);

impl Drop for Claim {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateMutexW and is closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// None if this app or the probe tool already holds the keyboard.
pub fn claim() -> Option<Claim> {
    // The installer looks for this name too: windows/hooks.nsh.
    claim_named("qk100-configurator")
}

fn claim_named(name: &str) -> Option<Claim> {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name = wide(name);
    // SAFETY: the name is NUL-terminated and outlives the call.
    let (handle, error) = unsafe { (CreateMutexW(std::ptr::null(), 0, name.as_ptr()), GetLastError()) };
    if handle.is_null() {
        return None;
    }
    let claim = Claim(handle);
    (error != ERROR_ALREADY_EXISTS).then_some(claim)
}

/// NUL-terminated UTF-16, as Windows functions expect.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Whether QK Config is running. Two programs sending commands could corrupt a transfer,
/// so if Windows cannot say, assume it is.
pub fn vendor_app_running() -> bool {
    process_running("DeviceDriver.exe").unwrap_or(true)
}

fn process_running(name: &str) -> Option<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

    // SAFETY: the snapshot handle is checked and closed, and dwSize is set as the API requires.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        let mut found = false;
        while more && !found {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            found = String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(name);
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        Some(found)
    }
}

/// The clock packet for this PC's local time.
pub fn pc_clock() -> Payload {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: SYSTEMTIME is plain numbers, and the call only fills it in.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    protocol::clock(t.wYear, t.wMonth as u8, t.wDay as u8, t.wHour as u8, t.wMinute as u8, t.wSecond as u8, t.wDayOfWeek as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(product: &str, usage_page: u16, usage: u16) -> Candidate {
        Candidate { vid: 0x05AC, pid: 0x024F, product: product.into(), usage_page, usage, path: Default::default() }
    }

    #[test]
    fn accepts_only_a_complete_qk100() {
        let ok = [c("QK100", 0xFF68, 0x61), c("QK100", 0xFF13, 1)];
        assert_eq!(pick_command_interface(&ok).unwrap().usage_page, 0xFF13);
        assert!(pick_command_interface(&[c("QK75N", 0xFF68, 0x61), c("QK75N", 0xFF13, 1)]).is_none());
        assert!(pick_command_interface(&[c("QK100", 0xFF13, 1)]).is_none());
        assert!(pick_command_interface(&[]).is_none());
        let mut other_vendor = ok;
        other_vendor.iter_mut().for_each(|c| c.vid = 0x1234);
        assert!(pick_command_interface(&other_vendor).is_none());
    }

    #[test]
    fn only_one_program_can_claim_the_keyboard() {
        let name = format!("qk100-test-{}", std::process::id());
        let first = claim_named(&name);
        assert!(first.is_some());
        assert!(claim_named(&name).is_none());
        drop(first);
        assert!(claim_named(&name).is_some());
    }

    #[test]
    fn finds_a_running_program_by_name() {
        let me = std::env::current_exe().unwrap();
        assert_eq!(process_running(&me.file_name().unwrap().to_string_lossy().to_uppercase()), Some(true));
        assert_eq!(process_running("no-such-program.exe"), Some(false));
    }
}
