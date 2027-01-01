//! garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License
//!
//! **How a phone on the board's own Wi-Fi finds the page by itself.** A phone that joins a network
//! asks for a page of its maker's, to learn whether the internet is there. The board's name server
//! answers every name with the board's own address ([`dns_answer`]), so that this question reaches
//! its web server, which sends the phone on to the page ([`redirected`]). The phone takes that for a
//! hotel's sign-in page and opens it.

use std::net::Ipv4Addr;

/// A message's header: its number, the flags, and four counts of 16 bits.
const HEADER: usize = 12;
/// In the third byte: set in an answer, and what kind of question it is, 0 for the usual one.
const IS_ANSWER: u8 = 0x80;
const KIND: u8 = 0x78;
/// What a question asks for: an address of the usual kind, or anything there is.
const ADDRESS: [u8; 2] = [0, 1];
const ANYTHING: [u8; 2] = [0, 255];
/// The longest name there is, as it is written in a message.
const LONGEST_NAME: usize = 255;
/// How long the phone may believe the answer, in seconds: it is a lie that is only good here, and
/// must not follow the phone home.
const SECONDS: u32 = 10;

/// The answer to a question for a name, whatever name it is: `address`. Whoever asks for something else,
/// such as an address of IPv6, is told at once that there is none, and does not ask again. `None` for a
/// message that gets no answer: an answer, a question of another kind, or one that is cut short or
/// malformed.
pub fn dns_answer(query: &[u8], address: Ipv4Addr) -> Option<Vec<u8>> {
    // Guard clauses, in the order of the bytes. The length comes first: reading past the end of a
    // slice is a panic.
    if query.len() < HEADER || query[2] & (IS_ANSWER | KIND) != 0 || query[4..6] == [0, 0] {
        return None;
    }
    // The name: labels, each its length and that many bytes, up to one of length 0.
    let mut at = HEADER;
    loop {
        // `?` ends the function with `None` when the name ran off the end.
        let length = usize::from(*query.get(at)?);
        at += 1 + length;
        // A label has at most 63 bytes; a larger number is a pointer, which has nothing to point
        // at in a question.
        if length > 63 || at - HEADER > LONGEST_NAME {
            return None;
        }
        if length == 0 {
            break;
        }
    }
    // Two bytes for the question's type and two for its class end it.
    let question = query.get(HEADER..at + 4)?;
    let kind = &query[at..at + 2];
    let is_ours = kind == ADDRESS || kind == ANYTHING;

    let mut answer = Vec::with_capacity(HEADER + question.len() + 16);
    answer.extend(&query[..2]);
    // An answer without an error, to one question, with one record or none.
    answer.extend([0x81, 0x80, 0, 1, 0, u8::from(is_ours), 0, 0, 0, 0]);
    // The question as it came, not written anew: so it cannot differ.
    answer.extend(question);
    if !is_ours {
        return Some(answer);
    }
    // The record: the name at byte 12, an address of the internet, its time, its four bytes.
    answer.extend([0xC0, 0x0C, 0, 1, 0, 1]);
    answer.extend(SECONDS.to_be_bytes());
    answer.extend([0, 4]);
    answer.extend(address.octets());
    Some(answer)
}

/// Whether a request was meant for somebody else: its `Host` names anything but the board.
/// One without a host names nobody.
pub fn redirected(host: &str, address: Ipv4Addr) -> bool {
    let host = host.trim();
    let host = host.strip_suffix(":80").unwrap_or(host);
    !host.is_empty() && host != address.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Ipv4Addr = Ipv4Addr::new(192, 168, 4, 1);

    /// A question as a phone sends it.
    fn question(name: &str) -> Vec<u8> {
        let mut bytes = vec![0xBE, 0xEF, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            bytes.push(label.len() as u8);
            bytes.extend(label.as_bytes());
        }
        bytes.extend([0, 0, 1, 0, 1]);
        bytes
    }

    #[test]
    fn every_name_is_here() {
        let asked = question("connectivitycheck.example.com");
        let answer = dns_answer(&asked, HERE).unwrap();
        assert_eq!(answer[..4], [0xBE, 0xEF, 0x81, 0x80]);
        assert_eq!(answer[HEADER..asked.len()], asked[HEADER..]);
        assert_eq!(answer[asked.len()..], [0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 10, 0, 4, 192, 168, 4, 1]);
    }

    #[test]
    fn there_is_no_other_kind_of_address() {
        for (kind, records) in [(1, 1), (255, 1), (28, 0), (65, 0), (15, 0)] {
            let mut asked = question("captive.example.com");
            let place = asked.len() - 3;
            asked[place] = kind;
            let answer = dns_answer(&asked, HERE).unwrap();
            assert_eq!(answer[2..8], [0x81, 0x80, 0, 1, 0, records], "a question of kind {kind}");
            assert_eq!(answer.len(), asked.len() + 16 * usize::from(records));
        }
    }

    #[test]
    fn records_behind_the_question_are_left_out() {
        let mut asked = question("a.b");
        let length = asked.len();
        asked.extend([0, 0, 41, 2, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(dns_answer(&asked, HERE).unwrap().len(), length + 16);
    }

    #[test]
    fn no_message_makes_it_read_past_the_end() {
        let asked = question("a.example.com");
        for length in 0..asked.len() {
            assert_eq!(dns_answer(&asked[..length], HERE), None, "cut to {length}");
        }
        let changed = |place: usize, byte: u8| {
            let mut other = asked.clone();
            other[place] = byte;
            dns_answer(&other, HERE)
        };
        assert_eq!(changed(2, 0x81), None, "an answer");
        assert_eq!(changed(2, 0x28), None, "another kind of question");
        assert_eq!(changed(5, 0), None, "no question");
        assert_eq!(changed(HEADER, 0xC0), None, "a pointer");
        assert_eq!(changed(HEADER, 60), None, "a label past the end");
        let long = question(&["a".repeat(63).as_str(); 5].join("."));
        assert_eq!(dns_answer(&long, HERE), None, "a name longer than there are");
    }

    #[test]
    fn only_requests_for_others_are_sent_on() {
        for ours in ["192.168.4.1", "192.168.4.1:80", " 192.168.4.1 ", ""] {
            assert!(!redirected(ours, HERE), "{ours}");
        }
        for others in ["connectivitycheck.example.com", "192.168.4.11", "192.168.4.1:8080"] {
            assert!(redirected(others, HERE), "{others}");
        }
    }
}
