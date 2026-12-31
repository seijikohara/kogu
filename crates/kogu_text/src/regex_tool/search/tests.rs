use super::{
    super::{engine, pattern::Flags},
    *,
};

/// A limit that a slow computer can also keep twice.
const LIMIT: Duration = Duration::from_millis(500);
/// The pattern tests at each character whether a word is in the rest of the text.
const SLOW: &str = "^(?:(?!.*secret).)*$";

fn matcher(pattern: &str, engine: Engine, text: &str) -> Arc<Matcher> {
    let compiled = engine::compile(pattern, Flags::default(), engine, text.len());
    compiled.unwrap().matcher
}

#[test]
fn one_long_search_returns_before_its_end() {
    static THREADS: Threads = Threads::new();
    let text: Arc<str> = Arc::from("a".repeat(40_000));
    let matcher = matcher(SLOW, Engine::Backtracking, &text);
    let started = Instant::now();
    let found = find(&matcher, &text, LIMIT, &THREADS, &Control::default()).unwrap();
    let elapsed = started.elapsed();
    assert_eq!(found.stop, Some(Stop::Time(0)));
    assert!(elapsed >= LIMIT && elapsed < 2 * LIMIT, "{elapsed:?}");
}

#[test]
fn the_matches_before_a_long_search_stay() {
    static THREADS: Threads = Threads::new();
    let text: Arc<str> = Arc::from(format!("x\nx\n{}", "a".repeat(40_000)));
    let pattern = "x|(?m:^)(?:(?!.*secret).)*y";
    let matcher = matcher(pattern, Engine::Backtracking, &text);
    let found = find(&matcher, &text, LIMIT, &THREADS, &Control::default()).unwrap();
    assert_eq!(found.matches, [[Some(0..1)], [Some(2..3)]]);
    assert_eq!(found.stop, Some(Stop::Time(4)));
}

#[test]
fn a_canceled_search_returns_before_its_end() {
    static THREADS: Threads = Threads::new();
    let text: Arc<str> = Arc::from("a".repeat(40_000));
    let matcher = matcher(SLOW, Engine::Backtracking, &text);
    let control = Control::default();
    let started = Instant::now();
    let problem = thread::scope(|scope| {
        let search = scope.spawn(|| {
            let minute = Duration::from_secs(60);
            find(&matcher, &text, minute, &THREADS, &control)
        });
        thread::sleep(Duration::from_millis(50));
        control.cancel();
        search.join().unwrap().unwrap_err()
    });
    assert!(problem.is_canceled());
    assert!(started.elapsed() < 2 * LIMIT, "{:?}", started.elapsed());
}

#[test]
fn a_third_thread_waits_for_the_end_of_another_one() {
    static THREADS: Threads = Threads::new();
    let control = Control::default();
    let first = THREADS.enter(&control).unwrap();
    let _second = THREADS.enter(&control).unwrap();
    let text: Arc<str> = Arc::from("a");
    let matcher = matcher("a", Engine::Linear, &text);
    // A canceled run does not wait.
    let canceled = Control::default();
    thread::scope(|scope| {
        let search = scope.spawn(|| find(&matcher, &text, LIMIT, &THREADS, &canceled));
        thread::sleep(Duration::from_millis(50));
        assert!(!search.is_finished());
        canceled.cancel();
        assert!(search.join().unwrap().unwrap_err().is_canceled());
    });
    // The wait is no part of the time limit.
    thread::scope(|scope| {
        let search = scope.spawn(|| find(&matcher, &text, LIMIT, &THREADS, &control));
        thread::sleep(LIMIT + LIMIT / 2);
        assert!(!search.is_finished());
        drop(first);
        let found = search.join().unwrap().unwrap();
        assert_eq!(found.matches, [[Some(0..1)]]);
        assert_eq!(found.stop, None);
    });
}

#[test]
fn a_search_does_not_wait_long_for_earlier_ones() {
    static THREADS: Threads = Threads::new();
    let control = Control::default();
    let first = THREADS.enter(&control).unwrap();
    let _second = THREADS.enter(&control).unwrap();
    let text: Arc<str> = Arc::from("a");
    let matcher = matcher("a", Engine::Linear, &text);
    for _ in 0..2 {
        let started = Instant::now();
        let problem = find(&matcher, &text, LIMIT, &THREADS, &control).unwrap_err();
        let elapsed = started.elapsed();
        assert_eq!(problem.message, "The earlier searches have not ended yet.");
        assert_eq!(
            problem.hint,
            "Wait some seconds, and then change the pattern to search again."
        );
        let limit = Duration::from_secs(2);
        assert!(elapsed >= limit && elapsed < 2 * limit, "{elapsed:?}");
    }
    // The next search works after the end of an earlier one.
    drop(first);
    let found = find(&matcher, &text, LIMIT, &THREADS, &control).unwrap();
    assert_eq!(found.matches, [[Some(0..1)]]);
}

#[test]
fn a_thread_ends_soon_after_its_time_limit() {
    static THREADS: Threads = Threads::new();
    // Each search needs a short time, and all searches together need a very long time.
    let text: Arc<str> = Arc::from("a".repeat(300_000));
    for (pattern, engine) in [
        ("(?=a*b)a", Engine::Backtracking),
        ("a.*b|a", Engine::Linear),
    ] {
        let matcher = matcher(pattern, engine, &text);
        let limit = Duration::from_millis(100);
        let found = find(&matcher, &text, limit, &THREADS, &Control::default()).unwrap();
        assert!(matches!(found.stop, Some(Stop::Time(_))), "{pattern}");
        let started = Instant::now();
        while *lock(&THREADS.count) > 0 {
            assert!(started.elapsed() < Duration::from_secs(20), "{pattern}");
            thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn a_very_long_line_needs_too_much_memory() {
    static THREADS: Threads = Threads::new();
    // The engine keeps one place for each character, and it permits 1,000,000 places.
    let text: Arc<str> = Arc::from("a".repeat(1_100_000));
    let matcher = matcher("^(?!#).+$", Engine::Backtracking, &text);
    let minute = Duration::from_secs(60);
    let found = find(&matcher, &text, minute, &THREADS, &Control::default()).unwrap();
    assert_eq!(found.stop, Some(Stop::Memory(0)));
}
