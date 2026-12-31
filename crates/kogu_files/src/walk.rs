//! Visits the files and the folders below a folder.
//!
//! The walk follows no symbolic link, and it stays on the volume of the first folder. It
//! does not open a folder whose list is not on this Mac, because macOS would download it.

use std::{
    fs::{self, Metadata},
    path::{Path, PathBuf},
};

use kogu_tool::{Control, Problem, Progress, Report, Tone, format};

use crate::disk;

/// The number of entries between two reports of the progress.
const PROGRESS_STEP: u64 = 1000;

/// A file, a folder, or a symbolic link.
#[derive(Debug)]
pub struct Entry {
    /// The complete path.
    pub path: PathBuf,
    /// The information about the entry. A symbolic link has its own information.
    pub metadata: Metadata,
}

impl Entry {
    /// Returns the last part of the path.
    pub fn name(&self) -> String {
        format::file_name(&self.path)
    }

    /// Returns whether the Finder hides the entry.
    pub fn is_hidden(&self) -> bool {
        let name = self.path.file_name().unwrap_or_default();
        disk::is_hidden(name, &self.metadata)
    }
}

/// The entries that a walk left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Skipped {
    /// The entries that macOS did not let the app read.
    pub unreadable: usize,
    /// The first unreadable entry.
    pub first_unreadable: Option<PathBuf>,
    /// The folders of other volumes.
    pub volumes: usize,
    /// The files and the folders whose contents are not on this Mac.
    pub cloud: usize,
}

impl Skipped {
    /// Counts an entry that macOS did not let the app read.
    pub fn add_unreadable(&mut self, path: &Path) {
        self.unreadable += 1;
        self.first_unreadable
            .get_or_insert_with(|| path.to_path_buf());
    }

    /// Adds a sentence for each reason. The parameter tells what the tool did with a
    /// file without its content.
    pub fn report(&self, report: &mut Report, cloud: &str) {
        let mut add = |text: String| {
            *report = std::mem::take(report).note(Tone::Caution, text);
        };
        if let Some(first) = &self.first_unreadable {
            let items = format::count(self.unreadable, "item");
            let first = first.display();
            add(match self.unreadable {
                1 => format!("macOS did not let Kogu read {first}."),
                _ => format!("macOS did not let Kogu read {items}. The first one is {first}."),
            });
        }
        if self.volumes > 0 {
            let folders = format::count(self.volumes, "folder");
            add(format!(
                "Kogu did not open {folders} of other volumes. Choose a volume to include it."
            ));
        }
        if self.cloud > 0 {
            let items = format::count(self.cloud, "item");
            add(format!(
                "The contents of {items} are not on this Mac. {cloud}"
            ));
        }
    }
}

/// Visits all entries below the folder `root`. The function calls `visit` for each entry
/// with the value of its folder. For a folder, `visit` returns the value for the entries
/// below it, or `None` to leave them out.
///
/// The path must have no symbolic link.
///
/// # Errors
///
/// Returns a problem if the folder is not readable, if its list is not on this Mac, or if
/// the user cancels the tool.
pub fn walk<T: Copy>(
    root: &Path,
    value: T,
    skipped: &mut Skipped,
    control: &Control,
    visit: &mut dyn FnMut(&Entry, T) -> Option<T>,
) -> Result<(), Problem> {
    walk_with(
        root,
        value,
        skipped,
        control,
        visit,
        kogu_tool::is_cloud_only,
    )
}

/// Visits all entries. The parameter `is_cloud_only` lets a test replace the flag that
/// only macOS can set.
fn walk_with<T: Copy>(
    root: &Path,
    value: T,
    skipped: &mut Skipped,
    control: &Control,
    visit: &mut dyn FnMut(&Entry, T) -> Option<T>,
    is_cloud_only: fn(&Metadata) -> bool,
) -> Result<(), Problem> {
    let unreadable = |error| Problem::unreadable(root, &error);
    let metadata = fs::symlink_metadata(root).map_err(unreadable)?;
    if is_cloud_only(&metadata) {
        return Err(disk::folder_without_content(root));
    }
    let device = disk::device(&metadata);
    // A missing permission for the first folder is a problem, and not a small omission.
    fs::read_dir(root).map_err(unreadable)?;
    let mut count = control.progress().map_or(0, |progress| progress.done);
    let mut folders = vec![(root.to_path_buf(), value)];
    while let Some((folder, value)) = folders.pop() {
        control.check()?;
        let Ok(entries) = fs::read_dir(&folder) else {
            skipped.add_unreadable(&folder);
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                skipped.add_unreadable(&folder);
                break;
            };
            let path = entry.path();
            let Ok(metadata) = entry.metadata() else {
                skipped.add_unreadable(&path);
                continue;
            };
            count += 1;
            if count.is_multiple_of(PROGRESS_STEP) {
                control.check()?;
                control.report(Progress {
                    done: count,
                    total: None,
                    text: format!("{} files and folders", format::number(count)),
                });
            }
            let is_folder = metadata.is_dir();
            if is_folder && disk::device(&metadata) != device {
                skipped.volumes += 1;
                continue;
            }
            let is_cloud = is_cloud_only(&metadata);
            skipped.cloud += usize::from(is_cloud);
            let entry = Entry { path, metadata };
            if let Some(value) = visit(&entry, value)
                && is_folder
                && !is_cloud
            {
                folders.push((entry.path, value));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;

    fn paths(root: &Path, is_cloud_only: fn(&Metadata) -> bool) -> (Vec<String>, Skipped) {
        let mut paths = Vec::new();
        let mut skipped = Skipped::default();
        let mut visit = |entry: &Entry, depth: usize| {
            let path = entry.path.strip_prefix(root).unwrap();
            paths.push(format!("{depth} {}", path.display()));
            (entry.name() != "closed").then_some(depth + 1)
        };
        let control = Control::default();
        walk_with(root, 0, &mut skipped, &control, &mut visit, is_cloud_only).unwrap();
        paths.sort();
        (paths, skipped)
    }

    #[test]
    fn a_walk_visits_each_entry_and_follows_no_link() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::create_dir_all(root.join("closed/c")).unwrap();
        fs::write(root.join("a/b/file"), "x").unwrap();
        symlink(root, root.join("a/loop")).unwrap();
        let (paths, skipped) = paths(root, |_| false);
        assert_eq!(
            paths,
            ["0 a", "0 closed", "1 a/b", "1 a/loop", "2 a/b/file"]
        );
        assert_eq!(skipped, Skipped::default());
    }

    #[test]
    fn an_unreadable_folder_does_not_stop_the_walk() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir(root.join("locked")).unwrap();
        fs::write(root.join("file"), "x").unwrap();
        fs::set_permissions(root.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
        let (paths, skipped) = paths(root, |_| false);
        fs::set_permissions(root.join("locked"), fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(paths, ["0 file", "0 locked"]);
        assert_eq!(skipped.unreadable, 1);
        assert_eq!(skipped.first_unreadable, Some(root.join("locked")));
        let mut report = Report::new();
        skipped.report(&mut report, "");
        assert_eq!(report.parts.len(), 1);
    }

    #[test]
    fn a_folder_without_its_content_stays_closed() {
        let folder = tempfile::tempdir().unwrap();
        let cloud = folder.path().join("cloud");
        fs::create_dir(&cloud).unwrap();
        fs::write(cloud.join("file"), "x").unwrap();
        // The permissions replace the flag that a test cannot set.
        fs::set_permissions(&cloud, fs::Permissions::from_mode(0o711)).unwrap();
        let is_cloud_only = |metadata: &Metadata| metadata.permissions().mode() & 0o777 == 0o711;
        let (paths, skipped) = paths(folder.path(), is_cloud_only);
        assert_eq!(paths, ["0 cloud"]);
        assert_eq!(skipped.cloud, 1);
        let mut report = Report::new();
        skipped.report(&mut report, "Kogu left them out.");
        let text = format!("{report:?}");
        let expected = "The contents of 1 item are not on this Mac. Kogu left them out.";
        assert!(text.contains(expected), "{text}");
        // The user can also choose such a folder.
        let mut visit = |_: &Entry, (): ()| panic!("The walk reads the folder");
        let control = Control::default();
        let mut skipped = Skipped::default();
        let result = walk_with(
            &cloud,
            (),
            &mut skipped,
            &control,
            &mut visit,
            is_cloud_only,
        );
        let expected = "The contents of cloud are not on this Mac.";
        assert_eq!(result.unwrap_err().message, expected);
    }

    #[test]
    fn a_canceled_walk_and_a_missing_folder_are_problems() {
        let folder = tempfile::tempdir().unwrap();
        let control = Control::default();
        let mut skipped = Skipped::default();
        let mut visit = |_: &Entry, (): ()| Some(());
        let missing = folder.path().join("missing");
        let problem = walk(&missing, (), &mut skipped, &control, &mut visit).unwrap_err();
        assert_eq!(problem.message, "missing does not exist.");
        control.cancel();
        let problem = walk(folder.path(), (), &mut skipped, &control, &mut visit).unwrap_err();
        assert!(problem.is_canceled());
    }
}
