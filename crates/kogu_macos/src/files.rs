//! Files in the Finder.

use std::path::{Path, PathBuf};

use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSArray, NSCocoaErrorDomain, NSError, NSFeatureUnsupportedError, NSFileManager, NSNumber,
    NSString, NSURL, NSURLIsPackageKey,
};

/// Selects files and folders in the Finder.
pub fn reveal_in_finder(files: &[PathBuf]) {
    let urls: Vec<_> = files.iter().map(|file| file_url(file)).collect();
    NSWorkspace::sharedWorkspace()
        .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
}

/// The reason why a file did not move to the trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashFailure {
    /// The explanation of macOS.
    pub reason: String,
    /// Whether the volume of the file has no trash.
    pub has_no_trash: bool,
}

impl TrashFailure {
    fn new(error: &NSError) -> Self {
        // `FoundationErrors.h` names a volume without a trash as an example for the code. A
        // file without the necessary permissions and a missing file have other codes.
        // SAFETY: The constant exists in all versions of macOS.
        let domain = unsafe { NSCocoaErrorDomain };
        Self {
            reason: error.localizedDescription().to_string(),
            has_no_trash: error.code() == NSFeatureUnsupportedError && *error.domain() == *domain,
        }
    }
}

/// Moves a file to the trash.
///
/// # Errors
///
/// Returns the explanation of macOS, for example if the volume has no trash.
pub fn move_to_trash(file: &Path) -> Result<(), TrashFailure> {
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&file_url(file), None)
        .map_err(|error| TrashFailure::new(&error))
}

/// Returns whether the Finder shows a folder as one file, such as an app or a photo
/// library. The function works on each thread.
pub fn is_package(folder: &Path) -> bool {
    autoreleasepool(|_| {
        let url = file_url(folder);
        let mut value = None;
        // SAFETY: The key exists in all versions of macOS, and its value is a number.
        let result = unsafe { url.getResourceValue_forKey_error(&mut value, NSURLIsPackageKey) };
        let number = value.and_then(|value| value.downcast::<NSNumber>().ok());
        result.is_ok() && number.is_some_and(|number| number.boolValue())
    })
}

/// Returns the path of a URL that starts with `file:`.
pub fn file_from_url(url: &str) -> Option<PathBuf> {
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    let path = url.isFileURL().then(|| url.path())??;
    Some(PathBuf::from(path.to_string()))
}

pub(crate) fn file_url(file: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSFileWriteNoPermissionError, NSPOSIXErrorDomain};

    use super::*;

    #[test]
    fn a_file_url_becomes_a_path() {
        assert_eq!(
            file_from_url("file:///Users/me/My%20data.json"),
            Some(PathBuf::from("/Users/me/My data.json"))
        );
        assert_eq!(file_from_url("https://example.com/data.json"), None);
    }

    #[test]
    fn macos_knows_the_packages() {
        let folder = tempfile::tempdir().unwrap();
        let is_package = |name: &str| {
            let path = folder.path().join(name);
            std::fs::create_dir(&path).unwrap();
            is_package(&path)
        };
        // `mdls -name kMDItemContentTypeTree` lists `com.apple.package` for each type.
        for name in ["Notes.app", "Old.photolibrary", "Film.theater", "a.rtfd"] {
            assert!(is_package(name), "{name}");
        }
        for name in ["node.js", "photos", "2026.12.31"] {
            assert!(!is_package(name), "{name}");
        }
        assert!(!super::is_package(&folder.path().join("missing")));
    }

    #[test]
    fn a_missing_file_cannot_move_to_the_trash() {
        let folder = tempfile::tempdir().unwrap();
        let failure = move_to_trash(&folder.path().join("missing.json")).unwrap_err();
        assert!(!failure.has_no_trash, "{failure:?}");
    }

    #[test]
    fn only_one_code_means_that_a_volume_has_no_trash() {
        // SAFETY: The constants exist in all versions of macOS.
        let (cocoa, posix) = unsafe { (NSCocoaErrorDomain, NSPOSIXErrorDomain) };
        let has_no_trash = |code, domain| {
            let error = NSError::new(code, domain);
            TrashFailure::new(&error).has_no_trash
        };
        assert!(has_no_trash(NSFeatureUnsupportedError, cocoa));
        assert!(!has_no_trash(NSFileWriteNoPermissionError, cocoa));
        assert!(!has_no_trash(NSFeatureUnsupportedError, posix));
    }
}
