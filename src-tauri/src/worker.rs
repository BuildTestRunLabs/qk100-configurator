//! The one owner of the keyboard: connection state and the latest read.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde::Serialize;

use crate::backup::capture;
use crate::keymap::Layer;
use crate::protocol::{self, Payload};
use crate::transport::{LinkError, Transport};

/// The firmware revision this app was checked against. Others are view-only.
const SUPPORTED_REVISION: u16 = 0x0127;
const POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Connection {
    Disconnected,
    VendorAppRunning,
    Reading,
    Ready,
    Failed { message: String },
}

/// What the keyboard held at the last complete read. `layers` are the codes in effect.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub revision: u16,
    pub writable: bool,
    pub layers: [Vec<u8>; 4],
    pub programmed: [bool; 4],
    pub lighting: Vec<u8>,
    pub settings: Vec<u8>,
    pub macros: Vec<u8>,
}

/// The computer the worker runs on.
pub trait Host: Send + Sync {
    fn vendor_app_running(&self) -> bool;
    fn present(&self) -> bool;
    fn open(&self) -> Result<Box<dyn Transport>, LinkError>;
}

pub struct Worker<H: Host> {
    host: H,
    connection: Connection,
    snapshot: Option<Snapshot>,
    /// A new read was asked for.
    reread: bool,
}

/// The keyboard link during a read. Ends the read when QK Config opens or the cable is pulled.
struct Watched<'a, H: Host> {
    link: Box<dyn Transport>,
    host: &'a H,
    ended: bool,
}

impl<H: Host> Transport for Watched<'_, H> {
    fn send(&mut self, p: &Payload) -> Result<(), LinkError> {
        // A section already under way is finished: leaving it open blocks the keyboard for 2 s.
        if *p != protocol::commit() {
            self.ended |= self.host.vendor_app_running();
        }
        if self.ended {
            return Err(LinkError::Disconnected);
        }
        self.link.send(p)
    }

    fn receive(&mut self) -> Result<Payload, LinkError> {
        self.link.receive()
    }

    fn pause(&mut self, ms: u64) {
        const SLICE: u64 = 200;
        let mut left = ms;
        while left > SLICE && !self.ended {
            self.link.pause(SLICE);
            left -= SLICE;
            self.ended = self.host.vendor_app_running() || !self.host.present();
        }
        if !self.ended {
            self.link.pause(left);
        }
    }
}

impl<H: Host> Worker<H> {
    pub fn new(host: H) -> Self {
        Worker { host, connection: Connection::Disconnected, snapshot: None, reread: false }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    /// Asks for a new read at the next ticks.
    pub fn refresh(&mut self) {
        self.reread = true;
    }

    /// One poll. Returns the connection if it changed. `Reading` is returned one tick
    /// before the read itself, so the UI can show it.
    pub fn tick(&mut self) -> Option<Connection> {
        let next = if self.host.vendor_app_running() {
            Connection::VendorAppRunning
        } else if !self.host.present() {
            Connection::Disconnected
        } else {
            match self.connection {
                Connection::Reading => self.read(),
                Connection::Ready | Connection::Failed { .. } if !self.reread => return None,
                _ => {
                    self.reread = false;
                    Connection::Reading
                }
            }
        };
        (next != self.connection).then(|| {
            self.connection = next.clone();
            next
        })
    }

    fn read(&mut self) -> Connection {
        let result = self.host.open().and_then(|link| {
            read_all(&mut Watched { link, host: &self.host, ended: false })
        });
        match result {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                Connection::Ready
            }
            Err(_) if self.host.vendor_app_running() => Connection::VendorAppRunning,
            Err(LinkError::Disconnected) => Connection::Disconnected,
            Err(LinkError::Unopenable) => Connection::Failed {
                message: "The keyboard is plugged in but cannot be opened. Close other keyboard software, then select Read again.".into(),
            },
            Err(LinkError::Rejected) => Connection::Failed {
                message: "The keyboard did not accept a read request. Unplug it, plug it back in, then try again.".into(),
            },
            Err(LinkError::Corrupt) => Connection::Failed {
                message: "Data from the keyboard arrived damaged. Try another USB port or cable.".into(),
            },
        }
    }

    /// Polls until every sender is gone. A message on `refresh` starts a new read.
    pub fn run(mut self, refresh: Receiver<()>, mut changed: impl FnMut(&Self)) {
        loop {
            if self.tick().is_some() {
                changed(&self);
            }
            let wait = if self.connection == Connection::Reading { Duration::ZERO } else { POLL };
            match refresh.recv_timeout(wait) {
                Ok(()) => self.refresh(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn read_all(t: &mut dyn Transport) -> Result<Snapshot, LinkError> {
    let raw = capture(t)?;
    let mut layers = raw.layers;
    let mut programmed = [false; 4];
    for (i, codes) in layers.iter_mut().enumerate() {
        let layer = Layer::from_bytes(codes).ok_or(LinkError::Corrupt)?;
        programmed[i] = layer.is_programmed();
        *codes = layer.effective(i).0.to_vec();
    }
    Ok(Snapshot {
        revision: raw.revision,
        writable: raw.revision == SUPPORTED_REVISION,
        layers,
        programmed,
        lighting: raw.lighting,
        settings: raw.settings,
        macros: raw.macros,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::sim::{Fault, SimTransport};

    #[derive(Default)]
    struct World {
        vendor_app: bool,
        plugged_in: bool,
        opens: u32,
        fault_after: Option<u32>,
        revision: Option<u16>,
        /// QK Config starts after this many packets.
        vendor_app_after: Option<u32>,
        packets: u32,
        /// Refuse every command, and unplug during the first long pause.
        refuse_then_unplug: bool,
        rested: u64,
        cannot_open: bool,
    }

    /// The simulator, with events in the outside world while it is in use.
    struct Spy(SimTransport, Arc<Mutex<World>>);

    impl Transport for Spy {
        fn send(&mut self, p: &Payload) -> Result<(), LinkError> {
            let mut w = self.1.lock().unwrap();
            w.packets += 1;
            w.vendor_app |= w.vendor_app_after.is_some_and(|n| w.packets >= n);
            self.0.send(p)
        }
        fn receive(&mut self) -> Result<Payload, LinkError> {
            self.0.receive()
        }
        fn pause(&mut self, ms: u64) {
            let mut w = self.1.lock().unwrap();
            if w.refuse_then_unplug && ms >= 200 {
                w.plugged_in = false;
                w.rested += ms;
            }
            self.0.pause(ms);
        }
    }

    #[derive(Clone, Default)]
    struct FakeHost(Arc<Mutex<World>>);

    impl Host for FakeHost {
        fn vendor_app_running(&self) -> bool {
            self.0.lock().unwrap().vendor_app
        }
        fn present(&self) -> bool {
            self.0.lock().unwrap().plugged_in
        }
        fn open(&self) -> Result<Box<dyn Transport>, LinkError> {
            let mut w = self.0.lock().unwrap();
            w.opens += 1;
            if w.cannot_open {
                return Err(LinkError::Unopenable);
            }
            let mut sim = SimTransport::new();
            sim.fault = w.fault_after.map(Fault::DisconnectAfter);
            sim.revision = w.revision.unwrap_or(sim.revision);
            if w.refuse_then_unplug {
                sim.fault = Some(Fault::Reject(u32::MAX));
            }
            Ok(Box::new(Spy(sim, self.0.clone())))
        }
    }

    fn plugged_in() -> (FakeHost, Worker<FakeHost>) {
        let host = FakeHost::default();
        host.0.lock().unwrap().plugged_in = true;
        (host.clone(), Worker::new(host))
    }

    fn settle(w: &mut Worker<FakeHost>) -> Connection {
        (0..3).for_each(|_| drop(w.tick()));
        w.connection().clone()
    }

    #[test]
    fn stays_silent_while_vendor_app_runs_then_connects() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().vendor_app = true;
        assert_eq!(settle(&mut w), Connection::VendorAppRunning);
        assert_eq!(host.0.lock().unwrap().opens, 0);
        host.0.lock().unwrap().vendor_app = false;
        assert_eq!(settle(&mut w), Connection::Ready);
    }

    #[test]
    fn unplug_during_read_keeps_the_old_snapshot() {
        let (host, mut w) = plugged_in();
        assert_eq!(settle(&mut w), Connection::Ready);
        {
            let mut world = host.0.lock().unwrap();
            world.fault_after = Some(3);
            world.plugged_in = false;
        }
        w.refresh();
        assert_eq!(settle(&mut w), Connection::Disconnected);
        assert!(w.snapshot().is_some());
    }

    #[test]
    fn read_again_after_unplugging_is_announced() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().plugged_in = false;
        w.refresh();
        assert_eq!(w.tick(), Some(Connection::Disconnected));
    }

    #[test]
    fn read_again_reads_again() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        w.refresh();
        assert_eq!(w.tick(), Some(Connection::Reading));
        assert_eq!(w.tick(), Some(Connection::Ready));
        assert_eq!(w.tick(), None);
        assert_eq!(host.0.lock().unwrap().opens, 2);
    }

    #[test]
    fn vendor_app_opened_during_a_read_stops_it_after_the_current_section() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().vendor_app_after = Some(3);
        w.tick();
        assert_eq!(w.tick(), Some(Connection::VendorAppRunning));
        // Packet 3 is the second section's request, packet 4 its commit.
        assert_eq!(host.0.lock().unwrap().packets, 4);
        assert!(w.snapshot().is_none());
    }

    #[test]
    fn unplugging_during_a_long_rest_is_noticed_quickly() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().refuse_then_unplug = true;
        w.tick();
        assert_eq!(w.tick(), Some(Connection::Disconnected));
        assert!(host.0.lock().unwrap().rested <= 400);
    }

    #[test]
    fn a_keyboard_that_cannot_be_opened_says_so() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().cannot_open = true;
        w.tick();
        let told = w.tick();
        assert!(matches!(&told, Some(Connection::Failed { message }) if message.contains("cannot be opened")), "{told:?}");
        assert!((0..5).all(|_| w.tick().is_none()));
    }

    #[test]
    fn a_failed_read_is_retried_once_the_keyboard_answers() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().fault_after = Some(3);
        w.tick();
        assert_eq!(w.tick(), Some(Connection::Disconnected));
        host.0.lock().unwrap().fault_after = None;
        assert_eq!(settle(&mut w), Connection::Ready);
    }

    #[test]
    fn unplugging_while_idle_is_noticed_and_replugging_reconnects() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().plugged_in = false;
        assert_eq!(w.tick(), Some(Connection::Disconnected));
        host.0.lock().unwrap().plugged_in = true;
        assert_eq!(settle(&mut w), Connection::Ready);
        assert_eq!(host.0.lock().unwrap().opens, 2);
    }

    #[test]
    fn reading_is_announced_before_it_starts() {
        let (host, mut w) = plugged_in();
        assert_eq!(w.tick(), Some(Connection::Reading));
        assert_eq!(host.0.lock().unwrap().opens, 0);
        assert_eq!(w.tick(), Some(Connection::Ready));
        assert_eq!(w.tick(), None);
    }

    #[test]
    fn blank_layers_arrive_as_factory_keys() {
        let (_, mut w) = plugged_in();
        settle(&mut w);
        let s = w.snapshot().unwrap();
        assert_eq!((s.layers[0][1], s.programmed), (0x29, [false; 4]));
        assert!(s.writable);
    }

    #[test]
    fn other_firmware_is_view_only() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().revision = Some(0x0126);
        assert_eq!(settle(&mut w), Connection::Ready);
        let s = w.snapshot().unwrap();
        assert_eq!((s.revision, s.writable), (0x0126, false));
    }
}
