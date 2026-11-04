//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Host checks for the CRC a restore's `ack` carries.
//!
//! **Tests the real module** -- `src/crc.rs`, which depends on nothing, so
//! `#[path]` points at the actual source rather than a copy of it.
//!
//! Worth having because the device and the host compute this independently --
//! the firmware here, a Python tool on the other end -- and a variant that
//! drifted on one side would refuse every chunk of every restore. The check
//! value is the standard's own definition of the variant, so passing it is
//! what "CRC-16/CCITT-FALSE" means.

#[path = "../../src/crc.rs"]
mod crc;

use crc::crc16;

static mut PASS: u32 = 0;
static mut FAIL: u32 = 0;

fn check(name: &str, ok: bool) {
    unsafe {
        if ok {
            PASS += 1;
            println!("  ok   {name}");
        } else {
            FAIL += 1;
            println!("  FAIL {name}");
        }
    }
}

fn main() {
    println!("crc:");

    // The catalogue's check value for CRC-16/CCITT-FALSE: the CRC of the nine
    // ASCII digits "123456789". Every published variant has one, and two
    // variants that differ in any parameter differ here.
    check("\"123456789\" gives the catalogue's 0x29B1", crc16(b"123456789") == 0x29B1);

    // An empty input leaves the register at its initial value, which is how a
    // variant with a final XOR would give itself away.
    check("nothing at all gives the initial 0xFFFF", crc16(b"") == 0xFFFF);

    // One flipped bit anywhere in a chunk must change the answer -- the whole
    // reason the ack carries a CRC rather than a length.
    let chunk: Vec<u8> = (0..128u32).map(|i| (i * 37 + 11) as u8).collect();
    let reference = crc16(&chunk);
    let mut every_flip_seen = true;
    for bit in 0..chunk.len() * 8 {
        let mut damaged = chunk.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        if crc16(&damaged) == reference {
            every_flip_seen = false;
            println!("       flipping bit {bit} left the CRC unchanged");
        }
    }
    check("every single-bit error in a 128-byte chunk changes it", every_flip_seen);

    let (passed, failed) = unsafe { (PASS, FAIL) };
    println!("\n{passed} passed, {failed} failed");
    std::process::exit(if failed == 0 { 0 } else { 1 });
}
