//! The description of a status code.

/// Whether a cache can store a response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cache {
    /// The response needs no header for the storage (RFC 9110, section 15.1).
    Default,
    /// The response needs a header with a time (RFC 9111, section 3).
    Explicit,
    /// The response is not a final response, or a document forbids the storage.
    Never,
    /// The response changes the headers of a stored response.
    Update,
}

impl Cache {
    /// Returns a text for the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Yes, also without a Cache-Control header",
            Self::Explicit => "Only with a header such as Cache-Control: max-age=60",
            Self::Never => "No",
            Self::Update => "The response updates the stored response",
        }
    }
}

/// Whether the client can send the same request again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    /// The request was successful, or the final response follows.
    Unnecessary,
    /// The client sends a request to the address in the header `Location`.
    Location,
    /// The same request has the same result.
    AfterChange,
    /// The state of the server changes with the time.
    Later,
    /// The server can have processed the request. A second request must have no second
    /// effect (RFC 9110, section 9.2.2).
    Idempotent,
    /// Another connection can have another result.
    NewConnection,
}

impl Repeat {
    /// Returns a text for the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::Unnecessary => "Not necessary",
            Self::Location => "Yes, with the address in the Location header",
            Self::AfterChange => "Only after a change",
            Self::Later => "Yes, after the time in the Retry-After header or after a longer wait",
            Self::Idempotent => "Yes, if a second request has no second effect, as for GET and PUT",
            Self::NewConnection => "Yes, through a new connection",
        }
    }
}

/// A status code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// The number.
    pub code: u16,
    /// The name in the status line.
    pub name: &'static str,
    /// Whether the registry of the IANA contains the code.
    pub is_registered: bool,
    /// The document, or the product that uses an unregistered code.
    pub source: &'static str,
    /// Whether a cache can store the response.
    pub cache: Cache,
    /// Whether the client can send the request again.
    pub repeat: Repeat,
    /// What the code means, as a complete sentence.
    pub meaning: &'static str,
    /// Why a server sends the code, as a complete sentence.
    pub cause: &'static str,
    /// What the developer can do, as a complete sentence.
    pub solution: &'static str,
}

/// The texts of a status code: the meaning, the cause, and the solution.
type Texts = [&'static str; 3];

/// Creates a code of the registry.
pub const fn registered(
    code: u16,
    name: &'static str,
    source: &'static str,
    cache: Cache,
    repeat: Repeat,
    texts: Texts,
) -> Status {
    let [meaning, cause, solution] = texts;
    Status {
        code,
        name,
        is_registered: true,
        source,
        cache,
        repeat,
        meaning,
        cause,
        solution,
    }
}

/// Creates a code that only some products use.
pub const fn unregistered(
    code: u16,
    name: &'static str,
    source: &'static str,
    repeat: Repeat,
    texts: Texts,
) -> Status {
    Status {
        is_registered: false,
        // A client treats the response like the first code of the class.
        ..registered(code, name, source, Cache::Explicit, repeat, texts)
    }
}

/// Returns the name of the class for the first digit of a code.
pub fn class(code: u16) -> Option<&'static str> {
    Some(match code / 100 {
        1 => "Informational",
        2 => "Success",
        3 => "Redirection",
        4 => "Client error",
        5 => "Server error",
        _ => return None,
    })
}
