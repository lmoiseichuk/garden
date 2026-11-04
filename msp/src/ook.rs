//! moisture project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Recovering bytes from an OOK pulse train.
//!
//! **Deliberately knows nothing about hardware.** It takes `(level, microseconds)`
//! pairs, which is what every capture reduces to, and returns bytes. That keeps
//! it testable on the host — the bit-slicing rules below were all found by
//! reading real captures, and a rule found that way is one that should have a
//! test written against the capture that produced it.
//!
//! It also keeps there being *one* decoder. The gate and the panel both receive
//! the same frames off the same modules, and two implementations of this would
//! be two things to get subtly differently wrong.

use crate::{HEADER_LEN, OOK_SYNC};

/// The bit rate every device on the 433 link uses.
///
/// **Declared once because the failure mode of disagreeing is silence.** A
/// receiver at one rate cannot hear a transmitter at another, and the symptom is
/// not an error but a dead antenna — `doc/msp.md` records exactly that, a 2400
/// gate that could hear neither a 4800 sensor nor be heard by the panel. This
/// lived in three places in two different units before it lived here: the small
/// sensor held it as a rate, the panel as a period, and the gate as a settable
/// default.
///
/// It belongs beside the capture window, the noise floor and the run limit
/// because they are one decision seen from four angles — every one of them is
/// derived from the bit period, and the two that were once held separately by
/// the gate and the panel disagreed on both.
///
/// The gate still overrides it at runtime, and should: it is the instrument that
/// exists to measure rates the rest of the system does not use. Everything else
/// takes this and has no way to be told otherwise.
pub const BIT_RATE: u32 = 2_400;

/// [`BIT_RATE`] as a period in microseconds, which is what the slicers want.
///
/// 416 µs. The division truncates — 1e6/2400 is 416.67 — and 416 is the literal
/// the panel carried for months, so deriving it moves nothing.
pub const BIT_PERIOD_US: u32 = 1_000_000 / BIT_RATE;

/// Pulses shorter than this are receiver noise rather than signal.
///
/// The RMT hardware glitch filter caps at ~3 µs, far below what an idle slicer
/// produces, so the real rejection has to happen here.
pub const NOISE_FLOOR_US: u32 = 40;

/// The noise floor for a given bit period.
///
/// **A fixed floor is a ceiling on bit rate.** 40 µs is right at 500 µs/bit and
/// absurd at 8.7 µs/bit, where it discards every pulse in the signal — so a
/// sweep past ~25 kbit/s was measuring this constant rather than the radio.
///
/// A quarter of a bit is the rule: short enough to keep every real pulse,
/// long enough to drop slicer chatter. It never goes below 3 µs, which is where
/// the RMT's own glitch filter already is, and never above 40, which is what
/// the bench established at the rates the sensors use.
pub fn noise_floor_for(bit_period_us: u32) -> u32 {
    (bit_period_us / 4).clamp(3, NOISE_FLOOR_US)
}

/// The narrowest pulse the RMT hardware filter will let through, in nanoseconds.
///
/// **This is the hardware's maximum, not a choice.** `rmt_receive` rejects any
/// `signal_range_min` above 3187 ns outright — the threshold is a small field
/// counted in APB clocks rather than a general timer — and the rejection is per
/// call, so asking for more does not filter harder, it makes every receive fail:
///
/// ```text
/// E rmt: rmt_receive(387): signal_range_min_ns too big, should be less than 3187 ns
/// ```
///
/// Three microseconds is nowhere near a signal. The shortest pulse a frame can
/// contain is one bit period — 416 µs at 2400, 208 µs at 4800 — so there are two
/// orders of magnitude of daylight, and the chatter this rejects lives in single
/// digits of microseconds. Everything above it is [`noise_floor_for`]'s job.
pub const GLITCH_FLOOR: core::time::Duration = core::time::Duration::from_nanos(3_187);

/// Bit periods of silence that end a capture.
///
/// Sixty is longer than any run of identical bits a frame can contain: the
/// preamble alternates, and the longest same-level run in a worst-case payload
/// is well under that.
pub const IDLE_GAP_BITS: u32 = 60;

/// The largest gap the RMT can be asked to wait for, in microseconds.
///
/// A symbol's duration field is 15 bits at 1 µs resolution, so anything longer
/// is rejected the same way an over-large [`GLITCH_FLOOR`] is — the request
/// never reaches the air.
pub const MAX_IDLE_GAP_US: u32 = 32_000;

/// A gap this long ends the capture — it is the space between transmissions.
///
/// **It has to scale with the bit rate, and getting that wrong is silent.** The
/// RMT ends a capture at any pulse longer than this, and *a run of identical
/// bits is one long pulse*: at 2000 µs/bit a run of six ends the capture
/// mid-frame, where at 166 µs/bit it takes seventy-two.
///
/// Both radios carried a fixed 12 ms for months, which is 60 periods of 200 µs
/// and so was right for 4800 by coincidence. Moving the system to 2400 exposed
/// it: a hello contains three consecutive zero bytes, and 29 identical bits at
/// 416 µs is 12.1 ms — just over the fixed gap. Every frame was cut off
/// mid-payload and arrived as a CRC failure. The gate scored 0 of 100 until this
/// scaled; it scored 100 of 100 immediately after.
///
/// Clamping at [`MAX_IDLE_GAP_US`] means very slow rates get fewer than
/// [`IDLE_GAP_BITS`] periods of tolerance. That is a real limit on how slowly
/// this peripheral can receive rather than something to tune around, and
/// [`truncates_worst_case`] is where it becomes a number.
pub fn idle_gap(bit_period_us: u32) -> core::time::Duration {
    let micros = bit_period_us.saturating_mul(IDLE_GAP_BITS).min(MAX_IDLE_GAP_US);
    core::time::Duration::from_micros(micros as u64)
}

/// The longest run of identical bits any MSP frame can contain.
///
/// **Measured off real wrapped frames, not reasoned about** — see
/// `the_capture_window_outlasts_the_longest_run_any_frame_contains`, which
/// derives it across every message type rather than trusting this number.
///
/// **49, and they are in a padded ping rather than a header.** A gate whose
/// clock has not been set sends four zero clock bytes, and `fill_pattern` opens
/// the padding at `00`, so five zero bytes run together and carry on into the
/// seven leading zeros of `01`:
///
/// ```text
/// ... FF | 44 | 00 00 00 00 | 00 | 01 | 02 ...
///     kind size   clock       pattern starts here
///          2  +     32      +  8  +  7   = 49
/// ```
///
/// It has been wrong twice, in opposite directions, and both times silently.
/// It was **42** until the padding came out of [`crate::Hello`], which took it
/// to 29 — every one of those in the header, from a first message's `seq == 0`
/// and `kind == 0`. Then the padded ping arrived and the derivation behind it
/// was still only looking at a hello, so 29 stood while the real figure was 49.
/// Nothing failed, because at 2400 bit/s a 49-bit run is 20.4 ms and the window
/// is 25 ms — the margin absorbed it. What it broke was
/// [`MIN_USABLE_BIT_PERIOD_US`], which is derived from this and told callers
/// that 1200 bit/s was safe when it is not.
///
/// Getting this down means attacking the payload, not the header: a clock that
/// says "unset" as something other than zero would take out 32 of the 49. The
/// general answer is to stop sending long runs at all — whitening the frame
/// against a fixed pattern before it goes out — and that is a change both ends
/// make together.
pub const MAX_LEVEL_RUN_BITS: u32 = 49;

/// The slowest bit period at which a worst-case frame still fits the window.
///
/// 653 µs, so about **1531 bit/s**. Below that the run outlasts
/// [`MAX_IDLE_GAP_US`] and no window setting can help — the peripheral cannot
/// express a longer one.
///
/// **The floor moves whenever [`MAX_LEVEL_RUN_BITS`] does, and it has moved a
/// long way.** It was 761 µs (~1313 bit/s) while [`crate::Hello`] was
/// NUL-padded; 1103 µs (~906 bit/s) once that padding came out; and 653 µs now
/// that the padded ping is counted, which is the message the surveys actually
/// send. 1200 bit/s sat above the floor under the middle figure and sits below
/// it under this one — a survey run there would have truncated every ping while
/// [`truncates_worst_case`] called the rate usable.
pub const MIN_USABLE_BIT_PERIOD_US: u32 = MAX_IDLE_GAP_US / MAX_LEVEL_RUN_BITS;

/// Whether a worst-case frame would be cut short at this bit period.
///
/// **A separate failure from the one [`idle_gap`] fixed, at a different rate.**
/// Above ~533 µs/bit the *request* is clamped, which the hardware accepts; above
/// ~761 µs/bit the clamped window is shorter than the frame's own longest pulse,
/// so the capture ends mid-frame and the result is a CRC failure or a fragment.
///
/// Callers that let a person choose the rate should say so before they do —
/// nothing downstream can tell this apart from a bad antenna.
pub fn truncates_worst_case(bit_period_us: u32) -> bool {
    bit_period_us > MIN_USABLE_BIT_PERIOD_US
}

/// Slice a pulse train into bits at a fixed period.
///
/// Each pulse is rounded to a whole number of bit periods and contributes that
/// many bits at its own level. **Rounding rather than dividing matters**: a real
/// receiver's slicer does not sit centred, and measured captures show every
/// carrier-on period running ~95 µs short and every off period ~95 µs long at a
/// 500 µs bit period — a fifth of a bit, consistent at every run length. The
/// sum of each pair is right, so rounding to nearest absorbs it and dividing
/// would not.
///
/// Returns `None` when most pulses do not fit the assumed period, which means
/// the rate is wrong rather than the signal bad. A confidently wrong decode is
/// worse than an admitted unknown.
pub fn to_bits(pulses: &[(bool, u32)], bit_period_us: u32, out: &mut [bool]) -> Option<usize> {
    to_bits_inner(pulses.iter().copied(), bit_period_us, out, true)
}

/// The same, without refusing a capture whose pulses mostly do not fit.
///
/// **For callers that validate with a CRC.** The consistency check exists to
/// stop a *printed* decode being confidently wrong when the rate is unknown.
/// A receiver whose idle noise outnumbers the signal fails that check on every
/// capture even when a perfectly good frame is sitting inside it — measured on
/// the panel, whose RX470-4 chatters at ~250 pulses per 200 ms, so a burst of
/// 180 signal pulses is always the minority.
///
/// Dropping the check is safe there precisely because nothing is believed until
/// the sync word is found *and* the CRC passes; noise cannot fake both.
pub fn to_bits_lenient(
    pulses: &[(bool, u32)],
    bit_period_us: u32,
    out: &mut [bool],
) -> Option<usize> {
    to_bits_inner(pulses.iter().copied(), bit_period_us, out, false)
}

/// The same, from an iterator rather than a slice.
///
/// **So a caller with pulses in another shape need not materialise them.** The
/// panel's radio hands over RMT symbols -- one `u32` carrying two pulses -- and
/// expanding those into a slice of `(bool, u32)` costs four times the memory
/// and a full copy, on the one thread that must not be busy. This crate is
/// `no_std` and cannot name the HAL's symbol type, but it does not need to: it
/// only needs something that yields pulses in order.
///
/// The gate has always decoded straight from its symbols, using its own copy of
/// this algorithm. This is the seam that lets both ends share one.
pub fn to_bits_from<I>(pulses: I, bit_period_us: u32, out: &mut [bool]) -> Option<usize>
where
    I: Iterator<Item = (bool, u32)>,
{
    to_bits_inner(pulses, bit_period_us, out, true)
}

/// As [`to_bits_from`], without refusing a capture whose pulses mostly do not
/// fit -- see [`to_bits_lenient`].
pub fn to_bits_lenient_from<I>(pulses: I, bit_period_us: u32, out: &mut [bool]) -> Option<usize>
where
    I: Iterator<Item = (bool, u32)>,
{
    to_bits_inner(pulses, bit_period_us, out, false)
}

fn to_bits_inner<I>(
    pulses: I,
    bit_period_us: u32,
    out: &mut [bool],
    require_consistency: bool,
) -> Option<usize>
where
    I: Iterator<Item = (bool, u32)>,
{
    if bit_period_us == 0 {
        return None;
    }
    let half = bit_period_us / 2;
    let mut written = 0usize;
    let mut usable = 0usize;
    let mut ragged = 0usize;

    let floor = noise_floor_for(bit_period_us);
    for (level, duration_us) in pulses {
        if duration_us < floor {
            continue;
        }
        let count = (duration_us + half) / bit_period_us;
        if count == 0 {
            ragged += 1;
            continue;
        }
        // **A run longer than any frame can hold is not data**, so it counts
        // against the capture rather than for it. It is an idle gap, a receiver
        // that stopped keying, or the wrong bit period assumed -- at a rate ten
        // times too fast every real pulse claims ten times the bits.
        //
        // The bound is [`MAX_LEVEL_RUN_BITS`] rather than a bare 64. The 64 was
        // unrelated to the protocol and had drifted into being nearly wrong: the
        // comment justifying it said the worst run measured was 25, which was
        // true of a hello and never of a padded ping, whose worst is 49.
        //
        // **And it is counted, not trimmed in silence.** Truncating a run to fit
        // produces bytes that decode to confident nonsense; a rate below about
        // 300 bit/s, which this console accepts, did exactly that. Classifying
        // it as ragged puts it in front of the consistency check below, which is
        // the difference between a wrong answer and no answer.
        let over_long = count > MAX_LEVEL_RUN_BITS;
        if over_long || duration_us.abs_diff(count * bit_period_us) > bit_period_us / 3 {
            ragged += 1;
        } else {
            usable += 1;
        }
        for _ in 0..count.min(MAX_LEVEL_RUN_BITS) {
            if written == out.len() {
                break;
            }
            out[written] = level;
            written += 1;
        }
    }

    if written == 0 || (require_consistency && ragged > usable) {
        return None;
    }
    Some(written)
}

/// The most bit errors a sync-word match may carry, out of the sixteen.
///
/// **Bounded from both sides, and the bounds are countable.** Below it a
/// marginal signal loses frames whose payload is perfectly good, because one
/// nicked bit in the sync word rejects the whole capture. Above it the pattern
/// starts matching noise: the number of sixteen-bit strings within `t` errors is
/// the sum of `C(16, k)` for `k` up to `t`, so tolerating 2 accepts 137 of
/// 65536 — 0.21 % of bit positions — where tolerating 3 accepts 697, or 1.06 %.
/// Across the ~700 bit positions of a capture that is the difference between
/// roughly one spurious candidate and roughly seven.
///
/// Nothing the receiver legitimately produces comes near. The preamble is 6
/// errors from `2D D4` at its closer phase and 10 at the other, and a slicer
/// stuck through a fade — all zeros or all ones — is 8 away, `2D D4` having a
/// popcount of exactly 8. No shift of the sync word against itself lands within
/// 2 either, so one transmission cannot lock onto its own tail.
///
/// The captures of 2026-08-19 say what this is worth, and it is less than was
/// first claimed: of gate 1's frames that carried an intact payload but never
/// locked, the sync word was within 2 errors in 3 of 18 at the range limit and
/// 6 of 45 walking. The rest were destroyed outright rather than nicked — the
/// commonest distance was 8, which is what uncorrelated bits score. This
/// recovers the shallow tail of that distribution and nothing more.
pub const SYNC_TOLERANCE: u32 = 2;

/// Find the sync word in the bit stream; returns the bit index just after it.
///
/// **Byte alignment is meaningless until this succeeds.** A capture starts
/// wherever the receiver's AGC settled, so `55 55 2D D4` on the air arrives as
/// `AA AA 5B A9` — the same bits, one position over. Searching packed *bytes*
/// for the sync word therefore misses it seven times in eight, and that failure
/// is indistinguishable from a receiver that never heard the sync at all.
///
/// **It correlates rather than compares**, which is the part that took a
/// measurement to justify. An exact sixteen-bit match throws away a frame for a
/// single bad bit in the one field that is pure overhead, and the payload behind
/// it may be flawless. Scoring every position by how many bits disagree and
/// taking the best is what a hardware correlator does, and it costs one pass
/// over a few hundred bools.
///
/// The rule is **the earliest position with the fewest errors**. Fewest, because
/// a close match is far likelier to be the sync word than a loose one; earliest,
/// because the sync word precedes the frame and a later candidate would cut into
/// the payload. Scanning left to right and replacing the best only on a strictly
/// lower count gives both without a second comparison.
pub fn find_sync(bits: &[bool]) -> Option<usize> {
    let mut pattern = [false; 16];
    for (index, slot) in pattern.iter_mut().enumerate() {
        let byte = OOK_SYNC[index / 8];
        *slot = (byte >> (7 - (index % 8))) & 1 == 1;
    }
    if bits.len() < pattern.len() {
        return None;
    }

    // `Option<(bit index, errors)>` rather than a sentinel count, so "nothing
    // matched yet" is a state the type carries instead of a magic number that
    // has to stay above the tolerance.
    let mut best: Option<(usize, u32)> = None;

    for at in 0..=bits.len() - pattern.len() {
        let errors = disagreements(&bits[at..at + pattern.len()], &pattern);

        // A perfect match ends the search rather than joining the candidates.
        // Nothing later can score lower, and every earlier position has already
        // been tried, so this *is* the earliest fewest-errors answer — the exit
        // is an optimisation of the rule, not an exception to it. It also keeps
        // a clean frame on exactly the path it took before this function
        // learned to tolerate anything.
        if errors == 0 {
            return Some(at + pattern.len());
        }
        if errors > SYNC_TOLERANCE {
            continue;
        }
        match best {
            // Strictly lower, never equal: an equal score later is a worse
            // answer, because it sits further into the frame.
            Some((_, fewest)) if errors >= fewest => continue,
            _ => best = Some((at, errors)),
        }
    }

    match best {
        Some((at, _)) => Some(at + pattern.len()),
        None => None,
    }
}

/// How many of two equal-length bit runs disagree — a Hamming distance.
///
/// This is the popcount of an XOR written out longhand. Packing the bits to use
/// a real `count_ones` would cost more than it saves at sixteen of them, and the
/// slice comes in as `bool`s because that is what the slicer produces.
///
/// No early exit once the count passes the tolerance: the caller looks at every
/// position anyway, and at sixteen comparisons a branch per bit costs more than
/// the comparisons it skips.
/// How many sync candidates a caller should be prepared to try.
///
/// Eight, because the cost is bounded and the benefit is not linear: the true
/// sync is nearly always in the first two or three, and the rest exist for the
/// captures where noise happens to score better than the real thing.
pub const SYNC_CANDIDATES: usize = 8;

/// Every plausible start, best first, for a caller that can check its answer.
///
/// **[`find_sync`] has to guess and this does not.** It returns the earliest
/// fewest-errors position because that is the best a function with no way to
/// verify itself can do — but a near-match in noise ahead of the real sync
/// scores just as well, wins on being earlier, and the frame is then sliced one
/// or two bits off the byte grid. What comes out is not garbage: it is the real
/// frame with every byte shifted, which reads as thorough corruption and is
/// discarded. That failure was measured on this project and named "sync phase,
/// not corruption".
///
/// A caller holding a CRC does not have to guess. This hands it the candidates
/// in the order worth trying and lets the check decide, which turns an
/// irrecoverable miss into one more comparison.
///
/// Fills `out` with bit offsets *after* the sync word — the same convention
/// [`find_sync`] returns — and gives back how many it wrote. Ordered by errors
/// first and position second, so a caller that stops at the first success stops
/// as early as possible.
pub fn sync_candidates(bits: &[bool], out: &mut [usize]) -> usize {
    let mut pattern = [false; 16];
    for (index, slot) in pattern.iter_mut().enumerate() {
        let byte = OOK_SYNC[index / 8];
        *slot = (byte >> (7 - (index % 8))) & 1 == 1;
    }
    if bits.len() < pattern.len() || out.is_empty() {
        return 0;
    }

    // Insertion into a fixed array rather than collect-and-sort: this is `no_std`
    // and runs on a part with 2 KB of RAM. `out.len()` is small enough that the
    // shifting costs less than the allocation would.
    let mut scores = [u32::MAX; 16];
    let limit = out.len().min(scores.len());
    let mut held = 0;

    for at in 0..=bits.len() - pattern.len() {
        let errors = disagreements(&bits[at..at + pattern.len()], &pattern);
        if errors > SYNC_TOLERANCE {
            continue;
        }
        // Strictly greater, so an equal score already held keeps its place and
        // earlier positions stay ahead of later ones.
        let mut slot = held;
        while slot > 0 && scores[slot - 1] > errors {
            slot -= 1;
        }
        if slot >= limit {
            continue;
        }
        let last = held.min(limit - 1);
        let mut shift = last;
        while shift > slot {
            scores[shift] = scores[shift - 1];
            out[shift] = out[shift - 1];
            shift -= 1;
        }
        scores[slot] = errors;
        out[slot] = at + pattern.len();
        if held < limit {
            held += 1;
        }
    }
    held
}

fn disagreements(window: &[bool], pattern: &[bool]) -> u32 {
    let mut errors = 0;
    for (seen, expected) in window.iter().zip(pattern.iter()) {
        if seen != expected {
            errors += 1;
        }
    }
    errors
}

/// Pack bits into bytes, most significant bit first.
///
/// A trailing partial byte is dropped rather than padded: a padded byte looks
/// like data that arrived.
pub fn to_bytes(bits: &[bool], out: &mut [u8]) -> usize {
    let mut written = 0usize;
    for chunk in bits.chunks_exact(8) {
        if written == out.len() {
            break;
        }
        out[written] = chunk.iter().fold(0u8, |acc, &bit| (acc << 1) | u8::from(bit));
        written += 1;
    }
    written
}

/// Where a frame starts in `bytes`, and how long it claims to be.
///
/// Only useful once the header's length field is readable, which is why this
/// takes already-aligned bytes. Returns `None` if there is not enough for a
/// header.
pub fn frame_extent(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < HEADER_LEN {
        return None;
    }
    Some(HEADER_LEN + bytes[7] as usize + crate::CRC_LEN)
}

// --- one capture, start to finish --------------------------------------------

/// How many pulses above the noise floor make a capture worth decoding.
///
/// Below this it is the slicer twitching, not a transmission. Without a floor
/// the panel would attempt a decode many times a second and log each failure.
///
/// **Here rather than in `src/ook433`, where it started,** so that a workstation
/// decoding a recording of the same air -- `tools/sdr433` -- turns away exactly
/// the captures the panel and the relays turn away. The gate still holds a copy
/// of its own in `src/gate/src/listen.rs`, with the same value.
pub const MIN_SIGNAL_PULSES: usize = 16;

/// Bits a receiver keeps from one capture.
///
/// **Sized from what can actually be consumed, not from the pulse count.** It
/// was `CAPTURE_SYMBOLS * 2 * 8` in `src/ook433` -- one byte per bool, 22,400
/// of them, 21.9 KB -- on the assumption that every pulse might carry 8 bits.
/// What happens to those bits is the check that was missing: [`sync_candidates`]
/// picks a start, then [`to_bytes`] fills [`CAPTURE_BYTES`], which can consume
/// **2,336 bits**. Every bit past that was allocated and never read.
///
/// The one thing a larger buffer buys is somewhere for the sync search to hunt
/// *before* the frame, so this keeps the payload's worth twice over: once for
/// the frame, once for whatever leading noise the AGC produced ahead of it.
/// 4,672 bits against 22,400 -- **17.3 KB back on a panel with 51 KB free**.
///
/// **A size that changes what decodes**, which is why it lives beside the
/// decoder rather than beside the allocation: [`to_bits_from`] stops writing
/// when its buffer is full, so a capture longer than this is decoded from its
/// first 4,672 bits only. A host tool that gave itself a bigger buffer would
/// read frames the panel cannot.
pub const CAPTURE_BITS: usize = (2 * crate::MAX_FRAME + crate::OOK_PREAMBLE_MAX) * 8 * 2;

/// Bytes assembled from one capture after its sync word.
///
/// Two frames plus a preamble. [`to_bytes`] fills until this is full, and a
/// capture can hold more than one frame's worth of bits -- a late sync, a
/// trailing frame, or noise sliced into bytes -- so a buffer cut to one frame
/// truncates exactly when the interesting case happens. Sized from the
/// constants rather than a magic +16.
pub const CAPTURE_BYTES: usize = 2 * crate::MAX_FRAME + crate::OOK_PREAMBLE_MAX;

/// What one capture turned out to be, named by the stage it stopped at.
///
/// **One variant per place the pipeline can give up**, in the order it gets
/// there, because "nothing was sent" and "something was sent and could not be
/// read" call for opposite fixes -- one says the receiver was not listening, the
/// other that the signal was unreadable. `src/ook433` counts these into its
/// `TOO_WEAK` .. `FRAMED` counters; `tools/sdr433` prints them as reasons.
///
/// `#[derive(...)]` asks the compiler to write the obvious implementations of
/// those traits: `Debug` for `{:?}` printing, `Clone, Copy` so an outcome is
/// passed around by value like an integer, `PartialEq, Eq` so a test can
/// `assert_eq!` against one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Fewer than [`MIN_SIGNAL_PULSES`] pulses at or above the noise floor:
    /// the receiver twitching, not a transmission. `strong` is how many there
    /// were.
    TooWeak { strong: usize },
    /// The pulses mostly do not fit the bit period -- see [`to_bits`].
    NoBitPeriod,
    /// No sync word within [`SYNC_TOLERANCE`] anywhere in the capture.
    NoSync,
    /// A sync word, but every candidate's header claimed more bytes than the
    /// capture went on to hold: a transmission that stopped, or a capture that
    /// ended, before its frame did.
    ///
    /// **The devices count this as [`Outcome::NoSync`]**, and always have: the
    /// loop this came from only distinguished "framed" from "not framed". It is
    /// separate here because a reader of a log can use the difference.
    CutShort,
    /// At least one candidate held a whole frame by its own length field, and
    /// none of them passed its CRC.
    BadCrc,
    /// A frame that passed its CRC: the first `length` bytes of the byte
    /// buffer the caller passed in.
    ///
    /// `rank` is which sync candidate it came from. Zero is what [`find_sync`]
    /// would have answered; above zero is a frame the single-answer search would
    /// have sliced off the byte grid and lost.
    ///
    /// `bits_after` is how many bits the capture went on to hold after the
    /// frame's last byte: the transmitter's four-bit postamble, less the final
    /// low that runs into the idle gap, plus whatever the receiver heard before
    /// that gap closed the capture. **Nothing on a device reads it.** A host
    /// tool that rebuilds a capture from a recording reads it as a check on the
    /// rebuild: a frame that passed its CRC but does not end where the capture
    /// ends was put together from pieces at the wrong spacing, and passed by
    /// luck. See `tools/sdr433/src/stitch.rs`.
    Frame { length: usize, rank: usize, bits_after: usize },
}

/// Decode one capture: slice it, find every plausible sync, keep the first
/// candidate whose frame passes its CRC.
///
/// **The receive pipeline the panel and the relays run, whole, in one place.**
/// It lived in `src/ook433`, which is ESP-IDF code and so cannot be built on a
/// workstation; a host tool that wanted to decode the same air would have had to
/// copy it, and this project has paid for every copy of a decoder it ever made
/// -- `find_sync`, `to_bits` and the copy count each drifted that way. So the
/// decisions live here and `ook433` keeps only the hardware: the RMT symbols,
/// turned into pulses, and the counters.
///
/// `pulses` is the capture as `(level, microseconds)` pairs, in order. It has
/// to be `Clone` because it is walked twice -- once to count the strong pulses,
/// once to slice -- and cloning an *iterator* copies its position, not the
/// data under it, so a view over RMT symbols stays a view.
///
/// `bits` and `bytes` are the caller's scratch, so nothing here allocates; size
/// them [`CAPTURE_BITS`] and [`CAPTURE_BYTES`] to decode what the devices
/// decode. On [`Outcome::Frame`] the frame is `bytes[..length]`.
///
/// `on_first_candidate` is handed the bytes the *best* sync candidate gives,
/// before anything is checked, once per capture that reaches that far. It is
/// where the panel's raw dump hooks in (`raw433 on`), which prints that
/// candidate whether it decodes or not; a caller with no use for it passes
/// `|_| {}`, a closure that ignores its argument. `F: FnMut(&[u8])` means "any
/// function or closure that can be called with a byte slice, and may change
/// what it captured when it is" -- the `Mut` is what allows the latter.
///
/// **Every plausible start, and let the CRC pick.** [`find_sync`] has to commit
/// to one answer because it has no way to check itself, and at the range limit
/// that is the wrong shape: a near-match in the noise ahead of a frame whose
/// own sync word is nicked scores just as well and wins on being earlier. The
/// frame is then sliced one or two bits off the byte grid, which does not look
/// like a two-bit miss -- it looks like every byte is wrong, so it is thrown
/// away as corruption. This walks [`sync_candidates`] best-first and keeps the
/// first that checks out. A clean frame still decodes on the first one; the
/// extra work only happens on captures that used to be discarded outright.
///
/// **Strict slicing**, as the gate is: a capture whose pulses mostly do not fit
/// the period is refused rather than sliced into plausible-looking bytes for the
/// CRC to reject later, because a false sync inside that garbage can mask a real
/// frame further along the same capture.
pub fn decode_capture<I, F>(
    pulses: I,
    bit_period_us: u32,
    bits: &mut [bool],
    bytes: &mut [u8],
    mut on_first_candidate: F,
) -> Outcome
where
    I: Iterator<Item = (bool, u32)> + Clone,
    F: FnMut(&[u8]),
{
    // Two walks over a view, not two passes over a buffer that had to be built
    // first. `pulses.clone()` is the first walk; the second consumes `pulses`
    // itself, in `to_bits_from` below.
    let floor = noise_floor_for(bit_period_us);
    let mut strong = 0usize;
    for (_, duration_us) in pulses.clone() {
        if duration_us >= floor {
            strong += 1;
        }
    }
    if strong < MIN_SIGNAL_PULSES {
        return Outcome::TooWeak { strong };
    }

    let Some(bit_count) = to_bits_from(pulses, bit_period_us, bits) else {
        return Outcome::NoBitPeriod;
    };

    let mut offsets = [0usize; SYNC_CANDIDATES];
    let held = sync_candidates(&bits[..bit_count], &mut offsets);
    if held == 0 {
        return Outcome::NoSync;
    }

    // Whether any candidate held a whole frame by its own length field. It
    // decides which failure to report if none of them verifies.
    let mut framed_but_unchecked = false;
    for (rank, &after) in offsets[..held].iter().enumerate() {
        let byte_count = to_bytes(&bits[after..bit_count], bytes);
        if rank == 0 {
            on_first_candidate(&bytes[..byte_count]);
        }
        let Some(extent) = frame_extent(&bytes[..byte_count]) else {
            continue;
        };
        if extent > byte_count {
            continue;
        }
        framed_but_unchecked = true;
        // The CRC is the whole point of trying more than one start, so it is
        // checked here rather than left to the caller. A candidate that frames
        // but does not verify is exactly the wrong-phase case.
        if crate::decode(&bytes[..extent]).is_err() {
            continue;
        }
        // The bits left over once the frame is taken. It cannot go below zero:
        // `to_bytes` only fills whole bytes from the bits after `after`, and
        // `extent` is no more than it filled, so the frame's bits all came out
        // of `bit_count - after`.
        let bits_after = (bit_count - after) - extent * 8;
        return Outcome::Frame { length: extent, rank, bits_after };
    }

    // Nothing verified. A capture that framed but failed its check is a
    // different fault from one that never framed at all.
    match framed_but_unchecked {
        true => Outcome::BadCrc,
        false => Outcome::CutShort,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        decode, encode, fill_pattern, kind, wrap_ook, Hello, Ping, HELLO_MAX, MAX_FRAME,
        OOK_PREAMBLE_BYTE, OOK_PREAMBLE_MAX, PING_PADDING_MAX,
    };

    /// The sender every test frame here claims to come from.
    ///
    /// **Invented, not a board's.** Machine ids belong in the gitignored
    /// `devices.list` and nowhere else, and this is the placeholder
    /// `tools/sdr433`'s tests use. Its high byte, `0x12`, ends in a single zero
    /// bit, as the real id that used to stand here did, so the runs of zeros it
    /// sits beside in a header -- what the run-length tests below measure --
    /// are the same length either way.
    const MACHINE_ID: u32 = 0x1234_ABCD;

    /// The bias measured on a real capture: carrier-on short, off long, by the
    /// same amount at every run length.
    fn with_slicer_bias(bits: &[bool], period: u32, bias: u32) -> Vec<(bool, u32)> {
        let mut pulses = Vec::new();
        for &bit in bits {
            let last = pulses.last_mut();
            match last {
                Some((level, duration)) if *level == bit => *duration += period,
                _ => pulses.push((bit, period)),
            }
        }
        pulses
            .into_iter()
            .map(|(level, duration)| {
                if level {
                    (level, duration - bias)
                } else {
                    (level, duration + bias)
                }
            })
            .collect()
    }

    fn bits_of(bytes: &[u8]) -> Vec<bool> {
        bytes
            .iter()
            .flat_map(|byte| (0..8).rev().map(move |index| (byte >> index) & 1 == 1))
            .collect()
    }

    #[test]
    fn slicer_bias_does_not_break_the_decode() {
        // Exactly what the bench measured: 500 us bit period, 95 us of bias.
        let sent = [0x55, 0x55, 0x2D, 0xD4, 0xDE, 0xAD, 0xBE, 0xEF];
        let pulses = with_slicer_bias(&bits_of(&sent), 500, 95);

        let mut bits = [false; 256];
        let count = to_bits(&pulses, 500, &mut bits).expect("should decode");
        let after = find_sync(&bits[..count]).expect("sync should be found");

        let mut bytes = [0u8; 32];
        let written = to_bytes(&bits[after..count], &mut bytes);
        assert_eq!(&bytes[..written], &[0xDE, 0xAD, 0xBE, 0xEF]);
    }

    #[test]
    fn sync_is_found_at_any_bit_offset() {
        // The case that byte-level searching gets wrong seven times in eight.
        for offset in 0..8 {
            let mut bits = vec![false; offset];
            bits.extend(bits_of(&[0x55, 0x2D, 0xD4, 0x12, 0x34]));
            let after = find_sync(&bits).expect("sync should be found at any offset");
            let mut bytes = [0u8; 8];
            let written = to_bytes(&bits[after..], &mut bytes);
            assert_eq!(&bytes[..written], &[0x12, 0x34], "offset {offset}");
        }
    }

    /// Damage the sync word and nothing else, `count` bits in.
    ///
    /// The payload is left alone deliberately: the whole point of tolerating
    /// errors is that a nicked sync word says nothing about the bytes behind it.
    fn with_damaged_sync(count: usize) -> Vec<bool> {
        let mut bits = bits_of(&[0x55, 0x2D, 0xD4, 0x12, 0x34]);
        for index in 0..count {
            // Spread the damage across both sync bytes rather than clustering
            // it, so this is a Hamming distance and not a truncation.
            let at = 8 + index * 3;
            bits[at] = !bits[at];
        }
        bits
    }

    #[test]
    fn a_nicked_sync_word_still_locks() {
        // The frame this exists for: two bad bits in the sixteen of pure
        // overhead, and a payload that arrived perfectly.
        for damage in 0..=SYNC_TOLERANCE as usize {
            let bits = with_damaged_sync(damage);
            // `expect` takes a value, not a format string, so the count goes in
            // the assertion below where it can actually be interpolated.
            let Some(after) = find_sync(&bits) else {
                panic!("should lock through {damage} bad bits");
            };
            let mut bytes = [0u8; 8];
            let written = to_bytes(&bits[after..], &mut bytes);
            assert_eq!(&bytes[..written], &[0x12, 0x34], "{damage} bits of damage");
        }
    }

    #[test]
    fn candidates_offer_the_real_sync_when_a_decoy_wins_on_position() {
        // The measured failure, reconstructed. `find_sync` short-circuits on an
        // exact match, so a decoy cannot beat an intact sync word -- the case
        // that actually bites is a frame arriving at the range limit with its
        // *own* sync nicked, and a near-match in the noise ahead of it scoring
        // just as well. Equal errors, so the earlier one wins, and the frame is
        // then sliced off the byte grid: not garbage, the real bytes shifted,
        // which reads as thorough corruption and is discarded.
        let mut decoy = bits_of(&[0x2D, 0xD4]);
        decoy[3] = !decoy[3];
        decoy[11] = !decoy[11];

        let mut real = bits_of(&[0x2D, 0xD4]);
        real[2] = !real[2];
        real[9] = !real[9];

        let mut bits = decoy;
        bits.extend(bits_of(&[0x55]));
        let sync_at = bits.len();
        bits.extend(real);
        bits.extend(bits_of(&[0x12, 0x34]));

        // `find_sync` takes the decoy, because it is equally good and earlier.
        let guessed = find_sync(&bits).expect("the decoy is within tolerance");
        assert_ne!(guessed, sync_at + 16, "the decoy should capture the lock");

        // The candidate list carries both, and one of them is right.
        let mut offsets = [0usize; SYNC_CANDIDATES];
        let held = sync_candidates(&bits, &mut offsets);
        assert!(held >= 2, "both the decoy and the real sync should be offered");

        let recovered = offsets[..held].iter().any(|&after| {
            let mut bytes = [0u8; 8];
            let written = to_bytes(&bits[after..], &mut bytes);
            written >= 2 && bytes[..2] == [0x12, 0x34]
        });
        assert!(recovered, "a caller that can check its answer should find the frame");
    }

    #[test]
    fn candidates_are_ordered_best_first() {
        // An exact match anywhere must be offered before any nicked one, so a
        // caller that stops at its first success stops as early as it can.
        let mut bits = bits_of(&[0x2D, 0xD4]);
        bits[3] = !bits[3];
        bits.extend(bits_of(&[0x2D, 0xD4, 0x12, 0x34]));

        let mut offsets = [0usize; SYNC_CANDIDATES];
        let held = sync_candidates(&bits, &mut offsets);
        assert!(held >= 2);

        let mut bytes = [0u8; 8];
        let written = to_bytes(&bits[offsets[0]..], &mut bytes);
        assert_eq!(&bytes[..written.min(2)], &[0x12, 0x34], "the exact match should come first");
    }

    #[test]
    fn candidates_agree_with_find_sync_on_a_clean_frame() {
        // Nothing changes for traffic that was already decoding: the first
        // candidate is exactly what the single-answer function returns.
        let bits = bits_of(&[0x55, 0x55, 0x2D, 0xD4, 0xDE, 0xAD]);
        let mut offsets = [0usize; SYNC_CANDIDATES];
        let held = sync_candidates(&bits, &mut offsets);
        assert!(held >= 1);
        assert_eq!(Some(offsets[0]), find_sync(&bits));
    }

    #[test]
    fn candidates_refuse_a_destroyed_sync_word_too() {
        // The tolerance is the same one `find_sync` applies; this widens the
        // search, it does not lower the bar.
        let mut offsets = [0usize; SYNC_CANDIDATES];
        assert_eq!(sync_candidates(&with_damaged_sync(5), &mut offsets), 0);
    }

    #[test]
    fn a_destroyed_sync_word_is_refused() {
        // Five errors is not a nicked sync word, it is a different sixteen bits.
        // Accepting it would be guessing, and the CRC would pay for the guess.
        assert!(find_sync(&with_damaged_sync(5)).is_none());
    }

    #[test]
    fn an_exact_match_beats_a_nicked_one_ahead_of_it() {
        // A close-but-imperfect candidate in the noise before the preamble must
        // not capture the lock when the real sync word is intact further on.
        // This is the failure the tolerance could have introduced.
        let mut bits = bits_of(&[0x2C]); // one bit off the sync word's first byte
        bits.extend(bits_of(&[0xD4]));
        let lure = bits.len();
        bits.extend(bits_of(&[0x55, 0x2D, 0xD4, 0x12, 0x34]));

        let after = find_sync(&bits).expect("the intact sync word should win");
        assert!(after > lure, "locked onto the lure at {lure}, not the sync word");
        let mut bytes = [0u8; 8];
        let written = to_bytes(&bits[after..], &mut bytes);
        assert_eq!(&bytes[..written], &[0x12, 0x34]);
    }

    /// **A run too long to be a frame is refused, not trimmed to fit.**
    ///
    /// The old bound was a bare 64 bits with no relation to the protocol, and it
    /// truncated in silence — the capture decoded to whatever the trimmed run
    /// happened to spell. That is the failure this codebase treats as worse than
    /// admitting the rate is unknown, because a wrong answer is indistinguishable
    /// from a right one downstream.
    #[test]
    fn a_run_longer_than_any_frame_is_refused_rather_than_trimmed() {
        // Pulses claiming far more bits than MAX_LEVEL_RUN_BITS, which is what a
        // rate set ten times too fast makes of ordinary ones. The rule is that
        // *most* pulses must fit the period, so the capture has to be mostly
        // these before it is refused -- one stray long pulse is a gap, not a
        // wrong rate.
        let absurd = (MAX_LEVEL_RUN_BITS + 40) * 500;
        let pulses = [
            (true, absurd),
            (false, absurd),
            (true, absurd),
            (false, 500),
        ];

        let mut bits = [false; 512];
        assert!(
            to_bits(&pulses, 500, &mut bits).is_none(),
            "a capture that is mostly impossible runs has to be refused"
        );

        // The bound still holds where the capture is otherwise sound: the run is
        // clamped rather than allowed to flood the buffer.
        let mut long = vec![(true, absurd)];
        long.extend(core::iter::repeat((false, 500)).take(4));
        long.extend(core::iter::repeat((true, 500)).take(4));
        let mut bits = [false; 512];
        match to_bits(&long, 500, &mut bits) {
            Some(written) => assert!(
                written <= MAX_LEVEL_RUN_BITS as usize + 8,
                "one over-long pulse contributed {written} bits"
            ),
            None => {} // refusing outright is also acceptable here
        }
    }

    #[test]
    fn a_wrong_bit_rate_is_refused_rather_than_guessed() {
        let pulses = with_slicer_bias(&bits_of(&[0x2D, 0xD4]), 500, 0);
        let mut bits = [false; 256];
        // Far too slow: every real pulse rounds to zero periods.
        assert!(to_bits(&pulses, 1300, &mut bits).is_none());
    }

    /// **A rate that is merely a bit off is not detected, and cannot be.**
    ///
    /// The tolerance here is ±1/3 of a bit, and it has to be that wide: the
    /// measured slicer bias is 95 µs on a 500 µs bit, or 19 %. A rate 25 % out
    /// therefore still rounds every pulse to a whole number of periods and
    /// decodes to *something* — wrong bytes, confidently produced.
    ///
    /// So this is a real limit rather than an oversight, and it is why `raw`
    /// exists: pulse widths show the true period, where decoded bytes cannot.
    #[test]
    fn a_near_miss_rate_still_decodes_and_that_is_a_known_limit() {
        let pulses = with_slicer_bias(&bits_of(&[0x2D, 0xD4]), 500, 0);
        let mut bits = [false; 256];
        assert!(to_bits(&pulses, 375, &mut bits).is_some());
    }

    #[test]
    fn noise_is_dropped_rather_than_decoded() {
        let mut pulses = vec![(true, 3), (false, 5), (true, 2)];
        pulses.extend(with_slicer_bias(&bits_of(&[0xF0]), 500, 0));
        let mut bits = [false; 64];
        let count = to_bits(&pulses, 500, &mut bits).expect("should decode");
        assert_eq!(&bits[..count], &[true, true, true, true, false, false, false, false]);
    }

    /// **Every message type, through the whole chain.**
    ///
    /// Each kind carries a different payload shape -- fixed-width readings, a
    /// signed centi-degree temperature, a 20-byte hello, free text -- and the
    /// lengths are what the decoder keys on. A round trip that only ever tests
    /// one kind proves the length field works for one length.
    #[test]
    fn every_message_type_survives_the_air() {
        let hello = Hello {
            version: "0.9.6",
            machine: "esp32c3",
            lifetime_messages: 86_400,
        };
        let mut hello_payload = [0u8; HELLO_MAX];
        let hello_len = hello.write(&mut hello_payload);
        let hello_payload = &hello_payload[..hello_len];

        let cases: [(u8, &[u8]); 7] = [
            (kind::HELLO, hello_payload),
            (kind::BATTERY, &[0xF4, 0x04, 0x8C, 0x0D, 0x62, 0x13]),
            (kind::MOISTURE, &[0xDB, 0x02, 0x1E, 0x0A, 0x26, 0x02]),
            (kind::TEMPERATURE_VOLTS, &[0x2C, 0x01, 0x00, 0x00, 0x00, 0x00]),
            (kind::TEMPERATURE, &[0x94, 0x08]),
            (kind::PANEL, &[]),
            (kind::FAULT, b"pack 1268 mV outside 1500-5600, not calibrated"),
        ];

        for (message_kind, payload) in cases {
            let mut frame = [0u8; MAX_FRAME];
            let written = encode(MACHINE_ID, 7, message_kind, payload, &mut frame)
                .unwrap_or_else(|| panic!("kind {message_kind} should encode"));

            let mut wrapped = [0u8; MAX_FRAME + OOK_PREAMBLE_MAX + 2];
            let total = wrap_ook(&frame[..written], 8, &mut wrapped)
                .unwrap_or_else(|| panic!("kind {message_kind} should wrap"));

            // On the air, with the slicer bias the bench measured, plus the
            // postamble the transmitter appends so the last bit has an edge.
            let mut bits = bits_of(&wrapped[..total]);
            bits.extend_from_slice(&[true, false, true, false]);
            let pulses = with_slicer_bias(&bits, 500, 95);

            let mut recovered_bits = vec![false; pulses.len() * 8 + 64];
            let count = to_bits(&pulses, 500, &mut recovered_bits)
                .unwrap_or_else(|| panic!("kind {message_kind} should slice"));
            let after = find_sync(&recovered_bits[..count])
                .unwrap_or_else(|| panic!("kind {message_kind} should sync"));

            let mut bytes = [0u8; MAX_FRAME + 8];
            let got = to_bytes(&recovered_bits[after..count], &mut bytes);

            let extent = frame_extent(&bytes[..got])
                .unwrap_or_else(|| panic!("kind {message_kind} should have a header"));
            assert!(
                extent <= got,
                "kind {message_kind}: frame claims {extent} bytes, only {got} arrived"
            );

            let decoded = decode(&bytes[..extent])
                .unwrap_or_else(|error| panic!("kind {message_kind} should decode: {error:?}"));
            assert_eq!(decoded.kind, message_kind);
            assert_eq!(decoded.seq, 7);
            assert_eq!(decoded.machine_id, MACHINE_ID);
            assert_eq!(decoded.payload, payload, "kind {message_kind} payload");
        }
    }

    // --- one capture, start to finish ----------------------------------------

    /// A wrapped frame as a receiver hands it over: the transmitter's
    /// postamble appended so the last bit has an edge, and every pulse carrying
    /// the slicer bias the bench measured.
    fn on_the_air(wrapped: &[u8]) -> Vec<(bool, u32)> {
        let mut bits = bits_of(wrapped);
        bits.extend_from_slice(&[true, false, true, false]);
        with_slicer_bias(&bits, BIT_PERIOD_US, 95)
    }

    /// A moisture frame carrying a scale, the shape most traffic has.
    fn a_moisture_frame(seq: u16) -> Vec<u8> {
        encode_and_wrap(seq, kind::MOISTURE, &[0xDB, 0x02, 0x1E, 0x0A, 0x26, 0x02])
    }

    /// The scratch the devices give the decoder, at the sizes they give it.
    fn scratch() -> (Vec<bool>, Vec<u8>) {
        (vec![false; CAPTURE_BITS], vec![0u8; CAPTURE_BYTES])
    }

    #[test]
    fn a_clean_capture_decodes_on_the_first_candidate() {
        let wrapped = a_moisture_frame(3);
        let (mut bits, mut bytes) = scratch();
        let mut first_candidates = 0;
        let outcome = decode_capture(
            on_the_air(&wrapped).into_iter(),
            BIT_PERIOD_US,
            &mut bits,
            &mut bytes,
            |_| first_candidates += 1,
        );

        let Outcome::Frame { length, rank, bits_after } = outcome else {
            panic!("a clean frame should decode, got {outcome:?}");
        };
        assert_eq!(rank, 0, "nothing to rescue on a clean frame");
        // The frame is the tail of what was wrapped: everything after the
        // preamble and the sync word.
        assert_eq!(&bytes[..length], &wrapped[wrapped.len() - length..]);
        let frame = decode(&bytes[..length]).expect("the outcome promised a CRC pass");
        assert_eq!((frame.machine_id, frame.seq, frame.kind), (MACHINE_ID, 3, kind::MOISTURE));
        assert_eq!(first_candidates, 1, "the raw-dump hook runs once per capture");
        // The whole postamble, `1010`, final low included, because this pulse
        // list ends with that low. A receiver's capture ends at the idle gap,
        // which swallows it, and a recording that stops at the last high
        // shows three.
        assert_eq!(bits_after, 4, "only the postamble follows the frame");
    }

    #[test]
    fn a_capture_below_the_signal_floor_is_too_weak_and_never_sliced() {
        let pulses = on_the_air(&a_moisture_frame(3));
        let (mut bits, mut bytes) = scratch();
        let mut first_candidates = 0;
        let outcome = decode_capture(
            pulses[..MIN_SIGNAL_PULSES - 1].iter().copied(),
            BIT_PERIOD_US,
            &mut bits,
            &mut bytes,
            |_| first_candidates += 1,
        );
        assert_eq!(outcome, Outcome::TooWeak { strong: MIN_SIGNAL_PULSES - 1 });
        assert_eq!(first_candidates, 0);
    }

    #[test]
    fn a_capture_at_the_wrong_rate_has_no_bit_period() {
        // Far too slow a period: every real pulse rounds to nothing.
        let (mut bits, mut bytes) = scratch();
        let outcome = decode_capture(
            on_the_air(&a_moisture_frame(3)).into_iter(),
            3 * BIT_PERIOD_US,
            &mut bits,
            &mut bytes,
            |_| {},
        );
        assert_eq!(outcome, Outcome::NoBitPeriod);
    }

    #[test]
    fn preamble_alone_has_no_sync() {
        // 0x55 is six errors from the sync word at its closer phase.
        let (mut bits, mut bytes) = scratch();
        let outcome = decode_capture(
            on_the_air(&[OOK_PREAMBLE_BYTE; 12]).into_iter(),
            BIT_PERIOD_US,
            &mut bits,
            &mut bytes,
            |_| {},
        );
        assert_eq!(outcome, Outcome::NoSync);
    }

    #[test]
    fn a_frame_that_stops_after_its_header_is_cut_short() {
        // Preamble, sync, header and two bytes of a six-byte payload: the
        // header promises more than arrives.
        let wrapped = a_moisture_frame(3);
        let header_end = wrapped.len() - 6 - crate::CRC_LEN;
        let (mut bits, mut bytes) = scratch();
        let outcome = decode_capture(
            on_the_air(&wrapped[..header_end + 2]).into_iter(),
            BIT_PERIOD_US,
            &mut bits,
            &mut bytes,
            |_| {},
        );
        assert_eq!(outcome, Outcome::CutShort);
    }

    #[test]
    fn one_wrong_payload_bit_fails_the_crc() {
        let mut wrapped = a_moisture_frame(3);
        // The second payload byte, well clear of the length field.
        let payload_byte = wrapped.len() - crate::CRC_LEN - 5;
        wrapped[payload_byte] ^= 0x10;
        let (mut bits, mut bytes) = scratch();
        let outcome = decode_capture(
            on_the_air(&wrapped).into_iter(),
            BIT_PERIOD_US,
            &mut bits,
            &mut bytes,
            |_| {},
        );
        assert_eq!(outcome, Outcome::BadCrc);
    }

    #[test]
    fn a_decoy_ahead_of_a_nicked_sync_is_rescued_at_a_later_rank() {
        // The case `candidates_offer_the_real_sync_when_a_decoy_wins_on_position`
        // builds, with a real frame behind the real sync word: equal errors,
        // so the decoy is the best candidate and slices the frame off the grid.
        let mut decoy = bits_of(&OOK_SYNC);
        decoy[3] = !decoy[3];
        decoy[11] = !decoy[11];
        let mut real = bits_of(&OOK_SYNC);
        real[2] = !real[2];
        real[9] = !real[9];

        let wrapped = a_moisture_frame(3);
        let frame = &wrapped[wrapped.len() - (HEADER_LEN + 6 + crate::CRC_LEN)..];

        let mut sent = decoy;
        sent.extend(bits_of(&[OOK_PREAMBLE_BYTE]));
        sent.extend(real);
        sent.extend(bits_of(frame));
        sent.extend_from_slice(&[true, false, true, false]);
        let pulses = with_slicer_bias(&sent, BIT_PERIOD_US, 95);

        let (mut bits, mut bytes) = scratch();
        let mut first_candidate = Vec::new();
        let outcome = decode_capture(
            pulses.into_iter(),
            BIT_PERIOD_US,
            &mut bits,
            &mut bytes,
            |candidate| first_candidate = candidate.to_vec(),
        );

        let Outcome::Frame { length, rank, bits_after } = outcome else {
            panic!("the real sync is among the candidates, got {outcome:?}");
        };
        assert!(rank > 0, "the decoy should have been tried first");
        assert_eq!(&bytes[..length], frame);
        // Counted from the candidate that decoded, not the decoy: the postamble
        // and nothing else.
        assert_eq!(bits_after, 4);
        // The hook saw the decoy's slicing, which is not the frame -- exactly
        // what the panel's raw dump has always printed in this case.
        assert!(!first_candidate.starts_with(frame));
    }

    #[test]
    fn a_partial_final_byte_is_dropped_not_padded() {
        let bits = bits_of(&[0xAB, 0xCD]);
        let mut bytes = [0u8; 4];
        // 12 bits: one whole byte and a half.
        let written = to_bytes(&bits[..12], &mut bytes);
        assert_eq!(&bytes[..written], &[0xAB]);
    }

    // --- the capture window -------------------------------------------------

    /// The longest stretch of identical bits, which is what the radio sends as
    /// one unbroken pulse and so what the capture window has to outlast.
    fn longest_run(bits: &[bool]) -> u32 {
        let mut longest = 0;
        let mut run = 0;
        let mut previous = None;
        for &bit in bits {
            run = if Some(bit) == previous { run + 1 } else { 1 };
            previous = Some(bit);
            longest = longest.max(run);
        }
        longest
    }

    /// **The bug that scored 0 of 100, as a test.**
    ///
    /// The frames that hold one level longest, each built by the real encoder.
    ///
    /// **A list rather than a single frame, because the worst case moved once
    /// already and was not noticed.** This derivation only ever considered a
    /// hello, so when the padded ping arrived — four clock bytes that are zero
    /// on an unset clock, running straight into a pattern that starts at
    /// `00` — the constant went stale in silence and nothing failed.
    fn longest_running_frames() -> Vec<(&'static str, Vec<u8>)> {
        let mut out = Vec::new();

        // A first hello: `seq == 0` and `kind == 0` are 24 zero bits together.
        let hello = Hello {
            version: "0.9.6",
            machine: "esp32c3",
            lifetime_messages: 0,
        };
        let mut payload = [0u8; HELLO_MAX];
        let payload_len = hello.write(&mut payload);
        out.push(("first hello", encode_and_wrap(0, kind::HELLO, &payload[..payload_len])));

        // A padded ping from a gate whose clock has not been set. The clock is
        // four zero bytes, `fill_pattern` opens with `00`, and the run carries
        // on into the seven leading zeros of `01`.
        let mut payload = [0u8; Ping::LEN + PING_PADDING_MAX];
        Ping { seconds: 0 }.write((&mut payload[..Ping::LEN]).try_into().unwrap());
        fill_pattern(&mut payload[Ping::LEN..]);
        out.push(("padded ping, clock unset", encode_and_wrap(0, kind::PING, &payload)));

        out
    }

    fn encode_and_wrap(seq: u16, kind: u8, payload: &[u8]) -> Vec<u8> {
        let mut frame = [0u8; MAX_FRAME];
        let written =
            encode(MACHINE_ID, seq, kind, payload, &mut frame).expect("should encode");
        let mut wrapped = [0u8; MAX_FRAME + OOK_PREAMBLE_MAX + 2];
        let total = wrap_ook(&frame[..written], 8, &mut wrapped).expect("should wrap");
        wrapped[..total].to_vec()
    }

    /// The radio holds one level across a run of identical bits, and if
    /// [`idle_gap`] does not outlast the longest one the RMT ends the capture in
    /// the middle of the frame. Every such frame then arrives as a short
    /// fragment — which presents as a CRC failure, or as a dead antenna.
    ///
    /// Derived from real wrapped frames rather than from a remembered figure,
    /// and across every message type rather than the one that used to be worst.
    #[test]
    fn the_capture_window_outlasts_the_longest_run_any_frame_contains() {
        let frames = longest_running_frames();
        let (worst_name, worst_run) = frames
            .iter()
            .map(|(name, wrapped)| (*name, longest_run(&bits_of(wrapped))))
            .max_by_key(|(_, run)| *run)
            .expect("there is at least one candidate frame");

        assert_eq!(
            worst_run, MAX_LEVEL_RUN_BITS,
            "the worst case in the protocol moved -- it is now `{worst_name}` \
             at {worst_run} bits, and MAX_LEVEL_RUN_BITS says {MAX_LEVEL_RUN_BITS}"
        );

        // Every rate the system has actually run at. 1200 bit/s is deliberately
        // absent: see `below_about_1500_bits_a_second_the_worst_case_truncates`.
        for period in [104, 208, 416] {
            let held_us = worst_run * period;
            let window_us = idle_gap(period).as_micros() as u32;
            assert!(
                window_us > held_us,
                "at {period} us/bit the radio holds one level for {held_us} us \
                 but the window ends at {window_us} us -- frames truncate"
            );
            assert!(!truncates_worst_case(period), "{period} us/bit should be usable");
        }

        // The regression made explicit rather than implied: 12 ms was 60 periods
        // of 200 us, right for 4800 by coincidence and short at 2400.
        assert!(
            worst_run * 416 > 12_000,
            "the 2400 case has to be the one a fixed 12 ms window failed"
        );
    }

    /// **There is still a floor, and nothing downstream can see it.** The window
    /// is already clamped at the hardware's maximum, so this is not a setting
    /// that can be raised — it is where the design stops.
    ///
    /// It matters because the gate's console accepts any rate and the sweep will
    /// try them. The symptom is a frame that arrives corrupt or not at all, which
    /// reads as a range or antenna problem.
    #[test]
    fn below_about_1500_bits_a_second_the_worst_case_truncates() {
        // 2000 us/bit is 500 bit/s.
        assert!(truncates_worst_case(2_000));
        assert!(MAX_LEVEL_RUN_BITS * 2_000 > idle_gap(2_000).as_micros() as u32);

        // **1200 bit/s is below the floor, and used not to say so.** While the
        // worst case was taken from a hello this returned `false` and a survey
        // at 1200 would have lost every padded ping to a truncated capture,
        // with nothing downstream able to tell that from a bad antenna.
        assert!(truncates_worst_case(833));
        assert!(
            MAX_LEVEL_RUN_BITS * 833 > idle_gap(833).as_micros() as u32,
            "a worst-case run at 1200 bit/s has to outlast the window -- that is \
             what makes the rate unusable"
        );

        // 2400 stays inside it, which is why the stale figure never showed.
        assert!(!truncates_worst_case(416));

        // The boundary itself, from both sides.
        assert!(!truncates_worst_case(MIN_USABLE_BIT_PERIOD_US));
        assert!(truncates_worst_case(MIN_USABLE_BIT_PERIOD_US + 1));
        assert_eq!(MIN_USABLE_BIT_PERIOD_US, 653);
    }

    #[test]
    fn the_window_scales_with_the_bit_period_until_the_hardware_caps_it() {
        assert_eq!(idle_gap(100).as_micros(), 6_000);
        assert_eq!(idle_gap(416).as_micros(), 24_960);
        // 60 periods of 533 us is 31.98 ms, the last rate that fits.
        assert_eq!(idle_gap(533).as_micros(), 31_980);
    }

    /// Above ~533 µs/bit the request would exceed the RMT's 15-bit duration
    /// field, which does not degrade the filter — it makes `rmt_receive` fail,
    /// so nothing is captured at all. A sweep once reported that the two slowest
    /// rates carried no frames, and this clamp is why they now carry some.
    #[test]
    fn the_window_is_clamped_to_what_the_hardware_can_express() {
        assert_eq!(idle_gap(2_000).as_micros(), MAX_IDLE_GAP_US as u128);
        assert_eq!(idle_gap(u32::MAX).as_micros(), MAX_IDLE_GAP_US as u128);
    }

    #[test]
    fn the_glitch_floor_stays_under_the_hardware_limit() {
        // `rmt_receive` rejects anything at or above 3187 ns outright.
        assert!(GLITCH_FLOOR.as_nanos() <= 3_187);
        // And two orders of magnitude below the shortest pulse a frame carries.
        assert!(GLITCH_FLOOR.as_micros() * 100 < 416);
    }
}
