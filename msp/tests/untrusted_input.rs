//! moisture project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Everything that arrives over the air is untrusted, so no byte string may
//! make the parser panic.
//!
//! **Why a test rather than a reading of the code.** Every reader in `msp`
//! checks its length before it indexes, and reading them confirms it today.
//! A reading is not a guarantee: the next field added to a payload is one
//! `bytes[n]` away from a panic that only a malformed frame reaches, and a
//! panic in the panel or a relay is a reboot for everyone it serves. This
//! feeds tens of thousands of arbitrary inputs through every entry point that
//! sees radio bytes, so a missing guard fails here instead of in a garden.
//!
//! **Deterministic on purpose.** The generator is a fixed-seed xorshift, not a
//! random crate, so a failure reproduces on every run and on every machine --
//! and the crate stays free of dependencies, which is part of why it fits a
//! 16 KB small sensor.

use msp::ook;

/// Marsaglia's xorshift32: three shifts and three XORs per number.
///
/// Statistically weak and entirely adequate here. The point is not good
/// randomness, it is many different shapes of garbage, the same ones every run.
struct Garbage {
    state: u32,
}

impl Garbage {
    fn new(seed: u32) -> Self {
        // Zero is xorshift's one fixed point -- it would return zero forever.
        Garbage { state: seed.max(1) }
    }

    fn next(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Up to `longest` bytes. Short lengths are over-represented on purpose:
    /// the edge between "too short" and "long enough" is where guards are
    /// written wrong, and uniform lengths up to 300 would rarely visit it.
    fn bytes(&mut self, longest: usize, out: &mut Vec<u8>) {
        out.clear();
        let length = match self.next() % 4 {
            0 => (self.next() % 24) as usize,
            _ => (self.next() as usize) % (longest + 1),
        };
        for _ in 0..length {
            out.push(self.next() as u8);
        }
    }
}

/// Every payload reader, fed the same bytes.
///
/// The results are thrown away: returning `None` is a perfectly good answer to
/// garbage. The only failure this test can see is a panic, which is the one
/// that matters.
fn read_every_payload(bytes: &[u8]) {
    let _ = msp::Panel::read(bytes);
    let _ = msp::Ping::read(bytes);
    let _ = msp::Relay::read(bytes);
    let _ = msp::Hello::read(bytes);
    let _ = msp::pattern_errors(bytes);
    match msp::Reading::read(bytes) {
        Some(reading) => {
            let _ = reading.calibrated();
        }
        None => {}
    }
    read_as_a_profile(bytes);
}

/// Kind 9's reader, every way a receiver reaches it: the pairs, one key's
/// value, the log line, and the check -- at machine id 0 and at a device's --
/// and both other readings of the same kind: as a heading, and as a request,
/// which the panel makes of whatever its wingman sends.
fn read_as_a_profile(bytes: &[u8]) {
    for (key, value) in msp::device::pairs(bytes) {
        let _ = (key.len(), value.len());
    }
    let _ = msp::device::value_of(bytes, msp::device::key::MACHINE);
    let _ = format!("{}", msp::device::OnOneLine(bytes));
    let _ = msp::device::holds_a_profile(bytes);
    let _ = msp::device::heard(bytes);
    for machine_id in [0, 0x1234_5678] {
        let frame = msp::Frame { machine_id, seq: 0, kind: msp::kind::DEVICE, payload: bytes };
        let _ = msp::device::believable(&frame);
        // A request read out of garbage is still only a request: whatever it
        // asks, every key it is asked about must answer without a panic.
        if let Some(msp::device::Request::Device { asked, .. }) = msp::device::request(&frame) {
            for key in msp::device::key::ALL {
                let _ = asked.wants(key);
            }
        }
    }
}

/// Random bytes are almost never UTF-8 past a few bytes, so the test above
/// reaches the profile reader's pair logic hardly at all. These are bytes
/// drawn from what a profile is made of -- letters, `=`, newlines, a
/// space -- mixed with the pieces of multi-byte characters, whole and broken,
/// and a control byte: text-shaped garbage, which is what exercises the
/// splitting, the cutting and the checks.
#[test]
fn no_text_shaped_garbage_panics_the_profile_reader() {
    const ALPHABET: [u8; 14] = [b'a', b'z', b'=', b'=', b'\n', b'\n', b' ', b'.', b'0', 0xC3, 0xA9, 0xE2, 0x82, 0x07];
    let mut garbage = Garbage::new(0x5EED_0004);
    let mut bytes = Vec::new();
    for _ in 0..50_000 {
        bytes.clear();
        let length = (garbage.next() as usize) % (msp::MAX_PAYLOAD + 1);
        for _ in 0..length {
            bytes.push(ALPHABET[(garbage.next() as usize) % ALPHABET.len()]);
        }
        read_as_a_profile(&bytes);

        // And the writer, fed the same text cut into a key and a value
        // wherever it is valid UTF-8 -- which also proves every payload it
        // writes reads back as whole pairs.
        let text = match core::str::from_utf8(&bytes) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let middle = (garbage.next() as usize) % (text.len() + 1);
        if !text.is_char_boundary(middle) {
            continue;
        }
        let (key, value) = text.split_at(middle);
        // The same garbage as both halves of a scale too, so the rule that
        // keeps them in one payload meets values of every length and shape.
        let pairs = [
            (key, value),
            (msp::device::key::NAME, value),
            (msp::device::key::MOISTURE_DRY_MV, key),
            (msp::device::key::MOISTURE_WET_MV, value),
            (key, ""),
        ];
        for payloads in [msp::device::payloads(&pairs), msp::device::type_payloads(key, &pairs)] {
            for payload in payloads {
                let bytes = payload.as_bytes();
                assert!(bytes.len() <= msp::MAX_PAYLOAD);
                assert!(core::str::from_utf8(bytes).is_ok(), "the writer wrote a broken character");
                for &(one, other) in msp::device::key::SCALES {
                    assert_eq!(
                        msp::device::value_of(bytes, one).is_some(),
                        msp::device::value_of(bytes, other).is_some(),
                        "a scale parted from its other half"
                    );
                }
                read_as_a_profile(bytes);
            }
        }
    }
}

#[test]
fn no_byte_string_panics_the_frame_decoder() {
    let mut garbage = Garbage::new(0x5EED_0001);
    let mut bytes = Vec::new();
    for _ in 0..50_000 {
        garbage.bytes(300, &mut bytes);
        let _ = ook::frame_extent(&bytes);
        match msp::decode(&bytes) {
            // A frame that passed its CRC by chance still carries a payload
            // nobody vouched for, so its payload goes through every reader.
            Ok(frame) => read_every_payload(frame.payload),
            Err(_) => {}
        }
        // A receive buffer can hold several frames back to back.
        for piece in msp::frames(&bytes) {
            let _ = msp::decode(piece);
        }
        read_every_payload(&bytes);
    }
}

/// The payload readers again, but reached the way a real attack would reach
/// them: inside a frame with a *valid* CRC.
///
/// Random bytes almost never pass a CRC-16, so the test above exercises the
/// readers only through its direct calls. Here every payload is wrapped in a
/// correct frame first, for every message type, so what the panel's dispatch
/// actually hands a reader is covered too.
#[test]
fn no_payload_in_a_valid_frame_panics_a_reader() {
    let mut garbage = Garbage::new(0x5EED_0002);
    let mut payload = Vec::new();
    let mut frame = [0u8; 512];
    for round in 0..20_000u32 {
        garbage.bytes(msp::MAX_PAYLOAD, &mut payload);
        let kind = (round % 16) as u8;
        let written = match msp::encode(garbage.next(), round as u16, kind, &payload, &mut frame) {
            Some(written) => written,
            // Only an oversized payload is refused, and the generator stays
            // within the limit, so this is not expected -- but refusing is not
            // a panic, and not this test's business.
            None => continue,
        };
        let decoded = match msp::decode(&frame[..written]) {
            Ok(decoded) => decoded,
            Err(error) => panic!("a frame this crate encoded did not decode: {error:?}"),
        };
        read_every_payload(decoded.payload);
    }
}

#[test]
fn no_pulse_train_panics_the_bit_slicer() {
    let mut garbage = Garbage::new(0x5EED_0003);
    let mut bits = [false; 1024];
    let mut bytes = [0u8; 256];
    let mut candidates = [0usize; 32];
    // The whole pipeline's scratch, at the sizes the devices give it.
    let mut capture_bits = vec![false; ook::CAPTURE_BITS];
    let mut capture_bytes = vec![0u8; ook::CAPTURE_BYTES];
    for round in 0..5_000 {
        let count = (garbage.next() % 400) as usize;
        let pulses: Vec<(bool, u32)> = (0..count)
            .map(|_| (garbage.next() & 1 == 1, garbage.next() % 20_000))
            .collect();
        // Rates and bit periods a mis-set gate could plausibly hold,
        // including zero, which is the division-by-zero case.
        for period in [0u32, 1, 208, 417, 500, 1_000, 10_000] {
            let _ = ook::noise_floor_for(period);
            let _ = ook::truncates_worst_case(period);
            // The stages joined up, so a guard missing from the glue between
            // them fails here and not only one missing inside a stage.
            //
            // **Every tenth train, not every one.** The devices' buffer is
            // 4.5 times this test's, and at a one-microsecond period every
            // pulse fills it, so running it on all 5,000 nearly doubled the
            // time of an unoptimised `cargo test`. 3,500 runs is still many
            // shapes of garbage.
            if round % 10 == 0 {
                let _ = ook::decode_capture(
                    pulses.iter().copied(),
                    period,
                    &mut capture_bits,
                    &mut capture_bytes,
                    |_| {},
                );
            }
            for strict in [true, false] {
                let sliced = match strict {
                    true => ook::to_bits(&pulses, period, &mut bits),
                    false => ook::to_bits_lenient(&pulses, period, &mut bits),
                };
                let used = match sliced {
                    Some(used) => used.min(bits.len()),
                    None => continue,
                };
                let _ = ook::sync_candidates(&bits[..used], &mut candidates);
                if let Some(after) = ook::find_sync(&bits[..used]) {
                    let after = after.min(used);
                    let written = ook::to_bytes(&bits[after..used], &mut bytes);
                    let _ = msp::decode(&bytes[..written.min(bytes.len())]);
                }
            }
        }
    }
}
