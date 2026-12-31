//! An invented connection for the tests and for the pictures.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kogu_tool::{
    Choice, Control, Direction, Event, EventSink, Fact, Field, Group, Info, Input, Language,
    Problem, Report, Session, Text, Tool, Trigger,
};

/// The other side of the connection. All copies belong to the same connection.
#[derive(Clone, Default)]
pub struct Remote(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// Stays after the end of the connection, like a slow thread of a tool.
    events: Option<EventSink>,
    is_active: bool,
    sent: Vec<String>,
    starts: usize,
    stops: usize,
}

impl Remote {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends an event to the window.
    pub fn event(&self, event: Event) {
        let events = self.state().events.clone();
        events.expect("the connection was active").send(event);
    }

    /// Sends a message to the window.
    pub fn message(&self, text: &str) {
        let content = Report::new().with(Text::new("Message", text, Language::Plain, "message"));
        let event = Event::new(Direction::Received, text);
        let event = event.detail(format!("{} bytes", text.len()));
        self.event(event.content(content));
    }

    /// Ends the connection without the user.
    pub fn end(&self) {
        self.state().is_active = false;
        self.event(Event::new(
            Direction::State,
            "The server closed the connection",
        ));
    }

    /// Returns the texts that the window sent.
    pub fn sent(&self) -> Vec<String> {
        self.state().sent.clone()
    }

    /// Returns how often the window started and stopped the tool.
    pub fn counts(&self) -> (usize, usize) {
        let state = self.state();
        (state.starts, state.stops)
    }
}

/// Exchanges messages with the [`Remote`].
pub struct Chat(pub Remote);

const MODES: &[Choice] = &[Choice::new("text", "Text"), Choice::new("raw", "Raw")];

impl Tool for Chat {
    fn info(&self) -> &'static Info {
        &Info {
            id: "chat",
            name: "Chat",
            summary: "Exchange messages with a server",
            group: Group::Network,
            keywords: &["message"],
            icon: "send",
            contacts: Some("Contacts the server of the URL."),
        }
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::switch("retry", "Connect again", false),
            Field::line("url", "URL").hint("chat://example.com"),
            Field::secret("token", "Token").optional(),
            Field::pairs("headers", "Headers", &["Accept"], &[]),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Session {
            start: "Connect",
            stop: "Disconnect",
            can_send: true,
        }
    }

    fn run(&self, _: &Input, _: &Control) -> Result<Report, Problem> {
        Err(Problem::new("The tool has no result."))
    }

    /// Fails for the URLs `closed` and `wrong`, and panics for `panic`.
    fn start(
        &self,
        input: &Input,
        events: EventSink,
        control: &Control,
    ) -> Result<Box<dyn Session>, Problem> {
        control.check()?;
        match input.text("url") {
            "closed" => {
                return Err(Problem::new("The server refuses the connection.")
                    .hint("Check the port of the URL."));
            }
            "wrong" => {
                return Err(Problem::new("The URL has no name of a server.")
                    .in_field("url")
                    .at(0..5));
            }
            "panic" => panic!("the tool is wrong"),
            _ => {}
        }
        let state = Report::new().facts("Connection", vec![Fact::new("Version", "1.0")]);
        events.send(Event::new(Direction::State, "Connected").content(state));
        let mut remote = self.0.state();
        remote.events = Some(events);
        remote.is_active = true;
        remote.starts += 1;
        drop(remote);
        Ok(Box::new(Connection(self.0.clone())))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("url", "chat://example.com/room"))
    }
}

#[derive(Debug)]
struct Connection(Remote);

impl std::fmt::Debug for Remote {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Remote")
    }
}

impl Session for Connection {
    fn is_active(&self) -> bool {
        self.0.state().is_active
    }

    /// Fails for the text `fail`.
    fn send(&mut self, text: &str) -> Result<(), Problem> {
        if text == "fail" {
            return Err(
                Problem::new("The text did not reach the server.").hint("Send the text again.")
            );
        }
        self.0.state().sent.push(text.to_owned());
        Ok(())
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.is_active = false;
        state.stops += 1;
    }
}
