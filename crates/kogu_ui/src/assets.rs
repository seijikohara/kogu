//! The icons that are part of the executable.

use std::borrow::Cow;

use gpui_kit::{
    AssetSource, Result, SharedString,
    assets::{Assets as ComponentAssets, IconNamed, icon_assets},
};

/// Defines the icons that the executable contains.
///
/// The catalog of the library has more icons than its bundle. An icon outside
/// the bundle would be invisible, so the app has a type for its own icons.
macro_rules! icons {
    ($($name:ident),+ $(,)?) => {
        icon_assets!(AppIcons, [$($name),+]);

        /// An icon of the app.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum IconName {
            $($name),+
        }

        impl IconNamed for IconName {
            fn path(self) -> SharedString {
                match self {
                    $(Self::$name => gpui_kit::assets::IconName::$name.path()),+
                }
            }
        }

        const ALL: &[IconName] = &[$(IconName::$name),+];
    };
}

icons![
    AArrowDown,
    AArrowUp,
    ArrowDown,
    ArrowLeftRight,
    ArrowRight,
    ArrowRightFromLine,
    ArrowUp,
    Binary,
    Braces,
    CalendarClock,
    CaseSensitive,
    ChartPie,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronsUpDown,
    CircleAlert,
    CircleCheck,
    CircleStop,
    CircleX,
    ClipboardPaste,
    Clock,
    Copy,
    Database,
    Dices,
    Download,
    EthernetPort,
    Eye,
    EyeOff,
    File,
    FileArchive,
    FileBadge,
    FileDigit,
    FileSearch,
    FileText,
    FileType,
    FileUp,
    FingerprintPattern,
    Folder,
    FolderOpen,
    GitCompare,
    Globe,
    HardDrive,
    Hash,
    House,
    IdCard,
    Image,
    Info,
    KeyRound,
    KeySquare,
    Keyboard,
    Languages,
    Layers,
    Link,
    List,
    ListChecks,
    ListFilter,
    ListOrdered,
    Lock,
    LockKeyhole,
    MapPin,
    Maximize2,
    Minimize2,
    Minus,
    Moon,
    Network,
    PanelLeft,
    Pencil,
    Play,
    Plus,
    QrCode,
    Quote,
    RectangleEllipsis,
    Redo2,
    RefreshCw,
    Regex,
    Route,
    Save,
    ScanText,
    Search,
    Send,
    Settings,
    ShieldCheck,
    Signpost,
    Sparkles,
    SquareTerminal,
    Star,
    StarOff,
    Sun,
    SunMoon,
    Table,
    Tag,
    TextQuote,
    TextWrap,
    Trash,
    TriangleAlert,
    Type,
    Undo2,
    UserKey,
    Webhook,
    X,
];

impl IconName {
    /// Finds an icon by its name in the catalog of Lucide, such as `key-round`.
    pub fn find(name: &str) -> Option<Self> {
        let is_same = |icon: &&Self| {
            let path = icon.path();
            let file = path.rsplit('/').next().unwrap_or_default();
            file.strip_suffix(".svg") == Some(name)
        };
        ALL.iter().find(is_same).copied()
    }
}

/// The path of the icon of the app.
pub const APP_ICON: &str = "app-icon.png";
const APP_ICON_IMAGE: &[u8] = include_bytes!("../../../docs/images/icon.png");

/// The icons of the app and of the components.
#[derive(Clone, Copy, Debug, Default)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == APP_ICON {
            return Ok(Some(Cow::Borrowed(APP_ICON_IMAGE)));
        }
        match AppIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => ComponentAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = AppIcons.list(path)?;
        paths.extend(ComponentAssets.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_executable_contains_every_icon() {
        for icon in ALL {
            let content = Assets.load(&icon.path()).unwrap();
            assert!(content.is_some_and(|content| content.starts_with(b"<svg")));
        }
    }

    #[test]
    fn an_icon_has_the_name_of_lucide() {
        assert_eq!(IconName::find("braces"), Some(IconName::Braces));
        assert_eq!(IconName::find("trash"), Some(IconName::Trash));
        assert_eq!(IconName::find("no-icon"), None);
    }
}
