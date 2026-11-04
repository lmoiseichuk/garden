//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Base64, so a device store can travel over a console.
//!
//! **Why encode text that is already text.** The readings are CSV and the
//! records are JSON, so both would survive a console unaltered nine times out of
//! ten — and the tenth is a fault text containing a newline, or a name somebody
//! pasted with a stray carriage return, which would silently split one file into
//! two. Encoding removes the question: a line is a line, and every byte that
//! went in comes back.
//!
//! Hand-written rather than a dependency, because it is thirty lines and the
//! alternative is a crate in the boot path of a device that stores a garden's
//! worth of history.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encode bytes, with `=` padding.
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = *chunk.get(1).unwrap_or(&0) as u32;
        let c = *chunk.get(2).unwrap_or(&0) as u32;
        let packed = (a << 16) | (b << 8) | c;

        out.push(ALPHABET[(packed >> 18 & 63) as usize] as char);
        out.push(ALPHABET[(packed >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(packed >> 6 & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(packed & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Decode, refusing anything that is not valid rather than guessing.
///
/// **Whitespace is skipped, everything else is an error.** A restore stream
/// arrives in chunks a console has line-wrapped, so newlines have to be
/// tolerated — but a stray character means the transfer was damaged, and
/// writing a half-decoded file over a good one is the worst available outcome.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut packed: u32 = 0;
    let mut bits = 0;
    let mut padding = 0;

    for byte in text.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None; // data after padding is a damaged stream
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;

        packed = (packed << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((packed >> bits & 0xFF) as u8);
        }
    }

    // Whatever is left in `packed` must be zero padding bits; anything else
    // means the stream ended mid-symbol.
    if packed & ((1 << bits) - 1) != 0 {
        return None;
    }
    if padding > 2 {
        return None;
    }
    Some(out)
}
