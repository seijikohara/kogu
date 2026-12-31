//! The tools for encodings and escapes.

mod base64;
mod codec;
mod compress;
mod escape;
mod kind;
mod outcome;
mod percent;
mod text_encoding;
mod url_tool;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(base64::Base64),
        Box::new(url_tool::Url),
        Box::new(escape::Escape),
        Box::new(compress::Compress),
        Box::new(text_encoding::TextEncoding),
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
