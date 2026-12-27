//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Host checks for the judgement whether a USB console has lost its interrupt.
//!
//! **Tests the real module** -- `src/stall.rs`, whose arithmetic depends on nothing, so `#[path]`
//! points at the actual source rather than a copy of it. The part that touches the registers is
//! left out by its `cfg`.
//!
//! The register values are those of an ESP32-C6, read through its debugger in each state.

#[path = "../../src/stall.rs"]
mod stall;

use stall::{is_stalled, Stall};
use std::time::{Duration, Instant};

fn main() {
    // `INT_ENA`, `INT_RAW`, `IN_EP1_ST`.
    assert!(is_stalled(0x0c, 0xb303, 0x1), "plugged in with a packet ready");
    assert!(!is_stalled(0x04, 0xb30b, 0x1), "everything is sent, the driver waits for nothing");
    assert!(!is_stalled(0x0c, 0xb303, 0x2), "nobody reads: the packet is there and must stay");
    assert!(!is_stalled(0x0c, 0xb30b, 0x1), "the interrupt is about to be served");
    // A packet being filled: 5 bytes written, the state still empty, the interrupt raised.
    assert!(!is_stalled(0x0c, 0xb30b, 0x1 | 5 << 2));
    println!("  ok   the states of the port");

    let start = Instant::now();
    let after = |milliseconds: u64| start + Duration::from_millis(milliseconds);

    let mut stall = Stall::default();
    assert!(!stall.is_sure(true, after(0)), "it may pass");
    assert!(!stall.is_sure(true, after(19)));
    assert!(stall.is_sure(true, after(20)));
    println!("  ok   sure only after a while");

    // It did not help: the next attempt waits as long as the first.
    assert!(!stall.is_sure(true, after(21)));
    assert!(!stall.is_sure(true, after(40)));
    assert!(stall.is_sure(true, after(41)));
    println!("  ok   tried again after as long");

    let mut stall = Stall::default();
    assert!(!stall.is_sure(true, after(0)));
    assert!(!stall.is_sure(false, after(10)), "it passed");
    assert!(!stall.is_sure(true, after(30)), "another one, and it may pass too");
    assert!(stall.is_sure(true, after(50)));
    println!("  ok   a moment's disagreement is forgotten");

    // A main loop that was busy for seconds looks twice in a row afterwards.
    let mut stall = Stall::default();
    assert!(!stall.is_sure(true, after(0)));
    assert!(stall.is_sure(true, after(4_000)));
    println!("  ok   a slow main loop");
    println!("all passed");
}
