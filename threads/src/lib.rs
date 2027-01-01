//! garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License
//!
//! **Starting a thread**: how urgent it is and how much stack it gets belong to it, so a project keeps
//! them in one table of [`Thread`]s where they can be compared. Chips with one core run the most
//! urgent thread that has something to do, always.
//!
//! What one thread has to say to another goes through garden's `channels` or a lock, never through the
//! standard library's channel.
//!
//! Grown in lab_thermometer, moved here for plane_radar.

use std::ffi::CStr;

use esp_idf_hal::sys;
use esp_idf_hal::task::thread::ThreadSpawnConfiguration;

pub struct Thread {
    /// At most 15 characters, FreeRTOS' limit.
    pub name: &'static CStr,
    /// 1 is the main loop's; ESP-IDF's web server has 5, its network 18 to 23.
    pub priority: u8,
    pub stack_bytes: usize,
}

/// Start a thread that stays. **None of them should end and be made anew**: each that ended was
/// measured to leave some 200 bytes behind, and a new one every second would use up the memory in
/// minutes.
///
/// `impl FnOnce() + Send + 'static`: something that can be called once, may be moved to another
/// thread, and borrows nothing that could be gone while it runs.
pub fn start(thread: &Thread, body: impl FnOnce() + Send + 'static) -> Result<(), String> {
    // ESP-IDF takes these for the next threads made, until they are set again.
    let configuration = ThreadSpawnConfiguration {
        name: Some(thread.name),
        stack_size: thread.stack_bytes,
        priority: thread.priority,
        ..Default::default()
    };
    let name = thread.name.to_string_lossy();
    if let Err(error) = configuration.set() {
        return Err(format!("the thread {name} was not set up: {error}"));
    }
    let made = std::thread::Builder::new().stack_size(thread.stack_bytes).spawn(body);
    let _ = ThreadSpawnConfiguration::default().set();
    match made {
        Ok(_) => Ok(()),
        Err(error) => Err(format!("the thread {name} did not start: {error}")),
    }
}

/// How many bytes of its stack the calling thread has never used.
pub fn unused_stack() -> usize {
    // SAFETY: null stands for the thread that asks; the call looks for the first byte that was
    // ever written.
    unsafe { sys::uxTaskGetStackHighWaterMark(core::ptr::null_mut()) as usize }
}
