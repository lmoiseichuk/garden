//! garden project, Copyright (c) 2027 Leonid Moiseichuk under MIT License
//!
//! Host checks for who may talk to a board's web server: the crate's own `src/visitor.rs`, which
//! depends on nothing. Run as `terminal/tests/host` is (garden's readme).

#[path = "../../src/visitor.rs"]
mod visitor;

use visitor::is_welcome;

fn main() {
    let mut wrong = 0;
    let mut check = |host: Option<&str>, origin: Option<&str>, expected: bool| {
        if is_welcome(host, origin) != expected {
            wrong += 1;
            println!("  FAIL host {host:?}, origin {origin:?}: expected {expected}");
        }
    };
    // The board's own page, by each name that a browser can have for it.
    for host in ["192.168.4.1", "192.168.1.20:80", "radar", "radar.local", "Radar.Local", "radar.local.", "radar.lan", "radar.fritz.box"] {
        check(Some(host), Some(&format!("http://{host}")), true);
        check(Some(host), None, true); // a page being read, or a program
        // Some other page posting to the board.
        for origin in ["http://example.com", "https://example.com", "null", "", "http://", "http://192.168.1.21", "file://"] {
            check(Some(host), Some(origin), false);
        }
    }
    // The same site over another protocol or port is another site.
    check(Some("radar.local"), Some("https://radar.local"), false);
    check(Some("radar.local"), Some("http://radar.local:8080"), false);
    // A name from the internet that is made to lead here, with a page of its own.
    for host in ["example.com", "radar.local.example.com", "local.example.com", "192.168.1.20.example.com", "fritz.box.example.com", "xlocal.com", ""] {
        check(Some(host), Some(&format!("http://{host}")), false);
        check(Some(host), None, false);
    }
    check(None, None, false);
    println!("visitor: {}", match wrong { 0 => "all as expected".to_string(), wrong => format!("{wrong} wrong") });
    std::process::exit(i32::from(wrong != 0));
}
