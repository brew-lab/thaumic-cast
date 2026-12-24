//! This computer's sound on Linux, through the PulseAudio protocol. PipeWire
//! answers it too, through `pipewire-pulse`.

mod capture;
mod link;
#[cfg(test)]
pub(crate) mod live;
mod mix;
mod server;

pub(crate) use capture::{App, PulseSource};
pub(crate) use link::System;
pub(crate) use server::{failed, Answer, Event, Server};
