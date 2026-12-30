//! The one owner of the keyboard: connection state and the latest read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use serde::Serialize;

use crate::apply::{ApplyError, KeyEdit, apply, forget_unfinished, read_layers};
use crate::backup::read_keys;
use crate::keymap::Layer;
use crate::protocol::{self, Payload};
use crate::transport::{LinkError, Transport};

/// The firmware revision this app was checked against. Others are view-only.
pub const SUPPORTED_REVISION: u16 = 0x0127;
const POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Connection {
    Disconnected,
    VendorAppRunning,
    Reading,
    Ready,
    /// Saving key layers: finished and in total.
    Applying { done: usize, total: usize },
    Failed { message: String },
}

pub enum Request {
    Refresh,
    Dismiss,
    Apply { edits: Vec<KeyEdit>, reply: Sender<Result<(), String>> },
}

/// What the keyboard held at the last complete read. `layers` are the codes in effect.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub revision: u16,
    pub writable: bool,
    pub layers: [Vec<u8>; 4],
    pub programmed: [bool; 4],
}

/// The computer the worker runs on.
pub trait Host: Send + Sync {
    fn vendor_app_running(&self) -> bool;
    fn present(&self) -> bool;
    fn open(&self) -> Result<Box<dyn Transport>, LinkError>;
}

pub struct Worker<H: Host> {
    host: Arc<H>,
    /// App data folder, for backups.
    dir: PathBuf,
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
    pub fn new(host: H, dir: PathBuf) -> Self {
        Worker { host: Arc::new(host), dir, connection: Connection::Disconnected, snapshot: None, reread: false }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    /// Leaves the keyboard as it is after an unfinished save.
    pub fn dismiss(&mut self) {
        forget_unfinished(&self.dir);
        self.reread = true;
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
            read_all(&mut Watched { link, host: &*self.host, ended: false }, &self.dir)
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

    /// Saves edits to the keyboard. `changed` is called whenever the UI should be told.
    pub fn apply(&mut self, edits: &[KeyEdit], changed: &mut dyn FnMut(&Self)) -> Result<(), String> {
        if self.snapshot.as_ref().is_some_and(|s| !s.writable) {
            return Err(ApplyError::Unsupported.to_string());
        }
        if self.host.vendor_app_running() {
            return Err(ApplyError::Stopped(None).to_string());
        }
        if self.connection != Connection::Ready {
            return Err("The keyboard is not ready. Wait until it is connected, then apply again.".into());
        }
        let host = self.host.clone();
        let dir = self.dir.clone();
        let result = match host.open() {
            // Not `Watched`: it may end a transfer partway, which would leave a layer erased.
            Ok(mut link) => apply(link.as_mut(), &dir, edits, &|| host.vendor_app_running(), &mut |done, total| {
                self.connection = Connection::Applying { done, total };
                changed(self);
            }),
            Err(_) => Err(ApplyError::Unplugged),
        };
        self.connection = Connection::Ready;
        let result = match result {
            Ok(layers) => {
                if let Some(s) = &mut self.snapshot {
                    s.programmed = layers.each_ref().map(Layer::is_programmed);
                    s.layers = layers.map(|l| l.0.to_vec());
                }
                Ok(())
            }
            Err(e) => {
                // Find out what the keyboard holds now.
                self.reread = true;
                Err(e.to_string())
            }
        };
        changed(self);
        result
    }

    /// Polls and serves requests until every sender is gone.
    pub fn run(mut self, requests: Receiver<Request>, mut changed: impl FnMut(&Self)) {
        loop {
            if self.tick().is_some() {
                changed(&self);
            }
            let wait = if self.connection == Connection::Reading { Duration::ZERO } else { POLL };
            match requests.recv_timeout(wait) {
                Ok(Request::Refresh) => self.refresh(),
                Ok(Request::Dismiss) => self.dismiss(),
                Ok(Request::Apply { edits, reply }) => {
                    // The window may have gone; the save is done either way.
                    let _ = reply.send(self.apply(&edits, &mut changed));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn read_all(t: &mut dyn Transport, dir: &Path) -> Result<Snapshot, LinkError> {
    let (revision, raw) = read_keys(t)?;
    let layers = read_layers(dir, &raw).ok_or(LinkError::Corrupt)?;
    let programmed = layers.each_ref().map(Layer::is_programmed);
    Ok(Snapshot {
        revision,
        writable: revision == SUPPORTED_REVISION,
        layers: layers.map(|l| l.0.to_vec()),
        programmed,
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
        layers: Option<[[u8; 192]; 4]>,
    }

    /// The simulator, with events in the outside world while it is in use.
    struct Spy(SimTransport, Arc<Mutex<World>>);

    impl Transport for Spy {
        fn send(&mut self, p: &Payload) -> Result<(), LinkError> {
            let mut w = self.1.lock().unwrap();
            w.packets += 1;
            w.vendor_app |= w.vendor_app_after.is_some_and(|n| w.packets >= n);
            let sent = self.0.send(p);
            w.layers = Some(self.0.layers);
            sent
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
            sim.layers = w.layers.unwrap_or(sim.layers);
            if w.refuse_then_unplug {
                sim.fault = Some(Fault::Reject(u32::MAX));
            }
            Ok(Box::new(Spy(sim, self.0.clone())))
        }
    }

    /// A folder of its own for each test.
    fn folder() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        std::env::temp_dir().join(format!("qk100-worker-{}-{n}", std::process::id()))
    }

    const VOLUME: KeyEdit = KeyEdit { layer: 1, position: 13, code: 0xB9 };

    fn save(w: &mut Worker<FakeHost>, edits: &[KeyEdit]) -> (Result<(), String>, Vec<Connection>) {
        let mut told = Vec::new();
        let result = w.apply(edits, &mut |w| told.push(w.connection().clone()));
        let _ = std::fs::remove_dir_all(&w.dir);
        (result, told)
    }

    fn plugged_in() -> (FakeHost, Worker<FakeHost>) {
        let host = FakeHost::default();
        host.0.lock().unwrap().plugged_in = true;
        (host.clone(), Worker::new(host, folder()))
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
    fn connecting_reads_only_what_the_window_shows() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        let mut trial = SimTransport::new();
        crate::device::read_section(&mut trial, protocol::Section::DeviceInfo).unwrap();
        for i in 0..4 {
            crate::device::read_layer(&mut trial, i).unwrap();
        }
        assert_eq!(host.0.lock().unwrap().packets as usize, trial.sent.len());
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
    fn a_save_reports_progress_and_shows_the_new_keys() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        let (result, told) = save(&mut w, &[VOLUME]);
        assert_eq!(result, Ok(()));
        assert_eq!(told, [
            Connection::Applying { done: 0, total: 1 },
            Connection::Applying { done: 1, total: 1 },
            Connection::Ready,
        ]);
        let s = w.snapshot().unwrap();
        assert_eq!((s.layers[1][13], s.programmed[1]), (0xB9, true));
        assert_eq!(host.0.lock().unwrap().layers.unwrap()[1][13], 0xB9);
        assert_eq!(w.tick(), None);
    }

    #[test]
    fn other_firmware_refuses_a_save() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().revision = Some(0x0126);
        settle(&mut w);
        assert!(save(&mut w, &[VOLUME]).0.unwrap_err().contains("not supported"));
        assert_eq!(host.0.lock().unwrap().opens, 1);
    }

    #[test]
    fn a_save_needs_a_connected_keyboard() {
        let (host, mut w) = plugged_in();
        assert!(save(&mut w, &[VOLUME]).0.unwrap_err().contains("not ready"));
        settle(&mut w);
        host.0.lock().unwrap().vendor_app = true;
        assert!(save(&mut w, &[VOLUME]).0.unwrap_err().contains("Close QK Config"));
        assert_eq!(host.0.lock().unwrap().opens, 1);
    }

    #[test]
    fn a_failed_save_is_followed_by_a_new_read() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().fault_after = Some(5);
        assert!(save(&mut w, &[VOLUME]).0.unwrap_err().contains("unplugged"));
        host.0.lock().unwrap().fault_after = None;
        assert_eq!(w.tick(), Some(Connection::Reading));
        assert_eq!(w.tick(), Some(Connection::Ready));
    }

    #[test]
    fn a_damaged_layer_shows_the_keys_from_before_until_dismissed() {
        let (host, mut w) = plugged_in();
        let mut layers = [[0; 192]; 4];
        layers[1] = Layer([0; 192]).with_key(1, 20, 0x05).0;
        host.0.lock().unwrap().layers = Some(layers);
        settle(&mut w);
        let mut trial = SimTransport::new();
        crate::backup::capture(&mut trial).unwrap();
        host.0.lock().unwrap().fault_after = Some(trial.sent.len() as u32 + 3);
        w.apply(&[VOLUME], &mut |_| {}).unwrap_err();
        host.0.lock().unwrap().fault_after = None;
        assert_eq!(settle(&mut w), Connection::Ready);
        let shown = |w: &Worker<FakeHost>| [13, 20].map(|p| w.snapshot().unwrap().layers[1][p]);
        assert_eq!(shown(&w), [0x45, 0x05]);
        // The damaged layer itself falls back to the factory keys.
        w.dismiss();
        settle(&mut w);
        let _ = std::fs::remove_dir_all(&w.dir);
        assert_eq!(shown(&w), [0x45, crate::keymap::factory(1).0[20]]);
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
