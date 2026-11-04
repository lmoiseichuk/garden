//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//! Reworked from Howard Hinnant's days_from_civil and civil_from_days, "chrono-Compatible
//! Low-Level Date Algorithms" (https://howardhinnant.github.io/date_algorithms.html), which
//! he donated to the public domain.
//!
// `no_std` everywhere except under `cargo test`, where the harness needs std.
#![cfg_attr(not(test), no_std)]

//! Civil dates, and the grammar people type them in.
//!
//! **Shared because two devices had already written it twice.** The panel and
//! the gate both keep a wall clock, both render it, and both accept it being
//! set from a console — and the second copy arrived with a subtly different
//! parser, which is the point at which a habit that works on one device stops
//! working on the other.
//!
//! ## What is here and what is not
//!
//! The parts that are the same everywhere: the calendar arithmetic, the input
//! grammar, the two renderings ([`Timestamp`] and [`ClockFace`]), and the sum
//! that carries a clock forward from the moment it was set ([`Carrier`]).
//!
//! **How a device *stores* time is still its own business** — the panel persists
//! to NVS every minute and cross-checks it against RTC memory because it runs
//! unattended for months, the gate holds it in RAM because its port resets it
//! anyway, and the large sensor keeps it in `.rtc.data` so it survives deep
//! sleep. So is **whose time it will accept**: the gate refuses a peer's while
//! it has one of its own, because somebody may have set it by hand; a field
//! sensor has no console and always takes the panel's. Neither belongs here.
//!
//! [`Carrier`] was the third copy of five lines of arithmetic before it moved.
//! What made it worth sharing is not the five lines but the pairing they encode
//! — an epoch is meaningless without the counter reading it was taken at — which
//! is the part somebody re-deriving it from scratch gets subtly wrong.
//!
//! So this crate is pure: every function is a value in and a value out, with no
//! statics, no hardware and no clock of its own. [`parse`] takes the reference
//! time as an argument rather than reading one, and [`Carrier::now`] takes the
//! microsecond counter the same way, which is what makes both testable at all.

/// The earliest time this project could plausibly be reporting.
///
/// **A reading below this has not been set** — it has merely started counting
/// from zero at boot. Devices need a shared answer to "is that a real date?"
/// because they ask it *about each other*: a gate adopts the time it is pinged
/// with only when its own is unset.
///
/// 2026-08-01, comfortably before the first field survey and comfortably after
/// any epoch a fresh boot invents.
pub const VALID_FROM: u32 = 1_785_542_400;

/// A moment, broken into the fields people read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Civil {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl core::fmt::Display for Civil {
    /// `YYYY-MM-DD HH:MM:SS` — and [`parse`] accepts exactly this back, so what
    /// a console prints can be pasted into it.
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            out,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

/// Seconds since 1970 to a civil date.
///
/// Howard Hinnant's `civil_from_days`: it shifts the era so that March is month
/// one, which makes the leap day the last day of the year and removes every
/// special case from what follows. A dozen lines of integer arithmetic, exact
/// for every date these devices will ever see, and no dependency.
pub fn civil_from(epoch: u32) -> Civil {
    let days = (epoch / 86_400) as i64;
    let rest = epoch % 86_400;

    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 { month_prime + 3 } else { month_prime - 9 };

    Civil {
        year: (if month <= 2 { year + 1 } else { year }) as u32,
        month: month as u32,
        day: day as u32,
        hour: rest / 3600,
        minute: (rest % 3600) / 60,
        second: rest % 60,
    }
}

/// A civil date back to seconds since 1970. The exact inverse of [`civil_from`].
pub fn epoch_from(when: &Civil) -> u32 {
    let year = when.year as i64 - if when.month <= 2 { 1 } else { 0 };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = when.month as i64;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + when.day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    (days * 86_400 + (when.hour * 3600 + when.minute * 60 + when.second) as i64) as u32
}

/// Parse `[[[YYYY]MM]DD]HHMM`, filling in what was left out from `reference`.
///
/// **Truncating from the left, because that is the order things change in.** In
/// a session the minute is always wrong, the day sometimes, and the year never —
/// so the short form is the common one and the rest is there for a device that
/// has been off for a while.
///
/// ```text
///           1435   today at 14:35
///         171435   the 17th
///       08171435   August 17th
///   202608171435   the lot
/// 20260817143500   with seconds, which is what Display prints
/// ```
///
/// **Separators are ignored rather than required**, so `2026-08-17 14:35:00`
/// parses as the fourteen-digit form: whatever a console printed can be pasted
/// straight back in, and so can a date somebody typed with dots or slashes.
///
/// `reference` supplies the fields the text omits, and is a parameter rather
/// than a clock so this stays pure — a test can pin "today" instead of passing
/// in August and failing in September. A caller whose own clock is unset should
/// pass [`VALID_FROM`], and say so, because the date is then a guess.
/// The earliest year this clock can hold, and the latest.
///
/// `u32` seconds since 1970 run out on 2106-02-07, so anything outside this is
/// not a date these devices can express. The bound exists because [`parse`]
/// wrapped silently without it -- see the check inside it.
pub const YEAR_MIN: u32 = 1970;
pub const YEAR_MAX: u32 = 2105;

pub fn parse(text: &str, reference: u32) -> Option<u32> {
    let mut digits = [0u8; 14];
    let mut count = 0usize;
    for byte in text.bytes() {
        if byte.is_ascii_digit() {
            if count == digits.len() {
                return None; // longer than any form, rather than silently cut
            }
            digits[count] = byte - b'0';
            count += 1;
        }
    }
    if !matches!(count, 4 | 6 | 8 | 12 | 14) {
        return None;
    }

    let number = |at: usize, len: usize| -> u32 {
        let mut value = 0u32;
        let mut index = at;
        while index < at + len {
            value = value * 10 + digits[index] as u32;
            index += 1;
        }
        value
    };

    // The clock face is always the tail; how much date precedes it is what
    // varies.
    let has_seconds = count == 14;
    let time_at = count - if has_seconds { 6 } else { 4 };
    let hour = number(time_at, 2);
    let minute = number(time_at + 2, 2);
    let second = if has_seconds { number(time_at + 4, 2) } else { 0 };

    let today = civil_from(reference.max(VALID_FROM));
    let (year, month, day) = match count {
        4 => (today.year, today.month, today.day),
        6 => (today.year, today.month, number(0, 2)),
        8 => (today.year, number(0, 2), number(2, 2)),
        _ => (number(0, 4), number(4, 2), number(6, 2)),
    };

    // **A year this counter cannot hold is a typo, not a date.**
    //
    // `epoch_from` returns `u32` seconds since 1970, so a year outside
    // [`YEAR_MIN`]..=[`YEAR_MAX`] cannot be represented -- and without this the
    // arithmetic simply wrapped and handed back a number that passed every gate
    // downstream. `190001011200` became 2036-02-07, which `is_set` calls a good
    // clock and the panel then puts into its answer to *every* frame it
    // receives, so one mistyped digit at one console sets the whole fleet
    // forward ten years and every reading is filed under it.
    if !(YEAR_MIN..=YEAR_MAX).contains(&year) {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(epoch_from(&Civil { year, month, day, hour, minute, second }))
}

/// Whether a timestamp is a real date rather than a count since boot.
pub fn is_set(epoch: u32) -> bool {
    epoch >= VALID_FROM
}

/// How long ago `stamp` was, or `None` when there is no honest answer.
///
/// **The subtraction is checked, not saturating, and that is the whole point.**
/// `now.saturating_sub(stamp)` turns a stamp in the *future* into zero, and zero
/// renders as "0 seconds ago" — which is indistinguishable from "heard just now"
/// and is the most reassuring thing the display can say. It said exactly that
/// about four devices at once when the panel's clock had been sitting in 2048
/// and every record since had been stamped ahead of the real time.
///
/// A future stamp is not a duration. Neither is one taken while the clock was
/// unset. Both are `None`, and a caller that cannot render `None` should say so
/// rather than invent a number.
pub fn since(now: u32, stamp: u32) -> Option<u32> {
    if !is_set(now) || stamp == 0 {
        return None;
    }
    now.checked_sub(stamp)
}

/// How long ago something was, in the largest unit that still says something.
///
/// Returns the number and its unit already made singular or plural, for a
/// caller to render as `"{n} {unit} ago"`. Split that way because the crate has
/// no allocator and the caller always has one.
///
/// **The unit has to change, not just the number.** A panel that only counted
/// hours showed a sensor heard thirty seconds ago as `0 h ago`, which reads as
/// "nothing has happened" — the exact opposite of the truth, and on the one
/// screen whose job is to say whether everything is being heard from.
///
/// Rounds down, so `119` seconds is `1 minute` rather than `2 minutes`: a device
/// should never be reported as quieter than it has actually been.
pub fn ago(seconds: u32) -> (u32, &'static str) {
    const MINUTE: u32 = 60;
    const HOUR: u32 = 60 * MINUTE;
    const DAY: u32 = 24 * HOUR;

    let (count, unit) = match seconds {
        s if s < MINUTE => (s, "second"),
        s if s < HOUR => (s / MINUTE, "minute"),
        s if s < DAY => (s / HOUR, "hour"),
        s => (s / DAY, "day"),
    };
    match count {
        1 => (1, unit),
        _ => (count, plural(unit)),
    }
}

/// [`ago`], abbreviated, for somewhere with no room for the whole word.
///
/// **Always `secs` `mins` `hours` `days`** — one spelling per unit, whatever the
/// count. `1 mins` is not worth a branch: this is a status line read at a glance
/// from across a room, not a sentence, and a column whose last word changes
/// length with the number is harder to scan than one that never moves.
///
/// **A second function rather than a flag on [`ago`].** The console prints these
/// into a sentence a person reads once — `heard 34 seconds ago` — where the
/// panel prints them beside a device name, forty times a screen. Those are
/// different jobs, and a boolean parameter at the call site would say which one
/// is wanted less clearly than the name does.
pub fn ago_short(seconds: u32) -> (u32, &'static str) {
    const MINUTE: u32 = 60;
    const HOUR: u32 = 60 * MINUTE;
    const DAY: u32 = 24 * HOUR;

    match seconds {
        s if s < MINUTE => (s, "secs"),
        s if s < HOUR => (s / MINUTE, "mins"),
        s if s < DAY => (s / HOUR, "hours"),
        s => (s / DAY, "days"),
    }
}

/// The plural of the four words [`ago`] can produce. A table rather than a rule,
/// because a rule would invite words this never returns.
fn plural(unit: &'static str) -> &'static str {
    match unit {
        "second" => "seconds",
        "minute" => "minutes",
        "hour" => "hours",
        _ => "days",
    }
}

/// A wall clock carried forward from the moment it was set.
///
/// **The arithmetic three devices had each written for themselves.** A monotonic
/// microsecond counter knows nothing about dates, so every device that keeps
/// time stores the epoch it was told *and* the counter reading at that instant,
/// and adds the difference back on. That is the whole idea, and the panel, the
/// gate and the large sensor each had their own copy of it.
///
/// **Still pure — the counter comes in as an argument.** This crate's rule is
/// that how a device *keeps* time is its own business, and that rule survives:
/// nothing here reads a clock, owns a static, or knows what `esp_timer` is. What
/// is shared is the sum, not the storage. Storage, persistence and the policy
/// for whose time to accept all stay with the device, because they genuinely
/// differ — RTC memory on the sensor, NVS plus an RTC cross-check on the panel,
/// plain RAM on the gate.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Carrier {
    epoch: u32,
    uptime_us: i64,
}

impl Carrier {
    /// An unset clock.
    pub const fn new() -> Self {
        Carrier { epoch: 0, uptime_us: 0 }
    }

    /// Take a time, pairing it with the counter reading at this instant.
    ///
    /// **No validity check here, deliberately.** A caller restoring from its own
    /// storage may legitimately be loading a value it already trusts, and a
    /// caller adopting from a peer must check with [`is_set`] *and* decide
    /// whether it wants a peer's time at all — the gate refuses when it has its
    /// own, the sensor always takes it. Those are policies, and folding one of
    /// them in here would silently impose it on the other.
    pub fn set(&mut self, epoch: u32, uptime_us: i64) {
        self.epoch = epoch;
        self.uptime_us = uptime_us;
    }

    /// Whether a time has ever been taken.
    ///
    /// Zero is the sentinel rather than a plausible-looking date: a reading
    /// stamped 0 is visibly unstamped, where one stamped 1970 looks like data.
    pub const fn is_set(&self) -> bool {
        self.epoch != 0
    }

    /// The time now, or `None` when the clock has never been set.
    ///
    /// `None` rather than zero so a caller has to say what it wants instead —
    /// the panel and the sensor report zero, the gate reports seconds since
    /// boot, and both are right for their device.
    pub fn now(&self, uptime_us: i64) -> Option<u32> {
        if !self.is_set() {
            return None;
        }
        let elapsed_s = (uptime_us - self.uptime_us) / 1_000_000;
        Some(self.epoch.saturating_add(elapsed_s.max(0) as u32))
    }

    /// The epoch and counter reading as stored, for a device that persists them.
    pub const fn stamp(&self) -> (u32, i64) {
        (self.epoch, self.uptime_us)
    }
}

/// `YYYY-MM-DD HH:MM:SS`, or `+Ns since boot` when the clock is unset.
///
/// A `Display` wrapper rather than a function returning a `String`, because this
/// crate has no allocator and every caller does. Both spellings were written
/// twice before this existed.
pub struct Timestamp(pub u32);

impl core::fmt::Display for Timestamp {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if !is_set(self.0) {
            return write!(f, "+{}s since boot", self.0);
        }
        write!(f, "{}", civil_from(self.0))
    }
}

/// Just the clock face, `HH:MM:SS`, for a log column that repeats every line.
pub struct ClockFace(pub u32);

impl core::fmt::Display for ClockFace {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if !is_set(self.0) {
            return write!(f, "+{:>6}s", self.0);
        }
        let when = civil_from(self.0);
        write!(f, "{:02}:{:02}:{:02}", when.hour, when.minute, when.second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed "today", so nothing here depends on the day it is run.
    fn today() -> u32 {
        epoch_from(&Civil { year: 2026, month: 8, day: 17, hour: 9, minute: 0, second: 0 })
    }

    fn at(year: u32, month: u32, day: u32, hour: u32, minute: u32) -> u32 {
        epoch_from(&Civil { year, month, day, hour, minute, second: 0 })
    }

    #[test]
    fn the_shared_threshold_is_2026_08_01() {
        // Both devices decide "has this clock been set" against this, and a
        // gate adopts a ping's time based on the answer -- so the constant is
        // part of the protocol, not a local preference.
        assert_eq!(VALID_FROM, at(2026, 8, 1, 0, 0));
        assert!(!is_set(0), "a fresh boot reads zero");
        assert!(!is_set(3600), "an hour of uptime is not a date");
        assert!(is_set(at(2026, 8, 17, 14, 35)));
    }

    #[test]
    fn the_unix_epoch_is_zero() {
        assert_eq!(at(1970, 1, 1, 0, 0), 0);
    }

    #[test]
    fn every_date_round_trips_including_leap_years() {
        for &(y, m, d, hh, mm) in &[
            (2026u32, 8u32, 17u32, 14u32, 35u32),
            (2026, 1, 1, 0, 0),
            (2026, 12, 31, 23, 59),
            (2028, 2, 29, 12, 0), // a leap day
            (2027, 3, 1, 6, 30),  // the day after a non-leap February
            (2100, 3, 1, 0, 0),   // 2100 is NOT a leap year, which trips naive code
            (2000, 2, 29, 0, 0),  // 2000 IS one, which trips the naive fix for it
        ] {
            let back = civil_from(at(y, m, d, hh, mm));
            assert_eq!(
                (back.year, back.month, back.day, back.hour, back.minute),
                (y, m, d, hh, mm)
            );
        }
    }

    #[test]
    fn display_is_what_parse_accepts() {
        // The property that lets a console's output be pasted back into it.
        let when = at(2026, 8, 17, 14, 35);
        let mut rendered = std::string::String::new();
        core::fmt::write(&mut rendered, format_args!("{}", civil_from(when))).unwrap();
        assert_eq!(rendered, "2026-08-17 14:35:00");
        assert_eq!(parse(&rendered, today()), Some(when));
    }

    #[test]
    fn shorter_forms_take_the_rest_from_the_reference() {
        assert_eq!(parse("1435", today()), Some(at(2026, 8, 17, 14, 35)));
        assert_eq!(parse("181435", today()), Some(at(2026, 8, 18, 14, 35)));
        assert_eq!(parse("09011435", today()), Some(at(2026, 9, 1, 14, 35)));
        assert_eq!(parse("202701021435", today()), Some(at(2027, 1, 2, 14, 35)));
    }

    #[test]
    fn separators_are_ignored_whatever_they_are() {
        let expected = Some(at(2027, 1, 2, 14, 35));
        assert_eq!(parse("2027-01-02 14:35", today()), expected);
        assert_eq!(parse("2027/01/02T14.35", today()), expected);
    }

    #[test]
    fn an_unset_reference_falls_back_rather_than_landing_in_1970() {
        // The caller is expected to warn, but the answer still has to be a date
        // somebody could plausibly mean -- not a timestamp before the project
        // existed, which would file readings in an era of their own.
        let guessed = parse("1435", 0).unwrap();
        assert!(is_set(guessed));
        assert_eq!(guessed, at(2026, 8, 1, 14, 35));
    }

    #[test]
    fn ago_changes_unit_rather_than_reporting_zero() {
        // The bug this exists for: thirty seconds shown as "0 h ago".
        assert_eq!(ago(0), (0, "seconds"));
        assert_eq!(ago(1), (1, "second"));
        assert_eq!(ago(34), (34, "seconds"));
        assert_eq!(ago(59), (59, "seconds"));
        assert_eq!(ago(60), (1, "minute"));
        assert_eq!(ago(119), (1, "minute"), "rounds down, never up");
        assert_eq!(ago(120), (2, "minutes"));
        assert_eq!(ago(3599), (59, "minutes"));
        assert_eq!(ago(3600), (1, "hour"));
        assert_eq!(ago(7200), (2, "hours"));
        assert_eq!(ago(86_399), (23, "hours"));
        assert_eq!(ago(86_400), (1, "day"));
        assert_eq!(ago(432_000), (5, "days"));
    }

    #[test]
    fn ago_short_never_changes_spelling_with_the_count() {
        // One spelling per unit, singular or not: the panel reads better with a
        // column that does not change width under the number.
        assert_eq!(ago_short(1), (1, "secs"));
        assert_eq!(ago_short(34), (34, "secs"));
        assert_eq!(ago_short(60), (1, "mins"));
        assert_eq!(ago_short(120), (2, "mins"));
        assert_eq!(ago_short(3600), (1, "hours"));
        assert_eq!(ago_short(7200), (2, "hours"));
        assert_eq!(ago_short(86_400), (1, "days"));
        assert_eq!(ago_short(432_000), (5, "days"));
    }

    #[test]
    fn ago_short_counts_exactly_as_ago_does() {
        // The abbreviation is the only difference. If these ever disagree about
        // the number, one of the two screens is lying about the same device.
        for seconds in [0, 1, 59, 60, 119, 3599, 3600, 86_399, 86_400, 432_000] {
            assert_eq!(ago_short(seconds).0, ago(seconds).0, "at {seconds} s");
        }
    }

    #[test]
    fn ago_is_never_plural_at_one_nor_singular_otherwise() {
        for seconds in [0u32, 1, 2, 60, 61, 120, 3600, 3601, 7200, 86_400, 86_401, 172_800] {
            let (count, unit) = ago(seconds);
            assert_eq!(count == 1, !unit.ends_with('s'), "{seconds}s -> {count} {unit}");
        }
    }

    #[test]
    fn lengths_nobody_defined_are_refused() {
        for text in ["", "1", "143", "14351", "1234567", "123456789012345678"] {
            assert_eq!(parse(text, today()), None, "{text:?} should not parse");
        }
    }

    #[test]
    fn impossible_dates_are_refused_rather_than_wrapped() {
        assert_eq!(parse("2400", today()), None, "hour 24");
        assert_eq!(parse("1360", today()), None, "minute 60");
        assert_eq!(parse("13011435", today()), None, "month 13");
        assert_eq!(parse("00011435", today()), None, "month 0");
        assert_eq!(parse("001435", today()), None, "day 0");
        assert_eq!(parse("321435", today()), None, "day 32");
        assert_eq!(parse("20260817143560", today()), None, "second 60");
    }

    #[test]
    fn a_run_of_digits_longer_than_any_form_is_refused() {
        // Truncating a long paste to the first fourteen digits would accept a
        // phone number as a date.
        assert_eq!(parse("123456789012345", today()), None);
    }

    // --- the carrier ---------------------------------------------------------

    #[test]
    fn an_unset_carrier_has_no_opinion_about_the_time() {
        let clock = Carrier::new();
        assert!(!clock.is_set());
        assert_eq!(clock.now(0), None);
        // Not even after a long uptime: elapsed time is not a date.
        assert_eq!(clock.now(86_400_000_000), None);
    }

    #[test]
    fn a_set_carrier_advances_with_the_counter() {
        let mut clock = Carrier::new();
        clock.set(today(), 5_000_000);
        assert_eq!(clock.now(5_000_000), Some(today()));
        assert_eq!(clock.now(6_000_000), Some(today() + 1));
        assert_eq!(clock.now(5_000_000 + 3_600_000_000), Some(today() + 3600));
    }

    /// **The counter is monotonic in theory and not always in practice.** A
    /// caller that reads it before the clock was set — or on a part where it
    /// restarts — would otherwise subtract its way to a wrapped `u32`, which
    /// renders as a date in 2106.
    #[test]
    fn a_counter_that_went_backwards_does_not_wind_the_clock_back() {
        let mut clock = Carrier::new();
        clock.set(today(), 5_000_000);
        assert_eq!(clock.now(0), Some(today()));
        assert_eq!(clock.now(-1_000_000), Some(today()));
    }

    #[test]
    fn sub_second_counter_movement_does_not_advance_the_clock() {
        let mut clock = Carrier::new();
        clock.set(today(), 0);
        assert_eq!(clock.now(999_999), Some(today()));
        assert_eq!(clock.now(1_000_000), Some(today() + 1));
    }

    #[test]
    fn the_stamp_round_trips_for_a_device_that_persists_it() {
        let mut clock = Carrier::new();
        clock.set(today(), 1_234_567);
        let (epoch, uptime) = clock.stamp();

        let mut restored = Carrier::new();
        restored.set(epoch, uptime);
        assert_eq!(restored, clock);
    }

    // --- the two renderings --------------------------------------------------

    #[test]
    fn an_unset_stamp_renders_as_uptime_rather_than_as_1970() {
        assert_eq!(format!("{}", Timestamp(0)), "+0s since boot");
        assert_eq!(format!("{}", Timestamp(45)), "+45s since boot");
        assert_eq!(format!("{}", ClockFace(45)), "+    45s");
    }

    #[test]
    fn a_set_stamp_renders_as_a_date_that_parse_accepts_back() {
        let when = epoch_from(&Civil {
            year: 2026,
            month: 8,
            day: 17,
            hour: 14,
            minute: 35,
            second: 9,
        });
        let text = format!("{}", Timestamp(when));
        assert_eq!(text, "2026-08-17 14:35:09");
        assert_eq!(parse(&text, today()), Some(when));
        assert_eq!(format!("{}", ClockFace(when)), "14:35:09");
    }

    /// A year the counter cannot hold is refused, rather than wrapped into one
    /// it can. Without this, `190001011200` parsed as 2036-02-07 -- a date
    /// `is_set` accepts, which the panel then hands to every node that speaks
    /// to it.
    #[test]
    fn parse_refuses_a_year_it_cannot_represent() {
        let reference = at(2026, 8, 30, 12, 0);
        for text in ["190001011200", "196912311200", "999901011200", "000001011200"] {
            assert_eq!(parse(text, reference), None, "{text} is not a date this clock can hold");
        }
    }

    /// And the years it can hold still work, at both ends and in the middle.
    #[test]
    fn parse_takes_every_year_it_can_represent() {
        let reference = at(2026, 8, 30, 12, 0);
        assert_eq!(parse("197001011200", reference), Some(at(1970, 1, 1, 12, 0)));
        assert_eq!(parse("202608301435", reference), Some(at(2026, 8, 30, 14, 35)));
        assert_eq!(parse("210501011200", reference), Some(at(2105, 1, 1, 12, 0)));
    }

    /// The short forms take their year from the reference, so the bound cannot
    /// refuse one: this is the check that the guard did not narrow them.
    #[test]
    fn parse_still_takes_the_short_forms() {
        let reference = at(2026, 8, 30, 12, 0);
        assert_eq!(parse("1435", reference), Some(at(2026, 8, 30, 14, 35)));
        assert_eq!(parse("051435", reference), Some(at(2026, 8, 5, 14, 35)));
        assert_eq!(parse("09051435", reference), Some(at(2026, 9, 5, 14, 35)));
    }
}
