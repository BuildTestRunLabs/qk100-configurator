//! An in-memory QK100 for tests, following the firmware's behaviour.

use std::collections::VecDeque;

use crate::protocol::Payload;
use crate::transport::{LinkError, Transport};

pub enum Fault {
    /// Reject the next n commands.
    Reject(u32),
    /// Unplug after n more packets are sent.
    DisconnectAfter(u32),
}

pub struct SimTransport {
    pub layers: [[u8; 192]; 4],
    pub lighting: [u8; 64],
    pub settings: [u8; 64],
    pub macros: [u8; 3072],
    pub revision: u16,
    pub sent: Vec<Payload>,
    pub fault: Option<Fault>,
    replies: VecDeque<Payload>,
}

impl SimTransport {
    pub fn new() -> Self {
        let mut settings = [0; 64];
        settings[6] = 1;
        settings[8] = 2;
        SimTransport {
            layers: [[0; 192]; 4],
            lighting: [0; 64],
            settings,
            macros: [0; 3072],
            revision: 0x0127,
            sent: Vec::new(),
            fault: None,
            replies: VecDeque::new(),
        }
    }

    fn unplugged(&self) -> bool {
        matches!(self.fault, Some(Fault::DisconnectAfter(0)))
    }

    /// The data a command returns, or None if the firmware would refuse it.
    fn handle(&mut self, p: &Payload) -> Option<Vec<u8>> {
        if p[0] != 0x04 {
            return None;
        }
        let (data, limit) = match p[1] {
            0x02 | 0x18 | 0xF0 => return Some(Vec::new()),
            0x05 => {
                let mut info = vec![0x40, 0x30, 0, 0, 0xAC, 0x05, 0x4F, 0x02];
                info.extend(self.revision.to_le_bytes());
                info.resize(64, 0xFF);
                (info, 1)
            }
            0x10 => (self.layers.get(p[2] as usize)?.to_vec(), 3),
            0x12 => (self.lighting.to_vec(), 1),
            0x14 => (self.macros.to_vec(), 48),
            0x16 => (self.settings.to_vec(), 1),
            _ => return None,
        };
        (p[8] <= limit).then(|| data[..p[8] as usize * 64].to_vec())
    }
}

impl Transport for SimTransport {
    fn send(&mut self, p: &Payload) -> Result<(), LinkError> {
        match &mut self.fault {
            Some(Fault::DisconnectAfter(0)) => return Err(LinkError::Disconnected),
            Some(Fault::DisconnectAfter(n)) => *n -= 1,
            _ => {}
        }
        self.sent.push(*p);
        let refuse = match &mut self.fault {
            Some(Fault::Reject(n)) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        };
        let data = if refuse { None } else { self.handle(p) };
        let mut reply = *p;
        reply[3] = if data.is_some() { 1 } else { 0xFF };
        self.replies = VecDeque::from([reply]);
        for packet in data.unwrap_or_default().chunks_exact(64) {
            self.replies.push_back(packet.try_into().unwrap());
        }
        Ok(())
    }

    fn receive(&mut self) -> Result<Payload, LinkError> {
        if self.unplugged() {
            return Err(LinkError::Disconnected);
        }
        self.replies.pop_front().ok_or(LinkError::Timeout)
    }

    fn pause(&self, _ms: u64) {}
}
