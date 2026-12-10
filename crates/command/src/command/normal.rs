//! Ex Normal execution, saved typeahead and debugger state on Native-owned storage.
use super::{
    arguments::check_nextcmd_offset,
    ex_docmd_retired::normal_native as native,
    filename::filename_error_cstr,
    lifecycle::reovim_cmd_expression_locked,
    lines::{Getter, reovim_cmd_getline_cookie, reovim_cmd_getline_equal},
    operations::Operator,
    ranges::Exarg,
};
use crate::ex_eval::retired::{exc as ex_exc, life as ex_life};
use crate::{
    allocation::reovim_xfree,
    message::{FormatArg, emsg_cstr, smsg_fmt},
    os_shell::utfc_ptr2len,
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw_later,
    value::abi_types::SavedTypeahead,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use native::id;
use reovim_state::typed_refs::{LiveExarg, buf, exarg, win};

/// Pure Safe Rust escaper for `:normal` arguments: when a multibyte sequence contains a
/// continuation byte equal to `special` (`K_SPECIAL`), inserts `[esc1, esc2]` after it.
/// Returns `None` when no escaping is needed (zero-allocation fast path), or `Some(buf)`
/// containing a NUL-terminated escaped copy.
pub(crate) fn escape_normal_arg(
    bytes: &[u8],
    special: u8,
    esc1: u8,
    esc2: u8,
    char_len: impl Fn(&[u8]) -> usize,
) -> Option<Vec<u8>> {
    let mut extra = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let step = char_len(&bytes[i..]).clamp(1, bytes.len() - i);
        for &b in &bytes[i + 1..i + step] {
            if b == special {
                extra += 2;
            }
        }
        i += step;
    }
    if extra == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() + extra + 1);
    let mut i = 0usize;
    while i < bytes.len() {
        let step = char_len(&bytes[i..]).clamp(1, bytes.len() - i);
        out.push(bytes[i]);
        for &b in &bytes[i + 1..i + step] {
            out.push(b);
            if b == special {
                out.push(esc1);
                out.push(esc2);
            }
        }
        i += step;
    }
    out.push(0);
    Some(out)
}

/// Pure Safe Rust formatter for `"E605: Exception not caught: <val>\0"`, bounded to `max_bytes`
/// (excluding trailing NUL) to match `IObuff` truncation.
pub(crate) fn format_uncaught_exception(val: &[u8], max_bytes: usize) -> Vec<u8> {
    const PREFIX: &[u8] = b"E605: Exception not caught: ";
    let mut out = Vec::with_capacity((PREFIX.len() + val.len()).min(max_bytes) + 1);
    let prefix_take = PREFIX.len().min(max_bytes);
    out.extend_from_slice(&PREFIX[..prefix_take]);
    let val_take = val.len().min(max_bytes - out.len());
    out.extend_from_slice(&val[..val_take]);
    out.push(0);
    out
}

/// Resolves the register byte for `:@` (defaults to `b'@'` when empty).
pub(crate) fn resolve_at_register(arg: &[u8]) -> i32 {
    i32::from(arg.first().copied().filter(|&b| b != 0).unwrap_or(b'@'))
}

/// Returns whether a `cpoptions` byte slice contains `flag`.
pub(crate) fn cpoptions_has_flag(cpo: &[u8], flag: u8) -> bool {
    cpo.contains(&flag)
}

/// Parsed `:wincmd` argument in Safe Rust.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WincmdParse {
    /// `g` or `<C-G>` without a following command byte.
    MissingSubcommand,
    Parsed {
        cmd: i32,
        extra: i32,
        nextcmd_offset: Option<usize>,
        trailing_invalid: bool,
    },
}

/// Parses a `:wincmd` argument slice without raw pointer arithmetic.
pub(crate) fn parse_wincmd_arg(arg: &[u8]) -> WincmdParse {
    let first = arg.first().copied().unwrap_or(0);
    let (extra, rest_offset) = if matches!(first, b'g' | 7) {
        let Some(&second) = arg.get(1).filter(|&&b| b != 0) else {
            return WincmdParse::MissingSubcommand;
        };
        (i32::from(second), 2)
    } else {
        (0, 1.min(arg.len()))
    };
    let rest = &arg[rest_offset..];
    let nextcmd_offset = check_nextcmd_offset(rest).map(|off| rest_offset + off);
    let trimmed_start = rest
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(rest.len());
    let trailing_invalid =
        !matches!(rest.get(trimmed_start), None | Some(b'"')) && nextcmd_offset.is_none();
    WincmdParse::Parsed {
        cmd: i32::from(first as i8),
        extra,
        nextcmd_offset,
        trailing_invalid,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProfileCmdKind {
    Else,
    TryOrCatch,
    Finally,
    EndBlock,
    Other,
}

impl ProfileCmdKind {
    fn from_cmdidx(cmdidx: i32) -> Self {
        if cmdidx == id(11) {
            Self::Else
        } else if cmdidx == id(14) || cmdidx == id(15) {
            Self::TryOrCatch
        } else if cmdidx == id(17) {
            Self::Finally
        } else if (18..22).any(|i| cmdidx == id(i)) {
            Self::EndBlock
        } else {
            Self::Other
        }
    }
}

/// Pure Safe Rust predicate deciding whether an Ex command line should be profiled given
/// the current `ConditionalStack` and exception-aborting state.
pub(crate) fn should_profile_command(
    cmdidx: i32,
    ex_skip: bool,
    cstack: &crate::ex_eval::cleanup::ConditionalStack,
    exc_aborting: bool,
) -> bool {
    let index = cstack.index;
    let flag_at = |i: i32| {
        usize::try_from(i)
            .ok()
            .and_then(|u| cstack.flags.get(u))
            .copied()
            .unwrap_or(0)
    };
    let outer_active = !ex_skip || index == 0 || (index > 0 && (flag_at(index - 1) & id(10)) != 0);
    if !outer_active {
        return false;
    }
    let skip = match ProfileCmdKind::from_cmdidx(cmdidx) {
        ProfileCmdKind::Else => {
            !exc_aborting
                && !(index >= 0 && (flag_at(index) & id(12)) != 0 && (flag_at(index) & id(13)) == 0)
        }
        ProfileCmdKind::TryOrCatch => {
            exc_aborting || !(index >= 0 && (flag_at(index) & (id(10) | id(16))) == 0)
        }
        ProfileCmdKind::Finally => false,
        ProfileCmdKind::EndBlock => exc_aborting,
        ProfileCmdKind::Other => ex_skip,
    };
    !skip
}

#[inline]
fn current_cursor_line() -> i32 {
    crate::value::window::host::curwin_live()
        .expect("curwin is non-null")
        .read(win::CURSOR)
        .line
}

#[inline]
fn set_cursor_position(line: i32, reset_col: bool) -> *mut c_void {
    let mut cw = crate::value::window::host::curwin_live_mut().expect("curwin is non-null");
    let mut pos = cw.read(win::CURSOR);
    pos.line = line;
    if reset_col {
        pos.col = 0;
    }
    cw.write(win::CURSOR, pos);
    cw.as_ptr()
}
#[repr(C)]
pub struct SavedState {
    pub scroll: i32,
    pub restart: i32,
    pub did_out: bool,
    pub state: i32,
    pub finish: bool,
    pub count: i32,
    pub register: i32,
    pub pending_register: bool,
    pub typeahead: SavedTypeahead,
}

impl Default for SavedState {
    fn default() -> Self {
        let empty_input_buf = || crate::value::abi_types::InputBuffer {
            first: crate::value::abi_types::InputBlock {
                next: ptr::null_mut(),
                length: 0,
                string: [0],
            },
            current: ptr::null_mut(),
            index: 0,
            space: 0,
            create_block: false,
        };
        Self {
            scroll: 0,
            restart: 0,
            did_out: false,
            state: 0,
            finish: false,
            count: 0,
            register: 0,
            pending_register: false,
            typeahead: SavedTypeahead {
                type_buffer: crate::value::abi_types::TypeBuffer {
                    bytes: ptr::null_mut(),
                    noremap: ptr::null_mut(),
                    capacity: 0,
                    offset: 0,
                    length: 0,
                    mapped: 0,
                    silent: 0,
                    no_abbreviation: 0,
                    changed: 0,
                },
                valid: false,
                old_character: 0,
                old_modifiers: 0,
                read_one: empty_input_buf(),
                read_two: empty_input_buf(),
                input: crate::options::OptionString {
                    data: ptr::null_mut(),
                    size: 0,
                },
            },
        }
    }
}
#[repr(C)]
pub struct DebugState {
    pub try_level: i32,
    pub force_abort: i32,
    pub caught: *mut c_void,
    pub exception: *mut u8,
    pub throwpoint: *mut u8,
    pub errors: i32,
    pub interrupted: i32,
    pub thrown: bool,
    pub rethrow: i32,
    pub check_stack: i32,
    pub current: *mut c_void,
}

impl Default for DebugState {
    fn default() -> Self {
        Self {
            try_level: 0,
            force_abort: 0,
            caught: ptr::null_mut(),
            exception: ptr::null_mut(),
            throwpoint: ptr::null_mut(),
            errors: 0,
            interrupted: 0,
            thrown: false,
            rethrow: 0,
            check_stack: 0,
            current: ptr::null_mut(),
        }
    }
}
pub(crate) extern "C" fn reovim_save_current_state(saved: *mut SavedState) -> bool {
    // SAFETY: `saved` is aligned storage; active editor globals are initialized on the main thread.
    unsafe {
        ptr::addr_of_mut!((*saved).scroll).write(reovim_base::editor_globals::msg_scroll());
        ptr::addr_of_mut!((*saved).restart).write(reovim_base::editor_globals::restart_edit());
        ptr::addr_of_mut!((*saved).did_out).write(reovim_base::editor_globals::msg_didout());
        ptr::addr_of_mut!((*saved).state).write(*native::state());
        ptr::addr_of_mut!((*saved).finish).write(reovim_base::editor_globals::finish_op());
        ptr::addr_of_mut!((*saved).count).write(reovim_base::editor_globals::opcount());
        ptr::addr_of_mut!((*saved).register).write(reovim_base::editor_globals::reg_executing());
        ptr::addr_of_mut!((*saved).pending_register)
            .write(reovim_base::editor_globals::pending_end_reg_executing() != 0);
        reovim_base::editor_globals::set_msg_scroll(0);
        reovim_base::editor_globals::set_restart_edit(0);
        native::save_typeahead(ptr::addr_of_mut!((*saved).typeahead));
        (*saved).typeahead.valid
    }
}
pub(crate) extern "C" fn reovim_restore_current_state(saved: *mut SavedState) {
    // SAFETY: `saved` came from `reovim_save_current_state` on the editor main thread.
    unsafe {
        let saved = &mut *saved;
        native::restore_typeahead(&raw mut saved.typeahead);
        reovim_base::editor_globals::set_msg_scroll(saved.scroll);
        if reovim_base::editor_globals::force_restart_edit() != 0 {
            reovim_base::editor_globals::set_force_restart_edit(0);
        } else {
            reovim_base::editor_globals::set_restart_edit(saved.restart);
        }
        reovim_base::editor_globals::set_finish_op(saved.finish);
        reovim_base::editor_globals::set_opcount(saved.count);
        reovim_base::editor_globals::set_reg_executing(saved.register);
        reovim_base::editor_globals::set_pending_end_reg_executing(i32::from(
            saved.pending_register,
        ));
        reovim_base::editor_globals::set_msg_didout(
            reovim_base::editor_globals::msg_didout() | saved.did_out,
        );
        *native::state() = saved.state;
        super::ex_docmd_retired::ui_cursor_shape();
    }
}
/// # Safety
/// Debugger state stores each active global; Native variable setters transfer borrowed values as before.
pub unsafe extern "C" fn reovim_save_debug(saved: *mut DebugState) {
    // SAFETY: `saved` points to valid `DebugState` storage and main-thread debug globals are live.
    unsafe {
        ptr::addr_of_mut!((*saved).try_level).write(reovim_base::editor_globals::trylevel());
        reovim_base::editor_globals::set_trylevel(0);
        ptr::addr_of_mut!((*saved).force_abort)
            .write(i32::from(reovim_base::editor_globals::force_abort()));
        reovim_base::editor_globals::set_force_abort(false);
        ptr::addr_of_mut!((*saved).caught).write((*ex_life::caught()).cast());
        *ex_life::caught() = ptr::null_mut();
        ptr::addr_of_mut!((*saved).exception)
            .write(super::ex_docmd_retired::v_exception(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).throwpoint)
            .write(super::ex_docmd_retired::v_throwpoint(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).errors).write(reovim_base::editor_globals::did_emsg());
        reovim_base::editor_globals::set_did_emsg(0);
        ptr::addr_of_mut!((*saved).interrupted)
            .write(i32::from(reovim_base::editor_globals::got_int()));
        reovim_base::editor_globals::set_got_int(false);
        ptr::addr_of_mut!((*saved).thrown).write(reovim_base::editor_globals::did_throw());
        reovim_base::editor_globals::set_did_throw(false);
        ptr::addr_of_mut!((*saved).rethrow)
            .write(i32::from(reovim_base::editor_globals::need_rethrow()));
        reovim_base::editor_globals::set_need_rethrow(false);
        ptr::addr_of_mut!((*saved).check_stack)
            .write(i32::from(reovim_base::editor_globals::check_cstack()));
        reovim_base::editor_globals::set_check_cstack(false);
        ptr::addr_of_mut!((*saved).current).write(*ex_exc::current());
        *ex_exc::current() = ptr::null_mut();
    }
}
/// # Safety
/// Debugger storage follows the original struct dbg_stuff layout and matching save lifetime.
pub unsafe extern "C" fn reovim_restore_debug(saved: *mut DebugState) {
    // SAFETY: `saved` came from `reovim_save_debug` on the editor main thread.
    unsafe {
        let saved = &*saved;
        reovim_base::editor_globals::set_suppress_errthrow(false);
        reovim_base::editor_globals::set_trylevel(saved.try_level);
        reovim_base::editor_globals::set_force_abort(saved.force_abort != 0);
        *ex_life::caught() = saved.caught.cast();
        super::ex_docmd_retired::v_exception(saved.exception);
        super::ex_docmd_retired::v_throwpoint(saved.throwpoint);
        reovim_base::editor_globals::set_did_emsg(saved.errors);
        reovim_base::editor_globals::set_got_int(saved.interrupted != 0);
        reovim_base::editor_globals::set_did_throw(saved.thrown);
        reovim_base::editor_globals::set_need_rethrow(saved.rethrow != 0);
        reovim_base::editor_globals::set_check_cstack(saved.check_stack != 0);
        *ex_exc::current() = saved.current;
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_at(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let ex = LiveExarg::from_raw(e.cast()).expect("Exarg pointer is non-null");
        let old_len = (*native::type_buffer()).length;
        let wp = set_cursor_position(ex.read(exarg::LAST_LINE), false);
        crate::value::window::host::check_cursor_col(wp);
        let register = resolve_at_register(ex.read_cstr_bytes(exarg::ARGUMENT));
        let cpo_ptr = *crate::command::ex_docmd_retired::filename_native::cpoptions();
        let cpo_bytes = if cpo_ptr.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(cpo_ptr.cast()).to_bytes()
        };
        let option = cpoptions_has_flag(cpo_bytes, id(0) as u8);
        if super::ex_docmd_retired::do_execreg(register, 1, i32::from(option), 1) == 0 {
            super::ex_docmd_retired::beep_flush();
            return;
        }
        let old = reovim_base::editor_globals::exec_from_reg();
        reovim_base::editor_globals::set_exec_from_reg(true);
        loop {
            if super::ex_docmd_retired::stuff_empty() && (*native::type_buffer()).length <= old_len
            {
                break;
            }
            super::services::command(ptr::null_mut(), native::ex_getter(), ptr::null_mut(), id(1));
        }
        reovim_base::editor_globals::set_exec_from_reg(old);
    }
}
/// # Safety
/// Operator storage is initialized including Native padding; every Normal service may update typeahead/interrupt.
pub unsafe extern "C-unwind" fn reovim_execute_normal(typed: bool, peek: bool) {
    // SAFETY: Main-thread typeahead and interrupt globals are initialized.
    unsafe {
        let mut op = Operator::default();
        reovim_base::editor_globals::set_finish_op(false);
        loop {
            let available = !super::ex_docmd_retired::stuff_empty()
                || ((typed || super::ex_docmd_retired::typebuf_typed() == 0)
                    && (*native::type_buffer()).length > 0)
                || (peek && {
                    let c = super::ex_docmd_retired::vpeekc();
                    c != 0 && c != 3
                });
            if !available || reovim_base::editor_globals::got_int() {
                break;
            }
            super::ex_docmd_retired::update_topline_cursor();
            super::ex_docmd_retired::normal_cmd(&raw mut op, true);
        }
    }
}
/// # Safety
/// Command is terminated and Native typeahead owns its inserted copy.
pub unsafe extern "C-unwind" fn reovim_execute_normal_command(
    cmd: *mut u8,
    remap: i32,
    silent: bool,
) {
    // SAFETY: `cmd` is a NUL-terminated key sequence on the editor main thread.
    unsafe {
        super::ex_docmd_retired::ins_typebuf(cmd, remap, 0, true, silent);
        reovim_execute_normal(false, false);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_normal(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let in_terminal = crate::value::window::host::curbuf_live()
            .is_some_and(|b| !b.read(buf::TERMINAL).is_null());
        if in_terminal && *native::state() & id(2) != 0 {
            emsg_cstr(c"Can't re-enter normal mode from terminal mode");
            return;
        }
        if reovim_cmd_expression_locked() {
            emsg_cstr(filename_error_cstr(14));
            return;
        }
        if i64::from(reovim_base::editor_globals::ex_normal_busy()) >= *native::maximum_depth() {
            emsg_cstr(filename_error_cstr(15));
            return;
        }
        let ex = &mut *e;
        let arg_bytes = if ex.arg.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(ex.arg.cast()).to_bytes()
        };
        let mut escaped_arg =
            escape_normal_arg(arg_bytes, id(3) as u8, id(4) as u8, id(5) as u8, |tail| {
                // `arg_bytes` is a prefix of a NUL-terminated C string, so every `tail` slice
                // remains NUL-terminated for `utfc_ptr2len`.
                utfc_ptr2len(tail.as_ptr()) as usize
            });
        reovim_base::editor_globals::add_ex_normal_busy(1);
        let mut saved = SavedState::default();
        if reovim_save_current_state(&raw mut saved) {
            let remap = if ex.forceit != 0 { id(6) } else { id(7) };
            loop {
                if ex.addr_count != 0 {
                    let wp = set_cursor_position(ex.line1, true);
                    ex.line1 += 1;
                    super::ex_docmd_retired::check_cursor_moved(wp);
                }
                let cmd_ptr = escaped_arg.as_mut().map_or(ex.arg, Vec::as_mut_ptr);
                reovim_execute_normal_command(cmd_ptr, remap, false);
                if ex.addr_count <= 0
                    || ex.line1 > ex.line2
                    || reovim_base::editor_globals::got_int()
                {
                    break;
                }
            }
        }
        super::ex_docmd_retired::update_topline_cursor();
        reovim_restore_current_state(&raw mut saved);
        reovim_base::editor_globals::add_ex_normal_busy(-1);
        super::ex_docmd_retired::setmouse();
        super::ex_docmd_retired::ui_cursor_shape();
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_wincmd(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let ex = &mut *e;
        let arg_ptr = ex.arg;
        let arg_bytes = if arg_ptr.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(arg_ptr.cast()).to_bytes()
        };
        match parse_wincmd_arg(arg_bytes) {
            WincmdParse::MissingSubcommand => {
                emsg_cstr(filename_error_cstr(13));
            }
            WincmdParse::Parsed {
                cmd,
                extra,
                nextcmd_offset,
                trailing_invalid,
            } => {
                ex.nextcmd = nextcmd_offset.map_or(ptr::null_mut(), |off| arg_ptr.add(off));
                if trailing_invalid {
                    emsg_cstr(filename_error_cstr(13));
                } else if ex.skip == 0 {
                    reovim_base::editor_globals::set_postponed_split_flags(
                        *native::modifier_split(),
                    );
                    reovim_base::editor_globals::set_postponed_split_tab(*native::modifier_tab());
                    super::ex_docmd_retired::do_window(
                        cmd,
                        if ex.addr_count > 0 { ex.line2 } else { 0 },
                        extra,
                    );
                    reovim_base::editor_globals::set_postponed_split_flags(0);
                    reovim_base::editor_globals::set_postponed_split_tab(0);
                }
            }
        }
    }
}
/// # Safety
/// Scrollbind iteration follows live Native window lists and refreshes current-window options across callbacks.
pub extern "C" fn reovim_ex_syncbind() {
    let old_line = current_cursor_line();
    // SAFETY: Main-thread `curwin` and `firstwin` lists are initialized.
    unsafe {
        crate::command::ex_docmd_retired::setpcmark();
        let mut top = 1;
        if let Some(cw) = crate::value::window::host::curwin_live()
            && cw.read(win::SCROLLBIND) != 0
        {
            top = super::ex_docmd_retired::get_vtopline(cw.as_ptr());
            for w in crate::value::window::host::windows_live_iter() {
                if w.read(win::SCROLLBIND) != 0
                    && let Some(b) = w.buffer()
                {
                    let y =
                        super::ex_docmd_retired::plines_m_win_fill(w.as_ptr(), 1, b.line_count())
                            - super::ex_docmd_retired::get_scrolloff_value(cw.as_ptr()) as i32;
                    top = top.min(y);
                }
            }
            top = top.max(1);
        }
        let mut next_win = crate::value::window::host::firstwin_live_mut();
        while let Some(mut w) = next_win {
            if w.read(win::SCROLLBIND) != 0 {
                let wp = w.as_ptr();
                let y = top - super::ex_docmd_retired::get_vtopline(wp);
                if y > 0 {
                    super::ex_docmd_retired::scrollup(wp, y, true);
                } else {
                    super::ex_docmd_retired::scrolldown(wp, -y, 1);
                }
                w.write(win::SCROLLBIND_POS, top);
                redraw_later(wp, id(8));
                super::ex_docmd_retired::cursor_correct(wp);
                w.set_redr_status(true);
            }
            next_win = w.into_next();
        }
        if crate::value::window::host::curwin_live().is_some_and(|w| w.read(win::SCROLLBIND) != 0) {
            reovim_base::editor_globals::set_did_syncbind(true);
            super::ex_docmd_retired::checkpcmark();
            if old_line != current_cursor_line() {
                super::ex_docmd_retired::ins_typebuf(
                    c"\x0f".as_ptr().cast_mut().cast(),
                    id(6),
                    0,
                    true,
                    false,
                );
            }
        }
    }
}
/// # Safety
/// Verbose callbacks borrow the original command and preserve scroll/no-wait accounting.
pub unsafe extern "C-unwind" fn reovim_verbose_command(line: i32, cmd: *mut u8) {
    // SAFETY: `cmd` is a NUL-terminated command string and main-thread message globals are live.
    unsafe {
        reovim_base::editor_globals::adjust_no_wait_return(1);
        super::ex_docmd_retired::verbose_enter_scroll();
        if line == 0 {
            smsg_fmt(0, c"Executing: %s".as_ptr().cast(), &[FormatArg::Str(cmd)]);
        } else {
            smsg_fmt(
                0,
                c"line %llu: %s".as_ptr().cast(),
                &[FormatArg::Unsigned(line as u64), FormatArg::Str(cmd)],
            );
        }
        if reovim_base::editor_globals::msg_silent() == 0 {
            super::ex_docmd_retired::msg_puts(c"\n".as_ptr().cast());
        }
        super::ex_docmd_retired::verbose_leave_scroll();
        reovim_base::editor_globals::adjust_no_wait_return(-1);
    }
}
/// # Safety
/// Conditional-stack offsets and getter identities follow Native profiling lifecycle.
pub unsafe extern "C" fn reovim_ex_profile_command(
    e: *const Exarg,
    stack: *mut c_void,
    getter: Option<Getter>,
    cookie: *mut c_void,
) {
    if reovim_base::editor_globals::do_profiling() != id(9) {
        return;
    }
    // SAFETY: `e` and `stack` are valid `Exarg` / `ConditionalStack` pointers on the main thread.
    unsafe {
        let ex = &*e;
        let cstack = &*stack.cast::<crate::ex_eval::cleanup::ConditionalStack>();
        let exc_aborting = reovim_base::editor_globals::did_emsg() != 0
            || reovim_base::editor_globals::got_int()
            || reovim_base::editor_globals::did_throw();
        if should_profile_command(ex.cmdidx, ex.skip != 0, cstack, exc_aborting) {
            let getter = getter.map_or(ptr::null(), |f| f as *const c_void);
            if reovim_cmd_getline_equal(getter, cookie, native::function_getter()) {
                super::ex_docmd_retired::func_line_exec(reovim_cmd_getline_cookie(getter, cookie));
            } else if reovim_cmd_getline_equal(getter, cookie, native::source_getter()) {
                super::ex_docmd_retired::script_line_exec();
            }
        }
    }
}

enum ThrownPayload {
    Text(Vec<u8>),
    Messages(*mut crate::ex_eval::Message),
    Empty,
}

/// # Safety
/// Exception/message ownership transfers exactly once; diagnostics can reenter and change the live exception stack.
pub extern "C-unwind" fn reovim_handle_did_throw() {
    // SAFETY: Main-thread exception globals and stack state are initialized and non-null on throw.
    unsafe {
        let current_ptr = *ex_exc::current();
        assert!(!current_ptr.is_null());
        let exception = &mut *current_ptr.cast::<crate::ex_eval::lifecycle::Exception>();
        let payload = match exception.kind {
            0 => {
                let val_bytes = if exception.value.is_null() {
                    &[][..]
                } else {
                    CStr::from_ptr(exception.value.cast()).to_bytes()
                };
                ThrownPayload::Text(format_uncaught_exception(
                    val_bytes,
                    crate::command::ex_docmd_retired::filename_native::IO_SIZE - 1,
                ))
            }
            1 => {
                let msgs = exception.messages;
                exception.messages = ptr::null_mut();
                ThrownPayload::Messages(msgs)
            }
            _ => ThrownPayload::Empty,
        };
        crate::runtime::reovim_estack_push(id(22), exception.throw_name, exception.throw_line);
        let stack_len = (*super::ex_docmd_retired::line_native::stack()).len;
        exception.throw_name = ptr::null_mut();
        crate::ex_eval::lifecycle::reovim_discard_current_exception();
        if reovim_base::editor_globals::emsg_silent() == 0 {
            reovim_base::editor_globals::set_suppress_errthrow(true);
            reovim_base::editor_globals::set_force_abort(true);
        }
        match payload {
            ThrownPayload::Messages(mut messages) => {
                while !messages.is_null() {
                    let next = (*messages).next;
                    super::ex_docmd_retired::reovim_normal_command_multiline(
                        (*messages).message,
                        (*messages).multiline,
                    );
                    reovim_xfree((*messages).message.cast());
                    reovim_xfree((*messages).source.cast());
                    reovim_xfree(messages.cast());
                    messages = next;
                }
            }
            ThrownPayload::Text(msg) => {
                if let Ok(cstr) = CStr::from_bytes_with_nul(&msg) {
                    emsg_cstr(cstr);
                }
            }
            ThrownPayload::Empty => {}
        }
        reovim_xfree(
            crate::command::ex_docmd_retired::filename_native::sourcing_name()
                .cast_mut()
                .cast(),
        );
        super::ex_docmd_retired::reovim_normal_command_stack_check(stack_len);
        crate::runtime::reovim_estack_pop();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        WincmdParse, cpoptions_has_flag, escape_normal_arg, format_uncaught_exception, id,
        parse_wincmd_arg, resolve_at_register, should_profile_command,
    };
    use crate::ex_eval::cleanup::ConditionalStack;

    #[test]
    fn escape_normal_arg_zero_allocs_plain_and_escapes_continuation_special() {
        assert_eq!(escape_normal_arg(b"ddj", 0x80, 0xfc, 0x02, |_| 1), None);
        // Leading 0x80 as 1-byte char is not a continuation byte.
        assert_eq!(
            escape_normal_arg(&[0x80, b'a'], 0x80, 0xfc, 0x02, |_| 1),
            None
        );
        // 3-byte UTF-8 sequence containing 0x80 continuation byte gets [esc1, esc2] inserted.
        let input = [0xe2, 0x80, 0x94, b'x'];
        let escaped = escape_normal_arg(
            &input,
            0x80,
            0xfc,
            0x02,
            |s| {
                if s[0] == 0xe2 { 3 } else { 1 }
            },
        );
        assert_eq!(escaped, Some(vec![0xe2, 0x80, 0xfc, 0x02, 0x94, b'x', 0]));
    }

    #[test]
    fn format_uncaught_exception_formats_and_truncates() {
        assert_eq!(
            format_uncaught_exception(b"boom", 1024),
            b"E605: Exception not caught: boom\0"
        );
        assert_eq!(
            format_uncaught_exception(b"abcdef", 30),
            b"E605: Exception not caught: ab\0"
        );
    }

    #[test]
    fn resolve_at_register_and_cpoptions_flag() {
        assert_eq!(resolve_at_register(b""), i32::from(b'@'));
        assert_eq!(resolve_at_register(b"\0x"), i32::from(b'@'));
        assert_eq!(resolve_at_register(b"a"), i32::from(b'a'));
        assert!(cpoptions_has_flag(b"aABceFs", b'e'));
        assert!(!cpoptions_has_flag(b"aABcFs", b'e'));
    }

    #[test]
    fn parse_wincmd_arg_handles_subcommands_comments_and_nextcmd() {
        assert_eq!(parse_wincmd_arg(b"g"), WincmdParse::MissingSubcommand);
        assert_eq!(parse_wincmd_arg(b"\x07"), WincmdParse::MissingSubcommand);
        assert_eq!(
            parse_wincmd_arg(b"gv"),
            WincmdParse::Parsed {
                cmd: i32::from(b'g'),
                extra: i32::from(b'v'),
                nextcmd_offset: None,
                trailing_invalid: false,
            }
        );
        assert_eq!(
            parse_wincmd_arg(b"\x07f  | echo"),
            WincmdParse::Parsed {
                cmd: 7,
                extra: i32::from(b'f'),
                nextcmd_offset: Some(5),
                trailing_invalid: false,
            }
        );
        assert_eq!(
            parse_wincmd_arg(b"j  \" comment"),
            WincmdParse::Parsed {
                cmd: i32::from(b'j'),
                extra: 0,
                nextcmd_offset: None,
                trailing_invalid: false,
            }
        );
        assert_eq!(
            parse_wincmd_arg(b"j  extra"),
            WincmdParse::Parsed {
                cmd: i32::from(b'j'),
                extra: 0,
                nextcmd_offset: None,
                trailing_invalid: true,
            }
        );
        assert_eq!(
            parse_wincmd_arg(b""),
            WincmdParse::Parsed {
                cmd: 0,
                extra: 0,
                nextcmd_offset: None,
                trailing_invalid: false,
            }
        );
    }

    #[test]
    fn should_profile_command_evaluates_cstack_and_exceptions() {
        let mut cstack = ConditionalStack::default();
        // Empty cstack (index = -1): outer gate blocks skipped commands, allows unskipped `Other`.
        assert!(!should_profile_command(999, true, &cstack, false));
        assert!(should_profile_command(999, false, &cstack, false));

        // `finally` always profiles when outer gate passes.
        assert!(should_profile_command(id(17), false, &cstack, true));

        // `else` (`id(11)`) at index 0 with CSF_TRUE (`id(12)`) and without CSF_ELSE (`id(13)`).
        cstack.index = 0;
        cstack.flags[0] = id(12);
        assert!(should_profile_command(id(11), true, &cstack, false));

        // `try` (`id(14)`) requires no CSF_ACTIVE|CSF_TRY (`id(10)|id(16)`) and no aborting exc.
        cstack.flags[0] = 0;
        assert!(should_profile_command(id(14), false, &cstack, false));
        assert!(!should_profile_command(id(14), false, &cstack, true));

        // `endtry` (`id(18)`) skips only when an exception/error/interrupt is aborting.
        assert!(should_profile_command(id(18), false, &cstack, false));
        assert!(!should_profile_command(id(18), false, &cstack, true));
    }
}
