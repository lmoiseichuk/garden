//! garden project, Copyright (c) 2027 Leonid Moiseichuk under MIT License
//!
//! **Whether a request comes from the board's own page**, and not from some other page that happens
//! to be open in a browser on the same network.
//!
//! On the board's own Wi-Fi nobody else is there. On a home network a browser shows pages from
//! everywhere, and any of them may send a request to an address in the house: one that posts
//! `reboot` needs no permission for it, and one whose own name is suddenly said to live at the
//! board's address (a trick called DNS rebinding) could read the board's state as well.
//!
//! The browser says two things that the page cannot change, and that is enough:
//!
//! * `Host`, the name it used for the board: the board's address in digits, or a name that only a
//!   network at home gives. Nobody else can own such a name.
//! * `Origin`, sent with everything a page posts: the site that the page came from. It has to be the
//!   board itself. A program that is no browser sends none.

/// The ends of names that are given inside a house and never on the internet: what the board calls
/// itself, and what routers append to it.
const HOME_NAMES: [&str; 6] = [".local", ".lan", ".home", ".internal", ".home.arpa", ".fritz.box"];

/// Whether the board may answer this request at all.
pub fn is_welcome(host: Option<&str>, origin: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    if !is_at_home(host) {
        return false;
    }
    match origin {
        None => true,
        Some(origin) => origin.strip_prefix("http://").is_some_and(|site| site.eq_ignore_ascii_case(host)),
    }
}

/// Whether a `Host`, with or without `:80` behind it, is an address in digits or a name at home.
fn is_at_home(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, _port)) => name,
        None => host,
    };
    if name.is_empty() {
        return false;
    }
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    let digits = name.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.');
    digits || !name.contains('.') || HOME_NAMES.iter().any(|end| name.ends_with(end))
}
