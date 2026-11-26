//! Pure-Rust replacement for `vim.version`
//! (`upstream/neovim/runtime/lua/vim/version.lua`).
//!
//! Provides SemVer parsing (strict and non-strict/coercing), precedence
//! comparison with prerelease ordering, and `VersionRange` matching and
//! intersection.

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// A semantic version (`major.minor.patch[-prerelease][+build]`).
///
/// Per SemVer 2.0.0 and upstream `vim.version`, `build` metadata is ignored
/// when comparing versions for equality or ordering.
#[derive(Debug, Clone)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Option<String>,
    pub build: Option<String>,
}

/// Options for [`parse_with_opts`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParseOpts {
    /// If `true`, reject non-conforming strings such as `"1.0"` or `"tmux 3.2a"`.
    /// Defaults to `false` (matching `vim.version.parse`).
    pub strict: bool,
}

impl Version {
    /// Creates a new `Version` without prerelease or build metadata.
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            prerelease: None,
            build: None,
        }
    }

    /// Parses a version string with non-strict coercion (default `vim.version.parse` behavior).
    pub fn parse(input: &str) -> Option<Self> {
        parse(input)
    }

    /// Parses a version string with explicit [`ParseOpts`].
    pub fn parse_with_opts(input: &str, opts: ParseOpts) -> Option<Self> {
        parse_with_opts(input, opts)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(ref pre) = self.prerelease {
            write!(f, "-{pre}")?;
        }
        if let Some(ref build) = self.build {
            write!(f, "+{build}")?;
        }
        Ok(())
    }
}

impl FromStr for Version {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse(s).ok_or_else(|| format!("invalid version: {s:?}"))
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| cmp_prerel(self.prerelease.as_deref(), other.prerelease.as_deref()))
    }
}

/// Compares two optional prerelease strings following upstream `vim.version`
/// `cmp_prerel` semantics (a prerelease version sorts before a release version,
/// and embedded numeric runs are compared numerically).
fn cmp_prerel(p1: Option<&str>, p2: Option<&str>) -> Ordering {
    match (p1, p2) {
        (None, None) => Ordering::Equal,
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (Some(a), Some(b)) => {
            let mut it1 = PrerelChunks::new(a);
            let mut it2 = PrerelChunks::new(b);
            loop {
                match (it1.next(), it2.next()) {
                    (None, None) => return Ordering::Equal,
                    (c1, c2) => {
                        let (w1, n1) = c1.unwrap_or(("", 0));
                        let (w2, n2) = c2.unwrap_or(("", 0));
                        let ord = w1.cmp(w2).then_with(|| n1.cmp(&n2));
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

struct PrerelChunks<'a> {
    rest: &'a str,
}

impl<'a> PrerelChunks<'a> {
    fn new(s: &'a str) -> Self {
        Self { rest: s }
    }
}

impl<'a> Iterator for PrerelChunks<'a> {
    type Item = (&'a str, u64);

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let bytes = self.rest.as_bytes();
        let non_digit_end = bytes
            .iter()
            .position(|b| b.is_ascii_digit())
            .unwrap_or(bytes.len());
        let word = &self.rest[..non_digit_end];

        let mut digit_end = non_digit_end;
        while digit_end < bytes.len() && bytes[digit_end].is_ascii_digit() {
            digit_end += 1;
        }
        let num_str = &self.rest[non_digit_end..digit_end];
        let num = if num_str.is_empty() {
            0
        } else {
            num_str.parse::<u64>().unwrap_or(u64::MAX)
        };
        self.rest = &self.rest[digit_end..];
        Some((word, num))
    }
}

/// Parses a semantic version string with non-strict coercion (`strict = false`).
pub fn parse(input: &str) -> Option<Version> {
    parse_with_opts(input, ParseOpts { strict: false })
}

/// Parses a semantic version string with explicit [`ParseOpts`].
pub fn parse_with_opts(input: &str, opts: ParseOpts) -> Option<Version> {
    let scrubbed = if opts.strict {
        input
    } else {
        // Matches upstream `version:match('%d[^ ]*')`.
        let start = input.bytes().position(|b| b.is_ascii_digit())?;
        let rest = &input[start..];
        let end = rest.find(' ').unwrap_or(rest.len());
        &rest[..end]
    };

    if scrubbed.is_empty() {
        return None;
    }

    let (before_build, build) = match scrubbed.split_once('+') {
        Some((left, b)) => (
            left,
            if b.is_empty() {
                None
            } else {
                Some(b.to_string())
            },
        ),
        None => (scrubbed, None),
    };

    let (core_raw, prerelease) = match before_build.split_once('-') {
        Some((core, pre)) => {
            if opts.strict {
                if pre.is_empty()
                    || !pre
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
                {
                    return None;
                }
            }
            (
                core,
                if pre.is_empty() {
                    None
                } else {
                    Some(pre.to_string())
                },
            )
        }
        None => (before_build, None),
    };

    let core = core_raw.strip_prefix('v').unwrap_or(core_raw);

    let (major_s, rest) = take_digits(core);
    if major_s.is_empty() {
        return None;
    }

    let (minor_s, rest) = if let Some(after_dot) = rest.strip_prefix('.') {
        take_digits(after_dot)
    } else {
        ("", rest)
    };

    let (patch_s, rest) = if let Some(after_dot) = rest.strip_prefix('.') {
        take_digits(after_dot)
    } else {
        ("", rest)
    };

    if opts.strict && (minor_s.is_empty() || patch_s.is_empty() || !rest.is_empty()) {
        return None;
    }

    let major = major_s.parse::<u64>().ok()?;
    let minor = if minor_s.is_empty() {
        0
    } else {
        minor_s.parse::<u64>().ok()?
    };
    let patch = if patch_s.is_empty() {
        0
    } else {
        patch_s.parse::<u64>().ok()?
    };

    Some(Version {
        major,
        minor,
        patch,
        prerelease,
        build,
    })
}

fn take_digits(s: &str) -> (&str, &str) {
    let end = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    (&s[..end], &s[end..])
}

/// Compares two versions, returning [`Ordering`].
pub fn cmp(v1: &Version, v2: &Version) -> Ordering {
    v1.cmp(v2)
}

/// Returns `true` if `v1 == v2` (ignoring build metadata).
pub fn eq(v1: &Version, v2: &Version) -> bool {
    v1 == v2
}

/// Returns `true` if `v1 < v2`.
pub fn lt(v1: &Version, v2: &Version) -> bool {
    v1 < v2
}

/// Returns `true` if `v1 <= v2`.
pub fn le(v1: &Version, v2: &Version) -> bool {
    v1 <= v2
}

/// Returns `true` if `v1 > v2`.
pub fn gt(v1: &Version, v2: &Version) -> bool {
    v1 > v2
}

/// Returns `true` if `v1 >= v2`.
pub fn ge(v1: &Version, v2: &Version) -> bool {
    v1 >= v2
}

/// Returns the highest version in `versions`, or `None` if empty.
pub fn last(versions: &[Version]) -> Option<&Version> {
    versions.iter().max()
}

/// A semantic version range with inclusive `from` and optional exclusive `to`.
///
/// When `to == Some(from)`, the range matches only the exact version `from`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRange {
    pub from: Version,
    pub to: Option<Version>,
}

impl fmt::Display for VersionRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.to {
            None => write!(f, ">={}", self.from),
            Some(to) => write!(f, "{} - {}", self.from, to),
        }
    }
}

impl VersionRange {
    /// Parses a version range spec (see `vim.version.range()`).
    pub fn parse(spec: &str) -> Option<Self> {
        range(spec)
    }

    /// Returns `true` if `version` lies within this range.
    pub fn has(&self, version: &Version) -> bool {
        if let Some(ref to) = self.to {
            if self.from == *to {
                return version == &self.from;
            }
            version >= &self.from && version < to
        } else {
            version >= &self.from
        }
    }

    /// Parses `version` and checks whether it lies within this range.
    pub fn has_str(&self, version: &str) -> bool {
        parse(version).is_some_and(|v| self.has(&v))
    }

    /// Computes the intersection of two ranges, or `None` if disjoint.
    pub fn intersect(&self, other: &Self) -> Option<Self> {
        intersect(self, other)
    }
}

/// Parses a semver range spec into a [`VersionRange`], matching `vim.version.range()`.
pub fn range(spec: &str) -> Option<VersionRange> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed == "*" || trimmed.eq_ignore_ascii_case("x") {
        return Some(VersionRange {
            from: Version::new(0, 0, 0),
            to: None,
        });
    }

    if let Some((a, b)) = trimmed.split_once(" - ") {
        let b_parts_count = b.split('.').count();
        let ra = range(a)?;
        let rb = range(b)?;
        let to = if b_parts_count == 3 {
            Some(rb.from)
        } else {
            rb.to
        };
        return Some(VersionRange { from: ra.from, to });
    }

    let lower = trimmed.to_ascii_lowercase();
    let mod_end = lower
        .bytes()
        .take_while(|b| matches!(b, b'^' | b'=' | b'<' | b'>' | b'~'))
        .count();
    let mut mods = &lower[..mod_end];
    let version_raw = &lower[mod_end..];
    let version_clean = version_raw.replace(".*", "").replace(".x", "");

    let core_for_parts = version_clean
        .split_once('-')
        .map_or(version_clean.as_str(), |(c, _)| c);
    let parts_count = core_for_parts.split('.').count();
    if parts_count < 3 && mods.is_empty() {
        mods = "~";
    }

    let semver = parse(&version_clean)?;
    let mut from = semver.clone();
    let mut to = Some(semver);

    match mods {
        "<" => {
            from = Version::new(0, 0, 0);
        }
        "<=" => {
            from = Version::new(0, 0, 0);
            if let Some(ref mut upper) = to {
                bump_smallest(upper);
            }
        }
        ">" => {
            bump_smallest(&mut from);
            to = None;
        }
        ">=" => {
            to = None;
        }
        "~" => {
            if let Some(ref mut upper) = to {
                if parts_count >= 2 {
                    upper.minor += 1;
                    upper.patch = 0;
                } else {
                    upper.major += 1;
                    upper.minor = 0;
                    upper.patch = 0;
                }
            }
        }
        "^" => {
            if let Some(ref mut upper) = to {
                if upper.major != 0 {
                    upper.major += 1;
                    upper.minor = 0;
                    upper.patch = 0;
                } else if upper.minor != 0 {
                    upper.minor += 1;
                    upper.patch = 0;
                } else if upper.patch != 0 {
                    upper.patch += 1;
                }
            }
        }
        "" | "=" => {}
        _ => return None,
    }

    Some(VersionRange { from, to })
}

/// Computes the maximal common range shared by `r1` and `r2`, matching `vim.version.intersect()`.
pub fn intersect(r1: &VersionRange, r2: &VersionRange) -> Option<VersionRange> {
    let from = if r1.from <= r2.from {
        r2.from.clone()
    } else {
        r1.from.clone()
    };

    let to = match (&r1.to, &r2.to) {
        (None, t) => t.clone(),
        (t, None) => t.clone(),
        (Some(t1), Some(t2)) => {
            if t2 <= t1 {
                Some(t2.clone())
            } else {
                Some(t1.clone())
            }
        }
    };

    let valid = match &to {
        None => true,
        Some(upper) => from < *upper || (from == *upper && r1.has(&from) && r2.has(&from)),
    };

    if valid {
        Some(VersionRange { from, to })
    } else {
        None
    }
}

fn bump_smallest(v: &mut Version) {
    match &mut v.prerelease {
        Some(pre) => pre.push_str(".0"),
        None => {
            v.patch += 1;
            v.prerelease = Some("0".to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_v_prefix_and_partial() {
        assert_eq!(parse("1.2.3"), Some(Version::new(1, 2, 3)));
        assert_eq!(parse("v1.2.3"), Some(Version::new(1, 2, 3)));
        assert_eq!(parse("1.2"), Some(Version::new(1, 2, 0)));
        assert_eq!(parse("v1"), Some(Version::new(1, 0, 0)));
        assert_eq!(parse("tmux 3.2a"), Some(Version::new(3, 2, 0)));
        assert_eq!(parse("no digits"), None);
    }

    #[test]
    fn parse_prerelease_and_build() {
        let v = parse("1.0.1-rc1+build.2").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 0);
        assert_eq!(v.patch, 1);
        assert_eq!(v.prerelease.as_deref(), Some("rc1"));
        assert_eq!(v.build.as_deref(), Some("build.2"));
        assert_eq!(v.to_string(), "1.0.1-rc1+build.2");
    }

    #[test]
    fn parse_strict_rejects_partial_and_garbage() {
        let strict = ParseOpts { strict: true };
        assert_eq!(
            parse_with_opts("1.2.3", strict),
            Some(Version::new(1, 2, 3))
        );
        assert_eq!(
            parse_with_opts("v1.2.3-rc.1+sha", strict),
            Some(Version {
                major: 1,
                minor: 2,
                patch: 3,
                prerelease: Some("rc.1".to_string()),
                build: Some("sha".to_string()),
            })
        );
        assert_eq!(parse_with_opts("1.2", strict), None);
        assert_eq!(parse_with_opts("tmux 3.2a", strict), None);
        assert_eq!(parse_with_opts("1.2.3a", strict), None);
        assert_eq!(parse_with_opts("1.2.3-", strict), None);
    }

    #[test]
    fn ordering_prerelease_and_build_metadata() {
        let pre1 = parse("1.0.0-alpha").unwrap();
        let pre2 = parse("1.0.0-alpha.1").unwrap();
        let pre3 = parse("1.0.0-beta.2").unwrap();
        let pre4 = parse("1.0.0-beta.11").unwrap();
        let pre5 = parse("1.0.0-pre1.2").unwrap();
        let pre6 = parse("1.0.0-pre1.10").unwrap();
        let rel_a = parse("1.0.0+build.1").unwrap();
        let rel_b = parse("1.0.0+build.2").unwrap();

        assert!(lt(&pre1, &pre2));
        assert!(lt(&pre2, &pre3));
        assert!(lt(&pre3, &pre4));
        assert!(lt(&pre5, &pre6));
        assert!(lt(&pre6, &rel_a));
        assert!(gt(&rel_a, &pre1));
        assert!(eq(&rel_a, &rel_b));
        assert_eq!(cmp(&rel_a, &rel_b), Ordering::Equal);
    }

    #[test]
    fn last_returns_highest_version() {
        let vs = vec![
            parse("0.9.0").unwrap(),
            parse("1.0.0").unwrap(),
            parse("1.0.0-dev").unwrap(),
        ];
        assert_eq!(last(&vs), Some(&Version::new(1, 0, 0)));
        assert_eq!(last(&[]), None);
    }

    #[test]
    fn range_exact_and_comparators() {
        let exact = range("1.2.3").unwrap();
        assert!(exact.has_str("1.2.3"));
        assert!(!exact.has_str("1.2.4"));

        let ge_r = range(">=1.2.3").unwrap();
        assert!(ge_r.has_str("1.2.3"));
        assert!(ge_r.has_str("2.0.0"));
        assert!(!ge_r.has_str("1.2.2"));

        let gt_r = range(">1.2.3").unwrap();
        assert!(!gt_r.has_str("1.2.3"));
        assert!(gt_r.has_str("1.2.4"));

        let le_r = range("<=1.2.3").unwrap();
        assert!(le_r.has_str("1.2.3"));
        assert!(le_r.has_str("0.0.1"));
        assert!(!le_r.has_str("1.2.4"));

        let lt_r = range("<1.2.3").unwrap();
        assert!(lt_r.has_str("1.2.2"));
        assert!(!lt_r.has_str("1.2.3"));
    }

    #[test]
    fn range_tilde_caret_wildcards_and_hyphen() {
        let tilde = range("~1.2.3").unwrap();
        assert!(tilde.has_str("1.2.3"));
        assert!(tilde.has_str("1.2.9"));
        assert!(!tilde.has_str("1.3.0"));

        let caret = range("^1.2.3").unwrap();
        assert!(caret.has_str("1.2.3"));
        assert!(caret.has_str("1.9.9"));
        assert!(!caret.has_str("2.0.0"));

        let caret_zero = range("^0.2.3").unwrap();
        assert!(caret_zero.has_str("0.2.9"));
        assert!(!caret_zero.has_str("0.3.0"));

        let caret_patch = range("^0.0.1").unwrap();
        assert!(caret_patch.has_str("0.0.1"));
        assert!(!caret_patch.has_str("0.0.2"));

        let wild = range("1.x").unwrap();
        assert!(wild.has_str("1.0.0"));
        assert!(wild.has_str("1.9.9"));
        assert!(!wild.has_str("2.0.0"));

        let any = range("*").unwrap();
        assert!(any.has_str("0.0.0"));
        assert!(any.has_str("99.0.0"));

        let hyphen = range("1.2.3 - 2.3.4").unwrap();
        assert!(hyphen.has_str("1.2.3"));
        assert!(hyphen.has_str("2.3.3"));
        assert!(!hyphen.has_str("2.3.4"));

        let hyphen_partial = range("1.2.3 - 2.3").unwrap();
        assert!(hyphen_partial.has_str("2.3.9"));
        assert!(!hyphen_partial.has_str("2.4.0"));
    }

    #[test]
    fn range_intersect_overlap_and_disjoint() {
        let r1 = range("1.0.0 - 2.0.0").unwrap();
        let r2 = range("1.5.0 - 3.0.0").unwrap();
        let common = intersect(&r1, &r2).unwrap();
        assert_eq!(common.from, Version::new(1, 5, 0));
        assert_eq!(common.to, Some(Version::new(2, 0, 0)));

        let r3 = range("2.0.0 - 3.0.0").unwrap();
        assert_eq!(intersect(&r1, &r3), None);

        let exact = range("=1.5.0").unwrap();
        let common_exact = intersect(&r1, &exact).unwrap();
        assert!(common_exact.has_str("1.5.0"));
        assert!(!common_exact.has_str("1.5.1"));
    }
}
