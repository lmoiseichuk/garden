//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
// `no_std` everywhere except under `cargo test`, where the harness needs std.
#![cfg_attr(not(test), no_std)]

//! MSP — the Moisture Sensor Protocol wire format (`msp.md`, beside this crate's manifest).
//!
//! Shared by the LS (this firmware) and the MCP. The SS speaks the same bytes
//! from C on a CH32V003, so **nothing here may depend on `std`, on allocation,
//! or on anything an 8 MHz RV32EC part cannot do** — the two implementations
//! have to agree byte for byte, and the cheapest way to keep them agreeing is to
//! keep this one within reach of the other.
//!
//! ## The frame
//!
//! ```text
//!  offset  size  field
//!       0     4  machineId   u32, little-endian
//!       4     2  seq         u16, low half of a persisted lifetime count
//!       6     1  type
//!       7     1  size        payload length
//!       8     n  payload
//!     8+n     2  crc16       over every preceding byte
//! ```
//!
//! Every field is naturally aligned and none of it is padding: the `u16` `seq`
//! occupies exactly the space that aligning the payload to 8 would have wasted.
//!
//! ## What is deliberately absent
//!
//! **No version field.** The header layout is frozen and the protocol extends by
//! adding message *types*, so `size` is enough for a receiver to skip one it has
//! never heard of. A header change would move the CRC's span and be rejected
//! outright rather than misread — loud, which is the tolerable failure. The one
//! edit this cannot survive is reinterpreting an existing field in place at the
//! same length.

/// Bytes before the payload.
pub const HEADER_LEN: usize = 8;
/// Bytes after it.
pub const CRC_LEN: usize = 2;
/// Longest payload any current type needs.
///
/// Sized for [`kind::FAULT`], which is free text: 128 bytes is a generous
/// sentence and leaves `MAX_FRAME` at 138, comfortably inside ESP-NOW's 250-byte
/// limit. Nothing else comes close — `hello` is 15 for the strings these devices
/// use, and [`HELLO_MAX`] at its widest. [`kind::DEVICE`] fills it too, and
/// splits across frames rather than asking for more: see [`device`].
pub const MAX_PAYLOAD: usize = 128;
/// Buffer size a caller must provide to [`encode`].
pub const MAX_FRAME: usize = HEADER_LEN + MAX_PAYLOAD + CRC_LEN;

/// OOK framing, which ESP-NOW does not use because it supplies its own.
///
/// The byte is fixed at `0x55` because a slicer needs maximum transition density
/// and DC balance to settle its AGC; only the *length* is a parameter.
pub const OOK_PREAMBLE_BYTE: u8 = 0x55;
pub const OOK_PREAMBLE_MAX: usize = 16;

/// Preamble actually put on the air, in bytes of [`OOK_PREAMBLE_BYTE`].
///
/// **Four, down from eight, and it is a transmitter-only decision.** The
/// receiver hunts for [`OOK_SYNC`] rather than counting preamble, so the two
/// ends do not have to agree and a shortened preamble is understood by every
/// existing decoder.
///
/// What it buys: a frame is ~30 bytes, so four fewer preamble bytes is an
/// eighth off the airtime -- 13 ms at 2400 bit/s -- and airtime is what the
/// small sensor spends its battery on and what exposure to interference scales
/// with.
///
/// What it risks: 0x55 is the most transition-dense pattern in the frame, and
/// it is there so the receiver's AGC and slicer can find their reference before
/// the data starts. Halving it halves that settling time. With sync failures
/// currently the dominant loss on the panel, this could go either way, which is
/// why it is one named constant rather than a literal repeated at five call
/// sites -- it can be measured and moved in one place.
pub const OOK_PREAMBLE_BYTES: usize = 4;
/// Where the frame actually begins. The preamble settles the receiver but
/// establishes no byte boundary, and `0x55` is roughly what noise looks like
/// after a slicer.
pub const OOK_SYNC: [u8; 2] = [0x2D, 0xD4];

/// How many times a frame goes on the air.
///
/// **Two, and the cost of the third is measured rather than assumed.** With
/// per-copy delivery `p`, a frame arrives with probability `1 - (1-p)^copies`,
/// and a two-ended correlator run on 2026-08-19 gave both ends of the
/// range: at the panel `p` was 96.7 %, where two copies deliver 99.9 % and a
/// third adds 0.1 %; at gate 1 `p` was 6.7 %, where two deliver 12.9 % against
/// the third's 18.7 %. The model predicted gate 1 at 18.7 % and the run measured
/// 20 %, so the arithmetic holds.
///
/// So the third copy is worth nothing on a good link and a third of the frames
/// on a bad one, and the choice is about which links the system is expected to
/// have. It is two because a relay shortens every hop toward the panel's
/// figure, and because airtime is the thing the range limit is most sensitive to
/// — the same argument that declined Reed-Solomon, with the same evidence under
/// it.
///
/// The small sensor has always sent two. The gate sent three for its ping and
/// pong, on the reasoning that an answer is the point of an exchange where a
/// reading merely repeats in ten minutes. That reasoning was sound and is not
/// forgotten; it is simply outweighed, and reversing this is one edit here
/// rather than two that can drift apart — which they had.
pub const COPIES: u8 = 2;

/// Walk a buffer holding one frame after another.
///
/// **A bundle is just concatenated frames**, which is why forwarding needs no
/// new message type. The header already carries `size`, so
/// [`ook::frame_extent`] can find where each one ends, and a relay can pack
/// several into one datagram without touching their bytes.
///
/// That the bytes are untouched is the whole point. A forwarded frame keeps the
/// sensor's own CRC, so it still validates end to end at the panel, and
/// `(machine_id, seq)` deduplication keeps working across both radios --
/// including when two relays hear the same sensor and both forward it.
/// Re-wrapping in a relay envelope would break both, or force a relay to
/// re-CRC data it did not originate.
///
/// Stops at the first thing that cannot be a frame: too few bytes for a header,
/// or a claimed length that runs past the end. Each item still has to be
/// [`decode`]d -- this finds boundaries, it does not validate.
pub struct Frames<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Frames<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        let extent = ook::frame_extent(self.rest)?;
        if extent > self.rest.len() {
            // A truncated tail. Refusing it is right: half a frame has half a
            // CRC, and guessing would hand `decode` bytes it cannot judge.
            self.rest = &[];
            return None;
        }
        let (frame, rest) = self.rest.split_at(extent);
        self.rest = rest;
        Some(frame)
    }
}

/// Iterate the frames in a buffer. One frame in, one frame out.
pub fn frames(bytes: &[u8]) -> Frames<'_> {
    Frames { rest: bytes }
}

pub mod ook;

/// Kind 9's payload: `key=value` lines, written and read. See [`kind::DEVICE`].
pub mod device;

/// Message types. Values are wire constants and must never be reused.
pub mod kind {
    /// Identity and liveness. Cold boot, then once every 24 h — a heartbeat,
    /// because with change-triggered reporting "nothing changed" and "the sensor
    /// is dead" are otherwise the same silence.
    pub const HELLO: u8 = 0;
    pub const BATTERY: u8 = 1;
    pub const MOISTURE: u8 = 2;
    pub const TEMPERATURE_VOLTS: u8 = 3;
    pub const TEMPERATURE: u8 = 4;
    /// The panel saying "I am here", sent unicast to whoever just spoke.
    ///
    /// It exists so a sensor can learn the panel's address without anyone
    /// configuring one. A sensor with no stored address broadcasts, which nobody
    /// acknowledges; the panel answers this to the sender, and the sensor keeps
    /// the source address for next time.
    ///
    /// **Sent in reply to every frame, not only to a broadcast.** This said
    /// "in reply to a broadcast" for a long time and the panel never had such a
    /// guard -- it answers each packet it takes off the queue. The consequence
    /// is worth having rather than fixing: the clock below rides on this, so
    /// every node's clock stays fresh for the cost of a frame the panel was
    /// already in a position to send, with no schedule, no request message and
    /// no handler anywhere that did not already exist. What it costs is one
    /// short unicast per received packet, on the one mains-fed device here. From then on it unicasts and gets a
    /// MAC-layer acknowledgement -- real delivery feedback rather than hope --
    /// and falls back to broadcast the moment that stops arriving.
    ///
    /// **This is the only message that travels panel-to-sensor.** The SS cannot
    /// receive it at all, which is why it is an optimisation and never a
    /// requirement: everything works without it, just unacknowledged.
    ///
    /// **It also carries the panel's clock** -- see [`crate::Panel`]. The
    /// exchange already happens whenever a node asks who the panel is, so a node
    /// that wants the time gets it for free by asking that question once a day
    /// rather than by introducing a message, a schedule or a round trip. The
    /// panel is the timekeeper for this network by construction: it is the only
    /// device with a console, a screen and somebody to set it.
    ///
    /// A node with no clock ignores the payload and reads only the source
    /// address, exactly as before. `size` is in the header, so this was a
    /// compatible change rather than a versioned one -- which is the rule the
    /// frame layout was frozen to allow.
    pub const PANEL: u8 = 5;
    /// What is wrong with the sending device, as text.
    ///
    /// **Text, not a bitfield.** A bitfield was written first and was the wrong
    /// shape: sixteen bits, allocated centrally, and a receiver that cannot name
    /// a bit it has never been told about. Text needs no shared vocabulary at
    /// all -- a sensor says what is wrong in words, and a panel that has never
    /// heard of the condition still displays it, stores it, and shows the device
    /// as unhealthy.
    ///
    /// The airtime argument for packing it small does not survive measurement:
    /// bringing the radio up costs 309 ms against a ~2 ms transmission, so a
    /// message that is forty bytes longer is free on ESP-NOW.
    ///
    /// **It is not free on 433 MHz.** There the cost is linear in length -- at
    /// 4800 bit/s NRZ, eight bytes is 13 ms, tripled for the copies -- so the SS
    /// should keep its strings terse. `"probe,cal"` rather than a sentence.
    ///
    /// No length prefix: the frame header already carries `size`, so the payload
    /// *is* the string.
    ///
    /// **Sent on every report, including when nothing is wrong**, in which case
    /// it is empty. A message that appeared only on failure would make "healthy"
    /// and "did not report this cycle" indistinguishable, and a panel would have
    /// to infer recovery from an absence. An empty fault is a positive statement
    /// that the device checked.
    pub const FAULT: u8 = 6;

    /// What a relaying node has carried.
    ///
    /// **A relay's own numbers, which nothing else can report.** Every other
    /// frame it sends belongs to somebody else -- forwarded traffic carries the
    /// *sensor's* machine id, so the panel attributes it to the sensor. That
    /// leaves the questions only the node can answer, and they are the ones that
    /// say whether a relay is in the right place: how much did it hear, how
    /// much arrived broken, how much did it pass on, and how much of that was
    /// acknowledged.
    ///
    /// A sensor's chart is water. A relay's chart is delivery, and this is what
    /// draws it -- see [`Relay`].
    pub const RELAY: u8 = 7;

    /// What the panel knows about a device -- or, with machine id 0, about a
    /// machine type -- as `key=value` lines: a **profile**. See
    /// [`crate::device`] for the format and `msp.md` for the keys.
    ///
    /// **The machine id in the envelope is the device described, not the
    /// sender.** Every other kind is the machine in its envelope speaking; this
    /// one is the panel speaking *about* it, so a receiver files the pairs
    /// under that id. Machine id 0, which no device is, means the pairs
    /// describe a machine *type*, named by their `machine` key, and carry that
    /// type's defaults.
    ///
    /// **Sent by the panel, unicast, to a registered wingman.** The wingman is
    /// forwarded every frame the panel hears, but names, calibration and alert
    /// levels live only on the panel; this is how they travel -- and in front
    /// of every forward, a short *heading* saying how the panel heard it (a
    /// gate forwarding on the bench puts one there too). **And by the wingman,
    /// unicast, to its panel**, as a *request* for a profile it lacks: the same
    /// kind with the wanted keys' values empty. Which way it travels says which
    /// it is ([`crate::device::request`]). It is never broadcast and never put
    /// on 433, and deployed sensors never see it.
    ///
    /// **A kind of its own, because the envelope means something different.**
    /// Carrying this in an existing kind would reinterpret that kind's machine
    /// id in place -- the one edit the frozen header cannot survive. A new kind
    /// is skipped by `size` wherever it is not understood, and
    /// [`crate::believable`] refuses it outright: it is not a node's frame, and
    /// a panel or relay that filed it under its machine id would be recording a
    /// device as heard when it was only described. [`crate::device::believable`]
    /// is the check for the one receiver that wants it.
    ///
    /// Nine rather than eight: eight is held for the planned "frame that
    /// waited" -- see [`known`].
    pub const DEVICE: u8 = 9;

    /// "Are you there, and what time do you think it is?"
    ///
    /// **A bench and field-survey message, not part of the sensor network.**
    /// Nothing in a deployed system sends one: sensors are transmit-only and the
    /// panel has nothing to ask. It exists so two gates can measure a link by
    /// walking one of them around, which is the only way to learn where a sensor
    /// will and will not be heard from.
    ///
    /// High numbers on purpose. The sensor types are counted from zero and will
    /// grow upward as the system does; these are counted down from the top, so
    /// the two ranges cannot collide by accident.
    pub const PING: u8 = 0xFF;

    /// The answer to a [`PING`], carrying the responder's own clock.
    ///
    /// **A separate type, and that is what makes the exchange terminate.** If a
    /// reply were itself a ping, two devices that both answer would trade frames
    /// until one of them was switched off. A pong asks for nothing, so it ends
    /// the exchange by construction rather than by a rule somebody has to
    /// remember.
    pub const PONG: u8 = 0xFE;

    /// Whether this protocol defines `kind` at all.
    ///
    /// **Every type above, and nothing else.** Type 8 is deliberately absent:
    /// it wrapped queued frames for one day (30 August 2026) and was dropped,
    /// and no node in the field was built in that window. It is planned again,
    /// as a frame that waited and when it was taken (`msp.md`), which is
    /// why [`DEVICE`] took 9. Add a new type here in the same commit that
    /// defines it, or a panel and relays running this will refuse it.
    pub fn known(kind: u8) -> bool {
        matches!(
            kind,
            HELLO | BATTERY | MOISTURE | TEMPERATURE_VOLTS | TEMPERATURE | PANEL | FAULT | RELAY | DEVICE
                | PING | PONG
        )
    }

    /// Whether a frame of this kind carries its **sender's** machine id.
    ///
    /// Every known kind but [`DEVICE`] does: a hello, a reading, a relay's
    /// counters or a ping is the machine in its envelope speaking. A
    /// profile is the panel speaking *about* the machine in its envelope.
    /// Anything that takes the envelope to mean "this device was heard" -- the
    /// panel's store, a relay's queue, the wingman's screen -- must ask this
    /// rather than [`known`], or a profile would make a device look alive.
    pub fn names_its_sender(kind: u8) -> bool {
        // A `const` can be a pattern in a `match`: this arm is taken when
        // `kind` equals `DEVICE`. The `other` arm binds whatever is left.
        match kind {
            DEVICE => false,
            other => known(other),
        }
    }
}

/// Whether a decoded frame could have come from a node of this network.
///
/// **A 16-bit CRC is passed by chance about once in 65 536 captures**, and a
/// 433 MHz receiver captures noise all day. On 2026-09-23 the panel held two
/// files for devices that never existed: machine 02C10718 sending type 18,
/// which is not a type, and machine 00000000, which no sensor can be -- the
/// panel sends its own frames as machine 0. Each was one noise capture that
/// passed its CRC and was filed as a new device.
///
/// Only ten of the 256 type values are frames a node sends, so checking the
/// type turns away about 96 % of such accidents at no cost, and machine 0 the
/// rest of what was seen. What a check like this cannot catch is noise that
/// lands on a defined type and a plausible id -- one in about 1.7 million
/// captures, which a phantom that never sends again reveals for itself.
///
/// **A [`kind::DEVICE`] frame is never believed here**, whatever its machine
/// id: it is the panel describing a device, not the device speaking -- see
/// [`kind::names_its_sender`]. The wingman, which is the one receiver that
/// wants it, checks it with [`device::believable`] instead.
pub fn believable(frame: &Frame) -> bool {
    frame.machine_id != 0 && kind::names_its_sender(frame.kind)
}

/// The payload of a [`kind::PING`] or [`kind::PONG`]: one clock, in seconds.
///
/// **The ping carries the asker's time and the pong carries the answerer's**, so
/// a single exchange measures the link and compares two clocks at once. A device
/// whose own clock is unset adopts the time it is pinged with — which is how a
/// battery-powered gate with no console ends up timestamping its own log in a
/// way that lines up with the desk it is being surveyed from.
/// Type 5's payload: the panel announcing itself, and the time it thinks it is.
///
/// Same four bytes as [`Ping`], and deliberately a separate type rather than a
/// reuse: these two travel in opposite directions and mean different things. A
/// ping *asks*, and its time is an offer the answerer may decline. This
/// *answers*, and its time is authoritative — the panel is the only device on
/// this network anybody sets by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panel {
    pub seconds: u32,
}

impl Panel {
    pub const LEN: usize = 4;

    pub fn write(&self, out: &mut [u8; Self::LEN]) {
        out.copy_from_slice(&self.seconds.to_le_bytes());
    }

    /// `None` when the payload is too short — which is what an older panel that
    /// sent type 5 empty looks like, and is not an error.
    pub fn read(bytes: &[u8]) -> Option<Panel> {
        if bytes.len() < Self::LEN {
            return None;
        }
        Some(Panel {
            seconds: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        })
    }
}

pub struct Ping {
    pub seconds: u32,
}

impl Ping {
    pub const LEN: usize = 4;

    pub fn write(&self, out: &mut [u8; Self::LEN]) {
        out.copy_from_slice(&self.seconds.to_le_bytes());
    }

    pub fn read(bytes: &[u8]) -> Option<Ping> {
        if bytes.len() < Self::LEN {
            return None;
        }
        Some(Ping {
            seconds: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        })
    }
}

/// The threshold for "is this clock believable" lives in the `clock` crate, as
/// `clock::VALID_FROM`. A copy sat here for a while, and the panel ended up
/// testing one of them in one function and the other fifty lines away in the
/// next. `msp` stays dependency-free -- the small sensor speaks these bytes on
/// a CH32V003 and pulls this crate in unmodified -- so the fix was to delete
/// the copy rather than to depend on `clock`.

/// A reading: three millivolt figures, self-describing.
///
/// Bounds ride every message so a receiver that has never met this node can
/// render it immediately, and no configuration is shared between devices. A
/// bound of zero means **not calibrated** — the panel shows raw millivolts and
/// flags the node rather than inventing a scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub minimum_mv: u16,
    pub current_mv: u16,
    pub maximum_mv: u16,
}

impl Reading {
    pub const LEN: usize = 6;

    pub fn write(&self, out: &mut [u8; Self::LEN]) {
        out[0..2].copy_from_slice(&self.minimum_mv.to_le_bytes());
        out[2..4].copy_from_slice(&self.current_mv.to_le_bytes());
        out[4..6].copy_from_slice(&self.maximum_mv.to_le_bytes());
    }

    pub fn read(bytes: &[u8]) -> Option<Reading> {
        if bytes.len() < Self::LEN {
            return None;
        }
        Some(Reading {
            minimum_mv: u16::from_le_bytes([bytes[0], bytes[1]]),
            current_mv: u16::from_le_bytes([bytes[2], bytes[3]]),
            maximum_mv: u16::from_le_bytes([bytes[4], bytes[5]]),
        })
    }

    /// Whether this node has been calibrated for this channel.
    pub fn calibrated(&self) -> bool {
        self.minimum_mv != 0 && self.maximum_mv != 0 && self.maximum_mv != self.minimum_mv
    }
}

/// The `hello` payload: who this is, and how much it has ever said.
///
/// ## Length-prefixed since 2026-08-19, and the reason was the radio
///
/// This was fixed-width and NUL-padded, which is the obvious choice for a node
/// that builds it with two `memcpy`s. It was also, measurably, the worst frame
/// in the protocol to put on an OOK link.
///
/// A run of identical bits is **one unbroken pulse** on the air, and the RMT
/// ends a capture on any pulse longer than its window — see
/// [`ook::idle_gap`](crate::ook::idle_gap). The padded layout ended with three
/// NULs of version pad, then a `lifetime_messages` of zero on a device's *first*
/// hello, then the top of the CRC: **42 identical bits**, which no window can
/// outlast below about 1313 bit/s.
///
/// That the worst frame was also the *first* one made it worse than a slow-rate
/// curiosity. A node whose first hello truncates never gets a reply, so it never
/// learns the panel's address, so it sends another first hello.
///
/// The layout below has no padding to run on, and spends the counter as a
/// varint so the common small value is one byte instead of four:
///
/// ```text
/// [0]      version length, 1..=8
/// [1]      machine length, 1..=8
/// [2..]    version bytes, ASCII
/// [..]     machine bytes, ASCII
/// [..]     lifetime_messages, LEB128, 1 to 5 bytes
/// ```
///
/// 15 bytes for `"0.9.6"`/`"esp32c3"` against 20, and the longest run drops from
/// 42 bits to 28 — which is now the *header's* `seq` and `kind` zeros rather than
/// anything here, and is as far as this change can reach.
pub struct Hello<'a> {
    /// Firmware version, e.g. `"0.9.6"`. Truncated at 8 bytes.
    pub version: &'a str,
    /// Machine type, e.g. `"esp32c3"`. Truncated at 8 bytes.
    pub machine: &'a str,
    /// Messages sent over this node's lifetime, from non-volatile storage.
    ///
    /// The panel uses it with `seq` to tell "quiet" from "was reset": a lifetime
    /// count that went backwards is a node that lost its persistent state.
    pub lifetime_messages: u32,
}

/// What a relay carried, as [`kind::RELAY`] sends it.
///
/// **Lifetime counters, not per-window rates.** The panel differences
/// consecutive samples to get a rate, which is the same thing it already does
/// with `Hello::lifetime_messages` -- and it survives a lost sample, where a
/// rate does not: one window missed leaves a gap the next sample closes rather
/// than a number nobody can reconstruct.
///
/// A counter that goes *backwards* is a node that restarted, exactly as a
/// lifetime count going backwards already means. The panel treats that as a new
/// baseline rather than a negative delta.
///
/// `u32` and not `u16`: ten sensors at four frames an hour is 2,400 a day, so a
/// 16-bit counter wraps in under a month and the first thing a chart would show
/// is a cliff that never happened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relay {
    /// Distinct sensors this node has heard since it started.
    pub heard: u16,
    /// Frames that arrived on 433 and passed their CRC.
    pub frames: u32,
    /// Frames that arrived and did not.
    ///
    /// **Kept apart from `frames` because they answer opposite questions.**
    /// Corrupt frames rising while good ones hold steady is a link at its range
    /// limit; both falling together is a node that has gone deaf.
    pub corrupt: u32,
    /// Datagrams this node passed onward.
    pub forwarded: u32,
    /// How many of those the far radio acknowledged.
    ///
    /// Not the same as delivered -- an acknowledgement is from the radio, not
    /// the reader -- but it is the only delivery signal a sender gets, and
    /// `forwarded` minus this is unambiguously *not* delivered.
    pub acked: u32,
}

impl Relay {
    pub const LEN: usize = 18;

    pub fn write(&self, out: &mut [u8; Self::LEN]) {
        out[0..2].copy_from_slice(&self.heard.to_le_bytes());
        out[2..6].copy_from_slice(&self.frames.to_le_bytes());
        out[6..10].copy_from_slice(&self.corrupt.to_le_bytes());
        out[10..14].copy_from_slice(&self.forwarded.to_le_bytes());
        out[14..18].copy_from_slice(&self.acked.to_le_bytes());
    }

    pub fn read(bytes: &[u8]) -> Option<Relay> {
        if bytes.len() < Self::LEN {
            return None;
        }
        let word = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        Some(Relay {
            heard: u16::from_le_bytes([bytes[0], bytes[1]]),
            frames: word(2),
            corrupt: word(6),
            forwarded: word(10),
            acked: word(14),
        })
    }

    /// What fraction of what it forwarded was acknowledged, in whole percent.
    ///
    /// `None` when it has forwarded nothing -- which is a different thing from
    /// nought per cent, and on a fresh node is the ordinary case.
    pub fn delivery_percent(&self) -> Option<u32> {
        match self.forwarded {
            0 => None,
            // **In `u64`, and a test insists on it.** `acked * 100` overflows a
            // `u32` above 42.9 million, and `saturating_mul` is worse than
            // wrapping here rather than better: it pins the numerator at
            // `u32::MAX` and the division then reports *one* per cent for a node
            // delivering everything. A counter reaches that in a few years of
            // forwarding, and the symptom would be a relay that looks like it
            // has failed.
            forwarded => Some(((self.acked as u64 * 100) / forwarded as u64) as u32),
        }
    }

    /// What fraction of what arrived was intact, in whole percent.
    ///
    /// The number that says whether this node is sited well: frames it could
    /// read against everything that reached it at all.
    pub fn intact_percent(&self) -> Option<u32> {
        // The sum can overflow a `u32` too, so it is taken wide as well.
        match self.frames as u64 + self.corrupt as u64 {
            0 => None,
            arrived => Some(((self.frames as u64 * 100) / arrived) as u32),
        }
    }
}

/// Could a device really have sent this as a name?
///
/// **A CRC is 16 bits, and the band is noisy.** A frame-shaped burst of receiver
/// noise passes [`crc16`] one time in 65,536, and an idle superheterodyne
/// receiver offers a frame-shaped burst about twice a second -- so a false
/// accept is expected every few hours of listening rather than once in a blue
/// moon. When the frame that gets through happens to be a hello, the panel takes
/// it as a device introducing itself, and a machine id that never existed
/// appears on the screen for good.
///
/// Two rules, and between them they reject essentially all of it:
///
/// * **Non-empty.** Every node here fills both fields -- the version comes from
///   `buildstamp`, the machine type is a literal in the firmware -- so an empty
///   one cannot have come from a device that works.
/// * **Printable ASCII.** Versions look like `0.14.a320944` and machine types
///   like `ch32v003`. Noise that survives `from_utf8` at all is still
///   overwhelmingly control bytes.
///
/// What this deliberately does *not* do is match a pattern. A future node may
/// call itself something nobody here has thought of, and a filter that admits
/// only names it recognises would silently lose a real device -- much worse than
/// admitting a phantom, which is visible on the screen and can be forgotten.
fn plausible_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| (0x20..=0x7E).contains(&byte))
}

/// How the lifetime counter is spelled: four bytes, little-endian.
///
/// **Plain, not a varint, since 2026-09-17.** It was LEB128, on the reasoning
/// that a fixed field holding zero is 32 identical bits and the first hello a
/// node sends is exactly when the counter is zero -- a long run of one level is
/// one unbroken pulse on the air and ends the receiver's capture. See
/// [`crate::ook::MAX_LEVEL_RUN_BITS`].
///
/// That reasoning counted the field in isolation. Measured with the real encoder
/// in a real frame, where the counter is bounded by the machine type's last
/// ASCII character on one side and CRC bits on the other, a first hello with a
/// zero `u32` runs to **34 bits against a budget of 49** -- it fits, and the
/// varint was buying nothing that a field readable in a hex dump does not.
///
/// What does *not* fit is reserved space: three spare zero words measure a
/// 128-bit run, worse than the NUL-padded layout that once scored a gate 0 of
/// 100. Fields added later must be appended and simply absent until then, which
/// is what `size` in the header already allows.
pub const COUNTER_BYTES: usize = 4;

/// The most a `hello` payload can take: two lengths, two names at
/// [`HELLO_NAME_MAX`], and the counter. A buffer of this size always fits,
/// whatever the strings.
///
/// This bounds *writing*. A legacy varint could reach five bytes, but such a
/// payload is only ever read -- from a slice off the wire, never copied into a
/// buffer of this size.
pub const HELLO_MAX: usize = 2 + HELLO_NAME_MAX + HELLO_NAME_MAX + COUNTER_BYTES;

/// The longest either name is carried at. Longer is truncated, not refused: a
/// node reporting a slightly clipped version string is far better than one that
/// cannot introduce itself.
///
/// **Sixteen, up from eight, so the commit survives the wire.** A version now
/// reads `0.14.a320944` -- release number and the short commit -- and the whole
/// point of carrying the commit is that the panel's record of a node is enough
/// to rebuild the exact image it is running. Truncated at eight that string
/// arrives as `0.14.a32`, three hex characters, which names one image in four
/// thousand and so restores nothing.
///
/// **Old node to new panel is safe. New node to old panel is not, so flash the
/// panel first.** This is a length-prefixed field, so a reader takes the length
/// it is given and a node still sending six bytes is read correctly by a panel
/// built with sixteen. The other direction is where the asymmetry is:
/// [`Hello::read`] tells the two historical layouts apart by asking whether the
/// first byte is a *length* or the first character of a version string, and it
/// asks that against whatever `HELLO_NAME_MAX` it was compiled with. A panel
/// still built with eight sees a length of twelve, decides it cannot be a
/// length, and reads the frame as the old padded layout -- which yields a
/// version and machine type that are nonsense rather than a parse that fails.
///
/// The discriminator itself has room to spare at any limit: ASCII digits start
/// at `0x30`, so sixteen has the same clearance that eight had. It is only the
/// *disagreement* between two ends about the limit that hurts, and it hurts in
/// one direction.
///
/// The cost is six bytes on a frame sent once a day per node: 20 ms of airtime
/// at 2400 bit/s on the 433 nodes, and nothing measurable on ESP-NOW.
pub const HELLO_NAME_MAX: usize = 16;

/// The machine type a wingman -- the panel's companion screen,
/// moisture's `doc/wingman/README.md` -- says hello with.
///
/// **A machine type, not a message type.** The wingman's hello is an ordinary
/// [`kind::HELLO`], laid out like every other node's; only this string is new.
/// The machine types in use are each firmware's own literal -- `ch32v003` (the
/// small sensor), `esp32c3` (the large sensor), `mailbox`, `relay`, and `gate`
/// or `gate-ant` from a gate posing as a node -- and a receiver that does not
/// know one files it like any other device.
///
/// **This one is a constant here because the panel acts on it**: a hello that
/// says `wingman` registers its sender as the panel's forwarding target (the
/// `forward` crate), and the panel leaves the device off its e-paper. The
/// wingman sends it and the panel compares against it, so they share this one
/// spelling rather than two copies of a word that has to match exactly.
pub const WINGMAN_MACHINE: &str = "wingman";

/// The machine type a relay says hello with.
///
/// **A constant here for the reason [`WINGMAN_MACHINE`] is one: the panel acts
/// on it.** From a device that says `relay`, a [`kind::TEMPERATURE_VOLTS`]
/// frame is not a thermistor junction but its 433 MHz receiver's activity --
/// pulses per second, averaged since its previous report, in a [`Reading`]'s
/// `current_mv` with both bounds zero (`msp.md`, type 3). So the panel asks
/// the machine type a device's hello gave before it reads that frame, and the
/// word has to be spelled the same at both ends.
///
/// The relay's hello still writes it as a literal, in `relay/src/vitals.rs`;
/// the two must match.
pub const RELAY_MACHINE: &str = "relay";

impl Hello<'_> {
    pub const MAX: usize = HELLO_MAX;

    /// Write the payload, returning how many bytes it took.
    pub fn write(&self, out: &mut [u8; HELLO_MAX]) -> usize {
        let version = self.version.as_bytes();
        let machine = self.machine.as_bytes();
        let v = version.len().min(HELLO_NAME_MAX);
        let m = machine.len().min(HELLO_NAME_MAX);

        out[0] = v as u8;
        out[1] = m as u8;
        out[2..2 + v].copy_from_slice(&version[..v]);
        out[2 + v..2 + v + m].copy_from_slice(&machine[..m]);

        let at = 2 + v + m;
        out[at..at + COUNTER_BYTES].copy_from_slice(&self.lifetime_messages.to_le_bytes());
        at + COUNTER_BYTES
    }

    /// Read a hello in either layout.
    ///
    /// **Both, because the sensors are reflashed one at a time.** A node still
    /// running the padded layout must keep introducing itself while its
    /// neighbours have moved on, or the panel loses sight of it for as long as it
    /// takes somebody to get a ladder.
    ///
    /// The two are told apart by the first byte, which cannot collide: it is a
    /// *length* in the new layout, so 1..=[`HELLO_NAME_MAX`], and the first
    /// character of a version string in the old one, so an ASCII digit at 0x30
    /// or above.
    ///
    /// **Both names are checked before the hello is handed back**, because a
    /// hello is what brings a device into existence at the panel. See
    /// [`plausible_name`].
    pub fn read(bytes: &[u8]) -> Option<(&str, &str, u32)> {
        let (version, machine, lifetime) = match bytes.first() {
            Some(&first) if first as usize <= HELLO_NAME_MAX => Self::read_prefixed(bytes)?,
            _ => Self::read_padded(bytes)?,
        };
        match plausible_name(version) && plausible_name(machine) {
            true => Some((version, machine, lifetime)),
            false => None,
        }
    }

    fn read_prefixed(bytes: &[u8]) -> Option<(&str, &str, u32)> {
        let version_len = *bytes.first()? as usize;
        let machine_len = *bytes.get(1)? as usize;
        let names_end = 2 + version_len + machine_len;
        if bytes.len() < names_end {
            return None;
        }
        let version = core::str::from_utf8(&bytes[2..2 + version_len]).ok()?;
        let machine = core::str::from_utf8(&bytes[2 + version_len..names_end]).ok()?;

        // **The tail's length says how the counter is spelled.** Four bytes is
        // the plain `u32` this firmware writes; anything else is the LEB128
        // varint that deployed nodes still send, and they are read for as long
        // as any of those are in the field.
        //
        // The two are distinguishable because a varint's width is a function of
        // its value: one byte below 128, two below 16 384, three below 2 097 152.
        // A node would have to have sent two million messages before its varint
        // reached four bytes and became ambiguous with a `u32` -- fifty-seven
        // years at a hundred a day, and the SS's counter restarts anyway. Beyond
        // that window the ambiguity cannot arise at all, because nothing writes
        // varints any more.
        let tail = &bytes[names_end..];
        if tail.len() == COUNTER_BYTES {
            let lifetime = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
            return Some((version, machine, lifetime));
        }

        // LEB128, bounded at five bytes so a corrupt frame cannot run off the
        // end or shift past 32 bits.
        let mut lifetime = 0u32;
        let mut shift = 0u32;
        for (index, &byte) in tail.iter().enumerate() {
            lifetime |= ((byte & 0x7F) as u32).checked_shl(shift)?;
            if byte & 0x80 == 0 {
                // **The varint must account for the whole tail.** Stopping at
                // the terminator and ignoring what follows is how a `u32` cut
                // short by truncation gets read as a short varint and returns a
                // plausible wrong number instead of a refusal.
                return match index + 1 == tail.len() {
                    true => Some((version, machine, lifetime)),
                    false => None,
                };
            }
            shift += 7;
            if shift >= 32 {
                return None;
            }
        }
        // Ran out of bytes mid-varint: the frame is short, not merely odd.
        None
    }

    /// The layout this protocol used until 2026-08-19: two 8-byte NUL-padded
    /// names and a little-endian counter, 20 bytes exactly.
    fn read_padded(bytes: &[u8]) -> Option<(&str, &str, u32)> {
        const PADDED_LEN: usize = 20;
        if bytes.len() < PADDED_LEN {
            return None;
        }
        fn text(field: &[u8]) -> &str {
            let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
            core::str::from_utf8(&field[..end]).unwrap_or("?")
        }
        Some((
            text(&bytes[0..8]),
            text(&bytes[8..16]),
            u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
        ))
    }
}

/// The most padding a [`kind::PING`] will carry, after its four clock bytes.
///
/// **64, because the point is to make the frame big enough to hurt.** A hello is
/// 26 bytes on the air; a ping padded to 64 is ~90, which is 3.5x the exposure
/// and should start failing at distances a short frame still survives. That is
/// exactly the band where the corruption worth measuring lives.
pub const PING_PADDING_MAX: usize = 64;

/// Fill `out` with `0 1 2 3 ...`, the pattern a padded ping carries.
///
/// **A counter rather than random or constant bytes**, and the choice does three
/// things at once. Every byte is distinct, so a receiver can say *which* byte is
/// wrong without knowing what was sent. The rule is one line -- byte `i` should
/// equal `i` -- so it needs no reconstruction of the frame and survives a
/// mangled header. And a run of increasing values exercises every bit position
/// rather than sitting on one, where a constant would hide any error the channel
/// makes in the bits it happens not to use.
pub fn fill_pattern(out: &mut [u8]) {
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = index as u8;
    }
}

/// How many bytes of a received pattern are wrong, and how many bits within
/// them.
///
/// Takes the padding alone -- the caller strips the clock -- so this works on a
/// frame whose header did not survive.
pub fn pattern_errors(padding: &[u8]) -> (usize, u32) {
    let mut bytes = 0;
    let mut bits = 0;
    for (index, got) in padding.iter().enumerate() {
        let want = index as u8;
        if *got != want {
            bytes += 1;
            bits += (got ^ want).count_ones();
        }
    }
    (bytes, bits)
}

/// A decoded frame. Borrows its payload rather than copying it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame<'a> {
    pub machine_id: u32,
    pub seq: u16,
    pub kind: u8,
    pub payload: &'a [u8],
}

/// Why a frame was rejected. Distinct variants because they mean different
/// things about the link: a short frame is a truncated transmission, a bad CRC
/// is corruption, and a length mismatch is a sender that disagrees about the
/// format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    TooShort,
    LengthMismatch,
    BadCrc { found: u16, computed: u16 },
}

/// CRC-16/CCITT-FALSE: poly `0x1021`, init `0xFFFF`, no reflection, no final XOR.
///
/// **Named exactly on purpose.** "CCITT" alone describes at least four mutually
/// incompatible variants, and choosing the wrong one produces a link that never
/// works and never says why.
///
/// Bitwise rather than table-driven: a 256-entry table is 512 bytes, which is
/// 3 % of the CH32V003's flash, and bitwise over a 16-byte frame is roughly
/// 200 µs at 8 MHz — irrelevant beside the radio time that follows it.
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

/// Write a frame into `out`, returning how many bytes it occupies.
///
/// `None` when the payload is too long to describe or the buffer too small —
/// never a partial write, so a caller cannot transmit half a frame.
pub fn encode(
    machine_id: u32,
    seq: u16,
    kind: u8,
    payload: &[u8],
    out: &mut [u8],
) -> Option<usize> {
    if payload.len() > MAX_PAYLOAD {
        return None;
    }
    let total = HEADER_LEN + payload.len() + CRC_LEN;
    if out.len() < total {
        return None;
    }

    out[0..4].copy_from_slice(&machine_id.to_le_bytes());
    out[4..6].copy_from_slice(&seq.to_le_bytes());
    out[6] = kind;
    out[7] = payload.len() as u8;
    out[HEADER_LEN..HEADER_LEN + payload.len()].copy_from_slice(payload);

    let crc = crc16(&out[..HEADER_LEN + payload.len()]);
    out[HEADER_LEN + payload.len()..total].copy_from_slice(&crc.to_le_bytes());
    Some(total)
}

/// Parse a frame, verifying its CRC.
///
/// Extra bytes after the frame are **rejected rather than ignored**: over
/// ESP-NOW the transport gives an exact length, and over OOK a trailing byte
/// means the framing was wrong. Silently accepting it would hide the fault that
/// produced it.
pub fn decode(bytes: &[u8]) -> Result<Frame<'_>, Error> {
    if bytes.len() < HEADER_LEN + CRC_LEN {
        return Err(Error::TooShort);
    }
    let size = bytes[7] as usize;
    let total = HEADER_LEN + size + CRC_LEN;
    if bytes.len() != total {
        return Err(Error::LengthMismatch);
    }

    let found = u16::from_le_bytes([bytes[total - 2], bytes[total - 1]]);
    let computed = crc16(&bytes[..total - CRC_LEN]);
    if found != computed {
        return Err(Error::BadCrc { found, computed });
    }

    Ok(Frame {
        machine_id: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        seq: u16::from_le_bytes([bytes[4], bytes[5]]),
        kind: bytes[6],
        payload: &bytes[HEADER_LEN..HEADER_LEN + size],
    })
}

/// Wrap an encoded frame in OOK framing: preamble, sync, then the frame.
///
/// Returns the total length. ESP-NOW callers do **not** use this — the transport
/// already supplies framing, addressing and its own check sequence.
pub fn wrap_ook(frame: &[u8], preamble_bytes: usize, out: &mut [u8]) -> Option<usize> {
    let preamble = preamble_bytes.min(OOK_PREAMBLE_MAX);
    let total = preamble + OOK_SYNC.len() + frame.len();
    if out.len() < total {
        return None;
    }
    for slot in out[..preamble].iter_mut() {
        *slot = OOK_PREAMBLE_BYTE;
    }
    out[preamble..preamble + OOK_SYNC.len()].copy_from_slice(&OOK_SYNC);
    out[preamble + OOK_SYNC.len()..total].copy_from_slice(frame);
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two phantoms the panel actually filed, and the ten real types.
    #[test]
    fn noise_that_passed_its_crc_is_not_believed() {
        let mut frame = [0u8; MAX_FRAME];
        let phantom_type = encode(0x02C1_0718, 0, 18, &[0; 16], &mut frame).expect("encodes");
        let decoded = decode(&frame[..phantom_type]).expect("the CRC is valid");
        assert!(!believable(&decoded), "type 18 is not a type");

        let phantom_id = encode(0, 0, kind::MOISTURE, &[0; 6], &mut frame).expect("encodes");
        let decoded = decode(&frame[..phantom_id]).expect("the CRC is valid");
        assert!(!believable(&decoded), "no sensor is machine 0");

        let defined = [0u8, 1, 2, 3, 4, 5, 6, 7, 0xFE, 0xFF];
        for kind in 0..=255u8 {
            let written = encode(0x1234_5678, 1, kind, &[], &mut frame).expect("encodes");
            let decoded = decode(&frame[..written]).expect("decodes");
            assert_eq!(believable(&decoded), defined.contains(&kind), "type {kind}");
        }
    }

    /// The check value every CRC-16/CCITT-FALSE implementation agrees on.
    ///
    /// This single line is why the variant is named exactly in [`crc16`]'s docs:
    /// "CCITT" covers at least four mutually incompatible polynomial/init/
    /// reflection combinations, and picking the wrong one yields a link that
    /// never works and never explains itself. If this test fails, the SS and the
    /// MCP will disagree about every frame ever sent.
    #[test]
    fn concatenated_frames_come_back_one_at_a_time() {
        // Three frames of different lengths in one buffer, as a bundle is.
        let mut bundle = Vec::new();
        let mut counted = 0;
        for (kind, payload) in [
            (kind::MOISTURE, &b"ab"[..]),
            (kind::HELLO, &b"hello there"[..]),
            (kind::FAULT, &b""[..]),
        ] {
            let mut frame = [0u8; MAX_FRAME];
            let n = encode(0x1234_5678, counted, kind, payload, &mut frame).expect("encodes");
            bundle.extend_from_slice(&frame[..n]);
            counted += 1;
        }

        let seen: Vec<&[u8]> = frames(&bundle).collect();
        assert_eq!(seen.len(), 3, "three frames in, three out");
        for (index, bytes) in seen.iter().enumerate() {
            let frame = decode(bytes).expect("each frame still validates on its own");
            assert_eq!(frame.seq, index as u16);
        }
    }

    #[test]
    fn a_truncated_tail_is_refused_rather_than_guessed() {
        let mut frame = [0u8; MAX_FRAME];
        let n = encode(1, 0, kind::MOISTURE, b"ab", &mut frame).expect("encodes");
        // One whole frame, then a header that claims more than is there.
        let mut bundle = frame[..n].to_vec();
        bundle.extend_from_slice(&frame[..HEADER_LEN]);

        assert_eq!(frames(&bundle).count(), 1, "half a frame has half a CRC");
    }

    #[test]
    fn crc_matches_the_published_check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn crc_is_not_zero_for_empty_input() {
        // init is 0xFFFF, not 0 -- a zeroed buffer must not produce a zero CRC,
        // or an all-zero frame would validate.
        assert_eq!(crc16(&[]), 0xFFFF);
    }

    #[test]
    fn round_trip_carries_every_field() {
        let payload = [1u8, 2, 3, 4, 5, 6];
        let mut buffer = [0u8; MAX_FRAME];
        let n = encode(0xDEAD_BEEF, 0x1234, kind::MOISTURE, &payload, &mut buffer).unwrap();
        assert_eq!(n, HEADER_LEN + payload.len() + CRC_LEN);

        let frame = decode(&buffer[..n]).unwrap();
        assert_eq!(frame.machine_id, 0xDEAD_BEEF);
        assert_eq!(frame.seq, 0x1234);
        assert_eq!(frame.kind, kind::MOISTURE);
        assert_eq!(frame.payload, &payload);
    }

    #[test]
    fn machine_id_is_little_endian_at_offset_zero() {
        // The layout is load-bearing: the SS writes these bytes from C on a
        // 32-bit RISC-V part, so the offsets are a contract, not a detail.
        let mut buffer = [0u8; MAX_FRAME];
        encode(0x0403_0201, 0x0605, 7, &[], &mut buffer).unwrap();
        assert_eq!(&buffer[0..4], &[0x01, 0x02, 0x03, 0x04]);
        assert_eq!(&buffer[4..6], &[0x05, 0x06]);
        assert_eq!(buffer[6], 7);
        assert_eq!(buffer[7], 0);
    }

    #[test]
    fn a_flipped_bit_is_rejected() {
        let mut buffer = [0u8; MAX_FRAME];
        let n = encode(1, 1, kind::BATTERY, &[9, 9], &mut buffer).unwrap();
        buffer[HEADER_LEN] ^= 0x01;
        match decode(&buffer[..n]) {
            Err(Error::BadCrc { .. }) => {}
            other => panic!("corruption accepted: {other:?}"),
        }
    }

    #[test]
    fn truncation_and_trailing_bytes_are_both_rejected() {
        let mut buffer = [0u8; MAX_FRAME];
        let n = encode(1, 1, kind::BATTERY, &[9, 9], &mut buffer).unwrap();

        assert_eq!(decode(&buffer[..n - 1]), Err(Error::LengthMismatch));
        assert_eq!(decode(&buffer[..HEADER_LEN - 1]), Err(Error::TooShort));

        // A trailing byte means the framing was wrong; ignoring it would hide
        // the fault that produced it.
        let mut longer = [0u8; MAX_FRAME + 1];
        longer[..n].copy_from_slice(&buffer[..n]);
        assert_eq!(decode(&longer[..n + 1]), Err(Error::LengthMismatch));
    }

    #[test]
    fn encode_refuses_rather_than_writing_half_a_frame() {
        let mut small = [0u8; 4];
        assert_eq!(encode(1, 1, 0, &[1, 2], &mut small), None);
        assert_eq!(small, [0u8; 4], "buffer was touched before the size check");

        let mut buffer = [0u8; MAX_FRAME];
        let too_long = [0u8; MAX_PAYLOAD + 1];
        assert_eq!(encode(1, 1, 0, &too_long, &mut buffer), None);
    }

    #[test]
    fn readings_survive_the_wire() {
        let reading = Reading { minimum_mv: 300, current_mv: 1650, maximum_mv: 3300 };
        let mut bytes = [0u8; Reading::LEN];
        reading.write(&mut bytes);
        assert_eq!(Reading::read(&bytes), Some(reading));
        assert!(reading.calibrated());
    }

    #[test]
    fn a_ping_carries_a_clock_both_ways() {
        let mut bytes = [0u8; Ping::LEN];
        Ping { seconds: 1_785_600_000 }.write(&mut bytes);
        assert_eq!(Ping::read(&bytes).unwrap().seconds, 1_785_600_000);
        // Short payloads are refused rather than padded, like every other type.
        assert!(Ping::read(&bytes[..3]).is_none());
    }

    #[test]
    fn ping_and_pong_are_different_types() {
        // The whole reason the exchange terminates: an answer that was itself a
        // question would have two devices trading frames until one was switched
        // off.
        assert_ne!(kind::PING, kind::PONG);
        // Counted down from the top, where the sensor types count up from zero,
        // so the two ranges cannot collide as the system grows.
        assert!(kind::PING > kind::FAULT);
        assert!(kind::PONG > kind::FAULT);
    }


    #[test]
    fn the_ping_pattern_is_checkable_without_knowing_what_was_sent() {
        let mut pattern = [0u8; PING_PADDING_MAX];
        fill_pattern(&mut pattern);
        assert_eq!(pattern[0], 0);
        assert_eq!(pattern[63], 63);
        assert_eq!(pattern_errors(&pattern), (0, 0));

        // One byte with three bits flipped, and a second with one.
        let mut damaged = pattern;
        damaged[10] ^= 0b0000_0111;
        damaged[40] ^= 0b1000_0000;
        assert_eq!(pattern_errors(&damaged), (2, 4));

        // A short capture is checked as far as it goes rather than refused --
        // a truncated frame is exactly the evidence this is for.
        assert_eq!(pattern_errors(&pattern[..20]), (0, 0));
    }

    #[test]
    fn a_zero_bound_means_uncalibrated() {
        // The panel shows raw millivolts and flags the node rather than
        // inventing a scale, so this predicate decides what a user sees.
        assert!(!Reading { minimum_mv: 0, current_mv: 500, maximum_mv: 3300 }.calibrated());
        assert!(!Reading { minimum_mv: 300, current_mv: 500, maximum_mv: 0 }.calibrated());
        assert!(!Reading { minimum_mv: 300, current_mv: 500, maximum_mv: 300 }.calibrated());
    }

    #[test]
    fn hello_round_trips_and_carries_no_padding() {
        let hello = Hello { version: "0.9.6", machine: "esp32c3", lifetime_messages: 4242 };
        let mut bytes = [0xAAu8; HELLO_MAX];
        let written = hello.write(&mut bytes);

        // 2 lengths + 5 + 7 + a four-byte counter.
        assert_eq!(written, 18);
        assert_eq!(&bytes[..2], &[5, 7]);
        assert_eq!(Hello::read(&bytes[..written]), Some(("0.9.6", "esp32c3", 4242)));
    }

    /// **The invariant the layout exists to protect**: a first hello must not
    /// contain a long run of one level, because the radio sends that as a single
    /// pulse and the receiver's capture window ends on it.
    ///
    /// This used to assert that the counter cost *one byte* -- a proxy for the
    /// run, from when the counter was a varint. The proxy was also the reason
    /// the varint was there, and when the run was finally measured rather than
    /// reasoned about, a plain `u32` turned out to fit: a zero counter is
    /// bounded by the machine type's last ASCII character and by CRC bits, so it
    /// runs to 34 bits against a budget of 49. So this asserts the run itself,
    /// which is the thing that actually matters and does not have to be
    /// rewritten the next time the layout changes.
    #[test]
    fn a_first_hello_stays_inside_the_run_budget() {
        // The worst case: `seq` and `kind` are both zero on a first hello, and
        // so is the counter.
        let hello = Hello { version: "0.9.6", machine: "esp32c3", lifetime_messages: 0 };
        let mut payload = [0u8; HELLO_MAX];
        let used = hello.write(&mut payload);
        // **A real machine id.** All-zero is not a device -- an id is the last
        // four bytes of a MAC -- and it would put 56 zero bits in the header on
        // its own, swamping the thing being measured and failing this for every
        // layout the protocol has ever had.
        let mut frame = [0u8; MAX_FRAME];
        let n = encode(0x85A6EA6E, 0, kind::HELLO, &payload[..used], &mut frame).unwrap();

        let mut longest = 0u32;
        let mut run = 0u32;
        let mut previous = None;
        for byte in &frame[..n] {
            for shift in (0..8).rev() {
                let bit = (byte >> shift) & 1 == 1;
                run = match Some(bit) == previous {
                    true => run + 1,
                    false => 1,
                };
                previous = Some(bit);
                longest = longest.max(run);
            }
        }

        assert!(
            longest <= crate::ook::MAX_LEVEL_RUN_BITS,
            "a first hello runs {longest} bits, over the {} the capture window allows",
            crate::ook::MAX_LEVEL_RUN_BITS
        );
        assert_eq!(Hello::read(&payload[..used]), Some(("0.9.6", "esp32c3", 0)));
    }

    /// Reserved zero space is what genuinely does not fit, and the number is
    /// large enough to be worth pinning down: three spare words measure a
    /// 128-bit run against a budget of 49.
    #[test]
    fn reserved_zero_words_would_blow_the_run_budget() {
        let mut payload = vec![5u8, 7];
        payload.extend_from_slice(b"0.9.6");
        payload.extend_from_slice(b"esp32c3");
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&[0u8; 12]); // u32 spare[3]

        let mut frame = [0u8; MAX_FRAME];
        let n = encode(0x85A6EA6E, 0, kind::HELLO, &payload, &mut frame).unwrap();

        let mut longest = 0u32;
        let mut run = 0u32;
        let mut previous = None;
        for byte in &frame[..n] {
            for shift in (0..8).rev() {
                let bit = (byte >> shift) & 1 == 1;
                run = match Some(bit) == previous {
                    true => run + 1,
                    false => 1,
                };
                previous = Some(bit);
                longest = longest.max(run);
            }
        }

        assert!(
            longest > crate::ook::MAX_LEVEL_RUN_BITS,
            "spare words were expected to be unusable, but measured {longest} bits"
        );
    }

    #[test]
    fn hello_truncates_rather_than_overflowing() {
        // Exactly at the limit on one side, over it on the other, so this
        // checks both the boundary and the clipping.
        let hello = Hello {
            version: "1234567890123456",
            machine: "abcdefghijklmnopIGNORED",
            lifetime_messages: 1,
        };
        let mut bytes = [0u8; HELLO_MAX];
        let written = hello.write(&mut bytes);
        assert_eq!(
            Hello::read(&bytes[..written]),
            Some(("1234567890123456", "abcdefghijklmnop", 1))
        );
    }

    /// A version with the commit on it has to survive the wire whole, because
    /// the reason it is there is to name an image somebody can rebuild. Eight
    /// bytes clipped it to three hex characters; see [`HELLO_NAME_MAX`].
    #[test]
    fn a_version_with_its_commit_is_carried_whole() {
        let hello =
            Hello { version: "0.14.a320944", machine: "esp32c3", lifetime_messages: 7 };
        let mut bytes = [0u8; HELLO_MAX];
        let written = hello.write(&mut bytes);
        assert_eq!(Hello::read(&bytes[..written]), Some(("0.14.a320944", "esp32c3", 7)));
    }

    /// The old padded layout still reads, and widening the limit did not eat
    /// into the discriminator: a length byte is at most 16, a version string
    /// starts with an ASCII digit at 0x30 or above.
    #[test]
    fn the_layout_discriminator_still_has_clearance() {
        assert!(HELLO_NAME_MAX < 0x30, "a length must not look like a digit");
    }

    /// A hello is what brings a device into existence at the panel, so a frame
    /// of noise that happens to satisfy a 16-bit CRC must not be able to invent
    /// one. See [`plausible_name`].
    #[test]
    fn a_hello_with_an_empty_name_is_refused() {
        for (version, machine) in [("", "esp32c3"), ("0.1.0", ""), ("", "")] {
            let hello = Hello { version, machine, lifetime_messages: 1 };
            let mut bytes = [0u8; HELLO_MAX];
            let written = hello.write(&mut bytes);
            assert_eq!(
                Hello::read(&bytes[..written]),
                None,
                "empty {:?}/{:?} should not introduce a device",
                version,
                machine
            );
        }
    }

    #[test]
    fn a_hello_full_of_control_bytes_is_refused() {
        // Length-prefixed and self-consistent -- only the content is wrong,
        // which is exactly what a CRC cannot tell you.
        let bytes = [3u8, 3, 0x01, 0x02, 0x03, 0x00, 0x1F, 0x7F, 0x00];
        assert_eq!(Hello::read(&bytes), None);
    }

    /// The counterpart: everything this fleet actually sends must still pass.
    #[test]
    fn real_names_are_not_caught_by_the_filter() {
        for (version, machine) in [
            ("0.14.a320944", "esp32c3"),
            ("0.1.8084245", "ch32v003"),
            ("0.9.6", "gate-ant"),
            ("0.3.024c902", "relay"),
        ] {
            let hello = Hello { version, machine, lifetime_messages: 4_000_000 };
            let mut bytes = [0u8; HELLO_MAX];
            let written = hello.write(&mut bytes);
            assert_eq!(
                Hello::read(&bytes[..written]),
                Some((version, machine, 4_000_000)),
                "{version} / {machine} must still be accepted"
            );
        }
    }

    #[test]
    fn the_counter_survives_every_varint_width() {
        for lifetime in [0, 1, 127, 128, 16_383, 16_384, 1_000_000, u32::MAX] {
            let hello = Hello { version: "0.9.6", machine: "esp32c3", lifetime_messages: lifetime };
            let mut bytes = [0u8; HELLO_MAX];
            let written = hello.write(&mut bytes);
            assert_eq!(
                Hello::read(&bytes[..written]),
                Some(("0.9.6", "esp32c3", lifetime)),
                "lifetime {lifetime}"
            );
        }
    }

    /// **A sensor that has not been reflashed still has to be understood.** The
    /// two layouts are told apart by the first byte: a length of 1..=8 in the new
    /// one, the first character of a version string in the old.
    #[test]
    fn a_hello_in_the_old_padded_layout_still_reads() {
        let mut padded = [0u8; 20];
        padded[0..5].copy_from_slice(b"0.9.5");
        padded[8..15].copy_from_slice(b"esp32c3");
        padded[16..20].copy_from_slice(&4242u32.to_le_bytes());
        assert_eq!(Hello::read(&padded), Some(("0.9.5", "esp32c3", 4242)));
    }

    /// **A cut inside the names is refused. A cut inside the counter is not,
    /// and cannot be.**
    ///
    /// While the varint spelling is still accepted -- and it must be, until
    /// every deployed node has been reflashed -- a `u32` truncated to one, two
    /// or three bytes is byte-for-byte a legitimate short varint. No parser can
    /// tell which was sent. What rejects those frames is the CRC, which is
    /// checked before a payload is ever handed here.
    ///
    /// So this asserts what the parser genuinely owns: a cut that leaves a name
    /// incomplete, and a counter that is malformed *as a varint* rather than
    /// merely short.
    #[test]
    fn a_hello_cut_inside_its_names_is_refused() {
        let hello = Hello { version: "0.9.6", machine: "esp32c3", lifetime_messages: 300 };
        let mut bytes = [0u8; HELLO_MAX];
        hello.write(&mut bytes); // its length unused: `names_end` places every cut below
        let names_end = 2 + 5 + 7;

        for cut in 1..names_end {
            assert_eq!(Hello::read(&bytes[..cut]), None, "cut at {cut} should be refused");
        }

        // A varint whose terminator has bytes after it: malformed, not short.
        let mut malformed = bytes[..names_end].to_vec();
        malformed.extend_from_slice(&[0x01, 0x02]);
        assert_eq!(Hello::read(&malformed), None, "a trailing byte after the terminator");

        // A varint that never terminates.
        let mut unterminated = bytes[..names_end].to_vec();
        unterminated.extend_from_slice(&[0x80, 0x80, 0x80]);
        assert_eq!(Hello::read(&unterminated), None, "no terminator");
    }

    #[test]
    fn a_fault_is_carried_as_text() {
        let text = "pack divider disconnected, not calibrated";
        let mut buffer = [0u8; MAX_FRAME];
        let n = encode(1, 1, kind::FAULT, text.as_bytes(), &mut buffer).unwrap();
        let frame = decode(&buffer[..n]).unwrap();
        assert_eq!(core::str::from_utf8(frame.payload).unwrap(), text);
    }

    #[test]
    fn an_empty_fault_is_a_healthy_statement() {
        // Distinct from "no fault message at all", which is what a device that
        // did not report this cycle looks like.
        let mut buffer = [0u8; MAX_FRAME];
        let n = encode(1, 1, kind::FAULT, b"", &mut buffer).unwrap();
        let frame = decode(&buffer[..n]).unwrap();
        assert_eq!(frame.kind, kind::FAULT);
        assert!(frame.payload.is_empty());
    }

    #[test]
    fn a_full_length_fault_still_fits_a_frame() {
        let text = [b'x'; MAX_PAYLOAD];
        let mut buffer = [0u8; MAX_FRAME];
        let n = encode(1, 1, kind::FAULT, &text, &mut buffer).unwrap();
        assert_eq!(n, MAX_FRAME);
        assert!(n <= 250, "must fit an ESP-NOW datagram");
        assert_eq!(decode(&buffer[..n]).unwrap().payload.len(), MAX_PAYLOAD);
    }

    #[test]
    fn ook_wrapping_puts_the_sync_word_where_the_frame_starts() {
        let frame = [0xAAu8; 10];
        let mut out = [0u8; 64];
        let n = wrap_ook(&frame, 16, &mut out).unwrap();
        assert_eq!(n, 16 + OOK_SYNC.len() + frame.len());
        assert!(out[..16].iter().all(|b| *b == OOK_PREAMBLE_BYTE));
        assert_eq!(&out[16..18], &OOK_SYNC);
        assert_eq!(&out[18..n], &frame);
    }

    #[test]
    fn a_longer_preamble_than_the_maximum_is_clamped_not_refused() {
        let frame = [0u8; 4];
        let mut out = [0u8; 64];
        let n = wrap_ook(&frame, 999, &mut out).unwrap();
        assert_eq!(n, OOK_PREAMBLE_MAX + OOK_SYNC.len() + frame.len());
    }
}

/// How long a frame stays remembered.
///
/// **The window is a duration, not a count of frames, and that is the whole
/// design.** A sensor's copies arrive within a second of each other; a relayed
/// copy can arrive up to a relay's bundling window later, which is ten
/// minutes (moisture's `doc/relay/README.md`). Both must be recognised as one
/// reading.
///
/// But a small sensor keeps its sequence in RAM and restarts it at zero on a
/// power cycle -- its own source says the number "is a question with meaning
/// only inside a single wake". A window counted in *frames* spans whatever
/// wall-clock time those frames took, which on a quiet fleet is days: a node
/// power-cycled a week later would send `seq 0` again and be silently discarded
/// as a duplicate of a frame from the previous battery.
///
/// Time separates the two cases, and the payload separates what time cannot:
/// see [`Seen`] for why a restarted small sensor needs the second. Fifteen
/// minutes covers the relay's ten with margin.
pub const SEEN_WINDOW_MS: u32 = 15 * 60 * 1000;

/// One remembered frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct SeenEntry {
    machine_id: u32,
    seq: u16,
    kind: u8,
    /// [`crc16`] of the payload -- what makes a copy a copy. See [`Seen`].
    fingerprint: u16,
    at_ms: u32,
}

/// Which frames have already been seen, so a copy is not counted twice.
///
/// **One rule, because the panel and the relay had two.** The relay
/// remembered `(machine_id, seq, kind)` across a window; the panel kept only the
/// *most recent* `seq` per `(machine_id, kind)`, so it suppressed an immediate
/// repeat and nothing else. With one relay that difference is invisible. With
/// two, copies arrive interleaved — A, B, A — and by the time the second copy of
/// A lands the panel's memory of it has been overwritten by B, so the same
/// reading is stored twice.
///
/// **Here rather than beside the radio** because it is a statement about frames,
/// which is this crate's subject, and because here it can be tested on a
/// workstation. It is also `no_std` and allocation-free: a fixed array, so a
/// relay 3 m up a tree holds a known number of bytes for this and not one
/// more.
///
/// The key includes `kind` because one wake carries battery, moisture and
/// temperature and they share a sequence number — a key without it would drop
/// the second and third as repeats of the first.
///
/// **And it includes the payload, because a sequence number is not unique
/// across a restart.** The small sensor keeps its counter in RAM, so every cold
/// boot sends the same run of keys -- `0` hello, `1` moisture, `2` temperature,
/// `3` battery, `4` fault -- and a node power-cycled within the window used to
/// have its whole report dropped as a repeat of the last boot's. That was seen
/// on 2026-09-22: a sensor replugged four minutes after the previous boot
/// reached the panel and was never stored. A copy, though, is byte-for-byte the
/// frame it copies -- relays forward verbatim -- so matching the payload too
/// still drops every relayed duplicate while letting a new reading under an old
/// number through. What it still drops is an identical re-send, same number and
/// same value, which is a repeat in every sense that matters.
///
/// `N` bounds the memory; [`SEEN_WINDOW_MS`] bounds the meaning. An entry older
/// than the window is ignored even while it still occupies a slot, so a busy
/// hour cannot make the window longer in time than it claims to be.
pub struct Seen<const N: usize> {
    entries: [SeenEntry; N],
    filled: usize,
    next: usize,
    crowded: u32,
    /// How many of the `N` slots are in use. Adjustable at runtime.
    limit: usize,
    /// How long an entry stays meaningful. Adjustable at runtime.
    window_ms: u32,
}

impl<const N: usize> Default for Seen<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Seen<N> {
    /// An empty window.
    ///
    /// `const`, so a device can hold one in a `static` without a lazy
    /// initialiser.
    pub const fn new() -> Self {
        Self {
            entries: [SeenEntry { machine_id: 0, seq: 0, kind: 0, fingerprint: 0, at_ms: 0 }; N],
            filled: 0,
            next: 0,
            crowded: 0,
            limit: N,
            window_ms: SEEN_WINDOW_MS,
        }
    }

    /// Whether this frame is new, remembering it if so.
    ///
    /// `now_ms` is any monotonic millisecond count; only differences are used,
    /// and they are taken with wrapping arithmetic so a `u32` rolling over after
    /// 49 days is not an event.
    ///
    /// Returns `false` for a frame already seen inside [`SEEN_WINDOW_MS`] — the
    /// caller should drop it. **Count it before calling**, though: the copies are
    /// exactly what a link measurement counts, and hiding them here would make a
    /// console lie about reception.
    ///
    /// `payload` is the frame's payload, and it is a required argument rather
    /// than an optional one on purpose: a caller that could leave it out is how
    /// the restarted-sensor bug described on [`Seen`] would come back.
    pub fn accept(&mut self, machine_id: u32, seq: u16, kind: u8, payload: &[u8], now_ms: u32) -> bool {
        let fingerprint = crc16(payload);
        let mut at = 0;
        while at < self.filled {
            let entry = self.entries[at];
            let fresh = now_ms.wrapping_sub(entry.at_ms) < self.window_ms;
            let same = entry.machine_id == machine_id
                && entry.seq == seq
                && entry.kind == kind
                && entry.fingerprint == fingerprint;
            if fresh && same {
                return false;
            }
            at += 1;
        }
        // Full means the oldest slot goes -- insertion order is age order, so
        // the ring already evicts oldest-first.
        //
        // **But evicting one that is still fresh is the interesting event.** It
        // means more frames arrived inside the window than `N` can hold, so the
        // window is shorter in practice than it claims and a late relayed copy
        // could be recorded twice. That is the number to look at before changing
        // `N`, rather than picking a bigger one and hoping.
        if self.filled == self.limit {
            let evicted = self.entries[self.next];
            if now_ms.wrapping_sub(evicted.at_ms) < self.window_ms {
                self.crowded = self.crowded.saturating_add(1);
            }
        }
        self.entries[self.next] = SeenEntry { machine_id, seq, kind, fingerprint, at_ms: now_ms };
        self.next = (self.next + 1) % self.limit;
        if self.filled < self.limit {
            self.filled += 1;
        }
        true
    }

    /// How many slots are occupied, fresh or not. For tests and a `health` line.
    pub fn remembered(&self) -> usize {
        self.filled
    }

    /// Narrow or widen the window, at runtime.
    ///
    /// **`N` is the memory and this is the policy.** The array is sized at
    /// compile time because a device must never be able to allocate its way into
    /// a brownout; what a console can change is how much of it is used. Values
    /// above `N` are capped rather than refused -- there is nothing above `N` to
    /// grant -- and the caller is told by the return value what it actually got.
    ///
    /// Shrinking discards nothing: the entries beyond the new limit simply stop
    /// being consulted, and the ring reuses the slots below it. That is safe in
    /// the direction that matters, because forgetting a frame means recording a
    /// duplicate rather than losing a reading.
    pub fn set_limit(&mut self, entries: usize) -> usize {
        self.limit = entries.clamp(1, N);
        if self.filled > self.limit {
            self.filled = self.limit;
        }
        if self.next >= self.limit {
            self.next = 0;
        }
        self.limit
    }

    /// How many entries are currently in use, of `N`.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The largest this window can be made -- the compiled-in `N`.
    pub fn capacity(&self) -> usize {
        N
    }

    /// Change how long an entry stays meaningful, at runtime.
    ///
    /// The floor that matters is a relay's bundling window: below it, a
    /// direct copy and a relayed copy of one frame stop being recognised as one
    /// reading. The ceiling is how long a node can be power-cycled after its own
    /// last transmission and still be heard rather than taken for a repeat.
    pub fn set_window_ms(&mut self, window_ms: u32) {
        self.window_ms = window_ms.max(1);
    }

    /// The window currently in force, in milliseconds.
    pub fn window_ms(&self) -> u32 {
        self.window_ms
    }

    /// How many entries were dropped while still inside the window.
    ///
    /// **Non-zero means `N` is too small for this fleet.** Not fatal -- it fails
    /// open, recording a duplicate rather than losing a reading -- but it means
    /// the window is not as long as [`SEEN_WINDOW_MS`] says. `N` was inherited
    /// from a relay measurement of 142 frames in one ten-minute window; this
    /// is how you find out whether that still describes the traffic.
    pub fn crowded(&self) -> u32 {
        self.crowded
    }
}

/// Sizing `N`
/// ----------
///
/// **`N` is not a shared number, because the two ends do not see the same
/// traffic.** It has to hold every frame that can arrive inside
/// [`SEEN_WINDOW_MS`]; past that, entries are evicted while still fresh, the
/// window is shorter than it claims, and a late relayed copy is recorded twice.
/// [`Seen::crowded`] counts exactly that, so the number is checkable rather than
/// asserted.
///
/// **Derived from the sending rules, not guessed.** An ordinary wake carries
/// four kinds -- moisture, temperature, battery and fault, the last sent every
/// time so that "healthy" and "did not report" stay distinguishable. `hello` is
/// daily. The wake interval floors at ten minutes on both sensor types
/// (`schedule::INTERVAL_MIN`, `schedule::FLOOR_MINUTES`), so a device at its
/// floor wakes twice inside a fifteen-minute window.
///
/// **Copies cost nothing here**: a duplicate is rejected without being stored,
/// so [`COPIES`] and the number of relays relaying a frame do not multiply
/// the count. Only *distinct* frames occupy a slot.
///
/// For the planned fleet of ten small sensors, five large ones and three
/// relays, everything at its floor at once:
///
/// ```text
///   panel      15 sensors x 4 kinds x 2 wakes   = 120
///              3 relays x 2 vitals x 2       =   6
///              every daily hello clustered      =  15
///                                                 ---
///                                                 141
///
///   relay   10 sensors x 4 kinds x 2 wakes   =  80
///              its own vitals                   =   2
///                                                 ---
///                                                  82
/// ```
///
/// That 141 is worth noting against the 142 frames a range walk actually
/// measured arriving in one window -- a derivation and a measurement that agree
/// without having been made to.
///
/// Each device declares its own `N` beside the traffic it sees, and checks it
/// with [`Seen::crowded`] rather than guessing high.

#[cfg(test)]
mod seen_tests {
    use super::{kind, Seen, SEEN_WINDOW_MS};

    /// Copies of one message arrive within a second of each other.
    const TOGETHER: u32 = 500;

    #[test]
    fn a_first_frame_is_accepted() {
        let mut seen: Seen<8> = Seen::new();
        assert!(seen.accept(1, 1, 2, &[], 0));
    }

    #[test]
    fn an_immediate_repeat_is_dropped() {
        let mut seen: Seen<8> = Seen::new();
        assert!(seen.accept(1, 1, 2, &[], 0));
        assert!(!seen.accept(1, 1, 2, &[], TOGETHER));
    }

    /// The case the panel's old single-value rule got wrong: A, B, A.
    #[test]
    fn a_repeat_separated_by_another_frame_is_still_dropped() {
        let mut seen: Seen<8> = Seen::new();
        assert!(seen.accept(1, 1, 2, &[], 0));
        assert!(seen.accept(1, 1, 1, &[], 10));
        assert!(
            !seen.accept(1, 1, 2, &[], 20),
            "an interleaved copy is the case a second relay produces"
        );
    }

    /// A relayed copy can lag a direct one by the relay's whole bundling
    /// window, which is ten minutes.
    #[test]
    fn a_copy_relayed_ten_minutes_later_is_still_one_reading() {
        let mut seen: Seen<8> = Seen::new();
        assert!(seen.accept(1, 7, 2, &[], 0));
        assert!(!seen.accept(1, 7, 2, &[], 10 * 60 * 1000));
    }

    /// **The regression this window exists to avoid.** A small sensor keeps its
    /// sequence in RAM and restarts at zero on a power cycle, so the same key
    /// legitimately returns much later carrying a new reading.
    #[test]
    fn a_power_cycled_sensor_is_heard_again() {
        let mut seen: Seen<8> = Seen::new();
        for seq in 0..5 {
            assert!(seen.accept(9, seq, 2, &[], seq as u32 * 10));
        }
        let next_battery = SEEN_WINDOW_MS + 1;
        for seq in 0..5 {
            assert!(
                seen.accept(9, seq, 2, &[], next_battery + seq as u32 * 10),
                "seq {seq} after a restart was discarded as a duplicate"
            );
        }
    }

    /// One wake carries several kinds sharing a sequence number.
    #[test]
    fn the_kinds_of_one_wake_are_all_kept() {
        let mut seen: Seen<8> = Seen::new();
        for kind in [0u8, 1, 2, 4, 6] {
            assert!(seen.accept(7, 42, kind, &[], 0), "kind {kind} was dropped as a repeat");
        }
    }

    #[test]
    fn two_devices_do_not_shadow_each_other() {
        let mut seen: Seen<8> = Seen::new();
        assert!(seen.accept(1, 5, 2, &[], 0));
        assert!(seen.accept(2, 5, 2, &[], 0));
    }

    #[test]
    fn the_window_evicts_oldest_first() {
        let mut seen: Seen<2> = Seen::new();
        assert!(seen.accept(1, 1, 0, &[], 0));
        assert!(seen.accept(1, 2, 0, &[], 1));
        // Pushes the first out.
        assert!(seen.accept(1, 3, 0, &[], 2));
        assert!(seen.accept(1, 1, 0, &[], 3), "the oldest should have been evicted");
        assert!(!seen.accept(1, 3, 0, &[], 4), "the newest should still be remembered");
    }

    #[test]
    fn the_limit_can_be_narrowed_and_widened_at_runtime() {
        let mut seen: Seen<8> = Seen::new();
        assert_eq!(seen.capacity(), 8);
        assert_eq!(seen.limit(), 8);
        assert_eq!(seen.set_limit(4), 4);
        // Above the compiled bound is capped, not refused.
        assert_eq!(seen.set_limit(99), 8);
        // Never zero: a window of nothing would accept every duplicate.
        assert_eq!(seen.set_limit(0), 1);
    }

    #[test]
    fn a_narrowed_limit_bounds_what_is_remembered() {
        let mut seen: Seen<8> = Seen::new();
        seen.set_limit(2);
        assert!(seen.accept(1, 1, 0, &[], 0));
        assert!(seen.accept(1, 2, 0, &[], 1));
        assert!(seen.accept(1, 3, 0, &[], 2));
        assert!(seen.accept(1, 1, 0, &[], 3), "the first should have been pushed out");
        assert_eq!(seen.remembered(), 2);
    }

    #[test]
    fn the_time_window_can_be_changed_at_runtime() {
        let mut seen: Seen<8> = Seen::new();
        seen.set_window_ms(1_000);
        assert!(seen.accept(1, 1, 2, &[], 0));
        assert!(!seen.accept(1, 1, 2, &[], 500), "still inside the shortened window");
        assert!(seen.accept(1, 1, 2, &[], 1_500), "past it, so heard again");
        assert_eq!(seen.window_ms(), 1_000);
    }

    /// The signal that `N` is too small: entries pushed out while still fresh.
    #[test]
    fn crowding_is_counted_when_fresh_entries_are_evicted() {
        let mut seen: Seen<4> = Seen::new();
        for seq in 0..4 {
            seen.accept(1, seq, 0, &[], 0);
        }
        assert_eq!(seen.crowded(), 0, "a ring that is merely full is not crowded");
        // A fifth frame, still inside the window, pushes out a fresh entry.
        seen.accept(1, 4, 0, &[], 10);
        assert_eq!(seen.crowded(), 1);
    }

    /// Recycling an entry that has already expired is ordinary, not crowding.
    #[test]
    fn evicting_a_stale_entry_is_not_crowding() {
        let mut seen: Seen<4> = Seen::new();
        for seq in 0..4 {
            seen.accept(1, seq, 0, &[], 0);
        }
        seen.accept(1, 9, 0, &[], SEEN_WINDOW_MS + 1);
        assert_eq!(seen.crowded(), 0);
    }

    #[test]
    fn it_remembers_no_more_than_its_window() {
        let mut seen: Seen<4> = Seen::new();
        for seq in 0..100 {
            seen.accept(1, seq, 0, &[], seq as u32);
        }
        assert_eq!(seen.remembered(), 4);
    }

    /// The millisecond counter rolls over every 49 days and that is not an
    /// event: only differences are used, and they wrap.
    #[test]
    fn a_clock_rollover_is_not_an_event() {
        let mut seen: Seen<8> = Seen::new();
        let before = u32::MAX - 100;
        assert!(seen.accept(1, 1, 2, &[], before));
        // 200 ms later, having wrapped through zero.
        assert!(!seen.accept(1, 1, 2, &[], before.wrapping_add(200)));
    }

    /// The payloads of one small-sensor report, as `Reading` bytes: minimum,
    /// current, maximum, each a little-endian `u16`. The SS sends zero bounds.
    fn reading(current_mv: u16) -> [u8; 6] {
        let [low, high] = current_mv.to_le_bytes();
        [0, 0, low, high, 0, 0]
    }

    /// **The case this fingerprint exists for, from real frames.** On
    /// 2026-09-22 a small sensor was replugged four minutes after its previous
    /// boot. Both boots numbered their frames from zero, so every key repeated
    /// -- and the second report, carrying a different temperature, was dropped
    /// whole. With the payload in the key it is heard.
    #[test]
    fn a_restarted_sensor_with_new_readings_is_heard() {
        let mut seen: Seen<64> = Seen::new();
        let sensor = 0x1234_5678;
        let first_boot = 0;
        let second_boot = 4 * 60 * 1000;

        assert!(seen.accept(sensor, 1, kind::MOISTURE, &reading(902), first_boot));
        assert!(seen.accept(sensor, 2, kind::TEMPERATURE_VOLTS, &reading(1463), first_boot));

        // Same numbers, same kinds, well inside the window -- new values.
        assert!(
            seen.accept(sensor, 1, kind::MOISTURE, &reading(915), second_boot),
            "a restarted sensor's new moisture reading was dropped as a repeat"
        );
        assert!(
            seen.accept(sensor, 2, kind::TEMPERATURE_VOLTS, &reading(1579), second_boot),
            "a restarted sensor's new temperature reading was dropped as a repeat"
        );
    }

    /// The fingerprint must not cost what the window is for: a relay's copy
    /// is the sensor's frame verbatim, and must still be recognised. 41 s is
    /// the delay measured for the relayed copy on the same evening.
    #[test]
    fn a_relayed_copy_is_still_a_duplicate() {
        let mut seen: Seen<64> = Seen::new();
        assert!(seen.accept(0x1234_5678, 5, kind::MOISTURE, &reading(1818), 0));
        assert!(
            !seen.accept(0x1234_5678, 5, kind::MOISTURE, &reading(1818), 41_000),
            "a relayed copy was stored as a second reading"
        );
    }

    /// What the fingerprint still drops: the same number with the same value.
    /// After a restart that is a hello or an empty fault frame, which carries
    /// nothing new -- so dropping it is the correct answer, not a loss.
    #[test]
    fn an_identical_resend_is_still_a_duplicate() {
        let mut seen: Seen<64> = Seen::new();
        let hello = b"\x0b\x080.1.4001f40ch32v003\x00\x00\x00\x00";
        assert!(seen.accept(0x1234_5678, 0, kind::HELLO, hello, 0));
        assert!(!seen.accept(0x1234_5678, 0, kind::HELLO, hello, 4 * 60 * 1000));
        assert!(seen.accept(0x1234_5678, 4, kind::FAULT, b"", 0));
        assert!(!seen.accept(0x1234_5678, 4, kind::FAULT, b"", 4 * 60 * 1000));
    }
}

#[cfg(test)]
mod relay_tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let sent = Relay { heard: 9, frames: 12_345, corrupt: 67, forwarded: 12_000, acked: 11_880 };
        let mut bytes = [0u8; Relay::LEN];
        sent.write(&mut bytes);
        assert_eq!(Relay::read(&bytes), Some(sent));
    }

    /// A short payload is a truncated frame, not a zeroed one.
    #[test]
    fn a_short_payload_is_refused() {
        assert_eq!(Relay::read(&[0u8; Relay::LEN - 1]), None);
    }

    /// The header carries `size`, so a longer payload means a newer node with
    /// fields this build has never heard of. It must read the ones it knows.
    #[test]
    fn a_longer_payload_reads_the_fields_this_build_knows() {
        let sent = Relay { heard: 3, frames: 100, corrupt: 4, forwarded: 90, acked: 88 };
        let mut bytes = [0u8; Relay::LEN + 8];
        let mut head = [0u8; Relay::LEN];
        sent.write(&mut head);
        bytes[..Relay::LEN].copy_from_slice(&head);
        assert_eq!(Relay::read(&bytes), Some(sent));
    }

    #[test]
    fn delivery_is_acked_over_forwarded() {
        let relay = Relay { forwarded: 200, acked: 150, ..Default::default() };
        assert_eq!(relay.delivery_percent(), Some(75));
    }

    /// Nothing forwarded is not nought per cent -- it is no answer at all, and
    /// a chart drawing a zero there would show a failure that has not happened.
    #[test]
    fn nothing_forwarded_has_no_delivery_figure() {
        assert_eq!(Relay::default().delivery_percent(), None);
        assert_eq!(Relay::default().intact_percent(), None);
    }

    #[test]
    fn intact_is_good_frames_over_everything_that_arrived() {
        let relay = Relay { frames: 90, corrupt: 10, ..Default::default() };
        assert_eq!(relay.intact_percent(), Some(90));
    }

    /// A counter near the top of its range must not wrap the percentage.
    ///
    /// This failed when written: `acked * 100` saturated at `u32::MAX` and the
    /// division then reported **one** per cent for a node delivering everything.
    #[test]
    fn a_large_counter_does_not_overflow_the_percentage() {
        let relay = Relay { forwarded: u32::MAX, acked: u32::MAX, ..Default::default() };
        assert_eq!(relay.delivery_percent(), Some(100));
        let half = Relay { forwarded: u32::MAX, acked: u32::MAX / 2, ..Default::default() };
        assert_eq!(half.delivery_percent(), Some(49));
        let intact = Relay { frames: u32::MAX, corrupt: u32::MAX, ..Default::default() };
        assert_eq!(intact.intact_percent(), Some(50));
    }





}
