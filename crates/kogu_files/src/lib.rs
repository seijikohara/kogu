//! The tools for files, folders, and disks.

mod archive;
mod disk;
mod disks;
mod duplicates;
mod file_watch;
mod folder_sizes;
pub mod hex;
mod inspector;
mod kind;
mod path;
pub mod removal;
mod walk;

pub use disk::is_cloud_only;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(inspector::FileInspector),
        Box::new(hex::HexEditor),
        Box::new(archive::Archive),
        Box::new(folder_sizes::FolderSizes),
        Box::new(duplicates::Duplicates::default()),
        Box::new(file_watch::FileWatch),
        Box::new(disks::Disks::default()),
        Box::new(path::PathTool::default()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        // The tests of the disks use invented volumes.
        let mut tools = tools();
        tools.retain(|tool| tool.info().id != "disks");
        kogu_tool::testing::check(&tools);
    }
}
