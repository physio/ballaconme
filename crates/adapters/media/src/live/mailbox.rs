//! A one-slot mailbox between the capture thread and the estimation thread.
//!
//! It holds at most one waiting item. A new item replaces the waiting one, which is dropped:
//! the reader always gets the newest item, and never a backlog (frame dropping).

use core::time::Duration;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use session::CameraError;

/// What [`Mailbox::put`] did with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Put {
    /// The slot was empty: nothing was dropped.
    Delivered,
    /// The slot held an item the reader had not taken yet: that item was dropped.
    Replaced,
    /// The mailbox is closed: the new item was dropped.
    Closed,
}

/// What [`Mailbox::take`] found.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Taken<T> {
    /// The newest item.
    Item(T),
    /// No item arrived before the timeout.
    TimedOut,
    /// The mailbox is closed and empty, with the camera error that closed it, if any.
    Closed(Option<CameraError>),
}

/// Whether the mailbox still takes items.
enum Status {
    Open,
    /// Closed, because of a camera error or because it is no longer needed.
    Closed(Option<CameraError>),
}

struct State<T> {
    waiting: Option<T>,
    status: Status,
}

/// A one-slot mailbox: the writer never waits, and the reader gets only the newest item.
pub(super) struct Mailbox<T> {
    state: Mutex<State<T>>,
    arrived: Condvar,
}

impl<T> Mailbox<T> {
    /// An open, empty mailbox.
    pub(super) const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                waiting: None,
                status: Status::Open,
            }),
            arrived: Condvar::new(),
        }
    }

    /// Leaves `item` for the reader, dropping the item it has not taken yet, if any.
    pub(super) fn put(&self, item: T) -> Put {
        let mut state = self.lock();
        if matches!(state.status, Status::Closed(_)) {
            return Put::Closed;
        }
        let put = if state.waiting.replace(item).is_some() {
            Put::Replaced
        } else {
            Put::Delivered
        };
        drop(state);
        self.arrived.notify_one();
        put
    }

    /// Closes the mailbox, because of `error` or because it is no longer needed. Only the
    /// first close counts. The item still waiting, if any, can be taken first.
    pub(super) fn close(&self, error: Option<CameraError>) {
        let mut state = self.lock();
        if matches!(state.status, Status::Open) {
            state.status = Status::Closed(error);
        }
        drop(state);
        self.arrived.notify_all();
    }

    /// Waits up to `timeout` for an item and takes it. The waiting item is taken even when the
    /// mailbox is closed.
    pub(super) fn take(&self, timeout: Duration) -> Taken<T> {
        let state = self.lock();
        let (mut state, _) = self
            .arrived
            .wait_timeout_while(state, timeout, |state| {
                state.waiting.is_none() && matches!(state.status, Status::Open)
            })
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(item) = state.waiting.take() {
            return Taken::Item(item);
        }
        match &state.status {
            Status::Closed(error) => Taken::Closed(error.clone()),
            Status::Open => Taken::TimedOut,
        }
    }

    /// The state, even when a thread panicked while holding it: it is always consistent.
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Instant;

    use super::*;

    const SHORT: Duration = Duration::from_millis(20);
    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn hands_over_an_item() {
        let mailbox = Mailbox::new();
        assert_eq!(mailbox.put(1), Put::Delivered);
        assert_eq!(mailbox.take(SHORT), Taken::Item(1));
    }

    #[test]
    fn keeps_only_the_newest_item_and_drops_the_older_one() {
        let mailbox = Mailbox::new();
        assert_eq!(mailbox.put(1), Put::Delivered);
        assert_eq!(mailbox.put(2), Put::Replaced);
        assert_eq!(mailbox.put(3), Put::Replaced);
        assert_eq!(mailbox.take(SHORT), Taken::Item(3));
        assert_eq!(mailbox.take(SHORT), Taken::TimedOut);
    }

    #[test]
    fn times_out_when_nothing_arrives() {
        let mailbox = Mailbox::<u8>::new();
        let started = Instant::now();
        assert_eq!(mailbox.take(SHORT), Taken::TimedOut);
        assert!(started.elapsed() >= SHORT);
    }

    #[test]
    fn times_out_at_once_with_a_zero_timeout() {
        let mailbox = Mailbox::<u8>::new();
        assert_eq!(mailbox.take(Duration::ZERO), Taken::TimedOut);
    }

    #[test]
    fn wakes_the_reader_when_an_item_arrives() {
        let mailbox = Arc::new(Mailbox::new());
        let writer = Arc::clone(&mailbox);
        let handle = thread::spawn(move || {
            thread::sleep(SHORT);
            writer.put(7)
        });
        assert_eq!(mailbox.take(LONG), Taken::Item(7));
        assert_eq!(handle.join().unwrap(), Put::Delivered);
    }

    #[test]
    fn wakes_the_reader_when_closed() {
        let mailbox = Arc::new(Mailbox::<u8>::new());
        let closer = Arc::clone(&mailbox);
        let handle = thread::spawn(move || {
            thread::sleep(SHORT);
            closer.close(Some(CameraError::Disconnected));
        });
        assert_eq!(
            mailbox.take(LONG),
            Taken::Closed(Some(CameraError::Disconnected))
        );
        handle.join().unwrap();
    }

    #[test]
    fn delivers_the_last_item_before_reporting_the_close() {
        let mailbox = Mailbox::new();
        mailbox.put(1);
        mailbox.close(Some(CameraError::Disconnected));
        assert_eq!(mailbox.take(SHORT), Taken::Item(1));
        assert_eq!(
            mailbox.take(SHORT),
            Taken::Closed(Some(CameraError::Disconnected))
        );
    }

    #[test]
    fn refuses_items_once_closed() {
        let mailbox = Mailbox::new();
        mailbox.close(None);
        assert_eq!(mailbox.put(1), Put::Closed);
        assert_eq!(mailbox.take(SHORT), Taken::Closed(None));
    }

    #[test]
    fn keeps_the_reason_of_the_first_close() {
        let mailbox = Mailbox::<u8>::new();
        mailbox.close(Some(CameraError::Disconnected));
        mailbox.close(None);
        mailbox.close(Some(CameraError::NotFound));
        assert_eq!(
            mailbox.take(SHORT),
            Taken::Closed(Some(CameraError::Disconnected))
        );
    }
}
