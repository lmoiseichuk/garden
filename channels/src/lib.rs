//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! **Channels between threads in which nobody spins**: the interface of std's `mpsc` -- `channel`,
//! `sync_channel`, `Sender`, `SyncSender`, `Receiver` and std's own error types -- built on a
//! `Mutex` and a `Condvar`. A device changes its `use` lines and nothing else:
//!
//! ```text
//! use std::sync::mpsc::{sync_channel, Receiver, SyncSender};      before
//! use channels::{sync_channel, Receiver, SyncSender};             after
//! ```
//!
//! **On an ESP32 every channel is one of these, never std's.** Which of std's would do depends on the
//! priorities of the threads at both ends and on whether the channel can fill up, and both change
//! without anybody thinking of the channel.
//!
//! ## Why not std's `mpsc`
//!
//! **std's channels wait for each other by spinning**, which is right on a desktop and wrong on a core
//! whose threads take turns by strict priority, as an ESP32's do. A message goes in two steps: the
//! sender claims a slot, then writes the message and marks the slot as written. It comes out in two
//! steps as well: the receiver claims the slot, then reads the message and marks the slot as free. Who
//! looks at a slot between the other's two steps spins until the second one is done.
//!
//! So a thread that preempts a less urgent one **on the same core**, between its two steps, spins for
//! good: the other, the only one that can take the second step, never runs again, and neither does
//! anything else that is less urgent. That happens in both directions:
//!
//! * **receiving**: the channel is empty but for the message that is being put into it;
//! * **sending** into a bounded channel: it is full but for the message that is being taken out of it.
//!
//! In std's source these are `Slot::wait_write` for the unbounded channel, which backs off into
//! `thread::yield_now`, and `start_recv` and `start_send` for the bounded one, which do not even do
//! that. ESP-IDF answers a yield with `vTaskDelay(0)`, which gives the core only to a task of the same
//! priority or a higher one.
//!
//! **The moment is a few instructions long**, so a device may run for weeks before it meets it, and then
//! it stands still like broken hardware. It was met twice in 2026: on an ESP32-P4, where the task
//! watchdog's dump named the function, and on an ESP32-C6, where a debugger did: the thread that reads
//! its sensor (priority 10) had looked while the main loop (1) was sending it a request.
//!
//! ## What is used instead
//!
//! **A `Mutex` around a queue, and a `Condvar` to wait on.** On ESP-IDF a std `Mutex` is a pthread
//! mutex, which is a FreeRTOS mutex with **priority inheritance**: a thread that finds it held blocks,
//! and lends its priority to the holder, which then finishes its few instructions in the queue, lets go
//! and drops back. The most an urgent thread waits is a less urgent one's push or pop.
//!
//! **On a chip with two cores** the mutex works the same, and the wait can be longer: the holder on the
//! other core gets the waiter's priority and no more, so whatever is more urgent than both there goes
//! first, a burst of the Wi-Fi's work for one.
//!
//! **What crosses the threads, and in what order.** A message moves only under the lock, whose take and
//! release order every access to the queue on both sides, as a lock's acquire and release do in Rust's
//! memory model. The counts read without it are [`Receiver::try_recv`]'s: `queued`, changed under the
//! lock with `Release`, and `senders`, changed without it with `AcqRel`. **`queued` is only a hint**: a
//! count a step behind costs a look, never a message. **`senders` carries the one answer the counts
//! give alone**, `Disconnected`: it is read first, with `Acquire`, and every sender's pushes happen
//! before its count goes down, with `Release` (the decrement's `AcqRel`); a read that finds the count's
//! last value, 0, sees every one of those pushes, as each change of the count is a read-modify-write
//! that carries the ones before it along (Rust's "release sequence"). `queued` read after it then
//! counts every message the senders left. With `Relaxed` in place of either there, `try_recv` could
//! answer `Disconnected` with the last message still queued.
//!
//! **An empty channel is answered without the lock**: [`Receiver::try_recv`] reads two atomic counts
//! first, so a thread that looks at a channel on every pass pays two loads while nothing waits.
//!
//! **Nothing allocates once a bounded channel is made**: its queue is reserved to its bound, and the
//! lock and the condition variables, which std allocates at their first use, are used once as it is
//! made. An unbounded one grows as std's does, by an allocation now and then.
//!
//! **std's behaviour is kept**: a send to a receiver that has gone hands the message back in its error,
//! and a receiver that goes drops the messages still queued at once. The one thing left out is the
//! rendezvous, a bound of 0 ([`sync_channel`]).
//!
//! ## How it is tested
//!
//! **On a board**, an ESP32-C3 with its one core at 160 MHz (2026-12-27): a thread of priority 15, woken
//! at random moments by a timer, against one of priority 5 at the other end. How often the urgent one
//! went into the channel and did not come back, until a third thread above both lowered its priority:
//!
//! | between the two threads | with std's | with these |
//! |---|---|---|
//! | the urgent one takes what the other sends without a pause | 196 of 1 422 | 0 of 22 426 |
//! | the urgent one sends until it is full, the other takes without a pause | 202 of 2 971 | 0 of 83 101 |
//! | three buffers go round, one filled every 0.05 to 0.6 ms, about as fast as they are emptied | 69 of 239 723 | 0 of 245 850 |
//! | the same ten times slower, as a radio receiver does it on a busy band | 2 of 79 140 | 0 of 5 995 |
//!
//! **What it costs there**: 10 us to put a message in or to take it out, where std's costs 3, and 1 us to
//! look at an empty channel, where std's costs 2. Two hundred channels made, used and dropped left nothing
//! behind in memory.
//!
//! **On the desktop** (tests/channels.rs, `cargo test`), both ends on threads of their own, many
//! thousands of times. That checks the order of the steps, but not the memory orderings: an x86 desktop
//! keeps its loads and stores in order whatever the code asks. **Miri**, Rust's interpreter, runs the
//! same tests against Rust's own memory model (`cargo +nightly miri test --test channels`). It fails
//! them with `try_recv`'s load of `senders` made `Relaxed`, and with the lock left out of
//! `Shared::sender_gone`, a wake lost. The decrement's `Release` it does not catch: that one rests on
//! the argument above.

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

// std's error types, handed on under this crate's name: a device's `match` arms and its `{error}`
// words stay as they were. They are plain public types, which any code may build.
pub use std::sync::mpsc::{RecvError, RecvTimeoutError, SendError, TryRecvError, TrySendError};

/// **The longest single wait of [`Receiver::recv_timeout`]**, which looks at what is left of its
/// time after each. ESP-IDF counts a wait's milliseconds in 32 bits: one of more than 24 days
/// would come out negative there and end at once, again and again, and the thread would spin.
const LONGEST_WAIT: Duration = Duration::from_secs(3_600);

/// **What both ends share**: the queue under its lock, the two conditions threads wait for, and
/// the counts read without the lock.
struct Shared<T> {
    queue: Mutex<VecDeque<T>>,
    /// A message arrived, or the last sender went: a waiting receiver looks again.
    ready: Condvar,
    /// Room came free in a bounded channel, or the receiver went: a waiting sender looks again.
    room: Condvar,
    /// The most messages a bounded channel holds; `None` for an unbounded one.
    bound: Option<usize>,
    /// Messages queued, kept beside the queue so that an empty channel is seen without the lock.
    queued: AtomicUsize,
    /// Senders still there, every clone counted.
    senders: AtomicUsize,
    /// Whether the receiver is still there.
    receiving: AtomicBool,
}

impl<T> Shared<T> {
    /// A channel's shared part, its lock and conditions used once (see the module's notes).
    fn new(bound: Option<usize>) -> Arc<Shared<T>> {
        let capacity = match bound {
            Some(bound) => bound,
            None => 0,
        };
        let shared = Arc::new(Shared {
            queue: Mutex::new(VecDeque::with_capacity(capacity)),
            ready: Condvar::new(),
            room: Condvar::new(),
            bound,
            queued: AtomicUsize::new(0),
            senders: AtomicUsize::new(1),
            receiving: AtomicBool::new(true),
        });
        // std makes a pthread mutex and condition variable at their first use: made here, on
        // the thread that makes the channel, rather than inside a loop that must not allocate.
        drop(shared.lock());
        shared.ready.notify_one();
        shared.room.notify_one();
        shared
    }

    /// **The queue, locked**: a poisoned lock -- one whose holder panicked -- is taken anyway. A
    /// queue's push or pop cannot be left half done, and a panic restarts a board as a rule.
    fn lock(&self) -> MutexGuard<'_, VecDeque<T>> {
        match self.queue.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// **A message in**, the lock held: counted, and a waiting receiver woken.
    fn push(&self, queue: &mut VecDeque<T>, message: T) {
        queue.push_back(message);
        self.queued.fetch_add(1, Ordering::Release);
        self.ready.notify_one();
    }

    /// **The oldest message out**, the lock held: counted, and a waiting sender woken.
    fn pop(&self, queue: &mut VecDeque<T>) -> Option<T> {
        let Some(message) = queue.pop_front() else {
            return None;
        };
        self.queued.fetch_sub(1, Ordering::Release);
        self.room.notify_one();
        Some(message)
    }

    /// Whether a bounded channel has no room: an unbounded one always has.
    fn full(&self, queue: &VecDeque<T>) -> bool {
        match self.bound {
            Some(bound) => queue.len() >= bound,
            None => false,
        }
    }

    /// **One sender fewer**: the last one wakes a receiver waiting in `recv`, which then
    /// answers that every sender has gone. The lock is taken around the wake, so that it cannot
    /// fall between a receiver's look at the count and its wait.
    fn sender_gone(&self) {
        if self.senders.fetch_sub(1, Ordering::AcqRel) == 1 {
            let _queue = self.lock();
            self.ready.notify_all();
        }
    }

    /// **The receiver has gone**: senders are refused from now on, the messages still queued
    /// are dropped -- after the lock is let go, as dropping one may reach another channel --
    /// and a sender waiting for room is woken.
    fn receiver_gone(&self) {
        self.receiving.store(false, Ordering::Release);
        let left: VecDeque<T> = {
            let mut queue = self.lock();
            self.queued.store(0, Ordering::Release);
            self.room.notify_all();
            // `std::mem::take` moves the queue out, leaving an empty one in its place.
            std::mem::take(&mut *queue)
        };
        drop(left);
    }

    /// **A message sent**, waiting for room in a bounded channel; `Err` with the message when
    /// the receiver has gone.
    fn send(&self, message: T) -> Result<(), SendError<T>> {
        let mut queue = self.lock();
        loop {
            if !self.receiving.load(Ordering::Acquire) {
                return Err(SendError(message));
            }
            if !self.full(&queue) {
                self.push(&mut queue, message);
                return Ok(());
            }
            // `wait` lets the lock go while the thread sleeps, and takes it again before it
            // returns: the loop then looks again, as a wake is a reason to look, not a promise.
            queue = match self.room.wait(queue) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    /// **A message sent if there is room now**; never waits for any.
    fn try_send(&self, message: T) -> Result<(), TrySendError<T>> {
        let mut queue = self.lock();
        if !self.receiving.load(Ordering::Acquire) {
            return Err(TrySendError::Disconnected(message));
        }
        if self.full(&queue) {
            return Err(TrySendError::Full(message));
        }
        self.push(&mut queue, message);
        Ok(())
    }
}

/// **The sending end of an unbounded channel**; cloned for a second sender. Sending never waits
/// for room.
pub struct Sender<T> {
    shared: Arc<Shared<T>>,
}

/// **The sending end of a bounded channel**; cloned for a second sender.
pub struct SyncSender<T> {
    shared: Arc<Shared<T>>,
}

/// **The receiving end**, one per channel.
pub struct Receiver<T> {
    shared: Arc<Shared<T>>,
}

/// **An unbounded channel**, as std's `mpsc::channel`.
pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let shared = Shared::new(None);
    (Sender { shared: shared.clone() }, Receiver { shared })
}

/// **A channel of at most `bound` messages**, as std's `mpsc::sync_channel`. A bound of 0 holds
/// one message here: std's rendezvous, a send that waits until its message is taken, is the one
/// thing left out.
pub fn sync_channel<T>(bound: usize) -> (SyncSender<T>, Receiver<T>) {
    let shared = Shared::new(Some(bound.max(1)));
    (SyncSender { shared: shared.clone() }, Receiver { shared })
}

impl<T> Sender<T> {
    /// **Send a message**; `Err` with it when the receiver has gone.
    pub fn send(&self, message: T) -> Result<(), SendError<T>> {
        self.shared.send(message)
    }
}

impl<T> SyncSender<T> {
    /// **Send a message**, waiting while the channel is full; `Err` with it when the receiver
    /// has gone.
    pub fn send(&self, message: T) -> Result<(), SendError<T>> {
        self.shared.send(message)
    }

    /// **Send a message if there is room now**: `Full` or `Disconnected` with it otherwise.
    pub fn try_send(&self, message: T) -> Result<(), TrySendError<T>> {
        self.shared.try_send(message)
    }
}

impl<T> Receiver<T> {
    /// **The oldest message, if one is there now**; never waits. `Disconnected` once the
    /// channel is empty and every sender has gone.
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        // The count of senders first, then the queue's: a sender queues its message before it
        // goes, so a channel seen empty after every sender has gone stays empty.
        let senders = self.shared.senders.load(Ordering::Acquire);
        if self.shared.queued.load(Ordering::Acquire) == 0 {
            return match senders {
                0 => Err(TryRecvError::Disconnected),
                _ => Err(TryRecvError::Empty),
            };
        }
        let mut queue = self.shared.lock();
        match self.shared.pop(&mut queue) {
            Some(message) => Ok(message),
            None => match self.shared.senders.load(Ordering::Acquire) {
                0 => Err(TryRecvError::Disconnected),
                _ => Err(TryRecvError::Empty),
            },
        }
    }

    /// **The oldest message, waiting for one**; `Err` once the channel is empty and every
    /// sender has gone.
    pub fn recv(&self) -> Result<T, RecvError> {
        let mut queue = self.shared.lock();
        loop {
            if let Some(message) = self.shared.pop(&mut queue) {
                return Ok(message);
            }
            if self.shared.senders.load(Ordering::Acquire) == 0 {
                return Err(RecvError);
            }
            queue = match self.shared.ready.wait(queue) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    /// **The oldest message, waiting at most `timeout`** for one: `Timeout` when none came,
    /// `Disconnected` once the channel is empty and every sender has gone.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<T, RecvTimeoutError> {
        // The deadline on the monotonic clock: a wait may end early or late (ESP-IDF times a
        // condition variable's wait by the wall clock, which a device may set at any moment), so
        // each wake measures what is left. A timeout past what `Instant` can hold waits with no
        // deadline, as std's does: `+` would panic there, `checked_add` answers `None`.
        let deadline = match Instant::now().checked_add(timeout) {
            Some(deadline) => deadline,
            None => {
                return match self.recv() {
                    Ok(message) => Ok(message),
                    Err(RecvError) => Err(RecvTimeoutError::Disconnected),
                };
            }
        };
        let mut queue = self.shared.lock();
        loop {
            if let Some(message) = self.shared.pop(&mut queue) {
                return Ok(message);
            }
            if self.shared.senders.load(Ordering::Acquire) == 0 {
                return Err(RecvTimeoutError::Disconnected);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(RecvTimeoutError::Timeout);
            }
            let left = (deadline - now).min(LONGEST_WAIT);
            queue = match self.shared.ready.wait_timeout(queue, left) {
                Ok((guard, _)) => guard,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
    }

    /// **Every message there now**, oldest first, without waiting: std's `try_iter`.
    pub fn try_iter(&self) -> TryIter<'_, T> {
        TryIter { receiver: self }
    }

    /// **Every message as it comes**, waiting for each, until every sender has gone.
    pub fn iter(&self) -> Iter<'_, T> {
        Iter { receiver: self }
    }
}

/// [`Receiver::try_iter`]'s iterator: it ends at the first look that finds nothing.
pub struct TryIter<'a, T> {
    receiver: &'a Receiver<T>,
}

impl<T> Iterator for TryIter<'_, T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        match self.receiver.try_recv() {
            Ok(message) => Some(message),
            Err(_) => None,
        }
    }
}

/// [`Receiver::iter`]'s iterator: it ends when every sender has gone.
pub struct Iter<'a, T> {
    receiver: &'a Receiver<T>,
}

impl<T> Iterator for Iter<'_, T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        match self.receiver.recv() {
            Ok(message) => Some(message),
            Err(_) => None,
        }
    }
}

/// The iterator that a `for` loop over a `Receiver` itself takes, as a thread that works through its
/// jobs does: it owns the receiver and ends when every sender has gone.
pub struct IntoIter<T> {
    receiver: Receiver<T>,
}

impl<T> Iterator for IntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        match self.receiver.recv() {
            Ok(message) => Some(message),
            Err(_) => None,
        }
    }
}

// `IntoIterator` is what a `for` loop calls on what it is given: `for job in incoming` takes the
// receiver by value, `for job in &incoming` borrows it.
impl<T> IntoIterator for Receiver<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;

    fn into_iter(self) -> IntoIter<T> {
        IntoIter { receiver: self }
    }
}

impl<'a, T> IntoIterator for &'a Receiver<T> {
    type Item = T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        Iter { receiver: self }
    }
}

// A clone is one more sender of the same channel, counted, so that the receiver knows when the
// last has gone. `#[derive(Clone)]` would ask `T: Clone`, which a sender does not need.
impl<T> Clone for Sender<T> {
    fn clone(&self) -> Sender<T> {
        self.shared.senders.fetch_add(1, Ordering::AcqRel);
        Sender { shared: self.shared.clone() }
    }
}

impl<T> Clone for SyncSender<T> {
    fn clone(&self) -> SyncSender<T> {
        self.shared.senders.fetch_add(1, Ordering::AcqRel);
        SyncSender { shared: self.shared.clone() }
    }
}

// `Drop` runs when an end goes out of scope: each sender counts itself out, the receiver
// closes the channel.
impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        self.shared.sender_gone();
    }
}

impl<T> Drop for SyncSender<T> {
    fn drop(&mut self) {
        self.shared.sender_gone();
    }
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        self.shared.receiver_gone();
    }
}

// Printed as std prints its own, without the messages: a struct that derives `Debug` may hold
// an end.
impl<T> fmt::Debug for Sender<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Sender { .. }")
    }
}

impl<T> fmt::Debug for SyncSender<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SyncSender { .. }")
    }
}

impl<T> fmt::Debug for Receiver<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Receiver { .. }")
    }
}
