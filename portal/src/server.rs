//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! The web server behind the access point, and the captive portal that opens it.
//!
//! **What each device serves is its own; how it is served is not.** The panel
//! shows a dashboard of sensors, the relay shows what it is relaying — but
//! the HTTP server, the DNS responder that makes a phone open the page by
//! itself, the queue that carries a typed command onto the main loop, and the
//! transcript that carries the reply back are the same on both. They are here so
//! there is one of each rather than two that agree until they do not.
//!
//! A device supplies a [`Site`]: some bytes to serve, and two functions that
//! produce JSON. Everything else is arranged around that.
//!
//! ## Why commands are queued rather than called
//!
//! A console's state is typically a `static mut` whose safety rests on there
//! being exactly one caller, and an HTTP handler runs on the server's own
//! FreeRTOS task. Calling into a console from a handler is a data race rather
//! than merely untidy. So a request pushes a line onto a queue; the device's
//! main loop drains it where the console has always run, and the page sees the
//! effect on its next poll.
//!
//! ## On the board's own Wi-Fi, and on a network it has joined
//!
//! [`start`] is for the board's own access point: whatever a phone asks for,
//! by whatever name, leads to the page. [`start_as_guest`] is for a network the
//! board has joined as a client: the same pages and nothing else -- names there
//! are other machines' business, and a page that does not exist is a 404.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use esp_idf_hal::sys;

use crate::visitor::is_welcome;

/// Where the access point answers.
///
/// The IDF's default for a soft AP, and nothing here changes it. Named because
/// it is drawn into a QR as well as printed.
pub const URL: &str = "http://192.168.4.1";

/// What one device serves.
///
/// Function pointers rather than a trait, because there is exactly one site per
/// firmware and it is known at compile time — a trait object would buy dynamic
/// dispatch nobody wants and an allocation to hold it.
pub struct Site {
    /// The page itself. One file, no external assets: the access point has no
    /// route to the internet, so a CDN link would simply hang.
    pub page: &'static [u8],
    /// `/api/state?since=N` — everything the page redraws from, and any console
    /// output produced since line `N`.
    pub state: fn(usize) -> String,
    /// `/api/device?id=XXXXXXXX` — the expensive per-device body, where a device
    /// has one. `None` unregisters the route.
    pub detail: Option<fn(u32) -> String>,
}

/// The live site. Set once, before [`start`].
static SITE: std::sync::OnceLock<&'static Site> = std::sync::OnceLock::new();

/// Name what this device serves. Called once, from `main`.
pub fn publish(site: &'static Site) {
    let _ = SITE.set(site);
}

fn site() -> Option<&'static Site> {
    SITE.get().copied()
}

/// The DNS server's socket, so the thread can be told to stop by closing it.
static DNS_SOCKET: AtomicUsize = AtomicUsize::new(0);

/// The address the access point's interface always takes.
///
/// The IDF's default for a soft AP, in the byte order `A` records use.
const PORTAL_ADDRESS: [u8; 4] = [192, 168, 4, 1];

/// Answer every DNS question with this panel's address.
///
/// **Every question, including ones we cannot parse.** A captive portal is not
/// a resolver and has no upstream to ask; the honest behaviour on this network
/// is "everything is here", and a phone that asked for something else is about
/// to be redirected anyway.
fn serve_dns() {
    // SAFETY: a plain BSD socket sequence. Every pointer is to a local.
    unsafe {
        let socket = sys::lwip_socket(sys::AF_INET as i32, sys::SOCK_DGRAM as i32, 0);
        if socket < 0 {
            println!("web:  no socket for DNS -- the portal will not open itself");
            return;
        }
        let mut address: sys::sockaddr_in = core::mem::zeroed();
        address.sin_family = sys::AF_INET as u8;
        address.sin_port = 53u16.to_be();
        address.sin_addr.s_addr = 0; // every interface
        address.sin_len = core::mem::size_of::<sys::sockaddr_in>() as u8;
        let bound = sys::lwip_bind(
            socket,
            &address as *const _ as *const sys::sockaddr,
            core::mem::size_of::<sys::sockaddr_in>() as u32,
        );
        if bound != 0 {
            println!("web:  could not bind DNS port 53 -- the portal will not open itself");
            sys::lwip_close(socket);
            return;
        }
        DNS_SOCKET.store(socket as usize, Ordering::Relaxed);

        let mut query = [0u8; 512];
        loop {
            let mut from: sys::sockaddr_in = core::mem::zeroed();
            let mut from_len = core::mem::size_of::<sys::sockaddr_in>() as u32;
            let received = sys::lwip_recvfrom(
                socket,
                query.as_mut_ptr() as *mut core::ffi::c_void,
                query.len(),
                0,
                &mut from as *mut _ as *mut sys::sockaddr,
                &mut from_len,
            );
            // A closed socket ends the thread; that is how `stop` stops it.
            if received <= 0 {
                break;
            }
            let received = received as usize;
            // A header is twelve bytes and a question is at least five more.
            // Anything shorter is not a question worth answering.
            if received < 17 {
                continue;
            }
            if let Some(answer) = dns_answer(&query[..received]) {
                sys::lwip_sendto(
                    socket,
                    answer.as_ptr() as *const core::ffi::c_void,
                    answer.len(),
                    0,
                    &from as *const _ as *const sys::sockaddr,
                    from_len,
                );
            }
        }
        // **Closed here only if `stop` has not already taken it.** Both paths
        // can reach a close: `stop` closes the socket to wake this thread out
        // of `recvfrom`, and the thread then falls out of the loop. A thread
        // that closed unconditionally would close a descriptor the system had
        // already reused -- and the next `start` allocates one immediately, so
        // the descriptor it takes is very often this same number.
        if DNS_SOCKET
            .compare_exchange(socket as usize, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            sys::lwip_close(socket);
        }
    }
    println!("web:  DNS responder stopped");
}

/// Build an answer pointing at this panel, reusing the question verbatim.
///
/// **The question is echoed rather than re-encoded.** A DNS answer repeats the
/// question section, and copying the bytes that arrived is both shorter and
/// incapable of disagreeing with what was asked -- which a re-encoder that
/// mishandled a label length would do silently.
fn dns_answer(query: &[u8]) -> Option<Vec<u8>> {
    // Only a standard query with at least one question is answered. Bit 7 of
    // byte 2 is QR: set means this is already a response, and answering one
    // would be a loop.
    if query[2] & 0x80 != 0 {
        return None;
    }

    // Walk the name to find where the question ends: a sequence of
    // length-prefixed labels terminated by a zero byte, then four bytes of type
    // and class.
    let mut at = 12;
    loop {
        let length = *query.get(at)? as usize;
        // A compression pointer in a *question* is malformed; refusing beats
        // following it.
        if length & 0xC0 != 0 {
            return None;
        }
        at += 1;
        if length == 0 {
            break;
        }
        at += length;
    }
    at += 4;
    if at > query.len() {
        return None;
    }
    let question = &query[12..at];

    let mut answer = Vec::with_capacity(at + 16);
    answer.extend_from_slice(&query[0..2]); // the transaction id, echoed
    answer.extend_from_slice(&[0x81, 0x80]); // response, recursion available
    answer.extend_from_slice(&[0x00, 0x01]); // one question
    answer.extend_from_slice(&[0x00, 0x01]); // one answer
    answer.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // no authority, no extra
    answer.extend_from_slice(question);

    // The answer record. `C0 0C` is a pointer back to the name at offset 12,
    // which is where the question's name starts -- the standard way to avoid
    // repeating it.
    answer.extend_from_slice(&[0xC0, 0x0C]);
    answer.extend_from_slice(&[0x00, 0x01]); // type A
    answer.extend_from_slice(&[0x00, 0x01]); // class IN
    // **A short time to live, because this answer is a lie with a lifetime.**
    // Every name resolves here only while the phone is on this network; a long
    // TTL would follow it home and break the real internet for that name.
    answer.extend_from_slice(&[0x00, 0x00, 0x00, 0x0A]); // 10 seconds
    answer.extend_from_slice(&[0x00, 0x04]); // four bytes of address
    answer.extend_from_slice(&PORTAL_ADDRESS);
    Some(answer)
}

/// Whether every request leads to the page: on the board's own Wi-Fi only.
static LEADS_TO_THE_PAGE: AtomicBool = AtomicBool::new(true);

/// Answer a captive-portal probe with a redirect to the page.
///
/// A 302 rather than a 511 or a page of its own: every platform follows it, and
/// what should happen is exactly what a redirect means.
unsafe extern "C" fn serve_portal(request: *mut sys::httpd_req_t) -> sys::esp_err_t {
    if !LEADS_TO_THE_PAGE.load(Ordering::Relaxed) {
        return sys::httpd_resp_send_err(request, sys::httpd_err_code_t_HTTPD_404_NOT_FOUND, c"no such page".as_ptr());
    }
    sys::httpd_resp_set_status(request, c"302 Found".as_ptr());
    sys::httpd_resp_set_hdr(request, c"Location".as_ptr(), c"http://192.168.4.1/".as_ptr());
    // A body of length zero, which `httpd_resp_send` spells as a null pointer.
    sys::httpd_resp_send(request, core::ptr::null(), 0)
}


// === the command queue and the transcript ==================================

/// Command lines waiting for the device's main loop to run them.
///
/// A `Mutex<VecDeque<String>>` rather than an `mpsc` channel because the loop
/// polls rather than blocks, and because a bounded push that reports "full" is
/// better here than one that blocks an HTTP handler.
static QUEUE: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// The last few lines of console output, and how many have ever been produced.
///
/// The counter is what makes polling work: the page remembers the number it has
/// seen and asks for everything after it, so a poll arriving during a long
/// command shows the part already printed rather than nothing.
static TRANSCRIPT: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static PRODUCED: AtomicUsize = AtomicUsize::new(0);

/// How many output lines to keep. A dump of a long history overruns this and
/// that is correct — the page is for control, and bulk data belongs on the USB
/// console where it can be redirected to a file.
const TRANSCRIPT_LINES: usize = 120;

/// Queue a line for the main loop.
///
/// Bounded, because an HTTP client can push faster than a 10 Hz loop drains and
/// an unbounded queue would turn that into a memory fault rather than a refusal.
fn enqueue(line: &str) -> bool {
    let Ok(mut queue) = QUEUE.lock() else {
        return false;
    };
    if queue.len() >= 8 {
        return false;
    }
    queue.push_back(line.to_string());
    true
}

/// Queue a line exactly as a request from the page would.
///
/// **So the whole path can be exercised without a phone.** Queue, drain,
/// capture and transcript are otherwise only reachable over HTTP, which makes
/// the one way to test them the one way to use them.
pub fn queue_as_page(line: &str) -> bool {
    enqueue(line)
}

/// Take the next queued command. Called by the device's main loop.
pub fn next_command() -> Option<String> {
    match QUEUE.lock() {
        Ok(mut queue) => queue.pop_front(),
        Err(_) => None,
    }
}

/// Record one line of console output for the page.
///
/// Registered with `terminal::echo_to`, and armed only around a queued line, so
/// the transcript reads as a reply to what was asked rather than as a mixture
/// of the serial console's traffic and the page's.
pub fn transcribe(line: &str) {
    let Ok(mut transcript) = TRANSCRIPT.lock() else {
        // A poisoned mutex means a panic inside a command. Dropping the line is
        // right: the device is already in trouble and blocking the console on
        // the page's buffer would make it worse.
        return;
    };
    if transcript.len() >= TRANSCRIPT_LINES {
        transcript.pop_front();
    }
    transcript.push_back(line.to_string());
    PRODUCED.fetch_add(1, Ordering::Relaxed);
}

/// The output a page has not seen yet, as a JSON array, and the count to ask
/// from next time.
///
/// **Rendered here rather than by each site**, because the clamping is the
/// subtle part: `PRODUCED` counts every line ever written and the deque holds
/// only the last few, so a page away longer than the buffer must not ask for
/// lines that have been dropped.
pub fn transcript_json(since: usize) -> (usize, String) {
    let mut produced = since;
    let mut out = String::from("[");
    if let Ok(transcript) = TRANSCRIPT.lock() {
        // Counted while nobody can add a line. Counted before, one that came in between would push the oldest
        // unseen one out of the answer, and the page would never hear of it.
        produced = PRODUCED.load(Ordering::Relaxed);
        let unseen = produced.saturating_sub(since).min(transcript.len());
        let first = transcript.len() - unseen;
        for (index, line) in transcript.iter().skip(first).enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&quoted(line));
        }
    }
    out.push(']');
    (produced, out)
}

/// JSON escaping for the strings a person has typed.
///
/// Device names, descriptions and network names come from a console and go
/// straight into a response, so a quote or a backslash in one would produce a
/// body the page cannot parse and a dashboard that silently stops updating.
pub fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Control characters are not legal raw in JSON strings.
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number that may be absent, as JSON.
///
/// `null` rather than a sentinel, so a page can tell "no reading yet" from
/// "zero", which on a moisture bar are opposite things.
pub fn maybe<T: core::fmt::Display>(value: Option<T>) -> String {
    match value {
        Some(value) => format!("{value}"),
        None => "null".to_string(),
    }
}

/// One decimal place, or `null`.
pub fn maybe_1dp(value: Option<f32>) -> String {
    match value {
        Some(value) => format!("{value:.1}"),
        None => "null".to_string(),
    }
}
/// One query parameter, as a machine id in hex.
unsafe fn query_hex(request: *mut sys::httpd_req_t, key: &str) -> Option<u32> {
    let text = query_value(request, key)?;
    u32::from_str_radix(&text, 16).ok()
}

/// One query parameter, as a number.
///
/// Returns `None` for a missing or unparseable value, which the caller treats as
/// zero — a page that asks for nonsense gets the whole transcript rather than an
/// error, because there is nothing useful it could do with the error.
unsafe fn query_number(request: *mut sys::httpd_req_t, key: &str) -> Option<usize> {
    query_value(request, key)?.parse().ok()
}

/// One query parameter, as text.
unsafe fn query_value(request: *mut sys::httpd_req_t, key: &str) -> Option<String> {
    let mut query = [0u8; 96];
    let found = sys::httpd_req_get_url_query_str(
        request,
        query.as_mut_ptr() as *mut core::ffi::c_char,
        query.len(),
    );
    if found != sys::ESP_OK {
        return None;
    }
    let text = core::str::from_utf8(&query).ok()?;
    // Hand-parsed rather than via `httpd_query_key_value`, which wants a second
    // buffer and an out-parameter to save splitting one short string.
    for pair in text.trim_end_matches('\0').split('&') {
        match pair.split_once('=') {
            Some((name, value)) if name == key => return Some(value.to_owned()),
            _ => continue,
        }
    }
    None
}


// === the server ============================================================

/// The running server, as a pointer-sized integer. Zero means stopped.
///
/// `httpd_handle_t` is `*mut c_void`, which is not `Send`, so it cannot live in
/// a `static` of its own type. The handle is only ever passed back to the IDF,
/// never dereferenced here, so carrying it as an integer is honest rather than
/// a dodge.
static SERVER: AtomicUsize = AtomicUsize::new(0);

/// Whether the server is running, for a console to report.
pub fn running() -> bool {
    SERVER.load(Ordering::Relaxed) != 0
}

/// The key the IDF files the default access point's interface under.
///
/// `ESP_NETIF_BASE_DEFAULT_WIFI_AP`'s `if_key`, in IDF v5.3.4's
/// `esp_netif_defaults.h` -- the interface `esp_netif_create_default_wifi_ap`
/// makes. A C macro's string, so bindgen does not emit it and it is spelt here.
const ACCESS_POINT_KEY: &core::ffi::CStr = c"WIFI_AP_DEF";

/// Create the access point's network interface, with its DHCP server -- or
/// find the one an earlier call on this boot made.
///
/// **Call this after `esp_netif_init`, and before the access point starts.**
/// What starts the interface -- and the DHCP server with it -- is the IDF's
/// handler for `WIFI_EVENT_AP_START`, which this call registers and points at
/// the new interface (`wifi_default.c`). An interface made after that event
/// has fired would exist but never start, and a phone would join the network
/// and sit there with no address, which looks exactly like a dead device.
///
/// **The two callers meet that rule in two ways.** The panel's radio starts
/// with the access point already in its mode, so the event fires inside
/// `esp_wifi_start` -- which is why the panel makes the interface in a hook
/// handed to moisture's `link::bring_up`, run just before that call. The relay's radio
/// starts as a station with no access point at all, so the relay makes the
/// interface on the running radio and only then switches its mode to access
/// point, which is when the event fires. That switch is the one the panel's
/// beacon makes on every `ap` -- a running station put back into APSTA, since
/// `start_radio` drops the beacon straight after boot -- so it is how every
/// phone that has used the panel's page got its address.
///
/// ## Once a boot, however often it is called
///
/// **A second interface under the same key is not an error the IDF returns --
/// it is an abort.** `esp_netif_new` refuses a duplicate `if_key` and returns
/// NULL, and `esp_netif_create_default_wifi_ap` then `assert`s on it, so a
/// device that called this on every raise restarted on its second one. The
/// relay did: it brings WiFi up for each window and each access point, and
/// called this every time it raised one.
///
/// So the interface the first call made is looked up by its key and handed
/// back. That is the panel's way and it is proved: the panel calls this once at
/// boot and raises and drops its beacon all day on the one interface. The IDF's
/// own handlers start it on every `WIFI_EVENT_AP_START` -- the DHCP server
/// with it -- and stop it on `WIFI_EVENT_AP_STOP`, so nothing about it has to
/// be redone for a later window.
///
/// **Looked up rather than remembered in a flag here**, because the IDF's table
/// is what refuses the duplicate, so the IDF's table is the one to ask -- a flag
/// would be a second copy of that fact. Destroying the interface when the
/// access point comes down was the other way out, and was not taken: it is a
/// teardown nothing here has ever run, on every lower, to rebuild what the
/// panel shows can simply be kept.
pub fn create_access_point_netif() -> bool {
    // SAFETY: a lookup in the IDF's interface list, by a NUL-terminated key that
    // lives for the whole program. Called after `esp_netif_init`, as the
    // creation below must be.
    let existing = unsafe { sys::esp_netif_get_handle_from_ifkey(ACCESS_POINT_KEY.as_ptr()) };
    if !existing.is_null() {
        terminal::say!("web:  AP network interface already made this boot -- using it again");
        return true;
    }
    // SAFETY: from the thread that brings the radio up, after `esp_netif_init`
    // and the default event loop already exist, and -- by the lookup above --
    // with no interface under this key yet.
    let netif = unsafe { sys::esp_netif_create_default_wifi_ap() };
    if netif.is_null() {
        terminal::say!("web:  esp_netif_create_default_wifi_ap failed -- no memory for an IP stack");
        return false;
    }
    terminal::say!("web:  AP network interface up, DHCP server with it");
    true
}

/// Answer with the page itself.
///
/// `extern "C"` because the IDF calls this from the server's task. Nothing here
/// may unwind into C, so every fallible step returns a status instead.
unsafe extern "C" fn serve_page(request: *mut sys::httpd_req_t) -> sys::esp_err_t {
    let Some(site) = site() else {
        return serve_portal(request);
    };
    // `c_char` is *unsigned* on this target, so a byte string's pointer is
    // already the right type — the cast to `*const i8` a host-side habit would
    // write here does not compile.
    sys::httpd_resp_send(request, site.page.as_ptr(), site.page.len() as isize)
}

/// One header of a request, as text. `None` when it is not there, or longer
/// than any that this server acts on.
unsafe fn header(request: *mut sys::httpd_req_t, name: &core::ffi::CStr) -> Option<String> {
    let mut value = [0u8; 128];
    let found = sys::httpd_req_get_hdr_value_str(
        request,
        name.as_ptr(),
        value.as_mut_ptr() as *mut core::ffi::c_char,
        value.len(),
    );
    match found {
        sys::ESP_OK => core::ffi::CStr::from_bytes_until_nul(&value).ok()?.to_str().ok().map(str::to_owned),
        _ => None,
    }
}

/// Refuse a request that another site's page sent -- see `visitor`. `Some` is
/// the answer already given.
unsafe fn refuse_strangers(request: *mut sys::httpd_req_t) -> Option<sys::esp_err_t> {
    // An `Origin` too long to read is not the board's own either.
    let sent = sys::httpd_req_get_hdr_value_len(request, c"Origin".as_ptr()) > 0;
    let origin = match sent {
        true => Some(header(request, c"Origin").unwrap_or_default()),
        false => None,
    };
    if is_welcome(header(request, c"Host").as_deref(), origin.as_deref()) {
        return None;
    }
    Some(sys::httpd_resp_send_err(
        request,
        sys::httpd_err_code_t_HTTPD_403_FORBIDDEN,
        c"only the board's own page, opened by its address or its name at home".as_ptr(),
    ))
}

/// Answer with the whole state as JSON.
unsafe extern "C" fn serve_state(request: *mut sys::httpd_req_t) -> sys::esp_err_t {
    let Some(site) = site() else {
        return serve_portal(request);
    };
    if let Some(refused) = refuse_strangers(request) {
        return refused;
    }
    let since = query_number(request, "since").unwrap_or(0);
    let body = (site.state)(since);
    sys::httpd_resp_set_type(request, c"application/json".as_ptr());
    sys::httpd_resp_send(request, body.as_ptr(), body.len() as isize)
}

/// Answer with one device's detail.
unsafe extern "C" fn serve_detail(request: *mut sys::httpd_req_t) -> sys::esp_err_t {
    let Some(detail) = site().and_then(|site| site.detail) else {
        return serve_portal(request);
    };
    if let Some(refused) = refuse_strangers(request) {
        return refused;
    }
    let Some(machine_id) = query_hex(request, "id") else {
        sys::httpd_resp_set_status(request, c"400 Bad Request".as_ptr());
        return sys::httpd_resp_send(request, c"want ?id=".as_ptr() as *const u8, 9);
    };
    let body = detail(machine_id);
    sys::httpd_resp_set_type(request, c"application/json".as_ptr());
    sys::httpd_resp_send(request, body.as_ptr(), body.len() as isize)
}

/// Take a command line from the page and queue it.
unsafe extern "C" fn accept_command(request: *mut sys::httpd_req_t) -> sys::esp_err_t {
    if let Some(refused) = refuse_strangers(request) {
        return refused;
    }
    let length = (*request).content_len;
    // A command line is short. Anything longer is a mistake or an attack, and
    // either way refusing it costs nothing.
    if length == 0 || length > 200 {
        sys::httpd_resp_set_status(request, c"400 Bad Request".as_ptr());
        return sys::httpd_resp_send(request, c"too long".as_ptr() as *const u8, 8);
    }

    let mut buffer = vec![0u8; length];
    let read = sys::httpd_req_recv(request, buffer.as_mut_ptr() as *mut core::ffi::c_char, length);
    if read <= 0 {
        sys::httpd_resp_set_status(request, c"400 Bad Request".as_ptr());
        return sys::httpd_resp_send(request, c"no body".as_ptr() as *const u8, 7);
    }
    buffer.truncate(read as usize);

    // Non-UTF-8 is a client bug rather than something to guess at.
    let Ok(line) = String::from_utf8(buffer) else {
        sys::httpd_resp_set_status(request, c"400 Bad Request".as_ptr());
        return sys::httpd_resp_send(request, c"not utf-8".as_ptr() as *const u8, 9);
    };

    // Its first word only: a command may carry a password.
    println!("web:  queued `{}`", line.split_whitespace().next().unwrap_or(""));
    match enqueue(line.trim()) {
        true => sys::httpd_resp_send(request, c"queued".as_ptr() as *const u8, 6),
        false => {
            sys::httpd_resp_set_status(request, c"503 Service Unavailable".as_ptr());
            sys::httpd_resp_send(request, c"busy".as_ptr() as *const u8, 4)
        }
    }
}

/// The route table.
///
/// Built rather than `const`, because `httpd_uri_t` holds raw pointers and a
/// `const` of those is more ceremony than a short function.
fn routes() -> [sys::httpd_uri_t; 5] {
    let get = |uri: *const core::ffi::c_char, handler| sys::httpd_uri_t {
        uri,
        method: sys::http_method_HTTP_GET,
        handler: Some(handler),
        user_ctx: core::ptr::null_mut(),
    };
    [
        get(c"/".as_ptr(), serve_page),
        get(c"/api/state".as_ptr(), serve_state),
        get(c"/api/device".as_ptr(), serve_detail),
        sys::httpd_uri_t {
            uri: c"/api/command".as_ptr(),
            method: sys::http_method_HTTP_POST,
            handler: Some(accept_command),
            user_ctx: core::ptr::null_mut(),
        },
        // **The catch-all, registered last.** The IDF matches handlers in
        // registration order, so this must come after the real routes or it
        // would swallow them. Every other GET — and a captive-portal probe is
        // always a GET — is a phone asking whether the internet is out here,
        // and the answer is a redirect to the page.
        get(c"/*".as_ptr(), serve_portal),
    ]
}

/// Start the HTTP server and the DNS responder. Called when the beacon goes up.
///
/// Idempotent: raising a beacon that is already up must not start a second
/// server, and `ap on` twice is a thing a person does.
pub fn start() -> bool {
    if running() {
        return true;
    }
    if !serve(true) {
        return false;
    }

    // The portal's other half. A thread rather than another httpd handler,
    // because DNS is UDP and the HTTP server does not speak it.
    if let Err(e) = std::thread::Builder::new()
        .stack_size(4096)
        .name("dns".to_owned())
        .spawn(serve_dns)
    {
        println!("web:  no DNS thread ({e}) -- the page will not open itself");
    }

    println!("web:  serving on {URL}/ -- and answering DNS, so phones open it themselves");
    true
}

/// Start the HTTP server alone, on a network the board has joined as a client.
///
/// Idempotent as [`start`] is. A device that goes from one to the other calls
/// [`stop`] in between.
pub fn start_as_guest() -> bool {
    running() || serve(false)
}

/// The HTTP server itself, and whether every request leads to its page.
fn serve(leads_to_the_page: bool) -> bool {
    LEADS_TO_THE_PAGE.store(leads_to_the_page, Ordering::Relaxed);

    let mut config: sys::httpd_config_t = unsafe { core::mem::zeroed() };
    // `HTTPD_DEFAULT_CONFIG` is a C macro, so bindgen does not emit it and every
    // field has to be set by hand. A zeroed `httpd_config_t` is not a usable
    // default — several of these fields mean "impossible" when zero.
    config.task_priority = 5;
    // **8 KB, not the IDF's 4.** A handler may read every device's record off a
    // filesystem and format a response, which is the same work that needed a
    // records thread raised to 16 KB. A stack overflow in an HTTP handler
    // presents as a device that reboots when a phone connects to it.
    config.stack_size = 8192;
    config.core_id = 0;
    // **Zero here is not "no preference", it is "satisfiable by nothing".**
    // `task_caps` selects the heap the server task's stack comes from, and a
    // zeroed struct asks for memory with no capabilities at all, which no region
    // can answer. The failure surfaces as `ESP_ERR_HTTPD_TASK` (0xB008) with
    // plenty of memory free, so it reads as a ceiling and is not one.
    config.task_caps = sys::MALLOC_CAP_INTERNAL | sys::MALLOC_CAP_8BIT;
    config.server_port = 80;
    config.ctrl_port = 32768;
    config.max_open_sockets = 4;
    config.max_uri_handlers = 8;
    // **Wildcard matching, for the captive-portal catch-all.** Without it `/*`
    // is a literal path nothing requests, and the portal never opens itself.
    config.uri_match_fn = Some(sys::httpd_uri_match_wildcard);
    config.max_resp_headers = 8;
    config.backlog_conn = 5;
    config.recv_wait_timeout = 5;
    config.send_wait_timeout = 5;
    // **Close idle sockets rather than hold them.** Four sockets is the whole
    // budget and a phone that walks away holding one would lock out the next
    // person until the beacon cycled.
    config.lru_purge_enable = true;

    let mut handle: sys::httpd_handle_t = core::ptr::null_mut();
    let started = unsafe { sys::httpd_start(&mut handle, &config) };
    if started != sys::ESP_OK {
        println!("web:  httpd_start failed ({started}) -- out of memory or sockets");
        return false;
    }

    for route in routes() {
        let registered = unsafe { sys::httpd_register_uri_handler(handle, &route) };
        if registered != sys::ESP_OK {
            println!("web:  could not register a route ({registered})");
            unsafe { sys::httpd_stop(handle) };
            return false;
        }
    }

    SERVER.store(handle as usize, Ordering::Relaxed);
    true
}

/// Stop the server and the DNS responder. Called when the beacon comes down.
///
/// **The task and its sockets go back**, which is the point: between windows the
/// device should be carrying no HTTP machinery at all.
pub fn stop() {
    // **The DNS socket is closed first, and closing it is how the thread ends.**
    // It is blocked in `recvfrom`; there is no other way to wake it, and a flag
    // it could only check after receiving a packet would leave the thread alive
    // until somebody made a lookup.
    let socket = DNS_SOCKET.swap(0, Ordering::Relaxed);
    if socket != 0 {
        // SAFETY: the descriptor came from `lwip_socket` in `serve_dns` and is
        // taken out of the static in the same swap, so it is closed once here.
        unsafe { sys::lwip_close(socket as i32) };
    }

    let handle = SERVER.swap(0, Ordering::Relaxed);
    if handle == 0 {
        return;
    }
    // SAFETY: the pointer came from a successful `httpd_start` above and is
    // taken out of the static in the same swap, so it is stopped exactly once.
    match unsafe { sys::httpd_stop(handle as sys::httpd_handle_t) } {
        sys::ESP_OK => println!("web:  server stopped with the beacon"),
        code => println!("web:  httpd_stop failed ({code})"),
    }
}
