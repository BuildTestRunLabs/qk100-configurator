//! Transactions with the keyboard.

use crate::keymap::Layer;
use crate::protocol::{self, Payload, Section};
use crate::transport::{LinkError, Transport};

/// Milliseconds between packets, as QK Config does it.
const GAP: u64 = 10;
/// Milliseconds before and after the commit that ends a read.
const SETTLE: u64 = 36;

/// The keyboard drops an unfinished transfer after 2000 ms of silence. Any sooner, a retry fails too.
const RECOVERY: u64 = 2200;
const ATTEMPTS: u32 = 3;

/// Sends one command and returns the keyboard's reply if it was accepted.
fn command(t: &mut dyn Transport, p: &Payload) -> Result<Payload, LinkError> {
    t.pause(GAP);
    t.send(p)?;
    t.pause(GAP);
    let reply = t.receive()?;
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
    /// The layer was erased and may be partly written. Write it again.
    Incomplete(LinkError),
    /// The keyboard holds something other than what was sent.
    Mismatch,
}

/// Replaces one stored layer and reads it back. A damaged layer is written once more.
pub fn write_layer(t: &mut dyn Transport, index: u8, raw: &[u8; 192]) -> Result<(), WriteError> {
    let first = write_once(t, index, raw);
    let result = match first {
        Err(WriteError::Mismatch | WriteError::Incomplete(LinkError::Rejected | LinkError::Corrupt)) => {
            t.pause(RECOVERY);
            // The layer is already damaged, so a second failure is never "unchanged".
            write_once(t, index, raw).map_err(|e| match e {
                WriteError::NotStarted(e) => WriteError::Incomplete(e),
                e => e,
            })
        }
        other => other,
    };
    // The keyboard may still wait for key data. Any command sent now would be stored as keys.
    if let Err(WriteError::NotStarted(e) | WriteError::Incomplete(e)) = &result
        && *e != LinkError::Disconnected
    {
        t.pause(RECOVERY);
    }
    result
}

fn write_once(t: &mut dyn Transport, index: u8, raw: &[u8; 192]) -> Result<(), WriteError> {
    start_write(t, index).map_err(WriteError::NotStarted)?;
    // The first data packet erases the layer.
    send_layer(t, raw).map_err(WriteError::Incomplete)?;
    t.pause(100);
    let stored = read_layer(t, index).map_err(WriteError::Incomplete)?;
    if stored.0 == *raw { Ok(()) } else { Err(WriteError::Mismatch) }
}

/// Nothing is erased yet, so this part can be repeated safely.
fn start_write(t: &mut dyn Transport, index: u8) -> Result<(), LinkError> {
    let mut last = LinkError::Rejected;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            t.pause(RECOVERY);
        }
        match command(t, &protocol::begin())
            .and_then(|_| command(t, &protocol::write_keymap_request(index)))
        {
            Ok(_) => return Ok(()),
            Err(LinkError::Disconnected) => return Err(LinkError::Disconnected),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn send_layer(t: &mut dyn Transport, raw: &[u8; 192]) -> Result<(), LinkError> {
    for packet in raw.as_chunks::<64>().0 {
        t.pause(GAP);
        t.send(packet)?;
    }
    t.pause(SETTLE);
    command(t, &protocol::commit())?;
    t.pause(SETTLE);
    command(t, &protocol::finish())?;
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
