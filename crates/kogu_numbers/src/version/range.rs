//! Ranges of npm and of Cargo.

use kogu_tool::Problem;
use semver::{Prerelease, Version, VersionReq};

use crate::word::Word;

/// A range that selects versions.
#[derive(Debug)]
pub(super) enum Range {
    Npm(nodejs_semver::Range),
    Cargo(VersionReq),
}

/// Whether a version is in a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Match {
    Yes,
    No,
    /// The range contains the numbers of the version, but it selects no pre-release.
    PreRelease,
}

impl Range {
    /// Reads a range.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text is no range.
    pub(super) fn read(source: &str, is_cargo: bool) -> Result<Self, Problem> {
        let word = Word::trimmed(source);
        if is_cargo {
            return VersionReq::parse(word.text).map(Self::Cargo).map_err(|_| {
                word.problem("The text is not a range that Cargo knows.")
                    .hint("Type a range such as 1.2, ~1.2.3, or >=1.2, <2.")
            });
        }
        nodejs_semver::Range::parse(word.text)
            .map(Self::Npm)
            .map_err(|_| {
                word.problem("The text is not a range that npm knows.")
                    .hint("Type a range such as ^1.2.3, ~1.2, or 1.x || >=3.")
            })
    }

    /// Returns the limits of the range as comparisons.
    pub(super) fn meaning(&self) -> Option<String> {
        match self {
            Self::Npm(range) => Some(range.to_string()),
            Self::Cargo(_) => None,
        }
    }

    pub(super) fn test(&self, version: &Version) -> Match {
        if self.contains(version) {
            return Match::Yes;
        }
        let release = Version {
            pre: Prerelease::EMPTY,
            ..version.clone()
        };
        if !version.pre.is_empty() && self.contains(&release) {
            Match::PreRelease
        } else {
            Match::No
        }
    }

    fn contains(&self, version: &Version) -> bool {
        match self {
            Self::Npm(range) => nodejs_semver::Version::parse(version.to_string())
                .is_ok_and(|version| range.satisfies(&version)),
            Self::Cargo(range) => range.matches(version),
        }
    }
}
