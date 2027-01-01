//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Getting a device's durable state off it, and back on.
//!
//! **The panel had this and nothing else did, for a historical reason rather
//! than a principled one.** The panel is the device with a filesystem, so it is
//! where the need was noticed first — but the argument written down there,
//! *"a device store that exists in exactly one place is one bad flash from
//! gone"*, is not weaker anywhere else. It is stronger on a relay 3 m up a
//! tree.
//!
//! ## The line protocol
//!
//! ```text
//! backup                      every file
//! backup A1B2C3D4.csv         just this one
//!
//! backup: begin
//! A1B2C3D4.csv,0,128,301:dGltZXN0YW1wO3NlcTt0eXBlO3Jzc2k7cGF5bG9hZAo...
//! A1B2C3D4.csv,128,256,301:MTc4NTU0MjQwMDsxOzI7LTQyOzQyCg...
//! A1B2C3D4.csv,256,301,301:MTc4NTU0NjAwMDsyOzI7LTQzOzQzCg...
//! backup: end 1 files
//! ```
//!
//! Each line is `name,from,to,total:base64`, where `from` is inclusive and `to`
//! exclusive — so `to - from` is exactly the number of bytes the base64 decodes
//! to, and `total` is the length of the whole file. A restore takes the same
//! lines back, in any quantity, and answers each one.
//!
//! ## Why every line says where it goes, and gets an answer
//!
//! **The previous format could not tell a complete file from a short one.** It
//! was `name: base64` per source line, decode-and-append, blank line to commit —
//! and on 2026-08-19 a 14,063-byte file restored to the panel as 9,713 bytes and
//! reported success. The panel's main loop blocks for 200 ms on a 433 capture and
//! 3.9 s on a screen refresh; anything arriving meanwhile has to fit the console
//! buffer, and roughly a third of the lines did not. Nothing on either side could
//! notice, because a stream of appends has no idea what it is missing.
//!
//! Three things close that, and they are all in the line above:
//!
//! * **Offsets.** A chunk must start exactly where the last one ended. A gap is
//!   refused rather than absorbed, and the refusal names the offset the sender
//!   should resume from.
//! * **A CRC in the answer.** Every accepted chunk is acknowledged with
//!   `ack <to> <crc>` over the bytes actually written. The sender compares
//!   against its own and resends when they differ, so corruption is caught at the
//!   chunk rather than at the file.
//! * **The total.** [`Restore`] refuses to commit until it holds every byte. Not
//!   because the sender is untrusted — with per-chunk answers a well-behaved
//!   sender cannot truncate — but because that guarantee should not depend on the
//!   sender being well behaved. A sender that dies mid-file leaves the staging
//!   copy unwritten and the stored one untouched.
//!
//! The answer is also the flow control. A sender that waits for `ack` before
//! sending the next line cannot overrun a buffer, whatever the device is doing.
//!
//! ```text
//! restore
//! restore: send `name,from,to,total:base64` -- /exit when done
//! A1B2C3D4.csv,0,128,301:dGltZXN0YW1w...
//! ack 128 4f2a
//! A1B2C3D4.csv,128,256,301:MTc4NTU0MjQ...
//! ack 256 91b7
//! A1B2C3D4.csv,256,301,301:MTc4NTU0NjA...
//! ack 301 e004
//! restore: A1B2C3D4.csv written, 301 bytes
//! /exit
//! restore: done
//! ```
//!
//! ## Nothing is controlled by a blank line
//!
//! **A file commits itself.** The device knows the total, so the chunk that
//! reaches it is the last one and the file is written there and then. There is
//! no "end of file" message to lose, and no state in which a complete file is
//! sitting unwritten waiting to be told.
//!
//! Leaving the mode is `/exit`, and abandoning a part-sent file is `/cancel`.
//! Both are words rather than blank lines, because blank lines are the most
//! fragile thing on a serial link: they are what a terminal sends when somebody
//! presses return, what a CRLF pair used to produce on its own, and what is left
//! when a line is lost. The previous format ended a file with one, and a stray
//! one at the wrong moment wrote a partial file. A blank line now means nothing
//! at all.
//!
//! ## Base64, for text that is mostly already text
//!
//! Nine files in ten would survive a console unaltered. The tenth is a fault
//! string containing a newline, or a name pasted with a stray carriage return,
//! which would silently split one file into two. Encoding removes the question.

use crate::base64;

/// A device's durable state, as named blobs.
///
/// **Append semantics rather than "hand me the whole thing"**, because the panel
/// streams to a staging file on purpose and holding a 100 KB blob in memory
/// would take it down at exactly the moment it is trying to restore one. A
/// device whose state is small — the gate's settings are a few dozen bytes —
/// implements the same trait over a `Vec<u8>` and loses nothing.
pub trait Store {
    /// Everything this device would back up, as names a restore can send back.
    fn names(&self) -> Vec<String>;

    /// When a file was last written, as seconds since the Unix epoch.
    ///
    /// **`None` where the device cannot say**, which is not the same as "never
    /// written" — a filesystem without stored mtimes, or a device whose clock
    /// has never been set, both have nothing honest to report. The default is
    /// `None` so a store that does not keep times need not pretend.
    ///
    /// This is only meaningful because every device now sets the C library's
    /// clock when it learns the time — see `machine::set_system_time`. Before
    /// that, every file on every device was stamped in 1970.
    fn written(&self, _name: &str) -> Option<u32> {
        None
    }

    /// The bytes of one blob, or `None` if it cannot be read.
    ///
    /// **Only for blobs a device can afford to hold entire.** [`Store::emit`] is
    /// what a backup uses; this exists for small state and for the default
    /// implementations below.
    fn read(&self, name: &str) -> Option<Vec<u8>>;

    /// Hand the blob over one source line at a time.
    ///
    /// **A backup must not need the file in memory, and this is not
    /// theoretical.** The panel runs at ~29 KB of heap low-water; on 2026-08-19
    /// one device's history had already outgrown that, and `backup` reported
    /// `UNREADABLE -- out of memory` for it while the file sat there perfectly
    /// intact. A backup that silently omits the largest file is worse than no
    /// backup, because the omission is exactly where the value was.
    ///
    /// The default reads the whole thing, which is right for a store whose blobs
    /// are a few dozen bytes. A device with a filesystem must override it.
    ///
    /// **Line-aligned where it can be, and capped at [`CHUNK`] where it
    /// cannot.** One source line per backup line keeps a saved backup something
    /// a person can open and edit -- a CSV row is legible as its own base64
    /// blob, and a bad row can be fixed on a workstation and pushed back. Fixed
    /// blocks would be simpler and would throw that away.
    ///
    /// The cap is not optional: a base64 line longer than [`crate::MAX_LINE`] is
    /// dropped by the reader at the far end, and a fault string can make a row
    /// 180 bytes. Restoring works by offset either way, so a long row split
    /// across two lines costs nothing.
    fn emit(&self, name: &str, piece: &mut dyn FnMut(&[u8])) -> bool {
        let Some(bytes) = self.read(name) else {
            return false;
        };
        for line in split_keeping_newlines(&bytes) {
            for slice in line.chunks(CHUNK) {
                piece(slice);
            }
        }
        true
    }

    /// How large one blob is, without reading it.
    ///
    /// The default reads it, which is correct and wasteful; a device with a
    /// filesystem should ask the filesystem instead. Listing a store should not
    /// pull a hundred kilobytes through the heap.
    fn size(&self, name: &str) -> Option<usize> {
        self.read(name).map(|bytes| bytes.len())
    }

    /// Open a staging area for `name`. Any previous one is abandoned.
    ///
    /// **Staging rather than writing in place**, so an interrupted restore
    /// leaves the existing copy untouched. A half-written file that has replaced
    /// a good one is worse than no restore at all.
    fn begin(&mut self, name: &str) -> bool;

    /// Add bytes to the staging area opened by [`Store::begin`].
    fn append(&mut self, bytes: &[u8]) -> bool;

    /// Put the staged blob in place, returning its size.
    fn commit(&mut self) -> Option<usize>;

    /// Throw the staging area away and leave the stored copy alone.
    fn abandon(&mut self);

    /// How full the device's store is, as `(used, total)` bytes, if it can say.
    fn usage(&self) -> Option<(usize, usize)> {
        None
    }
}

/// Bytes of source per line. Base64 expands by 4/3, so a chunk plus its header
/// stays well inside [`crate::MAX_LINE`].
pub const CHUNK: usize = 128;

/// Write the named blobs, or all of them, as the line protocol above.
///
/// **Fixed-size chunks rather than source lines.** The old format split on
/// newlines, which tied the wire to the fact that these files happen to be text;
/// an offset does not care, and it makes every line the same length.
pub fn backup(store: &dyn Store, wanted: &[&str]) {
    crate::say!("backup: begin");
    let mut count = 0;
    let mut missing = 0;
    let names = store.names();

    for name in &names {
        if !wanted.is_empty() && !wanted.contains(&name.as_str()) {
            continue;
        }
        let Some(total) = store.size(name) else {
            crate::say!("backup: {name} UNREADABLE");
            continue;
        };
        if total == 0 {
            // An empty file still has to arrive, and one line with an empty
            // payload is how a restore is told to create it.
            crate::say!("{name},0,0,0:");
            count += 1;
            continue;
        }

        let mut at = 0usize;
        let complete = store.emit(name, &mut |piece| {
            let to = at + piece.len();
            crate::say!("{name},{at},{to},{total}:{}", base64::encode(piece));
            at = to;
        });
        if !complete {
            // Named, not skipped silently: a blob that cannot be read is
            // exactly what a backup needs to shout about.
            crate::say!("backup: {name} UNREADABLE after {at} of {total} bytes");
            continue;
        }
        if at != total {
            crate::say!("backup: {name} INCOMPLETE -- {at} of {total} bytes");
            continue;
        }
        count += 1;
    }

    // **A name that was asked for and does not exist is an error.** Silently
    // backing up nothing is how somebody ends up with an empty directory and a
    // clean exit code.
    for name in wanted {
        if !names.iter().any(|held| held == name) {
            crate::say!("backup: {name} NOT HELD");
            missing += 1;
        }
    }
    match missing {
        0 => crate::say!("backup: end {count} files"),
        _ => crate::say!("backup: end {count} files, {missing} not held"),
    }
}

/// Split on newlines, keeping each terminator with the line it ends.
fn split_keeping_newlines(bytes: &[u8]) -> Vec<&[u8]> {
    let mut pieces = Vec::new();
    let mut start = 0;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            pieces.push(&bytes[start..=at]);
            start = at + 1;
        }
    }
    if start < bytes.len() {
        pieces.push(&bytes[start..]);
    }
    pieces
}

/// Where a restore has got to.
///
/// **Armed is not the same as having a blob open.** Between files — after a
/// blank line and before the next chunk — the mode is still on with nothing
/// open, and that gap is exactly where a second blank line means "finished".
pub struct Restore {
    armed: bool,
    open: Option<Open>,
}

struct Open {
    name: String,
    /// Bytes accepted so far, and therefore the offset the next chunk must
    /// start at.
    written: usize,
    /// What the sender says the whole file is. Nothing commits below it.
    total: usize,
}

/// One parsed `name,from,to,total:base64` line.
struct Chunk<'a> {
    name: &'a str,
    from: usize,
    to: usize,
    total: usize,
    payload: &'a str,
}

fn parse_chunk(line: &str) -> Option<Chunk<'_>> {
    let (header, payload) = line.split_once(':')?;
    let mut fields = header.split(',');
    let name = fields.next()?.trim();
    let from = fields.next()?.trim().parse().ok()?;
    let to = fields.next()?.trim().parse().ok()?;
    let total = fields.next()?.trim().parse().ok()?;
    if fields.next().is_some() || name.is_empty() {
        return None;
    }
    Some(Chunk { name, from, to, total, payload: payload.trim() })
}

impl Restore {
    pub const fn new() -> Self {
        Restore { armed: false, open: None }
    }

    /// Whether every incoming line should be treated as data rather than as a
    /// command.
    ///
    /// **The caller must check this before dispatching anything.** A base64
    /// chunk can begin with a command word, and executing one mid-restore would
    /// be both a corrupt file and whatever the command did.
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Enter restore mode.
    pub fn arm(&mut self) {
        self.armed = true;
        self.open = None;
        crate::say!("restore: send `name,from,to,total:base64` -- /exit when done");
        crate::say!("         each chunk is answered `ack <to> <crc>` or `nak <from> <why>`");
        crate::say!("         a file writes itself once its stated total arrives");
        crate::say!("         /cancel abandons the file in progress, /exit leaves");
    }

    /// Feed one line to a restore in progress. Gives whether it was taken: false where the answer is a
    /// `nak`, or a file that is whole and could not be written.
    ///
    /// A device can also take one of these lines as a command of its own, without [`Restore::arm`]. Then
    /// this tells it how that command went.
    pub fn line(&mut self, line: &str, store: &mut dyn Store) -> bool {
        // **A blank line means nothing here**, deliberately -- see the module
        // header. It used to commit a file, which made a stray one destructive.
        if line.is_empty() {
            return true;
        }

        if line == "/exit" {
            // An open file at this point was never completed, so it is dropped
            // rather than written. Said out loud: a sender that thinks it
            // finished needs to know it did not.
            if let Some(open) = self.open.take() {
                store.abandon();
                crate::say!(
                    "restore: {} DROPPED -- {} of {} bytes and /exit; nothing was written",
                    open.name, open.written, open.total
                );
            }
            self.armed = false;
            crate::say!("restore: done");
            return true;
        }

        if line == "/cancel" {
            match self.open.take() {
                Some(open) => {
                    store.abandon();
                    crate::say!("restore: {} abandoned, the stored copy is untouched", open.name);
                }
                None => crate::say!("restore: nothing open to cancel"),
            }
            return true;
        }

        let Some(chunk) = parse_chunk(line) else {
            crate::say!("nak 0 want name,from,to,total:base64");
            return false;
        };

        // A new name commits nothing implicitly. **The previous file is
        // abandoned rather than written**, because a sender that moved on
        // without a blank line did not say the last one was complete.
        if self.open.as_ref().is_some_and(|open| open.name != chunk.name) {
            let previous = self.open.take().expect("checked");
            store.abandon();
            crate::say!("restore: {} abandoned -- no blank line before {}", previous.name, chunk.name);
        }

        if self.open.is_none() {
            if chunk.from != 0 {
                crate::say!("nak 0 {} starts at {}, not 0", chunk.name, chunk.from);
                return false;
            }
            if !store.begin(chunk.name) {
                crate::say!("nak 0 {} cannot be opened here", chunk.name);
                return false;
            }
            self.open = Some(Open {
                name: chunk.name.to_owned(),
                written: 0,
                total: chunk.total,
            });
        }

        let open = self.open.as_mut().expect("opened above");

        // **The offset is the gap detector.** A chunk that does not begin where
        // the last one ended means one was lost, and the answer says where to
        // resume rather than leaving the sender to guess.
        if chunk.from != open.written {
            crate::say!("nak {} expected offset {}", open.written, open.written);
            return false;
        }
        if chunk.total != open.total {
            crate::say!("nak {} total changed mid-file", open.written);
            return false;
        }

        let Some(bytes) = base64::decode(chunk.payload) else {
            crate::say!("nak {} damaged base64", open.written);
            return false;
        };
        if chunk.to - chunk.from != bytes.len() {
            crate::say!("nak {} says {} bytes, decodes to {}", open.written, chunk.to - chunk.from, bytes.len());
            return false;
        }
        if chunk.to > open.total {
            crate::say!("nak {} runs past the stated total {}", open.written, open.total);
            return false;
        }
        if !store.append(&bytes) {
            store.abandon();
            self.open = None;
            crate::say!("nak 0 write failed -- {} abandoned", chunk.name);
            return false;
        }

        open.written = chunk.to;
        // The CRC is over what was written, not over the base64, so it checks
        // the decode as well as the transfer.
        crate::say!("ack {} {:04x}", open.written, crate::crc::crc16(&bytes));

        // **Complete, so write it now.** This is the whole reason `total` is on
        // every line: the device can tell that a file is whole without being
        // told, so there is no end-of-file signal to lose and no window in which
        // a complete file sits unwritten.
        if open.written == open.total {
            let name = self.open.take().expect("open above").name;
            match store.commit() {
                Some(size) => crate::say!("restore: {name} written, {size} bytes"),
                None => {
                    crate::say!("restore: {name} FAILED to commit");
                    return false;
                }
            }
        }
        true
    }
}

impl Default for Restore {
    fn default() -> Self {
        Self::new()
    }
}
