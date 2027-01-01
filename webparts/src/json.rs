//! garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License
//!
//! **JSON, only written and only as much as the answers need**: an object built name by name.

use std::fmt::Display;
use std::iter::once;

/// An object being written. Each call takes it and gives it back, so that the calls stand in a
/// chain: `Object::new().text("a", "x").number("b", 3).end()`.
pub struct Object {
    text: String,
}

impl Object {
    pub fn new() -> Object {
        Object { text: "{".to_string() }
    }

    /// A value that is JSON already: a number, an object, an array, `null`.
    pub fn number(mut self, name: &str, value: impl Display) -> Object {
        if self.text.len() > 1 {
            self.text.push(',');
        }
        self.text += &format!("{}:{value}", quoted(name));
        self
    }

    pub fn text(self, name: &str, value: &str) -> Object {
        self.number(name, quoted(value))
    }

    /// A value that may be missing, which is `null` then.
    pub fn maybe(self, name: &str, value: Option<impl Display>) -> Object {
        match value {
            Some(value) => self.number(name, value),
            None => self.number(name, "null"),
        }
    }

    /// **The object's last value, an array, and its end, in pieces** of `many` values each, to be
    /// sent one after the other: a long array as one text would take more memory than the device
    /// likes to give away.
    ///
    /// `impl Iterator + 'a`: something that yields the pieces, and may borrow what the values are
    /// made from while it does.
    pub fn ends_with<'a>(
        self,
        name: &str,
        values: impl Iterator<Item = String> + 'a,
        many: usize,
    ) -> impl Iterator<Item = String> + 'a {
        let mut values = values;
        let mut comma = "";
        // Called for each next piece, until it gives `None`.
        let pieces = std::iter::from_fn(move || {
            let some: Vec<String> = values.by_ref().take(many).collect();
            if some.is_empty() {
                return None;
            }
            let piece = comma.to_string() + &some.join(",");
            comma = ",";
            Some(piece)
        });
        once(self.number(name, "[").text).chain(pieces).chain(once("]}".to_string()))
    }

    pub fn end(mut self) -> String {
        self.text.push('}');
        self.text
    }
}

impl Default for Object {
    fn default() -> Object {
        Object::new()
    }
}

/// An array of values that are JSON already.
pub fn array(values: impl Iterator<Item = String>) -> String {
    let mut text = "[".to_string();
    for value in values {
        if text.len() > 1 {
            text.push(',');
        }
        text += &value;
    }
    text.push(']');
    text
}

/// A text in quotes, with everything written differently that JSON does not take inside them.
pub fn quoted(text: &str) -> String {
    let mut written = String::with_capacity(text.len() + 2);
    written.push('"');
    for character in text.chars() {
        match character {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            '\n' => written.push_str("\\n"),
            control if (control as u32) < 0x20 => written += &format!("\\u{:04x}", control as u32),
            other => written.push(other),
        }
    }
    written.push('"');
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object() {
        let text = Object::new().text("name", "a \"lab\"").number("mv", 4_950).maybe("percent", None::<u32>).end();
        assert_eq!(text, r#"{"name":"a \"lab\"","mv":4950,"percent":null}"#);
        assert_eq!(Object::new().end(), "{}");
        assert_eq!(array([quoted("a"), quoted("b")].into_iter()), r#"["a","b"]"#);
    }

    #[test]
    fn an_array_in_pieces() {
        let pieces = |number: usize| -> Vec<String> {
            Object::new().number("a", 1).ends_with("b", (0..number).map(|value| value.to_string()), 2).collect()
        };
        assert_eq!(pieces(0), [r#"{"a":1,"b":["#, "]}"]);
        assert_eq!(pieces(4), [r#"{"a":1,"b":["#, "0,1", ",2,3", "]}"]);
        assert_eq!(pieces(5).concat(), r#"{"a":1,"b":[0,1,2,3,4]}"#);
    }

    #[test]
    fn signs_that_would_end_the_text() {
        assert_eq!(quoted("a\\b\nc\u{1}°"), "\"a\\\\b\\nc\\u0001°\"");
    }
}
