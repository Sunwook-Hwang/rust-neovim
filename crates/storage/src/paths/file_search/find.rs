//! Iterate the editor's path option across successive file or directory lookups.
use super::{
    CBytes, Context, MAX_PATH, init::Start, iterate::suffixes_to_add, state::split_stopdir_in_place,
};
use crate::paths::{
    WINDOWS, is_abs_name_bytes,
    retired::{expand_env_save_opt, os_isdir, os_path_exists, path_local_option},
    separator, tail_bytes, with_url_bytes,
};
use core::ffi::CStr;
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset, strlcpy_bytes};
use std::ffi::CString;

/// The parts of an option, as in 'path' and 'tags', that are not used yet.
pub struct OptionParts {
    option: Vec<u8>,
    offset: usize,
}

impl OptionParts {
    pub fn new(option: &[u8]) -> Self {
        let mut option = option.to_vec();
        option.push(0);
        Self { option, offset: 0 }
    }
    /// The next part with a NUL, in `cap` bytes.
    pub fn take(&mut self, cap: usize) -> Option<Vec<u8>> {
        if self.option.get(self.offset).copied().unwrap_or(0) == 0 {
            return None;
        }
        let mut entry = vec![0u8; cap];
        let input = CStr::from_bytes_until_nul(&self.option[self.offset..])
            .expect("the option is always NUL-terminated")
            .to_bytes();
        let (_, consumed) = copy_option_part_bytes(input, b" ,", &mut entry);
        let skip = skip_to_option_part_offset(&input[consumed..]);
        self.offset += consumed + skip;
        Some(entry)
    }
}

/// Removes backslashes immediately preceding spaces in a NUL-terminated buffer `bytes[..len + 1]`,
/// returning the new NUL-free byte length.
fn unescape_escaped_spaces(bytes: &mut [u8], mut len: usize) -> usize {
    let mut i = 0;
    while i < len {
        if bytes[i] == b'\\' && bytes[i + 1] == b' ' {
            bytes.copy_within(i + 1..=len, i);
            len -= 1;
        }
        i += 1;
    }
    len
}

/// Returns `true` when `name` is `.`, `..`, `./...`, or `../...` under `platform`.
fn is_dotted_path(name: &[u8], platform: u32) -> bool {
    let sep = |c: u8| separator(c.into(), platform, false);
    match name {
        [b'.'] => true,
        [b'.', c, ..] if sep(*c) => true,
        [b'.', b'.'] => true,
        [b'.', b'.', c, ..] if sep(*c) => true,
        _ => false,
    }
}

/// Returns `true` when `name` bypasses `'path'` search (absolute, dotted, or Windows rooted/drive).
fn is_direct_path(name: &[u8], is_abs: bool, platform: u32) -> bool {
    let sep = |c: u8| separator(c.into(), platform, false);
    is_abs
        || is_dotted_path(name, platform)
        || (platform & WINDOWS != 0
            && (name.first().is_some_and(|&c| sep(c))
                || (name.len() >= 2 && name[0] != 0 && name[1] == b':')))
}

/// What is looked for in the directories of an option.
#[derive(Clone, Copy)]
pub struct Wanted<'a> {
    /// The name, with environment variables and `~`.
    pub name: &'a [u8],
    /// The `FNAME_` flags.
    pub flags: i32,
    /// The directories, as in 'path'.
    pub option: &'a [u8],
    /// 0 for files, 1 for directories, 2 for both.
    pub what: i32,
    /// The file that `.` stands for the directory of.
    pub related: Option<&'a CStr>,
    /// Extensions to try, as in 'suffixesadd'.
    pub suffixes: &'a [u8],
}

/// A name that is looked for in the directories of an option. It has all it needs in itself, so an
/// option or a buffer that changes between two matches does no harm, and searches can be nested.
pub struct PathSearch {
    name: CString,
    flags: i32,
    pending: OptionParts,
    what: i32,
    related: Option<CString>,
    suffixes: Vec<u8>,
    platform: u32,
    /// The walk through the last directory. It remembers what was found until the search ends.
    context: Option<Context>,
    /// Whether `context` can have more matches.
    walking: bool,
    started: bool,
}

impl PathSearch {
    /// Prepares a search; `None` when the name is empty.
    pub fn new(wanted: Wanted<'_>, platform: u32) -> Option<Self> {
        if wanted.name.is_empty() {
            return None;
        }
        let source = until_nul(wanted.name);
        let mut name = expand_env_save_opt(&source, true);
        if wanted.flags & 32 != 0 {
            let len = name.len();
            name.push(0);
            let len = unescape_escaped_spaces(&mut name, len);
            name.truncate(len);
        }
        Some(Self {
            name: until_nul(&name),
            flags: wanted.flags,
            pending: OptionParts::new(wanted.option),
            what: wanted.what,
            related: wanted
                .related
                .filter(|name| with_url_bytes(name.to_bytes()) == 0)
                .map(CStr::to_owned),
            suffixes: wanted.suffixes.to_vec(),
            platform,
            context: None,
            walking: false,
            started: false,
        })
    }

    /// A search for a file or a directory in 'path' of the current buffer.
    pub fn in_path(name: &[u8], flags: i32, related: Option<&CStr>, platform: u32) -> Option<Self> {
        let mut option = path_local_option();
        if option.is_empty() {
            option = reovim_base::option_values::PATH.read().to_bytes().to_vec();
        }
        Self::new(
            Wanted {
                name,
                flags,
                option: &option,
                what: 2,
                related,
                suffixes: &suffixes_to_add(),
            },
            platform,
        )
    }

    /// The directory `name` in 'cdpath'.
    pub fn directory(
        name: &[u8],
        flags: i32,
        related: Option<&CStr>,
        platform: u32,
    ) -> Option<CString> {
        let option = reovim_base::option_values::CDPATH
            .read()
            .to_bytes()
            .to_vec();
        Self::new(
            Wanted {
                name,
                flags,
                option: &option,
                what: 1,
                related,
                suffixes: b"",
            },
            platform,
        )?
        .next(flags & 1 != 0)
    }

    /// The next match. With `report` it is an error when there is none.
    pub fn next(&mut self, report: bool) -> Option<CString> {
        let first = !core::mem::replace(&mut self.started, true);
        let name = self.name.to_bytes();
        let found = if is_direct_path(name, is_abs_name_bytes(name, self.platform), self.platform) {
            first.then(|| self.direct()).flatten()
        } else {
            self.walk()
        };
        if found.is_none() && report {
            self.report(first);
        }
        found
    }

    /// The match of a name that says itself in which directory it is.
    fn direct(&self) -> Option<CString> {
        let name = self.name.to_bytes();
        if with_url_bytes(name) != 0 {
            return Some(self.name.clone());
        }
        let related = if is_dotted_path(name, self.platform) && self.flags & 16 != 0 {
            self.related.as_deref().map(CStr::to_bytes)
        } else {
            None
        };
        let beside = related
            .filter(|related| related.len() + name.len() < MAX_PATH)
            .map(|related| {
                let tail = tail_bytes(related, self.platform, |b| b.is_ascii_alphabetic());
                &related[..related.len() - tail.len()]
            });
        let mut path = vec![0u8; MAX_PATH];
        for directory in beside.into_iter().chain([&b""[..]]) {
            path[..directory.len()].copy_from_slice(directory);
            strlcpy_bytes(&mut path[directory.len()..], name);
            let base = directory.len() + name.len();
            let mut suffixes = &self.suffixes[..];
            loop {
                let candidate = CStr::from_bytes_until_nul(&path).unwrap_or_default();
                if os_path_exists(candidate)
                    && (self.what == 2 || (self.what == 1) == os_isdir(candidate))
                {
                    return Some(candidate.to_owned());
                }
                if suffixes.is_empty() {
                    break;
                }
                let (_, consumed) = copy_option_part_bytes(suffixes, b",", &mut path[base..]);
                let skip = skip_to_option_part_offset(&suffixes[consumed..]);
                suffixes = &suffixes[consumed + skip..];
            }
        }
        None
    }

    /// The next match in the directories of the option.
    fn walk(&mut self) -> Option<CString> {
        loop {
            if self.walking {
                let found = self
                    .context
                    .as_mut()
                    .and_then(|context| context.next(self.platform));
                if found.is_some() {
                    return found;
                }
                self.walking = false;
            }
            let Some(mut entry) = self.pending.take(MAX_PATH) else {
                self.context = None;
                return None;
            };
            let stops = split_stopdir_in_place(&mut entry);
            let text = |from: usize| CStr::from_bytes_until_nul(&entry[from..]).unwrap_or_default();
            let start = Start {
                path: text(0),
                name: &self.name,
                stops: stops.map(text),
                level: 100,
                what: self.what,
                tag: false,
                related: self.related.as_deref(),
            };
            self.context = Context::restarted(self.context.take(), start, self.platform);
            self.walking = self.context.is_some();
        }
    }

    fn report(&self, first: bool) {
        let (before, after): (&[u8], &[u8]) = match (first, self.what == 1) {
            (true, false) => (b"E345: Can't find file \"", b"\" in path"),
            (true, true) => (b"E344: Can't find directory \"", b"\" in cdpath"),
            (false, false) => (b"E347: No more file \"", b"\" found in path"),
            (false, true) => (b"E346: No more directory \"", b"\" found in cdpath"),
        };
        reovim_base::upcalls::semsg(&[before, self.name.to_bytes(), after].concat());
    }
}

/// `bytes` up to the first NUL.
pub(super) fn until_nul(bytes: &[u8]) -> CString {
    CBytes::from_bytes(bytes).as_c_str().to_owned()
}

#[cfg(test)]
mod tests {
    use super::{is_direct_path, is_dotted_path, unescape_escaped_spaces};
    use crate::paths::{BACKSLASH, UNIX, WINDOWS};

    #[test]
    fn unescape_escaped_spaces_removes_only_space_escapes() {
        let mut buf = b"foo\\ bar\\tbaz\\ \0".to_vec();
        let len = buf.len() - 1;
        let new_len = unescape_escaped_spaces(&mut buf, len);
        assert_eq!(&buf[..new_len], b"foo bar\\tbaz ");
        assert_eq!(buf[new_len], 0);
    }

    #[test]
    fn dotted_and_direct_path_classification() {
        assert!(is_dotted_path(b".", UNIX));
        assert!(is_dotted_path(b"..", UNIX));
        assert!(is_dotted_path(b"./a", UNIX));
        assert!(is_dotted_path(b"../a", UNIX));
        assert!(!is_dotted_path(b".hidden", UNIX));
        assert!(!is_dotted_path(b"..hidden", UNIX));
        assert!(is_dotted_path(b"..\\a", BACKSLASH));

        assert!(is_direct_path(b"/abs", true, UNIX));
        assert!(is_direct_path(b"./rel", false, UNIX));
        assert!(!is_direct_path(b"rel/file", false, UNIX));
        assert!(is_direct_path(b"C:foo", false, WINDOWS | BACKSLASH));
        assert!(is_direct_path(b"\\root", false, WINDOWS | BACKSLASH));
    }
}
