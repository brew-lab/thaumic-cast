//! In-process test doubles and the integration tests built on them.
//!
//! Compiled for tests only. [`fake_sonos`] is a household of fake speakers
//! served over real HTTP; [`fake_desk`] is the computer
//! whose apps are cast; [`harness`] wires the crate's real services to it;
//! [`released_log`] is what a released build would log; the remaining modules
//! are the integration tests.

pub(crate) mod clock;
pub(crate) mod fake_desk;
pub(crate) mod fake_sonos;
pub(crate) mod harness;
pub(crate) mod released_log;

mod app_cast_tests;
mod failure_tests;
mod first_fetch_tests;
mod gena_tests;
mod hand_over_tests;
mod handover_tests;
mod household_regroup_tests;
mod household_tests;
mod joined_room_tests;
mod lan_cast_tests;
mod lan_continuation_tests;
mod leader_loss_tests;
mod listen_tests;
mod low_delay_tests;
mod one_leader_tests;
mod own_move_tests;
mod playback_tests;
mod promotion_tests;
mod queue_tests;
mod real_desktop;
mod real_ext_companion;
mod regroup_tests;
mod route_tests;
mod stale_grouping_tests;
mod start_volume_tests;
mod takeover_tests;
mod volume_tests;
