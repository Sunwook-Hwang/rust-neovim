//! Build the ordered runtime search path, inserting packages before explicit after directories.
use super::{
    cache::{Item, SearchPath},
    search::{path_limit, reovim_path_is_after},
};
use core::{ffi::CStr, ptr};
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

struct Builder {
    seen: HashSet<Vec<u8>>,
    items: Vec<Item>,
    after: Vec<Vec<u8>>,
}

impl Builder {
    fn push_path(&mut self, dir: &CStr, after: bool, position: usize) {
        if self.seen.contains(dir.to_bytes()) {
            return;
        }
        self.seen.insert(dir.to_bytes().to_vec());
        self.items
            .push(Item::new(dir.to_bytes(), after, false, position));
    }

    fn expand_rtp_entry(&mut self, dir: &CStr, after: bool, position: usize) {
        if self.seen.contains(dir.to_bytes()) {
            return;
        }
        if dir.to_bytes().is_empty() {
            self.push_path(dir, after, position);
        }
        // SAFETY: `dir` is a valid `CStr`; wildcard expansion runs on the main editor thread.
        unsafe {
            let mut num = 0;
            let mut files = ptr::null_mut();
            let mut pattern = dir.as_ptr().cast_mut().cast();
            // Expand directories without running the editor break check while rebuilding the cache.
            if crate::paths::native::gen_expand_wildcards(
                1,
                &mut pattern,
                &mut num,
                &mut files,
                0x40001,
            ) == 1
            {
                for i in 0..num {
                    let value = CStr::from_ptr((*files.add(i as usize)).cast());
                    self.push_path(value, after, position);
                }
                crate::paths::native::free_wild(num, files);
            }
        }
    }

    fn expand_pack_entry(&mut self, base: &[u8], position: usize) {
        for suffix in [b"/pack/*/start/*".as_slice(), b"/start/*"] {
            if base.len() + suffix.len() + 1 > path_limit() {
                continue;
            }
            let mut name = [base, suffix].concat();
            name.push(0);
            if let Ok(cstr) = CStr::from_bytes_until_nul(&name) {
                self.expand_rtp_entry(cstr, false, position);
            }
            name.pop();
            name.extend_from_slice(b"/after\0");
            self.after.push(name);
        }
    }

    fn finish(self) -> SearchPath {
        Arc::new(self.items)
    }
}

fn next_option(rest: &mut &[u8], buf: &mut [u8]) -> usize {
    let (len, consumed) = copy_option_part_bytes(rest, b",", buf);
    let skip = skip_to_option_part_offset(&rest[consumed..]);
    *rest = &rest[consumed + skip..];
    len
}

pub(super) fn reovim_runtime_search_path_build() -> SearchPath {
    // SAFETY: Main-thread rebuild of runtime search path from global `p_pp` and `p_rtp`.
    unsafe {
        let mut work = Builder {
            seen: HashSet::new(),
            items: Vec::new(),
            after: Vec::new(),
        };
        let mut buf = vec![0; path_limit()];
        let mut packages = Vec::new();
        let mut pack_used = HashMap::new();
        let mut pp_rest = CStr::from_ptr(
            (*crate::startup::globals_retired::p_pp
                .get()
                .cast_const()
                .cast::<*mut u8>())
            .cast(),
        )
        .to_bytes();
        while !pp_rest.is_empty() {
            let start = pp_rest;
            let length = next_option(&mut pp_rest, &mut buf);
            // packpath keys use the original option bytes with the decoded entry length.
            let key = start[..length].to_vec();
            pack_used.insert(key.clone(), false);
            packages.push(key);
        }
        let rtp_bytes = CStr::from_ptr(
            (*crate::startup::globals_retired::p_rtp
                .get()
                .cast_const()
                .cast::<*mut u8>())
            .cast(),
        )
        .to_bytes();
        let mut rtp_rest = rtp_bytes;
        while !rtp_rest.is_empty() {
            let start = rtp_rest;
            let position = rtp_bytes.len() - start.len();
            let length = next_option(&mut rtp_rest, &mut buf);
            let is_after = reovim_path_is_after(&buf[..length]);
            if is_after {
                rtp_rest = start;
                break;
            }
            if let Ok(dir) = CStr::from_bytes_until_nul(&buf) {
                work.expand_rtp_entry(dir, false, position);
                // Duplicate runtime entries still expand packages at each explicit position.
                if let Some(used) = pack_used.get_mut(dir.to_bytes()) {
                    *used = true;
                    work.expand_pack_entry(dir.to_bytes(), position);
                }
            }
        }
        let sentinel = (rtp_bytes.len() - rtp_rest.len()).saturating_sub(1);
        for package in packages {
            if !pack_used[&package] {
                work.expand_pack_entry(&package, sentinel);
            }
        }
        for after in std::mem::take(&mut work.after) {
            if let Ok(cstr) = CStr::from_bytes_with_nul(&after) {
                work.expand_rtp_entry(cstr, true, sentinel);
            }
        }
        while !rtp_rest.is_empty() {
            let position = rtp_bytes.len() - rtp_rest.len();
            let length = next_option(&mut rtp_rest, &mut buf);
            if let Ok(dir) = CStr::from_bytes_until_nul(&buf) {
                work.expand_rtp_entry(dir, reovim_path_is_after(&buf[..length]), position);
            }
        }
        work.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_option_splits_comma_and_escaped_entries() {
        let mut rest = b"foo\\,bar,  baz,qux".as_slice();
        let mut buf = [0u8; 64];

        let n1 = next_option(&mut rest, &mut buf);
        assert_eq!(&buf[..n1], b"foo,bar");
        assert_eq!(buf[n1], 0);
        assert_eq!(rest, b"baz,qux");

        let n2 = next_option(&mut rest, &mut buf);
        assert_eq!(&buf[..n2], b"baz");
        assert_eq!(rest, b"qux");

        let n3 = next_option(&mut rest, &mut buf);
        assert_eq!(&buf[..n3], b"qux");
        assert!(rest.is_empty());
    }
}
