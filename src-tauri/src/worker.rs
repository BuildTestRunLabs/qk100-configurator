//! The one owner of the keyboard: connection state and the latest read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::apply::{ApplyError, BACKUPS, KeyEdit, LIGHTING, SETTINGS, apply, forget_unfinished, in_effect, unfinished};
use crate::backup::{prune, read_keys};
use crate::device::{UploadError, read_section, set_clock, upload};
use crate::keymap::Layer;
use crate::lights::written;
use crate::preferences::Preferences;
use crate::protocol::{self, Payload, Section};
use crate::screen::{self, CHUNK, Picture};
use crate::transport::{LinkError, Transport};

/// Time between two clock syncs, and after a failed one.
const SYNC: Duration = Duration::from_secs(24 * 3600);
const SYNC_RETRY: Duration = Duration::from_secs(300);

/// Least time between two progress reports of an upload.
const REPORT: Duration = Duration::from_millis(100);

/// The firmware revision this app was checked against. Others are view-only.
pub const SUPPORTED_REVISION: u16 = 0x0127;
const POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Connection {
    Disconnected,
    /// Not on the cable, so it cannot be read. The battery level is in percent, if Windows knows it.
    Bluetooth { battery: Option<u8> },
    VendorAppRunning,
    Reading,
    Ready,
    /// Saving layers, lighting and settings: finished and in total.
    Applying { done: usize, total: usize },
    /// Sending a picture: chunks stored and in total.
    Uploading { done: usize, total: usize },
    Failed { message: String },
}

pub enum Request {
    Refresh,
    Dismiss,
    Apply { edits: Vec<KeyEdit>, reply: Sender<Result<(), String>> },
    /// `raw` is as for `Picture::parse`.
    Upload { raw: Vec<u8>, reply: Sender<Result<(), String>> },
    SetClock { reply: Sender<Result<(), String>> },
    Preferences { preferences: Preferences, reply: Sender<Result<(), String>> },
}

/// What the keyboard held at the last complete read. `layers` are the codes in effect.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub revision: u16,
    pub writable: bool,
    pub layers: [Vec<u8>; 4],
    pub programmed: [bool; 4],
    /// Bytes in effect. None until read, which happens after the keys are shown.
    pub lighting: Option<Vec<u8>>,
    /// Whether a PC ever saved the lighting. If not, `lighting` holds starting values.
    #[serde(rename = "lightingSaved")]
    pub lighting_saved: bool,
    pub settings: Option<Vec<u8>>,
}

/// The computer the worker runs on.
pub trait Host: Send + Sync {
    fn vendor_app_running(&self) -> bool;
    fn present(&self) -> bool;
    /// `Bluetooth` or `Disconnected`, for a keyboard that is not present.
    fn off_cable(&self) -> Connection;
    fn open(&self) -> Result<Box<dyn Transport>, LinkError>;
    /// The clock packet for the present time.
    fn clock(&self) -> Payload;
}

pub struct Worker<H: Host> {
    host: Arc<H>,
    /// App data folder, for backups.
    dir: PathBuf,
    connection: Connection,
    snapshot: Option<Snapshot>,
    /// A new read was asked for.
    reread: bool,
    /// Lighting and settings are still to be read.
    late: bool,
    preferences: Preferences,
    /// When to set a kept clock next. None: as soon as the keyboard is ready.
    clock_due: Option<Instant>,
    /// When to try a failed read again, which a kept clock needs.
    reread_due: Option<Instant>,
    /// Set from outside to end an upload.
    pub stop: Arc<AtomicBool>,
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

    fn send_chunk(&mut self, _: &[u8; CHUNK]) -> Result<(), LinkError> {
        unreachable!("pictures are not sent while reading")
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
    pub fn new(host: H, dir: PathBuf, preferences: Preferences) -> Self {
        Worker { host: Arc::new(host), dir, connection: Connection::Disconnected, snapshot: None, reread: false, late: false, preferences, clock_due: None, reread_due: None, stop: Arc::default() }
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
            self.host.off_cable()
        } else {
            match self.connection {
                Connection::Reading => self.read(),
                Connection::Ready if self.late && !self.reread => {
                    self.late = false;
                    self.connection = self.read_late();
                    return Some(self.connection.clone());
                }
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
            Ok(mut snapshot) => {
                if let Some(old) = self.snapshot.take() {
                    snapshot.lighting_saved = old.lighting_saved;
                    (snapshot.lighting, snapshot.settings) = (old.lighting, old.settings);
                }
                self.snapshot = Some(snapshot);
                self.late = true;
                Connection::Ready
            }
            Err(e) => self.failed(e),
        }
    }

    /// Reads what the Keys page does not need, so that it does not have to wait.
    fn read_late(&mut self) -> Connection {
        let result = self.host.open().and_then(|link| {
            let mut t = Watched { link, host: &*self.host, ended: false };
            let mut part = |s, layer| {
                let raw = read_section(&mut t, s)?;
                Ok((in_effect(&self.dir, layer, &raw).ok_or(LinkError::Corrupt)?, written(s, &raw)))
            };
            Ok((part(Section::Lighting, LIGHTING)?, part(Section::Settings, SETTINGS)?))
        });
        match result {
            Ok(((lighting, saved), (settings, _))) => {
                if let Some(s) = &mut self.snapshot {
                    s.lighting_saved = saved;
                    (s.lighting, s.settings) = (Some(lighting), Some(settings));
                }
                Connection::Ready
            }
            Err(e) => self.failed(e),
        }
    }

    fn failed(&self, e: LinkError) -> Connection {
        match e {
            _ if self.host.vendor_app_running() => Connection::VendorAppRunning,
            LinkError::Disconnected => Connection::Disconnected,
            LinkError::Unopenable => Connection::Failed {
                message: "The keyboard is plugged in but cannot be opened. Close other keyboard software, then select Read again.".into(),
            },
            LinkError::Rejected => Connection::Failed {
                message: "The keyboard did not accept a read request. Unplug it, plug it back in, then try again.".into(),
            },
            LinkError::Corrupt => Connection::Failed {
                message: "Data from the keyboard arrived damaged. Try another USB port or cable.".into(),
            },
        }
    }

    /// Saves edits to the keyboard. `changed` is called whenever the UI should be told.
    pub fn apply(&mut self, edits: &[KeyEdit], changed: &mut dyn FnMut(&Self)) -> Result<(), String> {
        self.writable()?;
        let host = self.host.clone();
        let dir = self.dir.clone();
        // A save also repairs lighting that an earlier one damaged.
        let lights = edits.iter().any(|e| e.layer == LIGHTING) || unfinished(&dir).is_some_and(|u| u.before.contains_key(&LIGHTING));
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
            Ok([a, b, c, d, lighting, settings]) => {
                self.late = false;
                if let Some(s) = &mut self.snapshot {
                    s.layers = [a, b, c, d];
                    s.programmed = programmed(&s.layers);
                    s.lighting_saved |= lights;
                    (s.lighting, s.settings) = (Some(lighting), Some(settings));
                }
                self.prune();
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

    /// Replaces a picture on the keyboard. A copy is kept, so that it can be sent again.
    pub fn upload(&mut self, raw: &[u8], changed: &mut dyn FnMut(&Self)) -> Result<(), String> {
        let picture = Picture::parse(raw).ok_or("This picture does not fit on the keyboard.")?;
        self.writable()?;
        let host = self.host.clone();
        let mut link = host.open().map_err(|_| "The keyboard cannot be opened. Close other keyboard software, then try again.")?;
        let dir = screen::folder(&self.dir);
        let was_incomplete = screen::incomplete(&dir, picture.slot);
        screen::keep(&dir, raw).map_err(|e| format!("Could not save a copy of the picture, so nothing was sent: {e}"))?;
        let stop = self.stop.clone();
        let mut told: Option<Instant> = None;
        let result = upload(link.as_mut(), &picture, &|| stop.load(Relaxed) || host.vendor_app_running(), &mut |done, total| {
            if done == 0 || done == total || told.is_none_or(|t| t.elapsed() >= REPORT) {
                told = Some(Instant::now());
                self.connection = Connection::Uploading { done, total };
                changed(self);
            }
        });
        self.connection = Connection::Ready;
        changed(self);
        match result {
            Ok(()) => {
                // The picture is on the keyboard. At worst it is offered again.
                let _ = screen::sent(&dir, picture.slot);
                return Ok(());
            }
            Err(UploadError::NotStarted(_) | UploadError::Cancelled) if !was_incomplete => screen::forget(&dir, picture.slot),
            Err(_) => {}
        }
        Err(match result.unwrap_err() {
            UploadError::NotStarted(_) | UploadError::Cancelled if host.vendor_app_running() => "Close QK Config, then send the picture again. Nothing was changed.",
            _ if host.vendor_app_running() => {
                "QK Config was opened. The picture on the keyboard is incomplete. Close QK Config, then send it again."
            }
            UploadError::NotStarted(LinkError::Disconnected) => "The keyboard was unplugged. Nothing was changed.",
            UploadError::NotStarted(_) => "The keyboard did not accept the picture. Nothing was changed. Try again.",
            UploadError::Cancelled => "Stopped. Nothing was changed.",
            UploadError::Stopped => "Stopped. The picture on the keyboard is incomplete until you send one again.",
            UploadError::Incomplete(LinkError::Disconnected) => {
                "The keyboard was unplugged. The picture on it is incomplete. Plug it in, then send it again."
            }
            UploadError::Incomplete(_) => "The keyboard stopped answering. The picture on it is incomplete. Send it again.",
        }
        .into())
    }

    /// Deletes the backups beyond the number the user wants.
    fn prune(&self) {
        // Until a save is finished, any backup may be needed.
        if let Some(keep) = self.preferences.keep_backups
            && unfinished(&self.dir).is_none()
        {
            prune(&self.dir.join(BACKUPS), keep);
        }
    }

    /// Whether the keyboard may be changed now, or the reason why not.
    fn writable(&self) -> Result<(), String> {
        if self.snapshot.as_ref().is_some_and(|s| !s.writable) {
            return Err(ApplyError::Unsupported.to_string());
        }
        if self.host.vendor_app_running() {
            return Err(ApplyError::Stopped(None).to_string());
        }
        if self.connection != Connection::Ready {
            return Err("The keyboard is not ready. Wait until it is connected, then try again.".into());
        }
        Ok(())
    }

    pub fn set_clock(&mut self) -> Result<(), String> {
        self.writable()?;
        let result = self.host.open().and_then(|mut t| set_clock(t.as_mut(), &|| self.host.clock(), &|| self.host.vendor_app_running()));
        result.map_err(|e| match e {
            _ if self.host.vendor_app_running() => ApplyError::Stopped(None).to_string(),
            LinkError::Disconnected => "The keyboard was unplugged before its clock was set.".into(),
            LinkError::Unopenable => "The keyboard cannot be opened. Close other keyboard software, then try again.".into(),
            _ => "The keyboard did not accept the time. Try again.".into(),
        })
    }

    /// Sets the clock if that is wanted and due.
    fn sync_clock(&mut self, now: Instant) {
        // In the tray nobody sees that a read failed.
        if self.preferences.keep_clock && matches!(self.connection, Connection::Failed { .. }) {
            self.reread |= now >= *self.reread_due.get_or_insert(now + SYNC_RETRY);
        } else {
            self.reread_due = None;
        }
        if matches!(self.connection, Connection::Disconnected | Connection::Bluetooth { .. }) {
            self.clock_due = None;
        }
        let ready = self.connection == Connection::Ready && !self.late && !self.reread;
        if !self.preferences.keep_clock || !ready || self.host.vendor_app_running() || self.clock_due.is_some_and(|due| now < due) {
            return;
        }
        let wait = if self.set_clock().is_ok() { SYNC } else { SYNC_RETRY };
        self.clock_due = Some(now + wait);
    }

    /// Polls and serves requests until every sender is gone.
    pub fn run(mut self, requests: Receiver<Request>, mut changed: impl FnMut(&Self)) {
        loop {
            if self.tick().is_some() {
                changed(&self);
            }
            self.sync_clock(Instant::now());
            let busy = self.connection == Connection::Reading || (self.connection == Connection::Ready && self.late);
            let wait = if busy { Duration::ZERO } else { POLL };
            match requests.recv_timeout(wait) {
                Ok(Request::Refresh) => self.refresh(),
                Ok(Request::Dismiss) => self.dismiss(),
                Ok(Request::Apply { edits, reply }) => {
                    // The window may have gone; the save is done either way.
                    let _ = reply.send(self.apply(&edits, &mut changed));
                }
                Ok(Request::Upload { raw, reply }) => {
                    let _ = reply.send(self.upload(&raw, &mut changed));
                }
                Ok(Request::SetClock { reply }) => {
                    let _ = reply.send(self.set_clock());
                }
                Ok(Request::Preferences { preferences, reply }) => {
                    self.preferences = preferences;
                    self.prune();
                    let _ = reply.send(Ok(()));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn read_all(t: &mut dyn Transport, dir: &Path) -> Result<Snapshot, LinkError> {
    let (revision, raw) = read_keys(t)?;
    let mut layers = raw;
    for (i, layer) in layers.iter_mut().enumerate() {
        *layer = in_effect(dir, i as u8, layer).ok_or(LinkError::Corrupt)?;
    }
    Ok(Snapshot {
        revision,
        writable: revision == SUPPORTED_REVISION,
        programmed: programmed(&layers),
        layers,
        lighting: None,
        lighting_saved: false,
        settings: None,
    })
}

fn programmed(layers: &[Vec<u8>; 4]) -> [bool; 4] {
    layers.each_ref().map(|l| Layer::from_bytes(l).is_some_and(|l| l.is_programmed()))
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
        /// Connected over Bluetooth, with this battery level.
        bluetooth: Option<u8>,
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
        lighting: Option<[u8; 64]>,
        /// Operations sent, in order.
        ops: Vec<u8>,
        chunks: u32,
        /// QK Config starts, or the user presses Stop, after this many chunks.
        vendor_app_after_chunks: Option<u32>,
        stop_after_chunks: Option<u32>,
        stop: Arc<AtomicBool>,
        /// Refuse everything in the next session.
        refuse: bool,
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
            w.lighting = Some(self.0.lighting);
            if p[0] == 4 {
                w.ops.push(p[1]);
            }
            sent
        }
        fn receive(&mut self) -> Result<Payload, LinkError> {
            self.0.receive()
        }
        fn send_chunk(&mut self, chunk: &[u8; CHUNK]) -> Result<(), LinkError> {
            let mut w = self.1.lock().unwrap();
            w.chunks += 1;
            w.vendor_app |= w.vendor_app_after_chunks.is_some_and(|n| w.chunks >= n);
            if w.stop_after_chunks.is_some_and(|n| w.chunks >= n) {
                w.stop.store(true, Relaxed);
            }
            self.0.send_chunk(chunk)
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
        fn off_cable(&self) -> Connection {
            self.0.lock().unwrap().bluetooth.map_or(Connection::Disconnected, |b| Connection::Bluetooth { battery: Some(b) })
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
            sim.lighting = w.lighting.unwrap_or(sim.lighting);
            if w.refuse {
                sim.fault = Some(Fault::Reject(u32::MAX));
            }
            if w.refuse_then_unplug {
                sim.fault = Some(Fault::Reject(u32::MAX));
            }
            Ok(Box::new(Spy(sim, self.0.clone())))
        }
        fn clock(&self) -> Payload {
            protocol::clock(2026, 12, 30, 14, 5, 9, 3)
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
        (host.clone(), Worker::new(host, folder(), Preferences::default()))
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
    fn a_keyboard_on_bluetooth_is_shown_and_left_alone() {
        let host = FakeHost::default();
        let mut w = Worker::new(host.clone(), folder(), Preferences::default());
        host.0.lock().unwrap().bluetooth = Some(80);
        assert_eq!(w.tick(), Some(Connection::Bluetooth { battery: Some(80) }));
        assert_eq!(w.tick(), None);
        host.0.lock().unwrap().bluetooth = Some(79);
        assert_eq!(w.tick(), Some(Connection::Bluetooth { battery: Some(79) }));
        assert_eq!(host.0.lock().unwrap().opens, 0);
        host.0.lock().unwrap().plugged_in = true;
        assert_eq!(settle(&mut w), Connection::Ready);
    }

    #[test]
    fn a_kept_clock_is_set_again_after_bluetooth() {
        let (host, mut w) = plugged_in();
        let start = Instant::now();
        settle(&mut w);
        assert_eq!(synced(&host, &mut w, start), 1);
        {
            let mut world = host.0.lock().unwrap();
            (world.plugged_in, world.bluetooth) = (false, Some(80));
        }
        settle(&mut w);
        assert_eq!(synced(&host, &mut w, start), 0);
        host.0.lock().unwrap().plugged_in = true;
        settle(&mut w);
        assert_eq!(synced(&host, &mut w, start), 1);
    }

    #[test]
    fn read_again_reads_again() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        w.refresh();
        assert_eq!(w.tick(), Some(Connection::Reading));
        assert_eq!(w.tick(), Some(Connection::Ready));
        assert_eq!(w.tick(), Some(Connection::Ready));
        assert_eq!(w.tick(), None);
        assert_eq!(host.0.lock().unwrap().opens, 4);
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
        assert_eq!(host.0.lock().unwrap().opens, 4);
    }

    #[test]
    fn reading_is_announced_before_it_starts() {
        let (host, mut w) = plugged_in();
        assert_eq!(w.tick(), Some(Connection::Reading));
        assert_eq!(host.0.lock().unwrap().opens, 0);
        assert_eq!(w.tick(), Some(Connection::Ready));
        // Lighting and settings arrive with the second one.
        assert_eq!(w.tick(), Some(Connection::Ready));
        assert_eq!(w.tick(), None);
    }

    #[test]
    fn keys_are_shown_before_lighting_is_read() {
        let (host, mut w) = plugged_in();
        w.tick();
        assert_eq!(w.tick(), Some(Connection::Ready));
        let s = w.snapshot().unwrap();
        assert_eq!((s.layers[0][1], &s.lighting, &s.settings), (0x29, &None, &None));
        assert_eq!(host.0.lock().unwrap().ops, [5, 2, 0x10, 2, 0x10, 2, 0x10, 2, 0x10, 2]);
        host.0.lock().unwrap().ops.clear();
        assert_eq!(w.tick(), Some(Connection::Ready));
        assert_eq!(host.0.lock().unwrap().ops, [0x12, 2, 0x16, 2]);
        let s = w.snapshot().unwrap();
        assert_eq!((s.lighting.as_ref().unwrap()[0], s.settings.as_ref().unwrap()[8]), (4, 2));
    }

    #[test]
    fn a_failed_late_read_keeps_the_keys() {
        let (host, mut w) = plugged_in();
        w.tick();
        w.tick();
        host.0.lock().unwrap().refuse = true;
        assert!(matches!(w.tick(), Some(Connection::Failed { .. })));
        assert_eq!(w.snapshot().unwrap().layers[0][1], 0x29);
        assert_eq!(w.tick(), None);
        host.0.lock().unwrap().refuse = false;
        w.refresh();
        assert_eq!(settle(&mut w), Connection::Ready);
        assert!(w.snapshot().unwrap().lighting.is_some());
    }

    #[test]
    fn reading_again_keeps_the_old_lighting_until_the_new_arrives() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        let mut lighting = [1; 64];
        lighting[14..16].copy_from_slice(&[0xAA, 0x55]);
        host.0.lock().unwrap().lighting = Some(lighting);
        w.refresh();
        w.tick();
        w.tick();
        let effect = |w: &Worker<FakeHost>| w.snapshot().unwrap().lighting.as_ref().unwrap()[0];
        assert_eq!(effect(&w), 4);
        w.tick();
        assert_eq!(effect(&w), 1);
    }

    #[test]
    fn a_keyboard_never_lit_from_a_pc_is_told_apart() {
        let lit = |w: &Worker<FakeHost>| w.snapshot().unwrap().lighting_saved;
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().lighting = Some([0xFF; 64]);
        settle(&mut w);
        assert!(!lit(&w));
        save(&mut w, &[KeyEdit { layer: 0, position: 5, code: 9 }]).0.unwrap();
        assert!(!lit(&w), "keys only");
        save(&mut w, &[KeyEdit { layer: crate::apply::LIGHTING, position: 0, code: 4 }]).0.unwrap();
        assert!(lit(&w));
        w.refresh();
        settle(&mut w);
        assert!(lit(&w), "read back");
    }

    #[test]
    fn a_save_shows_the_new_lighting() {
        let (_, mut w) = plugged_in();
        w.tick();
        w.tick();
        // Even before the late read.
        assert_eq!(save(&mut w, &[KeyEdit { layer: crate::apply::LIGHTING, position: 0, code: 6 }]).0, Ok(()));
        assert_eq!(w.snapshot().unwrap().lighting.as_ref().unwrap()[0], 6);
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
    fn sets_the_clock() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().ops.clear();
        assert_eq!(w.set_clock(), Ok(()));
        assert_eq!(host.0.lock().unwrap().ops, [0x18, 0x28, 0x02]);
        assert_eq!(w.connection(), &Connection::Ready);
    }

    #[test]
    fn the_clock_is_not_tried_again_once_qk_config_runs() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        {
            let mut h = host.0.lock().unwrap();
            h.ops.clear();
            h.refuse = true;
            h.vendor_app_after = Some(h.packets + 1);
        }
        assert!(w.set_clock().unwrap_err().contains("Close QK Config"));
        assert_eq!(host.0.lock().unwrap().ops, [0x18]);
    }

    #[test]
    fn the_clock_needs_a_ready_and_supported_keyboard() {
        let (host, mut w) = plugged_in();
        assert!(w.set_clock().unwrap_err().contains("not ready"));
        settle(&mut w);
        host.0.lock().unwrap().vendor_app = true;
        assert!(w.set_clock().unwrap_err().contains("Close QK Config"));
        host.0.lock().unwrap().vendor_app = false;
        host.0.lock().unwrap().refuse = true;
        assert!(w.set_clock().unwrap_err().contains("did not accept the time"));

        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().revision = Some(0x0126);
        settle(&mut w);
        host.0.lock().unwrap().ops.clear();
        assert!(w.set_clock().unwrap_err().contains("not supported"));
        assert!(host.0.lock().unwrap().ops.is_empty());
    }

    /// Clock settings sent since the last call, when synced at `now`.
    fn synced(host: &FakeHost, w: &mut Worker<FakeHost>, now: Instant) -> usize {
        host.0.lock().unwrap().ops.clear();
        w.sync_clock(now);
        host.0.lock().unwrap().ops.iter().filter(|op| **op == 0x28).count()
    }

    #[test]
    fn a_kept_clock_is_set_on_connecting_and_every_day() {
        let (host, mut w) = plugged_in();
        let start = Instant::now();
        let after = |minutes: u64| start + Duration::from_secs(minutes * 60);
        settle(&mut w);
        w.preferences.keep_clock = false;
        assert_eq!(synced(&host, &mut w, start), 0, "turned off");
        w.preferences = Preferences::default();
        assert_eq!(synced(&host, &mut w, start), 1);
        assert_eq!(synced(&host, &mut w, after(24 * 60 - 1)), 0);
        assert_eq!(synced(&host, &mut w, after(24 * 60 + 1)), 1);
        host.0.lock().unwrap().plugged_in = false;
        settle(&mut w);
        assert_eq!(synced(&host, &mut w, after(24 * 60 + 2)), 0, "unplugged");
        host.0.lock().unwrap().plugged_in = true;
        settle(&mut w);
        assert_eq!(synced(&host, &mut w, after(24 * 60 + 3)), 1, "plugged in again");
    }

    #[test]
    fn a_kept_clock_waits_for_the_first_read_and_for_qk_config() {
        let (host, mut w) = plugged_in();
        w.preferences.keep_clock = true;
        let now = Instant::now();
        w.tick();
        w.tick();
        assert_eq!(w.connection(), &Connection::Ready);
        assert_eq!(synced(&host, &mut w, now), 0, "lighting and settings come first");
        w.tick();
        host.0.lock().unwrap().vendor_app = true;
        assert_eq!(synced(&host, &mut w, now), 0);
        assert!(host.0.lock().unwrap().ops.is_empty());
        host.0.lock().unwrap().vendor_app = false;
        assert_eq!(synced(&host, &mut w, now), 1, "not held back by the refusal");
    }

    #[test]
    fn a_failed_sync_is_tried_again_after_minutes() {
        let (host, mut w) = plugged_in();
        w.preferences.keep_clock = true;
        let start = Instant::now();
        let after = |minutes: u64| start + Duration::from_secs(minutes * 60);
        settle(&mut w);
        host.0.lock().unwrap().cannot_open = true;
        synced(&host, &mut w, start);
        host.0.lock().unwrap().cannot_open = false;
        assert_eq!(synced(&host, &mut w, after(4)), 0);
        assert_eq!(synced(&host, &mut w, after(6)), 1);
        assert_eq!(w.connection(), &Connection::Ready);
    }

    #[test]
    fn a_failed_read_is_tried_again_if_the_clock_is_kept() {
        let (host, mut w) = plugged_in();
        let start = Instant::now();
        let after = |minutes: u64| start + Duration::from_secs(minutes * 60);
        host.0.lock().unwrap().cannot_open = true;
        assert!(matches!(settle(&mut w), Connection::Failed { .. }));
        host.0.lock().unwrap().cannot_open = false;
        w.preferences.keep_clock = false;
        w.sync_clock(start);
        w.sync_clock(after(6));
        assert!(matches!(settle(&mut w), Connection::Failed { .. }), "left to the user");
        w.preferences.keep_clock = true;
        w.sync_clock(after(7));
        w.sync_clock(after(11));
        assert!(matches!(settle(&mut w), Connection::Failed { .. }), "too soon");
        w.sync_clock(after(13));
        assert_eq!(settle(&mut w), Connection::Ready);
        assert_eq!(synced(&host, &mut w, after(13)), 1);
    }

    fn pictures(w: &Worker<FakeHost>) -> PathBuf {
        w.dir.join("backups").join("pictures")
    }

    /// 32 chunks for the second slot.
    fn picture() -> Vec<u8> {
        let mut raw = vec![1, 2, 20, 20];
        raw.resize(4 + 2 * crate::screen::FRAME, 7);
        raw
    }

    fn send(w: &mut Worker<FakeHost>) -> (Result<(), String>, Vec<Connection>) {
        let mut told = Vec::new();
        let result = w.upload(&picture(), &mut |w| told.push(w.connection().clone()));
        (result, told)
    }

    #[test]
    fn an_upload_reports_progress_and_ends_ready() {
        let (_, mut w) = plugged_in();
        settle(&mut w);
        let (result, told) = send(&mut w);
        assert_eq!(result, Ok(()));
        assert_eq!(told.first(), Some(&Connection::Uploading { done: 0, total: 32 }));
        assert_eq!(told[told.len() - 2..], [Connection::Uploading { done: 32, total: 32 }, Connection::Ready]);
        assert_eq!(screen::kept(&pictures(&w), 1), Some((picture(), true)));
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn an_interrupted_picture_can_be_sent_again() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().fault_after = Some(9);
        assert_eq!(send(&mut w).0.unwrap_err(), "The keyboard was unplugged. The picture on it is incomplete. Plug it in, then send it again.");
        assert_eq!(screen::kept(&pictures(&w), 1), Some((picture(), false)));
        // Nothing more is damaged if the next try does not even start.
        host.0.lock().unwrap().fault_after = Some(0);
        assert!(send(&mut w).0.is_err());
        assert_eq!(screen::kept(&pictures(&w), 1), Some((picture(), false)));
        host.0.lock().unwrap().fault_after = None;
        assert_eq!(send(&mut w).0, Ok(()));
        assert_eq!(screen::kept(&pictures(&w), 1), Some((picture(), true)));
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn a_picture_that_did_not_start_is_not_called_incomplete() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().refuse = true;
        assert_eq!(send(&mut w).0.unwrap_err(), "The keyboard did not accept the picture. Nothing was changed. Try again.");
        assert_eq!(screen::kept(&pictures(&w), 1), None);
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn stopping_before_the_first_chunk_says_nothing_was_changed() {
        let (_, mut w) = plugged_in();
        settle(&mut w);
        w.stop.store(true, Relaxed);
        assert_eq!(send(&mut w).0.unwrap_err(), "Stopped. Nothing was changed.");
        assert_eq!(screen::kept(&pictures(&w), 1), None);
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn stopping_says_the_picture_is_incomplete() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().stop_after_chunks = Some(3);
        host.0.lock().unwrap().stop = w.stop.clone();
        assert_eq!(send(&mut w).0.unwrap_err(), "Stopped. The picture on the keyboard is incomplete until you send one again.");
        assert_eq!((host.0.lock().unwrap().chunks, w.connection()), (3, &Connection::Ready));
        assert_eq!(screen::kept(&pictures(&w), 1), Some((picture(), false)));
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn qk_config_ends_an_upload_between_chunks() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().vendor_app_after_chunks = Some(3);
        assert_eq!(send(&mut w).0.unwrap_err(), "QK Config was opened. The picture on the keyboard is incomplete. Close QK Config, then send it again.");
        assert_eq!(host.0.lock().unwrap().chunks, 3);
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn other_firmware_gets_no_picture() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().revision = Some(0x0126);
        settle(&mut w);
        host.0.lock().unwrap().ops.clear();
        assert!(send(&mut w).0.unwrap_err().contains("not supported"));
        assert!(host.0.lock().unwrap().ops.is_empty());
        assert!(!w.dir.exists());
    }

    #[test]
    fn a_picture_that_does_not_fit_is_refused() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        assert!(w.upload(&[2, 1, 20], &mut |_| ()).unwrap_err().contains("does not fit"));
        assert_eq!(host.0.lock().unwrap().chunks, 0);
    }

    #[test]
    fn the_clock_waits_for_an_upload() {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        host.0.lock().unwrap().ops.clear();
        send(&mut w).0.unwrap();
        assert_eq!(host.0.lock().unwrap().ops, [0x18, 0x28, 0x02, 0x18, 0x72, 0x02]);
        assert_eq!(synced(&host, &mut w, Instant::now()), 1);
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    /// A keyboard, a limit of two, and three old backups.
    fn with_old_backups() -> (FakeHost, Worker<FakeHost>, PathBuf) {
        let (host, mut w) = plugged_in();
        settle(&mut w);
        w.preferences.keep_backups = Some(2);
        let dir = w.dir.join(crate::apply::BACKUPS);
        std::fs::create_dir_all(&dir).unwrap();
        for n in 1..=3 {
            std::fs::write(dir.join(format!("qk100-{n}-0.json")), "{}").unwrap();
        }
        (host, w, dir)
    }

    #[test]
    fn a_good_save_deletes_the_oldest_backups() {
        let (_, mut w, dir) = with_old_backups();
        w.apply(&[VOLUME], &mut |_| ()).unwrap();
        let left = crate::backup::list(&dir);
        assert_eq!((left.len(), left[1].created), (2, 3));
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn no_backup_is_deleted_while_a_save_is_unfinished() {
        let (host, mut w, dir) = with_old_backups();
        let mut trial = SimTransport::new();
        crate::backup::capture(&mut trial).unwrap();
        host.0.lock().unwrap().fault_after = Some(trial.sent.len() as u32 + 3);
        assert!(w.apply(&[VOLUME], &mut |_| ()).is_err());
        assert!(crate::apply::unfinished(&w.dir).is_some());
        w.prune();
        assert_eq!(crate::backup::list(&dir).len(), 4);
        w.dismiss();
        w.prune();
        assert_eq!(crate::backup::list(&dir).len(), 2);
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[test]
    fn other_firmware_refuses_a_save() {
        let (host, mut w) = plugged_in();
        host.0.lock().unwrap().revision = Some(0x0126);
        settle(&mut w);
        assert!(save(&mut w, &[VOLUME]).0.unwrap_err().contains("not supported"));
        assert_eq!(host.0.lock().unwrap().opens, 2);
    }

    #[test]
    fn a_save_needs_a_connected_keyboard() {
        let (host, mut w) = plugged_in();
        assert!(save(&mut w, &[VOLUME]).0.unwrap_err().contains("not ready"));
        settle(&mut w);
        host.0.lock().unwrap().vendor_app = true;
        assert!(save(&mut w, &[VOLUME]).0.unwrap_err().contains("Close QK Config"));
        assert_eq!(host.0.lock().unwrap().opens, 2);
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
