//! The volumes that macOS knows.

use std::path::PathBuf;

use kogu_tool::Problem;
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSFileManager, NSNumber, NSString, NSURL, NSVolumeEnumerationOptions,
};

use super::Volume;

// The names of the resource values. The names are the values of the constants with the
// same names in Foundation.
const NAME: &str = "NSURLVolumeLocalizedNameKey";
const FORMAT: &str = "NSURLVolumeLocalizedFormatDescriptionKey";
const DEVICE: &str = "NSURLVolumeMountFromLocationKey";
const SIZE: &str = "NSURLVolumeTotalCapacityKey";
const FREE: &str = "NSURLVolumeAvailableCapacityKey";
/// The free space after macOS removes caches and other files that it can restore.
const AVAILABLE: &str = "NSURLVolumeAvailableCapacityForImportantUsageKey";
const IS_ENCRYPTED: &str = "NSURLVolumeIsEncryptedKey";
const IS_READ_ONLY: &str = "NSURLVolumeIsReadOnlyKey";
const IS_BROWSABLE: &str = "NSURLVolumeIsBrowsableKey";

const KEYS: [&str; 9] = [
    NAME,
    FORMAT,
    DEVICE,
    SIZE,
    FREE,
    AVAILABLE,
    IS_ENCRYPTED,
    IS_READ_ONLY,
    IS_BROWSABLE,
];

/// Returns all mounted volumes.
///
/// # Errors
///
/// Returns a problem if macOS does not return the list.
pub fn volumes() -> Result<Vec<Volume>, Problem> {
    autoreleasepool(|_| {
        let urls = NSFileManager::defaultManager()
            .mountedVolumeURLsIncludingResourceValuesForKeys_options(
                Some(&keys()),
                NSVolumeEnumerationOptions::empty(),
            )
            .ok_or_else(|| Problem::new("macOS did not return the list of the volumes."))?;
        Ok(urls.iter().filter_map(|url| volume(&url)).collect())
    })
}

fn keys() -> Retained<NSArray<NSString>> {
    let keys = KEYS.map(NSString::from_str);
    NSArray::from_retained_slice(&keys)
}

/// Returns the volume at a URL. A volume that disappeared in the meantime has no values.
pub fn volume(url: &NSURL) -> Option<Volume> {
    let place = PathBuf::from(url.path()?.to_string());
    let values = Values(url.resourceValuesForKeys_error(&keys()).ok()?);
    let free = values.number(FREE);
    // The value is zero for a volume without such files, for example on a server.
    let available = values.number(AVAILABLE).filter(|&available| available > 0);
    Some(Volume {
        name: values.text(NAME),
        format: values.text(FORMAT),
        device: values.text(DEVICE),
        size: values.number(SIZE).filter(|&size| size > 0),
        free,
        purgeable: available
            .zip(free)
            .map(|(available, free)| available.saturating_sub(free)),
        is_encrypted: values.switch(IS_ENCRYPTED),
        is_read_only: values.switch(IS_READ_ONLY),
        is_hidden: values.switch(IS_BROWSABLE) == Some(false),
        place,
    })
}

struct Values(Retained<NSDictionary<NSString, AnyObject>>);

impl Values {
    fn get<T: objc2::DowncastTarget>(&self, key: &str) -> Option<Retained<T>> {
        let value = self.0.objectForKey(&NSString::from_str(key))?;
        value.downcast::<T>().ok()
    }

    fn text(&self, key: &str) -> String {
        let text = self.get::<NSString>(key);
        text.map(|text| text.to_string()).unwrap_or_default()
    }

    fn number(&self, key: &str) -> Option<u64> {
        let number = self.get::<NSNumber>(key)?;
        u64::try_from(number.as_i64()).ok()
    }

    fn switch(&self, key: &str) -> Option<bool> {
        self.get::<NSNumber>(key).map(|number| number.as_bool())
    }
}
