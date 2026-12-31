//! The parts of a path.

use std::path::Path;

/// The characters after a backslash that a shell needs. A backslash before another
/// character separates folders on Windows.
const ESCAPED: &str = " ()'\"&;$`!*?[]{}<>|#~\\";

/// The start of a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Root {
    /// The path starts in an unknown folder.
    None,
    /// The folder `/`.
    Unix,
    /// A drive of Windows, as an uppercase letter.
    Drive(char),
    /// A shared folder of Windows.
    Share {
        /// The name of the computer.
        server: String,
        /// The name of the folder.
        share: String,
    },
}

/// A path without the parts `.` and `..`, except at the start of a relative path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// Whether the path has backslashes.
    pub is_windows: bool,
    /// The start of the path.
    pub root: Root,
    /// The names below the start.
    pub parts: Vec<String>,
}

impl Form {
    /// Reads a path, a `file:` URL, or a path from a command. A path such as `~/a` starts
    /// in the folder `home`.
    pub fn read(text: &str, home: Option<&Path>) -> Self {
        let text = without_quotes(text.trim());
        if let Some(rest) = strip_scheme(text) {
            return Self::from_url(rest);
        }
        let home = home.and_then(Path::to_str);
        if let (Some(home), Some(rest)) = (home, text.strip_prefix('~'))
            && (rest.is_empty() || rest.starts_with('/'))
        {
            return Self::from_text(&format!("{home}{}", without_escapes(rest)));
        }
        if drive(text).is_some() || text.starts_with(r"\\") {
            return Self::from_text(text);
        }
        Self::from_text(&without_escapes(text))
    }

    fn from_text(text: &str) -> Self {
        let is_separator = |c: char| matches!(c, '/' | '\\');
        if let Some((letter, rest)) = drive(text) {
            return Self::new(true, Root::Drive(letter), rest.split(is_separator));
        }
        if let Some(rest) = text.strip_prefix(r"\\") {
            let mut parts = rest.splitn(3, is_separator);
            let mut next = || parts.next().unwrap_or_default().to_owned();
            let (server, share, rest) = (next(), next(), next());
            let root = Root::Share { server, share };
            return Self::new(true, root, rest.split(is_separator));
        }
        if let Some(rest) = text.strip_prefix('/') {
            return Self::new(false, Root::Unix, rest.split('/'));
        }
        if text.contains('\\') && !text.contains('/') {
            return Self::new(true, Root::None, text.split('\\'));
        }
        Self::new(false, Root::None, text.split('/'))
    }

    /// Reads the part of a URL after `file://`.
    fn from_url(rest: &str) -> Self {
        let rest = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let path = decode(path);
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            return Self::from_text(&format!(r"\\{host}{path}"));
        }
        let local = path.strip_prefix('/').filter(|path| drive(path).is_some());
        Self::from_text(local.unwrap_or(&path))
    }

    fn new<'a>(is_windows: bool, root: Root, names: impl Iterator<Item = &'a str>) -> Self {
        let mut form = Self {
            is_windows,
            root,
            parts: Vec::new(),
        };
        for name in names {
            form.push(name);
        }
        form
    }

    fn push(&mut self, name: &str) {
        match name {
            "" | "." => {}
            ".." => {
                let can_shorten = self.parts.last().is_some_and(|last| last != "..");
                if can_shorten {
                    self.parts.pop();
                } else if self.root == Root::None {
                    self.parts.push(name.to_owned());
                }
            }
            _ => self.parts.push(name.to_owned()),
        }
    }

    /// Returns whether the path starts at a known place.
    pub fn is_complete(&self) -> bool {
        self.root != Root::None
    }

    /// Returns the path below another one.
    pub fn below(&self, base: &Self) -> Self {
        let mut form = base.clone();
        for part in &self.parts {
            form.push(part);
        }
        form
    }

    /// Returns the last name. The start of a path has no name.
    pub fn name(&self) -> Option<&str> {
        let name = self.parts.last().map(String::as_str);
        name.filter(|name| *name != "..")
    }

    /// Returns the part of the name after the last dot.
    pub fn extension(&self) -> Option<&str> {
        let (stem, extension) = self.name()?.rsplit_once('.')?;
        (!stem.is_empty() && !extension.is_empty()).then_some(extension)
    }

    /// Returns the folder of the path, or `None` for the start of a path.
    pub fn folder(&self) -> Option<Self> {
        self.name()?;
        let mut form = self.clone();
        form.parts.pop();
        Some(form)
    }

    /// Returns the path from the folder `base`, or `None` if both have another start.
    pub fn relative_to(&self, base: &Self) -> Option<String> {
        let is_equal =
            |a: &str, b: &str| a == b || (self.is_windows && a.to_lowercase() == b.to_lowercase());
        let has_equal_start = match (&self.root, &base.root) {
            (
                Root::Share { server, share },
                Root::Share {
                    server: other,
                    share: folder,
                },
            ) => is_equal(server, other) && is_equal(share, folder),
            (root, other) => root == other,
        };
        if !has_equal_start || !self.is_complete() {
            return None;
        }
        let pairs = self.parts.iter().zip(&base.parts);
        let common = pairs.take_while(|(a, b)| is_equal(a, b)).count();
        let up = std::iter::repeat_n("..", base.parts.len() - common);
        let down = self.parts[common..].iter().map(String::as_str);
        let parts: Vec<_> = up.chain(down).collect();
        Some(if parts.is_empty() {
            ".".to_owned()
        } else {
            parts.join(self.separator())
        })
    }

    fn separator(&self) -> &'static str {
        if self.is_windows { "\\" } else { "/" }
    }

    /// Returns the path as a text.
    pub fn text(&self) -> String {
        let parts = self.parts.join(self.separator());
        match &self.root {
            Root::None if parts.is_empty() => ".".to_owned(),
            Root::None => parts,
            Root::Unix => format!("/{parts}"),
            Root::Drive(letter) => format!("{letter}:\\{parts}"),
            Root::Share { server, share } if parts.is_empty() => format!(r"\\{server}\{share}"),
            Root::Share { server, share } => format!(r"\\{server}\{share}\{parts}"),
        }
    }

    /// Returns the `file:` URL of a complete path.
    pub fn url(&self) -> Option<String> {
        let parts = self.parts.iter().map(|part| encode(part));
        let parts = parts.collect::<Vec<_>>().join("/");
        match &self.root {
            Root::None => None,
            Root::Unix => Some(format!("file:///{parts}")),
            Root::Drive(letter) => Some(format!("file:///{letter}:/{parts}")),
            Root::Share { server, share } => {
                let share = encode(share);
                Some(format!("file://{server}/{share}/{parts}"))
            }
        }
    }

    /// Returns the path for the other system: a path in the Windows Subsystem for Linux
    /// for a drive, and a path with backslashes for a path of Unix.
    pub fn other_system(&self) -> Option<String> {
        let parts = |from: usize, separator| self.parts[from..].join(separator);
        match (&self.root, self.parts.as_slice()) {
            (Root::Drive(letter), parts) => {
                let mut text = format!("/mnt/{}", letter.to_ascii_lowercase());
                for part in parts {
                    text.push('/');
                    text.push_str(part);
                }
                Some(text)
            }
            (Root::Share { .. }, _) => None,
            (Root::Unix, [mount, letter, ..])
                if mount == "mnt"
                    && letter.len() == 1
                    && letter.as_bytes()[0].is_ascii_alphabetic() =>
            {
                Some(format!(
                    "{}:\\{}",
                    letter.to_ascii_uppercase(),
                    parts(2, "\\")
                ))
            }
            (Root::Unix, _) => Some(format!("\\{}", parts(0, "\\"))),
            (Root::None, _) if self.is_windows => Some(parts(0, "/")),
            (Root::None, _) => Some(parts(0, "\\")),
        }
    }
}

/// Returns the letter of the drive and the text after `C:\`.
fn drive(text: &str) -> Option<(char, &str)> {
    let mut characters = text.chars();
    let letter = characters.next().filter(char::is_ascii_alphabetic)?;
    let rest = characters.as_str().strip_prefix(':')?;
    if rest.is_empty() {
        return Some((letter.to_ascii_uppercase(), rest));
    }
    let rest = rest.strip_prefix(['\\', '/'])?;
    Some((letter.to_ascii_uppercase(), rest))
}

/// Returns the text after `file://`.
pub fn strip_scheme(text: &str) -> Option<&str> {
    const SCHEME: &str = "file://";
    let scheme = text.get(..SCHEME.len())?;
    scheme
        .eq_ignore_ascii_case(SCHEME)
        .then(|| &text[SCHEME.len()..])
}

fn without_quotes(text: &str) -> &str {
    for quote in ['\'', '"'] {
        let inner = text.strip_prefix(quote);
        if let Some(inner) = inner.and_then(|text| text.strip_suffix(quote)) {
            return inner;
        }
    }
    text
}

/// Removes the backslashes that a shell or the Terminal added.
fn without_escapes(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let next = characters.next_if(|next| character == '\\' && ESCAPED.contains(*next));
        result.push(next.unwrap_or(character));
    }
    result
}

/// Replaces each byte that RFC 3986 reserves with its percent form.
fn encode(name: &str) -> String {
    let mut text = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

fn decode(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, next @ ..] = rest {
        let digits = next.first_chunk::<2>().filter(|_| *first == b'%');
        let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
        let is_number = |digits: &&str| digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        let byte = digits
            .filter(is_number)
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        if let Some(byte) = byte {
            bytes.push(byte);
            rest = &next[2..];
        } else {
            bytes.push(*first);
            rest = next;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
