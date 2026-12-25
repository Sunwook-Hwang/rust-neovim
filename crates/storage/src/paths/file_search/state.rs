use super::{CBytes, Context, FileId, StateCfg, VisitedEntry, VisitedList};
use crate::paths::{reovim_path_separator, with_url_bytes};
use core::{ffi::CStr, ptr};
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::utf8::decode_with_length_slice;

pub unsafe extern "C" fn reovim_file_search_cleanup(ctx: *mut Context, _h: &StateCfg) {
    if !ctx.is_null() {
        // SAFETY: `ctx` was allocated via `Box::into_raw` in `reovim_file_search_init`.
        unsafe { drop(Box::from_raw(ctx)) };
    }
}

pub fn get_or_insert_list(
    name: Option<&CStr>,
    len: usize,
    lists: &mut Vec<VisitedList>,
    h: &StateCfg,
) -> usize {
    let name_ptr = name.map_or(ptr::null(), |s| s.as_ptr().cast::<u8>());
    // SAFETY: `name_ptr` is either null or a valid NUL-terminated CStr; `h` holds live `StateCfg` callbacks.
    unsafe {
        for (idx, list) in lists.iter().enumerate() {
            if (h.compare)(name_ptr, list.name.as_ptr()) == 0 {
                if let Some(trace) = h.trace_list {
                    trace(true, name_ptr);
                }
                return idx;
            }
        }
        if let Some(trace) = h.trace_list {
            trace(false, name_ptr);
        }
    }
    let name_bytes = name.map_or_else(CBytes::empty, |s| {
        let bytes = s.to_bytes();
        CBytes::from_bytes(&bytes[..len.min(bytes.len())])
    });
    lists.push(VisitedList {
        name: name_bytes,
        visited: Vec::new(),
    });
    lists.len() - 1
}

fn wild_equal_bytes(
    mut a: &[u8],
    mut b: &[u8],
    ignore_case: bool,
    arabic: bool,
    mut to_lower: impl FnMut(i32) -> i32,
    mut breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) -> bool {
    let (mut prev, mut older) = (0, 0);
    while !a.is_empty() && !b.is_empty() {
        let (_, x) = decode_with_length_slice(a);
        let (_, y) = decode_with_length_slice(b);
        let equal = if ignore_case {
            to_lower(x) == to_lower(y)
        } else {
            x == y
        };
        if !equal && (prev != 42 || older != 42) {
            return false;
        }
        (older, prev) = (prev, x);
        a = &a[cluster_len_slice::<false>(a, arabic, &mut breaks)..];
        b = &b[cluster_len_slice::<false>(b, arabic, &mut breaks)..];
    }
    a.is_empty() == b.is_empty()
}

fn wild_equal(a: Option<&CStr>, b: Option<&CStr>, h: &StateCfg) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return a.is_none() && b.is_none();
    };
    if ptr::eq(a.as_ptr(), b.as_ptr()) {
        return true;
    }
    wild_equal_bytes(
        a.to_bytes(),
        b.to_bytes(),
        h.ignore_case.get(),
        crate::upcalls::arabic_shaping(),
        |c| crate::upcalls::reovim_upcall_l3_regex_mb_tolower(c),
        // SAFETY: `h.breaks` is a live `StateCfg` grapheme-break callback.
        |first, second, state| unsafe { (h.breaks)(first, second, state) },
    )
}

pub fn visit_entry(
    visited: &mut Vec<VisitedEntry>,
    name: &CStr,
    wild: Option<&[u8]>,
    h: &StateCfg,
) -> bool {
    let name_bytes = name.to_bytes();
    let url = with_url_bytes(name_bytes) != 0;
    // SAFETY: `h` holds live `StateCfg` callbacks.
    unsafe {
        let mut id = FileId::default();
        let stored_name = if url {
            if name_bytes.len() >= h.maxpath {
                return false;
            }
            CBytes::from_bytes(name_bytes)
        } else {
            let Some(found) = (h.stat)(name) else {
                return false;
            };
            id = found;
            CBytes::empty()
        };
        let wild_cbytes = wild.map(CBytes::from_bytes);
        let wild_cstr = wild_cbytes.as_ref().map(CBytes::as_c_str);
        for entry in visited.iter() {
            let same = if url {
                (h.compare)(entry.name.as_ptr(), stored_name.as_ptr()) == 0
            } else {
                entry.valid && entry.id == id
            };
            let entry_wild = entry.wild.as_ref().map(CBytes::as_c_str);
            if same && wild_equal(entry_wild, wild_cstr, h) {
                return false;
            }
        }
        visited.push(VisitedEntry {
            wild: wild_cbytes,
            valid: !url,
            id,
            name: stored_name,
        });
        true
    }
}

fn trim_trailing_separators(path: &[u8], platform: u32) -> usize {
    let mut len = path.len();
    while len > 1 && reovim_path_separator(i32::from(path[len - 1]), platform, false) {
        len -= 1;
    }
    len
}

fn stop_boundary_matches(stop: &[u8], path_len: usize, platform: u32) -> bool {
    stop.len() <= path_len || reovim_path_separator(i32::from(stop[path_len]), platform, false)
}

pub fn in_stoplist(
    path: &CBytes,
    len: usize,
    stops: &[CBytes],
    platform: u32,
    h: &StateCfg,
) -> bool {
    let prefix = &path.as_bytes()[..len.min(path.len())];
    let trimmed = trim_trailing_separators(prefix, platform);
    if trimmed == 0 {
        return true;
    }
    // SAFETY: `path` and each `s` are valid NUL-terminated `CBytes` and `h` holds a live `compare_n` callback.
    unsafe {
        for s in stops {
            if (h.compare_n)(s.as_ptr(), path.as_ptr(), trimmed) == 0
                && stop_boundary_matches(s.as_bytes(), trimmed, platform)
            {
                return true;
            }
        }
    }
    false
}
/// Splits a `;`-delimited stopdir string in place, unescaping `\;` to `;`.
///
/// Writes a NUL terminator at the end of the first segment (and at the `;` separator if present),
/// returning the byte index of the start of the next segment, or `None` if there is no `;`.
pub(super) fn split_stopdir_in_place(bytes: &mut [u8]) -> Option<usize> {
    let mut src = 0usize;
    let mut dst = 0usize;
    while src < bytes.len() && bytes[src] != 0 && bytes[src] != b';' {
        if bytes[src] == b'\\' && bytes.get(src + 1) == Some(&b';') {
            src += 1;
        }
        bytes[dst] = bytes[src];
        dst += 1;
        src += 1;
    }
    let has_next = bytes.get(src) == Some(&b';');
    bytes[dst] = 0;
    if has_next {
        bytes[src] = 0;
        Some(src + 1)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::split_stopdir_in_place;
    use crate::paths::file_search::{CBytes, Context, StackFrame, VisitedList};

    #[test]
    fn split_stopdir_unescapes_semicolons_and_advances() {
        let mut buf = b"a\\;b;c\0".to_vec();
        let next = split_stopdir_in_place(&mut buf).unwrap();
        assert_eq!(&buf[..3], b"a;b");
        assert_eq!(buf[3], 0);
        assert_eq!(&buf[next..next + 1], b"c");
        assert_eq!(split_stopdir_in_place(&mut buf[next..]), None);
    }

    #[test]
    fn cbytes_and_context_lifecycle() {
        let mut s = CBytes::from_bytes(b"foo/bar");
        assert_eq!(s.len(), 7);
        assert_eq!(s.as_bytes(), b"foo/bar");
        s.prepend_bytes(b"pre/");
        assert_eq!(s.as_bytes(), b"pre/foo/bar");
        s.remove_prefix(4);
        assert_eq!(s.as_bytes(), b"foo/bar");
        s.truncate(3);
        assert_eq!(s.as_bytes(), b"foo");
        s.clear();
        assert!(s.is_empty());

        let mut ctx = Context::new();
        ctx.stack.push(StackFrame::new(b"/tmp", b"**\x05", 10, 0));
        ctx.start = Some(CBytes::from_bytes(b"/tmp"));
        ctx.stops = Some(vec![CBytes::from_bytes(b"/")]);
        ctx.file_lists.push(VisitedList {
            name: CBytes::from_bytes(b"a.rs"),
            visited: Vec::new(),
        });
        ctx.files = Some(0);
        ctx.clear();
        assert!(ctx.stack.is_empty());
        assert!(ctx.start.is_none());
        assert!(ctx.stops.is_none());
        assert_eq!(ctx.file_lists.len(), 1);
        ctx.clear_visited();
        assert!(ctx.file_lists.is_empty());
        assert!(ctx.files.is_none());
    }

    #[test]
    fn wild_equal_bytes_matches_case_and_doublestar_depth() {
        let lower = |c: i32| {
            u8::try_from(c)
                .map(|b| i32::from(b.to_ascii_lowercase()))
                .unwrap_or(c)
        };
        let always_break = |_: i32, _: i32, _: &mut i32| true;
        let eq = |a, b, ic| super::wild_equal_bytes(a, b, ic, false, lower, always_break);
        assert!(eq(b"*.rs", b"*.rs", false));
        assert!(!eq(b"*.RS", b"*.rs", false));
        assert!(eq(b"*.RS", b"*.rs", true));
        assert!(eq(b"**\x05/a", b"**\x09/a", false));
        assert!(!eq(b"a", b"ab", false));
    }

    #[test]
    fn stoplist_helpers_trim_separators_and_check_boundary() {
        assert_eq!(super::trim_trailing_separators(b"", 1), 0);
        assert_eq!(super::trim_trailing_separators(b"/", 1), 1);
        assert_eq!(super::trim_trailing_separators(b"/tmp/foo///", 1), 8);
        assert!(super::stop_boundary_matches(b"/tmp/foo", 8, 1));
        assert!(super::stop_boundary_matches(b"/tmp/foo/bar", 8, 1));
        assert!(!super::stop_boundary_matches(b"/tmp/foobar", 8, 1));
    }
}
