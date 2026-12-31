use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

use kogu_tool::{
    Control, Direction, Event, EventSink, Input, Problem, Session, Tool as _, testing,
};

use super::{FileWatch, session::watch};

/// macOS sends the changes some milliseconds later. A busy computer needs more time.
const PATIENCE: Duration = Duration::from_secs(20);

fn start(root: &Path, ignores: &str) -> (Box<dyn Session>, Receiver<Event>) {
    let (sender, events) = mpsc::channel();
    let sink = EventSink::new(move |event| drop(sender.send(event)));
    let input = Input::new("")
        .with("source", vec![root.to_path_buf()])
        .with("ignores", ignores);
    let input = testing::complete(&FileWatch, input);
    let session = FileWatch.start(&input, sink, &Control::default()).unwrap();
    (session, events)
}

/// Waits for an event with the title, and returns it.
fn wait(events: &Receiver<Event>, title: &str) -> Event {
    let end = Instant::now() + PATIENCE;
    let mut titles = Vec::new();
    while let Some(rest) = end.checked_duration_since(Instant::now()) {
        match events.recv_timeout(rest) {
            Ok(event) if event.title == title => return event,
            Ok(event) => titles.push(event.title),
            Err(_) => break,
        }
    }
    panic!("no event {title:?} in {titles:?}");
}

fn folder() -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(folder.path()).unwrap();
    (folder, root)
}

#[test]
fn a_session_reports_the_changes_of_a_folder() {
    let (_folder, root) = folder();
    fs::write(root.join("old"), "1").unwrap();
    let (session, events) = start(&root, "*.tmp");
    assert!(session.is_active());
    assert_eq!(events.recv().unwrap().direction, Direction::State);
    fs::write(root.join("a.tmp"), "1").unwrap();
    fs::write(root.join("new"), "1234").unwrap();
    let event = wait(&events, "Created new");
    assert!(event.detail.starts_with("4 bytes"), "{event:?}");
    assert_eq!(event.content.fact("Path"), root.join("new").to_str());
    fs::rename(root.join("old"), root.join("renamed")).unwrap();
    let event = wait(&events, "Renamed old to renamed");
    assert_eq!(
        event.content.fact("Earlier path"),
        root.join("old").to_str()
    );
    fs::remove_file(root.join("renamed")).unwrap();
    wait(&events, "Deleted renamed");
    drop(session);
    // The end of the session closes the channel of the events.
    let end = Instant::now() + PATIENCE;
    while !matches!(events.try_recv(), Err(mpsc::TryRecvError::Disconnected)) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_session_ends_with_its_folder() {
    let (_folder, root) = folder();
    let watched = root.join("watched");
    fs::create_dir(&watched).unwrap();
    let (session, events) = start(&watched, "");
    fs::remove_dir(&watched).unwrap();
    let event = wait(&events, "The folder does not exist any more");
    assert_eq!(event.direction, Direction::Failed);
    assert!(!session.is_active());
}

#[test]
fn a_session_ends_after_many_changes() {
    let (_folder, root) = folder();
    let (sender, events) = mpsc::channel();
    let sink = EventSink::new(move |event| drop(sender.send(event)));
    let ignores = super::ignores("").unwrap();
    let session = watch(&root, ignores, 3, sink, &Control::default()).unwrap();
    for index in 0..10 {
        fs::write(root.join(index.to_string()), "1").unwrap();
    }
    wait(&events, "The watch stopped after 3 changes");
    assert!(!session.is_active());
}

#[test]
fn a_wrong_input_does_not_start() {
    let (_folder, root) = folder();
    let start = |path: PathBuf, ignores: &str| -> Problem {
        let input = Input::new("")
            .with("source", vec![path])
            .with("ignores", ignores);
        let sink = EventSink::new(|_| {});
        let result = FileWatch.start(&input, sink, &Control::default());
        result.map(|_| ()).unwrap_err()
    };
    assert_eq!(
        start(root.join("missing"), "").message,
        "missing does not exist."
    );
    assert_eq!(start(root.clone(), "a, [").field, Some("ignores"));
}
