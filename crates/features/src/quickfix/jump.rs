//! Jump controllers preserve list invalidation, live window state and recovery order.
use super::{
    Entry, List, Stack, buffer, control, display, lifecycle, open, properties, retired,
    window_state,
};
use crate::{
    fold, search::patterns, storage::buffer::reovim_buffer_current_no_write, value::window,
};
use core::{ffi::CStr, ptr};
use open::BufType;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, buf, win};

pub(super) const BUFFER_WINDOWS: usize = 136;
const FOLD_QUICKFIX: u32 = 32;
const ENTRY_KIND_HELP: i8 = 1;
const LIST_KIND_LOCATION: i32 = 1;
const VISUAL_COLUMN: i8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JumpError {
    NoErrors,
    QfChanged,
    LocChanged,
    Winfixbuf,
    WinClosed,
}

impl JumpError {
    const fn changed(kind: i32) -> Self {
        if kind == 0 {
            Self::QfChanged
        } else {
            Self::LocChanged
        }
    }

    const fn message(self) -> &'static core::ffi::CStr {
        match self {
            Self::NoErrors => c"E42: No Errors",
            Self::QfChanged => c"E925: Current quickfix list was changed",
            Self::LocChanged => c"E926: Current location list was changed",
            Self::Winfixbuf => c"E1513: Cannot switch buffer. 'winfixbuf' is enabled",
            Self::WinClosed => c"E924: Current window was closed",
        }
    }
}

fn jump_error(err: JumpError) {
    crate::message::emsg_cstr(err.message());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenWindowStatus {
    Ready,
    Failed,
    SkipBuffer,
    ListChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JumpStepStatus {
    Ok,
    Failed,
    ListChanged,
}

impl JumpStepStatus {
    const fn from_raw(rc: i32) -> Self {
        if rc == 1 { Self::Ok } else { Self::Failed }
    }
}

#[derive(Clone, Copy)]
struct JumpOptions {
    force: i32,
    previous_win_handle: i32,
    open_fold: bool,
    print: bool,
}

#[derive(Clone, Copy)]
struct EntryTarget {
    ptr: *mut Entry,
    kind: i8,
    buffer: i32,
    line: i32,
    column: i32,
    visual: i8,
    pattern: *mut u8,
}

impl EntryTarget {
    /// Copies scalar jump fields from a borrowed `Entry`.
    #[inline]
    fn from_entry(e: &Entry) -> Self {
        Self {
            ptr: ptr::from_ref(e).cast_mut(),
            kind: e.kind,
            buffer: e.buffer,
            line: e.line,
            column: e.column,
            visual: e.visual,
            pattern: e.pattern,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ListSnapshot {
    current: i32,
    changed: i32,
    kind: i32,
    id: u32,
}

impl ListSnapshot {
    fn capture(stack: StackHandle) -> Option<Self> {
        stack.with(|stack| {
            let list = stack.current_slot()?;
            Some(Self {
                current: stack.current,
                changed: list.changed,
                kind: list.kind,
                id: list.id,
            })
        })
    }

    /// Re-reads the stack after callbacks: same current list, same changedtick, entry still there.
    fn is_unchanged(self, stack: StackHandle, entry: *const Entry) -> bool {
        stack.with(|stack| {
            stack.current_slot().is_some_and(|list| {
                self.current == stack.current
                    && self.changed == list.changed
                    && control::reovim_qf_entry_present(list, entry)
            })
        })
    }

    fn ensure_unchanged(self, stack: StackHandle, entry: *const Entry) -> bool {
        if self.is_unchanged(stack, entry) {
            true
        } else {
            jump_error(JumpError::changed(self.kind));
            false
        }
    }
}

/// A quickfix/location stack that a jump works on.
///
/// A jump runs autocommands (BufEnter, WinEnter, BufReadPost, ...) that may change the stack
/// through the global or window pointer (`:colder`, `:lolder`, `setqflist()`, ...). A `&mut Stack`
/// held across such a callback would let the compiler assume the stack is unchanged (`noalias`)
/// and hide those changes from the E925/E926 checks. The handle therefore only lends borrows
/// scoped to a closure that must not run editor callbacks; every check re-reads the stack.
#[derive(Clone, Copy)]
struct StackHandle(ptr::NonNull<Stack>);

impl StackHandle {
    fn new(s: *mut Stack) -> Option<Self> {
        ptr::NonNull::new(s).map(Self)
    }

    const fn as_ptr(self) -> *mut Stack {
        self.0.as_ptr()
    }

    /// Lends the stack for `f`, which must not run autocommands or other editor callbacks.
    fn with<R>(self, f: impl FnOnce(&mut Stack) -> R) -> R {
        // SAFETY: the stack is live on the editor main thread for the whole jump, and the borrow
        // ends with `f`, before any callback can reach the stack through another pointer.
        f(unsafe { &mut *self.0.as_ptr() })
    }
}

#[inline]
const fn help_split_flags(
    has_split_modifiers: bool,
    curwin_width: i32,
    columns: i32,
    is_loclist_existing: bool,
) -> i32 {
    let mut flags = 0x20;
    if !has_split_modifiers && curwin_width != columns && curwin_width < 80 {
        flags |= 8;
    }
    if is_loclist_existing {
        flags |= 0x100;
    }
    flags
}

#[inline]
fn should_restore_switchbuf(
    current_swb: *mut u8,
    old_switch: *mut u8,
    empty_option: *mut u8,
) -> bool {
    current_swb != old_switch && current_swb == empty_option
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct JumpListResolution {
    restore_old_entry: bool,
    update_list: bool,
    close_opened: bool,
}

const fn resolve_open_failure() -> JumpListResolution {
    JumpListResolution {
        restore_old_entry: true,
        update_list: true,
        close_opened: false,
    }
}

const fn resolve_list_changed(close_opened: bool) -> JumpListResolution {
    JumpListResolution {
        restore_old_entry: false,
        update_list: false,
        close_opened,
    }
}

const fn resolve_buffer_outcome(
    status: JumpStepStatus,
    has_buffer: bool,
    opened: bool,
) -> JumpListResolution {
    match status {
        JumpStepStatus::Ok => JumpListResolution {
            restore_old_entry: false,
            update_list: true,
            close_opened: false,
        },
        JumpStepStatus::ListChanged => resolve_list_changed(opened),
        JumpStepStatus::Failed => JumpListResolution {
            restore_old_entry: has_buffer,
            update_list: true,
            close_opened: opened,
        },
    }
}

fn help_window(stack: StackHandle, new: bool, opened: &mut bool) -> bool {
    let use_existing = window::host::tab_modifier_val() == 0 && !new;
    let existing_help = if use_existing {
        let p = open::reovim_qf_open_find_help();
        window::host::windows_live_iter()
            .find(|w| w.as_ptr() == p)
            .filter(|w| w.buffer().is_some_and(|b| b.read(buf::WINDOWS) > 0))
    } else {
        None
    };
    let curwin_width = window::host::curwin_live().map_or(0, LiveWindow::width);
    let columns = window::host::columns_val();
    let is_loclist_existing = stack.with(|s| s.kind) == LIST_KIND_LOCATION && !new;

    // SAFETY: `existing_help` is a live `win_T*` if `Some`; split modifiers, `p_hh`, and
    // window split/resize FFI operate on live main-thread editor state.
    let split_win = unsafe {
        if let Some(help_win) = existing_help {
            window::reovim_win_enter_ext(help_win.as_ptr(), 1 | 8 | 16);
            None
        } else {
            let flags = help_split_flags(
                *window::host::split_modifiers() != 0,
                curwin_width,
                columns,
                is_loclist_existing,
            );
            if window::reovim_win_split(0, flags) == 0 {
                return false;
            }
            *opened = true;
            let min_height = reovim_base::option_values::HELPHEIGHT.get();
            window::host::curwin_live().map(|split_win| {
                if i64::from(split_win.height()) < min_height {
                    window::reovim_win_setheight_win(min_height as i32, split_win.as_ptr());
                }
                split_win.as_ptr()
            })
        }
    };
    if is_loclist_existing && let Some(win_ptr) = split_win {
        lifecycle::reovim_qf_set_location(win_ptr, stack.as_ptr());
    }
    reovim_base::editor_globals::set_restart_edit(0);
    true
}

fn usable_window(number: i32, new: bool, opened: &mut bool) -> bool {
    let reference: *mut Stack = if new {
        ptr::null_mut()
    } else {
        window::host::curwin_live().map_or(ptr::null_mut(), |w| w.read(win::LLIST_REF).cast())
    };
    let selected = if reference.is_null() {
        None
    } else {
        properties::find_file_window_live(reference)
    };
    let mut usable = selected.is_some();
    if !usable {
        usable = !open::reovim_qf_open_find_normal().is_null();
    }
    if !usable && window::host::switchbuf_flags_val() & crate::value::window::SWITCHBUF_USETAB != 0
    {
        usable = open::reovim_qf_open_tab_file(number);
    }
    let single_qf_win = window::host::firstwin_live().map(LiveWindow::raw)
        == window::host::lastwin_live().map(LiveWindow::raw)
        && window::host::curbuf_live().is_some_and(|b| open::is_type(b, BufType::Quickfix));
    if single_qf_win || !usable || new {
        if open::reovim_qf_open_file(reference) != 1 {
            return false;
        }
        *opened = true;
    } else if window::host::curwin_live().is_some_and(|w| !w.read(win::LLIST_REF).is_null()) {
        open::reovim_qf_open_location_file(selected, number, reference);
    } else {
        open::reovim_qf_open_quick_file(number);
    }
    true
}

fn clamp_cursor_line(line: i32) {
    if line > 0
        && let Some(curbuf) = window::host::curbuf_live()
        && let Some(mut curwin) = window::host::curwin_live_mut()
    {
        let mut pos = curwin.as_ref().read(win::CURSOR);
        pos.line = line.min(curbuf.line_count());
        curwin.write(win::CURSOR, pos);
    }
}

fn goto_line(line: i32, column: i32, visual: i8, pattern: *mut u8) {
    let saved_cursor = if pattern.is_null() {
        clamp_cursor_line(line);
        if column > 0
            && let Some(mut curwin) = window::host::curwin_live_mut()
        {
            let mut pos = curwin.as_ref().read(win::CURSOR);
            pos.extra = 0;
            if visual != VISUAL_COLUMN {
                pos.col = column - 1;
            }
            curwin.write(win::CURSOR, pos);
        }
        None
    } else {
        window::host::curwin_live_mut().map(|mut curwin| {
            let saved = curwin.as_ref().read(win::CURSOR);
            let mut zeroed = saved;
            zeroed.line = 0;
            curwin.write(win::CURSOR, zeroed);
            saved
        })
    };

    // SAFETY: `curwin` is live on the editor main thread; if `pattern` is non-null it is a
    // valid NUL-terminated search pattern.
    let search_missed = unsafe {
        if !pattern.is_null() {
            let pat_len = CStr::from_ptr(pattern.cast()).to_bytes().len();
            patterns::reovim_do_search(
                ptr::null_mut(),
                i32::from(b'/'),
                i32::from(b'/'),
                pattern,
                pat_len,
                1,
                0x400,
                ptr::null_mut(),
            ) == 0
        } else if column > 0 {
            if visual == VISUAL_COLUMN
                && let Some(curwin) = window::host::curwin_live()
            {
                retired::coladvance(curwin.as_ptr(), column - 1);
            }
            if let Some(mut curwin) = window::host::curwin_live_mut() {
                curwin.write(win::SET_CURSWANT, 1);
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(curwin.as_ptr());
            }
            false
        } else {
            crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(1 | 4);
            false
        }
    };

    if search_missed
        && let Some(saved) = saved_cursor
        && let Some(mut curwin) = window::host::curwin_live_mut()
    {
        curwin.write(win::CURSOR, saved);
    }
}

fn edit_buffer(
    stack: StackHandle,
    entry: EntryTarget,
    force: i32,
    previous_handle: i32,
    opened: &mut bool,
) -> JumpStepStatus {
    let Some(snapshot) = ListSnapshot::capture(stack) else {
        return JumpStepStatus::Failed;
    };
    let is_help = entry.kind == ENTRY_KIND_HELP;
    let is_loclist_stack = stack.with(|s| s.kind) == LIST_KIND_LOCATION;

    let (curbuf_ptr, win_arg, need_switch, prev_switchable) = if is_help {
        let curbuf_ptr = window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
        let win_arg = window::host::curwin_live()
            .filter(|w| previous_handle == w.handle())
            .map_or(ptr::null_mut(), LiveWindow::as_ptr);
        (curbuf_ptr, win_arg, false, None)
    } else {
        let need_switch = force == 0
            && window::host::curwin_live().is_some_and(|w| w.read(win::FIXBUF) != 0)
            && window::host::curbuf_live().is_some_and(|b| b.number() != entry.buffer);
        if need_switch && is_loclist_stack {
            jump_error(JumpError::Winfixbuf);
            return JumpStepStatus::Failed;
        }
        let prev_switchable = need_switch
            .then(window::host::prevwin_live)
            .flatten()
            .filter(|pw| {
                window::host::windows_live_iter().any(|w| w.raw() == pw.raw())
                    && pw.read(win::FIXBUF) == 0
                    && pw
                        .buffer()
                        .is_none_or(|b| !open::is_type(b, BufType::Quickfix))
            })
            .map(LiveWindow::as_ptr);
        (
            ptr::null_mut(),
            ptr::null_mut(),
            need_switch,
            prev_switchable,
        )
    };

    // SAFETY: Buffer/window handles and FFI editing callbacks operate on live main-thread state.
    let (early_abort, winfixbuf_err, result) = unsafe {
        if is_help {
            if !crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_can_abandon(curbuf_ptr, force != 0) {
                reovim_buffer_current_no_write();
                (true, false, 0)
            } else {
                let rc = crate::upcalls_l4_eval::reovim_upcall_l4e_do_ecmd(
                    entry.buffer,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    1 + 2,
                    win_arg,
                );
                (false, false, rc)
            }
        } else {
            if let Some(pw) = prev_switchable {
                window::reovim_win_goto(pw);
            }
            let mut step_ok = 1;
            let mut winfixbuf_err = false;
            if need_switch && window::host::curwin_live().is_some_and(|w| w.read(win::FIXBUF) != 0)
            {
                if window::reovim_win_split(0, 0) == 1 {
                    *opened = true;
                }
                if window::host::curwin_live().is_some_and(|w| w.read(win::FIXBUF) != 0) {
                    winfixbuf_err = true;
                    step_ok = 0;
                }
            }
            let rc = if step_ok == 1 {
                window::reovim_buflist_getfile(entry.buffer, 1, 1 | 4, force)
            } else {
                step_ok
            };
            (false, winfixbuf_err, rc)
        }
    };
    if early_abort {
        return JumpStepStatus::Failed;
    }
    if winfixbuf_err {
        jump_error(JumpError::Winfixbuf);
    }

    if snapshot.kind == LIST_KIND_LOCATION {
        let prev_win = window::reovim_win_id2wp(previous_handle);
        let cur_ll = window::host::curwin_live().map_or(ptr::null_mut(), retired::win_ll);
        if prev_win.is_null() && cur_ll != stack.as_ptr() {
            jump_error(JumpError::WinClosed);
            *opened = false;
            return JumpStepStatus::ListChanged;
        }
    }
    if snapshot.kind == 0 && !window_state::reovim_qf_valid_id(ptr::null_mut(), snapshot.id) {
        jump_error(JumpError::changed(0));
        return JumpStepStatus::ListChanged;
    }
    if !snapshot.ensure_unchanged(stack, entry.ptr) {
        return JumpStepStatus::ListChanged;
    }
    JumpStepStatus::from_raw(result)
}

fn to_buffer(
    stack: StackHandle,
    index: i32,
    entry: EntryTarget,
    opts: JumpOptions,
    opened: &mut bool,
) -> JumpStepStatus {
    let old_buf = window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    let old_line = window::host::curwin_live().map_or(0, |w| w.read(win::CURSOR).line);
    if entry.buffer != 0 {
        let status = edit_buffer(stack, entry, opts.force, opts.previous_win_handle, opened);
        if status != JumpStepStatus::Ok {
            return status;
        }
    }
    let same_buf =
        window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr) == old_buf;
    // SAFETY: Main-thread mark, fold options, and display state are initialized; `stack`,
    // `entry.ptr`, and `old_buf` remain live across optional mark/fold/display updates.
    unsafe {
        if same_buf {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        }
        goto_line(entry.line, entry.column, entry.visual, entry.pattern);
        if reovim_base::editor_globals::FDO_FLAGS.intersects(FOLD_QUICKFIX) && opts.open_fold {
            fold::reovim_fold_open_cursor();
        }
        if opts.print {
            display::reovim_qf_display_jump(stack.as_ptr(), index, entry.ptr, old_buf, old_line);
        }
    }
    JumpStepStatus::Ok
}

fn open_window(
    stack: StackHandle,
    entry: EntryTarget,
    new: bool,
    opened: &mut bool,
) -> OpenWindowStatus {
    let Some(snapshot) = ListSnapshot::capture(stack) else {
        return OpenWindowStatus::Failed;
    };
    let in_help_win = window::host::curwin_live()
        .and_then(LiveWindow::buffer)
        .is_some_and(|b| open::is_type(b, BufType::Help));
    if entry.kind == ENTRY_KIND_HELP
        && (!in_help_win || window::host::tab_modifier_val() != 0)
        && !help_window(stack, new, opened)
    {
        return OpenWindowStatus::Failed;
    }
    if !snapshot.ensure_unchanged(stack, entry.ptr) {
        return OpenWindowStatus::ListChanged;
    }
    if window::host::curbuf_live().is_some_and(|b| open::is_type(b, BufType::Quickfix)) && !*opened
    {
        if entry.buffer == 0 {
            return OpenWindowStatus::SkipBuffer;
        }
        if !usable_window(entry.buffer, new, opened) {
            return OpenWindowStatus::Failed;
        }
    }
    if !snapshot.ensure_unchanged(stack, entry.ptr) {
        return OpenWindowStatus::ListChanged;
    }
    OpenWindowStatus::Ready
}

fn jump_new_with_stack(stack: StackHandle, direction: i32, number: i32, force: i32, new: bool) {
    if stack.with(|s| s.is_empty() || s.current_list().is_none_or(List::is_empty)) {
        jump_error(JumpError::NoErrors);
        return;
    }
    let old_flags = window::host::switchbuf_flags_val();
    super::reovim_qf_increment_busy();
    let picked = stack.with(|s| {
        let list = s.current_slot_mut()?;
        let old_e = list.current;
        let old_index = list.index;
        let mut index = old_index;
        let e = control::reovim_qf_get_entry(list, number, direction, &mut index);
        if e.is_null() {
            list.current = old_e;
            list.index = old_index;
            return None;
        }
        list.index = index;
        list.current = e;
        Some((old_e, old_index, index, e))
    });
    let Some((old_e, old_index, index, e)) = picked else {
        super::reovim_qf_decrement_busy();
        return;
    };
    // SAFETY: `p_swb` is an initialized main-thread global, and `e` is a
    // non-null `Entry*` returned by `reovim_qf_get_entry` for `list`.
    let (old_switch, key, target) = unsafe {
        (
            *retired::p_swb_ptr(),
            reovim_base::editor_globals::key_typed(),
            EntryTarget::from_entry(&*e),
        )
    };
    let print = !buffer::reovim_qf_buffer_position(stack.as_ptr(), old_index);
    let previous_win_handle = window::host::curwin_live().map_or(0, LiveWindow::handle);
    let mut opened = false;

    let resolution = match open_window(stack, target, new, &mut opened) {
        OpenWindowStatus::Failed => resolve_open_failure(),
        OpenWindowStatus::ListChanged => resolve_list_changed(false),
        OpenWindowStatus::SkipBuffer => JumpListResolution {
            restore_old_entry: false,
            update_list: true,
            close_opened: false,
        },
        OpenWindowStatus::Ready => {
            let status = to_buffer(
                stack,
                index,
                target,
                JumpOptions {
                    force,
                    previous_win_handle,
                    open_fold: key,
                    print,
                },
                &mut opened,
            );
            resolve_buffer_outcome(status, target.buffer != 0, opened)
        }
    };

    if resolution.close_opened
        && let Some(curwin) = window::host::curwin_live()
    {
        // SAFETY: `curwin` is a live window opened during this jump on the editor main thread.
        unsafe { window::reovim_win_close(curwin.as_ptr(), true, false) };
    }
    if resolution.update_list {
        stack.with(|s| {
            if let Some(list) = s.current_slot_mut() {
                if resolution.restore_old_entry {
                    list.current = old_e;
                    list.index = old_index;
                } else {
                    list.current = e;
                    list.index = index;
                }
            }
        });
    }
    // SAFETY: `p_swb` is an initialized main-thread global.
    unsafe {
        if should_restore_switchbuf(
            *retired::p_swb_ptr(),
            old_switch,
            window::host::empty_option(),
        ) {
            *retired::p_swb_ptr() = old_switch;
            reovim_base::editor_globals::SWB_FLAGS.set(old_flags);
        }
    }
    super::reovim_qf_decrement_busy();
}

/// Jumps to the entry resolved by `direction` and `number` in `s`, optionally opening a new window.
pub(crate) fn reovim_qf_jump_new(
    s: *mut Stack,
    direction: i32,
    number: i32,
    force: i32,
    new: bool,
) {
    let raw = if s.is_null() {
        retired::global_stack_ptr()
    } else {
        s
    };
    let stack = StackHandle::new(raw).expect("quickfix stack pointer is non-null");
    jump_new_with_stack(stack, direction, number, force, new);
}

/// Jumps to an entry in quickfix/location-list stack `s`.
pub(crate) fn reovim_qf_jump(s: *mut Stack, direction: i32, number: i32, force: i32) {
    reovim_qf_jump_new(s, direction, number, force, false);
}

/// Restores the list with `id` and jumps to its first entry if non-empty.
pub(crate) fn reovim_qf_jump_first(s: *mut Stack, id: u32, force: i32) {
    let Some(stack) = StackHandle::new(s) else {
        return;
    };
    if !stack.with(|s| s.restore(id)) || !window::reovim_check_can_set_curbuf_forceit(force) {
        return;
    }
    // Autocommands might have cleared the list.
    if stack.with(|s| s.current_list().is_some_and(|list| !list.is_empty())) {
        jump_new_with_stack(stack, 0, 0, force, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_error_changed_maps_quickfix_and_location_kinds() {
        assert_eq!(JumpError::changed(0), JumpError::QfChanged);
        assert_eq!(JumpError::changed(1), JumpError::LocChanged);
        assert_eq!(JumpError::NoErrors.message(), c"E42: No Errors");
        assert_eq!(
            JumpError::Winfixbuf.message(),
            c"E1513: Cannot switch buffer. 'winfixbuf' is enabled"
        );
        assert_eq!(
            JumpError::WinClosed.message(),
            c"E924: Current window was closed"
        );
    }

    #[test]
    fn help_split_flags_accounts_for_modifiers_width_and_loclist() {
        assert_eq!(help_split_flags(false, 60, 120, false), 0x20 | 8);
        assert_eq!(help_split_flags(false, 80, 120, false), 0x20);
        assert_eq!(help_split_flags(false, 60, 60, false), 0x20);
        assert_eq!(help_split_flags(true, 60, 120, false), 0x20);
        assert_eq!(help_split_flags(false, 60, 120, true), 0x20 | 8 | 0x100);
    }

    #[test]
    fn jump_step_status_and_outcome_resolution_preserve_recovery_rules() {
        assert_eq!(JumpStepStatus::from_raw(1), JumpStepStatus::Ok);
        assert_eq!(JumpStepStatus::from_raw(0), JumpStepStatus::Failed);
        assert_eq!(JumpStepStatus::from_raw(-1), JumpStepStatus::Failed);

        assert_eq!(
            resolve_open_failure(),
            JumpListResolution {
                restore_old_entry: true,
                update_list: true,
                close_opened: false,
            }
        );
        assert_eq!(
            resolve_buffer_outcome(JumpStepStatus::Ok, true, true),
            JumpListResolution {
                restore_old_entry: false,
                update_list: true,
                close_opened: false,
            }
        );
        assert_eq!(
            resolve_buffer_outcome(JumpStepStatus::ListChanged, true, true),
            JumpListResolution {
                restore_old_entry: false,
                update_list: false,
                close_opened: true,
            }
        );
        assert_eq!(
            resolve_buffer_outcome(JumpStepStatus::Failed, true, true),
            JumpListResolution {
                restore_old_entry: true,
                update_list: true,
                close_opened: true,
            }
        );
        assert_eq!(
            resolve_buffer_outcome(JumpStepStatus::Failed, false, false),
            JumpListResolution {
                restore_old_entry: false,
                update_list: true,
                close_opened: false,
            }
        );
    }

    #[test]
    fn should_restore_switchbuf_only_when_cleared_to_empty_option() {
        let mut old_buf = [1u8];
        let mut other_buf = [2u8];
        let mut empty_buf = [0u8];
        let old = old_buf.as_mut_ptr();
        let other = other_buf.as_mut_ptr();
        let empty = empty_buf.as_mut_ptr();

        assert!(!should_restore_switchbuf(old, old, empty));
        assert!(!should_restore_switchbuf(other, old, empty));
        assert!(should_restore_switchbuf(empty, old, empty));
        assert!(!should_restore_switchbuf(empty, empty, empty));
    }
}
