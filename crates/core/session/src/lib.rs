//! Session bounded context (application layer).
//!
//! Coordinates a round: players, player slots and the round lifecycle. It feeds
//! live poses and the playback time into scoring and emits events for the UI.
//! See `docs/domain.md`.
//!
//! This crate is pure. Cameras, pose estimators and the UI are reached through
//! ports implemented in `crates/adapters` and the desktop app.
