//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Why the board last restarted, in the IDF's own words.
//!
//! **A number is not enough, and neither is "cold or warm".** A board that
//! keeps restarting is either being switched on (`POWERON`), restarted on
//! purpose (`SW`, from a console's `reboot`), crashing (`PANIC`, `TASK_WDT`) or
//! losing its supply (`BROWNOUT`) -- and those call for opposite responses when
//! the board is up a pole.
//!
//! bindgen flattens a C enum into one constant per variant, named
//! `<enum>_<VARIANT>`, which is why the names below read
//! `esp_reset_reason_t_ESP_RST_PANIC` rather than something tidier.

use esp_idf_hal::sys;

/// The raw reset reason, as the IDF's `esp_reset_reason()` reports it.
///
/// Worth keeping as a number beside its name: the number is what a log line can
/// be searched for, and a reason added by a later IDF arrives as a number this
/// table does not name yet.
pub fn reset_reason_raw() -> u32 {
    // SAFETY: a plain IDF query. It returns a value the start-up code worked
    // out once, before `main`, and touches no memory of ours.
    unsafe { sys::esp_reset_reason() }
}

/// What [`reset_reason_name_of`] answers for a number it has no name for.
///
/// **A constant so a caller can test for it** without spelling the word a
/// second time: a `const` can stand as a pattern in a `match`, and the arm is
/// taken when the value equals it. The relay's fault text adds the raw number
/// when it sees this, because "UNKNOWN" alone cannot be looked up anywhere.
pub const UNNAMED_REASON: &str = "UNKNOWN";

/// The IDF's name for this boot's reset reason.
pub fn reset_reason_name() -> &'static str {
    reset_reason_name_of(reset_reason_raw())
}

/// The IDF's name for any reset reason -- for one remembered from an earlier
/// boot, as the large sensor's crash guard does.
///
/// **The large sensor's names, unchanged**, plus the three its table left as
/// `UNKNOWN`: `EFUSE`, `PWR_GLITCH` and `CPU_LOCKUP`. It wrote `USB` and `JTAG`
/// as the bare numbers 11 and 12; the named constants are used here instead,
/// because every ESP-IDF this repository builds against has them (v5.3.4 and
/// v5.5 -- checked in the relay's generated bindings and in the IDF's
/// `esp_system.h`), and the mapping is the same: 11 is `USB`, 12 is `JTAG`.
///
/// **A constant can be a pattern in a `match`**: an arm whose pattern is a path
/// to a `const` item is taken when the value equals it, and bindgen's constants
/// are `const` items. A path with `::` in it can never be mistaken for a new
/// variable binding, so a misspelt name is a compile error rather than an arm
/// that matches everything.
pub fn reset_reason_name_of(reason: u32) -> &'static str {
    match reason {
        sys::esp_reset_reason_t_ESP_RST_POWERON => "POWERON",
        sys::esp_reset_reason_t_ESP_RST_EXT => "EXT",
        sys::esp_reset_reason_t_ESP_RST_SW => "SW",
        sys::esp_reset_reason_t_ESP_RST_PANIC => "PANIC",
        sys::esp_reset_reason_t_ESP_RST_INT_WDT => "INT_WDT",
        sys::esp_reset_reason_t_ESP_RST_TASK_WDT => "TASK_WDT",
        sys::esp_reset_reason_t_ESP_RST_WDT => "WDT",
        sys::esp_reset_reason_t_ESP_RST_DEEPSLEEP => "DEEPSLEEP",
        sys::esp_reset_reason_t_ESP_RST_BROWNOUT => "BROWNOUT",
        sys::esp_reset_reason_t_ESP_RST_SDIO => "SDIO",
        // The two that matter on a USB-JTAG bench: a flash, or a host's reset
        // of the port, restarts the board this way.
        sys::esp_reset_reason_t_ESP_RST_USB => "USB",
        sys::esp_reset_reason_t_ESP_RST_JTAG => "JTAG",
        sys::esp_reset_reason_t_ESP_RST_EFUSE => "EFUSE",
        sys::esp_reset_reason_t_ESP_RST_PWR_GLITCH => "PWR_GLITCH",
        sys::esp_reset_reason_t_ESP_RST_CPU_LOCKUP => "CPU_LOCKUP",
        _ => UNNAMED_REASON,
    }
}

/// Whether `reason` means **the supply failed**: a brownout, or a power glitch.
///
/// **One rule, used twice.** [`is_failure`] counts these among the failures a
/// board reports, and the relay's power governor withholds the 2.4 GHz radio
/// for a window after one (`mode::Governor::at_boot`) -- a cell that could not
/// carry the last transmit should not be asked for the next one at once. The
/// two used to decide separately, and disagreed: the governor knew only
/// `BROWNOUT`, so a `PWR_GLITCH` would have been reported as a supply failure
/// and then not treated as one. Both now ask this.
///
/// **Only the reasons that name the supply.** On the C3, IDF v5.3.4 maps the
/// clock-glitch and power-glitch resets to no named reason at all
/// (`esp32c3/reset_reason.c`), so they arrive as `UNKNOWN` -- a failure by
/// [`is_failure`]'s last arm, but not one known to be the supply, and not
/// counted here. So on a C3 relay today this is `BROWNOUT` alone in practice;
/// `PWR_GLITCH` is here for a part whose IDF port does name it.
pub fn is_supply_failure(reason: u32) -> bool {
    match reason {
        sys::esp_reset_reason_t_ESP_RST_BROWNOUT | sys::esp_reset_reason_t_ESP_RST_PWR_GLITCH => true,
        _ => false,
    }
}

/// Whether `reason` means **the firmware or the supply failed** -- as against
/// a start that somebody, or something, meant.
///
/// What a board says about a restart depends on this. A failure is news the
/// panel should hear; a power-on, a `reboot`, a flash or an hourly wake from
/// deep sleep is not.
///
/// **Anything not known to be a meant start counts as a failure**, including a
/// number this table has never seen: a reason added by a later IDF should be
/// reported rather than hidden, and hiding it is the failure that costs a day.
///
/// `|` in a pattern matches any of the alternatives it separates, so each arm
/// below is one kind of restart, however many reasons it takes.
pub fn is_failure(reason: u32) -> bool {
    // **The supply first, by the rule the governor uses too** -- see
    // [`is_supply_failure`]. A guard clause rather than an arm, so the two
    // reasons are listed in one place and cannot drift apart.
    if is_supply_failure(reason) {
        return true;
    }
    match reason {
        // --- meant ------------------------------------------------------------
        // Power applied or the EN pin pulled; `esp_restart()` -- the console's
        // `reboot`, or firmware that chose to; the deep-sleep timer, whose
        // wake is a boot by design; a host on the USB-JTAG port, for a flash or
        // a reset of the port. SDIO is a host asking too -- no board here has
        // an SDIO slave, so it cannot happen, but it belongs with these.
        sys::esp_reset_reason_t_ESP_RST_POWERON
        | sys::esp_reset_reason_t_ESP_RST_EXT
        | sys::esp_reset_reason_t_ESP_RST_SW
        | sys::esp_reset_reason_t_ESP_RST_DEEPSLEEP
        | sys::esp_reset_reason_t_ESP_RST_USB
        | sys::esp_reset_reason_t_ESP_RST_JTAG
        | sys::esp_reset_reason_t_ESP_RST_SDIO => false,

        // --- the firmware failed ------------------------------------------------
        // A panic; an interrupt or a task left hanging; another watchdog; the
        // CPU locking up on a double exception.
        sys::esp_reset_reason_t_ESP_RST_PANIC
        | sys::esp_reset_reason_t_ESP_RST_INT_WDT
        | sys::esp_reset_reason_t_ESP_RST_TASK_WDT
        | sys::esp_reset_reason_t_ESP_RST_WDT
        | sys::esp_reset_reason_t_ESP_RST_CPU_LOCKUP => true,

        // --- the chip could not say ---------------------------------------------
        // **On the C3 this is where a glitch lands.** IDF v5.3.4's
        // `esp32c3/reset_reason.c` maps the C3's clock-glitch and power-glitch
        // resets to no named reason, so they come back as `UNKNOWN` rather than
        // `PWR_GLITCH` -- and an eFuse fault is the silicon, not a start
        // anybody meant. So these, and any number not above, are failures.
        _ => true,
    }
}
