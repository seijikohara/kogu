//! The user defaults of the app.

use objc2_foundation::{NSString, NSUserDefaults};

/// Reads a text from the user defaults.
pub fn read_text(key: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(key))
        .map(|text| text.to_string())
}

/// Writes a text to the user defaults.
pub fn write_text(key: &str, text: &str) {
    let text = NSString::from_str(text);
    // SAFETY: The user defaults accept strings.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&text), &NSString::from_str(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_was_written() {
        // The tests have their own user defaults, because they have no bundle.
        const KEY: &str = "KoguTest";
        write_text(KEY, "値 1");
        assert_eq!(read_text(KEY).as_deref(), Some("値 1"));
        NSUserDefaults::standardUserDefaults().removeObjectForKey(&NSString::from_str(KEY));
        assert_eq!(read_text(KEY), None);
    }
}
