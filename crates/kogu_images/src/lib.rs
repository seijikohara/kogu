//! The tools for images and codes.

mod color;
mod image_tool;
mod picture;
mod png_file;
mod qr_code;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![Box::new(image_tool::Image), Box::new(qr_code::QrCode)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
