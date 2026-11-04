//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! The access point's name and password.
//!
//! **The password is generated at boot and not kept.** A panel that ships with
//! a printed password has one password for its whole life, shared by everyone
//! who has ever stood in front of it; a panel that generates one per boot has a
//! secret that expires when the power does. That is only tolerable because the
//! QR carries it — nobody has to read, remember or type a random string, so
//! there is no cost to it being random.
//!
//! A password that *should* survive a reboot has to be set deliberately, and is
//! then kept in NVS. That is the case for somebody who wants their phone to
//! rejoin without a scan.
//!
//! The SSID is kept in NVS whenever it is set, because a network's name is not
//! a secret and changing it is a decision rather than a session.

use core::ffi::CStr;
use std::sync::{Mutex, OnceLock};

const SSID_KEY: &CStr = c"ap_ssid";
const PASSWORD_KEY: &CStr = c"ap_pass";

/// What a project calls its network, and where its devices keep the pair.
///
/// **The device says, because these are a project's values, not this crate's.**
/// They were constants while this crate lived in the moisture repository -- the
/// namespace `panel`, the name `moisture` -- and a second project using them
/// would have put its controller on the air as `moisture`, its pair in a
/// namespace named after somebody else's panel. A device names its project once,
/// in [`load`] or [`load_identified`], and everything after that reads it.
///
/// A `&'static` rather than a copy, so a device writes it as a `const` beside
/// its `main` and the three values sit together where they are chosen.
pub struct Project {
    /// The NVS namespace the name and password are kept in.
    ///
    /// **A deployed device keeps whatever it has always used.** NVS finds a key
    /// by namespace and name, so a device whose namespace changed comes up as
    /// though nothing had ever been set: a kept password forgotten, a renamed
    /// network back to its default. Moisture's panel and relay both use `panel`
    /// for that reason, though the relay is not one.
    pub namespace: &'static CStr,
    /// What the network is called when nobody has said otherwise -- see
    /// [`load`]. A device with an id in its name uses [`load_identified`] and
    /// never reaches this.
    pub default_ssid: &'static str,
    /// The word a bootstrap password is built from: `__<name>__`. See
    /// [`derived_password`].
    pub name: &'static str,
}

/// The project the device named at [`load`]. Unset until then.
///
/// A `OnceLock` because it is written once, early in `main`, and read on every
/// call after -- the same shape as the console's output sink.
static PROJECT: OnceLock<&'static Project> = OnceLock::new();

/// What the network is called if somebody brings it up before [`load`].
///
/// **Not expected to happen**, and named so that if it ever does, the phone's
/// network list says what went wrong rather than showing a plausible name.
const NOT_LOADED: &str = "credentials_not_loaded";

/// **WPA2's floor is eight characters and its ceiling is 63.** Below the floor
/// the driver refuses the config outright, and the access point then comes up
/// open or not at all — which is worth catching where a person typed it rather
/// than discovering as a radio that will not start.
pub const MINIMUM_PASSWORD: usize = 8;
pub const MAXIMUM_PASSWORD: usize = 63;
/// An SSID is at most 32 bytes on the wire.
pub const MAXIMUM_SSID: usize = 32;

/// The stored word meaning "no password".
///
/// A sentinel rather than an empty string because an empty stored value already
/// means "nothing set" -- see [`read`] -- and the two have to be told apart:
/// one brings up an open network deliberately, the other generates a password.
const OPEN: &str = "open";

/// Eight characters from an alphabet with no ambiguous glyphs.
///
/// **Eight because WPA2 has no shorter option, not because eight was chosen.**
/// `esp_wifi_set_config` rejects a shorter key outright -- the access point
/// then fails to start rather than starting weakly -- so four characters, which
/// would be nicer to read off a screen, is not something this can offer while
/// the network is encrypted. The way to get shorter than eight is
/// [`set_open`], which gets to zero.
///
/// **`0`/`O` and `1`/`l`/`I` are left out on purpose.** The QR is the intended
/// path, but the password is also printed on the glass in a monospace font, and
/// the one time somebody types it is the one time the scanner failed — which is
/// exactly the wrong moment to make them guess which character they are looking
/// at.
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
const GENERATED_LENGTH: usize = MINIMUM_PASSWORD;

pub struct Credentials {
    pub ssid: String,
    /// Empty means a deliberately open network -- see [`set_open`].
    pub password: String,
    /// Whether the password came out of NVS rather than being generated.
    ///
    /// Shown by `health` and on the page, because "this changes when the panel
    /// reboots" is the single most surprising thing about the default and the
    /// only way to find out otherwise is to reboot it.
    pub password_saved: bool,
}

/// The live pair. `None` until [`load`] runs, which is once, early in `main`.
static CURRENT: Mutex<Option<Credentials>> = Mutex::new(None);

/// The password a device uses when it has no way to show a random one.
///
/// **`__<project>__`, and it is a bootstrap rather than a secret.** The panel
/// can generate a password nobody could guess, because it has a screen to put
/// the QR on. A relay three metres up a tree cannot. Something has to be
/// known in advance there, and this is the least a person has to carry.
///
/// **Built from the project, for a device whose name carries nothing.** Tying a
/// bootstrap password to the network's name was rejected here on the grounds
/// that relays want distinct names, so it would mean a different password per
/// pole -- the thing somebody up a ladder cannot look up.
///
/// That objection does not survive the name carrying the id. If the network is
/// `relay_C3D4` then `__C3D4__` is written on the screen the person is already
/// reading to find it, and there is nothing to look up at all. See
/// [`identified`], which is what a screenless node with an id should use; this
/// remains for one that has no id to put in its name.
///
/// The security of it is not the string, it is the **button**. The access point
/// does not exist until somebody with physical access to the box presses one,
/// and it closes sixty seconds later. Guessing the password buys nothing while
/// there is no network to use it on.
///
/// And the first thing the page offers is a real password, kept in NVS, after
/// which this rule never applies to that device again. Which beats the
/// alternative it replaces: climb down, fetch a laptop, climb back up.
pub fn derived_password() -> String {
    let name = match PROJECT.get() {
        Some(project) => project.name,
        None => NOT_LOADED,
    };
    let derived = format!("__{name}__");
    // WPA2's floor still applies. `moisture` clears it comfortably, but a name
    // of three letters would not, and the failure would be at the radio.
    match derived.len() < MINIMUM_PASSWORD {
        true => format!("__{name}__{name}__"),
        false => derived,
    }
}

/// The network name and bootstrap password for a device with an id and no
/// screen -- a relay in a box up a pole.
///
/// `identified("relay", 0xA1B2C3D4)` gives `relay_C3D4` and `__C3D4__`.
///
/// **Short, because a phone's network list truncates.** The full id made a name
/// of seventeen characters, of which a person standing under the box could read
/// the first two -- so every relay looked identical in the one place the name
/// had to do its work. Four hex digits is ten characters with the prefix, and
/// three relays colliding in 65 536 is not a risk worth a longer name.
///
/// **The last four, not the first.** The leading digits of these ids are the
/// vendor's and are shared across the fleet; the trailing ones are what differ.
///
/// **The name is the instruction.** Somebody who has pulled a cover and pressed
/// the button is looking at a list of networks; the one naming the device they
/// are standing under is the one they want, and its password is that same
/// fragment in the wrapper this project uses to mean "bootstrap, not secret".
/// Nothing is carried up the ladder and nothing is looked up.
///
/// It is weaker than a random password in the obvious way: anyone who can see
/// the name can derive the password. That costs almost nothing here, because
/// **the security is the button, not the string** -- no network exists until
/// somebody with physical access presses one, and it closes sixty seconds
/// later. Guessing buys nothing while there is nothing to use it on.
///
/// The first thing the page offers is a real password kept in NVS, after which
/// this never applies to that device again.
///
/// `__ABCD__` is eight characters, which is WPA2's minimum exactly. That is the
/// floor rather than a comfortable margin, so [`FRAGMENT`] must not shrink.
pub fn identified(prefix: &str, machine_id: u32) -> (String, String) {
    let id = format!("{machine_id:08X}");
    let fragment = &id[id.len() - FRAGMENT..];
    (format!("{prefix}_{fragment}"), format!("__{fragment}__"))
}

/// How many hex digits of the id go into the name.
///
/// **Four, and it cannot go lower.** The password is this many characters plus
/// four underscores, and WPA2 refuses anything under eight -- so three digits
/// would make a password the radio rejects, at the moment somebody is standing
/// under a pole trying to join it.
pub const FRAGMENT: usize = 4;

/// Draw a password nobody chose.
///
/// **`esp_random` at boot is a real source, and that was measured rather than
/// assumed.** The IDF documents it as fully random only once the RF subsystem
/// is running, which is a good reason to be suspicious of calling it here --
/// so a throwaway build printed this draw and the panel was restarted four
/// times: `TvyCfiHF`, `AFtTYJYn`, `tJWbFqsA`, `fyoQHZzE`. The bootloader seeds
/// the generator well before `main`, and it shows.
///
/// The suspicion came first and produced a whole fix for it -- a lazy draw and
/// a mixed-in timer -- built on reboot tests where the panel had not actually
/// rebooted. See `doc/control_panel/README.md` on why it had not.
fn generate() -> String {
    let mut password = String::with_capacity(GENERATED_LENGTH);
    for _ in 0..GENERATED_LENGTH {
        // SAFETY: reads the RNG register; no arguments, no state of ours.
        let draw = unsafe { esp_idf_hal::sys::esp_random() } as usize;
        password.push(ALPHABET[draw % ALPHABET.len()] as char);
    }
    password
}

/// Read what is stored, filling in what is not.
///
/// Called once, after the radio is up so the generator is seeded. A later call
/// re-reads the store but keeps the project the first one named: the namespace
/// is where the pair lives, and moving it mid-run would split the pair across
/// two.
pub fn load(project: &'static Project) {
    let project = adopt(project);
    load_with(project.default_ssid.to_owned(), generate())
}

/// Load, defaulting to a name and password derived from the device's id.
///
/// **For a node with no screen.** A panel can generate a password nobody could
/// guess because it can put it on the glass; a relay in a box cannot, so its
/// defaults have to be derivable from something the person can see -- and what
/// they can see is the network's name. See [`identified`].
pub fn load_identified(project: &'static Project, prefix: &str, machine_id: u32) {
    adopt(project);
    let (ssid, password) = identified(prefix, machine_id);
    load_with(ssid, password)
}

/// Record the device's project, unless one is already recorded, and return the
/// one in force.
fn adopt(project: &'static Project) -> &'static Project {
    // `get_or_init` stores this one only if the lock is still empty, and hands
    // back whichever is stored either way.
    PROJECT.get_or_init(|| project)
}

fn load_with(default_ssid: String, default_password: String) {
    let stored_ssid = read(SSID_KEY);
    let stored_password = read(PASSWORD_KEY);

    let credentials = Credentials {
        ssid: stored_ssid.clone().unwrap_or(default_ssid),
        password_saved: stored_password.is_some(),
        password: match stored_password.as_deref() {
            // The sentinel becomes an empty key, which `link` reads as an open
            // network.
            Some(OPEN) => String::new(),
            Some(kept) => kept.to_owned(),
            None => default_password,
        },
    };

    match (credentials.password_saved, credentials.password.as_str()) {
        (true, "") => println!(
            "ap:   \"{}\" is OPEN -- anything in range can reach the control page",
            credentials.ssid
        ),
        (true, _) => println!("ap:   \"{}\", password kept in NVS", credentials.ssid),
        // A derived password does not change at the next boot, and saying it
        // does would send somebody up a ladder to re-read something that had
        // not moved. Told apart by shape: the derived one is wrapped in
        // underscores, which is what that wrapper is for.
        (false, drawn) if drawn.starts_with("__") && drawn.ends_with("__") => println!(
            "ap:   \"{}\" / {drawn} -- derived from this device's id",
            credentials.ssid
        ),
        (false, drawn) => println!(
            "ap:   \"{}\" / {drawn} -- generated, and it changes at the next boot",
            credentials.ssid
        ),
    }

    match CURRENT.lock() {
        Ok(mut current) => *current = Some(credentials),
        // A poisoned lock this early means a panic before the radio; there is
        // nothing to recover to.
        Err(_) => println!("ap:   FAILED to publish the credentials"),
    }
}

/// One stored string, if there is one.
///
/// **An empty stored value counts as absent.** The NVS wrapper here can write a
/// key but not remove one, so "forget the password" is written as an empty
/// blob — and a reader that took that literally would come back with a saved
/// password of zero characters, bring up an open network, and report it as
/// kept.
fn read(key: &CStr) -> Option<String> {
    let project = PROJECT.get()?;
    let namespace = nvs::Namespace::open_readonly(project.namespace).ok()?;
    let bytes = namespace.get_blob(key, MAXIMUM_PASSWORD + 1)?;
    let text = String::from_utf8(bytes).ok()?;
    match text.is_empty() {
        true => None,
        false => Some(text),
    }
}

/// Write one, or remove it by writing an empty value.
///
/// **Refused before [`load`]**, rather than written to some namespace of this
/// crate's choosing: a value kept there would never be read back, and the
/// person who set it would find it gone at the next boot.
fn write(key: &CStr, value: &str) -> Result<(), String> {
    let Some(project) = PROJECT.get() else {
        return Err("the credentials are not loaded yet".to_owned());
    };
    let namespace = nvs::Namespace::open(project.namespace).map_err(|e| format!("{e}"))?;
    namespace
        .set_blob(key, value.as_bytes())
        .map_err(|e| format!("{e}"))?;
    namespace.commit().map_err(|e| format!("{e}"))
}

/// The pair to put on the air and on the glass.
///
/// Returns owned strings rather than a guard, because every caller either
/// formats them or copies them into an IDF struct, and holding the lock across
/// a radio call is how a deadlock gets built.
pub fn get() -> (String, String) {
    let current = match CURRENT.lock() {
        Ok(current) => current,
        Err(_) => return (NOT_LOADED.to_owned(), String::new()),
    };
    let Some(credentials) = current.as_ref() else {
        // Before `load`. Answering with a name beats answering with an empty
        // SSID, which would bring up an unnamed network.
        return (NOT_LOADED.to_owned(), String::new());
    };
    (credentials.ssid.clone(), credentials.password.clone())
}

/// The network's name, for the callers that want only that.
pub fn ssid() -> String {
    match CURRENT.lock() {
        Ok(current) => match current.as_ref() {
            Some(credentials) => credentials.ssid.clone(),
            None => NOT_LOADED.to_owned(),
        },
        Err(_) => NOT_LOADED.to_owned(),
    }
}

/// Whether the password survives a reboot.
pub fn password_saved() -> bool {
    match CURRENT.lock() {
        Ok(current) => current.as_ref().is_some_and(|c| c.password_saved),
        Err(_) => false,
    }
}

/// Rename the network. Takes effect the next time the beacon goes up.
///
/// **Not immediately, and that is deliberate.** Re-applying the config restarts
/// the access point, which drops whoever is connected — including, almost
/// always, the person who just typed the new name and is waiting for a reply
/// that will now never arrive.
pub fn set_ssid(ssid: &str) -> Result<(), String> {
    let ssid = ssid.trim();
    match ssid.len() {
        0 => return Err("a network needs a name".to_owned()),
        length if length > MAXIMUM_SSID => {
            return Err(format!("at most {MAXIMUM_SSID} characters"))
        }
        _ => {}
    }
    write(SSID_KEY, ssid)?;
    match CURRENT.lock() {
        Ok(mut current) => {
            if let Some(credentials) = current.as_mut() {
                credentials.ssid = ssid.to_owned();
            }
            Ok(())
        }
        Err(_) => Err("credentials lock poisoned".to_owned()),
    }
}

/// Set a password that survives reboots, or go back to a generated one.
pub fn set_password(password: &str) -> Result<(), String> {
    let password = password.trim();
    match password.len() {
        length if length < MINIMUM_PASSWORD => {
            return Err(format!("WPA2 needs at least {MINIMUM_PASSWORD} characters"))
        }
        length if length > MAXIMUM_PASSWORD => {
            return Err(format!("at most {MAXIMUM_PASSWORD} characters"))
        }
        _ => {}
    }
    write(PASSWORD_KEY, password)?;
    match CURRENT.lock() {
        Ok(mut current) => {
            if let Some(credentials) = current.as_mut() {
                credentials.password = password.to_owned();
                credentials.password_saved = true;
            }
            Ok(())
        }
        Err(_) => Err("credentials lock poisoned".to_owned()),
    }
}

/// Keep the password that is on the glass right now.
///
/// **The one path from generated to kept that involves no typing.** A generated
/// password is deliberately never written -- see [`load`] -- so without this the
/// only way to have a password survive a reboot is to invent a different one
/// and type it, which is worse in every way than keeping the one already
/// printed and already in the QR.
pub fn keep_current() -> Result<(), String> {
    let (_, password) = get();
    // An open network has nothing to keep, and writing an empty value would
    // read back as "nothing set" and start generating again -- the opposite of
    // what was asked for.
    if password.is_empty() {
        return Err("this network is open -- there is no password to keep".to_owned());
    }
    write(PASSWORD_KEY, &password)?;
    match CURRENT.lock() {
        Ok(mut current) => {
            if let Some(credentials) = current.as_mut() {
                credentials.password_saved = true;
            }
            Ok(())
        }
        Err(_) => Err("credentials lock poisoned".to_owned()),
    }
}

/// Use the [`derived_password`] rule and keep it.
///
/// Reachable on the panel as well as the relay, because "a password I can
/// tell somebody over the phone" is a real thing to want, and because a rule
/// only one device can exercise is a rule nobody has tested.
pub fn set_derived() -> Result<(), String> {
    let derived = derived_password();
    set_password(&derived)
}

/// Run the network with no password at all.
///
/// **The only way below eight characters.** WPA2 will not take a shorter key,
/// so a network somebody can join without reading anything off the glass has to
/// be an open one. That is a real trade and it is the operator's to make: the
/// window is sixty seconds, on 5 GHz, at whatever range a garden panel has --
/// but anything in that range can reach the control page while it is open, and
/// the page can rename devices and delete history.
///
/// Stored as the word `open` rather than as an empty password, so it survives a
/// reboot and is distinguishable from "nothing set yet".
pub fn set_open() -> Result<(), String> {
    write(PASSWORD_KEY, OPEN)?;
    match CURRENT.lock() {
        Ok(mut current) => {
            if let Some(credentials) = current.as_mut() {
                credentials.password = String::new();
                credentials.password_saved = true;
            }
            Ok(())
        }
        Err(_) => Err("credentials lock poisoned".to_owned()),
    }
}

/// Forget a kept password and go back to one per boot.
///
/// The new one is drawn now rather than at the next restart, so the change is
/// visible on the glass immediately instead of at a reboot nobody connects to
/// the command they typed.
pub fn forget_password() -> Result<(), String> {
    write(PASSWORD_KEY, "")?;
    match CURRENT.lock() {
        Ok(mut current) => {
            if let Some(credentials) = current.as_mut() {
                credentials.password = generate();
                credentials.password_saved = false;
            }
            Ok(())
        }
        Err(_) => Err("credentials lock poisoned".to_owned()),
    }
}
