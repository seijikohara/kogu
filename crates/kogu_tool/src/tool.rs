//! The interface of a tool.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use crate::{
    Choice, Clip, Control, EventSink, Field, Info, Input, Kind, Problem, Recognition, Report,
    Session,
};

/// When the window runs a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// After each change of the input. The tool only calculates, and it needs less than
    /// a second for a usual input.
    Live,
    /// After each change, and after a click. The result differs each time, for example
    /// for random values.
    Again {
        /// The text of the button, such as `Generate`.
        label: &'static str,
    },
    /// Only after a click. The tool contacts a server, or it needs a long time.
    Request {
        /// The text of the button, such as `Look up`.
        label: &'static str,
    },
    /// The tool stays active between two clicks. The window calls [`Tool::start`]
    /// instead of [`Tool::run`].
    Session {
        /// The text of the button that starts the tool, such as `Connect`.
        start: &'static str,
        /// The text of the button that stops the tool, such as `Disconnect`.
        stop: &'static str,
        /// Whether the user can send texts.
        can_send: bool,
    },
}

/// A tool of Kogu.
///
/// [`Tool::run`], [`Tool::start`], and [`Tool::recognize`] run on a background thread.
/// All other functions run on the main thread after each change, so they return at once.
pub trait Tool: Send + Sync {
    /// Describes the tool.
    fn info(&self) -> &'static Info;

    /// Returns the modes of the tool. The window shows them as tabs. The first one is
    /// the default. A tool with one function has no modes.
    fn modes(&self) -> &'static [Choice] {
        &[]
    }

    /// Returns the fields for the present mode and the present values.
    fn fields(&self, input: &Input) -> Vec<Field>;

    /// Returns when the window runs the tool.
    fn trigger(&self, input: &Input) -> Trigger {
        let _ = input;
        Trigger::Live
    }

    /// Calculates the result. The input is complete: each choice, each switch, and each
    /// number has a value, and each required field is not empty.
    ///
    /// The function runs on a background thread. It calls [`Control::check`] in each
    /// long loop.
    ///
    /// # Errors
    ///
    /// Returns a problem if the tool has no result.
    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem>;

    /// Starts a tool with the trigger [`Trigger::Session`]. The function runs on a
    /// background thread.
    ///
    /// # Errors
    ///
    /// Returns a problem if the tool cannot start.
    fn start(
        &self,
        input: &Input,
        events: EventSink,
        control: &Control,
    ) -> Result<Box<dyn Session>, Problem> {
        let _ = (input, events, control);
        Err(Problem::new("The tool cannot stay active."))
    }

    /// Checks the files of a [`crate::Files`] list directly before the window moves them
    /// to the Trash. A file can change after the result, so a tool that compared files
    /// compares them again. The function runs on a background thread.
    ///
    /// The result has the path of an equal file that stays for each file in `paths`. The
    /// window looks at both files again before each move. A tool that compares no files
    /// returns an empty map.
    ///
    /// # Errors
    ///
    /// Returns a problem if one of the files must stay. The window then moves no file.
    fn check_removal(
        &self,
        input: &Input,
        paths: &[PathBuf],
        control: &Control,
    ) -> Result<HashMap<PathBuf, PathBuf>, Problem> {
        let _ = (input, paths, control);
        Ok(HashMap::new())
    }

    /// Returns what a pasted or dropped value is, or `None` if the tool does not know
    /// the form. The start page asks all tools after each change, so the function needs
    /// some milliseconds at most. It reads the start of a long text or of a file first.
    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let _ = clip;
        None
    }

    /// Returns the input for a text from the result of another tool. `None` means that
    /// the tool needs no text. The window asks all tools with the same text, so a tool puts
    /// the shared text into its input instead of a copy.
    ///
    /// The default is the first required text of the first mode.
    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        let input = Input::new(self.first_mode());
        let fields = self.fields(&input);
        let field = fields.iter().find(|field| {
            field.is_required
                && matches!(
                    field.kind,
                    Kind::Text { .. } | Kind::Content { .. } | Kind::Line
                )
        })?;
        Some(input.with(field.id, text))
    }

    /// Returns an input that shows what the tool does. The window offers it on the empty
    /// page. The values are invented.
    fn example(&self, mode: &'static str) -> Option<Input> {
        let _ = mode;
        None
    }

    /// Returns the identifier of the first mode.
    fn first_mode(&self) -> &'static str {
        self.modes().first().map_or("", |mode| mode.id)
    }
}
