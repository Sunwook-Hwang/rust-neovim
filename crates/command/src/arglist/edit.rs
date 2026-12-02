//! Parse :args input in place, expand filenames, and apply list edits.
use super::index::{delete_range, reovim_arglist_check_indices};
use super::{Host, current_list, entry};
use crate::allocation::reovim_xfree;
use crate::garray::{GArray, clear, reovim_ga_append_via_ptr, reovim_ga_init};
use crate::options::{field, load, reovim_magic_isset};
use crate::regex::{Match, reovim_vim_regcomp, reovim_vim_regexec_string};
use crate::text::reovim_text_skipwhite;
use crate::value::expression::text::reovim_rem_backslash;
use core::{mem::MaybeUninit, ptr};

unsafe extern "C" fn reovim_arglist_one(mut source: *mut u8, _h: &Host) -> *mut u8 {
    unsafe {
        let mut dest = source;
        let mut backtick = false;
        while *source != 0 {
            if reovim_rem_backslash(
                (&raw const crate::value::expression::text::retired::reovim_text_host),
                source,
            ) {
                *dest = *source;
                dest = dest.add(1);
                source = source.add(1);
            } else {
                if !backtick && matches!(*source, 9..=13 | b' ') {
                    break;
                }
                if *source == b'`' {
                    backtick = !backtick;
                }
            }
            *dest = *source;
            dest = dest.add(1);
            source = source.add(1);
        }
        let next = reovim_text_skipwhite(source);
        *dest = 0;
        next
    }
}

unsafe extern "C" fn reovim_arglist_parse(
    gap: *mut GArray,
    mut text: *mut u8,
    escaped: bool,
    h: &Host,
) {
    unsafe {
        reovim_ga_init(h.arrays, gap, size_of::<*mut u8>() as i32, 20);
        while *text != 0 {
            *reovim_ga_append_via_ptr(h.arrays, gap, size_of::<*mut u8>()).cast::<*mut u8>() = text;
            if !escaped {
                break;
            }
            text = reovim_arglist_one(text, h);
        }
    }
}

const FILE: i32 = 2;
const NOTFOUND: i32 = 4;

pub(super) unsafe fn reovim_arglist_expand(
    text: *mut u8,
    count: *mut i32,
    files: *mut *mut *mut u8,
    wildignore: bool,
    h: &Host,
) -> i32 {
    unsafe {
        let mut g = MaybeUninit::uninit();
        reovim_arglist_parse(g.as_mut_ptr(), text, true, h);
        let mut g = g.assume_init();
        let flags = FILE | NOTFOUND | 0x400;
        let paths = &*h.paths;
        let ok = if wildignore {
            paths.expand_wildcards(g.len, g.data.cast(), count, files, flags)
        } else {
            paths.gen_expand_wildcards(g.len, g.data.cast(), count, files, flags)
        };
        clear(h.arrays, &mut g);
        ok
    }
}

unsafe extern "C-unwind" fn reovim_arglist_delete_patterns(gap: *mut GArray, h: &Host) {
    unsafe {
        let w = &*h.windows;
        let options = &*h.options;
        let mut m: Match = core::mem::zeroed();
        m.ic = *w.file_ignore_case() != 0;
        let mut i = 0;
        while i < (*gap).len && !h.interrupted.read_volatile() {
            let name = *(*gap).data.cast::<*mut u8>().add(i as usize);
            let pat = (*h.pattern).translate(name, ptr::null(), ptr::null_mut(), 0);
            if pat.is_null() {
                break;
            }
            m.prog = reovim_vim_regcomp(
                pat,
                i32::from(reovim_magic_isset(options)),
                &raw const crate::regex::reovim_regex_host,
            );
            if m.prog.is_null() {
                reovim_xfree(pat.cast(), h.allocation);
                break;
            }
            let mut found = false;
            let mut j = 0;
            while j < (*current_list(h)).entries.len {
                let item = super::reovim_arglist_name(entry(current_list(h), j), h);
                if reovim_vim_regexec_string(
                    &mut m,
                    item,
                    0,
                    false,
                    &raw const crate::regex::reovim_regex_host,
                ) {
                    found = true;
                    delete_range(j, j + 1, h);
                    let index = field::<i32>(*w.current_win(), crate::value::window::WIN_ARG_INDEX);
                    if *index > j {
                        *index -= 1;
                    }
                } else {
                    j += 1;
                }
            }
            options.completion_free_regex(m.prog);
            reovim_xfree(pat.cast(), h.allocation);
            if !found {
                (h.no_match)(name);
            }
            i += 1;
        }
        clear(h.arrays, gap);
    }
}

pub(super) const SET: i32 = 1;
pub(super) const ADD: i32 = 2;
pub(super) const DELETE: i32 = 3;

pub(super) unsafe extern "C-unwind" fn reovim_arglist_edit(
    mut text: *mut u8,
    action: i32,
    after: i32,
    will_edit: bool,
    h: &Host,
) -> i32 {
    unsafe {
        if super::reovim_arglist_check_locked(h) == 0 {
            return 0;
        }
        let mut escaped = true;
        if action == ADD && *text == 0 {
            let w = &*h.windows;
            if load::<*mut u8>(*w.current_buf(), crate::value::window::BUFFER_FULL_NAME).is_null() {
                return 0;
            }
            text = load(*w.current_buf(), crate::value::window::BUF_FNAME);
            escaped = false;
        }
        let mut g = MaybeUninit::uninit();
        reovim_arglist_parse(g.as_mut_ptr(), text, escaped, h);
        let mut g = g.assume_init();
        if action == DELETE {
            reovim_arglist_delete_patterns(&mut g, h);
        } else {
            let mut count = 0;
            let mut files = ptr::null_mut();
            let ok = (*h.paths).expand_wildcards(
                g.len,
                g.data.cast(),
                &mut count,
                &mut files,
                1 | FILE | NOTFOUND | 8,
            );
            clear(h.arrays, &mut g);
            if ok == 0 || count == 0 {
                (h.no_match)(ptr::null());
                return 0;
            }
            if action == ADD {
                super::reovim_arglist_add_list(count, files, after, will_edit, h);
                reovim_xfree(files.cast(), h.allocation);
            } else {
                debug_assert_eq!(action, SET);
                super::reovim_arglist_set(
                    current_list(h),
                    count,
                    files,
                    i32::from(will_edit),
                    ptr::null(),
                    0,
                    h,
                );
            }
        }
        reovim_arglist_check_indices(h);
        1
    }
}

pub(super) unsafe fn reovim_arglist_replace(text: *mut u8, h: &Host) {
    unsafe {
        reovim_arglist_edit(text, SET, 0, true, h);
    }
}
