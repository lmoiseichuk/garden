//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! The serial console, minus whatever is actually device-specific.
//!
//! **Three devices grew one of these independently.** The panel, the gate and
//! the large sensor each install the USB-Serial/JTAG driver, point VFS at it,
//! make stdin non-blocking and accumulate bytes to a newline — and each did it
//! slightly differently, in ways that were learned rather than chosen. Two of
//! the differences were bugs waiting for the third device to inherit them.
//!
//! ## What is here
//!
//! * [`Terminal`] — the reader, with every one of those lessons folded in. On
//!   USB-Serial/JTAG when the device's console is there and on UART0 when it is
//!   not -- decided when this crate is compiled, see `bring_up_input`.
//! * [`Command`] and [`dispatch`] — a command *table*, so `help` is generated
//!   from the same data the dispatcher uses and cannot drift from it.
//! * [`datetime_on`] — a command body that was written twice, with the small
//!   real differences kept behind a trait.
//! * [`Store`], [`backup`] and [`Restore`] — getting a device's durable state off
//!   it and back on, which only the panel could do.
//!
//! ## What is not
//!
//! Anything a device knows and its neighbours do not. There is no shared
//! `status`, because what a gate reports and what a sensor reports have nothing
//! in common but the word.

use std::io::Read as _;

use esp_idf_hal::sys;

pub mod base64;
mod crc;
// Only for the port it is about: on a UART console nothing would use it.
#[cfg(esp_idf_esp_console_usb_serial_jtag)]
mod stall;
mod store;

pub use store::{backup, Restore, Store, CHUNK};

/// Longer than any command here, and a bound on what a stuck sender can grow.
pub const MAX_LINE: usize = 256;

// === console output, and who else gets a copy ==============================
//
// **A console is not always a serial port.** The panel serves a web page with a
// command box on it, and a person typing there has to see the reply -- so the
// output of a command has to be reachable by something other than whatever is
// attached to USB.
//
// The mechanism lives here rather than in one device's `console.rs` for the
// usual reason: the relay wants the same page eventually, and a second copy
// of this would be a second copy free to behave differently. See the `say!`
// macro below, which is what command bodies actually call.

/// Where a copy of each console line goes, when one is wanted.
///
/// Set once at boot and never changed, so it is a `OnceLock` rather than
/// something locked on every line. What *does* change is [`ARMED`], and that is
/// one relaxed atomic load per printed line.
static SINK: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// Whether output is being copied right now.
static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Name the place copies go. Called once, at boot.
pub fn echo_to(sink: fn(&str)) {
    let _ = SINK.set(sink);
}

/// Start or stop copying. Armed around one command and disarmed after it, so a
/// transcript reads as the reply to what was asked rather than as a mixture of
/// the serial console's traffic and the web page's.
pub fn capture(on: bool) {
    ARMED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether [`say!`] should pay for a copy. Public because the macro expands at
/// the call site, in another crate.
pub fn capturing() -> bool {
    ARMED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Hand one line to the sink. Public for the same reason as [`capturing`].
pub fn echo(line: &str) {
    match SINK.get() {
        Some(sink) => sink(line),
        // Armed with nowhere to send it. Not an error -- a device with no web
        // page never calls `echo_to`, and `capture` is then simply inert.
        None => {}
    }
}

/// `println!`, plus a copy to whoever is listening.
///
/// **Used instead of `println!` by every command body**, here and in each
/// device's own console. The `match` is not decoration: when nothing is
/// capturing -- which is every line the panel has ever printed until somebody
/// opens the web page -- this expands to exactly the `println!` it replaced,
/// with no formatting into a `String` and no allocation.
#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => {{
        match $crate::capturing() {
            true => {
                let line = format!($($arg)*);
                $crate::echo(&line);
                println!("{line}");
            }
            false => println!($($arg)*),
        }
    }};
}

/// **4 KB in, because the main loop is not always listening.**
///
/// This is the panel's number and it was expensive to learn. A 433 capture
/// blocks for 200 ms and a screen refresh for 3.9 s; anything that arrives
/// meanwhile sits in this buffer or is lost. At the 256 bytes the other two
/// devices used, a restore lost a third of its lines — and **a lost line is not
/// a decode failure, it is a shorter file**, which is the quietest way a backup
/// can betray you.
const RX_BUFFER: u32 = 4096;

/// Output is small and bursty; nothing here has ever wanted more.
///
/// USB-Serial/JTAG only: the UART console runs with no transmit buffer at all,
/// for the reason given on its `bring_up_input`.
#[cfg(esp_idf_esp_console_usb_serial_jtag)]
const TX_BUFFER: u32 = 256;

// === which port the console is on ==========================================
//
// **Chosen when this crate is compiled, not when it runs.** On a chip without
// USB-Serial/JTAG the USB functions do not exist at all: `esp-idf-sys` generates
// bindings only for the headers a chip has, so a call to one is a compile
// error, not a call that fails. A runtime `if` would need both branches to
// compile for every chip, and that is exactly what cannot happen. A `#[cfg]`
// removes the branch that does not apply before the compiler reads it, so each
// build contains one `bring_up_input` and never knows the other existed.
//
// The `cfg` is the device's console setting, `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG`,
// which this crate's `build.rs` forwards from ESP-IDF:
//
// * **Set** on every moisture board built on an ESP32-C3 or ESP32-C5 -- each
//   device's `sdkconfig.defaults` says so -- and their console is the chip's
//   own USB port.
//
//   **Such a board keeps ESP-IDF's 100 ticks a second.** With
//   `CONFIG_FREERTOS_HZ=1000` ESP-IDF v5.5.5 takes the computer for gone
//   several times a minute, for a tick each time, and throws away the lines
//   printed in it without an error: one answer in some hundreds came without
//   its `ok`. It looks at every tick whether another of the computer's 1,000
//   frames a second has begun, and after a few ticks without one it is sure;
//   at 100 ticks there are ten in each. Mended in ESP-IDF's main branch
//   (`usb_serial_jtag_connection_monitor.c`).
// * **Unset** where the console is UART0 behind a USB-to-UART bridge: the
//   wingman's classic ESP32, which has no USB peripheral of any kind, and the
//   irrigation controller's ESP32-C6, which has one but whose console is the
//   board's CH343. UART0 is ESP-IDF's default console, so a device that says
//   nothing about its console lands here.
//
//   **Such a board also wants `CONFIG_ESP_CONSOLE_SECONDARY_NONE=y`.** A chip
//   with USB-Serial/JTAG defaults to a second, output-only console there, and
//   on the irrigation controller's C6 with that default nothing Rust printed
//   reached UART0 -- `println!`, `say!`, a command's reply -- while ESP-IDF's
//   own log did. The board read as one ignoring every command.
//
// **The setting is the axis, not the chip.** This crate tested the chip's
// capability (`SOC_USB_SERIAL_JTAG_SUPPORTED`) until a chip that has the
// peripheral was wired through a UART bridge: the capability then picked the
// USB port, which nobody was listening on, and left UART0 with no driver
// behind it. For every board that came before, the two tests agree -- each one
// with the peripheral also puts its console on it -- so the change moved no
// existing device.
//
// Both versions do the same three things, in the same order, and return what
// the driver install said: install a driver with a receive buffer, point VFS
// at it so `stdin` reads from that buffer, and set the receive line ending to
// LF. `Terminal::new` then does the part they share.

/// Bring up input on USB-Serial/JTAG, and return what the driver install said.
#[cfg(esp_idf_esp_console_usb_serial_jtag)]
fn bring_up_input() -> sys::esp_err_t {
    // SAFETY: plain IDF setup calls, made once before anything reads stdin.
    unsafe {
        let config = sys::usb_serial_jtag_driver_config_t {
            tx_buffer_size: TX_BUFFER,
            rx_buffer_size: RX_BUFFER,
        };
        let installed_code = sys::usb_serial_jtag_driver_install(&config as *const _ as *mut _);
        let ok = installed_code == sys::ESP_OK;
        if ok {
            sys::esp_vfs_usb_serial_jtag_use_driver();
        }
        // **See the bytes that were actually sent.** IDF's VFS layer
        // rewrites incoming line endings before a read ever sees them, and
        // the default is not the identity -- so the CR of a CRLF pair
        // arrives as a second LF and the pair reads as two empty lines.
        //
        // That is invisible until a blank line means something. It cost an
        // evening: a `restore` sent from a terminal that ends lines with
        // CRLF armed itself and disarmed on the next byte, and a fix
        // written against the raw bytes did nothing because the raw bytes
        // never arrived. `poll` collapses the pair itself, which it can
        // only do if it is given one.
        sys::esp_vfs_dev_usb_serial_jtag_set_rx_line_endings(
            sys::esp_line_endings_t_ESP_LINE_ENDINGS_LF,
        );
        installed_code
    }
}

/// The console's UART: number 0, where the ROM bootloader and ESP-IDF's default
/// console both print, and the one wingman's CH340C and the irrigation
/// controller's CH343 are wired to.
///
/// A `uart_port_t` constant from the bindings rather than a bare `0`, so the
/// driver call gets the type it declares on whichever architecture this is.
#[cfg(not(esp_idf_esp_console_usb_serial_jtag))]
const CONSOLE_UART: sys::uart_port_t = sys::uart_port_t_UART_NUM_0;

/// Bring up input on UART0, and return what the driver install said.
///
/// **A UART console can be read without a driver, unlike USB-Serial/JTAG** --
/// VFS falls back to reading the hardware receive FIFO directly. But that FIFO
/// is 128 bytes and nothing empties it while the main loop is busy, so a
/// restore arriving during a screen refresh would keep its first 128 bytes and
/// lose the rest. The driver puts an interrupt behind the FIFO that drains it
/// into the same [`RX_BUFFER`] the USB port gets, and that is why it is here.
///
/// **No transmit buffer.** The driver accepts zero, and a write then waits
/// until its bytes are in the hardware FIFO instead of queueing them in RAM.
/// At console volumes that costs nothing, and it means the last lines printed
/// before a crash are already on the wire rather than in a ring buffer the
/// panic handler never drains.
///
/// **The `esp_vfs_dev_uart_*` names, although ESP-IDF v5.3 and later call them
/// deprecated.** Their replacements, `uart_vfs_dev_use_driver` and
/// `uart_vfs_dev_port_set_rx_line_endings`, are declared in
/// `driver/uart_vfs.h`, which `esp-idf-sys` 0.37 does not bind -- they do not
/// exist on its Rust side. (0.38 binds it, on v5.3 and later; this crate
/// builds against both, so it uses the names both have.) The old names are
/// declared in `esp_vfs_dev.h`, which both bind, and from v5.3 each is an
/// `alias` of its replacement: the same function under a second name. (Before
/// v5.3 they were the only names, so this spelling also builds on v5.2.) The
/// USB port's calls above are old names too, and on v5 the 0.37 bindings leave
/// them no choice either.
#[cfg(not(esp_idf_esp_console_usb_serial_jtag))]
fn bring_up_input() -> sys::esp_err_t {
    // The driver takes the port as the C enum `uart_port_t`, the VFS calls as a
    // plain C `int`. Same port, same value; `as` only changes the type.
    let port = CONSOLE_UART as core::ffi::c_int;
    // SAFETY: plain IDF setup calls, made once before anything reads stdin.
    unsafe {
        let installed_code = sys::uart_driver_install(
            CONSOLE_UART,
            RX_BUFFER as core::ffi::c_int,
            // No transmit buffer -- see above.
            0,
            // No event queue, and so no handle to hand one back through:
            // nothing here waits on UART events, it polls `stdin`.
            0,
            core::ptr::null_mut(),
            // Default interrupt allocation.
            0,
        );
        if installed_code == sys::ESP_OK {
            // Send `stdin` and `stdout` through the driver. **Required once the
            // driver is in**, not merely better: its interrupt now empties the
            // FIFO into the ring buffer, so VFS still reading the FIFO directly
            // would find it empty every time and never see a byte.
            sys::esp_vfs_dev_uart_use_driver(port);
        }
        // **See the bytes that were actually sent** -- the same lesson as the
        // USB port, and again it is a VFS setting, not a hardware one. The
        // default (`CONFIG_LIBC_STDIN_LINE_ENDING_CR` on v5.5) turns every CR
        // into LF, so a CRLF pair would read as two line ends. Collapsing CRLF
        // in `poll` does nothing about that, because the CR never arrives as a
        // CR; asking VFS for LF, which is no conversion at all, is what works.
        sys::esp_vfs_dev_uart_port_set_rx_line_endings(
            port,
            sys::esp_line_endings_t_ESP_LINE_ENDINGS_LF,
        );
        installed_code
    }
}

/// A line-at-a-time reader over the console: USB-Serial/JTAG when the console
/// is there, UART0 when it is not. See `bring_up_input`.
pub struct Terminal {
    pending: Vec<u8>,
    /// Set when a line grew past [`MAX_LINE`], and cleared when it ends. The
    /// whole line is then discarded — see [`Terminal::poll`].
    overflowed: bool,
    /// Set by a carriage return, so the line feed that usually follows one is
    /// swallowed rather than read as a second, empty line — see
    /// [`Terminal::poll`].
    after_carriage_return: bool,
    /// Whether the driver came up, which a device may want to name in its
    /// banner -- see [`Terminal::input_available`] for what `false` costs on
    /// each port.
    input_available: bool,
    /// What the driver install said -- `usb_serial_jtag_driver_install`, or
    /// `uart_driver_install` when the console is a UART -- so a failure
    /// can be named.
    install_error: i32,
    /// Gets the port going again after a cable went in at the wrong moment --
    /// see `stall.rs`. A UART has no such moment.
    #[cfg(esp_idf_esp_console_usb_serial_jtag)]
    stall: stall::Stall,
}

impl Terminal {
    /// Make stdin exist, then make it non-blocking.
    ///
    /// **Both halves are required and the first is easy to miss.** With
    /// `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG` the console is write-only by
    /// default: `crate::say!` works, and every read from stdin returns nothing,
    /// for ever, with no error. Commands simply vanish.
    ///
    /// Reaching past that for `usb_serial_jtag_read_bytes` without installing
    /// the driver does not fail politely either — it dereferences a driver
    /// object that was never created, which is a `Load access fault` in the main
    /// loop, one line after a banner saying everything is fine.
    ///
    /// A UART console fails differently -- it can be read without a driver, and
    /// loses everything past its 128-byte FIFO instead. The first half is
    /// `bring_up_input`, which is chosen by the console setting when this crate
    /// is compiled.
    pub fn new() -> Self {
        // **Kept, so a device can say *why* it cannot be typed at.** This used
        // to be discarded into a bool, and a panel whose driver refused to
        // install printed "console up -- type `help`" and then ignored every
        // command, for ever, with nothing anywhere saying so. Four separate
        // diagnoses were blocked by that before anyone looked here.
        let installed_code = bring_up_input();
        let installed = installed_code == sys::ESP_OK;

        // Non-blocking, so a wait stays a wait: a blocking read would stall
        // the main loop until somebody typed.
        //
        // The same two calls on either port. File descriptor 0 is ESP-IDF's
        // `/dev/console`, which hands `fcntl` on to whichever port is the
        // console, and both ports' VFS layers honour `O_NONBLOCK`.
        //
        // SAFETY: plain IDF setup calls, made once before anything reads stdin.
        unsafe {
            let flags = sys::fcntl(0, sys::F_GETFL as i32, 0);
            sys::fcntl(0, sys::F_SETFL as i32, flags | sys::O_NONBLOCK as i32);
        }
        Terminal {
            pending: Vec::new(),
            overflowed: false,
            after_carriage_return: false,
            input_available: installed,
            install_error: installed_code,
            #[cfg(esp_idf_esp_console_usb_serial_jtag)]
            stall: stall::Stall::default(),
        }
    }

    /// The code the driver install returned. `ESP_OK` when input works.
    pub fn install_error(&self) -> i32 {
        self.install_error
    }

    /// Whether the driver installed. What `false` costs depends on the port,
    /// which was chosen when this crate was compiled -- see `bring_up_input`:
    ///
    /// * **USB-Serial/JTAG:** the console prints but cannot be typed at. Every
    ///   read returns nothing, so every command is ignored.
    /// * **UART0:** it can still be typed at, because VFS falls back to reading
    ///   the hardware receive FIFO directly. But the FIFO holds 128 bytes and
    ///   nothing empties it while the main loop is busy, so whatever arrives
    ///   past those 128 meanwhile is lost: a short command survives, a restore
    ///   does not.
    ///
    /// So a banner built on this has to be worded for the port it is on.
    pub fn input_available(&self) -> bool {
        self.input_available
    }

    /// A whole line, if one has arrived.
    ///
    /// **A blank line is returned rather than swallowed.** It is meaningful to
    /// the panel — it is what ends one file during a restore — and a reader that
    /// eats it cannot host that command at all. Devices that do not care ignore
    /// an empty string, which is one line of code; devices that do care could
    /// not add the behaviour back without editing the reader.
    ///
    /// Returns `None` when nothing complete is waiting, which is the common case
    /// and not a failure.
    ///
    /// **Call it at every turn of the main loop**, also in a device that is not
    /// typed at: on USB it is what notices a port that stopped sending
    /// (`stall.rs`).
    pub fn poll(&mut self) -> Option<String> {
        #[cfg(esp_idf_esp_console_usb_serial_jtag)]
        self.stall.look();
        let mut byte = [0u8; 1];
        loop {
            let Ok(1) = std::io::stdin().read(&mut byte) else {
                return None;
            };
            match byte[0] {
                // **CRLF is one line ending, not two.** Treating both bytes as
                // terminators emits a phantom blank line after every command --
                // harmless while a blank line means nothing, and fatal once one
                // means something: a `restore` sent from any terminal that ends
                // lines with CRLF disarmed itself on the very next byte, and
                // every base64 line after it was read as a command. The panel
                // escaped this only because its one host tool sends bare LF.
                b'\n' if core::mem::take(&mut self.after_carriage_return) => continue,
                b'\r' | b'\n' => {
                    self.after_carriage_return = byte[0] == b'\r';
                    let line = String::from_utf8_lossy(&self.pending).trim().to_owned();
                    self.pending.clear();
                    // **An over-long line is discarded whole, not truncated.**
                    // A truncated line is not a rejected command, it is a
                    // *different* command: `clear confirm` cut short is `clear`,
                    // which on the sensor is the difference between erasing the
                    // soak log and being asked about it first. The sensor got
                    // this right; the other two truncated and kept going.
                    if core::mem::take(&mut self.overflowed) {
                        crate::say!("con:  line over {MAX_LINE} characters -- ignored");
                        continue;
                    }
                    return Some(line);
                }
                // Backspace, so a typo is fixable over a serial line with no
                // line editing of its own.
                0x08 | 0x7F => {
                    self.after_carriage_return = false;
                    self.pending.pop();
                }
                value if value.is_ascii_graphic() || value == b' ' => {
                    self.after_carriage_return = false;
                    match self.pending.len() < MAX_LINE {
                        true => self.pending.push(value),
                        false => self.overflowed = true,
                    }
                }
                // Control characters are not commands. Dropping them stops an
                // escape sequence from a stray arrow key entering a word.
                _ => {}
            }
        }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self::new()
    }
}

// --- the command table ------------------------------------------------------

/// One console command: what to type, what it does, and what runs.
///
/// **A table rather than a match arm, so `help` cannot drift from the truth.**
/// All three consoles kept help as a hand-written block of prints sitting above
/// the match that actually dispatches, and all three had drifted — commands with
/// no help, help for spellings that were never accepted, and aliases documented
/// on one device and not the other.
///
/// `Context` is whatever the device's commands need to touch. It is a type
/// parameter rather than a trait so a device can pass exactly its own state
/// without this crate knowing anything about it.
pub struct Command<Context> {
    /// The word typed to reach it.
    pub word: &'static str,
    /// Other spellings that reach the same command, shown in `help`.
    pub aliases: &'static [&'static str],
    /// Arguments, in the form `help` should show them: `"[bps]"`, `"on|off"`.
    pub usage: &'static str,
    /// One line. Two if the second is a warning.
    pub help: &'static str,
    /// The rest of the line after the command word, untrimmed of inner spaces
    /// so a command taking free text gets it intact.
    pub run: fn(&mut Context, &str),
    /// Whether this command can be used right now.
    ///
    /// **So one wide list can be narrowed per device, or per mode.** A command
    /// that is switched off is not the same as one that does not exist: it stays
    /// in the table, stays out of `help`, and `dispatch` says *why* it did
    /// nothing rather than reporting an unknown word. "Not available here" sends
    /// somebody to the right question; "unknown command" sends them to a typo
    /// they did not make.
    ///
    /// Takes the context, so the answer can depend on runtime state — a
    /// receiver that is powered down, a build without a radio, a bench mode.
    /// Default [`always`].
    pub enabled: fn(&Context) -> bool,
}

/// The default for [`Command::enabled`].
pub fn always<Context>(_: &Context) -> bool {
    true
}

/// For [`Command::when`], when a command is compiled in but never usable here.
pub fn never<Context>(_: &Context) -> bool {
    false
}

impl<Context> Command<Context> {
    fn matches(&self, word: &str) -> bool {
        self.word == word || self.aliases.contains(&word)
    }

    /// Narrow when this command is available.
    ///
    /// ```ignore
    /// terminal::rate_command().when(|context| context.receiver_powered)
    /// ```
    pub fn when(mut self, predicate: fn(&Context) -> bool) -> Self {
        self.enabled = predicate;
        self
    }

    /// Keep the command in the table and in the source, but switch it off.
    pub fn disabled(self) -> Self {
        self.when(never)
    }
}

/// Run whichever command the line names.
///
/// **`help` and `?` are handled here rather than being table entries**, because
/// a help command needs the table it is listed in, and a table cannot contain
/// something that borrows it. Listing it is [`print_help`]'s job.
///
/// Returns false when nothing matched, so a caller part-way through converting
/// its commands can fall through to its own match. A blank line matches nothing
/// and is not an error.
pub fn dispatch<Context>(
    line: &str,
    context: &mut Context,
    table: &[Command<Context>],
) -> bool {
    dispatch_with(line, context, table, &[])
}

/// [`dispatch`], for a device part-way through moving its commands into the
/// table. `extra` is only used for `help`, so one block prints rather than two.
pub fn dispatch_with<Context>(
    line: &str,
    context: &mut Context,
    table: &[Command<Context>],
    extra: &[(&str, &str)],
) -> bool {
    let line = line.trim();
    if line.is_empty() {
        return false;
    }
    let (word, rest) = match line.split_once(char::is_whitespace) {
        Some((word, rest)) => (word, rest.trim()),
        None => (line, ""),
    };
    if word == "help" || word == "?" {
        print_help_with(context, table, extra);
        return true;
    }
    let Some(entry) = table.iter().find(|entry| entry.matches(word)) else {
        return false;
    };
    if !(entry.enabled)(context) {
        crate::say!("{word}: not available on this device right now");
        return true;
    }
    (entry.run)(context, rest);
    true
}

/// Render a command table as help, aligned.
///
/// The column width is measured rather than assumed, so adding a long command
/// does not silently push one line out of line with the rest.
///
/// **`extra` is for commands a device has not moved into its table yet.** It
/// exists so a partial conversion still prints one help block instead of two,
/// and it should shrink to nothing.
pub fn print_help_with<Context>(
    context: &Context,
    table: &[Command<Context>],
    extra: &[(&str, &str)],
) {
    let call_of = |word: &str, usage: &str| match usage.is_empty() {
        true => word.to_owned(),
        false => format!("{word} {usage}"),
    };
    let usable = || table.iter().filter(|entry| (entry.enabled)(context));
    // **Capped, because one long usage line should not indent every other.**
    // `espnow [channel <n> [confirm] | power <min> <max> | power reset]` is 64
    // characters, and measuring the widest entry pushed *every* help text to
    // column 68 -- off the right of a phone and most of the way off a web page,
    // which reads as a command list with no descriptions at all rather than as
    // a wide one.
    //
    // Past the cap a command puts its description on the next line instead, so
    // the long ones cost a line and the short ones stay in two columns.
    const WIDEST: usize = 28;
    let width = usable()
        .map(|entry| call_of(entry.word, entry.usage).len())
        .chain(extra.iter().map(|(call, _)| call.len()))
        .filter(|len| *len <= WIDEST)
        .max()
        .unwrap_or(0)
        .max(12);

    // One line or two, depending on whether the call fits the column.
    let describe = |call: String, help: &str| match call.len() > width {
        true => {
            crate::say!("  {call}");
            crate::say!("  {:<width$}  {help}", "");
        }
        false => crate::say!("  {:<width$}  {help}", call),
    };

    crate::say!("commands:");
    crate::say!("  {:<width$}  this", "help");
    for entry in usable() {
        describe(call_of(entry.word, entry.usage), entry.help);
        if !entry.aliases.is_empty() {
            crate::say!("  {:<width$}  also: {}", "", entry.aliases.join(", "));
        }
    }
    for (call, help) in extra {
        describe((*call).to_owned(), help);
    }
}

/// [`print_help_with`], for a device whose commands are all in its table.
pub fn print_help<Context>(context: &Context, table: &[Command<Context>]) {
    print_help_with(context, table, &[]);
}

// --- what a device's console context has to expose --------------------------
//
// Separate traits rather than one with optional accessors, so a device that has
// no clock simply cannot register `datetime` -- a compile error rather than a
// command that silently does nothing. A project's own commands follow the same
// pattern in its own crates: moisture's `rate`, which needs a 433 radio, lives
// in its `ook433` beside the radio it sets.

/// A context that can reach this device's clock.
pub trait HasClock {
    fn clock(&mut self) -> &mut dyn Clock;
}

/// Both halves of a restore, borrowed together.
///
/// Two fields rather than two calls because the state machine and the store are
/// mutated in the same breath, and a device cannot hand out two `&mut self`
/// borrows. Returning a struct of disjoint field borrows is the way through.
pub struct Restoring<'a> {
    pub store: &'a mut dyn Store,
    pub state: &'a mut Restore,
}

impl Restoring<'_> {
    /// Feed one line to a restore in progress, and hear whether it was taken.
    ///
    /// By value, so the two borrows move out together — `state.line(line,
    /// store)` on a live `Restoring` would be borrowing one field while moving
    /// the other.
    pub fn line(self, line: &str) -> bool {
        self.state.line(line, self.store)
    }
}

/// A context that can reach this device's durable state.
pub trait HasStore {
    fn restoring(&mut self) -> Restoring<'_>;
}

// --- the commands every device gets ------------------------------------------
//
// Constructors rather than constants, because each is generic over the device's
// own context type and a `const` cannot be. Building the table costs a handful
// of struct literals once per typed line, which is not a hot path by any
// measure.

fn run_datetime<C: HasClock>(context: &mut C, rest: &str) {
    datetime_on(rest, context.clock());
}

/// Read or set the wall clock. See [`datetime`].
/// Restart this device.
///
/// **Shared because no board on this bench can be power-cycled.** Both the panel
/// and the relay sit on IO shields that hold them up through a USB VBUS cut:
/// `uhubctl` switches the port, the device re-enumerates, and the firmware's own
/// counters keep climbing. Without this there is no remote restart at all -- and
/// once a relay is up a tree, "climb down and unplug it" is the alternative.
///
/// Not the same as a cold boot: RTC memory and anything the clock keeps in it
/// survive. Where that matters, say so at the call site.
pub fn reboot_command<C>() -> Command<C> {
    Command {
        word: "reboot",
        aliases: &["restart"],
        usage: "",
        help: "restart this device -- it cannot be power-cycled remotely",
        run: |_, _| {
            crate::say!("sys:  restarting -- the console will drop for a few seconds");
            // Let the line clear the buffer before the world ends.
            esp_idf_hal::delay::FreeRtos::delay_ms(200);
            // SAFETY: an IDF call that does not return.
            unsafe { esp_idf_hal::sys::esp_restart() };
        },
        enabled: always,
    }
}

pub fn datetime_command<C: HasClock>() -> Command<C> {
    Command {
        word: "datetime",
        aliases: &["date"],
        usage: "[[[[YYYY]MM]DD]HHMM]",
        help: "read the clock, or set it",
        run: run_datetime::<C>,
        enabled: always,
    }
}

fn run_backup<C: HasStore>(context: &mut C, rest: &str) {
    let wanted: Vec<&str> = rest.split_whitespace().collect();
    backup(context.restoring().store, &wanted);
}

/// Write everything this device stores, for a host to keep.
///
/// **`backup`, not `dump all`.** A `dump` prints one thing for a person to read;
/// this writes the whole store for a machine to keep. Two different jobs deserve
/// two different words, and the one that guards against losing everything should
/// not read like a variation of the one that prints a table.
pub fn backup_command<C: HasStore>() -> Command<C> {
    Command {
        word: "backup",
        aliases: &[],
        usage: "[file ...]",
        help: "write the named files, or all of them, for a host to keep",
        run: run_backup::<C>,
        enabled: always,
    }
}

fn run_restore<C: HasStore>(context: &mut C, _rest: &str) {
    context.restoring().state.arm();
}

/// Take a backup back.
pub fn restore_command<C: HasStore>() -> Command<C> {
    Command {
        word: "restore",
        aliases: &[],
        usage: "",
        help: "read a backup back in -- every line is data until a blank one",
        run: run_restore::<C>,
        enabled: always,
    }
}

fn run_store<C: HasStore>(context: &mut C, _rest: &str) {
    let restoring = context.restoring();
    match restoring.store.usage() {
        Some((used, total)) => {
            let percent = if total == 0 { 0 } else { used * 100 / total };
            crate::say!("store: {used} of {total} bytes used ({percent}%)");
        }
        None => crate::say!("store: occupancy unknown on this device"),
    }
    let names = restoring.store.names();
    for name in &names {
        let when = match restoring.store.written(name) {
            // Rendered by the same formatter the rest of the console uses, so a
            // file's age reads like every other time on the device.
            Some(seconds) if clock::is_set(seconds) => format!("  {}", clock::Timestamp(seconds)),
            _ => String::new(),
        };
        match restoring.store.size(name) {
            Some(size) => crate::say!("       {name:<24} {size:>7} bytes{when}"),
            None => crate::say!("       {name:<24} UNREADABLE"),
        }
    }
    if names.is_empty() {
        crate::say!("       the listing works and the store is empty");
    }
}

/// What is in the store, and how full it is.
pub fn store_command<C: HasStore>() -> Command<C> {
    Command {
        word: "store",
        aliases: &["files"],
        usage: "",
        help: "what is stored here, and how much room is left",
        run: run_store::<C>,
        enabled: always,
    }
}

// --- datetime ---------------------------------------------------------------

/// What [`datetime`] needs from a device's clock.
///
/// A trait rather than three function pointers because a device implements it
/// once on a zero-sized type and the calls inline away to the same code the
/// hand-written command had.
pub trait Clock {
    /// Seconds since 1970, however this device counts an unset clock.
    fn now(&self) -> u32;
    /// Whether a real time has been set.
    fn is_set(&self) -> bool;
    /// Take a time, and persist it however this device does that.
    fn set(&mut self, epoch: u32);
    /// Anything else worth saying when the time is read.
    ///
    /// The panel prints how the last boot reconstructed its outage, because a
    /// clock that looks wrong reads very differently depending on whether the
    /// gap was measured or assumed — and that is invisible from the time alone.
    /// Nothing else has anything to add, hence the default.
    fn note(&self) {}
}

/// `datetime` with no argument reads, with one sets.
///
/// The format it prints is the format it accepts, so what you see can be typed
/// straight back. Truncated forms fill in from the device's own idea of today:
/// `1435`, `171435`, `08171435`, `202608171435`.
///
/// **It says when the date was guessed.** With the clock unset there is no
/// "today" to fall back on, so a bare `HHMM` lands on [`clock::VALID_FROM`] —
/// readings filed under the wrong date, silently, unless this says so.
pub fn datetime_on(rest: &str, device: &mut dyn Clock) {
    if rest.is_empty() {
        if device.is_set() {
            crate::say!("time: {}", clock::Timestamp(device.now()));
            device.note();
        } else {
            crate::say!("time: NOT SET");
            crate::say!("      datetime 1435, or 171435, or 2026-08-17 14:35:00,");
            crate::say!("      or wait to be told by a peer");
        }
        return;
    }

    let guessed = !device.is_set() && rest.chars().filter(|c| c.is_ascii_digit()).count() <= 4;
    match clock::parse(rest, device.now()) {
        Some(epoch) => {
            device.set(epoch);
            crate::say!("time: {}", clock::Timestamp(device.now()));
            if guessed {
                crate::say!("      date assumed -- give DDHHMM or MMDDHHMM to set it");
            }
        }
        None => {
            crate::say!("time: want [[[YYYY]MM]DD]HHMM -- 1435, 171435, 08171435,");
            crate::say!("      202608171435, or the full 2026-08-17 14:35:00");
        }
    }
}
