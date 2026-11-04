//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Host checks for the base64 a device store travels over.
//!
//! **Tests the real module** — this crate's `src/base64.rs`, which depends on
//! nothing, so `#[path]` points at the actual source. It was the moisture
//! panel's own until backup became every storing device's and the console moved
//! into `terminal`; the check lived with the panel's host tests until `terminal`
//! moved to garden, and follows the file.
//!
//! Worth having because a backup is the one feature whose failure is invisible
//! until it matters: a dump that loses the last byte of every file looks fine,
//! reads fine, and is discovered to be wrong on the day somebody needs it.

#[path = "../../src/base64.rs"]
mod base64;

use base64::{decode, encode};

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
    println!("base64:");

    // --- against the RFC 4648 vectors, which is what "correct" means here ----
    let vectors = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];
    let mut all = true;
    for (plain, encoded) in vectors {
        if encode(plain.as_bytes()) != encoded {
            all = false;
            println!("       {plain:?} encoded as {:?}, expected {encoded:?}", encode(plain.as_bytes()));
        }
    }
    check("matches every RFC 4648 test vector", all);

    // --- the property that actually matters ---------------------------------
    //
    // Every length modulo 3, because padding is where this goes wrong, and
    // every byte value, because a text-only test would miss the high bits.
    let mut round_trips = true;
    for length in 0..=64usize {
        let original: Vec<u8> = (0..length).map(|i| (i * 7 + 13) as u8).collect();
        match decode(&encode(&original)) {
            Some(back) if back == original => {}
            _ => {
                round_trips = false;
                println!("       length {length} did not survive");
            }
        }
    }
    check("every length 0..64 round-trips exactly", round_trips);

    let every_byte: Vec<u8> = (0..=255u8).collect();
    check(
        "all 256 byte values survive",
        decode(&encode(&every_byte)).as_deref() == Some(&every_byte[..]),
    );

    // --- a real record, which is what this is for ---------------------------
    let record = b"1755300123;24;2;-42;2545,842,2590\n1755300124;25;1;-42;4285,3500,4950\n";
    check(
        "a CSV tail survives byte for byte",
        decode(&encode(record)).as_deref() == Some(&record[..]),
    );

    // --- what a console does to a long line ---------------------------------
    //
    // A restore arrives in chunks, so the decoder has to tolerate the newlines
    // between them without being told where they are.
    let encoded = encode(record);
    let wrapped: String = encoded
        .as_bytes()
        .chunks(40)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    check(
        "newlines between chunks are ignored",
        decode(&wrapped).as_deref() == Some(&record[..]),
    );

    // --- refusals, because writing a half-decoded file is the worst outcome --
    check("a stray character is refused", decode("Zm9v!").is_none());
    check("...including one that looks close", decode("Zm9v-Zg==").is_none());
    check("data after padding is refused", decode("Zg==Zg==").is_none());
    check("a truncated symbol is refused", decode("Zm9vZ").is_none());
    check("too much padding is refused", decode("Zg===").is_none());
    check("an empty string decodes to nothing", decode("").as_deref() == Some(&[][..]));

    // Copied out before printing: `println!` borrows what it formats, and a
    // reference to a `static mut` is what Rust 2024 refuses -- a copied `u32`
    // borrows nothing.
    let (passed, failed) = unsafe { (PASS, FAIL) };
    println!("\n{passed} passed, {failed} failed");
    std::process::exit(if failed == 0 { 0 } else { 1 });
}
