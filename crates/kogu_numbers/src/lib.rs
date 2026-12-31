//! The tools for numbers, dates, and identifiers.

mod clock;
mod cron;
mod date_time;
mod number_base;
mod uuid_tool;
mod version;
mod word;
mod zone;

use kogu_tool::Tool;

use clock::Clock;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    let clock = Clock::system;
    vec![
        Box::new(date_time::DateTime { clock }),
        Box::new(cron::Cron { clock }),
        Box::new(number_base::NumberBase),
        Box::new(version::Version),
        Box::new(uuid_tool::UuidTool { clock }),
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
