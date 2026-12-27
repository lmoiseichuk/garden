//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! **Getting a USB console going again that lost its interrupt.**
//!
//! The chip's USB-Serial/JTAG hands text to the computer in packets of up to 64 bytes. ESP-IDF's
//! driver fills one, marks it ready, and waits for the interrupt that says the computer took it.
//! When a cable goes in, the first thing the computer does is to reset the bus. A packet that was
//! ready at that moment is thrown away by the hardware -- which raises no interrupt for it, and
//! goes on calling its buffer full. The driver then waits for ever. The device runs, it even
//! carries out what is typed at it, and it never says another word until it is restarted: exactly
//! what a dead device looks like from outside.
//!
//! It takes nothing unusual. A board that gets its power from the same cable prints its first
//! lines before the computer has looked at it, so a packet is always ready when the reset comes:
//! seen on an ESP32-C6 at two plug-ins out of two. A device with a cell, whose text waits for a
//! cable that comes later, is the same case.
//!
//! **How it shows**, read from that board's registers through its debugger:
//!
//! | | the driver waits (`INT_ENA`) | the packet was taken (`INT_RAW`) | the endpoint (`IN_EP1_ST`) |
//! |---|---|---|---|
//! | everything is sent | no | yes | 1, empty |
//! | nobody reads the port | yes | no | 2, a packet is ready |
//! | **stalled** | yes | no | 1, empty |
//!
//! So it can be told from a port that nobody has open, which must be left alone. **The cure** is to
//! say once more that a packet is ready: the computer takes an empty one, the interrupt comes, and
//! the text that queued up meanwhile follows. What was in the packet that got lost stays lost.
//!
//! The registers' places are the same on every chip with this port that ESP-IDF 5.5 knows; only
//! the C6 was watched doing it.
//!
//! The judgement is plain arithmetic, checked on the host (tests/host/stall.rs). The registers are
//! touched only where the console is on this port (`build.rs`).

use std::time::{Duration, Instant};

/// "The computer took the packet", in both interrupt registers.
const TAKEN: u32 = 1 << 3;
/// The endpoint's state, in the lowest bits of its register.
const STATE: u32 = 0b11;
const EMPTY: u32 = 1;

/// A stall lasts for ever, so there is time to be sure. The registers belong to two clocks, and for
/// a moment around every packet they may not agree with each other.
const SURE_AFTER: Duration = Duration::from_millis(20);

/// Whether the driver waits for the computer to take a packet that is not there, from the registers
/// `INT_ENA`, `INT_RAW` and `IN_EP1_ST`.
pub fn is_stalled(enabled: u32, raised: u32, endpoint: u32) -> bool {
    let waits = enabled & TAKEN != 0;
    let taken = raised & TAKEN != 0;
    waits && !taken && endpoint & STATE == EMPTY
}

/// Since when it looks like a stall.
#[derive(Default)]
pub struct Stall {
    since: Option<Instant>,
}

impl Stall {
    /// Take in what the registers say now. `true` when it is time to act; if that does not help,
    /// it says so again after as long a while.
    pub fn is_sure(&mut self, stalled: bool, now: Instant) -> bool {
        // Guard clause: the usual case.
        if !stalled {
            self.since = None;
            return false;
        }
        match self.since {
            None => {
                self.since = Some(now);
                false
            }
            // `duration_since` is zero, not negative, should `now` be the earlier one.
            Some(since) if now.duration_since(since) < SURE_AFTER => false,
            Some(_) => {
                self.since = None;
                true
            }
        }
    }

    /// Look at the port, and get it going if it is stalled. Three registers are read, so this can
    /// be called at every turn of a main loop.
    #[cfg(esp_idf_esp_console_usb_serial_jtag)]
    pub fn look(&mut self) {
        use esp_idf_hal::sys::DR_REG_USB_SERIAL_JTAG_BASE as BASE;
        const EP1_CONF: *mut u32 = (BASE + 0x04) as *mut u32;
        const INT_RAW: *const u32 = (BASE + 0x08) as *const u32;
        const INT_ENA: *const u32 = (BASE + 0x10) as *const u32;
        const IN_EP1_ST: *const u32 = (BASE + 0x2C) as *const u32;
        /// `WR_DONE`: a packet is ready. The register's other bits can only be read, so writing
        /// this one alone disturbs nothing.
        const READY: u32 = 1;

        // SAFETY: registers of a peripheral that is switched on, or no driver would be waiting.
        // `read_volatile` and `write_volatile` keep the compiler from leaving out or moving an
        // access whose value it thinks it knows.
        unsafe {
            let stalled = is_stalled(INT_ENA.read_volatile(), INT_RAW.read_volatile(), IN_EP1_ST.read_volatile());
            if self.is_sure(stalled, Instant::now()) {
                EP1_CONF.write_volatile(READY);
            }
        }
    }
}
