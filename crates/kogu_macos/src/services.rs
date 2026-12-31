//! The command of the app in the menu "Services" of other apps.
//!
//! The key `NSServices` in `Info.plist` contains the name of the command and of its
//! method in this module.

use std::path::PathBuf;

use objc2::{
    AnyThread as _, ClassType as _, DefinedClass as _, MainThreadMarker, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
};
use objc2_app_kit::{
    NSApplication, NSPasteboard, NSPasteboardTypeString, NSPasteboardURLReadingFileURLsOnlyKey,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};

/// What another app shares with this app.
#[derive(Clone, PartialEq, Eq)]
pub enum Shared {
    /// The selected text.
    Text(String),
    /// The selected files and folders.
    Files(Vec<PathBuf>),
}

/// The text can be a secret, so the output contains only its length.
impl std::fmt::Debug for Shared {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => write!(formatter, "Text({} bytes)", text.len()),
            Self::Files(files) => write!(formatter, "Files({files:?})"),
        }
    }
}

type Handler = Box<dyn Fn(Shared)>;

struct Ivars {
    handler: Handler,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for its subclasses, and the class does not
    // implement `Drop`.
    #[unsafe(super = NSObject)]
    #[name = "KoguServices"]
    #[ivars = Ivars]
    struct Provider;

    impl Provider {
        // SAFETY: macOS calls the method of a service with these arguments. The last one
        // points to an optional string.
        #[unsafe(method(openInKogu:userData:error:))]
        fn open_in_kogu(
            &self,
            pasteboard: &NSPasteboard,
            _data: Option<&NSString>,
            _error: *mut *mut NSString,
        ) {
            if let Some(shared) = read(pasteboard) {
                (self.ivars().handler)(shared);
            }
        }
    }
);

impl Provider {
    fn new(handler: Handler) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { handler });
        // SAFETY: `init` of `NSObject` has this signature.
        unsafe { msg_send![super(this), init] }
    }
}

/// Performs the service of the app with a function. Call this once in the main thread,
/// after the start of the app.
pub fn provide_services(handler: impl Fn(Shared) + 'static) {
    let Some(main_thread) = MainThreadMarker::new() else {
        log::error!("Only the main thread can provide services");
        return;
    };
    let provider = Provider::new(Box::new(handler));
    // SAFETY: The object has the method of the service in `Info.plist`.
    unsafe {
        NSApplication::sharedApplication(main_thread).setServicesProvider(Some(&provider));
    }
    // macOS uses the object until the end of the app.
    std::mem::forget(provider);
}

/// Returns the files on a pasteboard, or its text if it has no file.
fn read(pasteboard: &NSPasteboard) -> Option<Shared> {
    let files = files(pasteboard);
    if !files.is_empty() {
        return Some(Shared::Files(files));
    }
    // SAFETY: The constant exists in all versions of macOS.
    let text = pasteboard.stringForType(unsafe { NSPasteboardTypeString })?;
    let text = text.to_string();
    (!text.trim().is_empty()).then_some(Shared::Text(text))
}

/// Returns the paths of the files on a pasteboard.
fn files(pasteboard: &NSPasteboard) -> Vec<PathBuf> {
    let classes = NSArray::from_slice(&[NSURL::class()]);
    let value: Retained<AnyObject> = NSNumber::new_bool(true).into();
    // SAFETY: The key is a constant of AppKit.
    let key = unsafe { NSPasteboardURLReadingFileURLsOnlyKey };
    let options = NSDictionary::from_retained_objects(&[key], &[value]);
    // SAFETY: `NSURL` can read a pasteboard, and the option accepts a Boolean number.
    let objects = unsafe { pasteboard.readObjectsForClasses_options(&classes, Some(&options)) };
    objects
        .iter()
        .flatten()
        .filter_map(|object| object.downcast::<NSURL>().ok())
        // The Finder can describe a file by its number instead of its path.
        .filter_map(|url| url.filePathURL()?.path())
        .map(|path| PathBuf::from(path.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use objc2::runtime::ProtocolObject;

    use super::*;
    use crate::files::file_url;

    #[test]
    fn the_service_gets_the_text_or_the_files_of_the_pasteboard() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("設定 1.json");
        std::fs::write(&file, "{}").unwrap();
        let calls: Rc<RefCell<Vec<_>>> = Rc::default();
        let provider = Provider::new({
            let calls = calls.clone();
            Box::new(move |shared| calls.borrow_mut().push(shared))
        });
        // Only this test knows the pasteboard. The user keeps the copied content.
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        let error = std::ptr::null_mut::<*mut NSString>();
        let call = |provider: &Provider| {
            // SAFETY: The method has these arguments.
            unsafe {
                let _: () = msg_send![
                    provider, openInKogu: &*pasteboard, userData: None::<&NSString>, error: error
                ];
            }
        };
        call(&provider);
        assert!(calls.borrow().is_empty());
        pasteboard.clearContents();
        // SAFETY: The constant exists in all versions of macOS.
        let kind = unsafe { NSPasteboardTypeString };
        assert!(pasteboard.setString_forType(&NSString::from_str("値 1"), kind));
        call(&provider);
        pasteboard.clearContents();
        let url = ProtocolObject::from_retained(file_url(&file));
        assert!(pasteboard.writeObjects(&NSArray::from_retained_slice(&[url])));
        call(&provider);
        assert_eq!(
            *calls.borrow(),
            [Shared::Text("値 1".into()), Shared::Files(vec![file])]
        );
    }

    #[test]
    fn the_bundle_declares_the_service() {
        let declared = include_str!("../../../resources/Info.plist");
        assert!(declared.contains("<string>openInKogu</string>"));
    }
}
