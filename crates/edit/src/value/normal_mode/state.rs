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
    // SAFETY: Single-threaded editor runtime; `storage` outlives `reovim_state_enter` and
    // `_oap_guard` pops the pointer on return or unwind.
    unsafe {
        let _oap_guard = super::CurrentOapGuard::push((&raw mut storage.oa).cast());
        crate::input::state::reovim_state_enter(&raw mut storage.state);
    }
}

fn normal_prepare(s: &mut NormalState) {
    s.ca = Command::empty();
    s.ca.operator = &raw mut s.oa;
    s.ca.operator_count = reovim_base::editor_globals::opcount();
    let finishing = s.oa.operation != OP_NOP;
    // SAFETY: Single-threaded editor runtime; global mode flags, typebuf, and cursor shape
    // callbacks are initialized.
    unsafe {
        if crate::value::normal_mode::host::finish_op().replace(finishing) != finishing {
            crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        }
        crate::value::normal_mode::retired::may_trigger_modechanged();
        s.set_prevcount = !*crate::value::normal_mode::host::finish_op() && s.oa.register == 0;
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
        *crate::value::normal_mode::host::state() = 0x1001; // MODE_NORMAL_BUSY
        if s.toplevel && buffer::reovim_readbuf1_empty() {
            set_vcount_ca(&s.ca, &mut s.set_prevcount);
        }
    }
}

pub fn reovim_normal_cmd(oap: &mut OperatorArguments, toplevel: bool) {
    let mut storage = NormalState::new();
    storage.toplevel = toplevel;
    // SAFETY: `oap` and `storage.oa` are distinct valid `OperatorArguments` values;
    // `storage.state` is a valid `NormalState` header for `normal_execute`.
    unsafe {
        ptr::copy_nonoverlapping(oap, &raw mut storage.oa, 1);
        normal_prepare(&mut storage);
        let key = buffer::reovim_safe_vgetc();
        commands::normal_execute(&raw mut storage.state, key);
        ptr::copy_nonoverlapping(&raw const storage.oa, oap, 1);
    }
}

pub(super) fn check_text_locked(oa: Option<&mut OperatorArguments>) -> bool {
    // SAFETY: Single-threaded editor runtime; textlock state and error reporting are live.
    unsafe {
        if !crate::completion::reovim_text_locked() {
            return false;
        }
        if let Some(op) = oa {
            clearopbeep(op);
        }
        crate::completion::boundary::reovim_text_locked_msg();
        true
    }
}

pub fn reovim_check_text_or_curbuf_locked(mut oa: Option<&mut OperatorArguments>) -> bool {
    if check_text_locked(oa.as_deref_mut()) {
        return true;
    }
    // SAFETY: Single-threaded editor runtime; `curbuf_locked` reads live lock state.
    if !unsafe { crate::completion::reovim_curbuf_locked() } {
        return false;
    }
    if let Some(op) = oa {
        clearop(op);
    }
    true
}
pub(super) use reovim_check_text_or_curbuf_locked as check_text_or_curbuf_locked;

const NV_NCH: u16 = 1;
const NV_NCH_NOP: u16 = 3;
const NV_NCH_ALW: u16 = 5;
const NV_SS: u16 = 16;
const NV_SSS: u16 = 32;
const NV_STS: u16 = 64;

fn normal_need_additional_char(s: &NormalState) -> bool {
    // SAFETY: Single-threaded editor runtime; `s.idx` is a valid index into `NV_CMDS`
    // and `VIsual_active` is a live bool global.
    unsafe {
        let flags = (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags;
        let pending = s.oa.operation != OP_NOP;
        let key = s.ca.character;
        flags & NV_NCH != 0
            && ((flags & NV_NCH_NOP == NV_NCH_NOP && !pending)
                || flags & NV_NCH_ALW == NV_NCH_ALW
                || (key == i32::from(b'q')
                    && !pending
                    && reovim_base::editor_globals::reg_recording() == 0
                    && reovim_base::editor_globals::reg_executing() == 0)
                || ((key == i32::from(b'a') || key == i32::from(b'i'))
                    && (pending || *crate::value::normal_mode::host::visual_active())))
    }
}

fn refresh_index(s: &mut NormalState) {
    s.idx = crate::value::normal_mode::retired::find_normal_command(s.ca.character);
}

fn normal_handle_special_visual_command(s: &mut NormalState) -> bool {
    // SAFETY: Single-threaded editor runtime; `s.idx` is a valid `NV_CMDS` index and
    // `start_selection_keys` is a live global.
    unsafe {
        if reovim_base::editor_globals::km_stopsel()
            && (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags & NV_STS
                != 0
            && reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT == 0
        {
            end_visual_mode();
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
        }
        if *crate::value::normal_mode::host::start_selection_keys() {
            let flags = (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags;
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
}

fn normal_invert_horizontal(s: &mut NormalState) {
    // SAFETY: `host::keys()` points to the 21-element static `KEYS` table.
    let pairs = unsafe {
        [
            (i32::from(b'l'), i32::from(b'h')),
            (i32::from(b'>'), i32::from(b'<')),
            (
                *crate::value::normal_mode::host::keys().add(1),
                *crate::value::normal_mode::host::keys().add(3),
            ),
            (
                *crate::value::normal_mode::host::keys(),
                *crate::value::normal_mode::host::keys().add(2),
            ),
            (
                *crate::value::normal_mode::host::keys().add(19),
                *crate::value::normal_mode::host::keys().add(20),
            ),
        ]
    };
    for (right, left) in pairs {
        if s.ca.character == right {
            s.ca.character = left;
            break;
        }
        if s.ca.character == left {
            s.ca.character = right;
            break;
        }
    }
    refresh_index(s);
}

fn normal_check_stuff_buffer() {
    // SAFETY: Single-threaded editor runtime; typebuf, timestamps, and wait_return are live.
    unsafe {
        if buffer::reovim_stuff_empty() {
            *crate::value::normal_mode::host::did_timestamps() = false;
            if reovim_base::editor_globals::need_check_timestamps() {
                crate::fileio::retired::c_check_timestamps(0);
            }
            if *crate::input::state::state_hf::wait_return() {
                crate::message::reovim_wait_return(0);
            }
        }
    }
}

fn normal_check_interrupt(s: &mut NormalState) {
    // SAFETY: Single-threaded editor runtime; `got_int`, `state`, and `quit_more` are live.
    unsafe {
        if *crate::value::normal_mode::host::got_int() {
            if s.noexmode
                && reovim_base::editor_globals::global_busy() != 0
                && !reovim_base::editor_globals::exmode_active()
                && s.previous_got_int
            {
                reovim_base::editor_globals::set_exmode_active(true);
                *crate::value::normal_mode::host::state() = 1; // MODE_NORMAL
            } else if reovim_base::editor_globals::global_busy() == 0
                || !reovim_base::editor_globals::exmode_active()
            {
                if !*crate::message::host::quit_more() {
                    buffer::reovim_vgetc();
                }
                *crate::value::normal_mode::host::got_int() = false;
            }
            s.previous_got_int = true;
        } else {
            s.previous_got_int = false;
        }
    }
}

fn normal_check_safe_state() {
    // SAFETY: Single-threaded editor runtime; triggers SafeState autocommand if safe.
    unsafe {
        crate::input::state::reovim_may_trigger_safestate(
            !op_pending() && reovim_base::editor_globals::restart_edit() == 0,
        );
    }
}

fn normal_check_folds() {
    // SAFETY: Single-threaded editor runtime; `curwin` and `foldopen_flags` are initialized.
    unsafe {
        crate::fold::finish::reovim_fold_visual();
        if crate::fold::reovim_fold_any(*crate::value::normal_mode::host::current_win()) != 0
            && !buffer::reovim_char_avail()
        {
            crate::fold::reovim_fold_check_close();
            if *crate::value::normal_mode::host::foldopen_flags() & 1_usize as u32 != 0 {
                crate::fold::reovim_fold_open_cursor();
            }
        }
    }
}

fn count_key(s: &mut NormalState, between_digits: bool) {
    // SAFETY: Single-threaded editor runtime; mapping globals and `plain_vgetc` are live.
    unsafe {
        if s.ctrl_w {
            *crate::input::buffer::buffer_hf::no_mapping() += 1;
            *crate::input::buffer::buffer_hf::allow_keys() += 1;
        }
        if between_digits {
            reovim_base::editor_globals::add_no_zero_mapping(1);
        }
        let c = buffer::reovim_plain_vgetc();
        s.c = crate::input::reader::language(c, true);
        if between_digits {
            reovim_base::editor_globals::add_no_zero_mapping(-1);
        }
        if s.ctrl_w {
            *crate::input::buffer::buffer_hf::no_mapping() -= 1;
            *crate::input::buffer::buffer_hf::allow_keys() -= 1;
        }
    }
    s.need_flushbuf |= showcmd::add_to_showcmd(s.c);
}

fn normal_get_command_count(s: &mut NormalState) -> bool {
    // SAFETY: Single-threaded editor runtime; `visual_active`, `visual_select`, `keys`, and
    // `readbuf1` are initialized.
    unsafe {
        if *crate::value::normal_mode::host::visual_active()
            && *crate::value::normal_mode::host::visual_select()
        {
            return false;
        }
        loop {
            let c = s.c;
            let delete = c == *crate::value::normal_mode::host::keys().add(K_DEL)
                || c == *crate::value::normal_mode::host::keys().add(K_KDEL);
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
}

fn normal_need_redraw_mode_message(s: &NormalState) -> bool {
    // SAFETY: Single-threaded editor runtime; cursor, visual, and message globals are live.
    unsafe {
        let pos = cursor();
        let restart = reovim_base::editor_globals::restart_edit() != 0;
        let same_visual_pos = *crate::value::normal_mode::host::visual_active()
            && s.old_pos.line == (*pos).line
            && s.old_pos.col == (*pos).col;
        let mode_overwrites_message = *crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            && reovim_base::editor_globals::msg_silent() == 0
            && (restart || same_visual_pos)
            && (reovim_base::editor_globals::clear_cmdline()
                || reovim_base::editor_globals::redraw_cmdline())
            && (reovim_base::editor_globals::msg_didout()
                || (reovim_base::editor_globals::msg_didany()
                    && reovim_base::editor_globals::msg_scroll() != 0))
            && !*crate::message::host::nowait()
            && crate::value::normal_mode::retired::callbacks::key_typed();
        (mode_overwrites_message
            || (restart
                && !*crate::value::normal_mode::host::visual_active()
                && reovim_base::editor_globals::msg_scroll() != 0
                && reovim_base::editor_globals::emsg_on_display()))
            && s.oa.register == 0
            && s.ca.result & CA_COMMAND_BUSY == 0
            && crate::value::normal_mode::retired::callbacks::stuff_is_empty()
            && crate::value::normal_mode::retired::callbacks::typed()
            && *crate::message::host::error_silent() == 0
            && !*crate::message::host::assert_fails()
            && !reovim_base::editor_globals::did_wait_return()
            && s.oa.operation == OP_NOP
    }
}

fn display_kept_message() {
    // SAFETY: Caller only invokes when `host::kept()` is a non-null NUL-terminated C string.
    unsafe {
        // Display can clear keep_msg. Hold an independent NUL-terminated copy through the call.
        let text = core::ffi::CStr::from_ptr((*crate::message::host::kept()).cast())
            .to_bytes_with_nul()
            .to_vec();
        crate::message::reovim_msg(text.as_ptr(), reovim_base::editor_globals::keep_msg_hl_id());
    }
}

fn normal_redraw_mode_message() {
    // SAFETY: Single-threaded editor runtime; screen, UI, and message globals are initialized.
    unsafe {
        let saved = *crate::value::normal_mode::host::state();
        if reovim_base::editor_globals::restart_edit() != 0 {
            *crate::value::normal_mode::host::state() = 0x10;
        }
        if reovim_base::editor_globals::must_redraw() != 0
            && !(*crate::message::host::kept()).is_null()
            && !reovim_base::editor_globals::emsg_on_display()
        {
            let kept = crate::message::host::kept().replace(ptr::null_mut());
            crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
            *crate::message::host::kept() = kept;
            display_kept_message();
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
        crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        if reovim_base::editor_globals::msg_scroll() != 0
            || reovim_base::editor_globals::emsg_on_display()
        {
            crate::message::reovim_msg_delay(1003, true);
        }
        crate::message::reovim_msg_delay(3003, false);
        *crate::value::normal_mode::host::state() = saved;
        reovim_base::editor_globals::set_msg_scroll(0);
        reovim_base::editor_globals::set_emsg_on_display(false);
    }
}

fn update_normal_cursor() {
    // SAFETY: Single-threaded editor runtime; `curwin` is initialized.
    unsafe {
        crate::cursor::viewport::scroll::reovim_update_topline(
            *crate::value::normal_mode::host::current_win(),
        );
        crate::cursor::viewport::reovim_validate_cursor(
            *crate::value::normal_mode::host::current_win(),
        );
    }
}

fn normal_redraw() {
    // SAFETY: Single-threaded editor runtime; screen, buffer, and message globals are live.
    unsafe {
        update_normal_cursor();
        crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later(false);
        if reovim_base::editor_globals::must_redraw() != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        } else {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
            if reovim_base::editor_globals::redraw_cmdline()
                || reovim_base::editor_globals::clear_cmdline()
                || reovim_base::editor_globals::redraw_mode()
            {
                crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
            }
        }
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::normal_mode::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::LAST_USED) =
            crate::value::window::eval_retired::reovim_buffer_current_time();
        if !(*crate::message::host::kept()).is_null() {
            reovim_base::editor_globals::set_msg_hist_off(true);
            display_kept_message();
            reovim_base::editor_globals::set_msg_hist_off(false);
        }
        if reovim_base::editor_globals::need_fileinfo()
            && !crate::options::reovim_shortmess(i32::from(b'F'))
        {
            crate::value::window::reovim_fileinfo(0, 1, false);
            reovim_base::editor_globals::set_need_fileinfo(false);
        }
        reovim_base::editor_globals::set_emsg_on_display(false);
        *crate::message::host::did_error() = 0;
        reovim_base::editor_globals::set_msg_didany(false);
        crate::message::reovim_may_clear_sb_text();
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    }
}

/// # Safety
/// `state` is the `VimState` header of a live `NormalState`.
pub unsafe fn reovim_normal_check(state: *mut VimState) -> i32 {
    // SAFETY: `state` is the `VimState` header of a live `NormalState` owned by `normal_enter`.
    unsafe {
        let s = &mut *state.cast::<NormalState>();
        normal_check_stuff_buffer();
        normal_check_interrupt(s);
        if *crate::ex_eval::retired::exc::thrown()
            && reovim_base::editor_globals::ex_normal_busy() == 0
        {
            crate::ex_eval::lifecycle::reovim_discard_current_exception();
        }
        if !reovim_base::editor_globals::exmode_active() {
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        *crate::message::host::quit_more() = false;
        crate::input::state::reovim_state_no_longer_safe(ptr::null());
        if reovim_base::editor_globals::skip_redraw()
            || reovim_base::editor_globals::exmode_active()
        {
            reovim_base::editor_globals::set_skip_redraw(false);
            crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
        } else if reovim_base::editor_globals::do_redraw()
            || crate::value::normal_mode::retired::callbacks::stuff_is_empty()
        {
            crate::value::normal_mode::retired::terminal_check_refresh();
            update_normal_cursor();
            crate::value::normal_events::reovim_normal_check_change_events(
                crate::value::normal_mode::host::change_events(),
            );
            normal_check_safe_state();
            let curtab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
                *crate::value::window::host::current_tab(),
            );
            if curtab.read(reovim_state::typed_refs::tab::DIFF_UPDATE) != 0
                || curtab.read(reovim_state::typed_refs::tab::DIFF_INVALID) != 0
            {
                crate::value::normal_mode::retired::callbacks::update_diffs();
                *curtab.field(reovim_state::typed_refs::tab::DIFF_UPDATE) = 0;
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
}
