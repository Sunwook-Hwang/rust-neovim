//! Window-local and shared argument lists. Neovim owns all entry and filename storage.
mod all;
mod commands;
mod edit;
mod index;
#[cfg_attr(not(windows), allow(dead_code))]
mod platform;
mod query;

use crate::allocation::{reovim_xfree, reovim_xmalloc};
use crate::garray::{GArray, clear, grow, reovim_ga_init};
use crate::options::{field, load};
use crate::paths::retired::entry_path_full_compare as path_full_compare;
use crate::value::window::{reovim_buf_set_name, reovim_buflist_add, reovim_buflist_findnr};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

static ARGLIST_LOCKED: AtomicBool = AtomicBool::new(false);

#[inline]
pub(super) fn arglist_locked() -> bool {
    ARGLIST_LOCKED.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_arglist_locked(locked: bool) {
    ARGLIST_LOCKED.store(locked, Ordering::Relaxed);
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    name: *mut u8,
    number: i32,
}

#[repr(C)]
pub struct ArgList {
    entries: GArray,
    refs: i32,
    id: i32,
}

impl ArgList {
    /// Returns the initialized entries as a safe Rust slice.
    #[inline]
    pub(super) fn entries(&self) -> &[Entry] {
        if self.entries.len <= 0 || self.entries.data.is_null() {
            &[]
        } else {
            // SAFETY: `self.entries.data` owns `len` initialized `Entry` records.
            unsafe {
                core::slice::from_raw_parts(
                    self.entries.data.cast::<Entry>(),
                    self.entries.len as usize,
                )
            }
        }
    }

    /// Returns the initialized entries as a mutable safe Rust slice.
    #[inline]
    pub(super) fn entries_mut(&mut self) -> &mut [Entry] {
        if self.entries.len <= 0 || self.entries.data.is_null() {
            &mut []
        } else {
            // SAFETY: Exclusive `&mut self` grants mutable access to `len` initialized `Entry` records.
            unsafe {
                core::slice::from_raw_parts_mut(
                    self.entries.data.cast::<Entry>(),
                    self.entries.len as usize,
                )
            }
        }
    }

    /// Returns the number of entries in this argument list.
    #[inline]
    pub(super) const fn len(&self) -> i32 {
        self.entries.len
    }

    /// Returns a reference to the entry at `index`, if in bounds.
    #[inline]
    pub(super) fn get(&self, index: i32) -> Option<&Entry> {
        if index < 0 {
            return None;
        }
        self.entries().get(index as usize)
    }
}

#[repr(C)]
struct Host {
    global: *mut ArgList,
    interrupted: *const bool,
    lock_error: unsafe extern "C" fn(),
    adjust_slashes: Option<unsafe extern "C" fn(*mut u8)>,
    win_index_invalid: usize,
    no_match: unsafe extern "C" fn(*const u8),
    full_compare: unsafe extern "C" fn(*mut u8, *mut u8, bool, bool) -> i32,
}

unsafe fn list_of(win: *mut c_void, _h: &Host) -> *mut ArgList {
    // SAFETY: Caller passes a valid `win_T*` on the editor main thread.
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::ALIST)
            .cast()
    }
}

unsafe fn current_list(h: &Host) -> *mut ArgList {
    // SAFETY: Editor main thread has a valid `curwin`.
    unsafe { list_of(*crate::value::window::host::current_win(), h) }
}

unsafe fn entry(list: *mut ArgList, index: i32) -> *mut Entry {
    // SAFETY: Caller guarantees `index` is within allocated capacity of `(*list).entries`.
    unsafe { (*list).entries.data.cast::<Entry>().add(index as usize) }
}

unsafe extern "C" fn reovim_arglist_check_locked(h: &Host) -> i32 {
    if arglist_locked() {
        // SAFETY: `h.lock_error` is a valid error callback on the editor main thread.
        unsafe { (h.lock_error)() };
        return 0;
    }
    1
}

unsafe extern "C" fn reovim_arglist_new(h: &Host) {
    // SAFETY: Main-thread window and allocator are initialized.
    unsafe {
        let win = *crate::value::window::host::current_win();
        let list = reovim_xmalloc(size_of::<ArgList>()).cast::<ArgList>();
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::ALIST)
            .cast() = list;
        (*list).refs = 1;
        let next_id = reovim_base::editor_globals::max_alist_id() + 1;
        reovim_base::editor_globals::set_max_alist_id(next_id);
        (*list).id = next_id;
        retired::alist_init(list);
        let _ = h;
    }
}

const LISTED: i32 = 2;
const REUSE_CURRENT: i32 = 1;

unsafe fn set_locked(win: *mut c_void, locked: bool, _h: &Host) {
    set_arglist_locked(locked);
    // SAFETY: `win` is a valid main-thread `win_T*`.
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::LOCKED) = locked;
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
        let old_count = (*current_list(h)).entries.len;
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        let win = *crate::value::window::host::current_win();
        let list = list_of(win, h);
        grow(&raw mut (*list).entries, count);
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
            let number = reovim_buflist_add(name, flags);
            (*entry(current_list(h), after + i)).number = number;
        }
        set_locked(win, false, h);
        (*list_of(win, h)).entries.len += count;
        let index = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::ARG_INDEX);
        if old_count > 0 && *index >= after {
            *index += count;
        }
    }
}

#[allow(unused_imports)]
pub mod retired {
    use super::*;
    use crate::command::ranges::Exarg;
    use crate::value::Value;
    use std::sync::OnceLock;

    const CMD_DROP: i32 = 130;

    unsafe impl Send for Host {}
    unsafe impl Sync for Host {}
    unsafe impl Send for all::AllCfg {}
    unsafe impl Sync for all::AllCfg {}
    #[inline]
    pub(super) unsafe extern "C" fn list_in_columns(items: *mut *mut u8, size: i32, current: i32) {
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_list_in_columns(
                items.cast_const().cast(),
                size,
                current,
            )
        }
    }

    #[cfg(windows)]
    unsafe extern "C" fn slash_adjust(p: *mut u8) {
        unsafe { crate::paths::native::adjust_slashes(p) }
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

    pub(super) unsafe extern "C" fn command_error(which: i32) {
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

    static STATE_HOST: OnceLock<Host> = OnceLock::new();
    static ALL_HOST: OnceLock<all::AllCfg> = OnceLock::new();

    pub(super) unsafe fn state_host() -> &'static Host {
        STATE_HOST.get_or_init(|| Host {
            global: crate::startup::globals_retired::global_alist
                .get()
                .cast::<ArgList>(),
            interrupted: crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>(),
            lock_error,
            #[cfg(windows)]
            adjust_slashes: Some(slash_adjust),
            #[cfg(not(windows))]
            adjust_slashes: None,
            win_index_invalid: reovim_state::typed_refs::win::ARG_INDEX.offset()
                + core::mem::size_of::<i32>(),
            no_match,
            full_compare: path_full_compare,
        })
    }

    unsafe fn all_host() -> &'static all::AllCfg {
        ALL_HOST.get_or_init(|| all::AllCfg {
            drop_command: CMD_DROP,
            command_error: all_error,
        })
    }

    pub unsafe extern "C" fn alist_clear(al: *mut ArgList) {
        // SAFETY: `al` is a live `ArgList` pointer and we are on the editor thread.
        unsafe {
            let h = state_host();
            if reovim_arglist_check_locked(h) == 0 {
                return;
            }
            for item in (*al).entries() {
                reovim_xfree(item.name.cast());
            }
            clear(&raw mut (*al).entries);
        }
    }
    pub unsafe extern "C" fn alist_init(al: *mut ArgList) {
        // SAFETY: `al` is a valid writable `ArgList` pointer.
        unsafe { reovim_ga_init(&raw mut (*al).entries, size_of::<Entry>() as i32, 5) }
    }
    pub unsafe extern "C" fn alist_unlink(al: *mut ArgList) {
        // SAFETY: `al` is a live `ArgList` pointer and we are on the editor thread.
        unsafe {
            let h = state_host();
            if al != h.global {
                (*al).refs -= 1;
                if (*al).refs <= 0 {
                    alist_clear(al);
                    reovim_xfree(al.cast());
                }
            }
        }
    }
    pub unsafe extern "C" fn alist_add(al: *mut ArgList, fname: *mut u8, set_fnum: i32) {
        // SAFETY: `al` and `fname` obey the `alist_add` main-thread contract.
        unsafe {
            let h = state_host();
            let win = *crate::value::window::host::current_win();
            if fname.is_null() || reovim_arglist_check_locked(h) == 0 {
                return;
            }
            set_locked(win, true, h);
            if let Some(adjust) = h.adjust_slashes {
                adjust(fname);
            }
            (*entry(al, (*al).entries.len)).name = fname;
            if set_fnum > 0 {
                let flags = LISTED | if set_fnum == 2 { REUSE_CURRENT } else { 0 };
                let number = reovim_buflist_add(fname, flags);
                (*entry(al, (*al).entries.len)).number = number;
            }
            (*al).entries.len += 1;
            set_locked(win, false, h);
        }
    }
    pub unsafe extern "C" fn alist_set(
        al: *mut ArgList,
        count: i32,
        files: *mut *mut u8,
        use_curbuf: i32,
        fnum_list: *const i32,
        fnum_len: i32,
    ) {
        // SAFETY: `al`, `files`, and `fnum_list` obey the `alist_set` main-thread contract.
        unsafe {
            let h = state_host();
            if reovim_arglist_check_locked(h) == 0 {
                return;
            }
            alist_clear(al);
            grow(&raw mut (*al).entries, count);
            for i in 0..count {
                if *h.interrupted {
                    for j in i..count {
                        reovim_xfree((*files.add(j as usize)).cast());
                    }
                    break;
                }
                let name = *files.add(i as usize);
                if !fnum_list.is_null() && i < fnum_len {
                    set_arglist_locked(true);
                    reovim_buf_set_name(*fnum_list.add(i as usize), name);
                    set_arglist_locked(false);
                }
                alist_add(al, name, if use_curbuf != 0 { 2 } else { 1 });
                crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
            }
            reovim_xfree(files.cast());
            if al == h.global {
                reovim_base::editor_globals::set_arg_had_last(false);
            }
        }
    }
    pub unsafe extern "C" fn alist_name(aep: *const Entry) -> *mut u8 {
        // SAFETY: `aep` is a valid `Entry` pointer on the editor main thread.
        unsafe {
            let buf = reovim_buflist_findnr((*aep).number);
            if !buf.is_null() {
                let name = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                    .read(reovim_state::typed_refs::buf::FNAME);
                if !name.is_null() {
                    return name;
                }
            }
            (*aep).name
        }
    }
    pub unsafe extern "C" fn get_arglist_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
        // SAFETY: Editor main thread has a valid current window and argument list.
        unsafe {
            let list = &*current_list(state_host());
            let Some(item) = list.get(idx) else {
                return ptr::null_mut();
            };
            alist_name(item)
        }
    }
    pub unsafe extern "C-unwind" fn get_arglist_exp(
        str_: *mut u8,
        fcountp: *mut i32,
        fnamesp: *mut *mut *mut u8,
        wig: bool,
    ) -> i32 {
        // SAFETY: Caller passes valid pattern and output pointers.
        unsafe { edit::reovim_arglist_expand(str_, fcountp, fnamesp, wig, state_host()) }
    }
    pub unsafe extern "C-unwind" fn set_arglist(str_: *mut u8) {
        // SAFETY: Caller passes a valid NUL-terminated argument list string.
        unsafe { edit::reovim_arglist_replace(str_, state_host()) }
    }
    pub use index::reovim_arglist_check_index_default as check_arg_idx;
    pub use index::reovim_arglist_editing_index_default as editing_arg_idx;
    #[unsafe(export_name = "ex_argdedupe")]
    pub unsafe extern "C" fn ex_argdedupe(_eap: *mut Exarg) {
        // SAFETY: Main-thread Ex command execution.
        unsafe { index::reovim_arglist_dedupe(state_host()) }
    }
    pub use commands::reovim_arglist_argfile as do_argfile;
    #[unsafe(export_name = "ex_previous")]
    pub unsafe extern "C-unwind" fn ex_previous(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_previous(eap) }
    }
    #[unsafe(export_name = "ex_rewind")]
    pub unsafe extern "C-unwind" fn ex_rewind(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_rewind(eap) }
    }
    #[unsafe(export_name = "ex_last")]
    pub unsafe extern "C-unwind" fn ex_last(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_last(eap) }
    }
    #[unsafe(export_name = "ex_argument")]
    pub unsafe extern "C-unwind" fn ex_argument(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argument(eap) }
    }
    #[unsafe(export_name = "ex_next")]
    pub unsafe extern "C-unwind" fn ex_next(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_next(eap) }
    }
    #[unsafe(export_name = "ex_args")]
    pub unsafe extern "C-unwind" fn ex_args(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_args(eap) }
    }
    #[unsafe(export_name = "ex_argedit")]
    pub unsafe extern "C-unwind" fn ex_argedit(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argedit(eap) }
    }
    #[unsafe(export_name = "ex_argadd")]
    pub unsafe extern "C-unwind" fn ex_argadd(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argadd(eap) }
    }
    #[unsafe(export_name = "ex_argdelete")]
    pub unsafe extern "C-unwind" fn ex_argdelete(eap: *mut Exarg) {
        unsafe { commands::reovim_arglist_argdelete(eap) }
    }
    #[unsafe(export_name = "ex_all")]
    pub unsafe extern "C-unwind" fn ex_all(eap: *mut Exarg) {
        unsafe { all::reovim_arglist_ex_all(eap, all_host()) }
    }
    pub use query::reovim_arglist_all_default as arg_all;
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
    pub unsafe extern "C-unwind" fn alist_expand(fnum_list: *const i32, fnum_len: i32) {
        unsafe {
            let p_su =
                crate::options::option_variable(&(*crate::host_tables::option()), 295, 0x01).cast();
            platform::reovim_arglist_expand_startup(
                fnum_list,
                fnum_len,
                p_su,
                (*crate::host_tables::option()).empty(),
                state_host(),
            )
        }
    }
    #[cfg(windows)]
    pub unsafe extern "C" fn alist_slash_adjust() {
        unsafe { platform::reovim_arglist_adjust_slashes(state_host()) }
    }
}
