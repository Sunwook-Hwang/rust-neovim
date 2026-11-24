//! Recursive directory scans for wildcard path components.
use super::compare::reovim_path_fnamencmp;
use super::retired::{
    DirectoryStorage, MAXPATHL, os_closedir, os_file_is_readable, os_path_exists, os_scandir,
    os_scandir_next, path_breakcheck, path_link_exists, path_sort, reovim_allocation_host,
    reovim_file_pattern_host, utf8proc_grapheme_break_stateful,
};
use super::wildcard::reovim_path_add_file;
use super::{UNIX, WINDOWS, reovim_path_wild, separator};
use crate::allocation::{reovim_xfree, reovim_xmalloc};
use crate::garray::GArray;
use crate::grapheme::reovim_cluster_len;
use crate::regex::{Match, reovim_vim_regcomp, reovim_vim_regexec_string};
use crate::text::{halve_with, length, reovim_text_strlcat, reovim_text_strlcpy};
use crate::utf8::reovim_utf_ptr2char;
use crate::value::expression::text::reovim_rem_backslash;
use crate::value::mbyte::reovim_mb_isalpha;
use core::{
    ffi::c_void,
    ptr, slice,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

const ICASE: i32 = 0x100;
const NOERROR: i32 = 0x200;
const NOTWILD: i32 = 0x400;
const ALLLINKS: i32 = 0x1000;
const DODOT: i32 = 0x4000;
const NOBREAK: i32 = 0x40000;

// Nested scans and editor events share both counters in the original editor.
static STAR_DEPTH: AtomicUsize = AtomicUsize::new(0);
static DOT_COUNT: AtomicUsize = AtomicUsize::new(0);

unsafe fn scandir_next_with_dots(dir: *mut c_void) -> *const u8 {
    if dir.is_null() {
        DOT_COUNT.store(0, Relaxed);
        return ptr::null();
    }
    match DOT_COUNT.fetch_add(1, Relaxed) {
        0 => c".".as_ptr().cast(),
        1 => c"..".as_ptr().cast(),
        _ => unsafe { os_scandir_next(dir) },
    }
}

struct Expansion {
    gap: *mut GArray,
    flags: i32,
    platform: u32,
}

impl Expansion {
    unsafe fn descend(&self, path: *const u8, offset: usize, did_star: bool) {
        STAR_DEPTH.fetch_add(1, Relaxed);
        unsafe {
            self.do_path_expand(path, offset, did_star);
        }
        STAR_DEPTH.fetch_sub(1, Relaxed);
    }

    // Copy through the first expandable component. The original pathname supplies
    // the untouched remainder even when removing an escape shortens the prefix.
    unsafe fn component(
        &self,
        path: *const u8,
        offset: usize,
        buf: *mut u8,
    ) -> (usize, usize, *const u8) {
        unsafe {
            let text = &raw const crate::value::expression::text::retired::reovim_text_host;
            let mb = &*(*crate::host_tables::option()).mbyte();
            let mut index = 0;
            let mut start = 0;
            let mut wild = false;
            while *path.add(index) != 0 {
                let p = path.add(index);
                let c = *p;
                if index >= offset && reovim_rem_backslash(text, p) {
                    *buf.add(index) = c;
                    index += 1;
                } else if separator(c.into(), self.platform, true) {
                    if wild {
                        break;
                    }
                    start = index + 1;
                } else if index >= offset {
                    wild |= b"*?[".contains(&c)
                        || (self.platform & WINDOWS == 0
                            && (b"{~$".contains(&c)
                                || (!super::compare::ignore_case()
                                    && self.flags & ICASE != 0
                                    && reovim_mb_isalpha(reovim_utf_ptr2char(p), mb))));
                }
                let p = path.add(index);
                let n = reovim_cluster_len(
                    p,
                    0,
                    false,
                    utf8proc_grapheme_break_stateful,
                    crate::value::mbyte::MbyteHost::arabic_shaping(),
                ) as usize;
                ptr::copy_nonoverlapping(p, buf.add(index), n);
                index += n;
            }
            *buf.add(index) = 0;
            let tail = path.add(index);
            let mut i = offset;
            while i < start {
                if reovim_rem_backslash(text, buf.add(i)) {
                    ptr::copy(buf.add(i + 1), buf.add(i), index - i);
                    index -= 1;
                    start -= 1;
                }
                i += 1;
            }
            (start, index, tail)
        }
    }

    unsafe fn do_path_expand(&self, path: *const u8, offset: usize, did_star: bool) -> usize {
        unsafe {
            let alloc = &raw const reovim_allocation_host;
            let text = &raw const crate::value::expression::text::retired::reovim_text_host;
            let options = &(*crate::host_tables::option());
            let before = (*self.gap).len;
            if STAR_DEPTH.load(Relaxed) > 0 && self.flags & NOBREAK == 0 {
                path_breakcheck();
                if ((&raw const crate::startup::globals_retired::got_int).cast::<bool>())
                    .read_volatile()
                {
                    return 0;
                }
            }

            let cap = length(path) + MAXPATHL;
            let buf: *mut u8 = reovim_xmalloc(cap, alloc).cast();
            let (start, end, tail) = self.component(path, offset, buf);
            let component = buf.add(start);
            let size = end - start;
            let starstar = slice::from_raw_parts(component, size)
                .windows(2)
                .any(|w| w == b"**");
            let starts_dot = *component == b'.';
            let pat =
                reovim_file_pattern_host.translate(component, buf.add(end), ptr::null_mut(), 0);
            if pat.is_null() {
                reovim_xfree(buf.cast(), alloc);
                return 0;
            }
            let mut m: Match = core::mem::zeroed();
            m.ic = self.platform & UNIX == 0
                || self.flags & ICASE != 0
                || super::compare::ignore_case();
            let silent = i32::from(self.flags & (NOERROR | NOTWILD) != 0);
            (*(&raw mut crate::startup::globals_retired::emsg_silent).cast::<i32>()) += silent;
            m.prog = reovim_vim_regcomp(
                pat,
                1 | if self.flags & NOBREAK != 0 { 16 } else { 0 },
                &raw const crate::regex::reovim_regex_host,
            );
            (*(&raw mut crate::startup::globals_retired::emsg_silent).cast::<i32>()) -= silent;
            reovim_xfree(pat.cast(), alloc);
            if m.prog.is_null() && self.flags & NOTWILD == 0 {
                reovim_xfree(buf.cast(), alloc);
                return 0;
            }

            if !did_star && STAR_DEPTH.load(Relaxed) < 100 && starstar && size == 2 && *tail == b'/'
            {
                reovim_text_strlcpy(component, tail.add(1), cap - start);
                self.descend(buf, start, true);
            }
            *component = 0;
            let dirpath = if *buf == 0 {
                c".".as_ptr().cast()
            } else {
                buf.cast_const()
            };
            if os_file_is_readable(dirpath) {
                let dir = reovim_xmalloc(core::mem::size_of::<DirectoryStorage>(), alloc);
                if os_scandir(dir, dirpath) {
                    scandir_next_with_dots(ptr::null_mut());
                    while !((&raw const crate::startup::globals_retired::got_int).cast::<bool>())
                        .read_volatile()
                    {
                        let name = scandir_next_with_dots(dir);
                        if name.is_null() {
                            break;
                        }
                        if *name == b'.'
                            && !starts_dot
                            && (self.flags & DODOT == 0
                                || *name.add(1) == 0
                                || (*name.add(1) == b'.' && *name.add(2) == 0))
                        {
                            continue;
                        }
                        let matched = !m.prog.is_null()
                            && reovim_vim_regexec_string(
                                &mut m,
                                name,
                                0,
                                false,
                                &raw const crate::regex::reovim_regex_host,
                            );
                        if !matched
                            && (self.flags & NOTWILD == 0
                                || reovim_path_fnamencmp(
                                    path.add(start),
                                    name,
                                    size,
                                    self.platform,
                                ) != 0)
                        {
                            continue;
                        }
                        let len = start + reovim_text_strlcpy(component, name, cap - start);
                        if len + 1 >= cap {
                            continue;
                        }
                        let rest = buf.add(len);
                        if starstar && STAR_DEPTH.load(Relaxed) < 100 {
                            reovim_text_strlcpy(rest, c"/**".as_ptr().cast(), cap - len);
                            reovim_text_strlcat(rest, tail, cap - len);
                            self.descend(buf, len + 1, true);
                        }
                        reovim_text_strlcpy(rest, tail, cap - len);
                        if reovim_path_wild(tail, self.platform, 1) {
                            if STAR_DEPTH.load(Relaxed) < 100 {
                                self.descend(buf, len + 1, false);
                            }
                        } else {
                            if *tail != 0 {
                                halve_with(rest.add(1), |p| reovim_rem_backslash(text, p));
                            }
                            let exists = if self.flags & ALLLINKS != 0 {
                                path_link_exists(buf)
                            } else {
                                os_path_exists(buf)
                            };
                            if exists {
                                reovim_path_add_file(self.gap, buf, self.flags, self.platform);
                            }
                        }
                    }
                    os_closedir(dir);
                }
                reovim_xfree(dir, alloc);
            }
            reovim_xfree(buf.cast(), alloc);
            options.completion_free_regex(m.prog);
            let count = ((*self.gap).len - before) as usize;
            if count > 0
                && !((&raw const crate::startup::globals_retired::got_int).cast::<bool>())
                    .read_volatile()
            {
                path_sort(
                    (*self.gap).data.cast::<*mut u8>().add(before as usize),
                    count,
                );
            }
            count
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_path_expand(
    gap: *mut GArray,
    path: *const u8,
    flags: i32,
    platform: u32,
) -> usize {
    unsafe {
        Expansion {
            gap,
            flags,
            platform,
        }
        .do_path_expand(path, 0, false)
    }
}
