//! The connection between the threads of an active tool and the window.

use std::{
    collections::VecDeque,
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc as threads},
    thread,
    time::Duration,
};

use futures_channel::mpsc;
use kogu_tool::{Control, Event, EventSink, Problem, Session};

use super::log::LIMIT;

/// The longest time that the end of the app waits for the end of a tool.
const LAST_WAIT: Duration = Duration::from_secs(2);

/// Events that wait for the window.
#[derive(Default)]
struct Queue {
    events: VecDeque<Event>,
    /// The number of the oldest events that had no space.
    lost: u64,
    is_closed: bool,
    /// Wakes the window. The value is empty until the tool started.
    wake: Option<mpsc::UnboundedSender<()>>,
    /// Whether the window already knows about the events.
    is_announced: bool,
}

/// Collects the events of one run of a tool. The window takes all of them at once, so a
/// large number of events does not block it.
#[derive(Clone, Default)]
pub struct Inbox(Arc<Mutex<Queue>>);

impl Inbox {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn sink(&self) -> EventSink {
        let inbox = self.clone();
        EventSink::new(move |event| inbox.push(event))
    }

    fn push(&self, event: Event) {
        let wake = {
            let mut queue = self.queue();
            if queue.is_closed {
                return;
            }
            if queue.events.len() == LIMIT {
                queue.events.pop_front();
                queue.lost += 1;
            }
            queue.events.push_back(event);
            if mem::replace(&mut queue.is_announced, true) {
                return;
            }
            queue.wake.clone()
        };
        if let Some(wake) = wake {
            // The window can be closed.
            let _ = wake.unbounded_send(());
        }
    }

    /// Announces the next event after each call of [`Inbox::take`] from now on.
    pub fn announce(&self) -> mpsc::UnboundedReceiver<()> {
        let (sender, receiver) = mpsc::unbounded();
        self.queue().wake = Some(sender);
        receiver
    }

    /// Returns the waiting events, and the number of the lost ones before them.
    pub fn take(&self) -> (VecDeque<Event>, u64) {
        let mut queue = self.queue();
        queue.is_announced = false;
        (mem::take(&mut queue.events), mem::take(&mut queue.lost))
    }

    /// Discards all later events.
    pub fn close(&self) {
        let mut queue = self.queue();
        queue.is_closed = true;
        queue.wake = None;
        queue.events.clear();
    }
}

/// The active tool. A text that the tool sends keeps the lock for a moment.
pub type Active = Arc<Mutex<Option<Box<dyn Session>>>>;

/// One run of a tool. The end of the value stops the tool.
#[derive(Default)]
pub struct Connection {
    pub control: Control,
    pub inbox: Inbox,
    active: Active,
}

impl Connection {
    /// Keeps the tool after it started.
    pub fn hold(&self, session: Box<dyn Session>) {
        *lock(&self.active) = Some(session);
    }

    /// Returns whether the tool ended without the user.
    pub fn has_ended(&self) -> bool {
        // A tool that sends a text is active. The window asks again after the text.
        self.active
            .try_lock()
            .is_ok_and(|active| active.as_ref().is_some_and(|active| !active.is_active()))
    }

    /// Returns a function that sends a text. The function can block.
    pub fn sender(&self, text: String) -> impl FnOnce() -> Result<(), Problem> + Send + use<> {
        let active = self.active.clone();
        move || match lock(&active).as_mut() {
            Some(active) => active.send(&text),
            None => Err(Problem::new("The connection ended before the text left.")
                .hint("Start the tool again, and send the text.")),
        }
    }

    /// Returns a function that stops the tool. The function can block.
    pub fn stopper(&self) -> impl FnOnce() + Send + use<> {
        self.control.cancel();
        let active = self.active.clone();
        move || {
            let session = lock(&active).take();
            drop(session);
        }
    }
}

/// Runs only if the window closes while the tool is active.
impl Drop for Connection {
    fn drop(&mut self) {
        self.control.cancel();
        self.inbox.close();
        // A thread that sends a text owns the tool, and stops it after the text.
        let session = self.active.try_lock().ok().and_then(|mut it| it.take());
        let Some(session) = session else { return };
        let (finish, end) = threads::channel();
        let stop = thread::Builder::new().spawn(move || {
            drop(session);
            let _ = finish.send(());
        });
        // Without a thread, the failed call already dropped the session.
        if stop.is_ok() && end.recv_timeout(LAST_WAIT).is_err() {
            log::warn!("a tool did not stop before the window closed");
        }
    }
}

fn lock(active: &Active) -> MutexGuard<'_, Option<Box<dyn Session>>> {
    active.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use kogu_tool::Direction;

    use super::*;

    fn send(sink: &EventSink, count: usize) {
        for number in 0..count {
            sink.send(Event::new(Direction::Received, number.to_string()));
        }
    }

    #[test]
    fn many_events_cause_one_message() {
        let inbox = Inbox::default();
        let sink = inbox.sink();
        // The events before the start of the window wait without a message.
        send(&sink, 1);
        let mut wake = inbox.announce();
        assert_eq!(inbox.take().0.len(), 1);
        send(&sink, 3);
        assert!(wake.try_recv().is_ok());
        assert!(wake.try_recv().is_err());
        assert_eq!(inbox.take().0.len(), 3);
        send(&sink, 1);
        assert!(wake.try_recv().is_ok());
    }

    #[test]
    fn a_blocked_window_loses_only_the_oldest_events() {
        let inbox = Inbox::default();
        send(&inbox.sink(), LIMIT + 3);
        let (events, lost) = inbox.take();
        assert_eq!((events.len(), lost), (LIMIT, 3));
        assert_eq!(events[0].title, "3");
        inbox.close();
        send(&inbox.sink(), 1);
        assert!(inbox.take().0.is_empty());
    }
}
