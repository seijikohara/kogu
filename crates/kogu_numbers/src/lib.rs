//! The tools for numbers, dates, and identifiers.

mod clock;
mod cron;
mod date_time;
mod zone;

use kogu_tool::Tool;

use clock::Clock;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    let clock = Clock::system;
    vec![
        Box::new(date_time::DateTime { clock }),
        Box::new(cron::Cron { clock }),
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
