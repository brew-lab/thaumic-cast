//! The running apps whose sound can be captured.

mod rules;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub(crate) use windows::RunningApps;
