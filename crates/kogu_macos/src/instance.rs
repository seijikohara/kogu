//! Limits the app to one running instance for each user.
//!
//! The Finder and the Dock already return to the running app. A copy of the app
//! in another folder and the command `open -n` start a second process.
//!
//! The key `LSMultipleInstancesProhibited` does not fit, because it prevents
//! that two users run the app at the same time.

use std::process::Command;

use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSBundle, NSComparisonResult};

/// Shows the window of an instance that started before this process.
///
/// Returns whether such an instance exists. The caller must then quit. An
/// executable outside an app bundle has no identifier and always returns
/// `false`, so developers can run it next to the installed app.
pub fn show_earlier_instance() -> bool {
    let Some(earlier) = find_earlier_instance() else {
        return false;
    };
    // To open a running app moves its window to the front and restores it from
    // the Dock. `NSWorkspace` would open this process instead of the earlier one
    // if both use the same bundle. The command opens the bundle after this
    // process ends.
    let shown = earlier
        .bundleURL()
        .and_then(|url| url.path())
        .map(|bundle| {
            Command::new("/usr/bin/open")
                .arg(bundle.to_string())
                .spawn()
        });
    if let Some(Err(error)) = shown {
        log::warn!("Cannot show the window of the running app: {error}");
    }
    true
}

fn find_earlier_instance() -> Option<Retained<NSRunningApplication>> {
    let identifier = NSBundle::mainBundle().bundleIdentifier()?;
    let own = NSRunningApplication::currentApplication();
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&identifier)
        .iter()
        .find(|app| app.processIdentifier() != own.processIdentifier() && started_before(app, &own))
}

fn started_before(app: &NSRunningApplication, other: &NSRunningApplication) -> bool {
    match (app.launchDate(), other.launchDate()) {
        (Some(launch), Some(other_launch)) => {
            launch.compare(&other_launch) == NSComparisonResult::Ascending
        }
        // macOS knows no date for a process that another process started directly.
        _ => app.processIdentifier() < other.processIdentifier(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_executable_outside_a_bundle_has_no_earlier_instance() {
        assert!(!show_earlier_instance());
    }
}
