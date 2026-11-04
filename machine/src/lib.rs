//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Who this board says it is.
//!
//! **The same four bytes, derived three times.** The large sensor, the gate and
//! the relay each grew their own `machine_id`, and all three folded the
//! factory MAC the same way — which is the good outcome, and not one anybody
//! checked. Three copies of an identity function agree until the day one of them
//! is changed, and the failure then is a device that reports under a new name
//! and looks like a device nobody has ever met.
//!
//! ## This is the ESP32 derivation, and only that
//!
//! Written for the ESP32-C3, and the same on the wingman's classic ESP32:
//! `esp_read_mac(ESP_MAC_WIFI_STA)` hands back the efuse's base MAC unchanged
//! on every chip of the family -- one `case` in ESP-IDF's
//! `components/esp_hw_support/mac_addr.c`, with no chip condition around it
//! (v5.5, lines 363-364) -- and that is the address the WiFi driver gives the
//! station, so it is the one ESP-NOW sends from.
//!
//! The small sensor is a CH32V003 with no MAC at all, so it cannot use this and
//! should not try: it folds the 96-bit die signature WCH programs into every
//! part, which is the only durable fact about that chip. See `ss/src/identity.rs`
//! for why it exclusive-ors rather than truncates. Two silicon families, two
//! derivations, one wire format that carries either.

/// This board's identity: the low four bytes of the factory station MAC.
///
/// **`esp_read_mac` rather than `esp_wifi_get_mac`**, because this is wanted on
/// every wake while the radio is up for only a few hundred milliseconds of one —
/// the efuse is readable whether or not WiFi has ever started. That matters most
/// on the device with the tightest power budget, which is the one that would
/// otherwise have to bring the radio up to learn its own name.
///
/// Big-endian over the last four octets, so the printed id reads in the same
/// order as the printed MAC and the two can be matched by eye.
pub fn id() -> u32 {
    let mac = station_mac();
    u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]])
}

/// The factory station MAC, all six bytes.
pub fn station_mac() -> [u8; 6] {
    let mut mac = [0u8; 6];
    // SAFETY: a plain IDF call writing exactly six bytes into a six-byte buffer.
    unsafe {
        esp_idf_hal::sys::esp_read_mac(
            mac.as_mut_ptr(),
            esp_idf_hal::sys::esp_mac_type_t_ESP_MAC_WIFI_STA,
        );
    }
    mac
}

/// A MAC as people write it: `AA:BB:CC:DD:EE:FF`.
///
/// Upper case and colon-separated, because that is how the boards are labelled
/// and how `ID_SERIAL_SHORT` renders them — an address that has to be compared
/// against a sticker should not need transcribing first.
pub fn show_mac(mac: &[u8; 6]) -> String {
    let mut text = String::with_capacity(17);
    for (at, byte) in mac.iter().enumerate() {
        if at > 0 {
            text.push(':');
        }
        // `write!` into a String cannot fail, but returns a Result; pushing the
        // two hex digits directly avoids both the import and the unwrap.
        text.push(hex_digit(byte >> 4));
        text.push(hex_digit(byte & 0x0F));
    }
    text
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + nibble - 10) as char,
    }
}

/// Microseconds since boot.
///
/// **Six firmwares had written this same line**, in four spellings: `uptime_us`
/// three times, `now_us_i64` once, and a millisecond variant twice. It is one
/// IDF call, and the only reason it kept being rewritten is that there was
/// nowhere obvious to put it.
///
/// **Not in `clock`, which is where it looks like it belongs.** That crate is
/// `no_std` with no dependencies at all, which is what lets its calendar
/// arithmetic be tested on a workstation. An `esp_timer` call would drag
/// ESP-IDF into it and take the host tests with it. This crate already answers
/// "what is this board", already links ESP-IDF, and is only used by devices.
///
/// Signed, because callers difference it to measure deadlines and a negative
/// interval is a real answer rather than a wrap.
pub fn uptime_us() -> i64 {
    // SAFETY: a plain IDF call returning a counter, valid from early boot.
    unsafe { esp_idf_hal::sys::esp_timer_get_time() }
}

/// Milliseconds since boot, for the callers that compare against `u32` windows.
///
/// **Wraps after 49 days, and that is not an event**: every caller differences
/// two of these with wrapping arithmetic. Saturating at zero rather than
/// casting a negative, which cannot happen but would be a very confusing
/// several-week interval if it did.
pub fn uptime_ms() -> u32 {
    (uptime_us() / 1000).max(0) as u32
}

/// Set the system clock, so anything that stamps a time gets the right one.
///
/// **The devices here keep their own epoch and never told the C library about
/// it.** Each has a `clock` of its own — the panel's is hand-set and kept in
/// NVS, a sensor's is learned from the panel's reply — but `settimeofday` was
/// never called, so the IDF's own clock stayed at 1970 and free-ran from boot.
///
/// That made every system timestamp wrong, quietly:
///
/// * **SPIFFS stores mtimes** (`CONFIG_SPIFFS_USE_MTIME` is on by default) and
///   stamped every file in 1970, so a file's age said nothing about when it was
///   written. That is a real loss: the panel's own store could not be sorted or
///   aged by anything but the timestamps written inside each row.
/// * Anything using `std::time::SystemTime` — including code this project has
///   not written yet — would have been wrong in the same way.
///
/// Call it wherever a device learns or is told the time. Cheap, idempotent, and
/// harmless to call again with the same value.
///
/// **Seconds since the Unix epoch**, which is what every clock here already
/// holds. Zero is refused: a device with no clock must leave the system one
/// alone rather than assert 1970 as a fact.
pub fn set_system_time(seconds: u32) -> bool {
    if seconds == 0 {
        return false;
    }
    let when = esp_idf_hal::sys::timeval {
        tv_sec: seconds as esp_idf_hal::sys::time_t,
        tv_usec: 0,
    };
    // SAFETY: a plain libc call with a local struct and no timezone.
    let set = unsafe { esp_idf_hal::sys::settimeofday(&when, core::ptr::null()) };
    set == 0
}
