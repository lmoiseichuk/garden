//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! The access point a person raises by pressing a button.
//!
//! Four things that every device with a web page needs and that must not
//! differ between them:
//!
//! * [`credentials`] — the network's name and password, in NVS, with the rules
//!   for generating one, keeping one, or deriving one on a device that has no
//!   screen to show it.
//! * [`window`] — the sixty seconds it stays up, the wrapping arithmetic that
//!   bounds them, and the re-arm that stops a page dying under somebody's hand.
//! * [`server`] — the HTTP server, the captive portal that makes a phone open
//!   the page by itself, and the queue and transcript that let that page run
//!   console commands. It also serves a network the board has joined.
//! * [`visitor`] — whether a request comes from the board's own page.
//!
//! What each device *serves* is its own; see [`server::Site`].

pub mod credentials;
pub mod server;
pub mod visitor;
pub mod window;

pub use server::{Site, URL};
