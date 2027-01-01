//! garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License
//!
//! **A request's address taken apart**: `/api/readings?average=10s&since=1200` is a path and named
//! values.

pub struct Query {
    pub path: String,
    values: Vec<(String, String)>,
}

impl Query {
    pub fn of(uri: &str) -> Query {
        let (path, rest) = match uri.split_once('?') {
            Some((path, rest)) => (path, rest),
            None => (uri, ""),
        };
        let mut values = Vec::new();
        for pair in rest.split('&').filter(|pair| !pair.is_empty()) {
            // A name alone, as `samples` in `?samples&since=5`, has an empty value.
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            values.push((decoded(name), decoded(value)));
        }
        Query { path: decoded(path), values }
    }

    /// A value by its name; `None` when the address does not have it.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }

    /// All values but one, as a line of the console would have them: `average=10s samples`.
    pub fn words_but(&self, left_out: &str) -> String {
        let words: Vec<String> = self
            .values
            .iter()
            .filter(|(name, _)| name != left_out)
            .map(|(name, value)| match value.is_empty() {
                true => name.clone(),
                false => format!("{name}={value}"),
            })
            .collect();
        words.join(" ")
    }

    /// A value that has to be a number: `Ok(None)` when it is not there, an error when it is no
    /// number.
    ///
    /// `T: std::str::FromStr`: any type that can be read from text, chosen by the caller.
    pub fn number<T: std::str::FromStr>(&self, name: &str) -> Result<Option<T>, String> {
        match self.get(name).map(str::parse) {
            None => Ok(None),
            Some(Ok(number)) => Ok(Some(number)),
            Some(Err(_)) => Err(format!("{name} is no such number")),
        }
    }
}

/// `%20` and `+` as the space they stand for, and every other byte written that way.
fn decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        match byte {
            b'+' => bytes.push(b' '),
            b'%' => {
                // Two hexadecimal digits follow; when they do not, the sign stands for itself.
                let ahead: Vec<u8> = rest.clone().take(2).collect();
                let value = std::str::from_utf8(&ahead).ok().and_then(|digits| u8::from_str_radix(digits, 16).ok());
                match value {
                    Some(value) if ahead.len() == 2 => {
                        bytes.push(value);
                        rest.next();
                        rest.next();
                    }
                    _ => bytes.push(b'%'),
                }
            }
            other => bytes.push(other),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_and_its_values() {
        let query = Query::of("/api/readings?average=10s&since=1200&samples");
        assert_eq!(query.path, "/api/readings");
        assert_eq!(query.get("average"), Some("10s"));
        assert_eq!(query.number::<u64>("since"), Ok(Some(1200)));
        assert_eq!(query.get("samples"), Some(""));
        assert_eq!(query.words_but("since"), "average=10s samples");
        assert_eq!(Query::of("/").words_but("since"), "");
        assert_eq!(query.get("until"), None);
        assert_eq!(query.number::<u64>("until"), Ok(None));
        assert!(query.number::<u64>("average").is_err());
        assert_eq!(Query::of("/").path, "/");
    }

    #[test]
    fn signs_written_in_hexadecimal() {
        assert_eq!(Query::of("/files/log%5F0001.csv").path, "/files/log_0001.csv");
        assert_eq!(Query::of("/?a=two+words%20more").get("a"), Some("two words more"));
        // Broken ones stay as they are, and nothing reads past the end.
        for broken in ["%", "%4", "%zz", "100%"] {
            assert_eq!(Query::of(&format!("/?a={broken}")).get("a"), Some(broken));
        }
    }
}
