//! moisture project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Kind 9, [`crate::kind::DEVICE`]: what the panel knows about one device, or
//! about one machine type, as `key=value` text.
//!
//! **One is called a profile**: a device's profile, or a machine type's. Not a
//! *description*, which on the panel already names the free-text note a person
//! types with `describe` and the e-paper prints in a device's cell.
//!
//! ```text
//! name=tall fern
//! machine=ch32v003
//! moisture.dry_mv=2005
//! moisture.wet_mv=790
//! ```
//!
//! ## The format
//!
//! **One pair per line, and lines are separated by a newline (`\n`).** The
//! *first* `=` on a line splits it, so a value may contain `=` and a key may
//! not. A value may not contain a newline -- it would end the pair, and the rest
//! would be read as a pair of its own -- nor any other control character, and
//! the writer cuts a value at the first one it meets. The writer puts no
//! newline after the last pair; the reader accepts a payload that ends with one
//! and a payload that does not.
//!
//! Text is UTF-8. Numbers are plain decimal, with their unit in the key's name
//! (`_mv`, `_percent`, `_centicelsius`). **A key that is absent leaves the
//! receiver's value as it was; a key with an empty value clears it; and a key
//! the receiver does not know is passed over** -- which is how the format grows:
//! a new key, never a new layout. What every key means, its unit and what its
//! absence means are in `doc/msp.md`, and a test below checks that that table
//! names exactly [`key::ALL`].
//!
//! ## More than one frame
//!
//! A payload is at most [`MAX_PAYLOAD`] bytes. A profile that does not fit
//! is sent as several frames, **each holding whole pairs** -- [`Payloads`] starts
//! a new payload at a pair boundary when the next pair would not fit -- so every
//! frame means something on its own and a receiver merges them as they come: no
//! numbering, no reassembly, and a lost frame loses only its own pairs.
//!
//! **A scale's two halves are never split** ([`key::SCALES`]): they go into
//! one payload together or not at all, because half a scale is no scale -- a
//! receiver holding a new dry end beside an old wet end would draw against a
//! pair the panel never used. A machine type's frames each begin with its
//! `machine` pair, because that is how a frame with machine id 0 says which
//! type it describes. A single pair too long for an empty payload has its
//! value cut to fit, on a character boundary.
//!
//! ## In use
//!
//! ```
//! // The panel's side: one device's pairs, then one frame per payload.
//! let pairs = [
//!     (msp::device::key::NAME, "tall fern"),
//!     (msp::device::key::MACHINE, "ch32v003"),
//!     (msp::device::key::MOISTURE_DRY_MV, "2005"),
//!     (msp::device::key::MOISTURE_WET_MV, "790"),
//! ];
//! let mut frame = [0u8; msp::MAX_FRAME];
//! let mut seq = 0u16;
//! for payload in msp::device::payloads(&pairs) {
//!     let length = msp::encode(0x1234_5678, seq, msp::kind::DEVICE, payload.as_bytes(), &mut frame)
//!         .expect("a payload always fits a frame");
//!     seq = seq.wrapping_add(1);
//!
//!     // The wingman's side: check the frame, then walk its pairs.
//!     let decoded = msp::decode(&frame[..length]).expect("the CRC is valid");
//!     assert!(msp::device::believable(&decoded));
//!     for (key, value) in msp::device::pairs(decoded.payload) {
//!         // A real receiver matches on `key` and passes over what it does not know.
//!         assert!(!key.is_empty() && !value.contains('\n'));
//!     }
//! }
//! ```
//!
//! ## Two more uses of the same kind
//!
//! * **A heading** ([`heading`], [`heard`]): the panel forwards every datagram
//!   it hears to its wingman, and puts one short profile in front of it --
//!   `heard.rssi_dbm` and `heard.link`, how the panel itself heard that
//!   datagram -- so the wingman files and shows the panel's signal strength
//!   rather than its own. Its envelope names the datagram's sender.
//! * **A request** ([`request`], [`request_payload`]): the wingman asking the
//!   panel for a profile, as the same kind with the wanted keys' values empty.
//!
//! What each means, and when it is sent, is in `doc/msp.md`.
//!
//! **Nothing here allocates.** This crate is linked by the small sensor, which
//! has 2 KB of RAM and no heap, so a payload is a fixed array and the reader
//! hands out slices of the bytes it was given rather than copies. The sensor
//! never calls any of it, and what it does not call the linker leaves out.

use core::fmt;

use crate::{kind, Frame, MAX_PAYLOAD};

/// What splits a key from its value: the first one on the line.
pub const SEPARATOR: u8 = b'=';

/// What separates one pair from the next.
pub const LINE_END: u8 = b'\n';

/// The keys this protocol defines. Their meaning is in `doc/msp.md`.
///
/// **Full words, grouped by what they describe**, with the unit last. A key is
/// one or more printable ASCII characters other than a space and `=`.
pub mod key {
    /// The device's name, as the panel shows it.
    pub const NAME: &str = "name";
    /// The free-text note a person typed with the panel's `describe` -- what
    /// the e-paper prints in the device's cell.
    pub const DESCRIPTION: &str = "description";
    /// The machine type, as the device's hello reports it -- and in a type's
    /// frame, the type the frame describes.
    pub const MACHINE: &str = "machine";
    /// Millivolts the panel draws as 0 % moisture: the dry end, the higher one.
    pub const MOISTURE_DRY_MV: &str = "moisture.dry_mv";
    /// Millivolts the panel draws as 100 % moisture: the wet end, the lower one.
    pub const MOISTURE_WET_MV: &str = "moisture.wet_mv";
    /// Alert when moisture falls below this percentage.
    pub const MOISTURE_ALERT_BELOW_PERCENT: &str = "moisture.alert_below_percent";
    /// Millivolts the panel draws as an empty battery.
    pub const BATTERY_EMPTY_MV: &str = "battery.empty_mv";
    /// Millivolts the panel draws as a full battery.
    pub const BATTERY_FULL_MV: &str = "battery.full_mv";
    /// Alert when the battery falls below this percentage.
    pub const BATTERY_ALERT_BELOW_PERCENT: &str = "battery.alert_below_percent";
    /// What the panel adds to a reported temperature, in hundredths of a degree.
    pub const TEMPERATURE_OFFSET_CENTICELSIUS: &str = "temperature.offset_centicelsius";
    /// Alert when the temperature falls below this: frost.
    pub const TEMPERATURE_ALERT_BELOW_CENTICELSIUS: &str = "temperature.alert_below_centicelsius";
    /// Alert when the temperature rises above this: heat.
    pub const TEMPERATURE_ALERT_ABOVE_CENTICELSIUS: &str = "temperature.alert_above_centicelsius";
    /// `1`: the panel has just dropped this device. **An event, not a value**
    /// -- a receiver drops what it holds about the device and does not keep
    /// this key, so a later profile that leaves it out does not leave the
    /// device forgotten.
    pub const FORGOTTEN: &str = "forgotten";

    /// **A heading's**: the panel's signal strength, in dBm, for the datagram
    /// the heading stands in front of. Absent off 433, which has none. See
    /// [`crate::device::heading`].
    pub const HEARD_RSSI_DBM: &str = "heard.rssi_dbm";
    /// **A heading's**: how the panel heard that datagram -- `433` off its own
    /// receiver, or `nr` or `lr` and the ESP-NOW channel, `nr1`. The panel's
    /// own words for a link, as its `devices` command prints them.
    pub const HEARD_LINK: &str = "heard.link";

    /// Every key above, in the order a profile sends them -- which puts each
    /// scale's halves side by side, as [`crate::device::payloads`] needs them.
    ///
    /// A slice rather than an array, so adding a key is one line here and no
    /// length to keep in step by hand. **At most 32**, because a request names
    /// the keys it wants with a bit each ([`crate::device::Asked`]); a test
    /// holds the list to that.
    pub const ALL: &[&str] = &[
        NAME,
        DESCRIPTION,
        MACHINE,
        MOISTURE_DRY_MV,
        MOISTURE_WET_MV,
        MOISTURE_ALERT_BELOW_PERCENT,
        BATTERY_EMPTY_MV,
        BATTERY_FULL_MV,
        BATTERY_ALERT_BELOW_PERCENT,
        TEMPERATURE_OFFSET_CENTICELSIUS,
        TEMPERATURE_ALERT_BELOW_CENTICELSIUS,
        TEMPERATURE_ALERT_ABOVE_CENTICELSIUS,
        FORGOTTEN,
        HEARD_RSSI_DBM,
        HEARD_LINK,
    ];

    /// The keys a heading carries ([`crate::device::heading`]): facts about
    /// one datagram, which a receiver applies to the frames behind it and
    /// never keeps as a value of the device.
    pub const HEARD: &[&str] = &[HEARD_RSSI_DBM, HEARD_LINK];

    /// **The keys that are one scale between them**, as (one end, the other).
    ///
    /// A scale is used only as a pair, so its halves travel together: the
    /// writer puts both in one payload or neither, and a receiver applies
    /// them only together. A tuple per scale, rather than a rule about key
    /// names, so a scale added later is one line here and nothing else.
    pub const SCALES: &[(&str, &str)] = &[
        (MOISTURE_DRY_MV, MOISTURE_WET_MV),
        (BATTERY_EMPTY_MV, BATTERY_FULL_MV),
    ];
}

// --- writing ----------------------------------------------------------------

/// One frame's worth of pairs, built in place: at most [`MAX_PAYLOAD`] bytes.
///
/// **A fixed array rather than a `Vec`**, because nothing in this crate
/// allocates. It is handed out by value, which copies 128 bytes -- cheap, and
/// it means the caller owns it outright with no lifetime to track.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Payload {
    bytes: [u8; MAX_PAYLOAD],
    length: usize,
}

impl Payload {
    /// An empty payload. `const` so it costs nothing to make.
    const fn new() -> Payload {
        Payload { bytes: [0; MAX_PAYLOAD], length: 0 }
    }

    /// The bytes to hand to [`crate::encode`] as the payload.
    pub fn as_bytes(&self) -> &[u8] {
        // A slice of the array: only the part written so far.
        &self.bytes[..self.length]
    }

    /// The longest value `key` could take here, or `None` when even the key
    /// and its `=` would not fit.
    ///
    /// The cost of a pair is the pair itself, plus the newline that separates
    /// it from the pair before -- none when it is the first.
    fn room_for_value(&self, key: &str) -> Option<usize> {
        let separator = match self.length {
            0 => 0,
            _ => 1,
        };
        let fixed = self.length + separator + key.len() + 1;
        // `checked_sub` is a subtraction that answers `None` rather than
        // wrapping round below zero -- which is exactly "does not fit".
        MAX_PAYLOAD.checked_sub(fixed)
    }

    /// Add every pair in `pairs` after what is there, if all of them fit --
    /// and if they do not, add none of them. Whether they went in.
    ///
    /// **All or nothing because of a scale**: its two halves are one unit, and
    /// a payload holding one without the other is the thing this rules out.
    /// A single pair is a slice of one.
    fn append_all(&mut self, pairs: &[(&str, &str)]) -> bool {
        // The sum first, so nothing is written unless everything fits. Each
        // pair costs itself, plus the newline that separates it from the pair
        // before -- none for the first in the payload.
        let mut needed = 0;
        let mut after_another = self.length > 0;
        for (key, value) in pairs {
            if after_another {
                needed += 1;
            }
            needed += key.len() + 1 + value.len();
            after_another = true;
        }
        if self.length + needed > MAX_PAYLOAD {
            return false;
        }

        // `pairs` yields references to tuples, and the pattern `(key, value)`
        // takes one apart; `key.as_bytes()` then reaches through the reference
        // by itself, which is Rust's auto-deref on a method call.
        for (key, value) in pairs {
            if self.length > 0 {
                self.extend(&[LINE_END]);
            }
            self.extend(key.as_bytes());
            self.extend(&[SEPARATOR]);
            self.extend(value.as_bytes());
        }
        true
    }

    /// Copy bytes in after what is there. Only called once the room is known.
    fn extend(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        self.bytes[self.length..end].copy_from_slice(bytes);
        self.length = end;
    }
}

/// The payloads a profile needs, one frame's worth at a time.
///
/// An iterator: each [`Iterator::next`] packs as many whole pairs as fit into
/// one payload and remembers where it stopped, so a caller writes one `for`
/// loop and sends a frame per pass. Made by [`payloads`] or [`type_payloads`].
///
/// **A scale's two halves ([`key::SCALES`]) are one unit**: given side by
/// side, in either order, they go into the same payload or into none. Half a
/// scale is no scale, so a half given without its partner next to it is not
/// written at all. [`key::ALL`] lists every scale's halves side by side, so a
/// caller that follows its order cannot get this wrong.
///
/// **What it does with pairs it cannot write**, because a writer that panicked
/// would take the panel down with it:
///
/// * a key that is not a key -- empty, or holding a space, `=` or anything
///   outside printable ASCII -- is skipped;
/// * a value is cut at its first control character, a newline above all;
/// * a pair too long for an empty payload has its value cut to fit, on a
///   character boundary; a scale too long for one is skipped, because cutting
///   a number makes it a different number;
/// * **a value that either cut would leave empty is skipped, not sent empty**,
///   because an empty value means "clear": a name that began with a tab must
///   not erase the receiver's copy of the name.
///
/// The lifetime `'a` says the iterator borrows the caller's pairs and must not
/// outlive them; nothing is copied until a payload is built.
pub struct Payloads<'a> {
    /// The pair every payload starts with: a machine type's `machine`.
    heading: Option<(&'a str, &'a str)>,
    pairs: &'a [(&'a str, &'a str)],
    /// The first pair not yet written.
    next: usize,
}

/// One device's profile, as payloads. Send each as a [`kind::DEVICE`]
/// frame with the device's machine id.
pub fn payloads<'a>(pairs: &'a [(&'a str, &'a str)]) -> Payloads<'a> {
    Payloads { heading: None, pairs, next: 0 }
}

/// One machine type's profile, as payloads. Send each as a
/// [`kind::DEVICE`] frame with machine id 0.
///
/// **Every payload begins with `machine=<machine>`**, because a frame with
/// machine id 0 names its type in no other way, and each frame has to be
/// understood on its own. A `machine` pair among `pairs` is skipped -- the
/// heading already says it. An empty `machine` yields nothing at all: a type
/// with no name could be filed nowhere.
pub fn type_payloads<'a>(machine: &'a str, pairs: &'a [(&'a str, &'a str)]) -> Payloads<'a> {
    Payloads { heading: Some((key::MACHINE, machine)), pairs, next: 0 }
}

/// What the writer takes from the caller's pairs next.
///
/// An `enum` whose variants carry data: each says what kind of thing comes
/// next *and* holds what is needed to write it, so the code that writes it can
/// `match` and never look at a variant's fields without knowing which it is.
enum Unit<'a> {
    /// One pair: its key, and its value as it may be sent.
    One(&'a str, &'a str),
    /// A scale's two halves, in the order given, which share a payload or
    /// are not written.
    Both((&'a str, &'a str), (&'a str, &'a str)),
    /// Nothing that can be written: a key that is not a key, the heading said
    /// again, a value the writer would empty, or half a scale.
    Skip,
}

impl<'a> Payloads<'a> {
    /// The unit that starts at `pairs[index]`, and how many pairs it spans.
    fn unit_at(&self, index: usize) -> (Unit<'a>, usize) {
        let (key, value) = self.pairs[index];
        let repeated_heading = match self.heading {
            Some((heading_key, _)) => key == heading_key,
            None => false,
        };
        if !usable_key(key) || repeated_heading {
            return (Unit::Skip, 1);
        }

        // An ordinary key is a unit of one. `let ... else` is a guard clause:
        // bind the partner when there is one, and otherwise run the block,
        // which has to leave the function.
        let Some(partner) = partner_of(key) else {
            return match writable(value) {
                Some(value) => (Unit::One(key, value), 1),
                None => (Unit::Skip, 1),
            };
        };

        // Half a scale: its partner has to be the very next pair. `get`
        // answers `None` past the end where indexing would panic.
        match self.pairs.get(index + 1) {
            Some(&(next_key, next_value)) if next_key == partner => {
                // A tuple of two `Option`s, matched at once: both halves have
                // to survive the writer's cuts, or neither is written.
                match (writable(value), writable(next_value)) {
                    (Some(first), Some(second)) => (Unit::Both((key, first), (next_key, second)), 2),
                    _ => (Unit::Skip, 2),
                }
            }
            // A half alone: there is nothing a receiver could do with it.
            _ => (Unit::Skip, 1),
        }
    }
}

impl Iterator for Payloads<'_> {
    type Item = Payload;

    fn next(&mut self) -> Option<Payload> {
        // Guard clause: every pair has been written.
        if self.next >= self.pairs.len() {
            return None;
        }

        let mut payload = Payload::new();
        if let Some((key, value)) = self.heading {
            let value = one_line(value);
            if value.is_empty() {
                // Nothing will ever be sent for a type with no name.
                self.next = self.pairs.len();
                return None;
            }
            // A machine name long enough to leave no room for a pair yields
            // nothing below. None comes near: a hello carries at most
            // `HELLO_NAME_MAX` bytes of one, which is where the panel gets it.
            match payload.room_for_value(key) {
                // Cannot be refused: the value is cut to the room there is.
                Some(room) => {
                    let _ = payload.append_all(&[(key, cut(value, room))]);
                }
                // Unreachable: the key is a constant far shorter than a
                // payload. Here so that no input can make this panic.
                None => return None,
            }
        }

        // How many of `pairs` this payload carries -- the heading is not one.
        let mut carried = 0;
        while self.next < self.pairs.len() {
            let (unit, spans) = self.unit_at(self.next);
            match unit {
                Unit::Skip => {
                    self.next += spans;
                }
                Unit::One(key, value) => {
                    if payload.append_all(&[(key, value)]) {
                        carried += 1;
                        self.next += spans;
                        continue;
                    }
                    // **It does not fit. The split happens here, between
                    // pairs:** this payload is finished and the pair starts
                    // the next one.
                    if carried > 0 {
                        break;
                    }
                    // Alone in a payload and still too long: cut the value to
                    // fit, rather than send nothing or stop for ever on this
                    // pair.
                    let piece = match payload.room_for_value(key) {
                        Some(room) => cut(value, room),
                        // A key too long for any payload.
                        None => "",
                    };
                    // An empty piece is a key with no room even for its `=`,
                    // or a cut that left nothing of the value -- which, sent,
                    // would turn the value into a clear. Either is skipped.
                    if !piece.is_empty() {
                        let _ = payload.append_all(&[(key, piece)]);
                        carried += 1;
                    }
                    self.next += spans;
                }
                Unit::Both(first, second) => {
                    if payload.append_all(&[first, second]) {
                        carried += 2;
                        self.next += spans;
                        continue;
                    }
                    // The same split, for both halves at once.
                    if carried > 0 {
                        break;
                    }
                    // A scale too long for an empty payload is two absurd
                    // numbers: cutting either would send a different number,
                    // so neither goes.
                    self.next += spans;
                }
            }
        }

        // Every remaining pair may have been skipped, leaving only a heading.
        match carried {
            0 => None,
            _ => Some(payload),
        }
    }
}

/// The other half of the scale `key` is one end of, or `None` for a key that
/// is no scale's.
fn partner_of(key: &str) -> Option<&'static str> {
    // `key::SCALES` is a slice of tuples; the pattern `&(one, other)` copies
    // both `&str`s out of each element the loop is lent.
    for &(one, other) in key::SCALES {
        if key == one {
            return Some(other);
        }
        if key == other {
            return Some(one);
        }
    }
    None
}

/// `value` as the writer may send it, or `None` when it must be left out.
///
/// Cut at its first control character ([`one_line`]), and **left out rather
/// than sent empty** when that leaves nothing of a value that had something:
/// an empty value means "clear", and only a caller that passed an empty value
/// meant that.
fn writable(value: &str) -> Option<&str> {
    let line = one_line(value);
    if line.is_empty() && !value.is_empty() {
        return None;
    }
    Some(line)
}

/// Whether `key` can be written: one or more printable ASCII characters, none
/// of them a space or `=`.
fn usable_key(key: &str) -> bool {
    if key.is_empty() {
        return false;
    }
    // `bytes()` walks the UTF-8 encoding one byte at a time. Every byte of a
    // character outside ASCII is 0x80 or above, so this refuses one without
    // decoding it.
    for byte in key.bytes() {
        match byte {
            SEPARATOR => return false,
            // `0x21..=0x7E` is an inclusive range pattern: `!` to `~`, every
            // printable ASCII character but the space.
            0x21..=0x7E => {}
            _ => return false,
        }
    }
    true
}

/// `value` up to its first control character, which a value may not carry.
///
/// A newline above all -- it would end the pair -- but any of them: no name or
/// number holds one, and [`believable`] refuses a payload that does.
fn one_line(value: &str) -> &str {
    // `char_indices` yields each character with the byte offset it starts at,
    // so the offset is always on a character boundary and slicing there cannot
    // split a character -- which would panic.
    for (at, character) in value.char_indices() {
        if character.is_control() {
            return &value[..at];
        }
    }
    value
}

/// The longest start of `text` that fits in `at_most` bytes without splitting
/// a character.
///
/// **A `str` may only be sliced on a character boundary**: UTF-8 spends one to
/// four bytes on a character, and `&text[..n]` with `n` inside one panics. So
/// the cut walks back from `at_most` to the nearest boundary.
/// `is_char_boundary(0)` is always true, so the walk ends.
fn cut(text: &str, at_most: usize) -> &str {
    if text.len() <= at_most {
        return text;
    }
    let mut end = at_most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

// --- reading ----------------------------------------------------------------

/// The pairs in one payload, in order, as `(key, value)`.
///
/// Both halves are slices of the payload itself -- nothing is copied, which is
/// what the lifetime `'a` records: they live as long as the payload does.
///
/// **Lenient, by design**: a line with no `=` or with an empty key is not a
/// pair and is passed over, and a payload that is not UTF-8 holds none at all.
/// Whether a frame is worth reading is [`believable`]'s question, asked first.
pub struct Pairs<'a> {
    /// What has not been read yet.
    rest: &'a str,
}

/// Walk a payload's pairs. Never panics, whatever the bytes.
pub fn pairs(payload: &[u8]) -> Pairs<'_> {
    // `from_utf8` checks the whole payload and borrows it as a `str` without
    // copying. Bytes that are not UTF-8 were not written by [`Payloads`],
    // which writes only whole characters, so they hold no pairs.
    match core::str::from_utf8(payload) {
        Ok(text) => Pairs { rest: text },
        Err(_) => Pairs { rest: "" },
    }
}

impl<'a> Iterator for Pairs<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<(&'a str, &'a str)> {
        while !self.rest.is_empty() {
            // `split_once` cuts at the first newline and drops it; with none
            // left, the line is everything that remains.
            let line = match self.rest.split_once('\n') {
                Some((line, rest)) => {
                    self.rest = rest;
                    line
                }
                None => {
                    let line = self.rest;
                    self.rest = "";
                    line
                }
            };
            // The first `=` splits the line, so a value may hold another.
            match line.split_once('=') {
                Some((key, value)) if !key.is_empty() => return Some((key, value)),
                // An empty line -- a trailing newline leaves one -- or a line
                // that is not a pair.
                _ => continue,
            }
        }
        None
    }
}

/// The value one payload gives `key`, if it gives one.
///
/// The last one wins when a key repeats, which is the same rule a receiver
/// merging several frames applies.
pub fn value_of<'a>(payload: &'a [u8], key: &str) -> Option<&'a str> {
    let mut found = None;
    for (candidate, value) in pairs(payload) {
        if candidate == key {
            found = Some(value);
        }
    }
    found
}

/// Could the panel really have sent this as a profile?
///
/// **The receiver's check, instead of [`crate::believable`]**, which refuses
/// every [`kind::DEVICE`] frame because none is a node speaking. It is needed
/// for the same reason that one is: noise passes a 16-bit CRC about once in
/// 65 536 captures, and a device that forwards what it hears but was built
/// before it held profiles back ([`holds_a_profile`]) would pass such a capture
/// on. A profile renames a device or moves its scale, so one made of noise
/// would do visible harm.
///
/// Believed when it is all of these, which the writer always produces and noise
/// essentially never does:
///
/// * kind [`kind::DEVICE`];
/// * a payload that is UTF-8 throughout;
/// * every line a pair, with a key [`Payloads`] would write and a value with no
///   control character in it -- an empty line is passed over;
/// * at least one pair;
/// * with machine id 0, a `machine` pair with a value: that is the type the
///   frame describes, and without one it could be filed nowhere.
///
/// A device frame -- any other machine id -- needs no particular key: its
/// envelope already says which device it describes.
pub fn believable(frame: &Frame) -> bool {
    if frame.kind != kind::DEVICE {
        return false;
    }
    let text = match core::str::from_utf8(frame.payload) {
        Ok(text) => text,
        Err(_) => return false,
    };

    let mut counted = 0;
    // `split` yields the text between newlines, and an empty piece where two
    // are adjacent or one ends the text.
    for line in text.split('\n') {
        if line.is_empty() {
            continue;
        }
        let (key, value) = match line.split_once('=') {
            Some(halves) => halves,
            None => return false,
        };
        if !usable_key(key) {
            return false;
        }
        // `chars()` decodes the UTF-8 one character at a time; `any` stops at
        // the first that answers true.
        if value.chars().any(char::is_control) {
            return false;
        }
        counted += 1;
    }
    if counted == 0 {
        return false;
    }

    // A tuple in a `match`, so the two questions are answered side by side:
    // which machine id, and what the payload says the machine is.
    match (frame.machine_id, value_of(frame.payload, key::MACHINE)) {
        (0, Some(machine)) if !machine.is_empty() => true,
        (0, _) => false,
        _ => true,
    }
}

/// Whether a datagram holds a profile: any frame in it, whole and with a
/// valid CRC, of kind [`kind::DEVICE`].
///
/// **For a device that forwards what it hears** -- the panel, or a gate with
/// a wingman registered -- which must never forward one. Only the panel sends
/// a profile, and only to its wingman, so one heard from the air is noise that
/// passed its CRC or a frame meant for somebody else. Held back everywhere,
/// that makes a profile reaching the wingman addressed to it the panel's own,
/// and nobody's forward.
///
/// A datagram that does not walk as frames, or whose frames fail their CRC,
/// holds no profile: it is forwarded as it always was, and the wingman judges
/// it for itself.
pub fn holds_a_profile(datagram: &[u8]) -> bool {
    // `frames` walks a datagram one frame at a time -- a relay's bundle holds
    // several -- and `decode` checks each one's CRC. The match guard takes
    // only a frame that decoded *and* is a profile; every other case goes on.
    for bytes in crate::frames(datagram) {
        match crate::decode(bytes) {
            Ok(frame) if frame.kind == kind::DEVICE => return true,
            _ => {}
        }
    }
    false
}

/// A payload's pairs on one line, for a log:
/// `name=tall fern; machine=ch32v003; moisture.dry_mv=2005`.
///
/// **A wrapper with a `Display` impl rather than a function returning a
/// `String`**, because `msp` has no heap to put a `String` on. `format!`,
/// `println!` and `write!` all take anything that implements `Display`, so the
/// panel, the gate and the wingman print it the same way with no copy made.
/// The `pub` field makes it `OnOneLine(frame.payload)` to build.
pub struct OnOneLine<'a>(pub &'a [u8]);

impl fmt::Display for OnOneLine<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if core::str::from_utf8(self.0).is_err() {
            return out.write_str("not UTF-8 text");
        }
        let mut first = true;
        for (key, value) in pairs(self.0) {
            if !first {
                out.write_str("; ")?;
            }
            first = false;
            // `?` returns the error early if the formatter refuses -- the
            // `Result` every `Display` passes back up.
            write!(out, "{key}={value}")?;
        }
        if first {
            out.write_str("no pairs")?;
        }
        Ok(())
    }
}

// --- headings ---------------------------------------------------------------

/// `heard.link`'s word for a frame off the panel's own 433 receiver.
pub const LINK_433: &str = "433";

/// The payload of a **heading**: how the panel heard one datagram it forwards
/// to its wingman, put in front of that datagram's frames.
///
/// `rssi_dbm` is the panel's signal strength for the datagram, left out when
/// there is none -- a frame off 433 has none; `link` is the panel's word for
/// how it heard it, [`LINK_433`] or `nr` / `lr` with the ESP-NOW channel
/// (`nr1`). The caller encodes it as a [`kind::DEVICE`] frame under the
/// machine id of the datagram's sender -- see `doc/msp.md`, type 9, for what
/// a receiver does with the frames behind it.
///
/// **Two short pairs, because a heading rides every forward**: 33 bytes of
/// payload for ESP-NOW at a two-digit signal strength, 14 for 433. A link
/// word that is not one line, or one too long for a payload, is left out.
pub fn heading(rssi_dbm: Option<i32>, link: &str) -> Payload {
    let mut payload = Payload::new();
    // Twelve bytes hold any `i32` in decimal: ten digits and a minus.
    let mut digits = [0u8; 12];
    if let Some(rssi) = rssi_dbm {
        let text = decimal(rssi, &mut digits);
        // Cannot be refused: a short key and at most eleven bytes, into an
        // empty payload.
        let _ = payload.append_all(&[(key::HEARD_RSSI_DBM, text)]);
    }
    let link = one_line(link);
    if !link.is_empty() {
        // Refused only for a link word longer than a payload, which no panel
        // sends: then the heading goes without it.
        let _ = payload.append_all(&[(key::HEARD_LINK, link)]);
    }
    payload
}

/// What a heading says: the panel's signal strength, if it had one, and its
/// word for the link. Borrows the payload it was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard<'a> {
    pub rssi_dbm: Option<i32>,
    pub link: &'a str,
}

/// Read a payload as a heading, or `None` when it is not one -- it carries no
/// `heard.link`, which every heading has.
///
/// A signal strength that is not a whole number is passed over, as an
/// unusable value of any key is.
pub fn heard(payload: &[u8]) -> Option<Heard<'_>> {
    let link = value_of(payload, key::HEARD_LINK)?;
    if link.is_empty() {
        return None;
    }
    // `str::parse` is in `core`, so it costs this `no_std` crate nothing; it
    // takes a leading minus and refuses anything else that is not a digit.
    let rssi_dbm = match value_of(payload, key::HEARD_RSSI_DBM) {
        Some(text) => text.parse::<i32>().ok(),
        None => None,
    };
    Some(Heard { rssi_dbm, link })
}

/// `value` in decimal, written into the end of `buffer`, and borrowed back.
///
/// **By hand, because this crate has no `format!`**: `format!` builds a
/// `String`, and there is no heap here. The digits come out lowest first, so
/// they are written from the end of the buffer backwards.
fn decimal(value: i32, buffer: &mut [u8; 12]) -> &str {
    let negative = value < 0;
    // `unsigned_abs` gives the size as a `u32`, which holds even `i32::MIN`'s
    // -- whose negation would overflow an `i32`.
    let mut magnitude = value.unsigned_abs();
    let mut at = buffer.len();
    loop {
        at -= 1;
        buffer[at] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if negative {
        at -= 1;
        buffer[at] = b'-';
    }
    // Digits and a minus are ASCII, so this is always valid UTF-8; the match
    // keeps it from ever being able to panic.
    match core::str::from_utf8(&buffer[at..]) {
        Ok(text) => text,
        Err(_) => "",
    }
}

// --- requests ---------------------------------------------------------------

/// Which keys a request asks for: a bit for each key of [`key::ALL`] it names,
/// by its place there -- or no bit at all, which asks for everything.
///
/// **A number rather than a list**, so a request held in a queue is four bytes
/// whatever it asks; [`key::ALL`] is kept to 32 keys for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked(u32);

impl Asked {
    /// Every key: a request that names none.
    pub const EVERYTHING: Asked = Asked(0);

    /// Whether this asks for every key.
    pub fn everything(self) -> bool {
        self.0 == 0
    }

    /// The same, asking for `key` as well. A key this protocol does not define
    /// is passed over: a newer wingman may ask for one an older panel cannot
    /// give, and the rest of its request still stands.
    pub fn with(self, key: &str) -> Asked {
        match index_of(key) {
            // `1 << at` is the bit for the key at place `at`; `|` sets it.
            Some(at) => Asked(self.0 | 1 << at),
            None => self,
        }
    }

    /// Both requests at once: every key either asks for. Everything absorbs
    /// anything.
    pub fn and(self, other: Asked) -> Asked {
        match self.everything() || other.everything() {
            true => Asked::EVERYTHING,
            false => Asked(self.0 | other.0),
        }
    }

    /// Whether `key` is wanted. **A scale's half brings its other half** -- a
    /// receiver applies a scale only from both, so one asked alone would be
    /// answered with nothing it could use.
    pub fn wants(self, key: &str) -> bool {
        if self.everything() || self.names(key) {
            return true;
        }
        match partner_of(key) {
            Some(other) => self.names(other),
            None => false,
        }
    }

    /// Whether `key`'s own bit is set.
    fn names(self, key: &str) -> bool {
        match index_of(key) {
            Some(at) => self.0 & (1 << at) != 0,
            None => false,
        }
    }
}

/// `key`'s place in [`key::ALL`], or `None` for a key this protocol does not
/// define.
fn index_of(name: &str) -> Option<usize> {
    // `position` walks the slice and stops at the first element the closure
    // says yes to; `*known` because the slice lends each `&str` by reference.
    key::ALL.iter().position(|known| *known == name)
}

/// What a request asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    /// One device's profile, by its machine id.
    Device { machine_id: u32, asked: Asked },
    /// One machine type's profile, by the name its devices' hellos give it.
    Type { machine: &'a str, asked: Asked },
    /// Everything the panel holds: every machine type's profile and every
    /// device's.
    Everything,
}

/// Read a kind 9 frame as a **request**: the wingman asking the panel for
/// profiles. `None` when it is not one.
///
/// **The same kind as a profile, read the other way round** -- my choice,
/// 2026-10-01: the keys asked for are present with their values empty, and a
/// request that names no key asks for all of them. Which of the two a frame is
/// comes from its direction, not its bytes: only the panel sends profiles and
/// only its wingman sends requests, so the panel reads every kind 9 from its
/// wingman as a request and the wingman every kind 9 from its panel as a
/// profile.
///
/// | machine id | pairs | asks for |
/// |---|---|---|
/// | a device's | none, or keys with empty values | that device's profile, those keys or all |
/// | 0 | `machine=<type>`, and keys with empty values | that type's profile |
/// | 0 | none | everything the panel holds |
///
/// Refused, as noise or as a profile sent the wrong way: a payload that is not
/// UTF-8, a line that is not a pair the writer could have written, a value
/// with a control character, any value but the type's in `machine`, a
/// `machine` value in a device's request, and a request at machine id 0 that
/// names keys but no type. A key this protocol does not define, with an empty
/// value, is passed over -- see [`Asked::with`].
pub fn request<'a>(frame: &Frame<'a>) -> Option<Request<'a>> {
    if frame.kind != kind::DEVICE {
        return None;
    }
    // `.ok()?` turns the `Result` into an `Option` and returns `None` from
    // this function at once if the payload is not UTF-8.
    let text = core::str::from_utf8(frame.payload).ok()?;
    let mut asked = Asked::EVERYTHING;
    let mut machine: Option<&'a str> = None;
    let mut counted = 0;
    for line in text.split('\n') {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once('=')?;
        if !usable_key(name) || value.chars().any(char::is_control) {
            return None;
        }
        counted += 1;
        // `machine` is the one key that carries a value in a request: the
        // type asked about.
        if name == key::MACHINE && !value.is_empty() {
            machine = Some(value);
            continue;
        }
        // Any other value makes this a profile -- the panel's word, which
        // nobody sends the panel.
        if !value.is_empty() {
            return None;
        }
        asked = asked.with(name);
    }
    // A tuple in a `match`, so the machine id and the type named are judged
    // side by side, one arm per combination.
    match (frame.machine_id, machine) {
        (0, Some(machine)) => Some(Request::Type { machine, asked }),
        (0, None) if counted == 0 => Some(Request::Everything),
        (0, None) => None,
        (_, Some(_)) => None,
        (machine_id, None) => Some(Request::Device { machine_id, asked }),
    }
}

/// A request's payload: `machine=<type>` first when it asks about a type, then
/// each of `keys` with an empty value. No keys asks for everything.
///
/// Send it as a [`kind::DEVICE`] frame with the device's machine id -- or 0
/// for a type, or 0 with no `machine` and no keys for everything.
///
/// **A request that names more keys than fit asks for everything instead**,
/// which is the one answer that still holds every key that was wanted. A key
/// that is not a key is skipped, as the profile writer skips one.
pub fn request_payload(machine: Option<&str>, keys: &[&str]) -> Payload {
    let mut payload = Payload::new();
    if let Some(machine) = machine {
        let machine = one_line(machine);
        if !machine.is_empty() {
            // The room there is: a machine name is at most sixteen bytes in
            // a hello, far inside a payload, and a longer one is cut.
            if let Some(room) = payload.room_for_value(key::MACHINE) {
                let _ = payload.append_all(&[(key::MACHINE, cut(machine, room))]);
            }
        }
    }
    // A copy, `Payload` being `Copy`: what to fall back to if the keys do not
    // fit.
    let heading_only = payload;
    // `&name` in the pattern copies each `&str` out of the slice, which lends
    // them by reference.
    for &name in keys {
        if !usable_key(name) {
            continue;
        }
        if !payload.append_all(&[(name, "")]) {
            return heading_only;
        }
    }
    payload
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, encode, MAX_FRAME};

    /// Every payload a profile takes, as owned bytes, so a test can look
    /// at them after the iterator is gone.
    fn written(payloads: Payloads<'_>) -> Vec<Vec<u8>> {
        payloads.map(|payload| payload.as_bytes().to_vec()).collect()
    }

    /// Every pair in every payload, in order -- what a receiver merging the
    /// frames would see.
    fn read_back(payloads: &[Vec<u8>]) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for payload in payloads {
            for (key, value) in pairs(payload) {
                out.push((key.to_string(), value.to_string()));
            }
        }
        out
    }

    fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
    }

    /// A device's whole profile, as the panel would send it. The values
    /// are illustrative, not any real device's.
    const PROFILE: &[(&str, &str)] = &[
        (key::NAME, "tall fern"),
        (key::MACHINE, "ch32v003"),
        (key::MOISTURE_DRY_MV, "2005"),
        (key::MOISTURE_WET_MV, "790"),
        (key::MOISTURE_ALERT_BELOW_PERCENT, "30"),
        (key::BATTERY_EMPTY_MV, "3000"),
        (key::BATTERY_FULL_MV, "4200"),
        (key::BATTERY_ALERT_BELOW_PERCENT, "20"),
        (key::TEMPERATURE_OFFSET_CENTICELSIUS, "-150"),
        (key::TEMPERATURE_ALERT_BELOW_CENTICELSIUS, "200"),
        (key::TEMPERATURE_ALERT_ABOVE_CENTICELSIUS, "3500"),
    ];

    #[test]
    fn a_short_profile_is_one_payload_and_reads_back_whole() {
        let pairs = [
            (key::NAME, "tall fern"),
            (key::MACHINE, "ch32v003"),
            (key::MOISTURE_DRY_MV, "2005"),
            (key::MOISTURE_WET_MV, "790"),
        ];
        let sent = written(payloads(&pairs));
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0],
            b"name=tall fern\nmachine=ch32v003\nmoisture.dry_mv=2005\nmoisture.wet_mv=790".to_vec()
        );
        assert_eq!(read_back(&sent), owned(&pairs));
    }

    /// The test the splitting rule answers to: a profile too long for one
    /// frame comes back pair for pair, split only between pairs, and no
    /// payload is finished early.
    #[test]
    fn a_long_profile_is_split_between_pairs_and_merges_back() {
        let sent = written(payloads(PROFILE));
        assert!(sent.len() > 1, "this profile was expected to need several frames");

        for payload in &sent {
            assert!(payload.len() <= MAX_PAYLOAD);
            // Whole pairs only: every line of every payload is a pair.
            let text = core::str::from_utf8(payload).expect("UTF-8");
            for line in text.split('\n') {
                assert!(line.contains('='), "a payload holds a piece of a pair: {line:?}");
            }
        }
        // Nothing lost, nothing cut, nothing reordered.
        assert_eq!(read_back(&sent), owned(PROFILE));

        // Packed greedily: what opens each payload -- one pair, or a scale's
        // two halves -- would not have fit in the one before it, with its
        // newline.
        for window in sent.windows(2) {
            let (before, after) = (&window[0], &window[1]);
            let opening = opening_unit(after);
            assert!(
                before.len() + 1 + opening.len() > MAX_PAYLOAD,
                "{opening:?} would have fit after {} bytes",
                before.len()
            );
        }
    }

    /// What opens a payload as the writer sees it: its first pair, or its first
    /// two when they are a scale's halves.
    fn opening_unit(payload: &[u8]) -> String {
        let text = core::str::from_utf8(payload).unwrap();
        let mut lines = text.split('\n');
        let first = lines.next().unwrap();
        let first_key = first.split_once('=').unwrap().0;
        match (partner_of(first_key), lines.next()) {
            (Some(partner), Some(second)) if second.starts_with(&format!("{partner}=")) => {
                format!("{first}\n{second}")
            }
            _ => first.to_string(),
        }
    }

    /// **A scale's halves share a frame.**
    /// A name of every length from none to the longest pushes the split point
    /// across every pair of the profile in turn; wherever it lands, a payload
    /// that carries one half of a scale carries the other, and the whole
    /// profile still reads back in order. A machine type's frames, whose
    /// heading moves the split again, likewise.
    #[test]
    fn a_scale_is_never_split_from_its_other_half() {
        let mut checked_a_split_beside_a_scale = false;
        for length in 0..=110 {
            let name = "n".repeat(length);
            let mut profile = PROFILE.to_vec();
            profile[0] = (key::NAME, name.as_str());
            let sent = written(payloads(&profile));
            assert_eq!(read_back(&sent), owned(&profile), "name of {length} bytes");

            let types = written(type_payloads(&name, &profile[2..]));
            for payload in sent.iter().chain(types.iter()) {
                for &(one, other) in key::SCALES {
                    assert_eq!(
                        value_of(payload, one).is_some(),
                        value_of(payload, other).is_some(),
                        "{one} and {other} parted in {:?}",
                        String::from_utf8_lossy(payload)
                    );
                }
            }
            // The case the rule exists for: a name length at which a greedy
            // writer would end a payload between a scale's halves.
            for window in sent.windows(2) {
                let opening = opening_unit(&window[1]);
                if window[0].len() + 1 + opening.split('\n').next().unwrap().len() <= MAX_PAYLOAD {
                    checked_a_split_beside_a_scale = true;
                }
            }
        }
        assert!(checked_a_split_beside_a_scale, "no name length put the split beside a scale");

        // The fixture itself: the battery's halves open the second payload together.
        let sent = written(payloads(PROFILE));
        assert!(sent[1].starts_with(b"battery.empty_mv=3000\nbattery.full_mv=4200"));
    }

    /// Half a scale is not written: a half whose partner is not the very next
    /// pair is skipped, in either order the two are given.
    #[test]
    fn half_a_scale_is_not_written() {
        let alone = written(payloads(&[(key::MOISTURE_DRY_MV, "2005")]));
        assert!(alone.is_empty());

        let apart = [(key::MOISTURE_DRY_MV, "2005"), (key::NAME, "fern"), (key::MOISTURE_WET_MV, "790")];
        assert_eq!(read_back(&written(payloads(&apart))), owned(&[(key::NAME, "fern")]));

        // Wet before dry is still the two halves of one scale, side by side.
        let reversed = [(key::BATTERY_FULL_MV, "4200"), (key::BATTERY_EMPTY_MV, "3000")];
        assert_eq!(read_back(&written(payloads(&reversed))), owned(&reversed));

        // A half next to the other scale's half is still alone; then a whole one.
        let mixed = [
            (key::MOISTURE_DRY_MV, "2005"),
            (key::BATTERY_FULL_MV, "4200"),
            (key::BATTERY_EMPTY_MV, "3000"),
        ];
        assert_eq!(read_back(&written(payloads(&mixed))), owned(&mixed[1..]));

        // Clearing a scale is both halves empty, which is written.
        let cleared = [(key::MOISTURE_DRY_MV, ""), (key::MOISTURE_WET_MV, "")];
        assert_eq!(written(payloads(&cleared)), vec![b"moisture.dry_mv=\nmoisture.wet_mv=".to_vec()]);

        // Every scale's halves are side by side in `key::ALL`, the order a
        // profile is sent in, and every scale key is a key.
        for &(one, other) in key::SCALES {
            let at = key::ALL.iter().position(|name| *name == one).expect("a scale key is in ALL");
            assert_eq!(key::ALL.get(at + 1), Some(&other), "{one} and {other} are not side by side in ALL");
        }
    }

    /// A scale too long for an empty payload is not cut: a cut number is a
    /// different number. The pairs around it still go.
    #[test]
    fn a_scale_too_long_for_any_payload_is_skipped_not_cut() {
        let huge = "9".repeat(100);
        let pairs = [
            (key::NAME, "fern"),
            (key::MOISTURE_DRY_MV, huge.as_str()),
            (key::MOISTURE_WET_MV, "790"),
            (key::MACHINE, "ch32v003"),
        ];
        let sent = written(payloads(&pairs));
        assert_eq!(read_back(&sent), owned(&[(key::NAME, "fern"), (key::MACHINE, "ch32v003")]));
    }

    /// **A pair that does not fit beside the one pair already in a payload
    /// starts the next payload, whole.** The split at its smallest: a payload
    /// of exactly one pair. A writer that split only after two would cut the
    /// second pair to fit instead -- `machine=ch` -- or drop it.
    #[test]
    fn a_pair_that_does_not_fit_beside_a_single_pair_starts_the_next_whole() {
        let name = "x".repeat(112);
        let pairs = [(key::NAME, name.as_str()), (key::MACHINE, "ch32v003")];
        let sent = written(payloads(&pairs));
        // 5 + 112 = 117 bytes, and "\nmachine=ch32v003" would make it 134.
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].len(), key::NAME.len() + 1 + 112);
        assert_eq!(sent[1], b"machine=ch32v003".to_vec());
        assert_eq!(read_back(&sent), owned(&pairs));
    }

    /// **A value the writer would empty is left out, not sent as a clear.** An
    /// empty value means "clear", so a non-empty one cut to nothing -- at a
    /// control character, or to fit -- must not become one. A value that was
    /// empty to begin with is a clear, and is written.
    #[test]
    fn a_value_the_writer_would_empty_is_left_out_not_sent_as_a_clear() {
        // Cut to nothing at its first character, a control character.
        assert!(written(payloads(&[(key::NAME, "\tfern")])).is_empty());
        let pairs = [(key::NAME, "\nforgotten=1"), (key::MACHINE, "ch32v003")];
        assert_eq!(read_back(&written(payloads(&pairs))), owned(&[(key::MACHINE, "ch32v003")]));

        // One half of a scale emptied takes the other with it.
        let scale = [(key::BATTERY_EMPTY_MV, "\r3000"), (key::BATTERY_FULL_MV, "4200")];
        assert!(written(payloads(&scale)).is_empty());

        // Cut to nothing to fit: a key that leaves no room for a value, and a
        // key that leaves one byte for a two-byte character.
        let no_room = "k".repeat(MAX_PAYLOAD - 1);
        assert!(written(payloads(&[(no_room.as_str(), "value")])).is_empty());
        let one_byte = "k".repeat(MAX_PAYLOAD - 2);
        assert!(written(payloads(&[(one_byte.as_str(), "éé")])).is_empty());
        // And a key with no room even for its `=`.
        let too_long = "k".repeat(MAX_PAYLOAD);
        assert!(written(payloads(&[(too_long.as_str(), "")])).is_empty());

        // An empty value given as one is a clear, and goes.
        assert_eq!(written(payloads(&[(key::NAME, "")])), vec![b"name=".to_vec()]);
        assert_eq!(written(payloads(&[(no_room.as_str(), "")])), vec![format!("{no_room}=").into_bytes()]);
    }

    /// The longest value a key can carry is a payload's length less the key
    /// and its `=`. That one fits whole; one byte more is cut back to it.
    #[test]
    fn a_maximum_length_value_fits_and_one_byte_more_is_cut() {
        let longest = MAX_PAYLOAD - key::NAME.len() - 1;
        let value = "x".repeat(longest);
        let pairs = [(key::NAME, value.as_str())];
        let sent = written(payloads(&pairs));
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].len(), MAX_PAYLOAD);
        assert_eq!(read_back(&sent), owned(&pairs));

        let over = "x".repeat(longest + 1);
        let pairs = [(key::NAME, over.as_str())];
        let sent = written(payloads(&pairs));
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].len(), MAX_PAYLOAD);
        assert_eq!(read_back(&sent)[0].1, value);

        // And a payload of either encodes into a frame.
        let mut frame = [0u8; MAX_FRAME];
        assert_eq!(encode(1, 0, kind::DEVICE, &sent[0], &mut frame), Some(MAX_FRAME));
    }

    /// A cut that would land inside a character walks back to its start: the
    /// text stays UTF-8, and is one byte short of the limit rather than one
    /// byte of a two-byte character over it.
    #[test]
    fn a_multi_byte_value_is_cut_on_a_character_boundary() {
        let room = MAX_PAYLOAD - key::NAME.len() - 1;
        // "é" is two bytes, and `room` is odd, so the limit falls inside one.
        assert_eq!(room % 2, 1, "the limit must fall inside a character for this test to mean anything");
        let value = "é".repeat(room);
        let pairs = [(key::NAME, value.as_str())];
        let sent = written(payloads(&pairs));
        assert_eq!(sent.len(), 1);
        let back = read_back(&sent);
        assert_eq!(back[0].1.len(), room - 1);
        assert!(back[0].1.chars().all(|character| character == 'é'));

        // Three- and four-byte characters too, at every cut.
        for at_most in 0..12 {
            for text in ["日本語のテキスト", "🌱🌱🌱", "aé日🌱"] {
                let piece = cut(text, at_most);
                assert!(piece.len() <= at_most);
                assert!(text.starts_with(piece));
            }
        }
    }

    #[test]
    fn an_empty_value_is_carried_and_read_as_empty() {
        let pairs = [(key::NAME, ""), (key::TEMPERATURE_OFFSET_CENTICELSIUS, "-150")];
        let sent = written(payloads(&pairs));
        assert_eq!(sent[0], b"name=\ntemperature.offset_centicelsius=-150".to_vec());
        assert_eq!(read_back(&sent), owned(&pairs));
        assert_eq!(value_of(&sent[0], key::NAME), Some(""));
        // Empty is a value; absent is not.
        assert_eq!(value_of(&sent[0], key::MACHINE), None);
    }

    /// The format grows by adding keys, so a receiver built today must read a
    /// payload carrying keys it has never heard of -- and the writer must
    /// carry them.
    #[test]
    fn unknown_keys_are_carried_and_read_past() {
        let pairs = [("colour", "green"), (key::NAME, "tall fern"), ("soil.ph_tenths", "65")];
        let sent = written(payloads(&pairs));
        assert_eq!(read_back(&sent), owned(&pairs));
        assert_eq!(value_of(&sent[0], key::NAME), Some("tall fern"));

        let mut frame = [0u8; MAX_FRAME];
        let length = encode(1, 0, kind::DEVICE, &sent[0], &mut frame).unwrap();
        assert!(believable(&decode(&frame[..length]).unwrap()), "an unknown key is not noise");
    }

    #[test]
    fn the_first_equals_sign_splits_and_a_value_may_hold_more() {
        let pairs = [(key::NAME, "a=b=c"), (key::MACHINE, "=")];
        let sent = written(payloads(&pairs));
        assert_eq!(sent[0], b"name=a=b=c\nmachine==".to_vec());
        assert_eq!(read_back(&sent), owned(&pairs));
    }

    #[test]
    fn a_trailing_newline_or_none_reads_the_same() {
        let without: Vec<_> = pairs(b"name=fern\nmachine=mailbox").collect();
        let with: Vec<_> = pairs(b"name=fern\nmachine=mailbox\n").collect();
        assert_eq!(without, vec![("name", "fern"), ("machine", "mailbox")]);
        assert_eq!(with, without);
        // A blank line, or a line that is not a pair, is passed over.
        let loose: Vec<_> = pairs(b"\n\nname=fern\nnonsense\n=nokey\nmachine=mailbox\n\n").collect();
        assert_eq!(loose, without);
    }

    /// A newline inside a value would end the pair and make the rest a pair of
    /// its own, so the writer cuts the value there -- the one thing it may not
    /// carry, and the reason a value cannot spoof a key.
    #[test]
    fn a_value_is_cut_at_its_first_newline() {
        let pairs = [(key::NAME, "fern\nforgotten=1"), (key::MACHINE, "tab\there")];
        let sent = written(payloads(&pairs));
        assert_eq!(read_back(&sent), owned(&[(key::NAME, "fern"), (key::MACHINE, "tab")]));
        assert_eq!(value_of(&sent[0], key::FORGOTTEN), None);
    }

    #[test]
    fn a_key_that_is_not_a_key_is_skipped_not_written() {
        let pairs = [("", "empty"), ("two words", "space"), ("a=b", "equals"), ("clé", "accent"), (key::NAME, "kept")];
        let sent = written(payloads(&pairs));
        assert_eq!(read_back(&sent), owned(&[(key::NAME, "kept")]));
    }

    #[test]
    fn nothing_to_say_is_no_payload() {
        assert_eq!(payloads(&[]).count(), 0);
        assert_eq!(payloads(&[("", "skipped")]).count(), 0);
        assert_eq!(type_payloads("ch32v003", &[]).count(), 0);
        // A type with no name could be filed nowhere.
        assert_eq!(type_payloads("", &[(key::MOISTURE_DRY_MV, "2005")]).count(), 0);
    }

    /// Bytes that are not UTF-8 hold no pairs, are not believed, and print as
    /// what they are -- and none of it panics.
    #[test]
    fn garbage_is_not_a_profile() {
        let garbage: [&[u8]; 5] = [
            &[0xFF, 0xFE, b'=', b'1'],
            b"name=fern\xC3",   // a two-byte character cut in half
            &[0xC3, 0xA9, 0xE2],
            &[0x00; 16],
            b"name=fern\x07",   // a control character in the value
        ];
        for bytes in garbage {
            let _ = pairs(bytes).count();
            let _ = value_of(bytes, key::NAME);
            let shown = format!("{}", OnOneLine(bytes));
            assert!(!shown.is_empty());
            let frame = Frame { machine_id: 1, seq: 0, kind: kind::DEVICE, payload: bytes };
            assert!(!believable(&frame), "{bytes:?} was believed");
        }
        assert_eq!(pairs(&[0xFF, b'a', b'=', b'b']).count(), 0, "not UTF-8: no pairs at all");
        assert_eq!(format!("{}", OnOneLine(&[0xFF])), "not UTF-8 text");
    }

    /// A machine type's payloads each begin with its `machine` pair, however
    /// many there are, so each frame says which type it describes.
    #[test]
    fn every_payload_of_a_type_names_the_type() {
        let defaults = [
            (key::MOISTURE_DRY_MV, "2005"),
            (key::MOISTURE_WET_MV, "790"),
            (key::BATTERY_EMPTY_MV, "3000"),
            (key::BATTERY_FULL_MV, "4200"),
            (key::TEMPERATURE_OFFSET_CENTICELSIUS, "0"),
            (key::MOISTURE_ALERT_BELOW_PERCENT, "30"),
            (key::BATTERY_ALERT_BELOW_PERCENT, "20"),
            (key::TEMPERATURE_ALERT_BELOW_CENTICELSIUS, "200"),
            (key::TEMPERATURE_ALERT_ABOVE_CENTICELSIUS, "3500"),
            // Said by the heading already, so not said twice.
            (key::MACHINE, "ch32v003"),
        ];
        let sent = written(type_payloads("ch32v003", &defaults));
        assert!(sent.len() > 1, "expected the defaults to need several frames");
        let mut merged = Vec::new();
        for payload in &sent {
            assert!(payload.starts_with(b"machine=ch32v003\n"));
            assert_eq!(pairs(payload).filter(|(name, _)| *name == key::MACHINE).count(), 1);
            for pair in pairs(payload).skip(1) {
                merged.push((pair.0.to_string(), pair.1.to_string()));
            }
        }
        assert_eq!(merged, owned(&defaults[..defaults.len() - 1]));
    }

    /// **The envelope's two meanings, and who believes which.** The node rule
    /// refuses a profile at every machine id; the profile rule takes
    /// one about a device, and one about a type only when it names the type.
    #[test]
    fn a_profile_is_believed_only_by_the_profile_rule() {
        let mut frame = [0u8; MAX_FRAME];

        let device = written(payloads(&[(key::NAME, "tall fern")]));
        let length = encode(0x1234_5678, 7, kind::DEVICE, &device[0], &mut frame).unwrap();
        let about_a_device = decode(&frame[..length]).unwrap();
        assert!(believable(&about_a_device));
        assert!(!crate::believable(&about_a_device), "a node's rule must not take the panel's word as the device's");

        let scale = [(key::MOISTURE_DRY_MV, "2005"), (key::MOISTURE_WET_MV, "790")];
        let machine_type = written(type_payloads("ch32v003", &scale));
        let length = encode(0, 8, kind::DEVICE, &machine_type[0], &mut frame).unwrap();
        let about_a_type = decode(&frame[..length]).unwrap();
        assert!(believable(&about_a_type));
        assert!(!crate::believable(&about_a_type));

        // Machine id 0 with no type named: a profile of nothing.
        let length = encode(0, 9, kind::DEVICE, &device[0], &mut frame).unwrap();
        assert!(!believable(&decode(&frame[..length]).unwrap()));
        let length = encode(0, 9, kind::DEVICE, b"machine=", &mut frame).unwrap();
        assert!(!believable(&decode(&frame[..length]).unwrap()));

        // Empty is not a profile either, and no other kind is one.
        let length = encode(0x1234_5678, 10, kind::DEVICE, b"", &mut frame).unwrap();
        assert!(!believable(&decode(&frame[..length]).unwrap()));
        let length = encode(0x1234_5678, 11, kind::FAULT, b"name=fern", &mut frame).unwrap();
        assert!(!believable(&decode(&frame[..length]).unwrap()));

        // The kind is known to the protocol, and is the one kind that does not
        // name its sender.
        assert!(kind::known(kind::DEVICE));
        assert!(!kind::names_its_sender(kind::DEVICE));
        for other in [kind::HELLO, kind::MOISTURE, kind::PANEL, kind::RELAY, kind::PING] {
            assert!(kind::names_its_sender(other));
        }
        assert!(!kind::names_its_sender(18), "an undefined kind names nobody");
    }

    /// **The later value wins when a key repeats**, in one payload as across
    /// several -- and that includes `machine` in a type's frame, so a type
    /// frame whose last `machine` is empty names no type and is not believed.
    #[test]
    fn a_repeated_key_takes_its_later_value() {
        assert_eq!(value_of(b"name=a\nname=b", key::NAME), Some("b"));
        assert_eq!(value_of(b"name=a\nmachine=x\nname=", key::NAME), Some(""));

        let mut frame = [0u8; MAX_FRAME];
        let length = encode(0, 1, kind::DEVICE, b"machine=ch32v003\nmachine=", &mut frame).unwrap();
        assert!(!believable(&decode(&frame[..length]).unwrap()), "the last machine is empty");
        let length = encode(0, 2, kind::DEVICE, b"machine=\nmachine=ch32v003", &mut frame).unwrap();
        assert!(believable(&decode(&frame[..length]).unwrap()), "the last machine names a type");
    }

    /// **The noise checks**: a line that is not a pair the writer could have
    /// written makes the whole frame unbelievable, at a device's machine id as
    /// at a type's. These are what stand between a forwarded 433 capture that
    /// passed its CRC and a renamed device -- the reader, which is lenient,
    /// would pass most of them over.
    #[test]
    fn a_line_that_is_not_a_writable_pair_is_not_believed() {
        let refused: [&[u8]; 7] = [
            b"two words=x",               // a space in the key
            b"=x",                        // no key at all
            b"name=x\nnonsense",          // a line with no `=`
            b"name=x\n=y",                // an empty key after a good pair
            "clé=x".as_bytes(),           // a key outside ASCII
            b"name=x\nmachine=a\tb",      // a control character in a value
            b"name\x7f=x",                // DEL is not printable
        ];
        let mut frame = [0u8; MAX_FRAME];
        for payload in refused {
            for machine_id in [0x1234_5678, 0] {
                // A type frame also gets its `machine`, so only the bad line can refuse it.
                let mut bytes = Vec::new();
                if machine_id == 0 {
                    bytes.extend_from_slice(b"machine=ch32v003\n");
                }
                bytes.extend_from_slice(payload);
                let length = encode(machine_id, 3, kind::DEVICE, &bytes, &mut frame).unwrap();
                let decoded = decode(&frame[..length]).unwrap();
                assert!(!believable(&decoded), "{:?} at {machine_id:08X} was believed", String::from_utf8_lossy(&bytes));
            }
        }

        // Blank lines are not noise: the reader passes over them, and so does
        // the check. The same pairs with them and without are both believed.
        for payload in [&b"name=x\n\nmachine=y\n"[..], &b"name=x\nmachine=y"[..]] {
            let length = encode(0x1234_5678, 4, kind::DEVICE, payload, &mut frame).unwrap();
            assert!(believable(&decode(&frame[..length]).unwrap()));
        }
    }

    /// **A forwarder finds a profile wherever a datagram holds one**: alone,
    /// about a type, or inside a bundle behind a reading -- and nothing that
    /// is not one, whole and with its CRC.
    #[test]
    fn a_forwarder_finds_a_profile_in_any_datagram_that_holds_one() {
        let mut profile = [0u8; MAX_FRAME];
        let profile_length = encode(0x1234_5678, 1, kind::DEVICE, b"name=fern", &mut profile).unwrap();
        let profile = &profile[..profile_length];
        let mut about_a_type = [0u8; MAX_FRAME];
        let type_length = encode(0, 2, kind::DEVICE, b"machine=ch32v003", &mut about_a_type).unwrap();
        let mut reading = [0u8; MAX_FRAME];
        let reading_length = encode(0x1234_5678, 3, kind::MOISTURE, &[0x05, 0x84, 0, 0, 0, 0], &mut reading).unwrap();
        let reading = &reading[..reading_length];

        assert!(holds_a_profile(profile));
        assert!(holds_a_profile(&about_a_type[..type_length]));
        // A bundle, as a relay sends one: the profile is the second frame.
        assert!(holds_a_profile(&[reading, profile].concat()));

        assert!(!holds_a_profile(reading));
        assert!(!holds_a_profile(&[reading, reading].concat()));
        assert!(!holds_a_profile(b""));
        assert!(!holds_a_profile(b"name=fern"), "the text alone is no frame");
        // A profile whose CRC fails is not a frame at all.
        let mut broken = profile.to_vec();
        let last = broken.len() - 1;
        broken[last] ^= 0xFF;
        assert!(!holds_a_profile(&broken));
    }

    #[test]
    fn a_log_line_shows_every_pair() {
        assert_eq!(
            format!("{}", OnOneLine(b"name=tall fern\nmachine=ch32v003\nmoisture.dry_mv=2005")),
            "name=tall fern; machine=ch32v003; moisture.dry_mv=2005"
        );
        assert_eq!(format!("{}", OnOneLine(b"")), "no pairs");
    }

    /// **A heading is two short pairs, and reads back as it was written** --
    /// the cost the doc counts per forward is held here: 33 bytes at a
    /// two-digit strength on channel 1, 14 off 433.
    #[test]
    fn a_heading_is_short_and_reads_back() {
        let espnow = heading(Some(-75), "nr1");
        assert_eq!(espnow.as_bytes(), b"heard.rssi_dbm=-75\nheard.link=nr1");
        assert_eq!(espnow.as_bytes().len(), 33);
        assert_eq!(heard(espnow.as_bytes()), Some(Heard { rssi_dbm: Some(-75), link: "nr1" }));

        let radio_433 = heading(None, LINK_433);
        assert_eq!(radio_433.as_bytes(), b"heard.link=433");
        assert_eq!(radio_433.as_bytes().len(), 14);
        assert_eq!(heard(radio_433.as_bytes()), Some(Heard { rssi_dbm: None, link: "433" }));

        // The longest a real one gets: -100 dBm on channel 13.
        assert_eq!(heading(Some(-100), "lr13").as_bytes().len(), 35);

        // Encoded, it is believed as a profile and refused as a node's frame.
        let mut frame = [0u8; MAX_FRAME];
        let length = encode(0x1234_5678, 1, kind::DEVICE, espnow.as_bytes(), &mut frame).unwrap();
        assert_eq!(length, 8 + 33 + 2, "a heading frame is 43 bytes on the wire");
        let decoded = decode(&frame[..length]).unwrap();
        assert!(believable(&decoded));
        assert!(!crate::believable(&decoded));
    }

    /// Not a heading: no link, an empty one; and a strength that is not a
    /// number is passed over, not taken as zero.
    #[test]
    fn a_payload_without_a_link_is_not_a_heading() {
        assert_eq!(heard(b"name=fern"), None);
        assert_eq!(heard(b"heard.rssi_dbm=-40"), None);
        assert_eq!(heard(b"heard.link="), None);
        assert_eq!(heard(b"heard.rssi_dbm=loud\nheard.link=nr1"), Some(Heard { rssi_dbm: None, link: "nr1" }));
        // A link word with a line break in it is left out rather than sent
        // half: the heading then carries only what it can say whole.
        assert_eq!(heading(Some(-60), "nr1\nforgotten=1").as_bytes(), b"heard.rssi_dbm=-60\nheard.link=nr1");
        assert_eq!(heading(None, "").as_bytes(), b"");
    }

    #[test]
    fn decimal_writes_every_i32() {
        let mut buffer = [0u8; 12];
        for value in [0, 7, -7, 42, -75, -100, 1_000_000, i32::MAX, i32::MIN] {
            assert_eq!(decimal(value, &mut buffer), format!("{value}"));
        }
    }

    /// **A request is the profile read the other way round**: wanted keys
    /// empty, none for everything -- about a device, a type, or everything.
    #[test]
    fn a_request_names_what_it_asks_about_and_which_keys() {
        let mut frame = [0u8; MAX_FRAME];

        let everything_about = request_payload(None, &[]);
        assert_eq!(everything_about.as_bytes(), b"");
        let length = encode(0x1234_5678, 1, kind::DEVICE, everything_about.as_bytes(), &mut frame).unwrap();
        assert_eq!(
            request(&decode(&frame[..length]).unwrap()),
            Some(Request::Device { machine_id: 0x1234_5678, asked: Asked::EVERYTHING })
        );

        let names = request_payload(None, &[key::NAME, key::MOISTURE_DRY_MV]);
        assert_eq!(names.as_bytes(), b"name=\nmoisture.dry_mv=");
        let length = encode(0x1234_5678, 2, kind::DEVICE, names.as_bytes(), &mut frame).unwrap();
        let Some(Request::Device { asked, .. }) = request(&decode(&frame[..length]).unwrap()) else {
            panic!("a device request");
        };
        assert!(asked.wants(key::NAME));
        assert!(asked.wants(key::MOISTURE_WET_MV), "half a scale asked brings the other half");
        assert!(!asked.wants(key::BATTERY_FULL_MV));
        assert!(!asked.everything());

        let a_type = request_payload(Some("ch32v003"), &[]);
        assert_eq!(a_type.as_bytes(), b"machine=ch32v003");
        let length = encode(0, 3, kind::DEVICE, a_type.as_bytes(), &mut frame).unwrap();
        assert_eq!(
            request(&decode(&frame[..length]).unwrap()),
            Some(Request::Type { machine: "ch32v003", asked: Asked::EVERYTHING })
        );

        let length = encode(0, 4, kind::DEVICE, b"", &mut frame).unwrap();
        assert_eq!(request(&decode(&frame[..length]).unwrap()), Some(Request::Everything));
    }

    /// A profile is not a request, nor is noise, nor a request that asks a
    /// type about nothing; a key this protocol does not know is passed over.
    #[test]
    fn what_is_not_a_request_is_refused() {
        let mut frame = [0u8; MAX_FRAME];
        let refused: [(u32, &[u8]); 7] = [
            (0x1234_5678, b"name=tall fern"),         // a profile: a value
            (0x1234_5678, b"machine=ch32v003"),       // a type named for a device
            (0, b"name="),                            // keys, but which type?
            (0x1234_5678, b"two words="),             // not a key
            (0x1234_5678, b"name"),                   // not a pair
            (0x1234_5678, b"name=\x07"),              // a control character
            (0x1234_5678, &[0xFF, b'=']),             // not UTF-8
        ];
        for (machine_id, payload) in refused {
            let length = encode(machine_id, 5, kind::DEVICE, payload, &mut frame).unwrap();
            let decoded = decode(&frame[..length]).unwrap();
            assert_eq!(request(&decoded), None, "{:?}", String::from_utf8_lossy(payload));
        }
        // Another kind is never one.
        let length = encode(0x1234_5678, 6, kind::FAULT, b"", &mut frame).unwrap();
        assert_eq!(request(&decode(&frame[..length]).unwrap()), None);

        // An unknown key asks for nothing in particular, and the rest stands.
        let length = encode(0x1234_5678, 7, kind::DEVICE, b"colour=\nname=", &mut frame).unwrap();
        let Some(Request::Device { asked, .. }) = request(&decode(&frame[..length]).unwrap()) else {
            panic!("a device request");
        };
        assert!(asked.wants(key::NAME) && !asked.wants(key::MACHINE));
        let length = encode(0x1234_5678, 8, kind::DEVICE, b"colour=", &mut frame).unwrap();
        assert_eq!(
            request(&decode(&frame[..length]).unwrap()),
            Some(Request::Device { machine_id: 0x1234_5678, asked: Asked::EVERYTHING }),
            "only unknown keys: everything, which holds whatever they were"
        );
    }

    /// Too many keys for one payload asks for everything instead -- and every
    /// key of the protocol is one a request can name with its bit.
    #[test]
    fn a_request_too_long_for_a_payload_asks_for_everything() {
        let all = request_payload(Some("ch32v003"), key::ALL);
        assert_eq!(all.as_bytes(), b"machine=ch32v003", "the heading alone");
        assert!(key::ALL.len() <= 32, "a request's bits hold 32 keys");
        let mut every = Asked::EVERYTHING;
        for name in key::ALL {
            every = every.with(name);
        }
        for name in key::ALL {
            assert!(every.wants(name));
        }
        assert_eq!(Asked::EVERYTHING.and(every), Asked::EVERYTHING, "everything absorbs");
        assert_eq!(Asked::EVERYTHING.with(key::NAME).and(Asked::EVERYTHING.with(key::MACHINE)).wants(key::MACHINE), true);
    }

    /// The protocol's keys are all keys the writer will write.
    #[test]
    fn every_defined_key_is_a_usable_key() {
        for name in key::ALL {
            assert!(usable_key(name), "{name:?}");
        }
        // And none is defined twice.
        for (index, name) in key::ALL.iter().enumerate() {
            assert!(!key::ALL[index + 1..].contains(name), "{name:?} twice");
        }
    }

    /// **The table in doc/msp.md names exactly these keys.** Counts are
    /// counted rather than asserted, and the same goes for lists: a key added
    /// here and not documented, or documented and not defined, fails here
    /// rather than drifting.
    #[test]
    fn the_documented_keys_are_the_defined_keys() {
        // `include_str!` reads the file at compile time, relative to this one.
        let document = include_str!("../../../doc/msp.md");
        let start = document.find("\n### type 9").expect("doc/msp.md has a type 9 section");
        let section = &document[start + 1..];
        // The section ends at the next heading of its level or above; the
        // `####` headings inside it are its own.
        let mut end = section.len();
        for heading in ["\n### ", "\n## "] {
            if let Some(at) = section[1..].find(heading) {
                end = end.min(at + 1);
            }
        }
        let section = &section[..end];

        let mut documented = Vec::new();
        for line in section.lines() {
            // A row of the key table starts with the key in backticks.
            let Some(row) = line.strip_prefix("| `") else { continue };
            let Some((name, _)) = row.split_once('`') else { continue };
            documented.push(name);
        }
        let mut defined: Vec<&str> = key::ALL.to_vec();
        documented.sort_unstable();
        defined.sort_unstable();
        assert_eq!(documented, defined);
    }
}
