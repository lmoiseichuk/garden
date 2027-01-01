//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Non-volatile storage — thin, safe-ish wrappers over ESP-IDF's `nvs_*` API.
//!
//! **Four devices had written this, four different ways.** The large sensor had
//! a real type that closed its handle on drop; the panel, the gate and the
//! relay each called the raw FFI inline, and the relay's copy lived in its
//! radio module because that is where it was first needed. The calls are
//! identical; what differed was whether anybody remembered to close the handle
//! on the early-return path, and that is not a thing to leave to memory in four
//! places.
//!
//! ## What a handle is, and why it is a type here
//!
//! `nvs_open` hands back an integer, and `nvs_close` takes it back. Nothing in C
//! ties the two together, so every early return between them is a leak — and the
//! read paths are *full* of early returns, because "this key has never been
//! written" is an ordinary first-boot state rather than an error.
//!
//! [`Namespace`] closes in `Drop`, which is Rust's answer to exactly that: the
//! close is attached to the value going out of scope, so it happens on the
//! success path, the error path, and the path somebody adds next year without
//! reading this comment.
//!
//! ## Used directly rather than through `esp-idf-svc`
//!
//! The pleasanter wrapper links the radio stacks behind it, which is a large
//! amount of flash for a device that wants to read four bytes.
//!
//! ## The rule this crate cannot enforce
//!
//! **Nothing here may be called when a battery device's pack is below its hard
//! stop.** A flash write in brownout territory is how NVS gets corrupted, and it
//! is the reason the large sensor reads its pack before anything else. That
//! ordering is the caller's job; this crate only provides the writes it has to
//! be kept away from.

use core::ffi::{c_void, CStr};

use esp_idf_hal::sys::{self, esp_err_t, nvs_handle_t, EspError, ESP_OK};

/// Turn an `esp_err_t` into a `Result`.
///
/// **Not only for NVS.** Every ESP-IDF call returns one of these, so this is the
/// general converter and several callers use it for `esp_pm_configure` and the
/// like. `EspError::from_non_zero` takes a `NonZeroI32`, which puts "an error is
/// never `ESP_OK`" in the type rather than in a convention somebody has to hold.
pub fn check(err: esp_err_t) -> Result<(), EspError> {
    match core::num::NonZeroI32::new(err) {
        None => Ok(()),
        Some(code) => Err(EspError::from_non_zero(code)),
    }
}

/// Initialise NVS if it has not been already.
///
/// Idempotent, and safe to call from anywhere that needs NVS *readable* without
/// wanting a namespace open. That matters because several NVS calls —
/// `nvs_get_stats` among them — fail with `NOT_INITIALIZED` rather than doing
/// anything, and a caller that treats the failure as "zero" reports a full
/// partition when the truth is "nobody has opened it yet".
///
/// **The erase-and-retry is the standard recovery.** A partition from an older
/// layout, or one filled by a previous firmware, reports no free pages and stays
/// unusable until it is wiped. This returns `Ok` after wiping: the stored values
/// are gone, which every caller here already handles as "never written".
///
/// **Returns whether it had to erase.** It says nothing on the console itself —
/// the device vocabulary (`set:`, `fwd:`) belongs to the caller, and this crate
/// has no idea which device it is on — but a wipe means every stored setting is
/// now gone, and a device that comes back at its defaults should be able to say
/// why rather than leaving somebody to wonder.
pub fn ensure_init() -> Result<bool, EspError> {
    // SAFETY: plain IDF calls with no arguments, safe to repeat.
    unsafe {
        // Quieten the driver's own DEBUG chatter, which the CI sdkconfig
        // enables. Left on it prints a line per get, which interleaves into any
        // table being dumped and adds a console write per row at a moment when
        // there may be no host draining the FIFO.
        sys::esp_log_level_set(
            c"nvs".as_ptr(),
            sys::esp_log_level_t_ESP_LOG_WARN,
        );

        let first = sys::nvs_flash_init();
        match first {
            sys::ESP_ERR_NVS_NO_FREE_PAGES | sys::ESP_ERR_NVS_NEW_VERSION_FOUND => {
                check(sys::nvs_flash_erase())?;
                check(sys::nvs_flash_init())?;
                Ok(true)
            }
            other => {
                check(other)?;
                Ok(false)
            }
        }
    }
}

/// How a namespace was opened.
///
/// **Read-only is not a tidiness flag.** Opening for write on a partition with
/// no free pages fails where a read would have succeeded, so a device that only
/// ever reads a value — the relay reading its stored transmit rung at boot —
/// should say so and keep working on a full partition.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

/// An open NVS namespace. Closes itself on drop.
pub struct Namespace {
    handle: nvs_handle_t,
    access: Access,
}

impl Namespace {
    /// Initialise NVS if needed, then open `name` for reading and writing.
    ///
    /// **A `&CStr`, so the terminator is the type's problem rather than the
    /// caller's.** These names go straight to a C API. They were `&[u8]` with a
    /// doc note asking for a visible `\0`, and the note was not enough: a key
    /// written `b"ap_pass"` compiled, and the C side then read past the end of
    /// the slice until it met a stray zero -- reporting
    /// `ESP_ERR_NVS_KEY_TOO_LONG` for a seven-character key, and returning
    /// "absent" for a read that never asked for the right name. Write these as
    /// `c"gate"`.
    pub fn open(name: &CStr) -> Result<Self, EspError> {
        Self::open_with(name, Access::ReadWrite)
    }

    /// Initialise NVS if needed, then open `name` for reading only.
    pub fn open_readonly(name: &CStr) -> Result<Self, EspError> {
        Self::open_with(name, Access::ReadOnly)
    }

    fn open_with(name: &CStr, access: Access) -> Result<Self, EspError> {
        let mode = match access {
            Access::ReadOnly => sys::nvs_open_mode_t_NVS_READONLY,
            Access::ReadWrite => sys::nvs_open_mode_t_NVS_READWRITE,
        };
        // SAFETY: `name` is NUL-terminated by the caller's contract, and the
        // handle is only used while this value is alive.
        unsafe {
            // The erase flag is the caller's business, not this path's: opening
            // a namespace on a freshly wiped partition is a normal first boot.
            let _erased = ensure_init()?;
            let mut handle: nvs_handle_t = 0;
            check(sys::nvs_open(
                name.as_ptr(),
                mode,
                &mut handle,
            ))?;
            Ok(Self { handle, access })
        }
    }

    /// Read a `u32`, or `None` if the key is absent.
    ///
    /// Absent is deliberately not an error: "this device has never been
    /// calibrated" and "this log has never been written" are both ordinary
    /// first-boot states, and both are expressed as `None`.
    pub fn get_u32(&self, key: &CStr) -> Option<u32> {
        let mut value = 0u32;
        // SAFETY: a `u32` out-parameter that lives for
        // the call.
        let err =
            unsafe { sys::nvs_get_u32(self.handle, key.as_ptr(), &mut value) };
        match err {
            ESP_OK => Some(value),
            _ => None,
        }
    }

    /// Read a `u8`, or `None` if the key is absent.
    ///
    /// What Arduino's `Preferences` keep a yes or no as, and so what a firmware
    /// needs that takes over the settings of one written with them.
    pub fn get_u8(&self, key: &CStr) -> Option<u8> {
        let mut value = 0u8;
        // SAFETY: a `u8` out-parameter that lives for the call.
        let err = unsafe { sys::nvs_get_u8(self.handle, key.as_ptr(), &mut value) };
        match err {
            ESP_OK => Some(value),
            _ => None,
        }
    }

    /// Stage a `u32`. Not durable until [`commit`](Self::commit).
    pub fn set_u32(&self, key: &CStr, value: u32) -> Result<(), EspError> {
        self.writable()?;
        // SAFETY: the value is copied by the call.
        check(unsafe { sys::nvs_set_u32(self.handle, key.as_ptr(), value) })
    }

    /// Read a blob, or `None` if it is absent, empty, or longer than `maximum`.
    ///
    /// **`maximum` is the caller's, not this crate's.** NVS survives a reflash,
    /// so a blob written by a different firmware — or corrupted outright —
    /// outlives the code that wrote it, and the only device that knows how big
    /// its own settings can legitimately be is the one that wrote them.
    pub fn get_blob(&self, key: &CStr, maximum: usize) -> Option<Vec<u8>> {
        // SAFETY: the first call passes a null data pointer,
        // which is how `nvs_get_blob` is asked for the size alone.
        unsafe {
            let mut length: usize = 0;
            let sized = sys::nvs_get_blob(
                self.handle,
                key.as_ptr(),
                core::ptr::null_mut(),
                &mut length,
            );
            if sized != ESP_OK || length == 0 || length > maximum {
                return None;
            }
            let mut bytes = vec![0u8; length];
            let got = sys::nvs_get_blob(
                self.handle,
                key.as_ptr(),
                bytes.as_mut_ptr() as *mut c_void,
                &mut length,
            );
            if got != ESP_OK {
                return None;
            }
            // The second call writes the length it actually used, which is what
            // the buffer should be trimmed to rather than what was asked for.
            bytes.truncate(length);
            Some(bytes)
        }
    }

    /// Stage a blob. Not durable until [`commit`](Self::commit).
    pub fn set_blob(&self, key: &CStr, bytes: &[u8]) -> Result<(), EspError> {
        self.writable()?;
        // SAFETY: the bytes are copied by the call and need
        // only live for its duration.
        check(unsafe {
            sys::nvs_set_blob(
                self.handle,
                key.as_ptr(),
                bytes.as_ptr() as *const c_void,
                bytes.len(),
            )
        })
    }

    /// Stage the removal of a key. Not durable until [`commit`](Self::commit).
    ///
    /// **A key that is not there is success**, for the same reason a missing
    /// key reads as `None` rather than an error: what a caller means by this is
    /// "make sure nothing is stored under that name", and a key that was never
    /// written already satisfies it. The driver reports that case as
    /// `ESP_ERR_NVS_NOT_FOUND`, which is folded into `Ok` here so no caller has
    /// to know the code.
    pub fn erase_key(&self, key: &CStr) -> Result<(), EspError> {
        self.writable()?;
        // SAFETY: a plain call on a handle this value owns; the key is read for
        // the duration of the call only.
        let err = unsafe { sys::nvs_erase_key(self.handle, key.as_ptr()) };
        match err {
            sys::ESP_ERR_NVS_NOT_FOUND => Ok(()),
            other => check(other),
        }
    }

    /// Erase everything in the namespace. Not durable until [`commit`](Self::commit).
    pub fn erase_all(&self) -> Result<(), EspError> {
        self.writable()?;
        // SAFETY: a plain call on a handle this value owns.
        check(unsafe { sys::nvs_erase_all(self.handle) })
    }

    /// Make pending writes durable.
    ///
    /// Writes are not visible to a later boot until this returns, so a setup
    /// interrupted between a `set_` and here leaves NVS untouched — which is why
    /// a caller writing several related keys should write all of them before
    /// committing any. A half-written calibration would pass its generation
    /// check and map every later reading through one real endpoint and one stale
    /// one.
    pub fn commit(&self) -> Result<(), EspError> {
        self.writable()?;
        // SAFETY: a plain call on a handle this value owns.
        check(unsafe { sys::nvs_commit(self.handle) })
    }

    /// Guard the write path, so a read-only handle fails here rather than in the
    /// driver with an error the caller has to look up.
    fn writable(&self) -> Result<(), EspError> {
        match self.access {
            Access::ReadWrite => Ok(()),
            Access::ReadOnly => Err(EspError::from_non_zero(
                // `unwrap` on a compile-time non-zero constant: the alternative
                // is a `const` block for a value that is plainly not zero.
                core::num::NonZeroI32::new(sys::ESP_ERR_NVS_READ_ONLY).unwrap(),
            )),
        }
    }
}

impl Drop for Namespace {
    fn drop(&mut self) {
        // SAFETY: the handle came from `nvs_open` and is closed exactly once,
        // because `Namespace` is not `Clone` and owns it.
        unsafe { sys::nvs_close(self.handle) };
    }
}

/// Read one `u32` without holding a namespace open.
///
/// For the call sites that want a single value and nothing else — a stored
/// transmit rung at boot, a saved epoch. Opens read-only, so it still answers on
/// a partition too full to write.
pub fn get_u32(namespace: &CStr, key: &CStr) -> Option<u32> {
    Namespace::open_readonly(namespace).ok()?.get_u32(key)
}

/// Write one `u32` and commit it.
///
/// Returns whether it reached flash. A caller that cannot do anything useful
/// about a failure may ignore it; one that can should say so on its console,
/// because a setting silently not saved is the failure that gets found months
/// later by a reboot.
pub fn set_u32(namespace: &CStr, key: &CStr, value: u32) -> bool {
    let Ok(nvs) = Namespace::open(namespace) else {
        return false;
    };
    if nvs.set_u32(key, value).is_err() {
        return false;
    }
    nvs.commit().is_ok()
}
