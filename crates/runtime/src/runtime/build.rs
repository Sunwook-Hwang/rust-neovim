//! Build the ordered runtime search path, inserting packages before explicit after directories.
use super::{
    cache::{Item, SearchPath},
    search::{path_limit, reovim_path_is_after},
};
use crate::{
    allocation::{xmalloc, xstrdup},
    options::reovim_copy_option_part,
};
use core::{ffi::CStr, ptr, slice};
use std::collections::{HashMap, HashSet};

struct Builder {
    seen: HashSet<Vec<u8>>,
    items: Vec<Item>,
    after: Vec<Vec<u8>>,
}

impl Builder {
    unsafe fn push_path(&mut self, dir: &CStr, after: bool, position: usize) {
        if self.seen.contains(dir.to_bytes()) {
            return;
        }
        self.seen.insert(dir.to_bytes().to_vec());
        self.items.push(Item {
            path: unsafe { xstrdup(dir.as_ptr().cast()) },
            after,
            pack_inserted: false,
            has_lua: -1,
            position,
        });
    }

    unsafe fn expand_rtp_entry(&mut self, dir: &CStr, after: bool, position: usize) {
        unsafe {
            if self.seen.contains(dir.to_bytes()) {
                return;
            }
            if dir.to_bytes().is_empty() {
                self.push_path(dir, after, position);
            }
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

    unsafe fn expand_pack_entry(&mut self, base: &[u8], position: usize) {
        for suffix in [b"/pack/*/start/*".as_slice(), b"/start/*"] {
            if base.len() + suffix.len() + 1 > path_limit() {
                continue;
            }
            let mut name = [base, suffix].concat();
            name.push(0);
            unsafe {
                self.expand_rtp_entry(CStr::from_bytes_with_nul_unchecked(&name), false, position);
            }
            name.pop();
            name.extend_from_slice(b"/after\0");
            self.after.push(name);
        }
    }

    unsafe fn finish(self) -> SearchPath {
        let n = self.items.len();
        let cap = if n == 0 {
            0
        } else {
            n.next_power_of_two().max(8)
        };
        let items = if cap == 0 {
            ptr::null_mut()
        } else {
            unsafe {
                let storage = xmalloc(cap * size_of::<Item>()).cast();
                ptr::copy_nonoverlapping(self.items.as_ptr(), storage, n);
                storage
            }
        };
        SearchPath {
            items,
            size: n,
            capacity: cap,
        }
    }
}

unsafe fn next_option(cursor: &mut *mut u8, buf: &mut [u8]) -> usize {
    unsafe {
        reovim_copy_option_part(
            cursor,
            buf.as_mut_ptr(),
            buf.len(),
            c",".as_ptr().cast_mut().cast(),
        )
    }
}

pub(super) unsafe fn reovim_runtime_search_path_build() -> SearchPath {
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
        let mut cursor = *crate::startup::globals_retired::p_pp
            .get()
            .cast_const()
            .cast::<*mut u8>();
        while *cursor != 0 {
            let start = cursor;
            let length = next_option(&mut cursor, &mut buf);
            // packpath keys use the original option bytes with the decoded entry length.
            let key = slice::from_raw_parts(start, length).to_vec();
            pack_used.insert(key.clone(), false);
            packages.push(key);
        }
        let mut cursor = *crate::startup::globals_retired::p_rtp
            .get()
            .cast_const()
            .cast::<*mut u8>();
        while *cursor != 0 {
            let start = cursor;
            let length = next_option(&mut cursor, &mut buf);
            let position = start.offset_from(
                *crate::startup::globals_retired::p_rtp
                    .get()
                    .cast_const()
                    .cast::<*mut u8>(),
            ) as usize;
            let is_after = reovim_path_is_after(buf.as_ptr(), length);
            if is_after {
                cursor = start;
                break;
            }
            let dir = CStr::from_ptr(buf.as_ptr().cast());
            work.expand_rtp_entry(dir, false, position);
            // Duplicate runtime entries still expand packages at each explicit position.
            if let Some(used) = pack_used.get_mut(dir.to_bytes()) {
                *used = true;
                work.expand_pack_entry(dir.to_bytes(), position);
            }
        }
        let sentinel = (cursor.offset_from(
            *crate::startup::globals_retired::p_rtp
                .get()
                .cast_const()
                .cast::<*mut u8>(),
        ) as usize)
            .saturating_sub(1);
        for package in packages {
            if !pack_used[&package] {
                work.expand_pack_entry(&package, sentinel);
            }
        }
        for after in std::mem::take(&mut work.after) {
            work.expand_rtp_entry(CStr::from_bytes_with_nul_unchecked(&after), true, sentinel);
        }
        while *cursor != 0 {
            let start = cursor;
            let length = next_option(&mut cursor, &mut buf);
            work.expand_rtp_entry(
                CStr::from_ptr(buf.as_ptr().cast()),
                reovim_path_is_after(buf.as_ptr(), length),
                start.offset_from(
                    *crate::startup::globals_retired::p_rtp
                        .get()
                        .cast_const()
                        .cast::<*mut u8>(),
                ) as usize,
            );
        }
        work.finish()
    }
}
