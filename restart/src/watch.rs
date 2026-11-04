//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! Watching one task: the IDF's task watchdog, armed at run time for the task
//! that asks, with a restart when that task stops checking in.
//!
//! ## What the IDF already runs, and why it watched nothing that mattered
//!
//! With `CONFIG_ESP_TASK_WDT_INIT=y` and the defaults around it -- as the relay
//! has them -- the IDF starts the task watchdog before `main`, watching only
//! the idle task, with a five-second timeout and, with
//! `CONFIG_ESP_TASK_WDT_PANIC` unset, a printed warning as its only action.
//! The idle task runs whenever nothing else wants the CPU, so a main task
//! blocked forever inside a driver call leaves it running happily, and the
//! watchdog never has anything to say.
//!
//! [`Watch::this_task`] reconfigures that same watchdog through esp-idf-hal's
//! own driver -- a longer timeout, and a panic (and so a restart) when it fires
//! -- and subscribes the calling task to it. **No sdkconfig change is needed**:
//! with the watchdog already started by the IDF, the driver calls
//! `esp_task_wdt_reconfigure` rather than `esp_task_wdt_init`. And none should
//! be made: esp-idf-sys does not regenerate its sdkconfig when
//! `sdkconfig.defaults` changes (see CLAUDE.md), so a change there could
//! silently not take.
//!
//! **The idle task stays watched, under the new timeout and with the panic.**
//! The configuration is the watchdog's, not one task's: a task that starves the
//! idle task for the whole timeout now restarts the board instead of printing.
//!
//! ## What it counts by
//!
//! **The crystal, not the core clock.** On the C3 under IDF v5.3.4 the task
//! watchdog is timer group 0's watchdog, and its default clock source is the
//! XTAL (`MWDT_CLK_SRC_DEFAULT` in `soc/esp32c3/include/soc/clk_tree_defs.h`).
//! So a device that drops its core to 10 or 20 MHz to listen does not stretch
//! the timeout: two minutes is two minutes at any clock.
//!
//! ## Deep sleep
//!
//! Deep sleep powers the timer group down with the rest of the digital domain,
//! so the watchdog simply stops, and the wake is a fresh boot: the IDF starts
//! the watchdog again at its sdkconfig settings, and the device arms its watch
//! again where it always does. **Nothing has to be unsubscribed first.**

use std::time::Duration;

use esp_idf_hal::cpu::Core;
use esp_idf_hal::sys::EspError;
use esp_idf_hal::task::watchdog::{TWDTConfig, TWDTDriver, WatchdogSubscription, TWDT};

/// The calling task, watched: it has to [`Watch::feed`] at least once per
/// timeout, or the board panics and restarts with reset reason `TASK_WDT`.
///
/// **A `Watch` exists whether or not the watchdog could be armed**, so that a
/// device holds one plain value and feeds it, and the one decision -- what to
/// do when the IDF refuses -- is made here once rather than in every `main`.
pub struct Watch {
    /// esp-idf-hal's handle on this task's place in the watchdog's list, or
    /// `None` when the watchdog could not be armed. Dropping the handle would
    /// take the task off the list again, so it is kept for as long as the task
    /// should be watched -- for a main loop, for ever.
    subscription: Option<WatchdogSubscription<'static>>,
    /// Set the first time a feed fails, so a failure is said once rather than
    /// on every pass of a loop that runs every second.
    feed_failed: bool,
}

impl Watch {
    /// Arm the watchdog for the calling task, restarting the board if that task
    /// goes `timeout` without a [`Watch::feed`] -- and say on the console
    /// which it is, watched or not.
    ///
    /// Takes the `TWDT` peripheral -- `peripherals.twdt` -- because esp-idf-hal
    /// models the watchdog as a peripheral that only one driver may own, which
    /// is how it stops two parts of a firmware configuring it differently.
    ///
    /// **Call it from the main task, just before its loop**: that is what it
    /// is for, and what its console line says. Arming it any earlier would
    /// time the start-up against a loop the start-up is not in.
    ///
    /// ## Never fails
    ///
    /// **A device that cannot arm its watchdog still runs, unwatched**, and
    /// says so here once. A firmware that runs unwatched is better than one
    /// that refuses to start, and a panic at this point would be a boot loop --
    /// the very thing the watchdog is meant to end. So this returns a `Watch`
    /// either way, and [`Watch::feed`] on one that was not armed does nothing.
    pub fn this_task(twdt: TWDT<'static>, timeout: Duration) -> Watch {
        let subscription = match arm(twdt, timeout) {
            Ok(subscription) => {
                println!(
                    "wdt:  main loop watched -- a pass that takes over {} s restarts the board",
                    timeout.as_secs()
                );
                Some(subscription)
            }
            Err(e) => {
                println!("wdt:  NOT armed ({e}) -- the main loop runs unwatched");
                None
            }
        };
        Watch { subscription, feed_failed: false }
    }

    /// Tell the watchdog this task is still coming round.
    ///
    /// **From the watched task only**: `esp_task_wdt_reset` resets the entry of
    /// whichever task calls it, so a feed from another thread would be a
    /// failure, not a feed.
    pub fn feed(&mut self) {
        // A guard clause: nothing to feed when the watchdog was never armed --
        // `this_task` said so at boot, and there is nothing more to do now.
        //
        // Matching on `&mut self.subscription`, a mutable reference to the
        // `Option`, gives a mutable reference to what is inside it, so
        // `subscription` borrows the handle -- feeding needs `&mut` -- without
        // moving it out of `self`.
        let subscription = match &mut self.subscription {
            Some(subscription) => subscription,
            None => return,
        };
        match subscription.feed() {
            Ok(()) => {}
            // It can fail only if the watchdog, or this task's place on its
            // list, has gone -- and `this_task` made sure of both. Said once,
            // because if it ever happens the watch is not working, and that is
            // worth knowing -- but not once a second.
            Err(e) => {
                if !self.feed_failed {
                    println!("wdt:  feeding the watchdog failed ({e}) -- this loop may not be watched");
                }
                self.feed_failed = true;
            }
        }
    }
}

/// Reconfigure the running watchdog and subscribe the calling task to it --
/// the half of [`Watch::this_task`] that can fail, kept apart so `?` can carry
/// either refusal back in one line.
///
/// ## Why the driver is leaked
///
/// `TWDTDriver::watch_current_task` borrows the driver for as long as the
/// subscription it returns is alive -- the `'_` in its signature -- so the
/// driver must outlive the subscription. Holding both in [`Watch`] would make
/// it borrow from itself, which safe Rust does not allow.
///
/// `Box::leak` is the plain way out for a value meant to last as long as the
/// program: it moves the driver onto the heap and hands back a reference with
/// the `'static` lifetime, never to be freed. A few bytes, once a boot. The
/// subscription borrowed from it is then `'static` too, and `Watch` can own it
/// outright. Never dropping the driver also means never asking the IDF to tear
/// the watchdog down.
fn arm(twdt: TWDT<'static>, timeout: Duration) -> Result<WatchdogSubscription<'static>, EspError> {
    let config = TWDTConfig {
        duration: timeout,
        panic_on_trigger: true,
        // The idle task stays watched, as the IDF had it. `into()` turns one
        // `Core` into a set holding just that core: the `enumset` crate
        // esp-idf-hal uses provides that conversion.
        subscribed_idle_tasks: Core::Core0.into(),
    };
    // `?` returns the error to the caller at once if the IDF refused.
    let driver = TWDTDriver::new(twdt, &config)?;
    let driver: &'static mut TWDTDriver<'static> = Box::leak(Box::new(driver));
    driver.watch_current_task()
}
