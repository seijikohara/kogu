//! The description of a tool.

/// A section of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// Structured data, tables, and queries.
    Data,
    /// Encodings and escapes.
    Encode,
    /// Texts and lists.
    Text,
    /// Keys, certificates, and checksums.
    Security,
    /// Numbers, dates, and identifiers.
    Numbers,
    /// Requests, connections, and addresses.
    Network,
    /// Files, folders, and images.
    Files,
}

impl Group {
    /// All sections in the order of the sidebar.
    pub const ALL: [Self; 7] = [
        Self::Data,
        Self::Encode,
        Self::Text,
        Self::Security,
        Self::Numbers,
        Self::Network,
        Self::Files,
    ];

    /// Returns the title of the section.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Data => "Data",
            Self::Encode => "Encode",
            Self::Text => "Text",
            Self::Security => "Security",
            Self::Numbers => "Numbers and time",
            Self::Network => "Network",
            Self::Files => "Files",
        }
    }
}

/// Describes a tool for the sidebar, the palette, and its page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// Identifies the tool in the settings. The value never changes.
    pub id: &'static str,
    /// The name, such as `JSON Web Token`.
    pub name: &'static str,
    /// What the tool does, as a phrase without a full stop, such as
    /// `Decode and check JSON Web Tokens`.
    pub summary: &'static str,
    /// The section of the sidebar.
    pub group: Group,
    /// Other lowercase words that find the tool, such as `jwt`.
    pub keywords: &'static [&'static str],
    /// The name of a Lucide icon, such as `key-round`.
    pub icon: &'static str,
    /// The servers that the tool contacts, as a sentence. `None` means that the tool
    /// never uses the network.
    pub contacts: Option<&'static str>,
}
