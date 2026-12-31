//! Transactions with the keyboard.

use crate::keymap::Layer;
use crate::protocol::{self, Payload, Section};
use crate::screen::{CHUNK, Picture};
use crate::transport::{LinkError, Transport};

/// Milliseconds between packets, as QK Config does it.
const GAP: u64 = 10;
/// Milliseconds before and after the commit that ends a read.
const SETTLE: u64 = 36;

/// The keyboard drops an unfinished transfer after 2000 ms of silence. Any sooner, a retry fails too.
const RECOVERY: u64 = 2200;
const ATTEMPTS: u32 = 3;
/// Longest wait for a command to be processed. Setting the clock redraws the screen first.
const BUSY: u64 = 1000;

/// Sends one command and returns the keyboard's reply if it was accepted.
fn command(t: &mut dyn Transport, p: &Payload) -> Result<Payload, LinkError> {
    t.pause(GAP);
    t.send(p)?;
    t.pause(GAP);
    let mut reply = t.receive()?;
    let mut waited = 0;
    while protocol::is_pending(p, &reply) && waited < BUSY {
        t.pause(GAP);
        waited += GAP;
        reply = t.receive()?;
    }
    if protocol::is_ack(p, &reply) {
        Ok(reply)
    } else {
        Err(LinkError::Rejected)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// The keyboard is unchanged.
    NotStarted(LinkError),
    /// The section was erased and may be partly written. Write it again.
    Incomplete(LinkError),
    /// The keyboard holds something other than what was sent.
    Mismatch,
}

/// Replaces a key layer, the lighting or the settings, and reads it back. Damage is repaired by
/// writing once more.
pub fn write_section(t: &mut dyn Transport, s: Section, raw: &[u8]) -> Result<(), WriteError> {
    let first = write_once(t, s, raw);
    let result = match first {
        Err(WriteError::Mismatch | WriteError::Incomplete(LinkError::Rejected | LinkError::Corrupt)) => {
            t.pause(RECOVERY);
            // The section is already damaged, so a second failure is never "unchanged".
            write_once(t, s, raw).map_err(|e| match e {
                WriteError::NotStarted(e) => WriteError::Incomplete(e),
                e => e,
            })
        }
        other => other,
    };
    // The keyboard may still wait for data. Any command sent now would be stored as such.
    if let Err(WriteError::NotStarted(e) | WriteError::Incomplete(e)) = &result
        && *e != LinkError::Disconnected
    {
        t.pause(RECOVERY);
    }
    result
}

pub fn write_layer(t: &mut dyn Transport, index: u8, raw: &[u8; 192]) -> Result<(), WriteError> {
    write_section(t, Section::Keymap(index), raw)
}

/// Sets the keyboard's clock. `now` gives the clock packet, asked for again on every try.
/// Not tried again once `stop` says so.
pub fn set_clock(t: &mut dyn Transport, now: &dyn Fn() -> Payload, stop: &dyn Fn() -> bool) -> Result<(), LinkError> {
    let mut result = Ok(());
    for attempt in 0..ATTEMPTS {
        if attempt > 0 && stop() {
            break;
        }
        result = send_clock_packet(t, now);
        match result {
            Ok(()) | Err(LinkError::Disconnected) => break,
            Err(_) => t.pause(RECOVERY),
        }
    }
    result
}

/// `packet` is asked for as late as possible, because it may hold the time.
fn send_clock_packet(t: &mut dyn Transport, packet: &dyn Fn() -> Payload) -> Result<(), LinkError> {
    command(t, &protocol::begin())?;
    command(t, &protocol::clock_request())?;
    t.pause(GAP);
    t.send(&packet())?;
    t.pause(SETTLE);
    command(t, &protocol::commit()).map(|_| ())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadError {
    /// The picture on the keyboard is unchanged.
    NotStarted(LinkError),
    /// As `NotStarted`, but ended through `stop`.
    Cancelled,
    /// The slot may hold a mix of the old and the new picture.
    Stopped,
    /// As `Stopped`, but not by the user.
    Incomplete(LinkError),
}

/// Replaces the picture in a slot. `progress` gets the chunks stored and the chunks in all.
/// The keyboard counts chunks, so after a lost answer everything is sent again, never one chunk.
pub fn upload(
    t: &mut dyn Transport,
    p: &Picture,
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), UploadError> {
    let chunks = p.chunks();
    let mut damaged = false;
    let mut result = Ok(());
    for _ in 0..ATTEMPTS {
        // QK Config may have been opened during the rest.
        if stop() {
            return Err(stopped(damaged));
        }
        result = upload_once(t, p.slot, &chunks, stop, progress, &mut damaged);
        match result {
            Ok(()) | Err(UploadError::NotStarted(LinkError::Disconnected) | UploadError::Incomplete(LinkError::Disconnected)) => break,
            // The keyboard still waits for data, and gives up after this rest.
            Err(_) => t.pause(RECOVERY),
        }
        if matches!(result, Err(UploadError::Stopped | UploadError::Cancelled)) {
            break;
        }
    }
    result
}

fn stopped(damaged: bool) -> UploadError {
    if damaged { UploadError::Stopped } else { UploadError::Cancelled }
}

fn upload_once(
    t: &mut dyn Transport,
    slot: u8,
    chunks: &[[u8; CHUNK]],
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
    damaged: &mut bool,
) -> Result<(), UploadError> {
    let failed = |damaged: bool, e| if damaged { UploadError::Incomplete(e) } else { UploadError::NotStarted(e) };
    send_clock_packet(t, &|| protocol::select_slot(slot))
        .and_then(|_| command(t, &protocol::begin()))
        .and_then(|_| command(t, &protocol::picture_request(chunks.len() as u16)))
        .map_err(|e| failed(*damaged, e))?;
    progress(0, chunks.len());
    for (i, chunk) in chunks.iter().enumerate() {
        if stop() {
            return Err(stopped(*damaged));
        }
        let sent = t.send_chunk(chunk);
        *damaged |= sent != Err(LinkError::Unopenable);
        sent.map_err(|e| failed(*damaged, e))?;
        progress(i + 1, chunks.len());
    }
    t.pause(80);
    // Every chunk was confirmed, so the picture is whole whatever the answer.
    if command(t, &protocol::commit()).is_err() {
        t.pause(RECOVERY);
    }
    Ok(())
}

fn write_once(t: &mut dyn Transport, s: Section, raw: &[u8]) -> Result<(), WriteError> {
    start_write(t, s)?;
    send_data(t, s, raw).map_err(WriteError::Incomplete)?;
    t.pause(100);
    let stored = read_section(t, s).map_err(WriteError::Incomplete)?;
    if stored == raw { Ok(()) } else { Err(WriteError::Mismatch) }
}

/// Gets a write accepted. No data is sent yet, so this part can be repeated safely.
fn start_write(t: &mut dyn Transport, s: Section) -> Result<(), WriteError> {
    let mut last = LinkError::Rejected;
    let mut requested = false;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            t.pause(RECOVERY);
        }
        let reply = command(t, &protocol::begin()).and_then(|_| {
            requested = true;
            command(t, &protocol::write_request(s))
        });
        match reply {
            Ok(_) => return Ok(()),
            Err(e) => last = e,
        }
        if last == LinkError::Disconnected {
            break;
        }
    }
    // The first data packet erases a layer. Lighting and settings are erased by the request,
    // even if its reply is lost.
    if requested && !matches!(s, Section::Keymap(_)) {
        Err(WriteError::Incomplete(last))
    } else {
        Err(WriteError::NotStarted(last))
    }
}

fn send_data(t: &mut dyn Transport, s: Section, raw: &[u8]) -> Result<(), LinkError> {
    for packet in raw.as_chunks::<64>().0 {
        t.pause(GAP);
        t.send(packet)?;
    }
    t.pause(SETTLE);
    command(t, &protocol::commit())?;
    t.pause(SETTLE);
    if s != Section::Settings {
        command(t, &protocol::finish())?;
    }
    Ok(())
}

/// One read, and whether its checksum fits.
fn read_once(t: &mut dyn Transport, s: Section) -> Result<(Vec<u8>, bool), LinkError> {
    let request = protocol::read_request(s);
    let mut data = Vec::with_capacity(s.packets() as usize * 64);
    let refused = match command(t, &request) {
        Ok(_) => false,
        // About 1 read in 40 meets a refusal. The keyboard serves the next request at once, but
        // without a reply before the data. The commit and the sum below tell if that happened.
        Err(LinkError::Rejected) => {
            t.pause(GAP);
            t.send(&request)?;
            t.pause(GAP);
            let first = t.receive()?;
            if !protocol::is_ack(&request, &first) {
                data.extend(first);
            }
            true
        }
        Err(e) => return Err(e),
    };
    while data.len() < s.packets() as usize * 64 {
        t.pause(GAP);
        data.extend(t.receive()?);
    }
    t.pause(SETTLE);
    let reply = command(t, &protocol::commit())?;
    t.pause(SETTLE);
    // The keyboard also sums the 64 bytes after the section: blank (00) or erased (FF).
    let sum: u32 = data.iter().map(|b| u32::from(*b)).sum();
    let extra = protocol::checksum(&reply).wrapping_sub(sum);
    let fits = extra == 0 || extra == 64 * 0xFF;
    if refused && !fits {
        return Err(LinkError::Rejected);
    }
    Ok((data, fits))
}

pub fn read_section(t: &mut dyn Transport, s: Section) -> Result<Vec<u8>, LinkError> {
    let mut previous = None;
    let mut last = LinkError::Rejected;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            t.pause(RECOVERY);
        }
        match read_once(t, s) {
            // Macros fill their area, so other data may follow: two identical reads also count.
            Ok((data, fits)) if fits || (s == Section::Macros && previous.as_ref() == Some(&data)) => return Ok(data),
            Ok((data, _)) => {
                previous = Some(data);
                last = LinkError::Corrupt;
            }
            Err(LinkError::Disconnected) => return Err(LinkError::Disconnected),
            Err(e) => last = e,
        }
    }
    Err(last)
}

pub fn read_layer(t: &mut dyn Transport, index: u8) -> Result<Layer, LinkError> {
    let data = read_section(t, Section::Keymap(index))?;
    Ok(Layer::from_bytes(&data).expect("a keymap section is three packets"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::FRAME;
    use crate::sim::{Fault, SimTransport};

    #[test]
    fn reading_a_layer_sends_only_the_request_and_commit() {
        let mut sim = SimTransport::new();
        sim.layers[1] = Layer([0; 192]).with_key(1, 13, 0x04).0;
        assert_eq!(read_layer(&mut sim, 1).unwrap().0[13], 0x04);
        let ops: Vec<u8> = sim.sent.iter().map(|p| p[1]).collect();
        assert_eq!(ops, [0x10, 0x02]);
    }

    #[test]
    fn one_refusal_costs_no_long_rest() {
        let mut sim = SimTransport::new();
        sim.layers[0][5] = 9;
        sim.fault = Some(Fault::RefuseOnce);
        assert_eq!(read_layer(&mut sim, 0).unwrap().0[5], 9);
        assert!(sim.waited_ms < 1000, "{} ms", sim.waited_ms);
    }

    #[test]
    fn rejection_is_retried_twice_then_fails() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(2));
        assert!(read_layer(&mut sim, 0).is_ok());
        // The request twice and the commit, in each of three attempts.
        sim.fault = Some(Fault::Reject(9));
        assert_eq!(read_layer(&mut sim, 0).unwrap_err(), LinkError::Rejected);
    }

    #[test]
    fn unplugging_reports_disconnected() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::DisconnectAfter(1));
        assert_eq!(
            read_section(&mut sim, Section::Macros).unwrap_err(),
            LinkError::Disconnected
        );
    }

    #[test]
    fn recovers_from_a_transfer_another_program_abandoned() {
        let mut sim = SimTransport::new();
        sim.send(&protocol::read_request(Section::Macros)).unwrap();
        sim.receive().unwrap();
        assert!(read_layer(&mut sim, 0).is_ok());
    }

    #[test]
    fn a_repeated_packet_is_caught_and_read_again() {
        let mut sim = SimTransport::new();
        sim.layers[0] = std::array::from_fn(|i| i as u8);
        sim.fault = Some(Fault::RepeatPacket);
        assert_eq!(read_layer(&mut sim, 0).unwrap().0, sim.layers[0]);
    }

    /// Layer 1 as it would be sent, with one key changed.
    fn changed() -> [u8; 192] {
        Layer([0; 192]).with_key(1, 13, 0xB9).0
    }

    #[test]
    fn writes_in_the_analysed_order() {
        let mut sim = SimTransport::new();
        write_layer(&mut sim, 1, &changed()).unwrap();
        assert_eq!(sim.layers[1], changed());
        assert_eq!(sim.layers[0], [0; 192]);
        let ops: Vec<u8> = [0, 1, 5, 6, 7, 8].map(|i| sim.sent[i][1]).to_vec();
        assert_eq!(ops, [0x18, 0x11, 0x02, 0xF0, 0x10, 0x02]);
        assert_eq!(sim.sent[2..5].concat(), changed());
        assert_eq!(sim.sent.len(), 9);
    }

    #[test]
    fn a_refused_start_is_retried_before_anything_changes() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(2));
        assert_eq!(write_layer(&mut sim, 1, &changed()), Ok(()));
    }

    #[test]
    fn rejected_request_changes_nothing() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(3));
        assert_eq!(
            write_layer(&mut sim, 1, &changed()),
            Err(WriteError::NotStarted(LinkError::Rejected))
        );
        assert_eq!(sim.layers, [[0; 192]; 4]);
    }

    #[test]
    fn interrupted_write_can_be_restored() {
        let mut sim = SimTransport::new();
        let original = Layer([0; 192]).with_key(1, 20, 0x05).0;
        sim.layers[1] = original;
        sim.fault = Some(Fault::DisconnectAfter(3));
        assert_eq!(
            write_layer(&mut sim, 1, &changed()),
            Err(WriteError::Incomplete(LinkError::Disconnected))
        );
        assert_ne!(sim.layers[1], original);
        sim.fault = None;
        write_layer(&mut sim, 1, &original).unwrap();
        assert_eq!(sim.layers[1], original);
    }

    #[test]
    fn restoring_an_unprogrammed_layer_works() {
        let mut sim = SimTransport::new();
        sim.layers[1] = changed();
        write_layer(&mut sim, 1, &[0; 192]).unwrap();
        assert!(!read_layer(&mut sim, 1).unwrap().is_programmed());
    }

    fn write_requests(sim: &SimTransport) -> usize {
        sim.sent.iter().filter(|p| p[..2] == [0x04, 0x11]).count()
    }

    #[test]
    fn a_failed_start_rests_before_returning() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::LoseWriteReply);
        assert_eq!(
            write_layer(&mut sim, 1, &changed()),
            Err(WriteError::NotStarted(LinkError::Rejected))
        );
        // Without the rest, this request would be stored as key data.
        assert_eq!(read_layer(&mut sim, 1).unwrap().0, [0; 192]);
    }

    #[test]
    fn a_damaged_layer_is_written_once_more() {
        let mut sim = SimTransport::new();
        sim.corrupt_writes = 1;
        assert_eq!(write_layer(&mut sim, 1, &changed()), Ok(()));
        assert_eq!((sim.layers[1], write_requests(&sim)), (changed(), 2));
    }

    #[test]
    fn a_layer_damaged_twice_is_reported() {
        let mut sim = SimTransport::new();
        sim.corrupt_writes = 9;
        assert_eq!(write_layer(&mut sim, 1, &changed()), Err(WriteError::Mismatch));
        assert_eq!(write_requests(&sim), 2);
    }

    #[test]
    fn unplugging_is_not_repeated() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::DisconnectAfter(3));
        assert_eq!(
            write_layer(&mut sim, 1, &changed()),
            Err(WriteError::Incomplete(LinkError::Disconnected))
        );
        assert_eq!(write_requests(&sim), 1);
    }

    const LIGHTS: [u8; 64] = [4; 64];

    fn ops(sim: &SimTransport) -> Vec<u8> {
        sim.sent.iter().filter(|p| p[0] == 4 && p[1] != 4).map(|p| p[1]).collect()
    }

    #[test]
    fn lighting_is_written_in_the_analysed_order() {
        let mut sim = SimTransport::new();
        write_section(&mut sim, Section::Lighting, &LIGHTS).unwrap();
        assert_eq!(sim.lighting, LIGHTS);
        assert_eq!((ops(&sim), sim.sent.len(), sim.sent[2]), (vec![0x18, 0x13, 0x02, 0xF0, 0x12, 0x02], 7, LIGHTS));
    }

    #[test]
    fn settings_are_written_without_finish() {
        let mut sim = SimTransport::new();
        write_section(&mut sim, Section::Settings, &LIGHTS).unwrap();
        assert_eq!(sim.settings, LIGHTS);
        assert_eq!((ops(&sim), sim.sent.len()), (vec![0x18, 0x17, 0x02, 0x16, 0x02], 6));
    }

    #[test]
    fn a_lost_reply_after_the_erase_is_not_unchanged() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::LoseWriteReply);
        assert_eq!(
            write_section(&mut sim, Section::Lighting, &LIGHTS),
            Err(WriteError::Incomplete(LinkError::Rejected))
        );
        assert_eq!(sim.lighting, [0xFF; 64]);
    }

    #[test]
    fn a_section_whose_start_is_refused_is_unchanged() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(3));
        assert_eq!(
            write_section(&mut sim, Section::Lighting, &LIGHTS),
            Err(WriteError::NotStarted(LinkError::Rejected))
        );
    }

    #[test]
    fn a_damaged_section_is_written_once_more() {
        let mut sim = SimTransport::new();
        sim.corrupt_writes = 1;
        assert_eq!(write_section(&mut sim, Section::Lighting, &LIGHTS), Ok(()));
        assert_eq!(ops(&sim).iter().filter(|o| **o == 0x13).count(), 2);
    }

    #[test]
    fn unplugging_after_the_erase_is_incomplete() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::DisconnectAfter(2));
        assert_eq!(
            write_section(&mut sim, Section::Settings, &LIGHTS),
            Err(WriteError::Incomplete(LinkError::Disconnected))
        );
    }

    #[test]
    fn the_clock_is_set_with_the_time_of_the_last_try() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(1));
        let asked = std::cell::Cell::new(0);
        set_clock(&mut sim, &|| {
            asked.set(asked.get() + 1);
            protocol::clock(2026, 12, 30, 14, 5, asked.get(), 3)
        }, &|| false)
        .unwrap();
        assert_eq!(sim.clock, Some(protocol::clock(2026, 12, 30, 14, 5, 1, 3)));
        assert_eq!(ops(&sim), [0x18, 0x18, 0x28, 0x02]);
        assert!(sim.waited_ms > 2000);
    }

    #[test]
    fn a_keyboard_that_is_still_busy_is_waited_for() {
        let now = || protocol::clock(2026, 12, 30, 14, 5, 9, 3);
        let mut sim = SimTransport::new();
        sim.busy = 20;
        assert_eq!(set_clock(&mut sim, &now, &|| false), Ok(()));
        assert_eq!(ops(&sim), [0x18, 0x28, 0x02]);
        assert!(sim.waited_ms < 1000);
    }

    #[test]
    fn a_keyboard_that_stays_busy_is_not_waited_for_without_end() {
        let now = || protocol::clock(2026, 12, 30, 14, 5, 9, 3);
        let mut sim = SimTransport::new();
        sim.busy = 100_000;
        assert_eq!(set_clock(&mut sim, &now, &|| false), Err(LinkError::Rejected));
        assert!(sim.waited_ms < 12_000);
    }

    fn picture() -> Picture {
        let frames = (0..2 * FRAME).map(|i| (i / 1000) as u8).collect();
        Picture { slot: 1, delays: vec![20, 30], frames }
    }

    /// The commands before the data: one transfer selects the slot, the next is the picture.
    const START: &[u8] = &[0x18, 0x28, 0x02, 0x18, 0x72];

    #[test]
    fn each_picture_goes_to_its_own_slot() {
        let mut sim = SimTransport::new();
        for slot in [3, 0, 2, 1] {
            let p = Picture { slot, delays: vec![20], frames: vec![slot + 1; FRAME] };
            upload(&mut sim, &p, &|| false, &mut |_, _| {}).unwrap();
            assert_eq!(sim.shown, Some(slot));
        }
        for (slot, data) in (1..).zip(&sim.pictures) {
            assert_eq!((data.len(), data[256]), (16 * CHUNK, slot));
        }
    }

    #[test]
    fn no_picture_is_sent_if_the_slot_was_not_selected() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::DisconnectAfter(3));
        assert!(matches!(upload(&mut sim, &picture(), &|| false, &mut |_, _| {}), Err(UploadError::NotStarted(_))));
        assert!(!ops(&sim).contains(&0x72));
    }

    #[test]
    fn a_picture_arrives_whole_and_is_shown() {
        let mut sim = SimTransport::new();
        let mut seen = Vec::new();
        upload(&mut sim, &picture(), &|| false, &mut |done, total| seen.push((done, total))).unwrap();
        assert_eq!(sim.pictures[1], picture().chunks().concat());
        assert_eq!((sim.pictures[0].len(), sim.shown), (0, Some(1)));
        assert_eq!(ops(&sim), [START, &[0x02]].concat());
        assert_eq!(sim.clock, None);
        assert_eq!((seen[0], seen.len(), seen[32]), ((0, 32), 33, (32, 32)));
    }

    #[test]
    fn a_lost_answer_starts_again_from_the_first_chunk() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::LoseChunkReply(3));
        assert_eq!(upload(&mut sim, &picture(), &|| false, &mut |_, _| {}), Ok(()));
        assert_eq!(ops(&sim), [START, START, &[0x02]].concat());
        assert_eq!(sim.pictures[1], picture().chunks().concat());
        assert!(sim.waited_ms >= 2200);
    }

    #[test]
    fn stopping_or_unplugging_partway_is_incomplete() {
        let mut sim = SimTransport::new();
        let asked = std::cell::Cell::new(0);
        let stop = || {
            asked.set(asked.get() + 1);
            asked.get() > 5
        };
        assert_eq!(upload(&mut sim, &picture(), &stop, &mut |_, _| {}), Err(UploadError::Stopped));
        assert_eq!(ops(&sim), START);
        // The keyboard had time to give up, so the next command is not disturbed.
        assert!(read_layer(&mut sim, 0).is_ok());

        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::DisconnectAfter(9));
        let result = upload(&mut sim, &picture(), &|| false, &mut |_, _| {});
        assert_eq!(result, Err(UploadError::Incomplete(LinkError::Disconnected)));
        assert_eq!(ops(&sim), START);
    }

    #[test]
    fn stopping_before_the_first_chunk_changes_nothing() {
        for (asks, sent) in [(0, vec![]), (1, START.to_vec())] {
            let mut sim = SimTransport::new();
            let asked = std::cell::Cell::new(0);
            let stop = || asked.replace(asked.get() + 1) >= asks;
            assert_eq!(upload(&mut sim, &picture(), &stop, &mut |_, _| {}), Err(UploadError::Cancelled));
            assert_eq!(ops(&sim), sent);
        }
    }

    #[test]
    fn nothing_is_sent_again_once_stopped() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::LoseChunkReply(3));
        let asked = std::cell::Cell::new(0);
        // Once before the try and once before each chunk.
        let stop = || asked.replace(asked.get() + 1) >= 4;
        assert_eq!(upload(&mut sim, &picture(), &stop, &mut |_, _| {}), Err(UploadError::Stopped));
        assert_eq!(ops(&sim), START);
    }

    #[test]
    fn a_refused_request_changes_nothing() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(99));
        let result = upload(&mut sim, &picture(), &|| false, &mut |_, _| {});
        assert_eq!(result, Err(UploadError::NotStarted(LinkError::Rejected)));
        assert!(sim.pictures[1].is_empty());
    }

    #[test]
    fn a_picture_that_all_arrived_is_not_sent_again_for_a_refused_commit() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::RefuseCommit);
        assert_eq!(upload(&mut sim, &picture(), &|| false, &mut |_, _| {}), Ok(()));
        assert_eq!(ops(&sim), [START, &[0x02]].concat());
    }

    #[test]
    fn matching_reads_with_a_bad_sum_pass_only_for_macros() {
        let mut sim = SimTransport::new();
        sim.sum_offset = 1;
        assert!(read_section(&mut sim, Section::Macros).is_ok());
        assert_eq!(read_layer(&mut sim, 0).unwrap_err(), LinkError::Corrupt);
    }

    #[test]
    fn macros_come_back_whole_and_in_order() {
        let mut sim = SimTransport::new();
        sim.macros = std::array::from_fn(|i| (i / 64) as u8);
        assert_eq!(read_section(&mut sim, Section::Macros).unwrap(), sim.macros);
    }
}
