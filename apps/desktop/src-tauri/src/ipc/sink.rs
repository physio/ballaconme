//! Where the engine sends the events of a command: a Tauri channel, or a recorder in tests.

use core::fmt;

use serde::Serialize;
use tauri::ipc::Channel;

/// The UI no longer listens: its window closed or reloaded. Nothing more can be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SinkClosed;

impl fmt::Display for SinkClosed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the UI no longer listens to these events")
    }
}

impl std::error::Error for SinkClosed {}

/// Port: sends the events of one command to the UI, in order.
///
/// The engine depends on this trait instead of [`Channel`], so that its wiring can be tested
/// with a recorder.
pub trait EventSink<E>: Send + Sync {
    /// Sends `event` after every event sent before it.
    ///
    /// # Errors
    ///
    /// Returns [`SinkClosed`] when the UI no longer listens.
    fn send(&self, event: E) -> Result<(), SinkClosed>;
}

impl<E: Serialize + Send + Sync> EventSink<E> for Channel<E> {
    fn send(&self, event: E) -> Result<(), SinkClosed> {
        Channel::send(self, event).map_err(|_| SinkClosed)
    }
}

/// A sink that keeps every event, for tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct RecordingSink<E> {
    events: std::sync::Mutex<Vec<E>>,
    closed: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
impl<E: Clone> RecordingSink<E> {
    /// An open sink that has recorded nothing.
    #[must_use]
    pub fn new() -> Self {
        Self {
            events: std::sync::Mutex::new(Vec::new()),
            closed: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// The events sent so far, in order.
    ///
    /// # Panics
    ///
    /// Panics when a thread panicked while sending an event.
    pub fn events(&self) -> Vec<E> {
        self.events.lock().unwrap().clone()
    }

    /// The events sent since the last call, in order, forgetting them.
    ///
    /// # Panics
    ///
    /// Panics when a thread panicked while sending an event.
    pub fn take(&self) -> Vec<E> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    /// From now on, refuses events as a closed window would.
    pub fn close(&self) {
        self.closed.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(test)]
impl<E: Send> EventSink<E> for RecordingSink<E> {
    fn send(&self, event: E) -> Result<(), SinkClosed> {
        if self.closed.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(SinkClosed);
        }
        self.events.lock().unwrap().push(event);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tauri::ipc::InvokeResponseBody;

    use super::*;
    use crate::ipc::PreparationProgress;

    #[test]
    fn records_events_in_the_order_they_were_sent() {
        let sink = RecordingSink::new();
        sink.send(1).unwrap();
        sink.send(2).unwrap();
        assert_eq!(sink.events(), [1, 2]);
    }

    #[test]
    fn hands_over_the_events_sent_since_the_last_take() {
        let sink = RecordingSink::new();
        sink.send(1).unwrap();
        assert_eq!(sink.take(), [1]);
        sink.send(2).unwrap();
        assert_eq!(sink.take(), [2]);
        assert_eq!(sink.take(), Vec::<i32>::new());
        assert_eq!(sink.events(), Vec::<i32>::new());
    }

    #[test]
    fn refuses_events_once_closed() {
        let sink = RecordingSink::new();
        sink.close();
        assert_eq!(sink.send(1), Err(SinkClosed));
        assert_eq!(sink.events(), Vec::<i32>::new());
    }

    #[test]
    fn sends_events_as_json_through_a_tauri_channel() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&received);
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Json(json) = body {
                seen.lock().unwrap().push(json);
            }
            Ok(())
        });
        let sink: &dyn EventSink<PreparationProgress> = &channel;
        sink.send(PreparationProgress::PreparingPoseModels).unwrap();
        assert_eq!(
            *received.lock().unwrap(),
            [r#"{"type":"preparingPoseModels"}"#]
        );
    }

    #[test]
    fn reports_a_channel_the_ui_closed() {
        let channel: Channel<PreparationProgress> =
            Channel::new(|_| Err(tauri::Error::WebviewNotFound));
        let sink: &dyn EventSink<PreparationProgress> = &channel;
        assert_eq!(
            sink.send(PreparationProgress::PreparingPoseModels),
            Err(SinkClosed)
        );
    }
}
