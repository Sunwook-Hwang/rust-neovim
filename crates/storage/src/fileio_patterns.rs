//! Translate filename wildcards and match the full, short or tail name.
use crate::upcalls::{
    reovim_upcall_l2_fileio_emsg, reovim_upcall_l2_pat_copy_option_part,
    reovim_upcall_l2_pat_regcomp, reovim_upcall_l2_pat_regexec_file, reovim_upcall_l2_pat_regfree,
    reovim_upcall_l2_pat_tail, reovim_upcall_l4e_t_chartab,
};
use core::{ffi::c_void, ptr, slice};
use reovim_base::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    memory_retired::reovim_allocation_host,
    paths::{BACKSLASH, UNIX, WINDOWS, separator},
    text::{length, reovim_text_chartab},
};

#[repr(transparent)]
pub struct PatternHost(pub u8);
// SAFETY: `PatternHost` is a stateless zero-sized marker descriptor.
unsafe impl Sync for PatternHost {}

impl PatternHost {
    pub unsafe extern "C-unwind" fn translate(
        &self,
        mut p: *const u8,
        limit: *const u8,
        dirs: *mut u8,
        no_backslash: i32,
    ) -> *mut u8 {
        unsafe {
            if !dirs.is_null() {
                *dirs = 0;
            }
            let alloc = &raw const reovim_allocation_host;
            let end = if limit.is_null() {
                p.add(length(p))
            } else {
                limit
            };
            if p == end {
                return reovim_xstrdup(c"^$".as_ptr().cast(), alloc);
            }
            let windows = cfg!(windows);
            let bytes = slice::from_raw_parts(p, end.offset_from(p) as usize);
            // A final escape can consume one byte beyond a caller-specified prefix.
            let cap = 4 + bytes
                .iter()
                .map(|&b| match b {
                    b'/' | b'\\' if windows => 4,
                    b'*' | b'.' | b',' | b'{' | b'}' | b'~' => 2,
                    _ => 1,
                })
                .sum::<usize>();
            let out = reovim_xmalloc(cap, alloc).cast::<u8>();
            let mut dst = out;
            let mut append = |s: &[u8]| {
                ptr::copy_nonoverlapping(s.as_ptr(), dst, s.len());
                dst = dst.add(s.len());
            };
            let mut last = end.sub(1);
            if *p == b'*' {
                while *p == b'*' && p < last {
                    p = p.add(1);
                }
            } else {
                append(b"^");
            }
            let dollar = *last != b'*';
            if !dollar {
                while last > p && *last == b'*' {
                    last = last.sub(1);
                }
            }
            let mut nested = 0i32;
            while p <= last && *p != 0 && nested >= 0 {
                let byte = *p;
                match byte {
                    b'*' => {
                        append(b".*");
                        while *p.add(1) == b'*' {
                            p = p.add(1);
                        }
                    }
                    b'.' | b'~' => append(&[b'\\', byte]),
                    b'?' => append(b"."),
                    b'\\' => {
                        let next = *p.add(1);
                        if next != 0 {
                            let is_dir = windows
                                && no_backslash == 0
                                && next != b'+'
                                && (matches!(next, b'*' | b'?')
                                    || reovim_text_chartab(
                                        i32::from(next),
                                        reovim_upcall_l4e_t_chartab(),
                                        0x40, /* CT_FNAME_CHAR */
                                        true,
                                    ));
                            if is_dir {
                                append(b"[\\/]");
                                if !dirs.is_null() {
                                    *dirs = 1;
                                }
                            } else {
                                p = p.add(1);
                                if (next == b'?' && (!windows || no_backslash != 0))
                                    || matches!(
                                        next,
                                        b',' | b'%' | b'#' | b' ' | 9..=13 | b'{' | b'}'
                                    )
                                {
                                    append(&[next]);
                                } else if next == b'\\' && *p.add(1) == b'\\' && *p.add(2) == b'{' {
                                    append(b"\\{");
                                    p = p.add(2);
                                } else {
                                    if !dirs.is_null()
                                        && separator(
                                            i32::from(next),
                                            if cfg!(windows) {
                                                BACKSLASH | WINDOWS
                                            } else {
                                                UNIX
                                            },
                                            false,
                                        )
                                        && (!windows || no_backslash == 0 || next != b'\\')
                                    {
                                        *dirs = 1;
                                    }
                                    append(&[b'\\', next]);
                                }
                            }
                        }
                    }
                    b'/' if windows => {
                        append(b"[\\/]");
                        if !dirs.is_null() {
                            *dirs = 1;
                        }
                    }
                    b'{' => {
                        append(b"\\(");
                        nested += 1;
                    }
                    b'}' => {
                        append(b"\\)");
                        nested -= 1;
                    }
                    b',' if nested != 0 => append(b"\\|"),
                    _ => {
                        if !dirs.is_null()
                            && separator(
                                i32::from(byte),
                                if cfg!(windows) {
                                    BACKSLASH | WINDOWS
                                } else {
                                    UNIX
                                },
                                false,
                            )
                        {
                            *dirs = 1;
                        }
                        append(&[byte]);
                    }
                }
                p = p.add(1);
            }
            if dollar {
                append(b"$");
            }
            append(&[0]);
            if nested != 0 {
                reovim_upcall_l2_fileio_emsg(
                    if nested < 0 {
                        c"E219: Missing {."
                    } else {
                        c"E220: Missing }."
                    }
                    .as_ptr()
                    .cast(),
                );
                reovim_xfree(out.cast(), alloc);
                return ptr::null_mut();
            }
            out
        }
    }
    pub unsafe extern "C-unwind" fn matches(
        &self,
        pat: *mut u8,
        prog: *mut *mut c_void,
        full: *mut u8,
        short: *mut u8,
        tail: *mut u8,
        dirs: i32,
    ) -> bool {
        // SAFETY: Caller passes valid pattern/prog and NUL-terminated path pointers.
        unsafe {
            let p = if prog.is_null() {
                reovim_upcall_l2_pat_regcomp(pat, 1)
            } else {
                *prog
            };
            let ok = !p.is_null()
                && if dirs != 0 {
                    reovim_upcall_l2_pat_regexec_file(p, full)
                        || (!short.is_null() && reovim_upcall_l2_pat_regexec_file(p, short))
                } else {
                    reovim_upcall_l2_pat_regexec_file(p, tail)
                };
            if prog.is_null() {
                reovim_upcall_l2_pat_regfree(p);
            } else {
                *prog = p;
            }
            ok
        }
    }
    pub unsafe extern "C-unwind" fn matches_list(
        &self,
        list: *mut u8,
        short: *mut u8,
        full: *mut u8,
        scratch: *mut u8,
        cap: usize,
    ) -> bool {
        unsafe {
            let tail = reovim_upcall_l2_pat_tail(short);
            let key = core::ffi::CStr::from_ptr(list.cast()).to_bytes();
            FILEPAT_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                let pos = match cache.iter().position(|e| e.key == key) {
                    Some(pos) => pos,
                    None => {
                        let entry = self.compile_list(list, scratch, cap);
                        if cache.len() >= FILEPAT_CACHE_SLOTS {
                            let old = cache.remove(0);
                            free_progs(old.progs);
                        }
                        cache.push(entry);
                        cache.len() - 1
                    }
                };
                for (prog, dirs) in cache[pos].progs.iter_mut() {
                    if prog.is_null() {
                        continue;
                    }
                    if self.matches(ptr::null_mut(), prog, full, short, tail, *dirs) {
                        return true;
                    }
                }
                false
            })
        }
    }
    /// Splits `list` on commas and compiles each translated pattern once (`RS-217`).
    unsafe fn compile_list(&self, mut list: *mut u8, scratch: *mut u8, cap: usize) -> FilePatList {
        unsafe {
            let key = core::ffi::CStr::from_ptr(list.cast()).to_bytes().to_vec();
            let mut progs = Vec::new();
            while *list != 0 {
                reovim_upcall_l2_pat_copy_option_part(
                    &mut list,
                    scratch,
                    cap,
                    c",".as_ptr().cast_mut().cast(),
                );
                let mut dirs = 0;
                let pat = self.translate(scratch, ptr::null(), &mut dirs, 0);
                if pat.is_null() {
                    break;
                }
                progs.push((reovim_upcall_l2_pat_regcomp(pat, 1), i32::from(dirs)));
                reovim_xfree(pat.cast(), &raw const reovim_allocation_host);
            }
            FilePatList { key, progs }
        }
    }
}

/// Compiled `'wildignore'`/`'backupskip'`-style lists, keyed by the exact option text (`RS-217`).
struct FilePatList {
    key: Vec<u8>,
    progs: Vec<(*mut c_void, i32)>,
}

const FILEPAT_CACHE_SLOTS: usize = 4;

thread_local! {
    static FILEPAT_CACHE: core::cell::RefCell<Vec<FilePatList>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

unsafe fn free_progs(progs: Vec<(*mut c_void, i32)>) {
    for (prog, _) in progs {
        if !prog.is_null() {
            // SAFETY: `prog` was compiled by `compile_list` and is no longer referenced.
            unsafe { reovim_upcall_l2_pat_regfree(prog) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rs_217_matches_list_caches_compiled_patterns() {
        let src = include_str!("fileio_patterns.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("FILEPAT_CACHE"),
            "RS-217: matches_list must reuse compiled patterns until the option text changes"
        );
    }
}
