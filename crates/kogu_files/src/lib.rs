//! The tools for files, folders, and disks.

mod disk;
mod folder_sizes;
mod walk;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![Box::new(folder_sizes::FolderSizes)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
