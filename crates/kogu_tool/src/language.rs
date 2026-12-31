//! The languages that the window can color.

/// The language of a text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(missing_docs, reason = "each name is the name of the language")]
pub enum Language {
    /// A text without a language.
    #[default]
    Plain,
    Json,
    /// One JSON value per line.
    JsonLines,
    /// Values with commas between them.
    Csv,
    /// Values with tabs between them.
    Tsv,
    Yaml,
    Toml,
    Xml,
    Html,
    Css,
    JavaScript,
    TypeScript,
    Sql,
    GraphQl,
    Markdown,
    /// A comparison that `patch` and `git apply` can read.
    Diff,
    /// Keys and certificates as text.
    Pem,
    Shell,
    Rust,
    Go,
    Java,
    Kotlin,
    CSharp,
    Swift,
    Python,
    Php,
    Ruby,
}

impl Language {
    /// Returns the extension of a file with the text, without a dot.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Plain => "txt",
            Self::Json => "json",
            Self::JsonLines => "jsonl",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::Xml => "xml",
            Self::Html => "html",
            Self::Css => "css",
            Self::JavaScript => "js",
            Self::TypeScript => "ts",
            Self::Sql => "sql",
            Self::GraphQl => "graphql",
            Self::Markdown => "md",
            Self::Diff => "patch",
            Self::Pem => "pem",
            Self::Shell => "sh",
            Self::Rust => "rs",
            Self::Go => "go",
            Self::Java => "java",
            Self::Kotlin => "kt",
            Self::CSharp => "cs",
            Self::Swift => "swift",
            Self::Python => "py",
            Self::Php => "php",
            Self::Ruby => "rb",
        }
    }
}
