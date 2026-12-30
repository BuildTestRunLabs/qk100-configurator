//! The one owner of the keyboard: connection state and the latest read.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde::Serialize;

use crate::device::{read_layer, read_section};
use crate::protocol::{Section, parse_device_info};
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
pub trait Host: Send {
    fn vendor_app_running(&self) -> bool;
    fn present(&self) -> bool;
    fn open(&self) -> Result<Box<dyn Transport>, LinkError>;
}

pub struct Worker<H: Host> {
    host: H,
    connection: Connection,
    snapshot: Option<Snapshot>,
}

impl<H: Host> Worker<H> {
    pub fn new(host: H) -> Self {
        Worker { host, connection: Connection::Disconnected, snapshot: None }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    /// Asks for a new read at the next ticks.
    pub fn refresh(&mut self) {
        self.connection = Connection::Disconnected;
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
                Connection::Ready | Connection::Failed { .. } => return None,
                Connection::Reading => self.read(),
                Connection::Disconnected | Connection::VendorAppRunning => Connection::Reading,
            }
        };
        (next != self.connection).then(|| {
            self.connection = next.clone();
            next
        })
    }

    fn read(&mut self) -> Connection {
        match self.host.open().and_then(|mut t| read_all(t.as_mut())) {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                Connection::Ready
            }
            Err(LinkError::Disconnected) => Connection::Disconnected,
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
    let info = parse_device_info(&read_section(t, Section::DeviceInfo)?).ok_or(LinkError::Corrupt)?;
    let mut layers: [Vec<u8>; 4] = Default::default();
    let mut programmed = [false; 4];
    for i in 0..4 {
        let layer = read_layer(t, i as u8)?;
        programmed[i] = layer.is_programmed();
        layers[i] = layer.effective(i).0.to_vec();
    }
    Ok(Snapshot {
        revision: info.revision,
        writable: info.revision == SUPPORTED_REVISION,
        layers,
        programmed,
        lighting: read_section(t, Section::Lighting)?,
        settings: read_section(t, Section::Settings)?,
        macros: read_section(t, Section::Macros)?,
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
            let mut sim = SimTransport::new();
            sim.fault = w.fault_after.map(Fault::DisconnectAfter);
            sim.revision = w.revision.unwrap_or(sim.revision);
            Ok(Box::new(sim))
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
