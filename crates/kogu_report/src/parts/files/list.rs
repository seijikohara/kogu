//! The rows of the groups, and the files that the user selected.

use std::{collections::HashMap, fs, path::PathBuf};

use kogu_tool::{FileEntry, Files, format};

/// A row on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The title of a group, with its number.
    Group(usize),
    /// A file, with its number in all groups.
    File(usize),
}

/// The state of the files. The number of a file is its place in all groups.
#[derive(Default)]
pub struct List {
    rows: Vec<Row>,
    /// The group and the place in the group for each file.
    places: Vec<(usize, usize)>,
    selected: Vec<bool>,
}

/// The size of some files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub bytes: u64,
    /// Whether the size of each file is known.
    pub is_complete: bool,
}

impl Size {
    /// Returns `None` if no size is known.
    pub fn text(self) -> Option<String> {
        let size = format::bytes(self.bytes);
        match (self.is_complete, self.bytes) {
            (true, _) => Some(size),
            (false, 0) => None,
            (false, _) => Some(format!("at least {size}")),
        }
    }
}

impl List {
    /// Creates the rows. A file of the old list keeps its selection.
    pub fn new(files: &Files, old: Option<(&Files, &Self)>) -> Self {
        let old: HashMap<&PathBuf, bool> = old
            .map(|(files, list)| {
                let entries = list.selected.iter().enumerate();
                entries
                    .filter_map(|(file, is_on)| Some((&list.entry(files, file)?.path, *is_on)))
                    .collect()
            })
            .unwrap_or_default();
        let mut list = Self::default();
        for (group, content) in files.groups.iter().enumerate() {
            list.rows.push(Row::Group(group));
            for (index, entry) in content.files.iter().enumerate() {
                list.rows.push(Row::File(list.places.len()));
                list.places.push((group, index));
                let is_selected = old.get(&entry.path).copied();
                list.selected.push(is_selected.unwrap_or(entry.is_selected));
            }
        }
        list
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Returns the number of files.
    pub fn len(&self) -> usize {
        self.places.len()
    }

    /// Returns the number of the row with a file.
    pub fn row(&self, file: usize) -> usize {
        let group = self.places.get(file).map_or(0, |(group, _)| *group);
        file + group + 1
    }

    pub fn entry<'a>(&self, files: &'a Files, file: usize) -> Option<&'a FileEntry> {
        let (group, index) = *self.places.get(file)?;
        files.groups.get(group)?.files.get(index)
    }

    pub fn find(&self, files: &Files, path: &PathBuf) -> Option<usize> {
        (0..self.len()).find(|file| {
            self.entry(files, *file)
                .is_some_and(|entry| entry.path == *path)
        })
    }

    pub fn is_selected(&self, file: usize) -> bool {
        self.selected.get(file).copied().unwrap_or_default()
    }

    pub fn toggle(&mut self, file: usize) {
        if let Some(is_selected) = self.selected.get_mut(file) {
            *is_selected = !*is_selected;
        }
    }

    pub fn select_none(&mut self) {
        self.selected.fill(false);
    }

    /// Selects the files that the tool suggests.
    pub fn select_suggested(&mut self, files: &Files) {
        self.selected = self.suggested(files).collect();
    }

    fn suggested<'a>(&'a self, files: &'a Files) -> impl Iterator<Item = bool> + 'a {
        (0..self.len()).map(|file| {
            self.entry(files, file)
                .is_some_and(|entry| entry.is_selected)
        })
    }

    /// Returns whether the selection differs from a suggestion of the tool.
    pub fn has_other_suggestion(&self, files: &Files) -> bool {
        self.suggested(files).any(|is_selected| is_selected)
            && !self.suggested(files).eq(self.selected.iter().copied())
    }

    /// Returns the numbers of the selected files.
    pub fn selection(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.len()).filter(|file| self.is_selected(*file))
    }

    /// Returns the number of selected files in each group.
    pub fn counts(&self, files: &Files) -> Vec<usize> {
        let mut counts = vec![0; files.groups.len()];
        for file in self.selection() {
            counts[self.places[file].0] += 1;
        }
        counts
    }

    /// Returns the size of the selected files.
    pub fn size(&self, sizes: &[Option<u64>]) -> Size {
        let mut size = Size {
            bytes: 0,
            is_complete: true,
        };
        for file in self.selection() {
            match sizes.get(file).copied().flatten() {
                Some(bytes) => size.bytes = size.bytes.saturating_add(bytes),
                None => size.is_complete = false,
            }
        }
        size
    }
}

/// Reads the size of each file. A folder and a missing file have no size.
pub fn measure(files: &Files) -> Vec<Option<u64>> {
    let entries = files.groups.iter().flat_map(|group| &group.files);
    let size = |entry: &FileEntry| {
        let metadata = fs::symlink_metadata(&entry.path).ok()?;
        (!metadata.is_dir()).then_some(metadata.len())
    };
    entries.map(size).collect()
}

#[cfg(test)]
mod tests {
    use kogu_tool::FileGroup;

    use super::*;

    fn files(groups: &[&[(&str, bool)]]) -> Files {
        let group = |files: &&[(&str, bool)]| FileGroup {
            title: "copies".to_owned(),
            detail: String::new(),
            files: files
                .iter()
                .map(|(path, is_selected)| FileEntry {
                    path: PathBuf::from(path),
                    detail: String::new(),
                    is_selected: *is_selected,
                })
                .collect(),
        };
        Files {
            title: String::new(),
            groups: groups.iter().map(group).collect(),
        }
    }

    #[test]
    fn the_rows_contain_the_groups_and_their_files() {
        let files = files(&[&[("a", false), ("b", true)], &[("c", false)]]);
        let list = List::new(&files, None);
        let rows = [
            Row::Group(0),
            Row::File(0),
            Row::File(1),
            Row::Group(1),
            Row::File(2),
        ];
        assert_eq!(list.rows(), rows);
        assert_eq!(list.rows()[list.row(2)], Row::File(2));
        assert_eq!(list.find(&files, &PathBuf::from("c")), Some(2));
        assert_eq!(list.counts(&files), [1, 0]);
    }

    #[test]
    fn a_file_of_the_old_list_keeps_its_selection() {
        let old_files = files(&[&[("a", false), ("b", true)]]);
        let mut old = List::new(&old_files, None);
        old.toggle(0);
        old.toggle(1);
        assert!(old.has_other_suggestion(&old_files));
        let files = files(&[&[("a", false), ("b", true), ("c", true)]]);
        let mut list = List::new(&files, Some((&old_files, &old)));
        assert_eq!(list.selection().collect::<Vec<_>>(), [0, 2]);
        list.select_suggested(&files);
        assert_eq!(list.selection().collect::<Vec<_>>(), [1, 2]);
        assert!(!list.has_other_suggestion(&files));
        list.select_none();
        assert_eq!(list.selection().count(), 0);
    }

    #[test]
    fn an_unknown_size_makes_the_sum_a_lower_limit() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a");
        fs::write(&path, [0; 1_200]).unwrap();
        let (path, missing) = (path.to_str().unwrap(), "/none/b");
        let files = files(&[&[(path, true), (missing, false)]]);
        let mut list = List::new(&files, None);
        let sizes = measure(&files);
        assert_eq!(sizes, [Some(1_200), None]);
        assert_eq!(list.size(&sizes).text().unwrap(), "1.20 KB");
        list.toggle(1);
        assert_eq!(list.size(&sizes).text().unwrap(), "at least 1.20 KB");
        list.toggle(0);
        assert_eq!(list.size(&sizes).text(), None);
    }
}
