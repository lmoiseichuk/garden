# The Moisture Sensor Protocol (MSP)

One wire format, spoken by three kinds of device over two very different radios.

| Node | Hardware | Radio | Role |
|---|---|---|---|
| **The large sensor** (LS) | ESP32-C3 (SuperMini class) | ESP-NOW, 2.4 GHz | the existing moisture sensor, now also reporting |
| **The small sensor** (SS) | CH32V003J4M6 @ 8 MHz | WL102-341 OOK, 433 MHz | a cheap, tiny, transmit-only node |
| **The control panel** (MCP) | XIAO 7.5" ePaper (ESP32-C5) | ESP-NOW receive + 433 receive | the database, the screen, the console |

## Three principles, and what each one costs

**Sensors send millivolts, never percentages.** A percentage bakes a calibration
into a device you would have to dig out of a plant pot to revise. Millivolts stay
re-interpretable: a better thermistor curve, a discovered non-linearity, or a
calibration taken badly can all be re-derived from stored history. It is the same
reason the lightning log keeps `energy_raw` rather than only the intensity
computed from it.

It also keeps the SS's firmware small. The CH32V003 is **RV32EC** — no hardware
multiply or divide — and a thermistor wants `ln()` for Steinhart–Hart. Sending
raw counts moves that onto a device with flash to spare.

**Every reading carries its own bounds.** A message says minimum, current and
maximum, so a receiver that has never met this sensor can render it immediately
and no configuration is shared between nodes. Costs four bytes against a frame
that is thirty-three; measured against the alternative — bounds in the boot
message, repeated periodically, and readings that are meaningless until one
arrives — it is the cheaper of the two.

**The logical message is identical on both radios.** Framing differs, because
ESP-NOW already provides it and OOK provides nothing. One parser for the payload,
two framers around it.

## The logical message

Little-endian throughout; both MCU families are.

```
 offset  size  field                          --- envelope ---
      0     4  machineId   stable per node: chip ID, MAC-derived, or "N02\0"
      4     2  seq         increments per distinct message, wraps at 65535
                                              --- body ---
      6     1  type        message type, see below
      7     1  size        payload length in bytes
      8  size  payload
                                              ---
    8+n     2  crc16       over every preceding byte
```

Header is 8 bytes; a reading message is 16 on the wire.

**Everything is naturally aligned, and nothing is padding.** `machineId` is a
`u32` at offset 0, `seq` a `u16` at offset 4, and the payload begins at 8 — so
every `u16` inside a reading message lands on an even boundary and a receiver can
cast straight onto it. The two-byte `seq` occupies exactly the space alignment
would have wasted, which is why widening it costs nothing.

`{type, size, payload}` is the logical body and stays contiguous at offsets 6–8;
`{machineId, seq}` is the envelope that carries it.

**There is no version field, and that is a decision rather than an omission.**
The header layout is **frozen**. The protocol extends by adding message *types*,
never by reshaping the frame — so `size` is enough for a receiver to skip a type
it has never heard of and carry on, and an old node talking to a new one degrades
to "ignored what it did not know" rather than to a misparse.

That is what a version byte would otherwise have bought, and it holds only while
the rule holds. If the header ever genuinely must change — a wider `machineId`, a
two-byte `size` — the change moves the CRC's span, so an old receiver rejects the
frame outright rather than misreading it. Loud, which is the acceptable failure.
The one edit this design cannot detect is *reinterpreting* an existing field in
place at the same length, so that is the thing never to do.

**`seq` counts distinct messages, not transmissions.** The OOK repeats of one
reading all carry the *same* value — that is precisely how the receiver tells
a repeat from a genuinely new reading, and getting it backwards would turn every
report into three readings.

It is also the cheapest possible loss estimate: gaps in the sequence are packets
the receiver never saw, and a jump back to a low number is a sensor that rebooted.

**Sixteen bits, not eight.** A `u8` wraps inside a day at the floor interval, and a wrapped counter makes duplicate detection ambiguous exactly when the
link is worst and repeats matter most. `u16` fits in space the alignment padding
was already spending.

**It is the low half of a persisted total, not a count since boot.** These nodes
are expected to run two to three years on one cell; a counter that restarted at
zero on every reset would make `seq` meaningless across exactly the events worth
noticing. So the node keeps a `u32` message count in non-volatile storage and
`seq` is its low sixteen bits — which makes it the same number as the hello
message's `messages sent`, at a different width, and lets a receiver reconstruct
the full count from one hello plus the deltas after it.

> **Do not write that counter to flash on every message.** A CH32V003 page is
> typically rated around 10 000 erase cycles — verify for your part — and a
> message every few minutes for three years is several hundred thousand. Persist
> every N (16 or 64) and resume at `stored + N` on boot: the counter then jumps
> forward a little after each reset, never backwards, and forward gaps already
> mean "lost or rebooted" to the receiver. ESP32 NVS wear-levels internally, so
> the LS can be less careful — but the same stride costs it nothing either.

### CRC

**CRC-16/CCITT-FALSE.** Polynomial `0x1021`, initial value `0xFFFF`, no input or
output reflection, no final XOR. Named exactly because "CCITT" alone describes at
least four mutually incompatible variants, and picking the wrong one produces a
link that never works and never says why.

On the CH32V003 compute it **bitwise**: a 256-entry table is 512 bytes of a 16 KB
part, and bitwise over a 16-byte message is roughly 200 µs at 8 MHz — irrelevant
beside the radio time that follows it.

## Message types

| | | Direction | Sent |
|---|---|---|---|
| 0 | hello | sensor → panel | cold boot, then daily |
| 1 | battery | sensor → panel | every report |
| 2 | moisture | sensor → panel | every report |
| 3 | temperature, as a voltage — or, from a `relay`, its receiver's activity | sensor → panel | SS — the panel converts; from a relay, pulses a second ([below](#type-3--temperature-as-a-voltage-or-a-relays-receiver)) |
| 4 | temperature, absolute | sensor → panel | LS only — it can do the arithmetic |
| 5 | the panel is here, and the time | **panel → node** | in reply to a broadcast |
| 6 | what is wrong | sensor → panel | every report — empty text means healthy |
| 7 | what a relay carried | relay → panel | daily, with its hello |
| 8 | a frame that waited, and when it was taken — **planned** | LS, relay → panel | a queued frame, when it is finally delivered |
| 9 | what the panel knows about a device, or a machine type -- and the wingman asking for it | **panel ↔ wingman** | everything when a wingman is registered, on every change, daily, and the forgets at its every hello; a heading on every forward; a request when the wingman lacks one |
| 254 | pong | any → the asker | in reply to a ping |
| 255 | ping | any → everyone | a survey run, or to hand out the time |

**254 and 255 are numbered from the top on purpose.** They are the survey's own
types rather than the network's traffic, and keeping them out of the
low-numbered run leaves that space for the network. Nothing about the framing
differs — they are ordinary MSP messages and travel over either radio.

**A relay forwards frames verbatim**, and that is a protocol requirement
rather than an implementation detail. It re-sends the sensor's bytes unchanged
over ESP-NOW — same `machine_id`, same `seq`, same CRC — so the check still
validates end to end at the panel, `(machine_id, seq)` still deduplicates a
reading that arrived over both radios, and a relay can forward message types
it has never heard of. Several frames may be concatenated in one ESP-NOW
datagram; `size` and `frame_extent` are what let a receiver walk them. See
[the relay design](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/relay/README.md).

**Values are wire constants and are never reused.** The protocol extends by
adding types, and `size` lets a receiver skip one it has never heard of — so a
panel older than its sensors loses the meaning of a message but not the message.

### When a report happens

"Every report" above is doing a lot of work, so here is what a report is. **Both
sensors run the same rule**, which is worth stating plainly because they share
almost no code — one is Rust on an ESP32-C3 with an operating system under it,
the other is 4 KB of bare metal on a CH32V003:

> **On boot, and every 24 hours: a hello, and every channel with it.**
> **Otherwise: nothing, until one channel moves by one percent — then all of them.**

Three consequences, each deliberate:

- **A quiet device is quiet.** A settled pot moves nothing for hours and says
  nothing for hours. The radio is the expensive part of a wake on both devices
  (~309 ms of PHY bring-up on the LS; the transmitter's whole duty cycle on the
  SS), so silence is the design, not a failure.
- **The daily hello carries the full set**, not just the greeting. It is the one
  moment the panel is guaranteed to hear from a node, so it is also the only
  guard against a channel that has been flat for a week being *missing* from the
  record rather than merely unchanged.
- **One channel moving sends all of them.** The window is the cost, not the
  frame — once the radio is on, twenty more bytes are free — so there is no
  reason to be selective about what rides along.

"One percent" means percentage points of moisture or of pack charge. For
temperature it is **one degree**, absolutely, and the difference is not
pedantry: a percentage of a Celsius reading has no meaning, since one percent of
0 °C is zero and below freezing the sign inverts so the test runs backwards. The
SS's temperature is sent as a raw voltage (type 3), where a true one percent is
well defined; the LS converts on the device (type 4) and uses the degree.

**The comparison is against the last message the panel was sent**, never against
the previous reading and never against what the LS drew on its own glass. Both
alternatives are wrong in ways that only show up in the field: sample-to-sample
loses a slow drift entirely, because every individual step is inside the
deadband; and keying off the screen means a unit whose panel is broken — the one
unit for which the radio is the *only* way readings escape — never advances its
baseline and re-sends an unchanged reading on every single wake.

A fault appearing or clearing also sends, on its own. An unreadable probe
reports nothing that *can* drift, so without that a device would fall silent at
exactly the moment it had something to say.

The LS's screen is a **separate** decision with a narrower rule — moisture only,
plus a rate limit — because a refresh costs *seconds* of full-panel flashing
where a frame costs milliseconds. The measured figure lives in
[the LS's README](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/large_sensor/README.md), which is the page that owns panel
measurements; the two rules are checked side by side in
`src/ls/tests/host/schedule.rs`.

### types 255 and 254 — ping and pong

```
 offset  size  field
      0     4  seconds     the sender's clock, or 0 if it has none
```

A ping asks "is anyone there, and what time is it"; a pong answers "I am, and
here is mine". Both carry the same four-byte payload, so one struct describes
both, and the machine id in the envelope says who answered.

**It is a survey tool first.** Two gates, one walking the garden, are how you
find out where a sensor will actually be heard from — the asker counts what came
back and the carried unit shows a colour per exchange. What that measures is the
*round trip*, which is worth stating because it is easy to misread: a pass means
the ping arrived **and** the answer got home. A one-way link that works perfectly
in the direction that matters can still score badly, and did — the sensors only
ever transmit, so one-way delivery is the number that describes the deployment.

**Measured, two gates a metre apart at 2400 bit/s:** a round trip takes 1.2–2.1 s
with three copies each way and the answering gate holding off 1 s before it
replies. That number sets the pacing: a survey cannot ask faster than its own
exchange takes, and a gate that pings every second simply talks over the answers
to its previous question.

Two rules make the exchange behave:

- **A pong is never answered with another pong**, or two instruments would talk
  to each other until one was switched off.
- **An asker ignores its own echo.** The transmitter is centimetres from the
  receiver, so a gate hears itself first, every time; without a deaf window it
  scores its own question as an answer and misses the real one behind it.

#### It also carries the time

The clock rides along because it costs nothing: the payload was already there.

**A device with no clock adopts the time it hears; a device with a clock keeps
its own.** That is the whole rule, and it makes time flow outward from whoever
was set by hand without anything having to know the topology. A gate carried
into a garden with a dead clock comes back knowing roughly what time it is.

Nothing here is a time *protocol*. There is no round-trip correction, no drift
discipline, and a hop costs whatever the exchange took — a second or two. For
stamping soil readings that is far below the noise; for anything needing better,
this is the wrong mechanism.

**The asker adopts too, now.** Until 2026-08-19 only the *answerer* did, which
suits a desk gate handing its clock to one being carried around and suits nothing
else: a node that pings *because* it wants the time got nothing from the exchange
it started, and the pong's time was printed and thrown away. Both directions now
run the same rule, so it stays true that time flows from whoever was set by hand.

**But pinging is not how a node should ask.** 433 MHz is the expensive, lossy,
listen-nothing band; asking the time over it costs two transmissions and a
listening window, and can simply fail. A node on ESP-NOW has a better question
available that it is already asking — see below.

### type 0 — hello

Sent on cold boot, then **once every 24 hours** — a heartbeat as much as an
introduction.

**It exists because silence is otherwise ambiguous.** Nodes report when a reading
changes enough to be worth sending, so a sensor sitting in stable soil says
nothing for days — and a sensor with a flat cell, a snapped probe or a failed
radio also says nothing. Without a daily beat those two are indistinguishable,
and the failure mode of a moisture monitor is not a wrong reading, it is a plant
that quietly stopped being monitored.

So the panel can flag a node it has not heard from in about 26 hours, and be
right. It also means every node emits at least one message a day, which is the
floor the `seq` gap statistics need to mean anything.

The repeat matters for a second reason on the 433 side: the SS has no receiver
and cannot be asked. A hello lost to a panel that was rebooting, out of range, or
busy with a 3.8 s refresh would otherwise be gone until the next power cycle — a
sensor deployed before its panel existed has to converge on its own, and a daily
retry does that without anyone visiting the plant pot.

```
 offset  size  field
      0     1  version length v, 1..=16
      1     1  machine length m, 1..=16
      2     v  firmware version, ASCII, e.g. "0.14.a320944"
    2+v     m  machine type, ASCII, e.g. "esp32c3", "ch32v003"
  2+v+m     4  messages sent, lifetime, u32 little-endian
```

**Twenty-six bytes** for the strings these devices now use. `messages sent` is
the **same counter** whose low sixteen bits are `seq` — a lifetime total across
every power cycle, not a count since boot.

#### The machine types

Each firmware's own literal, compared exactly. A receiver that does not know
one files the device like any other, with no built-in scale.

| machine type | sent by | what the panel does with it |
|---|---|---|
| `ch32v003` | the small sensor | its built-in scale |
| `esp32c3` | the large sensor | nothing special: it sends its own scale |
| `mailbox` | the mailbox | its moisture is a lid -- see [type 2](#type-2--moisture) |
| `relay` | a relay, for its own vitals | **its type 3 is its receiver's activity**, not a junction -- see [type 3](#type-3--temperature-as-a-voltage-or-a-relays-receiver) (from panel 0.43.0) |
| `gate`, `gate-ant` | a gate posing as a node | nothing special |
| `wingman` | the [wingman](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/wingman/README.md), once at boot and on its `hello` | **registers the sender as the one it forwards to**, and never draws it on the e-paper |

**`wingman` is the one machine type whose hello the panel acts on** (from
panel 0.37.0, 2026-10-01). The wingman's hello is an ordinary type 0, laid out
as above and sent the way a large sensor sends the hello of a cold boot --
broadcast, at the quietest rung -- and the panel answers it, as it answers
everything, with type 5 and its time, which is how the wingman sets its clock.
The panel then registers the sender as its forwarding target, unless the
console's `wingman off` is in force, and only when the hello's machine id is the
sender's own (the last four bytes of its MAC): a repeated hello registers
nobody. **No message type was added**; the string is spelled once, as
`msp::WINGMAN_MACHINE`, and the wingman and the panel both use it. The wingman
never sends type 5 -- a relay adopts whoever does as its panel.

#### Sixteen, not eight, since 2026-09-17

Both name fields were capped at 8. That was enough while a version was a release
number like `0.9.6`, and stopped being enough when versions gained the build's
commit — `0.14.a320944`, twelve characters. Truncated at eight it arrived as
`0.14.a32`: three hex digits of commit, one image in four thousand, which names
nothing anyone can check out and rebuild. The whole reason to carry the commit is
that a node's version is enough to reproduce the image it is running.

The cost is six bytes on a frame each node sends once a day — 20 ms of airtime at
2400 bit/s, nothing measurable on ESP-NOW.

**The widening is compatible in one direction only, so flash receivers first.**
The field is length-prefixed, so a node still sending a six-byte version is read
correctly by a panel built with sixteen. The other way round is the problem: a
reader dispatches between the two historical layouts by asking whether the first
byte is a *length*, and it asks that against whatever limit it was compiled with.
A panel still built with eight sees a length of twelve, decides it cannot be a
length, and reads the frame as the old padded layout — yielding a version and
machine type that are nonsense rather than a parse that fails.

#### Both names are checked before the hello counts

A hello is what brings a device into existence at the panel, so it is the one
message where a false positive is permanent: the id appears on the screen and
stays there.

That is not hypothetical. The integrity check is a 16-bit CRC, so a frame-shaped
burst of receiver noise passes it **one time in 65,536** — and an idle
superheterodyne receiver offers a frame-shaped burst about twice a second. A
150-second capture on `gate2` logged 387 of them. A false accept is therefore
expected every few hours of listening, and one of those produced a machine id on
the panel that had never existed.

So `Hello::read` requires both names to be **non-empty** and **printable ASCII**
before it returns anything. Every node fills both fields — the version comes from
`buildstamp`, the machine type is a literal in the firmware — so an empty one
cannot have come from working firmware, and noise that survives a UTF-8 check is
still overwhelmingly control bytes.

It is deliberately not a pattern match. A future node may call itself something
nobody has thought of, and a filter admitting only recognised names would
silently lose a real device — much worse than admitting a phantom, which is
visible and can be forgotten.

This does not close the hole on its own: the panel records a device from *any*
frame kind, so noise landing as a reading still creates an entry. Such an entry
has no machine type and no version, because only a hello sets those, which is
also how to recognise one on the screen.

#### Why it is length-prefixed, since 2026-08-19

This was two 8-byte NUL-padded fields and a little-endian `u32`, twenty bytes
exactly, which is the obvious layout for a node that builds it with two
`memcpy`s. On an OOK link it was also the worst frame in the protocol.

A run of identical bits is **one unbroken pulse** on the air, and the receiver's
RMT ends a capture on any pulse longer than its window. The padded layout ended
with three NULs of version padding, then a `lifetime_messages` of zero on a
device's *first* hello, then the top of the CRC — **42 identical bits**, which no
window can outlast below about 1313 bit/s.

That the worst frame in the protocol was also the *first* one a node ever sends
is what made it more than a slow-rate curiosity: a node whose first hello
truncates never gets a reply, so it never learns the panel's address, so it sends
another first hello.

The layout above has no padding to run on, and spends the counter as a varint so
the common small value costs one byte instead of four. The longest run drops from
42 bits to **29** — and those 29 are now in the *header* (`seq` and `type` are
both zero on a first hello), which is as far as a payload change can reach. See
[the capture window](#the-capture-window) below.

#### Both layouts are read

A receiver accepts either, because sensors are reflashed one at a time and a node
still running the padded layout has to keep introducing itself. They cannot be
confused: the first byte is a *length* in the new layout, so 1..=16, and the
first character of a version string in the old, so an ASCII digit at 0x30 or
above. The discriminator has room to spare at any limit below 48.

#### The counter is a plain `u32`, since 2026-09-17

It was an LEB128 varint. The reasoning was that a fixed field holding zero is 32
identical bits, and a node's first hello is exactly when the counter is zero — a
run of one level is a single unbroken pulse on the air and ends the receiver's
capture. See [the capture window](#the-capture-window).

**That reasoning counted the field in isolation, and when measured it was
wrong.** In a real frame the counter is bounded by the machine type's last ASCII
character on one side and CRC bits on the other. Built with the encoder, a first
hello — `seq` and `kind` both zero, counter zero — measures:

| counter spelled as | payload | frame | longest run |
|---|---|---|---|
| LEB128 varint | 23 B | 33 B | 27 bits |
| plain `u16` | 24 B | 34 B | 27 bits |
| plain `u24` | 25 B | 35 B | 27 bits |
| **plain `u32`** | 26 B | 36 B | **34 bits** |
| `u32` + `u32 spare[3]` | 38 B | 48 B | **128 bits** |

Against a budget of 49 ([`MAX_LEVEL_RUN_BITS`]). So the varint was buying nothing
a field readable in a hex dump does not, at the cost of the one construction here
that cannot be read off the wire by eye. The change costs one byte in the common
case and seven bits of run.

**Reserved zero space is the thing that does not fit.** Three spare `u32`s are 96
contiguous zero bits and measure a **128-bit** run — 2.6x the budget, and worse
than the NUL-padded layout that scored a gate 0 of 100 and left nodes unable to
learn the panel's address. Room for later fields costs nothing if it is not sent:
`size` is in the header, so a field added in a future version makes the payload
longer and a reader that runs out of bytes treats it as absent. That is already
how the clock was added to the panel reply.

> **The machine id dominates all of this.** Every figure above is for a real id.
> With an all-zero machine id the header alone contributes 56 zero bits and
> *every* layout is over budget — 60 bits for the varint, 59 for the `u32`. It is
> not a `u32` problem and not a new one; an id is the last four bytes of a MAC,
> so all-zero is not a device that exists. Worth knowing before reading a run
> measurement taken with a placeholder id.

#### Three layouts are read

A receiver accepts all three, because sensors are reflashed one at a time and a
node still running an older one has to keep introducing itself.

| layout | how it is recognised |
|---|---|
| NUL-padded, two 8-byte fields + `u32` | first byte is an ASCII digit, 0x30 or above |
| length-prefixed + varint counter | first byte is a length, 1..=16; tail is **not** 4 bytes |
| length-prefixed + `u32` counter | first byte is a length, 1..=16; tail is **exactly** 4 bytes |

The length discriminator has room to spare at any limit below 48. The counter
discriminator is the tail's width, and it works because a varint's width is a
function of its value: one byte below 128, two below 16 384, three below
2 097 152. A node would need to have sent two million messages before its varint
reached four bytes and became ambiguous with a `u32` — fifty-seven years at a
hundred a day, and the SS's counter restarts on power loss anyway. Past that the
ambiguity cannot arise, because nothing writes varints any more.

**One consequence worth stating: a counter truncated on the air is caught by the
CRC, not by the parser.** While both spellings are accepted, a `u32` cut short to
one, two or three bytes is indistinguishable from a legitimate short varint —
the parser has no way to know which was sent. It is the frame check that rejects
such a frame, before the payload is ever parsed. A varint that is *itself*
malformed — a terminator with bytes after it, or no terminator at all — is still
refused outright.

Note what is *not* here: no calibration bounds, because every reading carries its
own. A panel meeting a node for the first time can render it from that node's
next reading rather than waiting up to a day for a hello — the hello only fills
in identity and confirms life. **It carries no calibration bounds**, because every reading message
carries its own — putting them here as well would be two sources of the same
truth, and the one that goes stale is always the one nobody looks at.

**A bound of 0 in a reading means "not calibrated".** The panel shows raw
millivolts and flags the node rather than inventing a scale. Calibration is:
expose the sensor to each endpoint, then power-cycle so the stored bounds take
effect.

### type 1 — battery

```
      0     2  minimum mV    predefined or measured
      2     2  current mV    measured
      4     2  maximum mV    predefined or measured
```

### type 2 — moisture

Same shape. Minimum is the reading in air, maximum the reading in water.

**From a machine type `mailbox` it is a lid position, not soil.** The mailbox
sensor (doc/mailbox/) sends `1, 101 - position, 101`: its position, 0 % shut
to 100 % open, on a 1..101 scale. It starts at 1 because a zero minimum means
"not calibrated", and it is inverted so that the panel's ordinary reading of
this type, where a lower value is wetter, draws 100 % for an open lid. It is
the same frame, read by the same code; only the panel's words for the result
differ, keyed on the machine type from the hello. No new type was needed.

### type 3 — temperature, as a voltage, or a relay's receiver

Same shape. The thermistor divider's reading and the two calibration points it
sits between. The panel converts; the sensor does not.

**From a machine type `relay` it is the relay's 433 MHz receiver activity, not
a temperature** (panel 0.43.0, 2026-10-03). `current` is the **pulses a second**
its receiver counted, averaged since the relay's previous report -- about an
hour -- with the time the receiver was jammed counted as very busy; both bounds
are zero. An idle superheterodyne receiver is never quiet -- its AGC winds up on
thermal noise -- so a working one reports its own noise floor, in the hundreds,
a jammed one thousands, and `0` is a receiver that is deaf or dead. As I put
it: "to show activity + noise", "a primary param for relay".

```
      0     2  minimum mV    0
      2     2  current mV    pulses a second, u16
      4     2  maximum mV    0
```

The panel tells the two meanings apart by the machine type the device's hello
gave -- `msp::RELAY_MACHINE` -- and keeps a relay's as a reading of its own:
**never converted to degrees**, never filed with a temperature. A relay's
temperature is [type 4](#type-4--absolute-temperature), its die. On the glass it
is the relay's `P` row and its first chart, where a sensor's water goes
([the panel](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/control_panel/README.md#what-a-cell-shows)). Like the mailbox's
type 2 it is the same frame, read by the same code, and no message type was
added. What a relay counts, and when it sends it, is
[the relay's](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/relay/README.md) to say.

**A receiver that predates this reads a relay's type 3 as a junction, and the
arithmetic answers.** Converted against the relay's battery as its supply,
400 pulses a second is −17 °C, 2000 is 26 °C, and 5000 is no answer at all --
and on a panel before 0.43.0 a junction outranks the relay's own die reading,
so that is what its `T` bar shows. **So the panel goes first**: 0.43.0 or
later before any relay sends one. The wingman's screen
(`src/glass`, `Sample::from_payload`) reads every type 3 as a junction
whatever the machine type, and needs the same change before then.

### type 4 — absolute temperature

```
      0     2  current, centi-celsius, SIGNED (i16)
```

**Centi-celsius and signed, not milli-celsius unsigned.** `u16` milli-celsius
covers 0.000 to 65.535 °C — it cannot express frost at all, and a soil sensor
that cannot report a freeze is missing the reading that matters most to a plant.
`i16` centi-celsius spans −327.68 to +327.67 °C at 0.01 °C, in the same two bytes.

### type 5 — the panel is here, and the time

```
      0     4  seconds   the panel's clock, Unix epoch, little-endian
```

**The only message that travels panel-to-node**, and the only one sent unicast in
reply to something.

It exists so a sensor can learn where to send without anyone configuring it. A
sensor with no stored address broadcasts; nobody acknowledges a broadcast, so it
learns nothing from the attempt. The panel answers this to the sender, and the
sensor keeps the *source address* — the payload is empty because the address is
already in the MAC header.

From then on the sensor unicasts and gets a MAC-layer acknowledgement, which is
real delivery feedback rather than hope. A unicast that goes unacknowledged
forgets the address and skips that cycle: the panel may be behind something,
switched off, or flat, and none of those are fixed by transmitting again. The
next cycle starts from broadcast and relearns wherever the panel now lives.

**The SS cannot receive this at all**, which is why it is an optimisation and
never a requirement. Everything works without it, just unacknowledged.

#### Why the time rides here rather than in a message of its own

**"Who is the panel?" and "what time is it?" have the same answer and the same
authority**, so they are one exchange. The panel is the timekeeper for this
network by construction — it is the only device with a console, a screen and
somebody to set it — and the discovery reply is the only packet it ever sends
unprompted to a node. Putting the clock in it costs four bytes on a hop that
already happens, against a new message type, its own schedule, and a round trip.

So a node that wants a clock **asks who the panel is once a day** and takes the
time from the answer. Nothing has to know the topology, nothing polls, and the
mechanism a node uses to find the panel after a reboot is the same one it uses to
stay in time — which means it is exercised constantly rather than only in the
rare case, and cannot rot unnoticed.

**This was a compatible change, not a versioned one.** Type 5 was empty until
2026-08-19. `size` lives in the header, so a node that only reads the source
address — which is every node shipped before this — is unaffected, and
`Panel::read` returns `None` for a short payload rather than treating it as an
error. That is the frozen-header rule in [Three principles](#three-principles-and-what-each-one-costs)
doing the job it was frozen for.

**It does not help the SS**, which has no receiver and no clock, and is not meant
to: the SS sends readings and the panel stamps them on arrival. The nodes this
serves are the ones with an ESP-NOW receiver and something to timestamp — a
relay reporting its own battery history, a gate that has just booted.

### type 6 — what is wrong

```
      0     n  UTF-8 text, empty when nothing is wrong
```

**Text, not a bitfield.** A bitfield was written first and was the wrong shape:
sixteen bits allocated centrally, and a receiver that cannot name a bit it has
never been told about. Text needs no shared vocabulary — a sensor says what is
wrong in words, and a panel that has never heard of the condition still displays
it, stores it, and shows the device as unhealthy.

The argument for packing it small does not survive measurement. Bringing the
radio up costs **309 ms against a ~2 ms transmission**, so forty more bytes are
free on ESP-NOW.

**They are not free on 433 MHz**, where airtime is linear in length: 8 bytes is
53 ms, tripled for the repeats. The SS should be terse — `"probe,cal"` rather
than a sentence. Same vocabulary either way, so the panel's job does not change.

No length prefix — the frame header already carries `size`, so the payload *is*
the string.

**Sent on every report, including when nothing is wrong**, in which case it is
empty. A message that appeared only on failure would make "healthy" and "did not
report this cycle" indistinguishable, and a panel would have to infer recovery
from an absence. An empty fault is a positive statement that the device checked.

That gives the panel raise-and-clear for free: a non-empty message raises, an
empty one clears, and the panel timestamps only the *changes* so "broken for
three hours" survives the hourly reports that repeat the same complaint.

What the LS currently reports:

```
pack implausible            the reading fell outside the plausible range
pack divider disconnected   low but NOISY -- a floating pin, not a flat cell
pack unreadable             the ADC read failed outright
soil unreadable
not calibrated              readings are millivolts and nothing more
temperature unreadable
power management unavailable
panel absent                the last draw did not reach the glass
```

**"This reading looks strange" is deliberately absent.** A value that jumps
implausibly is worth noticing, and the sensor is the wrong place to notice it:
that judgement needs history, and the sensor has 2 KB of RAM and a log it cannot
analyse while the panel keeps every reading it has ever heard. A sensor reports
what it measured; the panel has the context to disbelieve it.

`panel absent` is necessarily *last* wake's answer, because reporting happens
before drawing. That is the honest ordering: this wake has not tried yet, and
claiming success before the attempt would be a lie that cleared itself every
cycle.

### type 7 — what a relay carried

```
      0     2  sensors heard          u16
      2     4  frames, CRC passed     u32
      6     4  frames, CRC failed     u32
     10     4  datagrams forwarded    u32
     14     4  of those, acknowledged u32
```

**This was reserved as type 7 before it existed**, with type 6 carrying it as
text in the meantime. It is structured now because these are five numbers meant
to be charted and compared, and a chart wants a type — where a fault is a
condition a panel may never have heard of, and needs none.

**A relay's own numbers, which nothing else can report.** Every other frame it
sends belongs to somebody else: forwarded traffic carries the *sensor's* machine
id, so the panel attributes it to the sensor. That leaves the questions only the
node can answer, and they are the ones that decide where a relay gets bolted.

**Lifetime counters, not per-window rates.** The panel differences consecutive
samples, exactly as it already does with a hello's lifetime count — and that
survives a lost sample where a rate does not: a missed window leaves a gap the
next sample closes, rather than a number nobody can reconstruct. A counter that
goes *backwards* means the node restarted, which is the same signal a lifetime
count going backwards already carries.

`u32` and not `u16`: ten sensors at four frames an hour is 2,400 a day, so a
16-bit counter wraps in under a month and the first thing a chart would show is
a cliff that never happened.

**Frames and corrupt frames are kept apart because they answer opposite
questions.** Corrupt rising while good frames hold steady is a link at its range
limit; both falling together is a node that has gone deaf.

Acknowledged is not delivered — an acknowledgement is from the far radio, not
the far reader — but it is the only delivery signal a sender gets, and
*forwarded minus acknowledged* is unambiguously **not** delivered.

**Daily, not per window.** The counters are cumulative, so one sample a day
draws the rate; and the question they answer changes when somebody moves a box
or fits an aerial, not every ten minutes. At window cadence a relay's own
traffic would be 144 times larger for no more information.

### type 8 — a frame that waited, and when it was taken (planned)

**Planned 2026-09-28, not implemented.** Specified now so the next large-sensor
firmware - the one that comes with its hardware revision, since reflashing a
deployed LS means re-sealing it - and the relays can take it together.

```
      0     4  taken     when the reading was taken, in the panel's time
                         (epoch seconds, little-endian)
      4     n  frame     the original frame, verbatim - its own header,
                         payload and CRC
```

**Who sends it: a node that held a frame back instead of delivering it at
once.** The large sensor, for readings its flash backlog kept while the panel
was out of reach; a relay, for 433 frames it heard but could not pass on. Both
know the panel's time - it rides every type 5 reply and the panel's periodic
beacon - so `taken` is in the panel's own clock. A node that has never been
told the time sends the frame bare, as today. The small sensor sends nothing
new: it never queues and has no clock.

**What the panel does with it:** unwraps the inner frame and handles it as if
it had arrived directly - the same `(machine_id, seq)` deduplication - but
stamps its reading **`min(arrival, taken)`**. A reading can never be dated
after the moment the panel received it, so a node's clock that runs ahead
cannot put a reading in the future.

**Why it is needed.** Today a held-back reading's time is estimated from its
sequence gap times the device's message rate, anchored at its hellos. That
drifts when the rate changes while the device is out of reach - a sensor
reports more often as the soil dries - and a relay's queue cannot be estimated
at all, because the time a relay held a frame is not in the sensor's sequence.
The node that queued the frame is the only one that knows exactly when.

**Why a wrapper and not a new field.** Frames are forwarded verbatim - the CRC
checks end to end, and `(machine_id, seq)` deduplicates a reading that arrived
by two routes - so the time has to travel outside the original frame. The
wrapper is additive: the frame inside is untouched.

**Order of rollout: the panel first.** A panel that does not know type 8 skips
it by `size`, and the queued reading inside would be lost with it. So the panel
learns type 8 before any node sends it; relays follow, then the large sensors
with their revision. As every radio change here, it is proven on the gates
first - a gate can hold frames back and deliver them late.

### type 9 — what the panel knows about a device, or a machine type

**Defined 2026-10-01; sent from panel 0.38.0, kept from wingman 0.12.0.** The
format, its writer and its readers are `msp::device`, host-tested. Three uses,
one kind -- my choice, "one new message type for all node params":

| | sent by | to | what it is |
|---|---|---|---|
| **a profile** | the panel | its wingman | what the panel knows about a device or a machine type -- [the keys](#the-keys) |
| **a heading** | the panel | its wingman | how the panel heard one datagram it forwards, in front of it -- [below](#a-heading-on-every-forward) |
| **a request** | the wingman | its panel | the profile it lacks, asked for -- [below](#asking-the-request) |

```
 offset  size  field
      0     n  UTF-8 text: key=value pairs, one per line
```

**Who sends it, and why.** The panel, unicast, to its registered wingman —
the one whose [hello](#the-machine-types) registered it, or the one
`wingman <mac>` named. The wingman is forwarded every frame the panel hears,
verbatim — but a frame carries millivolts and a machine id, and what turns those
into a named plant at a percentage lives only on the panel: the names a person
gave, the scales it draws against, the corrections it applies, the levels it
alerts at. This is how they travel. It is never broadcast, never put on 433,
and never sent to a node. The wingman sends one kind 9 frame of its own, the
request, unicast to its panel and to nobody else.

**Which way it travels says what it is.** A profile and a request are the same
bytes read the other way round, so neither end reads the other's: **the panel
takes kind 9 only from its registered wingman, and reads it as a request**; the
wingman takes it only from the panel it learned from the answer to its hello,
addressed to itself, and reads it as a profile or a heading. Kind 9 from anybody
else is ignored at both ends: the panel counts it on the `sync:` line of
`health`; the wingman does not count it -- a gate forwarding to it on the bench
puts its own heading in front of every forward, honest and merely not the
panel's -- and says once per sender on its log that it passed one over.

**Never forwarded, either.** A board that forwards what it hears to a wingman —
the panel, or a gate with one registered — holds back any datagram that holds a
type 9 frame (`msp::device::holds_a_profile`, called by `src/forward`). One
heard from the air can only be noise that passed its CRC or a frame meant for
another board, and forwarded it would look exactly like the panel's own. The
heading a forward carries is put in front of the datagram *after* that check,
by `src/forward` itself, and the panel's profiles are sent by it directly
(`forward::to_wingman`), never through the forwarding path. So a profile that
reaches the wingman addressed to it is the panel's, and the wingman takes one
only that way, from the panel's address, and only if `msp::device::believable`
agrees.

**One is called a profile**: a device's profile, or a machine type's. Not a
*description* — on the panel that word already names the free-text note a
person types with `describe`, which the e-paper prints in a device's cell, and
which a profile carries as its `description` key.

**The envelope says what is described, not who sent it:**

| machine id | the pairs describe |
|---|---|
| any but 0 | that device — the values the panel uses for it |
| 0 | a machine type, named by the frame's `machine` pair — the type's defaults |

Every other type is the machine in its envelope speaking; this one is the panel
speaking *about* it. That is why `msp::believable` — the rule for a node's frame,
used by the panel's store, a relay's queue and the wingman's archive — refuses
it at every machine id, so a profile can never make a device look heard,
and why the wingman routes it before that check, as it routes the panel's time,
to `msp::device::believable`. Machine id 0 is no device — the panel sends its own
frames as machine 0 — so "about the type" cannot be mistaken for "about a
device".

`seq` is the panel's count of frames of this type. A receiver needs nothing from
it beyond the duplicate window every frame passes through.

#### The text

```
name=tall fern
machine=ch32v003
moisture.dry_mv=2005
moisture.wet_mv=790
```

- **One pair per line**, lines separated by a newline, `0x0A`. The writer puts
  none after the last pair; a reader accepts a payload that ends with one and a
  payload that does not, and passes over a blank line.
- **The first `=` splits key from value**, so a value may contain `=` and a key
  may not.
- A **key** is one or more printable ASCII characters other than a space and
  `=`: full words, grouped by what they describe, the unit last.
- A **value** is UTF-8 text with no control character in it — a newline above
  all, which would end the pair and make the rest a pair of its own. The writer
  cuts a value at the first one, and leaves the pair out if that cut leaves
  nothing — sent empty, it would read as a clear. A payload carrying one is not
  believed.
- Numbers are **plain decimal**, signed where the table says so, with the unit
  in the key's name.
- **Absent leaves, empty clears, unknown is passed over.** A key missing from a
  frame leaves what the receiver holds; a key with an empty value clears it; a
  key the receiver does not know is skipped. A key given twice, in one frame or
  across several, takes the later value. `forgotten` is the one key that is not
  a value to hold but an event to act on — see the table.

#### The keys

| key | unit | meaning | in a type's frame | absent: never sent, or cleared |
|---|---|---|---|---|
| `name` | text | the device's name, as the panel shows it | not used | show the machine id |
| `description` | text | the note a person typed with the panel's `describe` | not used | none |
| `machine` | text | the machine type the device reports in its hello, e.g. `ch32v003` | **required** — the type the frame describes. The writer puts it at the head of every frame; a receiver takes it wherever it is, the later one winning as for any key, and refuses the frame if that one is empty | wait for the device's hello |
| `moisture.dry_mv` | mV | what the panel draws as **0 %** moisture: the dry end, the higher number | the type's default | see [the order below](#which-value-a-receiver-uses) |
| `moisture.wet_mv` | mV | what the panel draws as **100 %** moisture: the wet end, the lower number | the type's default | as `moisture.dry_mv` |
| `moisture.alert_below_percent` | % | alert when moisture falls below this | the type's default | no alert |
| `battery.empty_mv` | mV | what the panel draws as an empty battery | the type's default | as `moisture.dry_mv` |
| `battery.full_mv` | mV | what the panel draws as a full battery | the type's default | as `moisture.dry_mv` |
| `battery.alert_below_percent` | % | alert when the battery falls below this | the type's default | no alert |
| `temperature.offset_centicelsius` | 0.01 °C, signed | what the panel adds to a reported temperature before showing it | the type's default | 0 |
| `temperature.alert_below_centicelsius` | 0.01 °C, signed | alert when the temperature falls below this: frost | the type's default | no alert |
| `temperature.alert_above_centicelsius` | 0.01 °C, signed | alert when the temperature rises above this: heat | the type's default | no alert |
| `forgotten` | `1` | **an event, not a value**: the panel has just dropped this device, or holds nothing about the device a request asked for. A receiver drops what it holds about it — as the wingman's `forget` does, and every value a profile gave it — and does not keep this key. Any other value is passed over. The device comes back if it is heard again, and the panel sends its profile afresh then | not used | nothing to do |
| `heard.rssi_dbm` | dBm, signed | **a heading's**: the panel's signal strength for the datagram the heading stands in front of — the figure its own history files for those frames | not used | the panel had none: off 433 |
| `heard.link` | text | **a heading's**: how the panel heard that datagram — `433` off its own receiver, `nr1` or `lr1` (the mode and the ESP-NOW channel) over ESP-NOW. Every heading has one | not used | not a heading |

**The two halves of a scale travel together** — `moisture.dry_mv` with
`moisture.wet_mv`, `battery.empty_mv` with `battery.full_mv`
(`msp::device::key::SCALES`). The writer puts both into one frame, side by
side, or neither; it will not write a half that is given without its partner
next to it. A receiver applies a scale only from a frame that carries both
halves and passes over a half that arrives alone, so a lost frame can never
leave it holding a new dry end beside an old wet one. Both halves empty clears
the scale. A pair is used only when it is usable — wet or empty above zero, and
below dry or full — the same bar `calibration::Bounds::usable` and a reading's
own bounds clear; one that is not leaves the receiver's scale as it was. For
moisture the lower number is the wet end, because a capacitive probe reads lower
the wetter it gets; the keys name the ends so nobody has to remember which.

**The mailbox's moisture pair is not millivolts.** The mailbox reports its lid
on a 1..101 scale of its own as its moisture reading, and sends those bounds
with every reading, so the `mailbox` type's pair — `calibration::built_in`, 1
and 101 — is in those units, whatever the key's `_mv` says, and is never used
for it while its readings carry their bounds. Every other scale here is in mV.

**A device's scales and offset are the ones the panel uses for it**, not its
raw settings, so that a receiver following [the order below](#which-value-a-receiver-uses)
draws what the panel draws. The pair sent is the one the panel puts *in place
of* a reading's own bounds (`record.rs`, `scale_of`):

- **a pair set by hand**, which outranks everything, even the bounds a large
  sensor sends with its readings;
- else, **for a device whose readings carry no bounds** — a small sensor's do
  not — the pair the panel learned for it, which starts as its type's and
  widens as readings land outside it. The panel learns nothing from a reading
  that brings its own bounds, and lets go of a pair it learned before the first
  one does (`scale_of`), so a learned pair is never sent for a device whose
  readings carry bounds;
- else **empty**, which clears: **a device whose readings carry their own
  bounds** (`msp::Reading::calibrated`) has no pair of its own on the panel.
  Those bounds are its scale, every reading brings them, and a copy sent
  beside them could only lag behind the reading that moved them. Sent empty
  rather than left out, so a hand-set pair taken away is cleared on the
  receiver even if the profile that first said so was lost, and the receiver
  falls back to the reading's bounds -- or, for a device with neither, to its
  type's pair.

The offset is the one the panel applies (`storage.rs`, `temperature_offset_for`):
the device's own, else its type's. The alert levels likewise: the device's own,
set with the panel's `alert` command, else its type's, else empty. The receiver
does not have to know those sources, and must not second-guess the choice: the
panel had a reference probe's word where the receiver has only the frame.

**Every device profile carries every value**, the empty ones too, so one frame
-- two, for a long name -- says all the panel uses for the device and nothing a
receiver held before can survive it by accident. **A learned pair moves with
the readings**, and the reading that widened it reaches the receiver before the
new pair can: that one reading is drawn against the old pair, clamped at 0 % or
100 %, until the profile that follows it. When the panel sends one is
[below](#when-the-panel-sends-a-profile).

**A type's frame carries the type's defaults**: the pairs, the offset and the
alert levels in the panel's `<machine>.json`, whose pairs start as
`calibration::built_in` and which a person may have set by hand -- `scale
<machine> ...` and `alert <machine> ...` on the panel's console.

#### Which value a receiver uses

**A device's own value over its type's.** For a scale, all the way down:

1. the device's pair, from a profile about it — set by hand, or learned for a
   device whose readings carry no bounds;
2. the bounds its reading carries, when it sends them — a large sensor does;
3. its type's pair, from a profile with machine id 0 naming its `machine`;
4. the receiver's own built-in pair for that type, `calibration::built_in`;
5. none: show millivolts and say so.

This is the panel's own order, `scale_of`, step for step: a hand-set pair, then
the reading's bounds, then the learned pair — which only a device with no
bounds of its own gets, since the panel learns nothing from a reading that
brings its own, so steps 1 and 2 never compete over one — then the type file
the learned pair starts from (step 3 is that file as sent), then the
built-in pair the file is seeded from. So a receiver draws what the panel
would, and one that has not been sent a profile yet draws what the panel does
for a device it has just met. For the offset and the alert levels: the
device's value, else its type's, else the last column of the table.

#### More than one frame

A payload is at most 128 bytes (`MAX_PAYLOAD`). A profile that does not fit
goes as **several frames of whole pairs**: the writer fills a payload, and starts
the next at a pair boundary when the next pair would not fit — or the next
scale, whose two halves count as one. Every frame then means something by
itself, so a receiver merges them as they arrive — no numbering and no
reassembly, and a lost frame costs only its own pairs. A type's frames each
begin with its `machine` pair, because that is the only way a frame with
machine id 0 says what it describes.

A single pair too long for an empty frame has its value cut to fit, on a UTF-8
character boundary, so the longest value a key can carry is `MAX_PAYLOAD` less
the key and its `=` — and in a type's frame less the `machine` pair and its
newline too, since that heads every frame. Only a name could come near that. A
cut that would leave nothing of a value leaves the pair out instead, since an
empty value is a clear; and a scale too long for an empty frame is left out
whole rather than cut, since a cut number is a different number.

#### When the panel sends a profile

From panel 0.38.0 (`src/mcp/src/sync.rs`), to its registered wingman only:

- **Everything to a newly registered wingman** -- every machine type the
  panel holds a file for, then every device it has recorded but the wingman
  itself: when a hello registers a wingman, or the registration moves to
  another address (`wingman <mac>`, or another wingman's hello). Also when a
  request asks for everything, and **once a day** of the panel's uptime.
- **Only the forgets when the registered wingman says hello again** after a
  restart -- `forgotten=1` for each of the last sixteen devices `forget` or
  `migrate` dropped that is still gone, kept in the panel's NVS and sent in
  one datagram. A forget is the one change a wingman that was off cannot learn
  by asking: it asks only about what it lacks, and it holds the dropped
  device. **Not everything**: the wingman keeps what it was told on its card
  and asks for what it lacks ([asking](#asking-the-request)), so its restarts
  -- every console attach is one -- cost the air nothing more. A value changed
  while it was off reaches it with the daily resync, or at once with its own
  `request all`. The forgets also head every full sync.
- **One device whenever a value it is drawn with changes**: `name`,
  `describe`, `adjust`, `scale reset`, `alert <id>`; its hello introducing it
  for the first time; its learned pair seeded or widened by a reading;
  `migrate` (the new id's profile, and `forgotten=1` for the old); `forget`
  (`forgotten=1`). **A change to a machine type** -- `scale <machine> ...`,
  `alert <machine> ...` -- sends the type and then every device of it, because
  a device's values fall back on its type's.
- **Paced past a small sensor's message: one datagram a second.** One
  subject's frames -- at most 250 bytes -- sent only on a pass of the panel's
  records thread that found nothing to receive, and no sooner than a second
  after the last. Nothing waits for it; the thread checks the time and goes
  back to listening. **An empty inbox is not a quiet band**: a 433 copy being
  captured reaches no inbox until it ends, so a profile datagram can land on
  one. A mailbox's message is two copies of 87 ms, 50 to 250 ms apart --
  424 ms at most -- so a datagram a second can meet one copy of a message,
  never both. At the relay's 50 ms gap first used here, every copy sent during
  a sync would have met one. **A small sensor now sends each message once**,
  so a datagram that lands on one of its frames meets the only copy there is,
  and pacing cannot protect it. **Whether one 2 ms datagram costs a copy at all
  is not measured**: the forwarding test on the gate scores forwards, and the
  gate sends no profiles. A device's profile, every key carried, is about 290
  bytes of text in three frames and two datagrams, so twenty devices and five
  types are some 45 datagrams: most of a minute.
- **Never** when no wingman is registered, under `wingman off`, or on the C3
  build, which forwards nothing.
- **Nothing is retried.** An acknowledgement is the wingman's radio, not its
  reader, so a profile it missed -- switched off, a full inbox -- is made good
  by the next change to that device, the daily resync, or its own request;
  a forget it missed, by its next hello or the next full sync.

#### A heading on every forward

As I put it on 2026-10-01: "wingman has no external antenna, so MCP should know rssi
better ... at least for comparison". So **the panel puts one kind 9 frame in
front of every datagram it forwards** -- a heading, `msp::device::heading` --
saying how it heard that datagram itself:

```
heard.rssi_dbm=-75
heard.link=nr1
```

- **Its machine id is the datagram's sender**: for ESP-NOW the radio that sent
  it, as a machine id (the last four bytes of its MAC -- a node's own id, or a
  relay's); for a frame off the panel's own 433 receiver, that frame's id. So
  the heading is a profile in the ordinary sense: what the panel knows about
  that device, which is how it heard it.
- **It applies to every frame after it in the same datagram**, up to another
  heading. A frame whose machine id is not the heading's was carried by the
  heading's sender -- a relay's bundle -- and the panel heard *the relay*: its
  signal, its link. The wingman shows that as `panel -75 dBm nr1 via relay
  by the shed`, the relay named as the panel names it.
- **The signal strength is the figure the panel's own history files** for those
  frames (`rssi`, `storage.rs`), and the wingman files it in the same column of
  its archive, so the two histories agree row for row. With no `heard.rssi_dbm`
  -- off 433 -- the column is 0, which is what the panel writes for 433 too.
- **Not a value.** Nothing of a heading is kept as the device's -- not in the
  wingman's profiles, not through a duplicate window -- beyond showing the
  latest one with the device.
- **The gate does the same**: a gate forwarding to a wingman puts
  `heard.link=433` in front of each 433 frame, so the forwarding test on the
  gate scores the bytes the panel sends ([the wingman's
  page](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/wingman/README.md#forwarding-is-a-radio-change-on-the-panel)). Its
  headings are not the panel's, and the wingman ignores them -- the bytes are
  the point.

**In the same datagram, because that is the cheapest place.** At ESP-NOW's 1
Mbit/s every byte is 8 µs of air, and a datagram also costs its preamble and
headers -- about 536 µs whatever it holds -- and the receiver's 802.11
acknowledgement, about 304 µs more. Prepended, a heading costs only its own
bytes; sent after the datagram as a datagram of its own it would cost those
again on top, and a lost one would leave frames with nobody's figure.

| forwarded | heading payload | heading frame | more air per forward |
|---|---|---|---|
| a 433 frame | `heard.link=433`, 14 bytes | **24 bytes** | 192 µs |
| an ESP-NOW datagram | 33 bytes at a two-digit dBm on channel 1, 35 at most | **43 bytes**, 45 at most | 344 -- 360 µs |
| a separate datagram instead | the same | the same, plus ~67 bytes of 802.11 and an acknowledgement | about 1.2 ms |

Against a forward of one 16-byte small-sensor frame, about 0.98 ms on the air
with its acknowledgement, a 433 heading adds a fifth. **It is still a radio
change on the panel**, and forwarding on against forwarding off is still the
test it has to pass before it is left on.

**A datagram too long to take its heading goes bare**, and is counted on the
`fwd:` line. ESP-NOW v2 -- ESP-IDF 5.4 and later, which the C5 panel and the
wingman both run -- carries 1470 bytes; v1, on everything at 5.3, carries 250.
A forward to the wingman is at most a v1 sender's 250-byte datagram plus a
heading, so on the C5 nothing goes bare; a gate on 5.3 forwards single 433
frames of at most 138 bytes, which fit with theirs. A bare forward is filed by
the wingman with 0, the panel's figure being unknown. A v1 receiver -- a gate's
spy -- sees a datagram over 250 bytes cut short or not at all, which costs
nothing: no forward is meant for it.

#### Asking: the request

As I put it on 2026-10-01: "follow the same: message info and in params device IDs and
other stuff to be filled". The wingman asks the panel with **the same kind**:
the keys it wants present, **their values empty** -- or no keys at all, which
asks for every key. `msp::device::request` reads one, `request_payload` writes
one.

| machine id | pairs | asks for |
|---|---|---|
| the device's | none, or keys with empty values | that device's profile, those keys or all |
| 0 | `machine=<type>`, and keys with empty values | that type's profile |
| 0 | none | everything the panel holds -- what a newly registered wingman is sent |

- **The panel answers with the same kind, values filled**: the keys asked --
  a scale's half asked brings both, since half a scale is never applied -- or
  every key; for a type, its file's defaults; for everything, every type and
  every device. Answers are profiles, paced as every profile is.
- **A device the panel holds nothing about is answered `forgotten=1`**: the
  panel's word for "drop it", which is what the wingman should hold of a device
  the panel does not know. It comes back on its next hello, as a forgotten one
  does. **A device the panel has heard but that has not said hello** is
  answered nothing: its record has no machine type yet, and `forgotten=1`
  would drop the readings the wingman holds of a live device. The hello that
  introduces it sends its profile by itself.
- **The panel takes a request only from its registered wingman**, before
  anything else looks at the frame; kind 9 from any other sender is counted on
  the `sync:` line of `health` and ignored, and no request is ever filed as a
  device's frame.
- A request is a frame like any other to the panel's radio, so it is answered
  with a kind 5 as well, as everything is.

**When the wingman asks**: once the panel has answered its hello and whatever
it sends then has stopped coming, for each device it knows that has no profile
and each machine type it has none for -- or for everything, if it holds no
profile at all; for a device it hears that has no profile a few
seconds later; and when the console's `request` asks. Each device and each type
is asked about once a boot. See [the wingman's page](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/wingman/README.md).

#### Why text

- **It reads as what it says.** `name=tall fern` needs no decoder in any log: the
  gate's spy, the panel's raw view and the wingman's console all print it as
  sent.
- **It grows by keys, not by layout.** A new fact is a new key, and a receiver
  older than it passes over it. There is no field to reserve and no version to
  bump — and reserved space is precisely what this protocol cannot afford (see
  [type 0](#type-0--hello)).
- **The cost is bytes, and here bytes are free.** It travels on ESP-NOW, where
  bringing the radio up costs far more than the frame, from the one mains-fed
  device, rarely. It never goes on 433, where length is a sensor's battery.
- **Not JSON**, which was the other candidate: an object cannot be split across
  frames without re-wrapping each piece, it needs quoting and escaping, and its
  parser is weight a `no_std` crate would carry for nothing. A line cut at its
  first `=` needs none of that.

It is the choice [type 6](#type-6--what-is-wrong) made for faults, for the same
reasons.

#### Why a new type

- **The envelope means something new.** In every other type the machine id is
  the sender; here it is the device described. Carrying that in an existing type
  would reinterpret its machine id in place — the one edit the frozen header
  cannot survive.
- **Anything that does not know it skips it**, by `size`: a panel, a relay, an
  older wingman. And `msp::believable` refuses it, so nothing that files frames
  under their machine id can file this one.
- **One type for devices and machine types**, because machine id 0 is no device
  and so marks a type at no cost: the same pairs, the same reader, the same
  check.

## Transport profiles

### ESP-NOW (LS → MCP)

```
[ logical message ]
```

No preamble, no sync: ESP-NOW supplies framing, addressing and its own FCS.

- **Unicast, not broadcast.** Unicast is acknowledged at the MAC layer, so
  `esp_now_send`'s completion callback reports whether the panel actually heard
  it. That is a delivery receipt for free, and broadcast throws it away.
- **The peer channel must match the STA channel.** If the panel associates to an
  access point that later channel-hops, every sensor goes silent with no error at
  either end. Either pin the router's channel or have the panel advertise its
  current one.
- Transmission happens **after** the display update, so the radio never competes
  with a refresh for the wake budget.

### OOK 433 MHz (SS → MCP)

```
[ N x 0x55 ] [ 0x2D 0xD4 ] [ logical message ]
```

- **Preamble: N × `0x55`, N between 1 and 16, default 16.** The value is fixed at
  `0x55` because a slicer needs maximum transition density and DC balance to
  settle its AGC; a counting sequence would be worse than nothing. Only the length
  is a parameter.
- **Sync word `0x2D 0xD4`.** The preamble settles the receiver; it does not
  establish a byte boundary, and `0x55` is also roughly what noise looks like
  after a slicer. The sync word is where the frame actually begins.
- **Plain NRZ, not Manchester.** A `1` keys the carrier on for one bit period and
  a `0` keys it off, most significant bit first, nothing between bytes. This
  paragraph specified Manchester before anything was built, on the reasoning that
  an OOK slicer needs DC balance; **the measurement did not support it.** The
  preamble is what settles the slicer, and once settled it tracked plain NRZ
  well enough that Manchester would have bought decode margin the link did not
  need at twice the airtime. `src/gate/src/decode.rs` and the panel's
  `ook433.rs` are both NRZ, and the small sensor matches them.
- **Each message sent more than once**, because the link is one way and nothing
  can ask again. `seq` lets the receiver discard the repeats. The system's
  count is `msp::COPIES`, two. **The small sensor sends one**, its own constant
  in `src/ss/src/main.rs`: the relays lift per-frame delivery far above what the
  copies were sized against, its cells emptied in months, and a lost reading is
  replaced by the next move or by the hello after a quiet day. Raise it for a
  node the survey shows is marginal.
- **2400 bit/s, settled.** The number has been round the houses; here is where
  the evidence left it, and why it is no longer provisional.

  Indoors, 4800 is the peak: the sweep in [the panel's
  notes](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/control_panel/README.md) put frame delivery across a room at **68 %
  intact at 4800, against 26 % at 1200 and 46 % at 6000**. The reasoning holds
  for that setting — indoors a frame dies to a burst of interference, and a slow
  frame is on the air longer, so it is a bigger target.

  Outdoors at the range limit the enemy is not interference but the **noise
  floor**, and there the arithmetic reverses: halving the rate halves the
  receiver's bandwidth, which is about **3 dB** of sensitivity. Measured by
  carrying a gate around a house: at 4800 the link reached **20 m at best**,
  while at 2400 it covered the whole plot except a few deep shadows, fading
  through a band of corrupt-but-arriving frames between 20 and 40 m instead of
  stopping dead.

  **Both are right; they measured different limits** — and outdoors the
  difference is not marginal. Two spots, same antennas, same panel, the rate the
  only thing changed between the pairs:

  | 100 single hellos, delivered to the panel | 4800 | 2400 |
  |---|---|---|
  | indoors, 10 m | 66 | **92** |
  | indoors, 10 m, second receiver on a dipole | 41 | **76** |
  | **outdoors, 13 m to the door plus 4 m inside** | **1** | **88** |

  The outdoor pair is the one that matters, and it very nearly went unmeasured.
  At 4800 that spot was written off as hopeless — four runs, static and walking,
  one wall and several, all of them 0 or 1 of 100, and fitting a dipole to the
  receiver, worth 4× indoors, did not move it off zero. The conclusion drawn was
  that the geometry was the whole problem and no rate could help.

  **That conclusion was wrong, and it was wrong in an instructive way.** The
  geometry really is a ~47 dB penalty, and 2400 really is only worth about 3 dB —
  both of those hold. What they do not tell you is *where on the curve you are
  standing*. Delivery against SNR for OOK with a CRC is not a slope, it is a
  step: every frame dies just below it and almost none die just above. 4800 put
  that spot a couple of dB under the step and 2400 put it over, so 3 dB bought
  1 → 88 rather than the 1 → 4 a linear intuition suggests.

  The lesson is about the measurement, not the radio. **Zero out of a hundred is
  not a measurement of distance, it is a measurement of being below the step**,
  and it says nothing about how far below. Four confident runs at 4800 produced a
  wrong architectural conclusion because they all read zero and zero looks the
  same from one dB down as from twenty.

  **So the 3 dB is not performance, it is margin, and it is not being spent.**
  This section previously read "2400 until the relays exist, then back to
  4800", on the grounds that a receiver 3 m up a tree is worth ~30 dB and would
  make halving the airtime the better trade. That trade is now declined, and the
  step is the reason.

### The capture window

A receiver does not listen continuously: it asks the RMT for a burst and the
hardware ends that burst at the first gap longer than `signal_range_max`. Two
constants follow from that, and both are in `msp::ook` so the gate and the panel
cannot hold different ones — which they did, for months.

**The window has to scale with the bit rate.** A run of identical bits is one
unbroken pulse, so a fixed window truncates frames at slow rates and not at fast
ones. Sixty bit periods is the rule; it was a fixed 12 ms until 2026-08-19, which
is sixty periods of 200 µs and so was right for 4800 by coincidence. Moving to
2400 exposed it and the gate scored **0 of 100** until it was fixed, with the
panel beside it scoring 99. It read exactly like a dead antenna.

**And the window has a ceiling the hardware imposes.** A symbol's duration field
is 15 bits at 1 µs resolution, so nothing above ~32 ms can be requested at all —
`rmt_receive` refuses the call rather than clamping it. Combined with the longest
run a frame can contain, that sets a floor on bit rate:

| longest run in a frame | slowest usable rate | |
|---|---|---|
| 42 bits | ~1313 bit/s | NUL-padded hello, until 2026-08-19 |
| **29 bits** | **~906 bit/s** | length-prefixed hello — the run is now in the header |

Below the floor a frame is cut mid-payload and arrives as a CRC failure, which is
**indistinguishable from being out of range**. Both consoles say so when a rate
is set under it. The rate is still allowed: a gate is an instrument and is
entitled to measure a rate that does not work.

Getting below 29 bits means the header, where `seq` and `type` are both zero on a
first hello. The header cannot be shortened without moving the CRC's span, so the
way through is to stop emitting long runs at all — whitening the frame against a
fixed pattern before it goes out. That is a change both ends make together, and
it is not made yet; see [Open items](#open-items).

  A link that delivers 88 % because it sits 3 dB above a cliff delivers 1 % on
  the day something takes 3 dB back, and this installation is outdoors in a
  garden for years:

  - **Wet foliage.** Rain itself is nothing at 433 MHz — the wavelength is 69 cm
    and raindrops are invisible to it — but a **wet canopy is not**, and it is
    the thing the relay is going to be mounted in. Vegetation loss at UHF runs
    a few tenths of a dB per metre of foliage and wet leaves are markedly worse
    than dry, so a path commissioned through bare branches in February is a
    different path in a rainy July.
  - **Wet ground.** In the two-ray regime the reflected ray is not a correction,
    it is half the answer, and soil conductivity changes with saturation. This is
    a soil-moisture system: the ground being wet is the normal operating
    condition, not the exception.
  - **A falling cell.** Transmit power drops as the sensor's cell ages. The link
    must still close on the last day of the battery, not the first.
  - **Temperature.** These are SAW-stabilised modules; transmitter and receiver
    drift apart over an outdoor year, and off-centre costs sensitivity.

  None of these is individually alarming. All of them are the same 3 dB.

  What it costs to keep: a report goes from 0.0014 mAh to 0.0024, so worst-case
  transmit over three years moves by a couple of hundred mAh of a 1000 mAh cell —
  real, but it is the *second* largest saving in the transmit path. The largest
  is sleeping through the inter-copy gaps instead of spinning at 4 mA, which is
  worth about 40 % and costs no delivery at all. **Take that one first; it is not
  paid for in margin.**

  The relays still get built — see [the relay design](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/relay/README.md).
  They are what turns a link that happens to sit above the step into one with
  30 dB of headroom. But they buy coverage now, not a rate increase later.

  Worth recording how nearly this was decided wrongly: the survey's own score
  said 2400 was *worse* (15 % of pings passed against 17 %). That score counts
  **round trips**, and the return leg — a gate at ground level on a powerbank,
  transmitting back into a house — is the weak half. What the operator watched
  instead was the carried unit's LED, which is the **one-way** link. One-way is
  also what the small sensor actually needs: it transmits and never listens. An
  instrument that measures the wrong direction confidently is worse than none.
- **A four-byte preamble** of `0x55`, then the sync word. It was eight; the
  receiver hunts for sync rather than counting preamble, so the length is a
  transmitter-only choice and shortening it costs no compatibility. Four is an
  eighth off the airtime of a typical frame, against a shorter window for the
  receiver's AGC to settle — a trade worth measuring rather than assuming.
- **A four-bit postamble**, `1010`, after the frame. NRZ's last bit has no
  closing edge, so a frame ending in zeros simply stops keying and the receiver
  cannot distinguish that final low from the idle after it. Measured on the
  gate: a 15-byte frame arrived as 14, losing exactly the CRC that would have
  proved it intact.

**Airtime, which is what the SS's energy budget actually turns on:**

```
4 preamble + 2 sync + 8 header + 6 payload + 2 crc   = 22 bytes
22 x 8 + 4 postamble                                 = 180 bits
180 / 2400                                           =  75 ms per transmission
x1 copy, so no gap                                   =  75 ms per message
x3 messages in a report (moisture, temperature, cell) = 225 ms
```

At roughly 15 mA while keying, a report costs about **0.0009 mAh** — 225 ms of
keying and nothing else. It sent two copies until 2026-10, with a 50-250 ms gap
the core spun through at 4 mA between them: 300 ms a message and 0.0024 mAh a
report, the gaps dominating. A sender that still repeats -- the mailbox -- still pays them.

**For a sender that repeats, sleeping through the gaps rather than spinning at
4 mA would cut a report by about 40 %** — more than any remaining choice of bit rate, and it costs no
delivery at all. It is the largest untaken saving in the transmit path.

**That is the price of the range, and it is the right trade.** A third more
energy per report against roughly double the usable distance — and a sensor the
panel cannot hear costs 100 % of its energy for nothing.

**The radio is still not what drains this sensor** at any plausible reporting
rate, but it is no longer negligible at the worst one: 144 reports a day is
0.58 mAh, which over three years is 630 mAh of a 1000 mAh cell. What decides
that is the reporting rule rather than the protocol — see
[the small sensor](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/small_sensor/README.md#speak-only-when-there-is-news).

## Confirmed on hardware

The ESP-NOW half of this specification runs. An ESP32-C3 sensor encodes a frame
with the `msp` crate, sends it unicast, and a second ESP32-C3 decodes it back to
the same machine id, sequence, type and payload, with the CRC checked. The
`UNCALIBRATED` path was exercised too: an uncalibrated node sends zero bounds and
the panel reports millivolts rather than inventing a percentage.

The 433 MHz half runs too, in plain NRZ rather than the Manchester this page
once specified (see [the OOK profile](#ook-433-mhz-ss--mcp) above). Small sensors frame
readings with this crate and transmit them; the panel, the relay and the gates
decode them with the CRC checked, and the relay forwards them over ESP-NOW
verbatim. Measured on 2026-09-22: one small sensor's cold-boot reports and its
scheduled wakes were decoded by the panel directly and by a gate, and the same
frames arrived again through a relay about forty seconds later.

## Open items

- **Range at 1200 bit/s** — untested, and only usable at all since the hello
  stopped being NUL-padded; it sat below [the capture
  window](#the-capture-window)'s floor before that. The receiver matters more
  than the transmitter here: a superheterodyne module rather than a
  super-regenerative one is worth the extra cost, and is the difference between
  "under 50 m through walls" being comfortable and being marginal.
- **Whether the SS needs `seq`-based retransmission at all**, or whether three
  blind repeats are enough. Depends entirely on the measured loss rate.
- **How many bytes are wrong in a frame that arrives corrupt.** This is the one
  measurement that decides whether forward error correction is worth having, and
  nothing in the system records it today: a CRC failure is counted, not
  characterised. A gate-to-gate ping run in the 20–40 m band, diffing each
  arrival against the frame that was sent, turns the argument into a histogram.

  Two or three wrong bytes per frame and a short Reed–Solomon code rescues nearly
  all of them; half the frame wrong and only the relay helps. **Reed–Solomon
  is the only FEC family worth considering here** — it is symbol-oriented, so a
  burst that corrupts twenty consecutive bits damages three bytes rather than
  producing twenty errors, and it is hard-decision by construction. LDPC and
  Turbo want long blocks and soft-decision input; an MSP frame is 240 bits and an
  OOK slicer produces neither confidence nor amplitude, so both would give up
  most of their advantage before the decoder started.
- **Whitening, and it is cheaper than FEC.** XORing the frame against a repeating
  `0x55` before transmission would break the header's 29-bit zero run outright,
  costing nothing in airtime and needing no coding theory. The catch is that a
  fixed mask only *moves* the problem: a payload that is naturally `0x55` becomes
  a run of zeros, and a fault string of spaces (`0x20`) becomes `0x75`, which is
  fine, but the general case is not covered by a constant.

  A short LFSR — the standard "data whitening" in every OOK/FSK transceiver — is
  the same cost per byte and has no pathological input. Either way it is a change
  both ends make in the same reflash, and it should be settled together with the
  FEC question above rather than before it.

Hardware questions belong to the nodes, not to the wire format: see
[the small sensor](https://github.com/lmoiseichuk/rusty_soil_moisture/blob/main/doc/small_sensor/README.md) for the CH32V003's pins, power gating and
option bytes.

## The 433 MHz link, as measured

**Run at 4800 bit/s.** Not a guess and not the middle of a range — a measured
peak, with 100 messages at each rate, sent one per second from a WL102-341 and
scored on the host from what an RX470-4 across the room actually reported.

| bit/s | ms per frame | perfect | corrupt | missing |
|---|---|---|---|---|
| 1200 | 173 | 26 | 63 | 11 |
| 2400 | 87 | 49 | 39 | 12 |
| **4800** | **43** | **67, 70** | **16, 15** | **17, 15** |
| 6000 | 35 | 46 | 14 | 40 |
| 6500 | 32 | 43 | 12 | 45 |
| 7200 | 29 | 22 | 9 | 69 |
| 9600 and above | — | 0 | 0 | 100 |

4800 was measured twice on separate runs, hence two figures; they agree.

**Slower is not safer, which is the opposite of the usual intuition.** A frame at
1200 spends 173 ms on the air against 43 ms at 4800 — four times the exposure to
any burst of interference — and the corruption column shows exactly that: 63 %
damaged at 1200, 15 % at 4800. The conventional advice to drop the rate for
reliability is wrong here, and following it would have cost more than half the
deliveries.

**Above 4800 the failure changes character.** Corruption keeps falling, because
frames keep getting shorter, but *missing* climbs from 15 % to 69 %: the
receiver's slicer stops locking at all. By 9600 nothing arrives — not damaged
bytes, nothing. The cutoff is not a slope.

**The cause is a fixed time constant, not a bandwidth.** Captures show a
consistent bias of ~95 µs — carrier-on periods short, off periods long, by the
same amount at every run length. That is the slicer and AGC settling, and it
does not shrink when you transmit faster. A bit therefore has to be comfortably
longer than 95 µs, and the cliff observed at 142–153 µs/bit is about 1.5× it.
The two numbers agreeing is why the ceiling is worth trusting.

**Missing sits near 15 % even at the best rate**, and that is the honest state of
this link: it reaches, but it is lossy, and nothing here can ask for a
retransmission. Sending each message two or three times is the fix — corruption
and lock failures both vary per transmission, so copies compound. Three at 4800
cost 130 ms of air, still less than a single frame at 1200.

Two further things are worth doing before more tuning: align the antennas — a
45° polarisation mismatch throws away ~3 dB on a link whose limit is signal
quality — and remember that air time is not where a sensor's energy goes. A
whole report is ~0.5 s at 4800 against hundreds of milliseconds just to wake and
settle a probe.

### How to reproduce

The panel dumps every capture as hex, decoded or not, so the judging happens on
the host and a damaged frame can be told apart from an absent one:

```
tools/say.py /dev/ttyACMn raw433 on     # panel: report what it heard
tools/say.py /dev/ttyACMn rate433 4800  # panel: expect this rate
```

Then transmit with the gate's `send msp:...` and score the logs. Both ports must
be tailed *continuously* and correlated by sequence number: an earlier harness
read in timed windows and reported the gate missing its own transmission from
three centimetres, which is a property of the reader, not the radio.

Raw mode also suppresses screen refreshes, so a measurement run does not drive
the panel — a 3.9 s refresh both wears the glass and disturbs what is being
measured.
