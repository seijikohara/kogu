//! Calculates the versions that can follow a version, as `npm version` does.

use semver::{BuildMetadata, Prerelease, Version};

/// Returns the next versions with their names. A number at its limit has no next version.
pub(super) fn all(version: &Version) -> Vec<(&'static str, Version)> {
    let next = |name, version: Option<Version>| Some((name, version?));
    let versions = [
        next("Next major", major(version)),
        next("Next minor", minor(version)),
        next("Next patch", patch(version)),
        next("Next pre-release", pre_release(version)),
    ];
    versions.into_iter().flatten().collect()
}

/// A pre-release of a major version becomes the version, and not the one after it.
fn major(version: &Version) -> Option<Version> {
    let is_finished = version.pre.is_empty() || version.minor != 0 || version.patch != 0;
    let major = version.major.checked_add(u64::from(is_finished))?;
    Some(Version::new(major, 0, 0))
}

fn minor(version: &Version) -> Option<Version> {
    let is_finished = version.pre.is_empty() || version.patch != 0;
    let minor = version.minor.checked_add(u64::from(is_finished))?;
    Some(Version::new(version.major, minor, 0))
}

fn patch(version: &Version) -> Option<Version> {
    let patch = version
        .patch
        .checked_add(u64::from(version.pre.is_empty()))?;
    Some(Version::new(version.major, version.minor, patch))
}

/// Increases the last number of a pre-release, or adds one.
fn pre_release(version: &Version) -> Option<Version> {
    if version.pre.is_empty() {
        return None;
    }
    let mut parts: Vec<_> = version.pre.split('.').map(str::to_owned).collect();
    let numbers = parts.iter_mut().rev();
    let mut numbers = numbers.filter_map(|part| Some((part.parse::<u64>().ok()?, part)));
    match numbers.next() {
        Some((number, part)) => *part = number.checked_add(1)?.to_string(),
        None => parts.push("0".to_owned()),
    }
    Some(Version {
        pre: Prerelease::new(&parts.join(".")).ok()?,
        build: BuildMetadata::EMPTY,
        ..version.clone()
    })
}
