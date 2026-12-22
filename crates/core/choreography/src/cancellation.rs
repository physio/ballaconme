//! Asking a long-running operation to stop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A request to stop a long-running operation, such as downloading or processing a
/// reference video.
///
/// Clones share the same state: whoever holds a clone can cancel, and the operation checks
/// [`Cancellation::is_cancelled`] at its own pace. Cancelling cannot be undone.
#[derive(Debug, Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    /// A request that has not been cancelled yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the operation to stop. Calling it again has no further effect.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// Whether someone has asked the operation to stop.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_not_cancelled() {
        assert!(!Cancellation::new().is_cancelled());
    }

    #[test]
    fn is_cancelled_after_cancel() {
        let cancellation = Cancellation::new();
        cancellation.cancel();
        assert!(cancellation.is_cancelled());
    }

    #[test]
    fn stays_cancelled_when_cancelled_twice() {
        let cancellation = Cancellation::new();
        cancellation.cancel();
        cancellation.cancel();
        assert!(cancellation.is_cancelled());
    }

    #[test]
    fn shares_the_request_between_clones() {
        let operation_side = Cancellation::new();
        let teacher_side = operation_side.clone();
        teacher_side.cancel();
        assert!(operation_side.is_cancelled());
    }

    #[test]
    fn keeps_separate_requests_independent() {
        let first = Cancellation::new();
        let second = Cancellation::new();
        first.cancel();
        assert!(!second.is_cancelled());
    }

    #[test]
    fn is_seen_from_another_thread() {
        let cancellation = Cancellation::new();
        let remote = cancellation.clone();
        std::thread::spawn(move || remote.cancel()).join().unwrap();
        assert!(cancellation.is_cancelled());
    }
}
