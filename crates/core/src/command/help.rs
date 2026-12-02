//! Help subjects, windows and translated tag generation.
pub(crate) mod retired;
use super::ranges::{Exarg, RangeHost};
use crate::ffi::libc_ext::fprintf;
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    decoration::ApiError,
    garray::{
        ArrayHost, GArray, reovim_ga_append_via_ptr, reovim_ga_clear, reovim_ga_clear_strings,
        reovim_ga_grow, reovim_ga_init, string_len,
    },
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct HelpHost(pub u8);
impl HelpHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const super::ex_docmd_retired::reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn array(&self) -> *const ArrayHost {
        &raw const crate::foundations::garray_retired::reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        (&raw const self::retired::reovim_help_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        (&raw const self::retired::reovim_help_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn io(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn io_size(&self) -> usize {
        1025
    }
    #[inline(always)]
    pub(crate) fn name(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::NameBuff).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn path_size(&self) -> usize {
        4096
    }
    #[inline(always)]
    pub(crate) fn language(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_hlg).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn runtime(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_rtp).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn helpfile(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_hf).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn key_typed(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::KeyTyped).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn restart(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn modifier_tab(&self) -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<u8>())
            .wrapping_byte_add(8)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn modifier_split(&self) -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<u8>())
            .wrapping_byte_add(4)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn modifier_flags(&self) -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<u8>()).cast()
    }
    #[inline(always)]
    pub(crate) fn split_below(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_sb).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::Columns).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn height(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_hh).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
}
unsafe fn help_error(kind: i32, a: *const u8, b: *const u8) {
    use crate::message::FormatArg;
    unsafe {
        match kind {
            0 => {
                crate::message::reovim_emsg_multiline(
                    a,
                    c"lua_error".as_ptr().cast(),
                    6,
                    true,
                    (&raw const crate::message::retired::reovim_message_core_host).cast(),
                );
            }
            1 => {
                crate::message::emsg(c"E349: No identifier under cursor".as_ptr().cast());
            }
            2 => {
                crate::message::semsg_fmt(
                    c"E661: No '%s' help for %s".as_ptr().cast(),
                    &[FormatArg::Str(a), FormatArg::Str(b)],
                );
            }
            3 => {
                crate::message::semsg_fmt(
                    c"E149: No help for %s".as_ptr().cast(),
                    &[FormatArg::Str(b)],
                );
            }
            4 => {
                crate::message::smsg_fmt(
                    0,
                    c"Help file \"%s\" not found".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            5 => {
                crate::message::emsg(c"E856: Filename too long".as_ptr().cast());
            }
            6 => {
                crate::message::semsg_fmt(
                    c"E151: No match: %s".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            7 => {
                crate::message::semsg_fmt(
                    c"E152: Cannot open %s for writing".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            8 => {
                crate::message::semsg_fmt(
                    c"E153: Unable to open %s for reading".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
            9 => {
                crate::message::emsg(a);
            }
            _ => {
                crate::message::semsg_fmt(
                    c"E150: Not a directory: %s".as_ptr().cast(),
                    &[FormatArg::Str(a)],
                );
            }
        }
    }
}
unsafe fn find_byte(mut p: *const u8, needle: u8) -> *mut u8 {
    unsafe {
        while *p != 0 {
            if *p == needle {
                return p.cast_mut();
            }
            p = p.add(1);
        }
        ptr::null_mut()
    }
}
unsafe fn format_duplicate(
    out: *mut u8,
    size: usize,
    tag: *const u8,
    dir: *const u8,
    file: *const u8,
) {
    unsafe {
        if size == 0 {
            return;
        }
        let dst = core::slice::from_raw_parts_mut(out, size);
        let cap = size - 1;
        let parts: [&[u8]; 6] = [
            b"E154: Duplicate tag \"",
            core::slice::from_raw_parts(tag, string_len(tag)),
            b"\" in file ",
            core::slice::from_raw_parts(dir, string_len(dir)),
            b"/",
            core::slice::from_raw_parts(file, string_len(file)),
        ];
        let mut pos = 0usize;
        for part in parts {
            let take = part.len().min(cap - pos);
            dst[pos..pos + take].copy_from_slice(&part[..take]);
            pos += take;
        }
        dst[pos] = 0;
    }
}
unsafe fn is_help_buffer(b: *mut c_void) -> bool {
    unsafe {
        crate::storage::buffer::reovim_buffer_type(b, 0, crate::host_tables::storage_buffer())
    }
}
unsafe fn allocation(h: &HelpHost) -> *const AllocationHost {
    unsafe { (*(*(*h.range()).lookup()).arguments()).allocation() }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize, h: &HelpHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets().add(i)).cast::<T>() }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &HelpHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets().add(i)).cast() }
}
unsafe fn id(h: &HelpHost, i: usize) -> i32 {
    unsafe { *h.ids().add(i) }
}
unsafe fn window(h: &HelpHost) -> *mut c_void {
    unsafe { *(*h.range()).window() }
}
unsafe fn buffer(h: &HelpHost) -> *mut c_void {
    unsafe { *(*h.range()).buffer() }
}
fn alpha(c: u8) -> bool {
    c.is_ascii_alphabetic()
}
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
/// # Safety
/// Subject is writable and terminated; language result remains borrowed inside it.
pub unsafe extern "C" fn reovim_help_language(arg: *mut u8) -> *mut u8 {
    unsafe {
        let len = string_len(arg);
        if len >= 3
            && *arg.add(len - 3) == b'@'
            && alpha(*arg.add(len - 2))
            && alpha(*arg.add(len - 1))
        {
            *arg.add(len - 3) = 0;
            arg.add(len - 2)
        } else {
            ptr::null_mut()
        }
    }
}
/// # Safety
/// offset identifies a position inside the already matched terminated subject.
pub unsafe extern "C" fn reovim_help_heuristic(
    subject: *const u8,
    mut offset: i32,
    wrong: bool,
) -> i32 {
    unsafe {
        if *subject == 0 {
            return offset + if wrong { 5000 } else { 0 };
        }
        if *subject.add(1) == 0 {
            return 100 * i32::from((*subject).is_ascii_alphanumeric())
                + 1
                + offset
                + if wrong { 5000 } else { 0 };
        }
        let len = string_len(subject);
        let mut letters = 0;
        for i in 0..len {
            letters += i32::from((*subject.add(i)).is_ascii_alphanumeric());
        }
        if offset > 0
            && (*subject.add(offset as usize)).is_ascii_alphanumeric()
            && (*subject.add(offset as usize - 1)).is_ascii_alphanumeric()
        {
            offset += 10000;
        } else if offset > 2 {
            offset *= 200;
        }
        if wrong {
            offset += 5000;
        }
        if *subject == b'+' && *subject.add(1) != 0 {
            offset += 100;
        }
        100 * letters + len as i32 + offset
    }
}
/// # Safety
/// Each sort item points to a tag followed by a second terminated heuristic string.
pub unsafe extern "C" fn reovim_help_compare(a: *const c_void, b: *const c_void) -> i32 {
    unsafe {
        use crate::ffi::libc_ext::strcmp;
        let a = *a.cast::<*const u8>();
        let b = *b.cast::<*const u8>();
        let result = strcmp(a.add(string_len(a) + 1), b.add(string_len(b) + 1));
        if result != 0 { result } else { strcmp(a, b) }
    }
}
/// # Safety
/// Returned match array follows Native ownership; Lua errors retain original cleanup order.
pub unsafe extern "C-unwind" fn reovim_help_find_tags(
    arg: *const u8,
    count: *mut i32,
    matches: *mut *mut *mut u8,
    keep: bool,
    host: *const HelpHost,
) -> i32 {
    unsafe {
        let h = &*host;
        // SAFETY: `arg` is the NUL-terminated `:help` argument the C caller passes.
        let word = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let mut pattern = Vec::new();
        crate::upcalls_l6_api::reovim_upcall_l6a_help_escape_subject(
            word.as_ptr(),
            word.len(),
            &raw mut pattern,
        );
        pattern.push(0);
        crate::text::reovim_text_strlcpy(h.io(), pattern.as_ptr(), h.io_size());
        *matches = ptr::null_mut();
        *count = 0;
        let flags = id(h, 0) | if keep { id(h, 1) } else { 0 };
        if retired::find_tags(h.io(), count, matches, flags, i32::MAX, ptr::null_mut()) == 1
            && *count > 0
        {
            fn cmp_help_tag(a: &*mut u8, b: &*mut u8) -> core::cmp::Ordering {
                // SAFETY: `a` and `b` point to valid NUL-terminated tag entries in `*matches`.
                unsafe {
                    reovim_help_compare((a as *const *mut u8).cast(), (b as *const *mut u8).cast())
                        .cmp(&0)
                }
            }
            let slice = core::slice::from_raw_parts_mut(*matches, *count as usize);
            let cmp: fn(&*mut u8, &*mut u8) -> core::cmp::Ordering = cmp_help_tag;
            slice.sort_unstable_by(cmp);
            while *count > id(h, 2) {
                *count -= 1;
                reovim_xfree((*(*matches).add(*count as usize)).cast(), allocation(h));
            }
        }
        1
    }
}
/// # Safety
/// Match entries and helplang are terminated; Native sequential trimming order is retained.
pub unsafe extern "C" fn reovim_help_cleanup(
    count: i32,
    files: *mut *mut u8,
    host: *const HelpHost,
) {
    unsafe {
        let h = &*host;
        let lang = *h.language();
        let default = if *lang != 0 && (*lang != b'e' || *lang.add(1) != b'n') {
            Some([b'@', *lang, *lang.add(1)])
        } else {
            None
        };
        for i in 0..count {
            let p = *files.add(i as usize);
            let len = string_len(p) as i32 - 3;
            if len <= 0 {
                continue;
            }
            let end = p.add(len as usize);
            if *end == b'@' && *end.add(1) == b'e' && *end.add(2) == b'n' && *end.add(3) == 0 {
                let mut found = false;
                for j in 0..count {
                    if j == i {
                        continue;
                    }
                    let other = *files.add(j as usize);
                    if string_len(other) == len as usize + 3
                        && (0..=len as usize).all(|k| *p.add(k) == *other.add(k))
                    {
                        found = true;
                        break;
                    }
                }
                if !found {
                    *end = 0;
                }
            }
        }
        if let Some(lang) = default {
            for i in 0..count {
                let p = *files.add(i as usize);
                let len = string_len(p) as i32 - 3;
                if len > 0
                    && (0..3).all(|k| *p.add(len as usize + k) == lang[k])
                    && *p.add(len as usize + 3) == 0
                {
                    *p.add(len as usize) = 0;
                }
            }
        }
    }
}
/// # Safety
/// Current option/buffer globals are refreshed after each option callback.
pub unsafe extern "C-unwind" fn reovim_help_prepare_buffer(host: *const HelpHost) {
    unsafe {
        let h = &*host;
        *slot::<bool>(buffer(h), 8, h) = true;
        retired::reovim_help_native_set_option(id(h, 3), c"help".as_ptr().cast(), id(h, 6), 0);
        let keyword = c"!-~,^*,^|,^\",192-255".as_ptr().cast();
        if retired::strcmp(field(buffer(h), 9, h), keyword) != 0 {
            retired::reovim_help_native_set_option(id(h, 4), keyword, id(h, 6), 0);
            crate::options::reovim_check_buf_options(buffer(h), crate::host_tables::option());
            crate::value::expression::text::reovim_buf_init_chartab(
                &raw const crate::value::expression::text::retired::reovim_text_host,
                buffer(h),
                false,
            );
        }
        retired::reovim_help_native_set_option(id(h, 5), c"manual".as_ptr().cast(), id(h, 6), 0);
        *slot::<i64>(buffer(h), 10, h) = 8;
        *slot::<i32>(window(h), 11, h) = 0;
        *slot::<i32>(buffer(h), 12, h) = 0;
        *slot::<i32>(buffer(h), 13, h) = 0;
        for index in 14..=22 {
            *slot::<i32>(window(h), index, h) = 0;
        }
        crate::value::window::frame::direct::set_buflisted(0);
    }
}
/// Show a native port's error the way a Lua error from `vim._core.help` is shown.
fn native_error(message: &str) {
    let message = std::ffi::CString::new(message.replace('\0', " ")).unwrap_or_default();
    // SAFETY: `message` is a NUL-terminated string that outlives the call.
    unsafe { help_error(0, message.as_ptr().cast(), ptr::null()) };
}
/// # Safety
/// API objects and errors returned by the Lua service are freed in original order.
pub unsafe extern "C-unwind" fn reovim_help_local_additions(_host: *const HelpHost) {
    if crate::runtime::steel_loader::is_steel_startup_mode() {
        let mut err: Option<String> = None;
        // SAFETY: `err` is a valid stack-owned slot populated on error.
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_help_local_additions(&raw mut err) };
        if let Some(message) = err {
            native_error(&message);
        }
        return;
    }
    unsafe {
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let result = retired::help_lua(2, &mut error);
        if error.kind != -1 {
            help_error(0, error.message, ptr::null());
        }
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(result);
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_clear_error(&mut error);
    }
}
/// # Safety
/// Help windows belong to the current tab and follow Native close reentry contracts.
pub unsafe extern "C-unwind" fn reovim_ex_helpclose(e: *mut Exarg, host: *const HelpHost) {
    unsafe {
        let h = &*host;
        let mut w = *(*h.range()).first_window();
        while !w.is_null() {
            if is_help_buffer(field(w, 0, h)) {
                crate::value::window::frame::direct::win_close(w, false, (*e).forceit != 0);
                return;
            }
            w = super::ranges::read(w, 5, &*h.range());
        }
    }
}
/// # Safety
/// Borrowed arguments and tag allocations retain Native ownership across window callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_help(e: *mut Exarg, host: *const HelpHost) {
    unsafe {
        let h = &*host;
        let old_key = *h.key_typed();
        let mut arg = if e.is_null() {
            c"".as_ptr().cast_mut().cast()
        } else {
            let mut p = (*e).arg;
            while *p != 0 {
                if *p == b'\n' || *p == b'\r' || (*p == b'|' && *p.add(1) != 0 && *p.add(1) != b'|')
                {
                    *p = 0;
                    (*e).nextcmd = p.add(1);
                    break;
                }
                p = p.add(1);
            }
            if (*e).skip != 0 {
                return;
            }
            (*e).arg
        };
        let len = string_len(arg);
        if len > 0 {
            let mut p = arg.add(len - 1);
            while p > arg && white(*p) && *p.sub(1) != b'\\' {
                *p = 0;
                p = p.sub(1);
            }
        }
        let lang = reovim_help_language(arg);
        let bang = !e.is_null() && (*e).forceit != 0 && *arg == 0;
        if *arg == 0 && !bang {
            arg = c"help.txt".as_ptr().cast_mut().cast();
        }
        let mut owned = ptr::null_mut();
        if bang && crate::runtime::steel_loader::is_steel_startup_mode() {
            // Like the Lua call, a failed lookup reports only "no subject".
            let mut resolved: Option<Vec<u8>> = None;
            crate::upcalls_l6_api::reovim_upcall_l6a_help_resolve_tag(&raw mut resolved);
            if let Some(tag) = resolved
                && !tag.is_empty()
            {
                let tag = std::ffi::CString::new(tag).unwrap_or_default();
                owned = reovim_xstrdup(tag.as_ptr().cast(), allocation(h));
                arg = owned;
            }
            if owned.is_null() {
                help_error(1, ptr::null(), ptr::null());
                return;
            }
        } else if bang {
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            let result = retired::help_lua(0, &mut error);
            if error.kind == -1 && result.kind == 4 && result.data.string.size > 0 {
                owned = reovim_xstrdup(result.data.string.data, allocation(h));
                arg = owned;
            }
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(result);
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_clear_error(&mut error);
            if owned.is_null() {
                help_error(1, ptr::null(), ptr::null());
                return;
            }
        }
        let mut count = 0;
        let mut matches = ptr::null_mut();
        let mut n = reovim_help_find_tags(
            arg,
            &mut count,
            &mut matches,
            !e.is_null() && (*e).forceit != 0,
            host,
        );
        let mut i = 0;
        if n != 0 && !lang.is_null() {
            while i < count {
                let p = *matches.add(i as usize);
                let len = string_len(p);
                if len > 3
                    && *p.add(len - 3) == b'@'
                    && retired::strcasecmp(p.add(len - 2), lang) == 0
                {
                    break;
                }
                i += 1;
            }
        }
        if i >= count || n == 0 {
            help_error(if lang.is_null() { 3 } else { 2 }, lang, arg);
            if n != 0 {
                retired::FreeWild(count, matches);
            }
            reovim_xfree(owned.cast(), allocation(h));
            return;
        }
        let tag = reovim_xstrdup(*matches.add(i as usize), allocation(h));
        retired::FreeWild(count, matches);
        let mut empty = 0;
        let mut alt = 0;
        let mut proceed = true;
        if !is_help_buffer(field(window(h), 0, h)) || *h.modifier_tab() != 0 {
            let mut target = ptr::null_mut();
            if *h.modifier_tab() == 0 {
                let mut w = *(*h.range()).first_window();
                while !w.is_null() {
                    if is_help_buffer(field(w, 0, h))
                        && !field::<bool>(w, 1, h)
                        && field::<bool>(w, 2, h)
                    {
                        target = w;
                        break;
                    }
                    w = super::ranges::read(w, 5, &*h.range());
                }
            }
            if !target.is_null() && field::<i32>(field(target, 0, h), 3, h) > 0 {
                crate::command::ex_docmd_retired::win_enter(target, true);
            } else {
                let helpfile_exists = !(*h.helpfile()).is_null() && {
                    let bytes = core::ffi::CStr::from_ptr((*h.helpfile()).cast()).to_bytes();
                    #[cfg(unix)]
                    let exists = {
                        use std::os::unix::ffi::OsStrExt as _;
                        std::fs::metadata(std::ffi::OsStr::from_bytes(bytes))
                            .is_ok_and(|m| m.is_file())
                    };
                    #[cfg(not(unix))]
                    let exists = core::str::from_utf8(bytes)
                        .ok()
                        .and_then(|s| std::fs::metadata(s).ok())
                        .is_some_and(|m| m.is_file());
                    exists
                };
                if !helpfile_exists {
                    help_error(4, *h.helpfile(), ptr::null());
                    proceed = false;
                } else {
                    n = id(h, 7);
                    if *h.modifier_split() == 0
                        && field::<i32>(window(h), 4, h) != *h.columns()
                        && field::<i32>(window(h), 4, h) < 80
                    {
                        n |= if *h.split_below() != 0 {
                            id(h, 8)
                        } else {
                            id(h, 9)
                        };
                    }
                    if retired::win_split(0, n) == 0 {
                        proceed = false;
                    } else {
                        if i64::from(field::<i32>(window(h), 5, h)) < *h.height() {
                            crate::value::window::control::reovim_win_setheight(
                                *h.height() as i32,
                                crate::host_tables::window_control(),
                            );
                        }
                        alt = super::ranges::read(buffer(h), 3, &*h.range());
                        crate::command::file_edit::reovim_do_ecmd(
                            0,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            id(h, 10),
                            id(h, 11),
                            ptr::null_mut(),
                        );
                        if *h.modifier_flags() & id(h, 12) == 0 {
                            *slot::<i32>(window(h), 6, h) = alt;
                        }
                        empty = super::ranges::read(buffer(h), 3, &*h.range());
                    }
                }
            }
        }
        if proceed {
            *h.restart() = 0;
            *h.key_typed() = old_key;
            retired::do_tag(tag, id(h, 13), 1, 0, true);
            if empty != 0 && super::ranges::read::<i32>(buffer(h), 3, &*h.range()) != empty {
                let b = crate::value::window::frame::direct::buflist_findnr(empty);
                if !b.is_null() && field::<i32>(b, 3, h) == 0 {
                    crate::value::window::reovim_wipe_buffer(b, true, crate::host_tables::window());
                }
            }
            if alt != 0
                && field::<i32>(window(h), 6, h) == empty
                && *h.modifier_flags() & id(h, 12) == 0
            {
                *slot::<i32>(window(h), 6, h) = alt;
            }
        }
        reovim_xfree(tag.cast(), allocation(h));
        reovim_xfree(owned.cast(), allocation(h));
    }
}
unsafe fn append_tag(h: &HelpHost, ga: *mut GArray, string: *mut u8) {
    unsafe {
        let item =
            reovim_ga_append_via_ptr(h.array(), ga, mem::size_of::<*mut u8>()).cast::<*mut u8>();
        *item = string;
    }
}
unsafe fn concatenate(out: *mut u8, parts: &[*const u8]) {
    unsafe {
        let mut at = 0;
        for &p in parts {
            let len = string_len(p);
            ptr::copy_nonoverlapping(p, out.add(at), len);
            at += len;
        }
        *out.add(at) = 0;
    }
}
/// # Safety
/// Directory paths, wildcard arrays and streams follow Native tag generation ownership.
pub unsafe extern "C-unwind" fn reovim_helptags_one(
    dir: *mut u8,
    extension: *const u8,
    tagfile: *const u8,
    add: bool,
    ignore: bool,
    host: *const HelpHost,
) {
    unsafe {
        let h = &*host;
        let dirlen = crate::text::reovim_text_strlcpy(h.name(), dir, h.path_size());
        if dirlen >= h.path_size()
            || crate::text::reovim_text_strlcat(h.name(), c"/**/*".as_ptr().cast(), h.path_size())
                >= h.path_size()
            || crate::text::reovim_text_strlcat(h.name(), extension, h.path_size()) >= h.path_size()
        {
            help_error(5, ptr::null(), ptr::null());
            return;
        }
        let mut patterns = [h.name()];
        let mut count = 0;
        let mut files = ptr::null_mut();
        let result = retired::gen_expand_wildcards(
            1,
            patterns.as_mut_ptr(),
            &mut count,
            &mut files,
            id(h, 14),
        );
        if result == 0 || count == 0 {
            if !*h.interrupted() {
                help_error(6, h.name(), ptr::null());
            }
            if result != 0 {
                retired::FreeWild(count, files);
            }
            return;
        }
        ptr::copy_nonoverlapping(dir, h.name(), dirlen + 1);
        if !retired::add_pathsep(h.name())
            || crate::text::reovim_text_strlcat(h.name(), tagfile, h.path_size()) >= h.path_size()
        {
            help_error(5, ptr::null(), ptr::null());
            return;
        }
        let tags = retired::os_fopen(h.name(), c"w".as_ptr().cast());
        if tags.is_null() {
            if !ignore {
                help_error(7, h.name(), ptr::null());
            }
            retired::FreeWild(count, files);
            return;
        }
        let mut ga: GArray = mem::zeroed();
        reovim_ga_init(h.array(), &mut ga, mem::size_of::<*mut u8>() as i32, 100);
        if add
            || retired::path_full_compare(c"$VIMRUNTIME/doc".as_ptr().cast(), dir, false, true)
                == id(h, 15)
        {
            let s = reovim_xmalloc(18 + string_len(tagfile), allocation(h)).cast::<u8>();
            concatenate(
                s,
                &[
                    c"help-tags\t".as_ptr().cast(),
                    tagfile,
                    c"\t1\n".as_ptr().cast(),
                ],
            );
            append_tag(h, &mut ga, s);
        }
        for index in 0..count {
            if *h.interrupted() {
                break;
            }
            let file = *files.add(index as usize);
            let input = retired::os_fopen(file, c"r".as_ptr().cast());
            if input.is_null() {
                help_error(8, file, ptr::null());
                continue;
            }
            let filename = file.add(dirlen + 1);
            let mut example = false;
            while !retired::vim_fgets(h.io(), h.io_size() as i32, input) && !*h.interrupted() {
                if example {
                    if matches!(*h.io(), b' ' | b'\t' | b'\n' | b'\r') {
                        continue;
                    }
                    example = false;
                }
                let mut start = find_byte(h.io(), b'*');
                while !start.is_null() {
                    let mut end = start.add(1);
                    while *end != 0 && *end != b'*' {
                        end = end.add(1);
                    }
                    if *end == 0 {
                        end = ptr::null_mut();
                    }
                    if !end.is_null() && end > start.add(1) {
                        let mut p = start.add(1);
                        while p < end {
                            if matches!(*p, b' ' | b'\t' | b'|') {
                                break;
                            }
                            p = p.add(1);
                        }
                        if p == end
                            && (start == h.io() || white(*start.sub(1)))
                            && matches!(*p.add(1), b' ' | b'\t' | b'\n' | b'\r' | 0)
                        {
                            *end = 0;
                            start = start.add(1);
                            let bytes = end.offset_from(start) as usize + string_len(filename) + 2;
                            let s = reovim_xmalloc(bytes, allocation(h)).cast::<u8>();
                            append_tag(h, &mut ga, s);
                            concatenate(s, &[start, c"\t".as_ptr().cast(), filename]);
                            end = find_byte(end.add(1), b'*');
                        }
                    }
                    start = end;
                }
                let mut off = string_len(h.io());
                if off >= 2 && *h.io().add(off - 1) == b'\n' {
                    off -= 2;
                    while off > 0
                        && ((*h.io().add(off)).is_ascii_lowercase()
                            || (*h.io().add(off)).is_ascii_digit())
                    {
                        off -= 1;
                    }
                    if *h.io().add(off) == b'>' && (off == 0 || *h.io().add(off - 1) == b' ') {
                        example = true;
                    }
                }
                retired::line_breakcheck();
            }
            retired::fclose(input);
        }
        retired::FreeWild(count, files);
        if !*h.interrupted() && !ga.data.is_null() {
            crate::text::reovim_sort_strings(ga.data.cast(), ga.len);
            for i in 1..ga.len {
                let mut a = *ga.data.cast::<*mut u8>().add(i as usize - 1);
                let mut b = *ga.data.cast::<*mut u8>().add(i as usize);
                while *a == *b {
                    if *b == b'\t' {
                        *b = 0;
                        format_duplicate(
                            h.name(),
                            h.path_size(),
                            *ga.data.cast::<*mut u8>().add(i as usize),
                            dir,
                            b.add(1),
                        );
                        help_error(9, h.name(), ptr::null());
                        *b = b'\t';
                        break;
                    }
                    a = a.add(1);
                    b = b.add(1);
                }
            }
            for i in 0..ga.len {
                let s = *ga.data.cast::<*mut u8>().add(i as usize);
                let help = b"help-tags\t";
                let special = (0..help.len()).all(|k| *s.add(k) == help[k]);
                if special {
                    fprintf(tags, c"%s".as_ptr().cast(), s);
                } else {
                    fprintf(tags, c"%s\t/*".as_ptr().cast(), s);
                    let mut p = s;
                    while *p != b'\t' {
                        if *p == b'\\' || *p == b'/' {
                            fprintf(tags, c"%c".as_ptr().cast(), i32::from(b'\\'));
                        }
                        fprintf(tags, c"%c".as_ptr().cast(), i32::from(*p as i8));
                        p = p.add(1);
                    }
                    fprintf(tags, c"*\n".as_ptr().cast());
                }
            }
        }
        reovim_ga_clear_strings(h.array(), &mut ga);
        retired::fclose(tags);
    }
}
/// # Safety
/// Wildcard expansion and language array allocations remain owned until all tags are generated.
pub unsafe extern "C-unwind" fn reovim_helptags_directory(
    dir: *mut u8,
    add: bool,
    ignore: bool,
    host: *const HelpHost,
) {
    unsafe {
        let h = &*host;
        crate::text::reovim_text_strlcpy(h.name(), dir, h.path_size());
        if !retired::add_pathsep(h.name())
            || crate::text::reovim_text_strlcat(h.name(), c"**".as_ptr().cast(), h.path_size())
                >= h.path_size()
        {
            help_error(5, ptr::null(), ptr::null());
            return;
        }
        let mut patterns = [h.name()];
        let mut count = 0;
        let mut files = ptr::null_mut();
        if retired::gen_expand_wildcards(
            1,
            patterns.as_mut_ptr(),
            &mut count,
            &mut files,
            id(h, 14),
        ) == 0
            || count == 0
        {
            help_error(6, h.name(), ptr::null());
            return;
        }
        let mut ga: GArray = mem::zeroed();
        reovim_ga_init(h.array(), &mut ga, 1, 10);
        for i in 0..count {
            let p = *files.add(i as usize);
            let len = string_len(p);
            if len <= 4 {
                continue;
            }
            let lang = if retired::strcasecmp(p.add(len - 4), c".txt".as_ptr().cast()) == 0 {
                *b"en"
            } else if *p.add(len - 4) == b'.'
                && alpha(*p.add(len - 3))
                && alpha(*p.add(len - 2))
                && (*p.add(len - 1)).eq_ignore_ascii_case(&b'x')
            {
                [
                    (*p.add(len - 3)).to_ascii_lowercase(),
                    (*p.add(len - 2)).to_ascii_lowercase(),
                ]
            } else {
                continue;
            };
            let mut found = false;
            for j in (0..ga.len).step_by(2) {
                if *ga.data.add(j as usize) == lang[0] && *ga.data.add(j as usize + 1) == lang[1] {
                    found = true;
                    break;
                }
            }
            if !found {
                reovim_ga_grow(h.array(), &mut ga, 2);
                *ga.data.add(ga.len as usize) = lang[0];
                ga.len += 1;
                *ga.data.add(ga.len as usize) = lang[1];
                ga.len += 1;
            }
        }
        for j in (0..ga.len).step_by(2) {
            let mut name = *b"tags-xx\0";
            name[5] = *ga.data.add(j as usize);
            name[6] = *ga.data.add(j as usize + 1);
            let mut extension = *b".xxx\0";
            if name[5] == b'e' && name[6] == b'n' {
                name[4] = 0;
                extension = *b".txt\0";
            } else {
                extension[1] = name[5];
                extension[2] = name[6];
            }
            reovim_helptags_one(dir, extension.as_ptr(), name.as_ptr(), add, ignore, host);
        }
        reovim_ga_clear(h.array(), &mut ga);
        retired::FreeWild(count, files);
    }
}
/// # Safety
/// Cookie points to the add-help-tags boolean; the Native host remains static and live.
pub unsafe extern "C-unwind" fn reovim_helptags_callback(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
    host: *const HelpHost,
) -> bool {
    unsafe {
        for i in 0..count {
            reovim_helptags_directory(*files.add(i as usize), *cookie.cast::<bool>(), true, host);
            if !all {
                return true;
            }
        }
        count > 0
    }
}
/// # Safety
/// Exarg argument storage is mutable and expansion results are Native allocated strings.
pub unsafe extern "C-unwind" fn reovim_ex_helptags(e: *mut Exarg, host: *const HelpHost) {
    unsafe {
        let h = &*host;
        let mut add = false;
        let arg = (*e).arg;
        if *arg == b'+' && *arg.add(1) == b'+' && *arg.add(2) == b't' && white(*arg.add(3)) {
            add = true;
            (*e).arg = crate::text::reovim_text_skipwhite(arg.add(3));
        }
        if retired::strcmp((*e).arg, c"ALL".as_ptr().cast()) == 0 {
            // Runtime callback uses the static Native host adapter only to add its host argument.
            unsafe extern "C-unwind" fn callback(
                n: i32,
                files: *mut *mut u8,
                all: bool,
                cookie: *mut c_void,
            ) -> bool {
                unsafe {
                    let pair = cookie.cast::<(*const HelpHost, bool)>();
                    reovim_helptags_callback(
                        n,
                        files,
                        all,
                        &raw mut (*pair).1 as *mut c_void,
                        (*pair).0,
                    )
                }
            }
            let mut pair = (host, add);
            retired::do_in_path(
                *h.runtime(),
                c"".as_ptr().cast(),
                c"doc".as_ptr().cast(),
                id(h, 16),
                callback,
                (&raw mut pair).cast(),
            );
        } else {
            let dir = retired::help_expand_directory((*e).arg, id(h, 17), id(h, 18), id(h, 19));
            if dir.is_null() || !crate::filesystem::os_isdir(dir) {
                help_error(10, (*e).arg, ptr::null());
            } else {
                reovim_helptags_directory(dir, add, false, host);
            }
            reovim_xfree(dir.cast(), allocation(h));
        }
    }
}
