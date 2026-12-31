//! Tools that stay active, such as a connection or a server.

use std::{fmt, sync::Arc, time::SystemTime};

use crate::{Problem, Report};

/// Where an event comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Another program sent the content to Kogu.
    Received,
    /// Kogu sent the content to another program.
    Sent,
    /// The state of the tool changed.
    State,
    /// Something failed.
    Failed,
}

/// Something that happened while a tool was active.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The time of the event.
    pub time: SystemTime,
    /// Where the event comes from.
    pub direction: Direction,
    /// The row in the list, such as `POST /orders`.
    pub title: String,
    /// More information in the row, such as `1.2 KB`.
    pub detail: String,
    /// What the window shows after a click on the row.
    pub content: Report,
}

impl Event {
    /// Creates an event of the present time.
    pub fn new(direction: Direction, title: impl Into<String>) -> Self {
        Self {
            time: SystemTime::now(),
            direction,
            title: title.into(),
            detail: String::new(),
            content: Report::default(),
        }
    }

    /// Adds more information to the row.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// Adds the content that the window shows after a click.
    #[must_use]
    pub fn content(mut self, content: Report) -> Self {
        self.content = content;
        self
    }
}

/// Transports the events of an active tool to the window. The threads of the tool can
/// share it.
#[derive(Clone)]
pub struct EventSink(Arc<dyn Fn(Event) + Send + Sync>);

impl fmt::Debug for EventSink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("EventSink")
    }
}

impl EventSink {
    /// Creates a sink that calls the function for each event.
    pub fn new(receive: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self(Arc::new(receive))
    }

    /// Sends an event to the window. The function never waits for the window.
    pub fn send(&self, event: Event) {
        self.0(event);
    }
}

/// An active tool. The end of the value stops the tool.
pub trait Session: Send + fmt::Debug {
    /// Returns whether the tool is still active. A connection can end without the user.
    fn is_active(&self) -> bool;

    /// Sends a text to the other program. The window calls the function only if
    /// [`crate::Trigger::Session`] permits it.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text does not reach the connection.
    fn send(&mut self, text: &str) -> Result<(), Problem> {
        let _ = text;
        Err(Problem::new("The tool cannot send a text."))
    }
}
