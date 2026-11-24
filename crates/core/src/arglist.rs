//! Window-local and shared argument lists. Neovim owns all entry and filename storage.
mod all;
mod commands;
mod edit;
mod index;
#[cfg_attr(not(windows), allow(dead_code))]
mod platform;
mod query;

use crate::allocation::{AllocationHost, reovim_xfree, reovim_xmalloc};
use crate::garray::{ArrayHost, GArray, clear, grow, reovim_ga_init};
use crate::input::os::{OsHost, reovim_os_breakcheck};
use crate::options::{field, load};
use crate::value::window::{
    WindowHost, reovim_buf_set_name, reovim_buflist_add, reovim_buflist_findnr,
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub(crate) struct Entry {
    name: *mut u8,
    number: i32,
}

#[repr(C)]
pub(crate) struct ArgList {
    entries: GArray,
    refs: i32,
    id: i32,
}

#[repr(C)]
struct Host {
    allocation: *const AllocationHost,
    arrays: *const ArrayHost,
    windows: *const WindowHost,
    global: *mut ArgList,
    max_id: *mut i32,
    locked: *mut bool,
    had_last: *mut bool,
    interrupted: *const bool,
    lock_error: unsafe extern "C" fn(),
    input: *const OsHost,
    adjust_slashes: Option<unsafe extern "C" fn(*mut u8)>,
    paths: *const crate::paths::NativePathHost,
    win_index_invalid: usize,
    options: *const crate::options::OptionHost,
    pattern: *const crate::fileio::patterns::PatternHost,
    no_match: unsafe extern "C" fn(*const u8),
    full_compare: unsafe extern "C" fn(*mut u8, *mut u8, bool, bool) -> i32,
}

unsafe fn list_of(win: *mut c_void, h: &Host) -> *mut ArgList {
    unsafe { load(win, (*h.windows).win_alist) }
}

unsafe fn current_list(h: &Host) -> *mut ArgList {
    unsafe { list_of(*(*h.windows).current_win, h) }
}

unsafe fn entry(list: *mut ArgList, index: i32) -> *mut Entry {
    unsafe { (*list).entries.data.cast::<Entry>().add(index as usize) }
}

unsafe extern "C" fn reovim_arglist_check_locked(h: &Host) -> i32 {
    unsafe {
        if *h.locked {
            (h.lock_error)();
            return 0;
        }
        1
    }
}

unsafe extern "C" fn reovim_arglist_clear(list: *mut ArgList, h: &Host) {
    unsafe {
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        if !(*list).entries.data.is_null() {
            for i in 0..(*list).entries.len {
                reovim_xfree((*entry(list, i)).name.cast(), h.allocation);
            }
        }
        clear(h.arrays, &raw mut (*list).entries);
    }
}

unsafe extern "C" fn reovim_arglist_init(list: *mut ArgList, h: &Host) {
    unsafe {
        reovim_ga_init(
            h.arrays,
            &raw mut (*list).entries,
            size_of::<Entry>() as i32,
            5,
        )
    }
}

unsafe extern "C" fn reovim_arglist_unlink(list: *mut ArgList, h: &Host) {
    unsafe {
        if list != h.global {
            (*list).refs -= 1;
            if (*list).refs <= 0 {
                reovim_arglist_clear(list, h);
                reovim_xfree(list.cast(), h.allocation);
            }
        }
    }
}

unsafe extern "C" fn reovim_arglist_new(h: &Host) {
    unsafe {
        let win = *(*h.windows).current_win;
        let list = reovim_xmalloc(size_of::<ArgList>(), h.allocation).cast::<ArgList>();
        *field(win, (*h.windows).win_alist) = list;
        (*list).refs = 1;
        *h.max_id += 1;
        (*list).id = *h.max_id;
        reovim_arglist_init(list, h);
    }
}

const LISTED: i32 = 2;
const REUSE_CURRENT: i32 = 1;

unsafe fn set_locked(win: *mut c_void, locked: bool, h: &Host) {
    unsafe {
        *h.locked = locked;
        *field(win, (*h.windows).win_locked) = locked;
    }
}

unsafe extern "C" fn reovim_arglist_add(
    list: *mut ArgList,
    name: *mut u8,
    set_number: i32,
    h: &Host,
) {
    unsafe {
        let win = *(*h.windows).current_win;
        if name.is_null() || reovim_arglist_check_locked(h) == 0 {
            return;
        }
        set_locked(win, true, h);
        if let Some(adjust) = h.adjust_slashes {
            adjust(name);
        }
        (*entry(list, (*list).entries.len)).name = name;
        if set_number > 0 {
            let flags = LISTED | if set_number == 2 { REUSE_CURRENT } else { 0 };
            let number = reovim_buflist_add(name, flags, h.windows);
            (*entry(list, (*list).entries.len)).number = number;
        }
        (*list).entries.len += 1;
        set_locked(win, false, h);
    }
}

unsafe extern "C" fn reovim_arglist_set(
    list: *mut ArgList,
    count: i32,
    files: *mut *mut u8,
    use_current: i32,
    numbers: *const i32,
    number_count: i32,
    h: &Host,
) {
    unsafe {
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        reovim_arglist_clear(list, h);
        grow(h.arrays, &raw mut (*list).entries, count);
        for i in 0..count {
            if *h.interrupted {
                for j in i..count {
                    reovim_xfree((*files.add(j as usize)).cast(), h.allocation);
                }
                break;
            }
            let name = *files.add(i as usize);
            if !numbers.is_null() && i < number_count {
                *h.locked = true;
                reovim_buf_set_name(*numbers.add(i as usize), name, h.windows);
                *h.locked = false;
            }
            reovim_arglist_add(list, name, if use_current != 0 { 2 } else { 1 }, h);
            reovim_os_breakcheck(h.input);
        }
        reovim_xfree(files.cast(), h.allocation);
        if list == h.global {
            *h.had_last = false;
        }
    }
}

unsafe extern "C" fn reovim_arglist_add_list(
    count: i32,
    files: *mut *mut u8,
    after: i32,
    will_edit: bool,
    h: &Host,
) {
    unsafe {
        let windows = &*h.windows;
        let old_count = (*current_list(h)).entries.len;
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        let win = *windows.current_win;
        let list = list_of(win, h);
        grow(h.arrays, &raw mut (*list).entries, count);
        let current = current_list(h);
        let len = (*current).entries.len;
        let after = after.clamp(0, len);
        if after < len {
            ptr::copy(
                entry(current, after),
                entry(current, after + count),
                (len - after) as usize,
            );
        }
        set_locked(win, true, h);
        let flags = LISTED | if will_edit { REUSE_CURRENT } else { 0 };
        for i in 0..count {
            let name = *files.add(i as usize);
            (*entry(current_list(h), after + i)).name = name;
            // BufAdd can switch the current window while the original window stays locked.
            let number = reovim_buflist_add(name, flags, h.windows);
            (*entry(current_list(h), after + i)).number = number;
        }
        set_locked(win, false, h);
        (*list_of(win, h)).entries.len += count;
        let index = field::<i32>(win, windows.win_arg_index);
        if old_count > 0 && *index >= after {
            *index += count;
        }
    }
}

unsafe extern "C" fn reovim_arglist_name(item: *const Entry, h: &Host) -> *mut u8 {
    unsafe {
        let buf = reovim_buflist_findnr((*item).number, h.windows);
        if !buf.is_null() {
            let name = load::<*mut u8>(buf, (*h.windows).buf_fname);
            if !name.is_null() {
                return name;
            }
        }
        (*item).name
    }
}

unsafe extern "C" fn reovim_arglist_get_name(index: i32, h: &Host) -> *mut u8 {
    unsafe {
        let list = current_list(h);
        if !(0..(*list).entries.len).contains(&index) {
            return ptr::null_mut();
        }
        reovim_arglist_name(entry(list, index), h)
    }
}

#[allow(unused_imports)]
pub(crate) mod retired {
    use super::*;
    use crate::command::{
        buffer_commands::BufferCommandHost, file_edit::FileEditHost, ranges::Exarg,
    };
    use crate::value::{Value, normal_mode::NormalHost, window::control::ControlHost};
    use std::sync::OnceLock;

    const CMD_ARGS: i32 = 7;
    const CMD_ARGDO: i32 = 10;
    const CMD_ARGGLOBAL: i32 = 13;
    const CMD_ARGLOCAL: i32 = 14;
    const CMD_DROP: i32 = 130;
    const CMD_SNEXT: i32 = 414;

    unsafe impl Send for Host {}
    unsafe impl Sync for Host {}
    unsafe impl Send for all::AllCfg {}
    unsafe impl Sync for all::AllCfg {}

    use crate::autocmd::retired::reovim_autocmd_context_host;
    use crate::command::ex_cmds_retired::reovim_buffer_command_host;
    use crate::command::ex_cmds_retired::reovim_file_edit_host;
    use crate::foundations::memory_retired::reovim_allocation_host;
    use crate::input::os::retired::reovim_os_input_host;
    use crate::paths::retired::reovim_native_path_host;
    use crate::storage::buffer_retired::reovim_storage_buffer_host;
    use crate::value::window::retired::reovim_window_control_host;
    #[inline]
    unsafe extern "C" fn list_in_columns(items: *mut *mut u8, size: i32, current: i32) {
        unsafe {
            crate::version::retired::list_in_columns(items.cast_const().cast(), size, current)
        }
    }

    unsafe extern "C" {
        static reovim_array_host: ArrayHost;
        static reovim_file_pattern_host: crate::fileio::patterns::PatternHost;
        fn path_full_compare(s1: *mut u8, s2: *mut u8, checkname: bool, expandenv: bool) -> i32;
        #[cfg(windows)]
        fn slash_adjust(p: *mut u8);
    }

    unsafe extern "C" fn lock_error() {
        unsafe {
            crate::message::emsg(
                c"E1156: Cannot change the argument list recursively"
                    .as_ptr()
                    .cast(),
            );
        }
    }

    unsafe extern "C" fn no_match(pattern: *const u8) {
        unsafe {
            if pattern.is_null() {
                crate::message::emsg(c"E479: No match".as_ptr().cast());
            } else {
                crate::message::semsg_fmt(
                    c"E480: No match: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(pattern)],
                );
            }
        }
    }

    unsafe extern "C" fn command_error(which: i32) {
        const ERRORS: [&core::ffi::CStr; 6] = [
            c"E163: There is only one file to edit",
            c"E164: Cannot go before first file",
            c"E165: Cannot go beyond last file",
            c"E610: No argument to delete",
            c"E474: Invalid argument",
            c"E16: Invalid range",
        ];
        let msg = ERRORS.get(which as usize).copied().unwrap_or(ERRORS[4]);
        unsafe { crate::message::emsg(msg.as_ptr().cast()) };
    }

    unsafe extern "C" fn all_error(command_window: bool) {
        let msg = if command_window {
            c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
        } else {
            c"E1159: Cannot split a window when closing the buffer"
        };
        unsafe { crate::message::emsg(msg.as_ptr().cast()) };
    }

    static mut ARGLIST_LOCKED: bool = false;
    static STATE_HOST: OnceLock<Host> = OnceLock::new();
    static ALL_HOST: OnceLock<all::AllCfg> = OnceLock::new();

    unsafe fn state_host() -> &'static Host {
        STATE_HOST.get_or_init(|| unsafe {
            Host {
                allocation: &raw const reovim_allocation_host,
                arrays: &raw const reovim_array_host,
                windows: crate::host_tables::window(),
                global: (&raw mut crate::startup::globals_retired::global_alist).cast::<ArgList>(),
                max_id: (&raw mut crate::startup::globals_retired::max_alist_id).cast::<i32>(),
                locked: &raw mut ARGLIST_LOCKED,
                had_last: (&raw mut crate::startup::globals_retired::arg_had_last).cast::<bool>(),
                interrupted: (&raw const crate::startup::globals_retired::got_int).cast::<bool>(),
                lock_error,
                input: &raw const reovim_os_input_host,
                #[cfg(windows)]
                adjust_slashes: Some(slash_adjust),
                #[cfg(not(windows))]
                adjust_slashes: None,
                paths: &raw const reovim_native_path_host,
                win_index_invalid: (*crate::host_tables::window()).win_arg_index
                    + core::mem::size_of::<i32>(),
                options: crate::host_tables::option(),
                pattern: &raw const reovim_file_pattern_host,
                no_match,
                full_compare: path_full_compare,
            }
        })
    }

    static COMMAND_HOST: commands::CommandHost = commands::CommandHost;

    impl commands::CommandHost {
        #[inline(always)]
        pub(super) unsafe fn state(&self) -> *const Host {
            unsafe { state_host() }
        }
        #[inline(always)]
        pub(super) fn files(&self) -> *const FileEditHost {
            &raw const reovim_file_edit_host
        }
        #[inline(always)]
        pub(super) fn buffers(&self) -> *const BufferCommandHost {
            &raw const reovim_buffer_command_host
        }
        #[inline(always)]
        pub(super) fn args(&self) -> i32 {
            CMD_ARGS
        }
        #[inline(always)]
        pub(super) fn local(&self) -> i32 {
            CMD_ARGLOCAL
        }
        #[inline(always)]
        pub(super) fn global(&self) -> i32 {
            CMD_ARGGLOBAL
        }
        #[inline(always)]
        pub(super) fn argdo(&self) -> i32 {
            CMD_ARGDO
        }
        #[inline(always)]
        pub(super) fn snext(&self) -> i32 {
            CMD_SNEXT
        }
        #[inline(always)]
        pub(super) unsafe fn memline_flags(&self) -> usize {
            unsafe { (*crate::host_tables::normal_mode()).buf_ml_flags }
        }
        #[inline(always)]
        pub(super) unsafe fn error(&self, kind: i32) {
            unsafe { command_error(kind) }
        }
        #[inline(always)]
        pub(super) unsafe fn columns(&self, items: *mut *mut u8, count: i32, current: i32) {
            unsafe { list_in_columns(items, count, current) }
        }
    }

    unsafe fn command_host() -> &'static commands::CommandHost {
        &COMMAND_HOST
    }

    unsafe fn all_host() -> &'static all::AllCfg {
        ALL_HOST.get_or_init(|| unsafe {
            all::AllCfg {
                commands: command_host(),
                control: &raw const reovim_window_control_host,
                autocmd: &raw const reovim_autocmd_context_host,
                normal: crate::host_tables::normal_mode(),
                buffers: (&raw const reovim_storage_buffer_host).cast(),
                drop_command: CMD_DROP,
                command_error: all_error,
            }
        })
    }

    #[unsafe(export_name = "alist_clear")]
    pub unsafe extern "C" fn alist_clear(al: *mut ArgList) {
        unsafe { reovim_arglist_clear(al, state_host()) }
    }
    #[unsafe(export_name = "alist_init")]
    pub unsafe extern "C" fn alist_init(al: *mut ArgList) {
        unsafe { reovim_arglist_init(al, state_host()) }
    }
    #[unsafe(export_name = "alist_unlink")]
    pub unsafe extern "C" fn alist_unlink(al: *mut ArgList) {
        unsafe { reovim_arglist_unlink(al, state_host()) }
    }
    #[unsafe(export_name = "alist_new")]
    pub unsafe extern "C" fn alist_new() {
        unsafe { reovim_arglist_new(state_host()) }
    }
    #[unsafe(export_name = "alist_add")]
    pub unsafe extern "C" fn alist_add(al: *mut ArgList, fname: *mut u8, set_fnum: i32) {
        unsafe { reovim_arglist_add(al, fname, set_fnum, state_host()) }
    }
    #[unsafe(export_name = "alist_set")]
    pub unsafe extern "C" fn alist_set(
        al: *mut ArgList,
        count: i32,
        files: *mut *mut u8,
        use_curbuf: i32,
        fnum_list: *const i32,
        fnum_len: i32,
    ) {
        unsafe {
            reovim_arglist_set(
                al,
                count,
                files,
                use_curbuf,
                fnum_list,
                fnum_len,
                state_host(),
            )
        }
    }
    #[unsafe(export_name = "alist_name")]
    pub unsafe extern "C" fn alist_name(aep: *const Entry) -> *mut u8 {
        unsafe { reovim_arglist_name(aep, state_host()) }
    }
    pub unsafe extern "C" fn get_arglist_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
        unsafe { reovim_arglist_get_name(idx, state_host()) }
    }
    pub unsafe extern "C-unwind" fn get_arglist_exp(
        str_: *mut u8,
        fcountp: *mut i32,
        fnamesp: *mut *mut *mut u8,
        wig: bool,
    ) -> i32 {
        unsafe { edit::reovim_arglist_expand(str_, fcountp, fnamesp, wig, state_host()) }
    }
    #[unsafe(export_name = "set_arglist")]
    pub unsafe extern "C-unwind" fn set_arglist(str_: *mut u8) {
        unsafe { edit::reovim_arglist_replace(str_, state_host()) }
    }
    pub unsafe extern "C" fn editing_arg_idx(win: *mut c_void) -> bool {
        unsafe { index::reovim_arglist_editing_index(win, state_host()) }
    }
    #[unsafe(export_name = "check_arg_idx")]
    pub unsafe extern "C" fn check_arg_idx(win: *mut c_void) {
        unsafe { index::reovim_arglist_check_index(win, state_host()) }
    }
    #[unsafe(export_name = "ex_argdedupe")]
    pub unsafe extern "C" fn ex_argdedupe(_eap: *mut Exarg) {
        unsafe { index::reovim_arglist_dedupe(state_host()) }
    }
    #[unsafe(export_name = "do_argfile")]
    pub unsafe extern "C-unwind" fn do_argfile(eap: *mut Exarg, argn: i32) {
        unsafe { commands::reovim_arglist_argfile(eap, argn, command_host()) }
    }
    #[unsafe(export_name = "ex_previous")]
    pub unsafe extern "C-unwind" fn ex_previous(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_previous(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_rewind")]
    pub unsafe extern "C-unwind" fn ex_rewind(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_rewind(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_last")]
    pub unsafe extern "C-unwind" fn ex_last(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_last(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_argument")]
    pub unsafe extern "C-unwind" fn ex_argument(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argument(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_next")]
    pub unsafe extern "C-unwind" fn ex_next(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_next(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_args")]
    pub unsafe extern "C-unwind" fn ex_args(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_args(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_argedit")]
    pub unsafe extern "C-unwind" fn ex_argedit(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argedit(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_argadd")]
    pub unsafe extern "C-unwind" fn ex_argadd(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argadd(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_argdelete")]
    pub unsafe extern "C-unwind" fn ex_argdelete(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argdelete(eap, command_host()) }
    }
    #[unsafe(export_name = "ex_all")]
    pub unsafe extern "C-unwind" fn ex_all(eap: *mut Exarg) {
        unsafe { all::reovim_arglist_ex_all(eap, all_host()) }
    }
    pub unsafe extern "C" fn arg_all() -> *mut u8 {
        unsafe { query::reovim_arglist_all(state_host()) }
    }
    #[unsafe(export_name = "f_argc")]
    pub unsafe extern "C" fn f_argc(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
        unsafe { query::reovim_arglist_argc(argvars, rettv, state_host()) }
    }
    #[unsafe(export_name = "f_argidx")]
    pub unsafe extern "C" fn f_argidx(_argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
        unsafe { query::reovim_arglist_argidx(rettv, state_host()) }
    }
    #[unsafe(export_name = "f_arglistid")]
    pub unsafe extern "C" fn f_arglistid(
        argvars: *mut Value,
        rettv: *mut Value,
        _fptr: *mut c_void,
    ) {
        unsafe { query::reovim_arglist_id(argvars, rettv, state_host()) }
    }
    #[unsafe(export_name = "f_argv")]
    pub unsafe extern "C" fn f_argv(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
        unsafe { query::reovim_arglist_argv(argvars, rettv, state_host()) }
    }
    #[cfg(windows)]
    #[unsafe(export_name = "alist_expand")]
    pub unsafe extern "C-unwind" fn alist_expand(fnum_list: *const i32, fnum_len: i32) {
        unsafe {
            let p_su =
                crate::options::option_variable(&(*crate::host_tables::option()), 295, 0x01).cast();
            platform::reovim_arglist_expand_startup(
                fnum_list,
                fnum_len,
                p_su,
                (*crate::host_tables::option()).empty,
                state_host(),
            )
        }
    }
    #[cfg(windows)]
    #[unsafe(export_name = "alist_slash_adjust")]
    pub unsafe extern "C" fn alist_slash_adjust() {
        unsafe { platform::reovim_arglist_adjust_slashes(state_host()) }
    }
}
