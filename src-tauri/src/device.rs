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

/// One read, and whether its checksum fits.
fn read_once(t: &mut dyn Transport, s: Section) -> Result<(Vec<u8>, bool), LinkError> {
    command(t, &protocol::read_request(s))?;
    let mut data = Vec::with_capacity(s.packets() as usize * 64);
    for _ in 0..s.packets() {
        t.pause(GAP);
        data.extend(t.receive()?);
    }
    t.pause(SETTLE);
    let reply = command(t, &protocol::commit())?;
    t.pause(SETTLE);
    // The keyboard also sums the 64 bytes after the section: blank (00) or erased (FF).
    let sum: u32 = data.iter().map(|b| u32::from(*b)).sum();
    let extra = protocol::checksum(&reply).wrapping_sub(sum);
    Ok((data, extra == 0 || extra == 64 * 0xFF))
}

pub fn read_section(t: &mut dyn Transport, s: Section) -> Result<Vec<u8>, LinkError> {
    let mut previous = None;
    let mut last = LinkError::Rejected;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            t.pause(RECOVERY);
        }
        match read_once(t, s) {
            // Two identical reads also count, in case other data follows the section.
            Ok((data, fits)) if fits || previous.as_ref() == Some(&data) => return Ok(data),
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
    fn rejection_is_retried_twice_then_fails() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(2));
        assert!(read_layer(&mut sim, 0).is_ok());
        sim.fault = Some(Fault::Reject(3));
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

    #[test]
    fn macros_come_back_whole_and_in_order() {
        let mut sim = SimTransport::new();
        sim.macros = std::array::from_fn(|i| (i / 64) as u8);
        assert_eq!(read_section(&mut sim, Section::Macros).unwrap(), sim.macros);
    }
}
