//! garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License
//!
//! **What a small web server on a board needs, without the server**, so that it can be tested on the
//! desktop:
//!
//! * [`query`]: a request's address taken apart,
//! * [`json`]: an answer in JSON written,
//! * [`captive`]: a phone that joins the board's own Wi-Fi led to the page by itself.
//!
//! The pages, and which address gets which answer, are each device's own.
//!
//! Grown in lab_thermometer -- the name server's rules in propeller_prober before it -- and moved
//! here for plane_radar.

pub mod captive;
pub mod json;
pub mod query;
