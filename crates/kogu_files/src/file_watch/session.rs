//! The thread that waits for the changes.

use std::{
    collections::BTreeSet,
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use globset::GlobSet;
use jiff::tz::TimeZone;
use kogu_tool::{Control, Direction, Event, EventSink, Fact, Problem, Report, Session, format};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

use super::snapshot::{Change, Kind, Snapshot};
use crate::disk;

/// The time without a further change before the tool reports the changes. An editor
/// often writes a file in several steps.
const QUIET: Duration = Duration::from_millis(200);
/// The longest time between a change and its report.
const LONGEST_WAIT: Duration = Duration::from_secs(1);
/// The time between two checks for a cancellation.
const CHECK: Duration = Duration::from_millis(500);

type Message = notify::Result<notify::Event>;

/// An active watch. The end of the value stops the thread, because the watcher owns the
/// sender of its channel.
struct Watch {
    _watcher: RecommendedWatcher,
    is_active: Arc<AtomicBool>,
}

impl fmt::Debug for Watch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Watch")
            .field("is_active", &self.is_active())
            .finish_non_exhaustive()
    }
}

impl Session for Watch {
    fn is_active(&self) -> bool {
        self.is_active.load(Ordering::Relaxed)
    }
}

/// Reports the changes below a folder until the session ends, or until `limit` changes
/// happened. The path must have no symbolic link.
///
/// # Errors
///
/// Returns a problem if the folder is not readable, or if the user cancels the tool.
pub fn watch(
    root: &Path,
    ignores: GlobSet,
    limit: usize,
    events: EventSink,
    control: &Control,
) -> Result<Box<dyn Session>, Problem> {
    let failed = |error: notify::Error| {
        let name = format::file_name(root);
        Problem::new(format!("Kogu cannot watch {name}. {error}."))
    };
    let (sender, messages) = mpsc::channel::<Message>();
    let mut watcher = notify::recommended_watcher(sender).map_err(failed)?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(failed)?;
    // The watch starts before the snapshot, so no change is lost.
    let snapshot = Snapshot::new(root, ignores, control)?;
    let is_active = Arc::new(AtomicBool::new(true));
    let watch = Watch {
        _watcher: watcher,
        is_active: Arc::clone(&is_active),
    };
    let title = format!("Watching {}", format::file_name(root));
    events.send(Event::new(Direction::State, title).detail(root.display().to_string()));
    let reporter = Reporter {
        root: root.to_path_buf(),
        snapshot,
        messages,
        events,
        control: control.clone(),
        is_active,
        left: limit,
        limit,
    };
    thread::Builder::new()
        .name("file-watch".to_owned())
        .spawn(move || reporter.run())
        .map_err(|error| Problem::new(format!("macOS did not start a thread. {error}.")))?;
    Ok(Box::new(watch))
}

struct Reporter {
    root: PathBuf,
    snapshot: Snapshot,
    messages: Receiver<Message>,
    events: EventSink,
    control: Control,
    is_active: Arc<AtomicBool>,
    left: usize,
    limit: usize,
}

/// The changes that macOS reported together.
#[derive(Default)]
struct Batch {
    paths: BTreeSet<PathBuf>,
    /// Whether macOS lost some changes.
    is_incomplete: bool,
}

impl Batch {
    fn add(&mut self, message: Message) {
        match message {
            Ok(event) => {
                self.is_incomplete |= event.need_rescan();
                self.paths.extend(event.paths);
            }
            Err(_) => self.is_incomplete = true,
        }
    }
}

impl Reporter {
    fn run(mut self) {
        let end = loop {
            let Some(batch) = self.next() else {
                break None;
            };
            if !self.snapshot.has_root() {
                let title = "The folder does not exist any more";
                break Some(Event::new(Direction::Failed, title));
            }
            let changes = if batch.is_incomplete {
                match self.snapshot.settle_all(&self.control) {
                    Ok(changes) => changes,
                    Err(_) if self.control.is_canceled() => break None,
                    Err(problem) => {
                        let event = Event::new(Direction::Failed, "The watch stopped");
                        break Some(event.detail(problem.message));
                    }
                }
            } else {
                self.snapshot.settle(batch.paths)
            };
            if let Some(event) = self.report(changes) {
                break Some(event);
            }
        };
        // The window reads the state after the last event.
        self.is_active.store(false, Ordering::Relaxed);
        if let Some(event) = end {
            self.events.send(event);
        }
    }

    /// Waits for changes, and for a short time without a change. The function returns
    /// `None` after the end of the session.
    fn next(&self) -> Option<Batch> {
        let mut batch = Batch::default();
        loop {
            match self.messages.recv_timeout(CHECK) {
                Ok(message) => {
                    batch.add(message);
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) if self.control.is_canceled() => return None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        let start = Instant::now();
        while start.elapsed() < LONGEST_WAIT {
            match self.messages.recv_timeout(QUIET) {
                Ok(message) => batch.add(message),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
        Some(batch)
    }

    /// Sends the changes, and returns the last event after the limit.
    fn report(&mut self, changes: Vec<Change>) -> Option<Event> {
        for change in changes {
            self.events.send(event(&change, &self.root));
            self.left -= 1;
            if self.left == 0 {
                let limit = format::count(self.limit, "change");
                let title = format!("The watch stopped after {limit}");
                return Some(Event::new(Direction::State, title));
            }
        }
        None
    }
}

fn event(change: &Change, root: &Path) -> Event {
    let zone = TimeZone::system();
    let mut facts = vec![Fact::new("Path", change.path.display().to_string())];
    if let Kind::Renamed { earlier } = &change.kind {
        facts.push(Fact::new("Earlier path", earlier.display().to_string()));
    }
    let mut detail = "Folder".to_owned();
    if !change.is_folder {
        detail = format::bytes(change.size);
        let size = Fact::new("Size", detail.as_str());
        facts.push(match change.kind {
            Kind::Changed { earlier } => {
                size.note(format!("{} before the change", format::bytes(earlier)))
            }
            Kind::Deleted => size.note("before the removal"),
            _ => size,
        });
    }
    if let Some(time) = change.modified {
        facts.push(Fact::new("Last change", disk::date(time, &zone)));
    }
    Event::new(Direction::Received, change.title(root))
        .detail(detail)
        .content(Report::new().facts("Change", facts))
}
