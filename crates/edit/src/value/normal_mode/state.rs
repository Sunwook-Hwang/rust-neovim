//! Normal-state entry, command preparation and checks before waiting for input.
pub(super) mod commands;
use super::*;
use crate::cursor::mouse::control::{Command, empty_operator_arguments};
use crate::input::{buffer, buffer::OperatorArguments, state::VimState};
use core::mem::{offset_of, size_of};

#[repr(C)]
pub struct NormalState {
    state: VimState,
    command_finished: bool,
    ctrl_w: bool,
    need_flushbuf: bool,
    set_prevcount: bool,
    previous_got_int: bool,
    cmdwin: bool,
    noexmode: bool,
    toplevel: bool,
    oa: OperatorArguments,
    ca: Command,
    mapped_len: i32,
    old_mapped_len: i32,
    idx: i32,
    c: i32,
    old_col: i32,
    old_pos: Position,
}

const _: () = {
    assert!(size_of::<NormalState>() == 232);
    assert!(offset_of!(NormalState, oa) == 24 && offset_of!(NormalState, ca) == 112);
    assert!(offset_of!(NormalState, mapped_len) == 200 && offset_of!(NormalState, old_pos) == 220);
};

impl NormalState {
    fn new() -> Self {
        Self {
            state: VimState {
                check: Some(crate::value::normal_mode::retired::normal_check),
                execute: crate::value::normal_mode::retired::normal_execute,
            },
            command_finished: false,
            ctrl_w: false,
            need_flushbuf: false,
            set_prevcount: false,
            previous_got_int: false,
            cmdwin: false,
            noexmode: false,
            toplevel: false,
            oa: empty_operator_arguments(),
            ca: Command::empty(),
            mapped_len: 0,
            old_mapped_len: 0,
            idx: 0,
            c: 0,
            old_col: 0,
            old_pos: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
        }
    }
}

/// Pure Safe Rust decimal count accumulator for Normal-mode digit prefixes,
/// saturating at Vim's 9-digit cap (`999_999_999`).
pub(super) const fn accumulate_count_digit(count: i32, digit: i32) -> i32 {
    if count > 99_999_999 {
        999_999_999
    } else {
        count * 10 + digit
    }
}

/// Pure Safe Rust combination of an operator count and motion count (`2d3w` -> `6`),
/// saturating at Vim's 9-digit cap (`999_999_999`).
pub(super) const fn combine_operator_count(count: i32, operator_count: i32) -> i32 {
    if operator_count == 0 {
        count
    } else if count == 0 {
        operator_count
    } else if operator_count >= 999_999_999 / count {
        999_999_999
    } else {
        count * operator_count
    }
}

pub fn reovim_normal_enter(cmdwin: bool, noexmode: bool) {
    let mut storage = NormalState::new();
    storage.cmdwin = cmdwin;
    storage.noexmode = noexmode;
    storage.toplevel = (!cmdwin || reovim_base::editor_globals::cmdwin_result() == 0) && !noexmode;
    let _oap_guard = super::CurrentOapGuard::push((&raw mut storage.oa).cast());
    crate::input::state::reovim_state_enter(&mut storage.state);
}

fn finish_op_replace(finishing: bool) -> bool {
    crate::value::normal_mode::retired::callbacks::swap_global(
        &crate::startup::globals_retired::finish_op,
        finishing,
    )
}

fn finish_op_active() -> bool {
    crate::value::normal_mode::retired::callbacks::read_global::<bool, _>(
        &crate::startup::globals_retired::finish_op,
    )
}

fn replace_mode_state(new_state: i32) -> i32 {
    crate::value::normal_mode::retired::callbacks::swap_global(
        &crate::startup::globals_retired::State,
        new_state,
    )
}

fn ui_cursor_shape() {
    // SAFETY: Single-threaded editor runtime; UI cursor shape callbacks are initialized.
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
    }
}

fn ui_flush() {
    // SAFETY: Single-threaded editor runtime; UI flush callback is initialized.
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}

fn screen_update() {
    // SAFETY: Single-threaded editor runtime; screen state is initialized.
    unsafe {
        let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
    }
}

fn screen_redraw_statuslines() {
    // SAFETY: Single-threaded editor runtime; screen state is initialized.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
    }
}

fn screen_show_cursor_info_later(force: bool) {
    // SAFETY: Single-threaded editor runtime; screen state is initialized.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later(force);
    }
}

fn is_text_locked() -> bool {
    // SAFETY: Single-threaded editor runtime; completion lock state is live.
    unsafe { crate::completion::reovim_text_locked() }
}

fn emit_text_locked_msg() {
    // SAFETY: Single-threaded editor runtime; completion error state is live.
    unsafe {
        crate::completion::boundary::reovim_text_locked_msg();
    }
}

fn is_curbuf_locked() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf_locked` reads live lock state.
    unsafe { crate::completion::reovim_curbuf_locked() }
}

fn normal_prepare(s: &mut NormalState) {
    s.ca = Command::empty();
    s.ca.operator = &raw mut s.oa;
    s.ca.operator_count = reovim_base::editor_globals::opcount();
    let finishing = s.oa.operation != OP_NOP;
    if finish_op_replace(finishing) != finishing {
        ui_cursor_shape();
    }
    crate::input::state::reovim_may_trigger_modechanged();
    s.set_prevcount = !finish_op_active() && s.oa.register == 0;
    if s.set_prevcount {
        s.ca.operator_count = 0;
    }
    if s.oa.previous_operator_count > 0 || s.oa.previous_count > 0 {
        s.ca.operator_count = s.oa.previous_operator_count;
        s.ca.count = s.oa.previous_count;
        s.oa.previous_operator_count = 0;
        s.oa.previous_count = 0;
    }
    s.mapped_len = buffer::reovim_typebuf_maplen();
    let _ = replace_mode_state(0x1001); // MODE_NORMAL_BUSY
    if s.toplevel && buffer::reovim_readbuf1_empty() {
        set_vcount_ca(&s.ca, &mut s.set_prevcount);
    }
}

pub fn reovim_normal_cmd(oap: &mut OperatorArguments, toplevel: bool) {
    let mut storage = NormalState::new();
    storage.toplevel = toplevel;
    core::mem::swap(&mut storage.oa, oap);
    normal_prepare(&mut storage);
    let key = buffer::reovim_safe_vgetc();
    // SAFETY: `storage.state` is the `VimState` header of a live `NormalState`.
    unsafe {
        commands::normal_execute(&raw mut storage.state, key);
    }
    core::mem::swap(&mut storage.oa, oap);
}

pub(super) fn check_text_locked(oa: Option<&mut OperatorArguments>) -> bool {
    if !is_text_locked() {
        return false;
    }
    if let Some(op) = oa {
        clearopbeep(op);
    }
    emit_text_locked_msg();
    true
}

pub fn reovim_check_text_or_curbuf_locked(mut oa: Option<&mut OperatorArguments>) -> bool {
    if check_text_locked(oa.as_deref_mut()) {
        return true;
    }
    if !is_curbuf_locked() {
        return false;
    }
    if let Some(op) = oa {
        clearop(op);
    }
    true
}
pub(super) use reovim_check_text_or_curbuf_locked as check_text_or_curbuf_locked;

const NV_CMDS_LEN: usize = 188;
const KEYS_LEN: usize = 21;
const NV_NCH: u16 = 1;
const NV_NCH_NOP: u16 = 3;
const NV_NCH_ALW: u16 = 5;
const NV_SS: u16 = 16;
const NV_SSS: u16 = 32;
const NV_STS: u16 = 64;

fn command_flags(idx: i32) -> u16 {
    if idx < 0 || (idx as usize) >= NV_CMDS_LEN {
        return 0;
    }
    // SAFETY: `idx` is bounds-checked against the static `NV_CMDS_LEN`-element `NV_CMDS` table.
    unsafe { (*crate::value::normal_mode::host::commands().add(idx as usize)).flags }
}

fn keys_table() -> &'static [i32; KEYS_LEN] {
    // SAFETY: `host::keys()` points to the static `KEYS_LEN`-element `KEYS` array.
    unsafe { &*crate::value::normal_mode::host::keys().cast::<[i32; KEYS_LEN]>() }
}

fn start_selection_keys_enabled() -> bool {
    crate::value::normal_mode::retired::callbacks::read_global::<bool, _>(
        &crate::startup::globals_retired::km_startsel,
    )
}

fn needs_additional_char_for(
    flags: u16,
    key: i32,
    pending: bool,
    reg_recording: i32,
    reg_executing: i32,
    visual_active: bool,
) -> bool {
    flags & NV_NCH != 0
        && ((flags & NV_NCH_NOP == NV_NCH_NOP && !pending)
            || flags & NV_NCH_ALW == NV_NCH_ALW
            || (key == i32::from(b'q') && !pending && reg_recording == 0 && reg_executing == 0)
            || ((key == i32::from(b'a') || key == i32::from(b'i')) && (pending || visual_active)))
}

fn normal_need_additional_char(s: &NormalState) -> bool {
    needs_additional_char_for(
        command_flags(s.idx),
        s.ca.character,
        s.oa.operation != OP_NOP,
        reovim_base::editor_globals::reg_recording(),
        reovim_base::editor_globals::reg_executing(),
        crate::value::normal_mode::retired::callbacks::visual_active(),
    )
}

fn refresh_index(s: &mut NormalState) {
    s.idx = crate::value::normal_mode::retired::find_normal_command(s.ca.character);
}

fn normal_handle_special_visual_command(s: &mut NormalState) -> bool {
    if reovim_base::editor_globals::km_stopsel()
        && command_flags(s.idx) & NV_STS != 0
        && reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT == 0
    {
        end_visual_mode();
        crate::value::normal_mode::retired::callbacks::redraw_inverted();
    }
    if start_selection_keys_enabled() {
        let flags = command_flags(s.idx);
        if flags & NV_SS != 0 {
            unshift_special(&mut s.ca);
            refresh_index(s);
            if s.idx < 0 {
                clearopbeep(&mut s.oa);
                return true;
            }
        } else if flags & NV_SSS != 0 {
            reovim_base::editor_globals::set_mod_mask(
                reovim_base::editor_globals::mod_mask() & !MOD_MASK_SHIFT,
            );
        }
    }
    false
}

fn invert_horizontal_key(ch: i32, keys: &[i32; KEYS_LEN]) -> i32 {
    let pairs = [
        (i32::from(b'l'), i32::from(b'h')),
        (i32::from(b'>'), i32::from(b'<')),
        (keys[1], keys[3]),
        (keys[0], keys[2]),
        (keys[19], keys[20]),
    ];
    for (right, left) in pairs {
        if ch == right {
            return left;
        }
        if ch == left {
            return right;
        }
    }
    ch
}

fn normal_invert_horizontal(s: &mut NormalState) {
    s.ca.character = invert_horizontal_key(s.ca.character, keys_table());
    refresh_index(s);
}

fn clear_did_timestamps() {
    crate::value::normal_mode::retired::callbacks::write_global(
        &crate::startup::globals_retired::did_check_timestamps,
        false,
    );
}

fn check_timestamps_now() {
    // SAFETY: Single-threaded editor runtime; fileio timestamp state is initialized.
    unsafe {
        crate::fileio::retired::c_check_timestamps(0);
    }
}

fn wait_return_pending() -> bool {
    // SAFETY: Single-threaded editor runtime; `wait_return` is a live `*mut bool`.
    unsafe { *crate::input::state::state_hf::wait_return() }
}

fn normal_check_stuff_buffer() {
    if !buffer::reovim_stuff_empty() {
        return;
    }
    clear_did_timestamps();
    if reovim_base::editor_globals::need_check_timestamps() {
        check_timestamps_now();
    }
    if wait_return_pending() {
        // SAFETY: Single-threaded editor runtime; message/prompt state is live.
        unsafe {
            crate::message::reovim_wait_return(0);
        }
    }
}

fn got_int_active() -> bool {
    crate::value::normal_mode::retired::callbacks::read_global::<bool, _>(
        &crate::startup::globals_retired::got_int,
    )
}

fn clear_got_int() {
    crate::value::normal_mode::retired::callbacks::write_global(
        &crate::startup::globals_retired::got_int,
        false,
    );
}

fn quit_more_get_or_clear(clear: bool) -> bool {
    // SAFETY: Single-threaded editor runtime; `quit_more` is a live `*mut bool`.
    unsafe {
        if clear {
            crate::message::host::quit_more().replace(false)
        } else {
            *crate::message::host::quit_more()
        }
    }
}

fn normal_check_interrupt(s: &mut NormalState) {
    if !got_int_active() {
        s.previous_got_int = false;
        return;
    }
    if s.noexmode
        && reovim_base::editor_globals::global_busy() != 0
        && !reovim_base::editor_globals::exmode_active()
        && s.previous_got_int
    {
        reovim_base::editor_globals::set_exmode_active(true);
        let _ = replace_mode_state(1); // MODE_NORMAL
    } else if reovim_base::editor_globals::global_busy() == 0
        || !reovim_base::editor_globals::exmode_active()
    {
        if !quit_more_get_or_clear(false) {
            buffer::reovim_vgetc();
        }
        clear_got_int();
    }
    s.previous_got_int = true;
}

fn normal_check_safe_state() {
    crate::input::state::reovim_may_trigger_safestate(
        !op_pending() && reovim_base::editor_globals::restart_edit() == 0,
    );
}

fn fold_any_current_win() -> bool {
    crate::value::normal_mode::retired::callbacks::with_curwin_mut(|w| {
        // SAFETY: Single-threaded editor runtime; `w` is the live current window.
        unsafe { crate::fold::reovim_fold_any(w.as_ptr()) != 0 }
    })
}

fn foldopen_flags_bits() -> u32 {
    crate::value::normal_mode::retired::callbacks::read_global::<u32, _>(
        &crate::startup::globals_retired::fdo_flags,
    )
}

fn normal_check_folds() {
    crate::fold::finish::reovim_fold_visual();
    if fold_any_current_win() && !buffer::reovim_char_avail() {
        crate::fold::reovim_fold_check_close();
        if foldopen_flags_bits() & 1 != 0 {
            crate::fold::reovim_fold_open_cursor();
        }
    }
}

struct CtrlWSuppressionGuard {
    active: bool,
}

fn adjust_mapping_suppression(delta: i32) {
    // SAFETY: Single-threaded editor runtime; `no_mapping` and `allow_keys` are live `*mut i32` slots.
    unsafe {
        *crate::input::buffer::buffer_hf::no_mapping() += delta;
        *crate::input::buffer::buffer_hf::allow_keys() += delta;
    }
}

impl CtrlWSuppressionGuard {
    fn new(active: bool) -> Self {
        if active {
            adjust_mapping_suppression(1);
        }
        Self { active }
    }
}

impl Drop for CtrlWSuppressionGuard {
    fn drop(&mut self) {
        if self.active {
            adjust_mapping_suppression(-1);
        }
    }
}

fn count_key(s: &mut NormalState, between_digits: bool) {
    let _ctrl_w_guard = CtrlWSuppressionGuard::new(s.ctrl_w);
    if between_digits {
        reovim_base::editor_globals::add_no_zero_mapping(1);
    }
    let c = buffer::reovim_plain_vgetc();
    s.c = crate::input::reader::language(c, true);
    if between_digits {
        reovim_base::editor_globals::add_no_zero_mapping(-1);
    }
    drop(_ctrl_w_guard);
    s.need_flushbuf |= showcmd::add_to_showcmd(s.c);
}

fn visual_select_active() -> bool {
    crate::value::normal_mode::retired::callbacks::read_global::<bool, _>(
        &crate::startup::globals_retired::VIsual_select,
    )
}

fn normal_get_command_count(s: &mut NormalState) -> bool {
    if crate::value::normal_mode::retired::callbacks::visual_active() && visual_select_active() {
        return false;
    }
    let keys = keys_table();
    let del_key = keys.get(K_DEL).copied();
    let kdel_key = keys.get(K_KDEL).copied();
    loop {
        let c = s.c;
        let delete = Some(c) == del_key || Some(c) == kdel_key;
        if (i32::from(b'1')..=i32::from(b'9')).contains(&c)
            || (s.ca.count != 0 && c == i32::from(b'0'))
        {
            s.ca.count = accumulate_count_digit(s.ca.count, c - i32::from(b'0'));
        } else if s.ca.count != 0 && delete {
            s.ca.count /= 10;
            showcmd::del_from_showcmd(4);
        } else {
            break;
        }
        if s.toplevel && buffer::reovim_readbuf1_empty() {
            set_vcount_ca(&s.ca, &mut s.set_prevcount);
        }
        count_key(s, true);
    }
    if s.c == 23 && !s.ctrl_w && s.oa.operation == OP_NOP {
        s.ctrl_w = true;
        s.ca.operator_count = s.ca.count;
        s.ca.count = 0;
        count_key(s, false);
        return true;
    }
    false
}

fn msg_nowait_active() -> bool {
    // SAFETY: Single-threaded editor runtime; `nowait` is a live `*mut bool`.
    unsafe { *crate::message::host::nowait() }
}

fn error_silent_count() -> i32 {
    // SAFETY: Single-threaded editor runtime; `error_silent` is a live `*mut i32`.
    unsafe { *crate::message::host::error_silent() }
}

fn assert_fails_active() -> bool {
    // SAFETY: Single-threaded editor runtime; `assert_fails` is a live `*mut bool`.
    unsafe { *crate::message::host::assert_fails() }
}

fn normal_need_redraw_mode_message(s: &NormalState) -> bool {
    let pos = crate::value::normal_mode::retired::callbacks::cursor_pos();
    let visual = crate::value::normal_mode::retired::callbacks::visual_active();
    let restart = reovim_base::editor_globals::restart_edit() != 0;
    let same_visual_pos = visual && s.old_pos.line == pos.line && s.old_pos.col == pos.col;
    let mode_overwrites_message = crate::value::normal_mode::retired::callbacks::showmode_option()
        && reovim_base::editor_globals::msg_silent() == 0
        && (restart || same_visual_pos)
        && (reovim_base::editor_globals::clear_cmdline()
            || reovim_base::editor_globals::redraw_cmdline())
        && (reovim_base::editor_globals::msg_didout()
            || (reovim_base::editor_globals::msg_didany()
                && reovim_base::editor_globals::msg_scroll() != 0))
        && !msg_nowait_active()
        && crate::value::normal_mode::retired::callbacks::key_typed();
    (mode_overwrites_message
        || (restart
            && !visual
            && reovim_base::editor_globals::msg_scroll() != 0
            && reovim_base::editor_globals::emsg_on_display()))
        && s.oa.register == 0
        && s.ca.result & CA_COMMAND_BUSY == 0
        && crate::value::normal_mode::retired::callbacks::stuff_is_empty()
        && crate::value::normal_mode::retired::callbacks::typed()
        && error_silent_count() == 0
        && !assert_fails_active()
        && !reovim_base::editor_globals::did_wait_return()
        && s.oa.operation == OP_NOP
}

fn clone_kept_message() -> Option<Vec<u8>> {
    // SAFETY: Single-threaded editor runtime; `kept()` is either null or a NUL-terminated C string.
    unsafe {
        let ptr = *crate::message::host::kept();
        if ptr.is_null() {
            return None;
        }
        Some(
            core::ffi::CStr::from_ptr(ptr.cast())
                .to_bytes_with_nul()
                .to_vec(),
        )
    }
}

fn swap_kept_message(next: *mut u8) -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `kept()` is a live `*mut *mut u8` slot.
    unsafe { crate::message::host::kept().replace(next) }
}

struct KeptMessageGuard {
    saved: *mut u8,
}

impl KeptMessageGuard {
    fn try_take() -> Option<Self> {
        let saved = swap_kept_message(ptr::null_mut());
        if saved.is_null() {
            None
        } else {
            Some(Self { saved })
        }
    }
}

impl Drop for KeptMessageGuard {
    fn drop(&mut self) {
        if !self.saved.is_null() {
            let _ = swap_kept_message(self.saved);
            self.saved = ptr::null_mut();
        }
    }
}

fn display_kept_message() {
    // Display can clear keep_msg. Hold an independent NUL-terminated copy through the call.
    if let Some(text) = clone_kept_message() {
        let cstr = core::ffi::CStr::from_bytes_with_nul(&text).unwrap_or(c"");
        let _ = crate::value::normal_mode::retired::callbacks::show_message(
            cstr,
            reovim_base::editor_globals::keep_msg_hl_id(),
        );
    }
}

fn normal_redraw_mode_message() {
    let saved_state =
        (reovim_base::editor_globals::restart_edit() != 0).then(|| replace_mode_state(0x10));
    if reovim_base::editor_globals::must_redraw() != 0
        && !reovim_base::editor_globals::emsg_on_display()
        && let Some(guard) = KeptMessageGuard::try_take()
    {
        crate::value::normal_mode::retired::callbacks::set_cursor();
        screen_update();
        drop(guard);
        display_kept_message();
    }
    crate::value::normal_mode::retired::callbacks::set_cursor();
    ui_cursor_shape();
    ui_flush();
    if reovim_base::editor_globals::msg_scroll() != 0
        || reovim_base::editor_globals::emsg_on_display()
    {
        // SAFETY: Single-threaded editor runtime; message state is live.
        unsafe {
            crate::message::reovim_msg_delay(1003, true);
        }
    }
    // SAFETY: Single-threaded editor runtime; message state is live.
    unsafe {
        crate::message::reovim_msg_delay(3003, false);
    }
    if let Some(prev) = saved_state {
        let _ = replace_mode_state(prev);
    }
    reovim_base::editor_globals::set_msg_scroll(0);
    reovim_base::editor_globals::set_emsg_on_display(false);
}

fn validate_current_cursor() {
    crate::value::normal_mode::retired::callbacks::with_curwin_mut(|w| {
        // SAFETY: Single-threaded editor runtime; `w` is the live current window.
        unsafe {
            crate::cursor::viewport::reovim_validate_cursor(w.as_ptr());
        }
    });
}

fn update_normal_cursor() {
    crate::value::normal_mode::retired::callbacks::topline();
    validate_current_cursor();
}

fn shortmess_has(flag: u8) -> bool {
    // SAFETY: Single-threaded editor runtime; `'shortmess'` option state is initialized.
    unsafe { crate::options::reovim_shortmess(i32::from(flag)) }
}

fn clear_did_error() {
    // SAFETY: Single-threaded editor runtime; `did_error` is a live `*mut i32`.
    unsafe {
        *crate::message::host::did_error() = 0;
    }
}

fn normal_redraw() {
    update_normal_cursor();
    screen_show_cursor_info_later(false);
    if reovim_base::editor_globals::must_redraw() != 0 {
        screen_update();
    } else {
        screen_redraw_statuslines();
        if reovim_base::editor_globals::redraw_cmdline()
            || reovim_base::editor_globals::clear_cmdline()
            || reovim_base::editor_globals::redraw_mode()
        {
            let _ = crate::value::normal_mode::retired::callbacks::show_mode();
        }
    }
    let now = crate::value::window::eval_retired::reovim_buffer_current_time();
    crate::value::normal_mode::retired::callbacks::with_curbuf_mut(|b| {
        b.write(reovim_state::typed_refs::buf::LAST_USED, now);
    });
    if let Some(text) = clone_kept_message() {
        reovim_base::editor_globals::set_msg_hist_off(true);
        let cstr = core::ffi::CStr::from_bytes_with_nul(&text).unwrap_or(c"");
        let _ = crate::value::normal_mode::retired::callbacks::show_message(
            cstr,
            reovim_base::editor_globals::keep_msg_hl_id(),
        );
        reovim_base::editor_globals::set_msg_hist_off(false);
    }
    if reovim_base::editor_globals::need_fileinfo() && !shortmess_has(b'F') {
        // SAFETY: Single-threaded editor runtime; `curbuf` and message state are live.
        unsafe {
            crate::value::window::reovim_fileinfo(0, 1, false);
        }
        reovim_base::editor_globals::set_need_fileinfo(false);
    }
    reovim_base::editor_globals::set_emsg_on_display(false);
    clear_did_error();
    reovim_base::editor_globals::set_msg_didany(false);
    // SAFETY: Single-threaded editor runtime; status/message state is live.
    unsafe {
        crate::message::reovim_may_clear_sb_text();
    }
    crate::value::normal_mode::retired::callbacks::set_cursor();
}

fn exception_thrown() -> bool {
    // SAFETY: Single-threaded editor runtime; exception state global is live.
    unsafe { *crate::ex_eval::retired::exc::thrown() }
}

fn terminal_check_refresh() {
    // SAFETY: Single-threaded editor runtime; terminal UI refresh callback is live.
    unsafe {
        crate::value::normal_mode::retired::terminal_check_refresh();
    }
}

fn check_change_events() {
    // SAFETY: Single-threaded editor runtime; `change_events()` is a live static `NormalEvents`.
    let events = unsafe { &*crate::value::normal_mode::host::change_events() };
    crate::value::normal_events::reovim_normal_check_change_events(events);
}

fn with_curtab_mut<R>(f: impl FnOnce(&mut reovim_state::typed_refs::LiveTabpageMut<'_>) -> R) -> R {
    // SAFETY: Single-threaded editor runtime; `current_tab()` points to a live mutable `tabpage_T`.
    let mut live = unsafe {
        reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
            *crate::value::window::host::current_tab(),
        )
        .as_live_mut()
    };
    f(&mut live)
}

fn normal_check_inner(s: &mut NormalState) -> i32 {
    normal_check_stuff_buffer();
    normal_check_interrupt(s);
    if exception_thrown() && reovim_base::editor_globals::ex_normal_busy() == 0 {
        crate::ex_eval::lifecycle::reovim_discard_current_exception();
    }
    if !reovim_base::editor_globals::exmode_active() {
        reovim_base::editor_globals::set_msg_scroll(0);
    }
    let _ = quit_more_get_or_clear(true);
    crate::input::state::reovim_state_no_longer_safe(None);
    if reovim_base::editor_globals::skip_redraw() || reovim_base::editor_globals::exmode_active() {
        reovim_base::editor_globals::set_skip_redraw(false);
        crate::value::normal_mode::retired::callbacks::set_cursor();
    } else if reovim_base::editor_globals::do_redraw()
        || crate::value::normal_mode::retired::callbacks::stuff_is_empty()
    {
        terminal_check_refresh();
        update_normal_cursor();
        check_change_events();
        normal_check_safe_state();
        let needs_diff_update = with_curtab_mut(|curtab| {
            curtab.read(reovim_state::typed_refs::tab::DIFF_UPDATE) != 0
                || curtab.read(reovim_state::typed_refs::tab::DIFF_INVALID) != 0
        });
        if needs_diff_update {
            crate::value::normal_mode::retired::callbacks::update_diffs();
            with_curtab_mut(|curtab| {
                curtab.write(reovim_state::typed_refs::tab::DIFF_UPDATE, 0);
            });
        }
        if reovim_base::editor_globals::diff_need_scrollbind() {
            scrollbind::check_scrollbind(0, 0);
            reovim_base::editor_globals::set_diff_need_scrollbind(false);
        }
        normal_check_folds();
        normal_redraw();
        reovim_base::editor_globals::set_do_redraw(false);
        crate::value::normal_mode::retired::callbacks::finish_startup_timing();
        crate::value::window::reovim_may_make_initial_scroll_size_snapshot();
    }
    reovim_base::editor_globals::set_may_garbage_collect(!s.cmdwin && !s.noexmode);
    crate::cursor::viewport::reovim_update_curswant();
    if reovim_base::editor_globals::exmode_active() {
        if s.noexmode {
            return 0;
        }
        crate::value::normal_mode::retired::do_exmode();
        return -1;
    }
    if s.cmdwin && reovim_base::editor_globals::cmdwin_result() != 0 {
        return 0;
    }
    normal_prepare(s);
    1
}

/// # Safety
/// `state` is the `VimState` header of a live `NormalState`.
pub unsafe fn reovim_normal_check(state: *mut VimState) -> i32 {
    // SAFETY: `state` is the `VimState` header of a live `NormalState` owned by `reovim_normal_enter`.
    let s = unsafe { &mut *state.cast::<NormalState>() };
    normal_check_inner(s)
}

#[cfg(test)]
mod state_safe_tests {
    use super::{
        KEYS_LEN, NV_NCH, NV_NCH_ALW, NV_NCH_NOP, invert_horizontal_key, needs_additional_char_for,
    };

    #[test]
    fn additional_char_predicate_handles_flags_and_pending_states() {
        assert!(!needs_additional_char_for(
            0,
            b'q' as i32,
            false,
            0,
            0,
            false
        ));
        assert!(needs_additional_char_for(
            NV_NCH_NOP,
            b'r' as i32,
            false,
            0,
            0,
            false
        ));
        assert!(!needs_additional_char_for(
            NV_NCH_NOP,
            b'r' as i32,
            true,
            0,
            0,
            false
        ));
        assert!(needs_additional_char_for(
            NV_NCH_ALW,
            b'f' as i32,
            true,
            0,
            0,
            false
        ));
        assert!(needs_additional_char_for(
            NV_NCH,
            b'q' as i32,
            false,
            0,
            0,
            false
        ));
        assert!(!needs_additional_char_for(
            NV_NCH,
            b'q' as i32,
            false,
            b'a' as i32,
            0,
            false
        ));
        assert!(needs_additional_char_for(
            NV_NCH,
            b'a' as i32,
            false,
            0,
            0,
            true
        ));
        assert!(!needs_additional_char_for(
            NV_NCH,
            b'a' as i32,
            false,
            0,
            0,
            false
        ));
    }

    #[test]
    fn invert_horizontal_key_swaps_ascii_and_special_pairs() {
        let mut keys = [0i32; KEYS_LEN];
        keys[0] = 1000;
        keys[1] = 1001;
        keys[2] = 1002;
        keys[3] = 1003;
        keys[19] = 1019;
        keys[20] = 1020;

        assert_eq!(invert_horizontal_key(b'l' as i32, &keys), b'h' as i32);
        assert_eq!(invert_horizontal_key(b'h' as i32, &keys), b'l' as i32);
        assert_eq!(invert_horizontal_key(b'<' as i32, &keys), b'>' as i32);
        assert_eq!(invert_horizontal_key(1001, &keys), 1003);
        assert_eq!(invert_horizontal_key(1002, &keys), 1000);
        assert_eq!(invert_horizontal_key(1020, &keys), 1019);
        assert_eq!(invert_horizontal_key(b'j' as i32, &keys), b'j' as i32);
    }
}
