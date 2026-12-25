//! Session bounded context (application layer).
//!
//! Coordinates a round: players, player slots and the round lifecycle. It feeds
//! live poses and the playback time into scoring and emits events for the UI.
//! See `docs/domain.md`.
//!
//! This crate is pure. Cameras, pose estimators and the UI are reached through
//! ports implemented in `crates/adapters` and the desktop app.

mod best_moment;
mod bib;
mod camera;
mod live_poses;
mod monotonic;
mod part;
mod playback_clock;
mod player;
mod player_bibs;
mod player_slot;
mod player_zones;
mod round;
mod round_event;
mod round_settings;
mod torso_colour;

pub use best_moment::{BestMoment, BestMoments};
pub use bib::{BibColour, BibColours, BibError, BibPalette, BibReading, Hue, HueTolerance};
pub use camera::{Camera, CameraError};
pub use live_poses::LivePoses;
pub use monotonic::{MonotonicClock, MonotonicInstant};
pub use part::{Part, PlayerParts};
pub use playback_clock::PlaybackClock;
pub use player::{Player, PlayerCount, PlayerCountError, Scorecards};
pub use player_bibs::PlayerBibs;
pub use player_slot::{PlayerIdentification, PlayerSlot, PlayerSlots};
pub use player_zones::{FrameAspect, PlayerAssignment, PlayerZones, Zone, ZoneError, ZoneMargin};
pub use round::{InvalidTransition, Round, RoundCommand, RoundError, RoundPhase};
pub use round_event::RoundEvent;
pub use round_settings::{CountdownDuration, CountdownDurationError, RoundSettings};
pub use torso_colour::TorsoColour;
