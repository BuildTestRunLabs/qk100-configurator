//! Moving packets to and from a keyboard.

use crate::protocol::Payload;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    Disconnected,
    /// The keyboard refused the command twice.
    Rejected,
    /// The keyboard did not answer.
    Timeout,
}

pub trait Transport: Send {
    fn send(&mut self, p: &Payload) -> Result<(), LinkError>;
    fn receive(&mut self) -> Result<Payload, LinkError>;
    fn pause(&self, ms: u64);
}
