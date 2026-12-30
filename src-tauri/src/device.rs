//! Transactions with the keyboard.

use crate::keymap::Layer;
use crate::protocol::{self, Payload, Section};
use crate::transport::{LinkError, Transport};

/// Milliseconds between packets, as QK Config does it.
const GAP: u64 = 10;
/// Milliseconds before and after the commit that ends a read.
const SETTLE: u64 = 36;

/// Sends a command and waits for the keyboard to accept it, retrying once.
fn command(t: &mut dyn Transport, p: &Payload) -> Result<(), LinkError> {
    let mut last = LinkError::Rejected;
    for _ in 0..2 {
        t.pause(GAP);
        t.send(p)?;
        t.pause(GAP);
        match t.receive() {
            Ok(reply) if protocol::is_ack(&reply) => return Ok(()),
            Ok(_) => last = LinkError::Rejected,
            Err(LinkError::Timeout) => last = LinkError::Timeout,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

pub fn read_section(t: &mut dyn Transport, s: Section) -> Result<Vec<u8>, LinkError> {
    command(t, &protocol::read_request(s))?;
    let mut data = Vec::with_capacity(s.packets() as usize * 64);
    for _ in 0..s.packets() {
        t.pause(GAP);
        data.extend(t.receive()?);
    }
    t.pause(SETTLE);
    command(t, &protocol::commit())?;
    t.pause(SETTLE);
    Ok(data)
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
    fn one_rejection_is_retried_and_two_fail() {
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::Reject(1));
        assert!(read_layer(&mut sim, 0).is_ok());
        sim.fault = Some(Fault::Reject(2));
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
    fn macros_come_back_whole_and_in_order() {
        let mut sim = SimTransport::new();
        sim.macros = std::array::from_fn(|i| (i / 64) as u8);
        assert_eq!(read_section(&mut sim, Section::Macros).unwrap(), sim.macros);
    }
}
