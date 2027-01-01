//! Limits the app to one running instance for each user.
//!
//! The Finder and the Dock already return to the running app. The following starts
//! create a second process:
//!
//! - A copy of the app in another folder
//! - The command `open -n`
//! - The executable of the bundle in a shell
//!
//! The key `LSMultipleInstancesProhibited` does not fit, because it prevents
//! that two users run the app at the same time.

use std::{
    fs::{File, TryLockError},
    io, iter, mem,
    os::unix::{fs::FileExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSBundle, NSComparisonResult, NSDate, NSString, NSTemporaryDirectory};

/// The longest time between the lock of another process and its entry in the list of
/// the running apps.
const START_LIMIT: Duration = Duration::from_secs(10);
/// The longest time between the last window of an app that quits and the end of its
/// process. GPUI waits up to 200 ms for the last tasks.
const QUIT_LIMIT: Duration = Duration::from_millis(500);
const CHECK_INTERVAL: Duration = Duration::from_millis(50);

/// Shows the window of an instance that started before this process.
///
/// Returns whether such an instance exists. The caller must then quit. Otherwise,
/// this process locks a file until its end. If the lock fails, the log contains the
/// reason, and the app starts. A second window is better than no window.
///
/// An executable outside an app bundle has no identifier and always returns
/// `false`, so developers can run it next to the installed app.
pub fn show_earlier_instance() -> bool {
    let Some(identifier) = NSBundle::mainBundle().bundleIdentifier() else {
        return false;
    };
    let find = |id| find_instance(&identifier, |app| app.processIdentifier() == id);
    let search = || {
        find_running(
            || find_earlier_instance(&identifier),
            || lock_or_find(open_lock(&lock_file(&identifier))?, START_LIMIT, find),
        )
    };
    let runs = |app: &Retained<NSRunningApplication>| find(app.processIdentifier()).is_some();
    let Some(earlier) = find_staying(search, QUIT_LIMIT, runs) else {
        return false;
    };
    // To open a running app moves its window to the front and restores it from
    // the Dock. If both processes use the same bundle, macOS can select this process
    // instead of the earlier one, so the command waits for the end of this process.
    let shown = earlier
        .bundleURL()
        .and_then(|url| url.path())
        .map(|bundle| after_input("/usr/bin/open").arg(bundle.to_string()).spawn());
    match shown {
        // The input of the command ends together with this process.
        Some(Ok(command)) => mem::forget(command),
        Some(Err(error)) => log::warn!("Cannot show the window of the running app: {error}"),
        None => {}
    }
    true
}

/// Returns a command that runs the program after the end of its input.
///
/// macOS needs a moment to remove an ended process from its list. macOS can also end the
/// processes in the group of an app that quits, so the command has a group of its own.
fn after_input(program: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "read -r _; sleep 0.1; exec \"$@\"", "sh", program])
        .stdin(Stdio::piped())
        .process_group(0);
    command
}

/// Finds an instance that does not quit at the moment.
///
/// An app that quits has no window, but stays in the list of macOS until the end of its
/// process. If the instance of `search` ends within the limit, this process searches
/// again, and can take its place.
fn find_staying<T>(
    search: impl Fn() -> Option<T>,
    limit: Duration,
    runs: impl Fn(&T) -> bool,
) -> Option<T> {
    iter::from_fn(search).find(|app| {
        let start = Instant::now();
        while runs(app) {
            if start.elapsed() >= limit {
                return true;
            }
            thread::sleep(CHECK_INTERVAL);
        }
        false
    })
}

/// Finds the instance that runs already.
///
/// `find` searches the list of macOS. `lock` also finds an instance that macOS does not
/// list yet.
fn find_running<T>(
    find: impl Fn() -> Option<T>,
    lock: impl FnOnce() -> io::Result<Option<T>>,
) -> Option<T> {
    find().or_else(|| {
        lock().unwrap_or_else(|error| {
            log::error!("Cannot check whether the app runs already: {error}");
            // Another process can have started without the lock in the meantime.
            find()
        })
    })
}

fn find_earlier_instance(identifier: &NSString) -> Option<Retained<NSRunningApplication>> {
    let own_launch = NSRunningApplication::currentApplication().launchDate();
    find_instance(identifier, |app| {
        is_earlier(app.launchDate().as_deref(), own_launch.as_deref())
    })
}

/// Finds another process of the app that `accepts` returns `true` for.
fn find_instance(
    identifier: &NSString,
    accepts: impl Fn(&NSRunningApplication) -> bool,
) -> Option<Retained<NSRunningApplication>> {
    let own_id = i32::try_from(process::id()).ok()?;
    NSRunningApplication::runningApplicationsWithBundleIdentifier(identifier)
        .iter()
        .find(|app| app.processIdentifier() != own_id && accepts(app))
}

/// Returns whether another instance started before this process.
///
/// macOS has no launch date for a process that a shell started, and does not list
/// the process before `NSApplication` exists. An instance in the list is therefore
/// earlier than this process if one of the two dates is missing.
fn is_earlier(launch: Option<&NSDate>, own_launch: Option<&NSDate>) -> bool {
    match (launch, own_launch) {
        (Some(launch), Some(own_launch)) => {
            launch.compare(own_launch) == NSComparisonResult::Ascending
        }
        _ => true,
    }
}

/// Returns the file that the running app locks.
///
/// The file is in the temporary folder of the user. macOS can delete the file some days
/// after the start of the app. At that time, the list of macOS contains the app.
fn lock_file(identifier: &NSString) -> PathBuf {
    Path::new(&NSTemporaryDirectory().to_string()).join(format!("{identifier}.lock"))
}

/// Opens the file that the running app locks, and keeps its content.
fn open_lock(file: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)
}

/// Locks the file until the end of this process, and returns `None`.
///
/// Two processes that a shell starts at the same time are not in the list of macOS
/// when they search for each other. Only one of them gets the lock, and writes its
/// process ID to the file. The other one waits until `find` returns the app with the
/// ID, or until the first process ends.
///
/// # Errors
///
/// The function fails if the disk does not support locks, or if `find` returns nothing
/// until the limit.
fn lock_or_find<T>(
    lock: File,
    limit: Duration,
    find: impl Fn(i32) -> Option<T>,
) -> io::Result<Option<T>> {
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => {
                if let Err(error) = write_id(&lock) {
                    // Another process then waits until the limit, and searches the list again.
                    log::error!("Cannot write the process ID of the app: {error}");
                }
                // The lock ends when the file closes. macOS closes the file at the end
                // of the process, also after a crash.
                mem::forget(lock);
                return Ok(None);
            }
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(error)) => return Err(error),
        }
        // Another process can also wait for the lock. Only the process with the lock
        // stays.
        if let Some(app) = read_id(&lock).and_then(&find) {
            return Ok(Some(app));
        }
        if start.elapsed() >= limit {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(CHECK_INTERVAL);
    }
}

fn write_id(lock: &File) -> io::Result<()> {
    lock.set_len(0)?;
    lock.write_all_at(process::id().to_string().as_bytes(), 0)
}

/// Returns the process ID in the file.
///
/// Before the process with the lock writes its ID, the file is empty or contains the ID
/// of a process that ended.
fn read_id(lock: &File) -> Option<i32> {
    // The largest number has 10 digits.
    let mut text = [0; 10];
    let length = lock.read_at(&mut text, 0).ok()?;
    str::from_utf8(&text[..length]).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, fs};

    use super::*;

    #[test]
    fn an_executable_outside_a_bundle_has_no_earlier_instance() {
        assert!(!show_earlier_instance());
    }

    #[test]
    fn a_command_waits_for_the_end_of_its_input() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("file");
        let mut command = after_input("/usr/bin/touch").arg(&file).spawn().unwrap();
        thread::sleep(Duration::from_millis(300));
        assert!(command.try_wait().unwrap().is_none());
        assert!(!file.exists());
        // The function closes the input first.
        assert!(command.wait().unwrap().success());
        assert!(file.exists());
    }

    #[test]
    fn only_one_of_two_instances_is_earlier() {
        let first = NSDate::dateWithTimeIntervalSince1970(1.0);
        let second = NSDate::dateWithTimeIntervalSince1970(2.0);
        assert!(is_earlier(Some(&first), Some(&second)));
        assert!(!is_earlier(Some(&second), Some(&first)));
    }

    #[test]
    fn a_start_in_a_shell_finds_the_running_instance() {
        let date = NSDate::dateWithTimeIntervalSince1970(1.0);
        assert!(is_earlier(Some(&date), None));
        assert!(is_earlier(None, Some(&date)));
        assert!(is_earlier(None, None));
    }

    #[test]
    fn a_process_takes_the_place_of_an_app_that_quits() {
        let instances = Cell::new(vec!["quits"]);
        let search = || {
            let mut rest = instances.take();
            let app = rest.pop();
            instances.set(rest);
            app
        };
        let checks = Cell::new(0);
        let runs = |_: &_| {
            checks.set(checks.get() + 1);
            checks.get() < 3
        };
        assert_eq!(find_staying(search, QUIT_LIMIT, runs), None);
        assert_eq!(checks.get(), 3);
    }

    #[test]
    fn an_instance_that_runs_until_the_limit_stays() {
        let limit = Duration::from_millis(1);
        assert_eq!(find_staying(|| Some("runs"), limit, |_| true), Some("runs"));
        // Another process took the place of the app that quits.
        let searches = Cell::new(0);
        let search = || {
            searches.set(searches.get() + 1);
            Some(searches.get())
        };
        assert_eq!(find_staying(search, limit, |id| *id == 2), Some(2));
    }

    #[test]
    fn an_instance_in_the_list_needs_no_lock() {
        let lock = || panic!("the process quits, and must not lock the file");
        assert_eq!(find_running(|| Some("first"), lock), Some("first"));
    }

    #[test]
    fn a_process_starts_without_a_lock() {
        let error = || Err(io::ErrorKind::Unsupported.into());
        assert_eq!(find_running(|| None::<&str>, error), None);
        // Another process started without the lock while this process waited.
        let searches = Cell::new(0);
        let find = || {
            searches.set(searches.get() + 1);
            (searches.get() == 2).then_some("other")
        };
        assert_eq!(find_running(find, error), Some("other"));
    }

    fn own_id() -> i32 {
        i32::try_from(process::id()).unwrap()
    }

    #[test]
    fn two_processes_open_the_same_file() {
        let identifier = NSString::from_str(&format!("instance-test-{}", process::id()));
        let file = lock_file(&identifier);
        let first = open_lock(&file).unwrap();
        first.try_lock().unwrap();
        write_id(&first).unwrap();
        let second = open_lock(&lock_file(&identifier)).unwrap();
        fs::remove_file(&file).unwrap();
        assert!(matches!(second.try_lock(), Err(TryLockError::WouldBlock)));
        assert_eq!(read_id(&second), Some(own_id()));
    }

    #[test]
    fn only_one_of_two_starts_at_the_same_time_gets_the_lock() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let nothing = |_| None::<&str>;
        let lock = file.reopen().unwrap();
        assert_eq!(lock_or_find(lock, START_LIMIT, nothing).unwrap(), None);
        // The second process waits until macOS lists the first one.
        let checks = Cell::new(0);
        let find = |id| {
            assert_eq!(id, own_id(), "only the process with the lock stays");
            checks.set(checks.get() + 1);
            (checks.get() == 3).then_some("first")
        };
        let found = lock_or_find(file.reopen().unwrap(), START_LIMIT, find).unwrap();
        assert_eq!((found, checks.get()), (Some("first"), 3));
    }

    #[test]
    fn a_process_starts_after_the_end_of_the_first_one() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let first = file.reopen().unwrap();
        first.try_lock().unwrap();
        // The ID of the first process can have more digits.
        first.write_all_at(b"1234567890", 0).unwrap();
        let first = Cell::new(Some(first));
        let find = |id| {
            assert_eq!(id, 1_234_567_890);
            drop(first.take());
            None::<&str>
        };
        let found = lock_or_find(file.reopen().unwrap(), START_LIMIT, find).unwrap();
        assert_eq!(found, None);
        assert_eq!(read_id(file.as_file()), Some(own_id()));
    }

    #[test]
    fn a_process_keeps_the_lock_on_a_full_disk() {
        let file = tempfile::NamedTempFile::new().unwrap();
        // A file without the permission to write fails like a file on a full disk.
        let lock = File::open(file.path()).unwrap();
        let nothing = |_| None::<&str>;
        assert_eq!(lock_or_find(lock, START_LIMIT, nothing).unwrap(), None);
        let result = file.as_file().try_lock();
        assert!(matches!(result, Err(TryLockError::WouldBlock)));
    }

    #[test]
    fn a_process_does_not_wait_longer_than_the_limit() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let first = file.reopen().unwrap();
        first.try_lock().unwrap();
        // The first process stopped before it wrote its ID.
        let find = |_| -> Option<&str> { panic!("the file contains no ID") };
        let error = lock_or_find(file.reopen().unwrap(), Duration::ZERO, find).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
