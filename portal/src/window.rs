//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! The sixty seconds an access point stays up, and what re-arms them.
//!
//! **Pure timing, deliberately.** Nothing here touches a radio: what "raise" and
//! "drop" mean differs between a panel that moves band to 5 GHz and a relay
//! that does not, and pushing those differences in here would produce a
//! parameter for each of them. The device does the radio work and asks this
//! whether the window has run out.
//!
//! What *is* here is the arithmetic that was got wrong twice, which is exactly
//! the thing worth having in one place:
//!
//! * a deadline compared by **elapsed against a window**, not by `<`, so it
//!   survives the 49.7-day wrap of a millisecond counter on a mains-fed device;
//! * a window that **re-arms while a station is associated**, so a page cannot
//!   die under somebody reading it.

use core::sync::atomic::{AtomicU32, Ordering};

use esp_idf_hal::sys;

/// How long the panel waits to be *found*. Not how long it may be used.
pub const DEFAULT_SECONDS: u32 = 60;

/// When the window closes, in milliseconds since boot. Zero means it is down.
static UNTIL_MS: AtomicU32 = AtomicU32::new(0);
static SECONDS: AtomicU32 = AtomicU32::new(DEFAULT_SECONDS);

/// Milliseconds since boot, truncated to 32 bits.
///
/// **The truncation is fine; comparing across it was not.** This wraps after
/// 49.7 days and a mains-fed panel reaches that. A wider type is not the fix --
/// this is a 32-bit RISC-V part with no `AtomicU64` -- so what matters is that
/// every reader compares elapsed against a window, which is correct across a
/// wrap for any interval under ~24 days.
pub fn now_ms() -> u32 {
    (unsafe { sys::esp_timer_get_time() } / 1000) as u32
}

/// How many stations are associated right now.
///
/// **This is what keeps the window open.** A beacon that expires while somebody
/// is using it is worse than one that never came up: the page dies mid-use and
/// the person cannot tell whether they did something wrong.
pub fn stations() -> u32 {
    // SAFETY: a zeroed IDF struct filled by a plain call.
    unsafe {
        let mut list: sys::wifi_sta_list_t = core::mem::zeroed();
        match sys::esp_wifi_ap_get_sta_list(&mut list) {
            sys::ESP_OK => list.num as u32,
            _ => 0,
        }
    }
}

/// Start the window.
pub fn arm() {
    let seconds = SECONDS.load(Ordering::Relaxed);
    UNTIL_MS.store(now_ms().wrapping_add(seconds * 1000), Ordering::Relaxed);
}

/// End it now.
pub fn disarm() {
    UNTIL_MS.store(0, Ordering::Relaxed);
}

/// Whether the access point is up.
///
/// The armed deadline *is* the state, so there is no second flag to disagree
/// with it.
pub fn up() -> bool {
    UNTIL_MS.load(Ordering::Relaxed) != 0
}

/// Seconds left, for a page or a screen to show.
///
/// **Zero means down, not "about to expire".** A window with a station on it
/// re-arms, so a page being read sits at the full window rather than counting
/// towards a close that will not happen.
pub fn seconds_left() -> u32 {
    let until = UNTIL_MS.load(Ordering::Relaxed);
    if until == 0 {
        return 0;
    }
    let remaining = until.wrapping_sub(now_ms()) as i32;
    match remaining > 0 {
        true => remaining as u32 / 1000,
        false => 0,
    }
}

/// How long the window runs. Settable so a device can offer it as a setting.
pub fn set_seconds(seconds: u32) {
    SECONDS.store(seconds.max(1), Ordering::Relaxed);
}

pub fn seconds() -> u32 {
    SECONDS.load(Ordering::Relaxed)
}

/// Whether the window has run out and the device should take the beacon down.
///
/// **Call this on every loop pass.** Cheap enough at 10 Hz: one atomic load and,
/// on all but one pass, a comparison that fails. Returns `true` exactly once per
/// window -- it disarms itself -- so the caller's drop path cannot run twice.
pub fn expired() -> bool {
    let until = UNTIL_MS.load(Ordering::Relaxed);
    // **Wrapping subtraction, not `<`.** A deadline set just before the wrap
    // reads as permanently in the future under a plain comparison, and the
    // access point then stays up for the rest of the device's uptime -- which
    // is the one thing a time-boxed window exists to prevent.
    //
    // Zero still means disarmed. A deadline landing exactly on zero is one
    // millisecond in every 49.7 days and costs one window staying up.
    if until == 0 || (now_ms().wrapping_sub(until) as i32) < 0 {
        return false;
    }

    // **A window somebody is using does not close.** Re-armed for a full window
    // rather than a shorter one, so a client that drops and rejoins is not
    // racing a countdown that has nearly run out.
    if stations() > 0 {
        arm();
        return false;
    }

    disarm();
    true
}
