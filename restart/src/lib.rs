//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Why this board last restarted, and the watchdog that restarts it when its
//! main loop stops coming round.
//!
//! **Two halves of one story.** The watchdog ([`Watch`]) turns a main loop
//! stuck somewhere into a restart, and the reset reason ([`reset_reason_raw`]
//! and its names) is how the board says afterwards that it was restarted
//! rather than switched on. A watchdog that fires and a board that then reports
//! nothing about it would look, from the panel, exactly like a board that never
//! went wrong.
//!
//! ## Why it exists
//!
//! Relay double went silent for 43 hours on 2026-10-07 and came back only when
//! it was reset by hand. The cause was not settled -- by its timing, its main
//! loop stuck inside a WiFi or ESP-NOW driver call, the only waits on that task
//! with no bound of their own; by its battery, possibly the hardware -- but
//! either way nothing was watching the loop: the IDF's task watchdog was running, but
//! it watched only the idle task, which carries on happily while one other task
//! is blocked, and it was set to print rather than restart.
//!
//! ## Shared, though one device uses it today
//!
//! The reset-reason table is the large sensor's (`src/ls/src/power.rs`), moved
//! here so there is one copy. **The large sensor keeps its own until its next
//! release**: changing a crate it is built from would mark its deployed image
//! stale in `release/flash.sh`, and a sealed sensor is not reflashed for a move.

// `mod` declares a module whose source is the file of that name beside this
// one; `pub use` then re-exports what callers need at the crate root, so they
// write `restart::Watch` rather than `restart::watch::Watch`.
mod reason;
mod watch;

pub use reason::{
    is_failure, is_supply_failure, reset_reason_name, reset_reason_name_of, reset_reason_raw, UNNAMED_REASON,
};
pub use watch::Watch;
