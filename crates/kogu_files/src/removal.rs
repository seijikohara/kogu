//! Moves files to the Trash after a check.
//!
//! The caller supplies the function that moves one file, so a test needs no real Trash:
//!
//! ```
//! # use std::path::{Path, PathBuf};
//! # use kogu_files::removal;
//! # use kogu_tool::{Control, Input};
//! # let tools = kogu_files::tools();
//! # let tool = tools.iter().find(|tool| tool.info().id == "duplicates").unwrap();
//! # let input = Input::new("");
//! # let selected: Vec<PathBuf> = Vec::new();
//! // The app uses `kogu_macos::files::move_to_trash` here.
//! let mut trash = |file: &Path| -> Result<(), String> { Err(format!("{file:?}")) };
//! let removal = removal::remove(
//!     tool.as_ref(),
//!     &input,
//!     &selected,
//!     &Control::default(),
//!     &mut trash,
//! )?;
//! assert!(removal.moved.is_empty() && removal.stop.is_none());
//! # Ok::<(), kogu_tool::Problem>(())
//! ```

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use kogu_tool::{Control, Input, Problem, Progress, Tool, format};

use crate::disk::Stamp;

/// What happened to the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal<E> {
    /// The files that are now in the Trash, in the order of the move.
    pub moved: Vec<PathBuf>,
    /// The files that are still at their place.
    pub left: Vec<PathBuf>,
    /// The reason why some files are still at their place.
    pub stop: Option<Stop<E>>,
}

/// The reason why the app did not move all files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop<E> {
    /// The file changed after the check.
    Changed(PathBuf),
    /// The move of the file failed.
    Failed(PathBuf, E),
    /// The user canceled the work.
    Canceled,
}

/// Checks all files with [`Tool::check_removal`], and then moves them with `trash`. The
/// function stops at the first file that changed or did not move. It runs on a
/// background thread.
///
/// # Errors
///
/// Returns a problem if one of the files must stay. The function then moved no file.
pub fn remove<E>(
    tool: &dyn Tool,
    input: &Input,
    paths: &[PathBuf],
    control: &Control,
    trash: &mut dyn FnMut(&Path) -> Result<(), E>,
) -> Result<Removal<E>, Problem> {
    let mut known = HashSet::new();
    let mut files = Vec::new();
    for path in paths.iter().filter(|path| known.insert(*path)) {
        // The state from before the check also shows a change during the check.
        let stamp = stamp(path).map_err(|error| Problem::unreadable(path, &error))?;
        files.push((path.clone(), stamp));
    }
    tool.check_removal(input, paths, control)?;
    control.check()?;
    let total = files.len() as u64;
    let mut files = files.into_iter();
    let mut moved = Vec::new();
    let mut stop = None;
    let mut left = Vec::new();
    for (path, expected) in files.by_ref() {
        let reason = if control.is_canceled() {
            Some(Stop::Canceled)
        } else if !stamp(&path).is_ok_and(|stamp| stamp == expected) {
            Some(Stop::Changed(path.clone()))
        } else {
            trash(&path)
                .err()
                .map(|error| Stop::Failed(path.clone(), error))
        };
        if reason.is_some() {
            stop = reason;
            left.push(path);
            break;
        }
        moved.push(path);
        control.report(Progress {
            done: moved.len() as u64,
            total: Some(total),
            text: format!("{} in the Trash", format::count(moved.len(), "file")),
        });
    }
    left.extend(files.map(|(path, _)| path));
    Ok(Removal { moved, left, stop })
}

fn stamp(path: &Path) -> io::Result<Stamp> {
    fs::symlink_metadata(path).map(|metadata| Stamp::new(&metadata))
}

#[cfg(test)]
mod tests {
    use kogu_tool::testing;
    use tempfile::TempDir;

    use super::*;
    use crate::duplicates::Duplicates;

    /// Three equal files, and a folder that replaces the Trash.
    struct Place {
        _folder: TempDir,
        root: PathBuf,
        trash: PathBuf,
    }

    impl Place {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let base = fs::canonicalize(folder.path()).unwrap();
            let (root, trash) = (base.join("files"), base.join("trash"));
            fs::create_dir(&root).unwrap();
            fs::create_dir(&trash).unwrap();
            for name in ["a", "b", "c"] {
                fs::write(root.join(name), [1; 5000]).unwrap();
            }
            Self {
                _folder: folder,
                root,
                trash,
            }
        }

        fn remove(
            &self,
            names: &[&str],
            control: &Control,
            mut before: impl FnMut(&Path) -> Result<(), String>,
        ) -> Result<Removal<String>, Problem> {
            let paths: Vec<_> = names.iter().map(|name| self.root.join(name)).collect();
            let input = Input::new("").with("source", vec![self.root.clone()]);
            let input = testing::complete(&Duplicates, input);
            remove(&Duplicates, &input, &paths, control, &mut |file| {
                before(file)?;
                let target = self.trash.join(file.file_name().unwrap());
                fs::rename(file, target).map_err(|error| error.to_string())
            })
        }

        fn names(folder: &Path) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(folder)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    #[test]
    fn checked_files_move() {
        let place = Place::new();
        let removal = place.remove(&["b", "c", "b"], &Control::default(), |_| Ok(()));
        let removal = removal.unwrap();
        assert_eq!(removal.moved, [place.root.join("b"), place.root.join("c")]);
        assert_eq!((removal.left, removal.stop), (Vec::new(), None));
        assert_eq!(Place::names(&place.root), ["a"]);
        assert_eq!(Place::names(&place.trash), ["b", "c"]);
    }

    #[test]
    fn no_file_moves_if_the_last_copy_is_selected() {
        let place = Place::new();
        let mut calls = 0;
        let result = place.remove(&["a", "b", "c"], &Control::default(), |_| {
            calls += 1;
            Ok(())
        });
        assert!(result.unwrap_err().message.starts_with("No copy of"));
        assert_eq!(calls, 0);
        assert_eq!(Place::names(&place.root), ["a", "b", "c"]);
    }

    #[test]
    fn a_failure_stops_the_other_moves() {
        let place = Place::new();
        let removal = place.remove(&["a", "b"], &Control::default(), |file| {
            if file.ends_with("a") {
                Err("The volume has no trash".to_owned())
            } else {
                Ok(())
            }
        });
        let removal = removal.unwrap();
        assert_eq!(removal.moved, Vec::<PathBuf>::new());
        assert_eq!(removal.left, [place.root.join("a"), place.root.join("b")]);
        let reason = "The volume has no trash".to_owned();
        assert_eq!(
            removal.stop,
            Some(Stop::Failed(place.root.join("a"), reason))
        );
        assert_eq!(Place::names(&place.root), ["a", "b", "c"]);
    }

    #[test]
    fn a_change_and_a_cancellation_after_the_check_stop_the_moves() {
        let place = Place::new();
        let second = place.root.join("b");
        let removal = place.remove(&["a", "b"], &Control::default(), |_| {
            fs::write(&second, "new").map_err(|error| error.to_string())
        });
        let removal = removal.unwrap();
        assert_eq!(removal.moved, [place.root.join("a")]);
        assert_eq!(removal.stop, Some(Stop::Changed(second.clone())));
        assert_eq!(fs::read(&second).unwrap(), b"new");

        let place = Place::new();
        let control = Control::default();
        let removal = place.remove(&["a", "b"], &control, |_| {
            control.cancel();
            Ok(())
        });
        let removal = removal.unwrap();
        assert_eq!(removal.stop, Some(Stop::Canceled));
        assert_eq!(removal.left, [place.root.join("b")]);
    }
}
