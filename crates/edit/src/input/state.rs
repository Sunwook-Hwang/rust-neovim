//! Mode, event-loop and safe-state control preserve native callback order.
use crate::value::expression::evaluator::parser::{reovim_get_v_event, reovim_restore_v_event};
use crate::value::{reovim_tv_dict_add_str_len, reovim_tv_dict_set_keys_readonly};
use core::ffi::{CStr, c_void};
use core::ptr;
use reovim_base::editor_globals::VirtualOp;
use reovim_state::typed_refs::{BufferRef, WindowRef, buf};
#[repr(C)]
pub struct VimState {
    pub check: Option<unsafe extern "C" fn(*mut VimState) -> i32>,
    pub execute: unsafe extern "C" fn(*mut VimState, i32) -> i32,
}
#[repr(C)]
pub struct Event {
    pub handler: Option<unsafe extern "C" fn(*mut *mut c_void)>,
    pub arguments: [*mut c_void; 10],
}
pub(crate) const TERMINAL_OFFSET: usize = 12480;
pub(crate) const EVENT_KEY: i32 = -26365;
pub(crate) const MODE_CHANGED_EVENT: i32 = 84;
pub(crate) const SAFE_STATE_EVENT: i32 = 95;
pub(crate) const VIRTUAL_ALL: u32 = 4;
pub(crate) const VIRTUAL_BLOCK: u32 = 5;
pub(crate) const VIRTUAL_INSERT: u32 = 6;
pub(crate) use crate::foundations::state_retired::state_hf;

/// Snapshot of initialized main-thread runtime flags and handles read via `state_hf`.
#[derive(Clone, Copy)]
struct StateGlobals {
    mode: i32,
    wait_return: bool,
    interrupted: bool,
    virtual_operation: VirtualOp,
    visual_active: bool,
    visual_select: bool,
    finish_operation: bool,
    typeahead_length: i32,
    typeahead_change: i32,
    is_terminal_buf: bool,
    buffer: *mut c_void,
    events: *mut c_void,
}

impl StateGlobals {
    #[inline]
    fn read() -> Self {
        // SAFETY: Single-threaded editor runtime; `state_hf` scalar globals and `curbuf` are live.
        unsafe {
            let buffer = *state_hf::buffer();
            let is_terminal_buf = BufferRef::from_raw(buffer)
                .is_some_and(|b| !b.as_live().read(buf::TERMINAL).is_null());
            Self {
                mode: *state_hf::mode(),
                wait_return: reovim_base::editor_globals::need_wait_return(),
                interrupted: reovim_base::editor_globals::got_int(),
                virtual_operation: reovim_base::editor_globals::virtual_op(),
                visual_active: reovim_base::editor_globals::visual_active(),
                visual_select: reovim_base::editor_globals::visual_select(),
                finish_operation: reovim_base::editor_globals::finish_op(),
                typeahead_length: *state_hf::typeahead_length(),
                typeahead_change: *state_hf::typeahead_change(),
                is_terminal_buf,
                buffer,
                events: *state_hf::events(),
            }
        }
    }
}

#[inline]
pub(crate) fn main_queue_empty() -> bool {
    // SAFETY: Single-threaded editor runtime; `main_loop.events` multiqueue is live.
    unsafe { crate::event::multiqueue::reovim_multiqueue_empty((*state_hf::events()).cast()) }
}
#[inline]
pub(crate) fn main_queue_get() -> Event {
    // SAFETY: Single-threaded editor runtime; `main_loop.events` is live and non-empty, `Event` matches ABI layout.
    unsafe {
        core::mem::transmute(crate::event::multiqueue::reovim_multiqueue_get(
            (*state_hf::events()).cast(),
        ))
    }
}
pub(crate) use crate::autocmd::dispatch::reovim_autocmd_apply as apply_event;
pub(crate) use crate::autocmd::dispatch::reovim_autocmd_has_event as has_event;
pub(crate) use crate::options::lifecycle::reovim_get_ve_flags as virtual_flags;
#[inline]
pub(crate) fn log_key(key: i32) {
    let _ = key;
}

pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor as set_cursor;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as update_screen;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush;
#[inline]
pub(crate) fn command_one_key() -> bool {
    // SAFETY: Single-threaded editor runtime; `cmdline_info` and `cmdline_offsets` are initialized.
    unsafe {
        let line = crate::completion::boundary::reovim_get_cmdline_info();
        *(line
            .cast::<u8>()
            .add(*crate::options::host::cmdline_offsets().add(23))
            .cast::<bool>())
    }
}
pub(crate) use crate::completion::boundary::reovim_cmdline_overstrike as command_overstrike;

#[inline]
fn run_state_check(state: &mut VimState) -> i32 {
    let Some(callback) = state.check else {
        return 1;
    };
    let state_ptr = &raw mut *state;
    // SAFETY: `state` is a valid mutable `VimState` whose `check` callback follows the VimState contract.
    unsafe { callback(state_ptr) }
}

#[inline]
fn run_state_execute(state: &mut VimState, key: i32) -> i32 {
    let execute = state.execute;
    let state_ptr = &raw mut *state;
    // SAFETY: `state` is a valid mutable `VimState` whose `execute` callback follows the VimState contract.
    unsafe { execute(state_ptr, key) }
}

#[inline]
fn redraw_and_flush_screen() {
    // SAFETY: Single-threaded editor runtime; screen/cursor upcalls are live.
    unsafe {
        update_screen();
        set_cursor();
    }
}

#[inline]
fn flush_ui() {
    // SAFETY: Single-threaded editor runtime; UI flush upcall is live.
    unsafe { flush() }
}

#[inline]
fn wait_for_input(typeahead_change: i32, events: *mut c_void) {
    // SAFETY: Single-threaded editor runtime; `events` multiqueue pointer is live.
    unsafe {
        super::os::reovim_input_get(ptr::null_mut(), 0, -1, typeahead_change, events);
    }
}

pub fn reovim_state_enter(state: &mut VimState) {
    'check: loop {
        let check = run_state_check(state);
        if check == 0 {
            break;
        }
        if check == -1 {
            continue;
        }
        loop {
            let key = loop {
                // vpeekc() moves a typed key into the typeahead buffer and returns NUL while it
                // only partially matches a mapping; read the globals after it so safe_vgetc()
                // runs the 'timeoutlen' wait (and 'showcmd') instead of blocking for a new key.
                let peeked = super::buffer::reovim_vpeekc();
                let globals = StateGlobals::read();
                if peeked != 0 || globals.typeahead_length > 0 {
                    break super::buffer::reovim_safe_vgetc();
                }
                if !main_queue_empty() {
                    flush_ui();
                    break EVENT_KEY;
                }
                if reovim_base::editor_globals::must_redraw() != 0
                    && !globals.wait_return
                    && globals.mode & 0x08 == 0
                {
                    redraw_and_flush_screen();
                }
                flush_ui();
                wait_for_input(globals.typeahead_change, globals.events);
                if super::os::reovim_input_available() == 0 && !main_queue_empty() {
                    break EVENT_KEY;
                }
            };
            if key == EVENT_KEY {
                super::buffer::reovim_check_end_reg_executing(true);
                super::buffer::reovim_may_sync_undo();
            }
            log_key(key);
            let result = run_state_execute(state, key);
            if result == 0 {
                break 'check;
            }
            if result != -1 {
                continue 'check;
            }
        }
    }
}

#[inline]
fn dispatch_event(event: &mut Event) {
    if let Some(handler) = event.handler {
        // SAFETY: `event` was dequeued from the main event queue with valid handler arguments.
        unsafe { handler(event.arguments.as_mut_ptr()) }
    }
}

pub fn reovim_state_handle_k_event() {
    loop {
        let mut event = main_queue_get();
        dispatch_event(&mut event);
        if main_queue_empty() {
            return;
        }
        super::os::reovim_os_breakcheck();
        if super::os::reovim_input_available() != 0 || StateGlobals::read().interrupted {
            return;
        }
    }
}

const fn is_virtual_active(
    virtual_operation: VirtualOp,
    mode: i32,
    flags: u32,
    visual_active: bool,
    visual_mode: i32,
) -> bool {
    if let Some(forced) = virtual_operation.forced() {
        return forced;
    }
    if mode & 0x80 != 0 {
        return true;
    }
    flags == VIRTUAL_ALL
        || (flags & VIRTUAL_BLOCK != 0 && visual_active && visual_mode == 22)
        || (flags & VIRTUAL_INSERT != 0 && mode & 0x10 != 0)
}

pub fn reovim_virtual_active(window: WindowRef) -> bool {
    let globals = StateGlobals::read();
    if let Some(forced) = globals.virtual_operation.forced() {
        return forced;
    }
    if globals.mode & 0x80 != 0 {
        return true;
    }
    // SAFETY: `WindowRef` carries a live `win_T` pointer on the main editor thread.
    let flags = unsafe { virtual_flags(window.as_ptr()) };
    is_virtual_active(
        globals.virtual_operation,
        globals.mode,
        flags,
        globals.visual_active,
        reovim_base::editor_globals::visual_mode(),
    )
}

const fn compute_real_state(
    mode: i32,
    visual_active: bool,
    visual_select: bool,
    finish_operation: bool,
) -> i32 {
    if mode & 1 != 0 {
        if visual_active {
            return if visual_select { 0x40 } else { 0x02 };
        }
        if finish_operation {
            return 0x04;
        }
    }
    mode
}

pub fn reovim_get_real_state() -> i32 {
    let globals = StateGlobals::read();
    compute_real_state(
        globals.mode,
        globals.visual_active,
        globals.visual_select,
        globals.finish_operation,
    )
}

#[derive(Clone, Copy)]
struct ModeFormatInput {
    mode: i32,
    cmd_one_key: bool,
    ins_compl_active: bool,
    ctrl_x_not_defined: bool,
    exmode_active: bool,
    cmd_overstrike: bool,
    visual_active: bool,
    visual_select: bool,
    visual_mode: i32,
    restart_visual_select: i32,
    finish_operation: bool,
    motion_force: i32,
    is_terminal_buf: bool,
    restart_edit: i32,
}

fn format_mode_bytes(out: &mut [u8; 4], input: ModeFormatInput) -> usize {
    let mut index = 0usize;
    let mut push = |byte: u8| {
        if index < 3 {
            out[index] = byte;
            index += 1;
        }
    };
    if input.mode == 0x2001
        || input.mode == 0x3000
        || input.mode == 0x4000
        || (input.mode & 0x08 != 0 && input.cmd_one_key)
    {
        push(b'r');
        if input.mode == 0x3000 {
            push(b'm');
        } else if input.mode & 0x08 != 0 {
            push(b'?');
        }
    } else if input.mode == 0x5000 {
        push(b'!');
    } else if input.mode & 0x10 != 0 {
        if input.mode & 0x200 != 0 {
            push(b'R');
            push(b'v');
        } else {
            push(if input.mode & 0x100 != 0 { b'R' } else { b'i' });
        }
        if input.ins_compl_active {
            push(b'c');
        } else if input.ctrl_x_not_defined {
            push(b'x');
        }
    } else if input.mode & 0x08 != 0 || input.exmode_active {
        push(b'c');
        if input.exmode_active {
            push(b'v');
        }
        if input.mode & 0x08 != 0 && input.cmd_overstrike {
            push(b'r');
        }
    } else if input.mode & 0x80 != 0 {
        push(b't');
    } else if input.visual_active {
        if input.visual_select {
            push((input.visual_mode + 115 - 118) as u8);
        } else {
            push(input.visual_mode as u8);
            if input.restart_visual_select != 0 {
                push(b's');
            }
        }
    } else {
        push(b'n');
        if input.finish_operation {
            push(b'o');
            // C stores `motion_force` even when it is NUL, which ends the string there.
            // The length returned here must agree with that end.
            if input.motion_force != 0 {
                push(input.motion_force as u8);
            }
        } else if input.is_terminal_buf {
            push(b't');
            if input.restart_edit == 73 {
                push(b'T');
            }
        } else if [73, 82, 86].contains(&input.restart_edit) {
            push(b'i');
            push(input.restart_edit as u8);
        }
    }
    out[index] = 0;
    index
}

fn current_mode_bytes() -> ([u8; 4], usize) {
    let globals = StateGlobals::read();
    let mode = globals.mode;
    let input = ModeFormatInput {
        mode,
        cmd_one_key: mode & 0x08 != 0 && command_one_key(),
        ins_compl_active: mode & 0x10 != 0 && super::complete::tail::reovim_ins_compl_active(),
        ctrl_x_not_defined: mode & 0x10 != 0
            && super::complete::tail::reovim_ctrl_x_mode_not_defined_yet(),
        exmode_active: reovim_base::editor_globals::exmode_active(),
        // SAFETY: Single-threaded editor runtime; cmdline state is live.
        cmd_overstrike: mode & 0x08 != 0 && unsafe { command_overstrike() },
        visual_active: globals.visual_active,
        visual_select: globals.visual_select,
        visual_mode: reovim_base::editor_globals::visual_mode(),
        restart_visual_select: reovim_base::editor_globals::restart_visual_select(),
        finish_operation: globals.finish_operation,
        motion_force: reovim_base::editor_globals::motion_force(),
        is_terminal_buf: globals.is_terminal_buf,
        restart_edit: reovim_base::editor_globals::restart_edit(),
    };
    let mut out = [0u8; 4];
    let len = format_mode_bytes(&mut out, input);
    (out, len)
}

/// # Safety
/// `buffer` must point to at least 4 writable bytes for the NUL-terminated mode string.
pub unsafe fn reovim_get_mode(buffer: *mut u8) {
    let (out, len) = current_mode_bytes();
    // SAFETY: Caller guarantees `buffer` has space for `len + 1 <= 4` bytes.
    unsafe {
        ptr::copy_nonoverlapping(out.as_ptr(), buffer, len + 1);
    }
}

fn build_modechanged_pattern(previous: &[u8], current: &[u8]) -> [u8; 8] {
    let mut pattern = [0u8; 8];
    let prev_len = previous.len().min(3);
    let cur_len = current.len().min(3);
    pattern[..prev_len].copy_from_slice(&previous[..prev_len]);
    pattern[prev_len] = b':';
    pattern[prev_len + 1..prev_len + 1 + cur_len].copy_from_slice(&current[..cur_len]);
    pattern
}

fn dispatch_modechanged_if_changed(mode: &[u8; 4], len: usize, buffer: *mut c_void) {
    let current = &mode[..len];
    let mut saved = crate::input::empty_saved_event();
    let previous_mode = reovim_base::editor_globals::last_mode();
    let previous_len = previous_mode.iter().position(|&b| b == 0).unwrap_or(3);
    let previous = &previous_mode[..previous_len];
    if current == previous {
        return;
    }
    // SAFETY: Single-threaded editor runtime; `v:event` and `curbuf` are live; `previous_mode`
    // is NUL-terminated.
    unsafe {
        let mut pattern = build_modechanged_pattern(previous, current);
        let event = reovim_get_v_event(&mut saved);
        reovim_tv_dict_add_str_len(event, c"new_mode".as_ptr().cast(), 8, mode.as_ptr(), -1);
        reovim_tv_dict_add_str_len(
            event,
            c"old_mode".as_ptr().cast(),
            8,
            previous_mode.as_ptr(),
            -1,
        );
        reovim_tv_dict_set_keys_readonly(event);
        apply_event(
            MODE_CHANGED_EVENT,
            pattern.as_mut_ptr(),
            ptr::null_mut(),
            false,
            buffer,
        );
        reovim_base::editor_globals::set_last_mode(current);
        reovim_restore_v_event(event, &mut saved);
    }
}

pub fn reovim_may_trigger_modechanged() {
    let globals = StateGlobals::read();
    // SAFETY: Single-threaded editor runtime; autocmd event table is live.
    if !unsafe { has_event(MODE_CHANGED_EVENT) } || globals.interrupted {
        return;
    }
    let (mode, len) = current_mode_bytes();
    dispatch_modechanged_if_changed(&mode, len, globals.buffer);
}

const fn is_safe_now(
    stuff_empty: bool,
    typeahead_len: i32,
    using_script: i32,
    global_busy: i32,
    debug_mode: bool,
) -> bool {
    stuff_empty && typeahead_len == 0 && using_script == 0 && global_busy == 0 && !debug_mode
}

fn safe_now(typeahead_length: i32) -> bool {
    is_safe_now(
        super::buffer::reovim_stuff_empty(),
        typeahead_length,
        super::reader::reovim_using_script(),
        reovim_base::editor_globals::global_busy(),
        reovim_base::editor_globals::debug_mode(),
    )
}
thread_local! {
    static WAS_SAFE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

pub(crate) fn is_was_safe() -> bool {
    WAS_SAFE.with(core::cell::Cell::get)
}

fn set_was_safe(value: bool) {
    WAS_SAFE.with(|cell| cell.set(value));
}

pub fn reovim_may_trigger_safestate(safe: bool) {
    let globals = StateGlobals::read();
    let is_safe = safe && safe_now(globals.typeahead_length);
    if is_was_safe() != is_safe {
        crate::foundations::state_retired::reovim_state_native_log_safe_transition(is_safe);
    }
    if is_safe {
        // SAFETY: Single-threaded editor runtime; `globals.buffer` is the live current buffer.
        unsafe {
            apply_event(
                SAFE_STATE_EVENT,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                globals.buffer,
            );
        }
    }
    set_was_safe(is_safe);
}
pub fn reovim_state_no_longer_safe(reason: Option<&CStr>) {
    if is_was_safe()
        && let Some(reason) = reason
    {
        // SAFETY: `reason` is a valid NUL-terminated `&CStr`.
        unsafe {
            crate::foundations::state_retired::reovim_state_native_log_safe_reset(
                reason.as_ptr().cast(),
            );
        }
    }
    set_was_safe(false);
}
pub fn reovim_get_was_safe_state() -> bool {
    is_was_safe()
}

/// # Safety
/// `state` must point to a valid `VimState` that outlives the state loop.
pub unsafe fn state_enter(state: *mut VimState) {
    // SAFETY: Caller guarantees `state` is a valid mutable `VimState` pointer.
    reovim_state_enter(unsafe { &mut *state });
}
pub use reovim_may_trigger_modechanged as may_trigger_modechanged;
pub use reovim_state_handle_k_event as state_handle_k_event;

#[cfg(test)]
mod tests {
    use super::{
        ModeFormatInput, VIRTUAL_ALL, VIRTUAL_BLOCK, VIRTUAL_INSERT, VirtualOp,
        build_modechanged_pattern, compute_real_state, format_mode_bytes, is_safe_now,
        is_virtual_active, is_was_safe, set_was_safe,
    };

    fn base_input() -> ModeFormatInput {
        ModeFormatInput {
            mode: 1,
            cmd_one_key: false,
            ins_compl_active: false,
            ctrl_x_not_defined: false,
            exmode_active: false,
            cmd_overstrike: false,
            visual_active: false,
            visual_select: false,
            visual_mode: 0,
            restart_visual_select: 0,
            finish_operation: false,
            motion_force: 0,
            is_terminal_buf: false,
            restart_edit: 0,
        }
    }

    #[test]
    fn was_safe_thread_local_roundtrips() {
        let saved = is_was_safe();
        set_was_safe(false);
        assert!(!is_was_safe());
        set_was_safe(true);
        assert!(is_was_safe());
        set_was_safe(saved);
    }

    #[test]
    fn format_mode_bytes_covers_normal_insert_visual_cmdline_and_prompts() {
        let mut out = [0u8; 4];

        let n = format_mode_bytes(&mut out, base_input());
        assert_eq!(&out[..n], b"n");

        let mut ins = base_input();
        ins.mode = 0x10;
        ins.ins_compl_active = true;
        let n = format_mode_bytes(&mut out, ins);
        assert_eq!(&out[..n], b"ic");

        let mut vrep = base_input();
        vrep.mode = 0x10 | 0x200;
        let n = format_mode_bytes(&mut out, vrep);
        assert_eq!(&out[..n], b"Rv");

        let mut vis = base_input();
        vis.visual_active = true;
        vis.visual_mode = i32::from(b'v');
        let n = format_mode_bytes(&mut out, vis);
        assert_eq!(&out[..n], b"v");

        let mut sel = vis;
        sel.visual_select = true;
        let n = format_mode_bytes(&mut out, sel);
        assert_eq!(&out[..n], b"s");

        let mut cmd = base_input();
        cmd.mode = 0x08;
        cmd.cmd_overstrike = true;
        let n = format_mode_bytes(&mut out, cmd);
        assert_eq!(&out[..n], b"cr");

        let mut pending = base_input();
        pending.finish_operation = true;
        let n = format_mode_bytes(&mut out, pending);
        assert_eq!(&out[..n], b"no");
        pending.motion_force = i32::from(b'V');
        let n = format_mode_bytes(&mut out, pending);
        assert_eq!(&out[..n], b"noV");

        let mut more = base_input();
        more.mode = 0x3000;
        let n = format_mode_bytes(&mut out, more);
        assert_eq!(&out[..n], b"rm");
    }

    #[test]
    fn state_predicates_and_modechanged_pattern_cover_edge_cases() {
        assert!(is_virtual_active(VirtualOp::On, 0, 0, false, 0));
        assert!(!is_virtual_active(
            VirtualOp::Off,
            0x80,
            VIRTUAL_ALL,
            true,
            22
        ));
        assert!(is_virtual_active(VirtualOp::Unset, 0x80, 0, false, 0));
        assert!(is_virtual_active(
            VirtualOp::Unset,
            1,
            VIRTUAL_ALL,
            false,
            0
        ));
        assert!(is_virtual_active(
            VirtualOp::Unset,
            1,
            VIRTUAL_BLOCK,
            true,
            22
        ));
        assert!(!is_virtual_active(
            VirtualOp::Unset,
            1,
            VIRTUAL_BLOCK,
            true,
            b'v' as i32
        ));
        assert!(is_virtual_active(
            VirtualOp::Unset,
            0x10,
            VIRTUAL_INSERT,
            false,
            0
        ));

        assert_eq!(compute_real_state(1, true, false, false), 0x02);
        assert_eq!(compute_real_state(1, true, true, false), 0x40);
        assert_eq!(compute_real_state(1, false, false, true), 0x04);
        assert_eq!(compute_real_state(0x10, true, false, true), 0x10);

        assert!(is_safe_now(true, 0, 0, 0, false));
        assert!(!is_safe_now(false, 0, 0, 0, false));
        assert!(!is_safe_now(true, 1, 0, 0, false));
        assert!(!is_safe_now(true, 0, 1, 0, false));
        assert!(!is_safe_now(true, 0, 0, 1, false));
        assert!(!is_safe_now(true, 0, 0, 0, true));

        assert_eq!(&build_modechanged_pattern(b"n", b"ic"), b"n:ic\0\0\0\0");
        assert_eq!(&build_modechanged_pattern(b"noV", b"Rv"), b"noV:Rv\0\0");
    }
}
