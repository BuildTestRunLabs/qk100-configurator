//! Packet building and parsing for the QK100. No I/O.
//! Offsets are into the 64-byte payload, after the report ID.

pub type Payload = [u8; 64];

/// A readable area of the keyboard's storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    DeviceInfo,
    Keymap(u8),
    Lighting,
    Macros,
    Settings,
}

impl Section {
    /// Number of 64-byte packets the section occupies.
    pub fn packets(self) -> u8 {
        match self {
            Section::Keymap(_) => 3,
            Section::Macros => 48,
            Section::DeviceInfo | Section::Lighting | Section::Settings => 1,
        }
    }
}

fn command(op: u8) -> Payload {
    let mut p = [0; 64];
    p[0] = 0x04;
    p[1] = op;
    p
}

pub fn read_request(s: Section) -> Payload {
    let mut p = command(match s {
        Section::DeviceInfo => 0x05,
        Section::Keymap(_) => 0x10,
        Section::Lighting => 0x12,
        Section::Macros => 0x14,
        Section::Settings => 0x16,
    });
    if let Section::Keymap(layer) = s {
        p[2] = layer;
    }
    p[8] = s.packets();
    p
}

pub fn write_keymap_request(layer: u8) -> Payload {
    let mut p = command(0x11);
    p[2] = layer;
    p[8] = 3;
    p
}

pub fn begin() -> Payload {
    command(0x18)
}

pub fn commit() -> Payload {
    command(0x02)
}

pub fn finish() -> Payload {
    command(0xF0)
}

/// A reply repeats the command with byte 3 set to 1 if accepted, `FF` if refused.
/// `00` means the keyboard has not processed it yet.
pub fn is_ack(sent: &Payload, reply: &Payload) -> bool {
    reply[..3] == sent[..3] && reply[3] == 1
}

/// The byte sum of the last transfer, carried by the reply to `commit`.
pub fn checksum(reply: &Payload) -> u32 {
    u32::from_le_bytes([reply[4], reply[5], reply[6], reply[7]])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceInfo {
    pub vid: u16,
    pub pid: u16,
    pub revision: u16,
}

pub fn parse_device_info(data: &[u8]) -> Option<DeviceInfo> {
    let word = |i: usize| Some(u16::from_le_bytes([*data.get(i)?, *data.get(i + 1)?]));
    Some(DeviceInfo {
        vid: word(4)?,
        pid: word(6)?,
        revision: word(8)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_match_the_analysed_bytes() {
        let r = read_request(Section::Keymap(2));
        assert_eq!((r[0], r[1], r[2], r[8]), (0x04, 0x10, 2, 3));
        assert_eq!(read_request(Section::DeviceInfo)[1], 0x05);
        assert_eq!(read_request(Section::Lighting)[1], 0x12);
        let m = read_request(Section::Macros);
        assert_eq!((m[1], m[8]), (0x14, 48));
        assert_eq!(read_request(Section::Settings)[1], 0x16);
        let w = write_keymap_request(3);
        assert_eq!((w[1], w[2], w[8]), (0x11, 3, 3));
        assert_eq!(begin()[..2], [0x04, 0x18]);
        assert_eq!(commit()[..2], [0x04, 0x02]);
        assert_eq!(finish()[..2], [0x04, 0xF0]);
    }

    #[test]
    fn only_one_means_accepted() {
        let sent = read_request(Section::Keymap(2));
        let mut reply = sent;
        assert!(!is_ack(&sent, &reply));
        reply[3] = 0xFF;
        assert!(!is_ack(&sent, &reply));
        reply[3] = 1;
        assert!(is_ack(&sent, &reply));
    }

    #[test]
    fn stray_data_is_not_an_acknowledgement() {
        let mut data = [0u8; 64];
        data[3] = 1;
        assert!(!is_ack(&read_request(Section::Lighting), &data));
    }

    #[test]
    fn checksum_from_a_real_reply() {
        let mut reply = [0u8; 64];
        reply[..6].copy_from_slice(&[0x04, 0x02, 0x00, 0x01, 0x98, 0x03]);
        assert_eq!(checksum(&reply), 0x0398);
    }

    #[test]
    fn device_info_from_the_firmware_image() {
        let d = parse_device_info(&[0x40, 0x30, 0, 0, 0xAC, 0x05, 0x4F, 0x02, 0x27, 0x01]).unwrap();
        assert_eq!((d.vid, d.pid, d.revision), (0x05AC, 0x024F, 0x0127));
        assert!(parse_device_info(&[0xAC]).is_none());
    }
}
