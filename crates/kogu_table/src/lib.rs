//! The tools for tables, statements, and invented data.

mod grid;
mod invent;
mod sql;
mod table;
mod write;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(sql::Sql),
        Box::new(table::TableTool),
        Box::new(invent::TestData),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
