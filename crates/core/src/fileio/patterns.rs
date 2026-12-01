//! Translate filename wildcards and match the full, short or tail name.
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    foundations::memory_retired::reovim_allocation_host,
    options::reovim_copy_option_part,
    paths::retired::reovim_native_path_host,
    regex::{reovim_vim_regcomp, reovim_vim_regexec_string},
    text::{length, reovim_text_chartab},
    value::abi_types::{Match, Prog},
};
use core::{ptr, slice};

#[repr(transparent)]
pub(crate) struct PatternHost(pub(super) u8);

impl PatternHost {
    pub(crate) unsafe extern "C-unwind" fn translate(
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
            let paths = &reovim_native_path_host;
            let alloc = &raw const reovim_allocation_host;
            let end = if limit.is_null() {
                p.add(length(p))
            } else {
                limit
            };
            if p == end {
                return reovim_xstrdup(c"^$".as_ptr().cast(), alloc);
            }
            let windows = paths.backslash_filenames();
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
                            let w = &*super::retired::REOVIM_OPTION_HOST.0.windows();
                            let is_dir = windows
                                && no_backslash == 0
                                && next != b'+'
                                && (matches!(next, b'*' | b'?')
                                    || reovim_text_chartab(
                                        i32::from(next),
                                        (*w.text_host()).chartab(),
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
                                        && paths.is_separator(next)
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
                        if !dirs.is_null() && paths.is_separator(byte) {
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
                super::retired::pattern_brace_error(nested < 0);
                reovim_xfree(out.cast(), alloc);
                return ptr::null_mut();
            }
            out
        }
    }
    pub(super) unsafe extern "C-unwind" fn matches(
        &self,
        pat: *mut u8,
        prog: *mut *mut Prog,
        full: *mut u8,
        short: *mut u8,
        tail: *mut u8,
        dirs: i32,
    ) -> bool {
        unsafe {
            let options = &super::retired::REOVIM_OPTION_HOST.0;
            let regex = &raw const crate::regex::reovim_regex_host;
            let mut m: Match = core::mem::zeroed();
            m.ic = *options.file_ignore_case() != 0;
            m.prog = if prog.is_null() {
                reovim_vim_regcomp(pat, 1, regex)
            } else {
                *prog
            };
            let ok = !m.prog.is_null()
                && if dirs != 0 {
                    reovim_vim_regexec_string(&mut m, full, 0, false, regex)
                        || (!short.is_null()
                            && reovim_vim_regexec_string(&mut m, short, 0, false, regex))
                } else {
                    reovim_vim_regexec_string(&mut m, tail, 0, false, regex)
                };
            if prog.is_null() {
                options.completion_free_regex(m.prog);
            } else {
                *prog = m.prog;
            }
            ok
        }
    }
    pub(crate) unsafe extern "C-unwind" fn matches_list(
        &self,
        list: *mut u8,
        short: *mut u8,
        full: *mut u8,
        scratch: *mut u8,
        cap: usize,
    ) -> bool {
        unsafe {
            let tail = reovim_native_path_host.tail(short);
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
            let regex = &raw const crate::regex::reovim_regex_host;
            let mut progs = Vec::new();
            while *list != 0 {
                reovim_copy_option_part(
                    &mut list,
                    scratch,
                    cap,
                    c",".as_ptr().cast_mut().cast(),
                    &raw const super::retired::REOVIM_OPTION_HOST.0,
                );
                let mut dirs = 0;
                let pat = self.translate(scratch, ptr::null(), &mut dirs, 0);
                if pat.is_null() {
                    break;
                }
                progs.push((reovim_vim_regcomp(pat, 1, regex), i32::from(dirs)));
                reovim_xfree(pat.cast(), &raw const reovim_allocation_host);
            }
            FilePatList { key, progs }
        }
    }
}

/// Compiled `'wildignore'`/`'backupskip'`-style lists, keyed by the exact option text (`RS-217`).
struct FilePatList {
    key: Vec<u8>,
    progs: Vec<(*mut Prog, i32)>,
}

const FILEPAT_CACHE_SLOTS: usize = 4;

thread_local! {
    static FILEPAT_CACHE: core::cell::RefCell<Vec<FilePatList>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

unsafe fn free_progs(progs: Vec<(*mut Prog, i32)>) {
    let options = &super::retired::REOVIM_OPTION_HOST.0;
    for (prog, _) in progs {
        if !prog.is_null() {
            // SAFETY: `prog` was compiled by `compile_list` and is no longer referenced.
            unsafe { options.completion_free_regex(prog) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rs_217_matches_list_caches_compiled_patterns() {
        let src = include_str!("patterns.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("FILEPAT_CACHE"),
            "RS-217: matches_list must reuse compiled patterns until the option text changes"
        );
    }
}
