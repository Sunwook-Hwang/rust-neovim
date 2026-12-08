//! Window-local and shared argument lists. Neovim owns all entry and filename storage.
mod all;
mod commands;
mod edit;
mod index;
#[cfg_attr(not(windows), allow(dead_code))]
mod platform;
mod query;

use crate::allocation::reovim_xfree;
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

impl Entry {
    /// Creates an argument-list entry with raw filename pointer `name` and buffer `number`.
    #[inline]
    pub(super) const fn new(name: *mut u8, number: i32) -> Self {
        Self { name, number }
    }

    /// Returns the raw NUL-terminated filename pointer stored on this entry.
    #[inline]
    pub(super) const fn name_ptr(self) -> *mut u8 {
        self.name
    }

    /// Returns the buffer number associated with this entry.
    #[inline]
    pub(super) const fn buf_number(&self) -> i32 {
        self.number
    }

    /// Updates the entry's raw filename pointer.
    #[inline]
    pub(super) fn set_name(&mut self, name: *mut u8) {
        self.name = name;
    }

    /// Updates the entry's associated buffer number.
    #[inline]
    pub(super) fn set_number(&mut self, number: i32) {
        self.number = number;
    }
}

#[repr(C)]
pub struct ArgList {
    entries: GArray,
    refs: i32,
    id: i32,
}

/// Returns a mutable slice over the first `limit` `Entry` slots of `ga`, bounded by `ga.maxlen`.
#[inline]
fn entries_slice_mut(ga: &mut GArray, limit: i32) -> &mut [Entry] {
    let count = limit.min(ga.maxlen);
    if count <= 0 || ga.data.is_null() {
        &mut []
    } else {
        // SAFETY: `ga.data` owns `ga.maxlen` zero-initialized/valid `Entry` slots and `count <= ga.maxlen`.
        unsafe { core::slice::from_raw_parts_mut(ga.data.cast::<Entry>(), count as usize) }
    }
}

/// Borrowed read-only Safe Rust view over initialized entries of an [`ArgList`].
#[derive(Clone, Copy)]
pub(super) struct ArgEntries<'a>(&'a [Entry]);

impl<'a> ArgEntries<'a> {
    #[inline]
    pub(super) fn len(self) -> usize {
        self.0.len()
    }

    #[inline]
    pub(super) fn count(self) -> i32 {
        self.0.len() as i32
    }

    #[inline]
    pub(super) fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    #[inline]
    pub(super) fn get(self, index: i32) -> Option<&'a Entry> {
        if index < 0 {
            return None;
        }
        self.0.get(index as usize)
    }

    #[inline]
    pub(super) fn as_slice(self) -> &'a [Entry] {
        self.0
    }

    #[inline]
    pub(super) fn iter(self) -> core::slice::Iter<'a, Entry> {
        self.0.iter()
    }
}

impl<'a> IntoIterator for ArgEntries<'a> {
    type Item = &'a Entry;
    type IntoIter = core::slice::Iter<'a, Entry>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Borrowed mutable Safe Rust view over an [`ArgList`]'s backing `GArray` storage.
pub(super) struct ArgEntriesMut<'a>(&'a mut ArgList);

impl<'a> ArgEntriesMut<'a> {
    #[inline]
    pub(super) fn count(&self) -> i32 {
        self.0.entries.len
    }

    #[inline]
    pub(super) fn as_slice(&self) -> &[Entry] {
        self.0.entries()
    }

    #[inline]
    pub(super) fn as_mut_slice(&mut self) -> &mut [Entry] {
        self.0.entries_mut()
    }

    #[inline]
    fn allocated_mut(&mut self) -> &mut [Entry] {
        let maxlen = self.0.entries.maxlen;
        entries_slice_mut(&mut self.0.entries, maxlen)
    }

    /// Shifts initialized entries `[from..len)` right by `count` slots within allocated capacity.
    pub(super) fn shift_tail_right(&mut self, from: i32, count: i32) {
        let len = self.0.entries.len;
        if from < 0 || count <= 0 || from >= len {
            return;
        }
        let from_u = from as usize;
        let len_u = len as usize;
        let dst_u = from_u + count as usize;
        let needed = len_u + count as usize;
        let alloc = self.allocated_mut();
        if needed <= alloc.len() {
            alloc.copy_within(from_u..len_u, dst_u);
        }
    }

    /// Sets the raw filename pointer on allocated slot `index` (within `0..maxlen`).
    #[inline]
    pub(super) fn set_slot_name(&mut self, index: i32, name: *mut u8) {
        if index >= 0
            && let Some(slot) = self.allocated_mut().get_mut(index as usize)
        {
            slot.set_name(name);
        }
    }

    /// Sets the buffer number on allocated slot `index` (within `0..maxlen`).
    #[inline]
    pub(super) fn set_slot_number(&mut self, index: i32, number: i32) {
        if index >= 0
            && let Some(slot) = self.allocated_mut().get_mut(index as usize)
        {
            slot.set_number(number);
        }
    }

    /// Appends `entry` into spare capacity if `len < maxlen`, advancing `len` by 1.
    pub(super) fn push_slot(&mut self, entry: Entry) -> bool {
        let len = self.0.entries.len;
        if len < 0 {
            return false;
        }
        let Some(slot) = self.allocated_mut().get_mut(len as usize) else {
            return false;
        };
        *slot = entry;
        self.0.entries.len = len + 1;
        true
    }

    /// Advances the active entry count by `delta` (clamped to `0..=maxlen`).
    #[inline]
    pub(super) fn advance_len(&mut self, delta: i32) {
        let next = self.0.entries.len.saturating_add(delta);
        self.0.entries.len = next.clamp(0, self.0.entries.maxlen);
    }
}

impl ArgList {
    /// Constructs a new empty `ArgList` with `refs = 1`, `id`, and default growsize `5`.
    #[inline]
    pub(super) const fn new_empty(id: i32) -> Self {
        Self {
            entries: GArray {
                len: 0,
                maxlen: 0,
                itemsize: size_of::<Entry>() as i32,
                growsize: 5,
                data: ptr::null_mut(),
            },
            refs: 1,
            id,
        }
    }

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
        let len = self.entries.len;
        entries_slice_mut(&mut self.entries, len)
    }

    /// Returns a Safe Rust read-only view over the initialized entries.
    #[inline]
    pub(super) fn view(&self) -> ArgEntries<'_> {
        ArgEntries(self.entries())
    }

    /// Returns a Safe Rust mutable view over this argument list's entries and capacity.
    #[inline]
    pub(super) fn view_mut(&mut self) -> ArgEntriesMut<'_> {
        ArgEntriesMut(self)
    }

    /// Returns the number of entries in this argument list.
    #[inline]
    pub(super) const fn len(&self) -> i32 {
        self.entries.len
    }

    /// Returns `true` when the argument list contains no entries.
    #[inline]
    pub(super) const fn is_empty(&self) -> bool {
        self.entries.len <= 0
    }

    /// Returns a reference to the entry at `index`, if in bounds.
    #[inline]
    pub(super) fn get(&self, index: i32) -> Option<&Entry> {
        self.view().get(index)
    }

    /// Returns a mutable reference to the entry at `index`, if in bounds.
    #[inline]
    pub(super) fn get_mut(&mut self, index: i32) -> Option<&mut Entry> {
        if index < 0 {
            return None;
        }
        self.entries_mut().get_mut(index as usize)
    }

    /// Initializes reference count and identifier for a newly allocated argument list.
    #[inline]
    pub(super) fn init_header(&mut self, id: i32) {
        self.refs = 1;
        self.id = id;
    }

    /// Decrements the reference count and returns `true` when the last reference was dropped.
    #[inline]
    pub(super) fn release_ref(&mut self) -> bool {
        self.refs -= 1;
        self.refs <= 0
    }
}

#[repr(C)]
struct Host {
    global: *mut ArgList,
    interrupted: *const bool,
    lock_error: fn(),
    adjust_slashes: Option<fn(*mut u8)>,
    win_index_invalid: usize,
    no_match: fn(*const u8),
    full_compare: unsafe extern "C" fn(*mut u8, *mut u8, bool, bool) -> i32,
}

fn list_of(win: reovim_state::typed_refs::LiveWindow<'_>) -> *mut ArgList {
    win.read(reovim_state::typed_refs::win::ALIST).cast()
}

fn current_list(_h: &Host) -> *mut ArgList {
    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |win| {
        win.read(reovim_state::typed_refs::win::ALIST).cast()
    })
}

/// Runs `f` with a shared reference to the current window's `ArgList`, if present.
pub(super) fn with_current_list<R>(f: impl FnOnce(&ArgList) -> R) -> Option<R> {
    let ptr = crate::value::window::host::curwin_live()?
        .read(reovim_state::typed_refs::win::ALIST)
        .cast::<ArgList>();
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `curwin`'s `w_alist` points to a live `ArgList` on the editor main thread.
    Some(f(unsafe { &*ptr }))
}

/// Resolves the display filename pointer for an `Entry`, preferring its buffer's `FNAME`.
pub(super) fn entry_name(entry: &Entry) -> *mut u8 {
    // SAFETY: `reovim_buflist_findnr` returns null or a live `buf_T*` on the editor main thread.
    if let Some(buf) = unsafe {
        reovim_state::typed_refs::LiveBuffer::from_raw(reovim_buflist_findnr(entry.buf_number()))
    } {
        let name = buf.read(reovim_state::typed_refs::buf::FNAME);
        if !name.is_null() {
            return name;
        }
    }
    entry.name_ptr()
}

fn reovim_arglist_check_locked(h: &Host) -> i32 {
    if arglist_locked() {
        (h.lock_error)();
        return 0;
    }
    1
}

fn reovim_arglist_new(_h: &Host) {
    let next_id = reovim_base::editor_globals::max_alist_id() + 1;
    reovim_base::editor_globals::set_max_alist_id(next_id);
    let list = Box::into_raw(Box::new(ArgList::new_empty(next_id)));
    if let Some(mut win) = crate::value::window::host::curwin_live_mut() {
        win.write(reovim_state::typed_refs::win::ALIST, list.cast());
    }
}

const LISTED: i32 = 2;
const REUSE_CURRENT: i32 = 1;

#[inline]
const fn arg_add_flags(will_edit: bool) -> i32 {
    LISTED | if will_edit { REUSE_CURRENT } else { 0 }
}

#[inline]
fn adjusted_index_after_insert(cur_idx: i32, old_count: i32, after: i32, count: i32) -> i32 {
    if old_count > 0 && cur_idx >= after {
        cur_idx + count
    } else {
        cur_idx
    }
}

fn set_locked(win: &mut reovim_state::typed_refs::LiveWindowMut<'_>, locked: bool) {
    set_arglist_locked(locked);
    win.write(reovim_state::typed_refs::win::LOCKED, locked);
}

fn reovim_arglist_add_list(count: i32, files: *mut *mut u8, after: i32, will_edit: bool, h: &Host) {
    let old_count = with_current_list(ArgList::len).unwrap_or(0);
    if reovim_arglist_check_locked(h) == 0 || count <= 0 || files.is_null() {
        return;
    }
    let Some(mut win) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let list: *mut ArgList = win.read(reovim_state::typed_refs::win::ALIST).cast();
    let flags = arg_add_flags(will_edit);
    // SAFETY: `files` points to `count` NUL-terminated filenames and main-thread window/arglist state is live.
    let clamped_after = unsafe {
        grow(&raw mut (*list).entries, count);
        let current = &mut *current_list(h);
        let len = current.len();
        let after = after.clamp(0, len);
        current.view_mut().shift_tail_right(after, count);
        set_locked(&mut win, true);
        let file_slice = core::slice::from_raw_parts(files, count as usize);
        for (i, &name) in file_slice.iter().enumerate() {
            let slot_idx = after + i as i32;
            (&mut *current_list(h))
                .view_mut()
                .set_slot_name(slot_idx, name);
            // BufAdd can switch the current window while the original window stays locked.
            let number = reovim_buflist_add(name, flags);
            (&mut *current_list(h))
                .view_mut()
                .set_slot_number(slot_idx, number);
        }
        set_locked(&mut win, false);
        (*win
            .read(reovim_state::typed_refs::win::ALIST)
            .cast::<ArgList>())
        .view_mut()
        .advance_len(count);
        after
    };
    let cur_idx = win.read(reovim_state::typed_refs::win::ARG_INDEX);
    win.write(
        reovim_state::typed_refs::win::ARG_INDEX,
        adjusted_index_after_insert(cur_idx, old_count, clamped_after, count),
    );
}

#[allow(unused_imports)]
pub mod retired {
    use super::*;
    use crate::command::ranges::Exarg;
    use crate::value::Value;
    use std::sync::OnceLock;

    const CMD_DROP: i32 = 130;

    // SAFETY: `Host` is initialized once on the editor main thread and read-only thereafter.
    unsafe impl Send for Host {}
    // SAFETY: `Host` is initialized once on the editor main thread and read-only thereafter.
    unsafe impl Sync for Host {}
    // SAFETY: `AllCfg` holds immutable configuration and function pointers initialized once.
    unsafe impl Send for all::AllCfg {}
    // SAFETY: `AllCfg` holds immutable configuration and function pointers initialized once.
    unsafe impl Sync for all::AllCfg {}
    #[inline]
    pub(super) fn list_in_columns(items: &[*mut u8], current: i32) {
        // SAFETY: `items` contains valid NUL-terminated item pointers on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_list_in_columns(
                items.as_ptr().cast(),
                items.len() as i32,
                current,
            )
        }
    }

    #[cfg(windows)]
    fn slash_adjust(p: *mut u8) {
        // SAFETY: `p` is a valid mutable NUL-terminated path string.
        unsafe { crate::paths::native::adjust_slashes(p) }
    }

    fn emit_emsg(msg: &'static core::ffi::CStr) {
        crate::message::emsg_cstr(msg);
    }

    fn lock_error() {
        emit_emsg(c"E1156: Cannot change the argument list recursively");
    }

    /// Formats `"E480: No match: <pattern>\0"` into `dst`, truncating cleanly and NUL-terminating.
    pub(super) fn format_no_match_message(dst: &mut [u8], pattern: &[u8]) -> usize {
        if dst.is_empty() {
            return 0;
        }
        const PREFIX: &[u8] = b"E480: No match: ";
        let cap = dst.len() - 1;
        let prefix_len = PREFIX.len().min(cap);
        dst[..prefix_len].copy_from_slice(&PREFIX[..prefix_len]);
        let pat_nul = pattern
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(pattern.len());
        let pat_len = pat_nul.min(cap - prefix_len);
        dst[prefix_len..prefix_len + pat_len].copy_from_slice(&pattern[..pat_len]);
        let total = prefix_len + pat_len;
        dst[total] = 0;
        total
    }

    fn no_match(pattern: *const u8) {
        if pattern.is_null() {
            emit_emsg(c"E479: No match");
        } else {
            // SAFETY: `pattern` is a valid NUL-terminated string on the editor main thread.
            let bytes = unsafe { core::ffi::CStr::from_ptr(pattern.cast()) }.to_bytes();
            let mut buf = [0u8; 1025];
            format_no_match_message(&mut buf, bytes);
            if let Ok(msg) = core::ffi::CStr::from_bytes_until_nul(&buf) {
                crate::message::emsg_cstr(msg);
            }
        }
    }

    pub(super) fn command_error(which: i32) {
        const ERRORS: [&core::ffi::CStr; 6] = [
            c"E163: There is only one file to edit",
            c"E164: Cannot go before first file",
            c"E165: Cannot go beyond last file",
            c"E610: No argument to delete",
            c"E474: Invalid argument",
            c"E16: Invalid range",
        ];
        let msg = ERRORS.get(which as usize).copied().unwrap_or(ERRORS[4]);
        emit_emsg(msg);
    }

    fn all_error(command_window: bool) {
        let msg = if command_window {
            c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
        } else {
            c"E1159: Cannot split a window when closing the buffer"
        };
        emit_emsg(msg);
    }

    static STATE_HOST: OnceLock<Host> = OnceLock::new();
    static ALL_HOST: OnceLock<all::AllCfg> = OnceLock::new();

    pub(super) fn state_host() -> &'static Host {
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

    fn all_host() -> &'static all::AllCfg {
        ALL_HOST.get_or_init(|| all::AllCfg {
            drop_command: CMD_DROP,
            command_error: all_error,
        })
    }

    pub(crate) fn alist_clear(al: *mut ArgList) {
        let h = state_host();
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        // SAFETY: `al` is a live `ArgList` pointer and we are on the editor thread.
        unsafe {
            let list = &mut *al;
            for item in list.entries() {
                reovim_xfree(item.name_ptr().cast());
            }
            clear(&raw mut list.entries);
        }
    }
    pub(crate) fn alist_init(al: *mut ArgList) {
        // SAFETY: `al` is a valid writable `ArgList` pointer.
        unsafe { reovim_ga_init(&raw mut (*al).entries, size_of::<Entry>() as i32, 5) }
    }
    pub(crate) fn alist_unlink(al: *mut ArgList) {
        let h = state_host();
        if al.is_null() || al == h.global {
            return;
        }
        // SAFETY: `al` is a live `Box::into_raw`-allocated `ArgList` pointer on the editor thread.
        unsafe {
            if (*al).release_ref() {
                alist_clear(al);
                drop(Box::from_raw(al));
            }
        }
    }
    pub(crate) fn alist_add(al: *mut ArgList, fname: *mut u8, set_fnum: i32) {
        let h = state_host();
        if fname.is_null() || reovim_arglist_check_locked(h) == 0 {
            return;
        }
        let Some(mut win) = crate::value::window::host::curwin_live_mut() else {
            return;
        };
        set_locked(&mut win, true);
        if let Some(adjust) = h.adjust_slashes {
            adjust(fname);
        }
        // SAFETY: `al` is a live `ArgList` with spare capacity and `fname` is valid for `buflist_add`.
        unsafe {
            let list = &mut *al;
            let slot_idx = list.len();
            list.view_mut().set_slot_name(slot_idx, fname);
            if set_fnum > 0 {
                let flags = arg_add_flags(set_fnum == 2);
                let number = reovim_buflist_add(fname, flags);
                list.view_mut().set_slot_number(slot_idx, number);
            }
            list.view_mut().advance_len(1);
        }
        set_locked(&mut win, false);
    }
    pub(crate) fn alist_set(
        al: *mut ArgList,
        count: i32,
        files: *mut *mut u8,
        use_curbuf: i32,
        fnum_list: *const i32,
        fnum_len: i32,
    ) {
        let h = state_host();
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        alist_clear(al);
        // SAFETY: `al`, `files`, and `fnum_list` obey the `alist_set` main-thread contract.
        unsafe {
            grow(&raw mut (*al).entries, count);
            let file_slice = if count > 0 && !files.is_null() {
                core::slice::from_raw_parts(files, count as usize)
            } else {
                &[]
            };
            let fnum_slice = if !fnum_list.is_null() && fnum_len > 0 {
                core::slice::from_raw_parts(fnum_list, fnum_len as usize)
            } else {
                &[]
            };
            for (i, &name) in file_slice.iter().enumerate() {
                if *h.interrupted {
                    for &remaining in &file_slice[i..] {
                        reovim_xfree(remaining.cast());
                    }
                    break;
                }
                if let Some(&fnum) = fnum_slice.get(i) {
                    set_arglist_locked(true);
                    reovim_buf_set_name(fnum, name);
                    set_arglist_locked(false);
                }
                alist_add(al, name, if use_curbuf != 0 { 2 } else { 1 });
                crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
            }
            reovim_xfree(files.cast());
        }
        if al == h.global {
            reovim_base::editor_globals::set_arg_had_last(false);
        }
    }
    pub unsafe fn alist_name(aep: *const Entry) -> *mut u8 {
        // SAFETY: `aep` is a valid `Entry` pointer on the editor main thread.
        entry_name(unsafe { &*aep })
    }
    pub fn get_arglist_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
        with_current_list(|list| list.get(idx).map_or(ptr::null_mut(), entry_name))
            .unwrap_or(ptr::null_mut())
    }
    pub unsafe extern "C-unwind" fn get_arglist_exp(
        str_: *mut u8,
        fcountp: *mut i32,
        fnamesp: *mut *mut *mut u8,
        wig: bool,
    ) -> i32 {
        edit::reovim_arglist_expand(str_, fcountp, fnamesp, wig, state_host())
    }
    pub extern "C-unwind" fn set_arglist(str_: *mut u8) {
        edit::reovim_arglist_replace(str_, state_host());
    }
    pub(crate) use index::reovim_arglist_check_index_default as check_arg_idx;
    pub(crate) use index::reovim_arglist_editing_index_default as editing_arg_idx;
    #[unsafe(export_name = "ex_argdedupe")]
    pub extern "C" fn ex_argdedupe(_eap: *mut Exarg) {
        index::reovim_arglist_dedupe(state_host());
    }
    pub(crate) use commands::reovim_arglist_argfile as do_argfile;
    #[unsafe(export_name = "ex_previous")]
    pub extern "C-unwind" fn ex_previous(eap: *mut Exarg) {
        commands::reovim_arglist_previous(eap);
    }
    #[unsafe(export_name = "ex_rewind")]
    pub extern "C-unwind" fn ex_rewind(eap: *mut Exarg) {
        commands::reovim_arglist_rewind(eap);
    }
    #[unsafe(export_name = "ex_last")]
    pub extern "C-unwind" fn ex_last(eap: *mut Exarg) {
        commands::reovim_arglist_last(eap);
    }
    #[unsafe(export_name = "ex_argument")]
    pub extern "C-unwind" fn ex_argument(eap: *mut Exarg) {
        commands::reovim_arglist_argument(eap);
    }
    #[unsafe(export_name = "ex_next")]
    pub extern "C-unwind" fn ex_next(eap: *mut Exarg) {
        commands::reovim_arglist_next(eap);
    }
    #[unsafe(export_name = "ex_args")]
    pub extern "C-unwind" fn ex_args(eap: *mut Exarg) {
        commands::reovim_arglist_args(eap);
    }
    #[unsafe(export_name = "ex_argedit")]
    pub extern "C-unwind" fn ex_argedit(eap: *mut Exarg) {
        commands::reovim_arglist_argedit(eap);
    }
    #[unsafe(export_name = "ex_argadd")]
    pub extern "C-unwind" fn ex_argadd(eap: *mut Exarg) {
        commands::reovim_arglist_argadd(eap);
    }
    #[unsafe(export_name = "ex_argdelete")]
    pub extern "C-unwind" fn ex_argdelete(eap: *mut Exarg) {
        commands::reovim_arglist_argdelete(eap);
    }
    #[unsafe(export_name = "ex_all")]
    pub extern "C-unwind" fn ex_all(eap: *mut Exarg) {
        all::reovim_arglist_ex_all(eap, all_host());
    }
    pub use query::reovim_arglist_all_default as arg_all;
    #[unsafe(export_name = "f_argc")]
    pub extern "C" fn f_argc(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
        query::reovim_arglist_argc(argvars, rettv, state_host());
    }
    #[unsafe(export_name = "f_argidx")]
    pub extern "C" fn f_argidx(_argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
        query::reovim_arglist_argidx(rettv, state_host());
    }
    #[unsafe(export_name = "f_arglistid")]
    pub extern "C" fn f_arglistid(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
        query::reovim_arglist_id(argvars, rettv, state_host());
    }
    #[unsafe(export_name = "f_argv")]
    pub extern "C" fn f_argv(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
        query::reovim_arglist_argv(argvars, rettv, state_host());
    }
    #[cfg(windows)]
    pub unsafe extern "C-unwind" fn alist_expand(fnum_list: *const i32, fnum_len: i32) {
        // SAFETY: Startup option table and `fnum_list` slice are valid on the editor main thread.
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
    pub extern "C" fn alist_slash_adjust() {
        platform::reovim_arglist_adjust_slashes(state_host());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_list(backing: &mut [Entry], len: i32) -> ArgList {
        ArgList {
            entries: GArray {
                len,
                maxlen: backing.len() as i32,
                itemsize: size_of::<Entry>() as i32,
                growsize: 5,
                data: backing.as_mut_ptr().cast::<u8>(),
            },
            refs: 1,
            id: 0,
        }
    }

    #[test]
    fn arg_entries_view_handles_bounds_and_iteration() {
        let mut backing = [
            Entry::new(ptr::null_mut(), 11),
            Entry::new(ptr::null_mut(), 22),
            Entry::new(ptr::null_mut(), 33),
        ];
        let mut list = make_list(&mut backing, 2);
        assert_eq!(list.len(), 2);
        assert!(!list.is_empty());
        assert_eq!(list.get(-1).map(|e| e.buf_number()), None);
        assert_eq!(list.get(0).map(|e| e.buf_number()), Some(11));
        assert_eq!(list.get(1).map(|e| e.buf_number()), Some(22));
        assert_eq!(list.get(2).map(|e| e.buf_number()), None);

        let nums: Vec<i32> = list.view().into_iter().map(|e| e.buf_number()).collect();
        assert_eq!(nums, vec![11, 22]);
        assert_eq!(list.view().len(), 2);
        assert_eq!(list.view().count(), 2);

        if let Some(entry) = list.get_mut(1) {
            entry.set_number(44);
        }
        assert_eq!(list.view().as_slice()[1].buf_number(), 44);
    }

    #[test]
    fn arg_entries_mut_shift_push_and_slot_updates_preserve_order() {
        let mut backing = [
            Entry::new(ptr::null_mut(), 10),
            Entry::new(ptr::null_mut(), 20),
            Entry::new(ptr::null_mut(), 0),
            Entry::new(ptr::null_mut(), 0),
            Entry::new(ptr::null_mut(), 0),
        ];
        let mut list = make_list(&mut backing, 2);
        {
            let mut view = list.view_mut();
            assert_eq!(view.count(), 2);
            assert_eq!(view.as_slice().len(), 2);
            view.shift_tail_right(1, 2);
            view.set_slot_number(1, 101);
            view.set_slot_number(2, 102);
            view.advance_len(2);
            assert!(view.push_slot(Entry::new(ptr::null_mut(), 30)));
            assert!(!view.push_slot(Entry::new(ptr::null_mut(), 40)));
            view.as_mut_slice()[0].set_number(5);
        }
        let nums: Vec<i32> = list.view().iter().map(|e| e.buf_number()).collect();
        assert_eq!(nums, vec![5, 101, 102, 20, 30]);
    }

    #[test]
    fn arglist_header_refcount_and_empty_storage() {
        let mut empty = ArgList {
            entries: GArray {
                len: 0,
                maxlen: 0,
                itemsize: size_of::<Entry>() as i32,
                growsize: 5,
                data: ptr::null_mut(),
            },
            refs: 0,
            id: 0,
        };
        assert!(empty.is_empty());
        assert!(empty.view().is_empty());
        assert!(empty.entries_mut().is_empty());

        empty.init_header(42);
        assert_eq!(empty.refs, 1);
        assert_eq!(empty.id, 42);
        empty.refs = 2;
        assert!(!empty.release_ref());
        assert!(empty.release_ref());
    }

    #[test]
    fn insert_index_and_flags_helpers() {
        assert_eq!(arg_add_flags(false), LISTED);
        assert_eq!(arg_add_flags(true), LISTED | REUSE_CURRENT);
        assert_eq!(adjusted_index_after_insert(0, 0, 0, 3), 0);
        assert_eq!(adjusted_index_after_insert(1, 2, 2, 3), 1);
        assert_eq!(adjusted_index_after_insert(2, 2, 2, 3), 5);

        let empty_owned = ArgList::new_empty(7);
        assert_eq!(empty_owned.id, 7);
        assert_eq!(empty_owned.refs, 1);
        assert_eq!(empty_owned.entries.growsize, 5);
        assert!(empty_owned.is_empty());
    }

    #[test]
    fn format_no_match_message_formats_and_truncates() {
        let mut buf = [0xAAu8; 64];
        let len = retired::format_no_match_message(&mut buf, b"*.rs");
        assert_eq!(&buf[..=len], b"E480: No match: *.rs\0");

        let mut small = [0xAAu8; 20];
        let small_len = retired::format_no_match_message(&mut small, b"abcdef");
        assert_eq!(&small[..=small_len], b"E480: No match: abc\0");

        let mut nul_in = [0xAAu8; 32];
        let nul_len = retired::format_no_match_message(&mut nul_in, b"foo\0bar");
        assert_eq!(&nul_in[..=nul_len], b"E480: No match: foo\0");
    }
}
