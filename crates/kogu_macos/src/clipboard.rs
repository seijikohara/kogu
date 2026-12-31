//! Secrets on the clipboard.

use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSData, NSString};

/// The mark of a secret. Clipboard managers do not save a content with this type.
/// <https://nspasteboard.org> describes the type.
const CONCEALED: &str = "org.nspasteboard.ConcealedType";

/// Copies a password or a key. Clipboard managers that know the mark do not save it.
///
/// Returns whether macOS accepted the text.
pub fn copy_secret(text: &str) -> bool {
    write_secret(&NSPasteboard::generalPasteboard(), text)
}

fn write_secret(pasteboard: &NSPasteboard, text: &str) -> bool {
    pasteboard.clearContents();
    // SAFETY: The constant exists in all versions of macOS.
    let kind = unsafe { NSPasteboardTypeString };
    let is_written = pasteboard.setString_forType(&NSString::from_str(text), kind);
    // The mark has no content.
    let is_marked =
        pasteboard.setData_forType(Some(&NSData::new()), &NSString::from_str(CONCEALED));
    is_written && is_marked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_has_a_mark() {
        // Only this test knows the pasteboard. The user keeps the copied content.
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        assert!(write_secret(&pasteboard, "s3cret"));
        // SAFETY: The constant exists in all versions of macOS.
        let text = pasteboard.stringForType(unsafe { NSPasteboardTypeString });
        assert_eq!(text.unwrap().to_string(), "s3cret");
        let types = pasteboard.types().unwrap();
        assert!(types.iter().any(|kind| kind.to_string() == CONCEALED));
    }
}
