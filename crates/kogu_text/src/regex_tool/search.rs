//! The search for all matches, in its own thread.
//!
//! The engine with backtracking cannot stop inside one search, and one search can read a
//! long text many times. The caller does not wait for the end of the thread, so the result
//! appears in time.

use std::{
    mem,
    ops::Range,
    panic,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use fancy_regex::{RegexInput, RuntimeError};
use kogu_tool::{Control, Problem};

use super::engine::{Engine, Matcher};

/// The largest number of matches. More matches need much memory.
const MATCHES_LIMIT: usize = 1_000_000;
/// The largest number of threads that search at the same time. A thread after its deadline
/// also counts, so slow patterns cannot use all processors.
const THREADS_LIMIT: usize = 2;
/// The longest wait for the end of earlier searches. A search with a slow pattern can continue
/// for 30 seconds after its time limit, because no engine can stop inside one search. A lower
/// limit for the size of a pattern does not help: `[ab]*a[ab]{300}c` is slow and needs 22 KB,
/// and `\w+@\w+\.\w+` is fast and needs 150 KB.
const WAIT_LIMIT: Duration = Duration::from_secs(2);
/// The time between two checks for a canceled run.
const CANCEL_INTERVAL: Duration = Duration::from_millis(20);

/// The threads of all searches.
pub static THREADS: Threads = Threads::new();

/// Why a search stopped before the end of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The search needed too many steps at a place of the text.
    Steps { place: usize, limit: usize },
    /// The search needed too much memory at a place of the text.
    Memory(usize),
    /// The search needed too much time. The value is the place of the next search.
    Time(usize),
    /// The text has more matches than the limit.
    Count(usize),
}

/// The places of the groups in one match. The first one is the complete match.
pub type Groups = Vec<Option<Range<usize>>>;

/// The matches in a text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub matches: Vec<Groups>,
    pub stop: Option<Stop>,
}

/// A counter for the threads that search.
pub struct Threads {
    count: Mutex<usize>,
    ended: Condvar,
}

impl Threads {
    pub const fn new() -> Self {
        Self {
            count: Mutex::new(0),
            ended: Condvar::new(),
        }
    }

    /// Waits until the program can start one more thread.
    ///
    /// # Errors
    ///
    /// Returns a problem if the user canceled the run, or if the wait is too long.
    fn enter(&'static self, control: &Control) -> Result<Place, Problem> {
        let deadline = Instant::now() + WAIT_LIMIT;
        let mut count = lock(&self.count);
        while *count >= THREADS_LIMIT {
            control.check()?;
            if Instant::now() >= deadline {
                return Err(Problem::new("The earlier searches have not ended yet.")
                    .hint("Wait some seconds, and then change the pattern to search again."));
            }
            let waited = self.ended.wait_timeout(count, CANCEL_INTERVAL);
            (count, _) = waited.unwrap_or_else(PoisonError::into_inner);
        }
        *count += 1;
        Ok(Place(self))
    }
}

/// The place of a thread in [`Threads`]. The end of the thread makes it free.
struct Place(&'static Threads);

impl Drop for Place {
    fn drop(&mut self) {
        *lock(&self.0.count) -= 1;
        self.0.ended.notify_all();
    }
}

/// The data that the thread shares with the caller.
#[derive(Default)]
struct State {
    matches: Mutex<Vec<Groups>>,
    /// The place of the current search.
    place: AtomicUsize,
    /// Whether the caller does not need more matches.
    is_over: AtomicBool,
}

impl State {
    fn is_over(&self) -> bool {
        self.is_over.load(Ordering::Relaxed)
    }

    /// Adds a match, and returns whether the search can continue.
    fn add(&self, groups: Groups) -> bool {
        let mut matches = lock(&self.matches);
        matches.push(groups);
        matches.len() < MATCHES_LIMIT
    }

    fn take(&self) -> Vec<Groups> {
        mem::take(&mut *lock(&self.matches))
    }
}

/// Tells the thread that the caller is gone, also after a canceled run.
struct End(Arc<State>);

impl Drop for End {
    fn drop(&mut self) {
        self.0.is_over.store(true, Ordering::Relaxed);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Finds all matches. After the time limit, the result contains the matches up to then.
///
/// The time starts after the wait for a free place in `threads`.
///
/// # Errors
///
/// Returns a problem if the user canceled the run, if earlier searches do not end, or if the
/// system permits no thread.
pub fn find(
    matcher: &Arc<Matcher>,
    text: &Arc<str>,
    limit: Duration,
    threads: &'static Threads,
    control: &Control,
) -> Result<Found, Problem> {
    let place = threads.enter(control)?;
    let state = Arc::new(State::default());
    let _end = End(Arc::clone(&state));
    // The thread sends nothing. The end of the thread closes the channel.
    let (sender, receiver) = mpsc::channel::<()>();
    let thread = thread::Builder::new().name("regex".to_owned()).spawn({
        let (matcher, text) = (Arc::clone(matcher), Arc::clone(text));
        let state = Arc::clone(&state);
        move || {
            let _guards = (place, sender);
            match &*matcher {
                Matcher::Linear(regex, engine) => find_linear(regex, *engine, &text, &state),
                Matcher::Backtracking { regex, steps } => {
                    find_backtracking(regex, *steps, &text, &state)
                }
            }
        }
    });
    let thread = thread.map_err(|error| {
        Problem::new(format!("The search cannot start: {error}")).hint("Close other programs.")
    })?;
    let deadline = Instant::now() + limit;
    loop {
        control.check()?;
        let rest = deadline.saturating_duration_since(Instant::now());
        if rest.is_zero() {
            let matches = state.take();
            let place = state.place.load(Ordering::Relaxed);
            let stop = Some(Stop::Time(place));
            return Ok(Found { matches, stop });
        }
        match receiver.recv_timeout(rest.min(CANCEL_INTERVAL)) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let stop = match thread.join() {
                    Ok(stop) => stop,
                    // The window shows the panic of a tool as a failure.
                    Err(panic) => panic::resume_unwind(panic),
                };
                let matches = state.take();
                return Ok(Found { matches, stop });
            }
        }
    }
}

fn find_linear(regex: &regex::Regex, engine: Engine, text: &str, state: &State) -> Option<Stop> {
    let mut place = 0;
    let mut last_end = None;
    while place <= text.len()
        && !state.is_over()
        && let Some(captures) = regex.captures_at(text, place)
    {
        let range = captures.get_match().range();
        place = if range.is_empty() {
            after(text, range.end)
        } else {
            range.end
        };
        // Rust, Go, and RE2 do not find an empty match directly after a match. Other
        // languages find it.
        if engine == Engine::Linear && range.is_empty() && last_end == Some(range.end) {
            continue;
        }
        last_end = Some(range.end);
        state.place.store(range.end, Ordering::Relaxed);
        let groups = captures
            .iter()
            .map(|group| group.map(|group| group.range()));
        if !state.add(groups.collect()) {
            return Some(Stop::Count(range.end));
        }
    }
    None
}

/// Starts a separate search at each place of the text, so the thread can stop between two
/// places.
fn find_backtracking(
    regex: &fancy_regex::Regex,
    steps: usize,
    text: &str,
    state: &State,
) -> Option<Stop> {
    let mut place = 0;
    let mut last_end = None;
    while place <= text.len() && !state.is_over() {
        state.place.store(place, Ordering::Relaxed);
        let is_continued = place == last_end.unwrap_or(0);
        let input = RegexInput::new(text)
            .from_pos(place)
            .anchored(true)
            .continue_from_previous_match_end(is_continued);
        let next = after(text, place);
        let captures = match regex.find_input(input.clone()) {
            Ok(None) => {
                place = next;
                continue;
            }
            Ok(Some(_)) => regex.captures_input(input),
            Err(error) => Err(error),
        };
        match captures {
            Ok(Some(captures)) => {
                let mut groups: Groups = captures
                    .iter()
                    .map(|group| group.map(|group| group.range()))
                    .collect();
                let range = groups.first().cloned().flatten().unwrap_or(place..place);
                // `\K` in a look-ahead can put the start after the end.
                let range = range.start.min(range.end)..range.end;
                if let Some(first) = groups.first_mut() {
                    *first = Some(range.clone());
                }
                last_end = Some(range.end);
                place = if range.is_empty() || range.end <= place {
                    after(text, place.max(range.end))
                } else {
                    range.end
                };
                if !state.add(groups) {
                    return Some(Stop::Count(place.min(text.len())));
                }
            }
            Ok(None) => place = next,
            Err(fancy_regex::Error::RuntimeError(error)) => match error {
                RuntimeError::InnerError(_) => place = next,
                RuntimeError::StackOverflow => return Some(Stop::Memory(place)),
                _ => {
                    return Some(Stop::Steps {
                        place,
                        limit: steps,
                    });
                }
            },
            Err(_) => {
                return Some(Stop::Steps {
                    place,
                    limit: steps,
                });
            }
        }
    }
    None
}

/// Returns the place after the character at a place. After the last character, the result
/// is larger than the length of the text.
fn after(text: &str, place: usize) -> usize {
    place + text[place..].chars().next().map_or(1, char::len_utf8)
}

#[cfg(test)]
mod tests;
