//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! The checksum a restore's `ack` carries.
//!
//! **CRC-16/CCITT-FALSE: poly `0x1021`, init `0xFFFF`, no reflection, no final
//! XOR.** Named exactly on purpose -- "CCITT" alone describes at least four
//! mutually incompatible variants, and a sender that picked another would see
//! every chunk refused and never learn why. The host side of a restore checks
//! the same variant: moisture's `tools/panel-store.py` computes it in Python.
//!
//! **Its own copy, not a dependency.** It is the same function moisture's wire
//! format (`msp::crc16`) uses for its frames, and the console borrowed that one
//! while it lived in the moisture repository. But a console has no business
//! depending on a radio protocol, and the variant is pinned here by the restore
//! protocol itself -- the two agree because both chose the common variant, not
//! because either needs the other. `tests/host/crc.rs` holds it to the standard
//! check value, which is what keeps them agreeing.
//!
//! No `std`, no allocation and no ESP-IDF, so the host check can include this
//! file by `#[path]` and test the real function.

/// The CRC of `bytes`.
///
/// Bitwise rather than table-driven: a restore checks one chunk of at most
/// [`crate::CHUNK`] bytes per line, and a 512-byte table would buy nothing a
/// person could notice.
pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for byte in bytes {
        crc ^= (*byte as u16) << 8;
        for _ in 0..8 {
            crc = match crc & 0x8000 {
                0 => crc << 1,
                _ => (crc << 1) ^ 0x1021,
            };
        }
    }
    crc
}
