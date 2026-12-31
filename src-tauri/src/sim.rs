//! An in-memory QK100 for tests, following the firmware's behaviour.

use std::collections::VecDeque;

use crate::protocol::{Payload, Section};
use crate::screen::CHUNK;
use crate::transport::{LinkError, Transport};

pub enum Fault {
    /// Reject the next n commands.
    Reject(u32),
    /// Unplug after n more packets are sent.
    DisconnectAfter(u32),
    /// Return the first data packet twice, once, dropping the last.
    RepeatPacket,
    /// Accept write requests but lose the reply.
    LoseWriteReply,
    /// Refuse one command, then answer the next with its data only, as the real keyboard does.
    RefuseOnce,
    /// The second half of `RefuseOnce`.
    SkipReply,
    /// Refuse write requests, answer everything else.
    RefuseWrites,
    /// Store this chunk of a picture, but lose the answer, once.
    LoseChunkReply(usize),
    /// Refuse the command that ends the transfer of a picture.
    RefuseCommit,
}

pub struct SimTransport {
    pub layers: [[u8; 192]; 4],
    pub lighting: [u8; 64],
    pub settings: [u8; 64],
    pub macros: [u8; 3072],
    pub revision: u16,
    pub sent: Vec<Payload>,
    pub fault: Option<Fault>,
    /// Store one wrong byte in this many writes.
    pub corrupt_writes: u32,
    /// Added to every checksum, as if other data followed each section.
    pub sum_offset: u32,
    /// The last clock packet.
    pub clock: Option<Payload>,
    /// Times the command after a clock packet is seen as not processed yet, while the screen is redrawn.
    pub busy: usize,
    /// The data in each picture slot.
    pub pictures: [Vec<u8>; 4],
    /// The slot on the screen.
    pub shown: Option<u8>,
    /// The slot the next upload goes to. Only a clock packet with 5A in byte 0 changes it.
    slot: u8,
    /// Slot, chunks announced and chunks received.
    receiving: Option<(u8, usize, usize)>,
    /// What is being written and packets received so far. None: the clock.
    writing: Option<(Option<Section>, usize)>,
    replies: VecDeque<Payload>,
    /// Sum of the last transfer, as the commit reply reports it.
    sum: u32,
    /// A command interrupted a transfer; cleared by 2 s of silence.
    stuck: bool,
    idle_ms: u64,
    /// All pauses together.
    pub waited_ms: u64,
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
            corrupt_writes: 0,
            sum_offset: 0,
            clock: None,
            busy: 1,
            pictures: Default::default(),
            shown: None,
            slot: 0,
            receiving: None,
            writing: None,
            replies: VecDeque::new(),
            sum: 0,
            stuck: false,
            idle_ms: 0,
            waited_ms: 0,
        }
    }

    fn area(&mut self, s: Section) -> &mut [u8] {
        match s {
            Section::Keymap(n) => &mut self.layers[n as usize],
            Section::Lighting => &mut self.lighting,
            Section::Settings => &mut self.settings,
            _ => unreachable!("never written"),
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
            0x11 => {
                if p[8] != 3 || p[2] > 3 {
                    return None;
                }
                self.writing = Some((Some(Section::Keymap(p[2])), 0));
                return Some(Vec::new());
            }
            0x13 | 0x17 => {
                if p[8] != 1 {
                    return None;
                }
                let section = if p[1] == 0x13 { Section::Lighting } else { Section::Settings };
                // Unlike a layer, this is erased before any data arrives.
                self.area(section).fill(0xFF);
                self.writing = Some((Some(section), 0));
                return Some(Vec::new());
            }
            0x28 => {
                self.writing = Some((None, 0));
                return Some(Vec::new());
            }
            0x72 => {
                self.receiving = Some((self.slot, u16::from_le_bytes([p[8], p[9]]).into(), 0));
                return Some(Vec::new());
            }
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
            Some(Fault::DisconnectAfter(0)) => {
                self.writing = None;
                return Err(LinkError::Disconnected);
            }
            Some(Fault::DisconnectAfter(n)) => *n -= 1,
            _ => {}
        }
        self.sent.push(*p);
        self.idle_ms = 0;
        if let Some((what, n)) = self.writing {
            let Some(section) = what else {
                if p[0] == 0x5A {
                    self.slot = p[1];
                }
                if p[2] == 0x5A {
                    self.clock = Some(*p);
                }
                self.writing = None;
                return Ok(());
            };
            let corrupt = self.corrupt_writes > 0 && n == 0;
            let area = self.area(section);
            if n == 0 {
                area.fill(0xFF);
            }
            area[n * 64..][..64].copy_from_slice(p);
            if corrupt {
                area[5] ^= 1;
                self.corrupt_writes -= 1;
            }
            self.writing = (n + 1 < section.packets() as usize).then_some((what, n + 1));
            return Ok(());
        }
        self.stuck |= self.replies.len() > 1 || self.receiving.is_some();
        if self.stuck {
            self.replies = VecDeque::from([*p, [0; 64]]);
            return Ok(());
        }
        let refuse = match &mut self.fault {
            Some(Fault::RefuseWrites) => matches!(p[1], 0x11 | 0x13 | 0x17),
            Some(Fault::RefuseOnce) => true,
            Some(Fault::RefuseCommit) => p[1] == 0x02 && self.shown.is_some(),
            Some(Fault::Reject(n)) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        };
        let data = if refuse { None } else { self.handle(p) };
        let mut reply = *p;
        reply[3] = if data.is_some() { 1 } else { 0xFF };
        if p[1] == 0x02 {
            reply[4..8].copy_from_slice(&(self.sum + self.sum_offset).to_le_bytes());
        }
        if matches!(p[1], 0x11 | 0x13 | 0x17) && matches!(self.fault, Some(Fault::LoseWriteReply)) {
            reply = [0; 64];
        }
        self.replies = VecDeque::from([reply]);
        if self.clock.is_some() && p[1] == 0x02 {
            for _ in 0..self.busy {
                self.replies.push_front(*p);
            }
        }
        let data = data.unwrap_or_default();
        // The firmware also counts one packet past the end; erased flash is FF.
        self.sum = data.iter().map(|b| *b as u32).sum::<u32>() + 64 * 0xFF;
        for packet in data.chunks_exact(64) {
            self.replies.push_back(packet.try_into().unwrap());
        }
        match self.fault {
            Some(Fault::RefuseOnce) => self.fault = Some(Fault::SkipReply),
            Some(Fault::SkipReply) => {
                self.fault = None;
                self.replies.pop_front();
            }
            _ => {}
        }
        if self.replies.len() > 2 && matches!(self.fault, Some(Fault::RepeatPacket)) {
            self.fault = None;
            self.replies.pop_back();
            self.replies.insert(1, self.replies[1]);
        }
        Ok(())
    }

    fn receive(&mut self) -> Result<Payload, LinkError> {
        if self.unplugged() {
            return Err(LinkError::Disconnected);
        }
        self.idle_ms = 0;
        Ok(self.replies.pop_front().unwrap_or([0; 64]))
    }

    fn pause(&mut self, ms: u64) {
        self.idle_ms += ms;
        self.waited_ms += ms;
        if self.idle_ms > 2000 {
            self.stuck = false;
            self.writing = None;
            self.receiving = None;
            self.replies.clear();
        }
    }

    fn send_chunk(&mut self, chunk: &[u8; CHUNK]) -> Result<(), LinkError> {
        match &mut self.fault {
            Some(Fault::DisconnectAfter(0)) => {
                self.receiving = None;
                return Err(LinkError::Disconnected);
            }
            Some(Fault::DisconnectAfter(n)) => *n -= 1,
            _ => {}
        }
        self.idle_ms = 0;
        let (slot, total, done) = self.receiving.ok_or(LinkError::Rejected)?;
        let area = &mut self.pictures[slot as usize];
        area.resize(area.len().max((done + 1) * CHUNK), 0);
        area[done * CHUNK..][..CHUNK].copy_from_slice(chunk);
        self.receiving = (done + 1 < total).then_some((slot, total, done + 1));
        if self.receiving.is_none() {
            self.shown = Some(slot);
        }
        if matches!(self.fault, Some(Fault::LoseChunkReply(n)) if n == done + 1) {
            self.fault = None;
            return Err(LinkError::Rejected);
        }
        Ok(())
    }
}
