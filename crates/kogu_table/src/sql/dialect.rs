//! The dialects of SQL and their words.

use super::keywords;

/// The size of the buffer for a keyword, in bytes. Each keyword is shorter.
const LONGEST_KEYWORD: usize = 32;
/// The number of dialects that reserve a word before the common form reserves it. A
/// word that only one server reserves is often a name in another one.
const COMMON_RESERVED: usize = 2;

/// The language of a database server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Dialect {
    /// The common part of all servers. The lexer accepts the quotation marks and the
    /// comments of each server if they have one possible meaning.
    Standard,
    /// MySQL and MariaDB.
    MySql,
    /// PostgreSQL.
    Postgres,
    /// SQLite.
    Sqlite,
    /// SQL Server.
    SqlServer,
}

impl Dialect {
    /// The dialects of the servers.
    const SERVERS: [Self; 4] = [Self::MySql, Self::Postgres, Self::Sqlite, Self::SqlServer];

    /// Reports whether the word has a meaning in the dialect, in any case.
    pub fn is_keyword(self, word: &str) -> bool {
        match self {
            Self::Standard => Self::SERVERS.iter().any(|server| server.is_keyword(word)),
            _ => contains(self.reserved_words(), word) || contains(self.other_words(), word),
        }
    }

    /// Reports whether the word cannot be a name without quotation marks.
    pub fn is_reserved(self, word: &str) -> bool {
        match self {
            Self::Standard => {
                let servers = Self::SERVERS.iter();
                servers.filter(|server| server.is_reserved(word)).count() >= COMMON_RESERVED
            }
            _ => contains(self.reserved_words(), word),
        }
    }

    fn reserved_words(self) -> &'static [&'static str] {
        match self {
            Self::Standard => &[],
            Self::MySql => keywords::MYSQL_RESERVED,
            Self::Postgres => keywords::POSTGRES_RESERVED,
            Self::Sqlite => keywords::SQLITE_RESERVED,
            Self::SqlServer => keywords::SQL_SERVER_RESERVED,
        }
    }

    fn other_words(self) -> &'static [&'static str] {
        match self {
            Self::Standard => &[],
            Self::MySql => keywords::MYSQL_OTHER,
            Self::Postgres => keywords::POSTGRES_OTHER,
            Self::Sqlite => keywords::SQLITE_OTHER,
            Self::SqlServer => keywords::SQL_SERVER_OTHER,
        }
    }
}

/// Finds a word in a sorted list of words in upper case, without an allocation.
fn contains(words: &[&str], word: &str) -> bool {
    let mut buffer = [0; LONGEST_KEYWORD];
    let Some(upper) = buffer.get_mut(..word.len()) else {
        return false;
    };
    upper.copy_from_slice(word.as_bytes());
    upper.make_ascii_uppercase();
    words
        .binary_search_by(|candidate| candidate.as_bytes().cmp(upper))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_sorted_and_have_no_duplicates() {
        for dialect in Dialect::SERVERS {
            let (reserved, other) = (dialect.reserved_words(), dialect.other_words());
            assert!(reserved.is_sorted_by(|a, b| a < b), "{dialect:?}");
            assert!(other.is_sorted_by(|a, b| a < b), "{dialect:?}");
            assert!(other.iter().all(|word| !contains(reserved, word)));
            let mut words = reserved.iter().chain(other);
            assert!(words.all(|word| word.len() < LONGEST_KEYWORD));
        }
    }

    #[test]
    fn a_keyword_matches_in_any_case() {
        assert!(Dialect::MySql.is_keyword("Select"));
        assert!(Dialect::MySql.is_reserved("select"));
        assert!(!Dialect::Postgres.is_reserved("date"));
        assert!(!Dialect::Postgres.is_keyword("selected"));
        assert!(!Dialect::Postgres.is_keyword(&"select".repeat(10)));
        assert!(!Dialect::Postgres.is_keyword(""));
    }

    #[test]
    fn the_common_form_reserves_only_common_words() {
        for word in ["select", "WHERE", "order", "Values"] {
            assert!(Dialect::Standard.is_reserved(word), "{word}");
        }
        for word in ["rank", "name", "date", "status", "type"] {
            assert!(!Dialect::Standard.is_reserved(word), "{word}");
        }
    }
}
