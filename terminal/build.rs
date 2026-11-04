//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Tell this crate whether the console is on USB-Serial/JTAG.
//!
//! That one fact decides which port `Terminal::new` brings the console up on
//! -- see the two `bring_up_input` functions in `src/lib.rs`.
//!
//! **Why a build script at all.** Where the console goes is an ESP-IDF setting:
//! `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG` is set in a device's `sdkconfig` when it
//! is, and `esp-idf-sys` turns every such setting into a Rust `cfg` named
//! `esp_idf_` plus the setting in lower case. But a `cfg` printed by a build
//! script applies only to the crate that build script belongs to. What
//! `esp-idf-sys` and `esp-idf-hal` set for themselves is invisible here until
//! this crate's own build script says it again -- which is all this does.
//!
//! **How the setting gets here.** A crate whose manifest has a `links` key can
//! hand metadata to the build scripts of the crates that depend on it
//! *directly*: a `cargo:KEY=value` line it prints arrives in each such build
//! script as the environment variable `DEP_<LINKS>_<KEY>`. `esp-idf-hal` has
//! `links = "esp_idf_hal"` and relays ESP-IDF's whole configuration under the
//! key `EMBUILD_CFG_ARGS`, as `cfg` names joined by colons. This crate depends on
//! `esp-idf-hal` directly, so it finds them in `DEP_ESP_IDF_HAL_EMBUILD_CFG_ARGS`.
//!
//! **Why not `embuild::espidf::sysenv::output()`, as moisture's `link` does.** It
//! reads that same variable, but it forwards every setting where one is used,
//! and it needs `embuild` as a build-dependency -- which would then be recorded
//! in the `Cargo.lock` of every device that uses this crate. Reading one
//! variable needs nothing but the standard library, so no device's lockfile
//! moves for it.

/// The `cfg` this crate's source tests, exactly as `esp-idf-sys` spells it:
/// `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG`, the console choice itself.
///
/// **Not `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG_ENABLED`.** That one is also set
/// when USB-Serial/JTAG is only the *secondary* console, which ESP-IDF drives
/// for output alone -- reading stdin there would wait for ever.
const USB_SERIAL_JTAG: &str = "esp_idf_esp_console_usb_serial_jtag";

/// Where `esp-idf-hal` leaves ESP-IDF's configuration for its direct dependents.
const CONFIGURATION: &str = "DEP_ESP_IDF_HAL_EMBUILD_CFG_ARGS";

fn main() {
    // Run this script again only when it changes. Without any `rerun-if` line
    // Cargo reruns a build script whenever any file in the package changes,
    // which is harmless here but pointless. A change in `esp-idf-hal`'s own
    // build output still reruns it: Cargo orders a build script after those of
    // its `links` dependencies, and their output is part of its fingerprint.
    println!("cargo::rerun-if-changed=build.rs");

    // **Declared whether or not it is set.** Since Rust 1.80 rustc checks every
    // `cfg` name against a list of the names it was told to expect, and warns
    // (`unexpected_cfgs`) about the rest. A `cfg` printed below is not on that
    // list by itself being printed, so without this line every build would warn
    // about the correct name -- and the warning that matters, a misspelt name
    // in `lib.rs`, would be lost among them. A misspelt name compiles, and
    // quietly takes the `not(...)` branch: a UART console on a board whose
    // console is USB.
    println!("cargo::rustc-check-cfg=cfg({USB_SERIAL_JTAG})");

    // **Missing is a hard error, not a default.** Defaulting to "not on
    // USB-Serial/JTAG" would build a C3 with its console on a UART it is not
    // wired to: it would compile, flash and boot, and ignore every command.
    // Failing here names the cause instead of leaving it to be diagnosed on a
    // bench.
    let configuration = match std::env::var(CONFIGURATION) {
        Ok(configuration) => configuration,
        Err(_) => panic!(
            "{CONFIGURATION} is not set, so there is no way to tell whether this \
             console is on USB-Serial/JTAG. It comes from esp-idf-hal's build script, \
             and only reaches crates that depend on esp-idf-hal directly."
        ),
    };

    // Each piece is a bare name (`esp_idf_x`) or a name with a value
    // (`esp_idf_x="..."`). The one wanted here is a bare name: present when the
    // console is on USB-Serial/JTAG, absent when it is not. An exact match on
    // the whole piece means a value that happens to contain the text cannot
    // count as the setting.
    let present = configuration.split(':').any(|piece| piece == USB_SERIAL_JTAG);
    if present {
        println!("cargo::rustc-cfg={USB_SERIAL_JTAG}");
    }
}
