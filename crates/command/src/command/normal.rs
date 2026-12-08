//! Ex Normal execution, saved typeahead and debugger state on Native-owned storage.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    ex_docmd_retired::normal_native as native,
    filename::filename_error_text,
    lifecycle::reovim_cmd_expression_locked,
    lines::{Getter, reovim_cmd_getline_cookie, reovim_cmd_getline_equal},
    operations::{Operator, cursor},
    ranges::Exarg,
};
use crate::ex_eval::retired::{exc as ex_exc, life as ex_life};
use crate::{
    allocation::reovim_xfree,
    message::{FormatArg, emsg, smsg_fmt},
    os_shell::utfc_ptr2len,
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw_later,
    value::abi_types::SavedTypeahead,
};
use core::{ffi::c_void, ptr};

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
use super::ranges::cur_window as win;
use native::id;
pub(crate) extern "C" fn reovim_save_current_state(saved: *mut SavedState) -> bool {
    // SAFETY: `saved` is aligned storage; active editor globals are initialized on the main thread.
    unsafe {
        ptr::addr_of_mut!((*saved).scroll).write(reovim_base::editor_globals::msg_scroll());
        ptr::addr_of_mut!((*saved).restart).write(reovim_base::editor_globals::restart_edit());
        ptr::addr_of_mut!((*saved).did_out).write(reovim_base::editor_globals::msg_didout());
        ptr::addr_of_mut!((*saved).state).write(*native::state());
        ptr::addr_of_mut!((*saved).finish).write(*native::finish());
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
        native::restore_typeahead(ptr::addr_of_mut!((*saved).typeahead));
        reovim_base::editor_globals::set_msg_scroll((*saved).scroll);
        if reovim_base::editor_globals::force_restart_edit() != 0 {
            reovim_base::editor_globals::set_force_restart_edit(0);
        } else {
            reovim_base::editor_globals::set_restart_edit((*saved).restart);
        }
        *native::finish() = (*saved).finish;
        reovim_base::editor_globals::set_opcount((*saved).count);
        reovim_base::editor_globals::set_reg_executing((*saved).register);
        reovim_base::editor_globals::set_pending_end_reg_executing(i32::from(
            (*saved).pending_register,
        ));
        reovim_base::editor_globals::set_msg_didout(
            reovim_base::editor_globals::msg_didout() | (*saved).did_out,
        );
        *native::state() = (*saved).state;
        super::ex_docmd_retired::ui_cursor_shape();
    }
}
/// # Safety
/// Debugger state stores each active global; Native variable setters transfer borrowed values as before.
pub unsafe extern "C" fn reovim_save_debug(saved: *mut DebugState) {
    // SAFETY: `saved` points to valid `DebugState` storage and main-thread debug globals are live.
    unsafe {
        ptr::addr_of_mut!((*saved).try_level).write(*ex_exc::try_level());
        *ex_exc::try_level() = 0;
        ptr::addr_of_mut!((*saved).force_abort).write(i32::from(*ex_exc::force_abort()));
        *ex_exc::force_abort() = false;
        ptr::addr_of_mut!((*saved).caught).write((*ex_life::caught()).cast());
        *ex_life::caught() = ptr::null_mut();
        ptr::addr_of_mut!((*saved).exception)
            .write(super::ex_docmd_retired::v_exception(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).throwpoint)
            .write(super::ex_docmd_retired::v_throwpoint(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).errors).write(*ex_exc::errors());
        *ex_exc::errors() = 0;
        ptr::addr_of_mut!((*saved).interrupted).write(i32::from(*ex_exc::interrupted()));
        *ex_exc::interrupted().cast_mut() = false;
        ptr::addr_of_mut!((*saved).thrown).write(*ex_exc::thrown());
        *ex_exc::thrown() = false;
        ptr::addr_of_mut!((*saved).rethrow)
            .write(i32::from(reovim_base::editor_globals::need_rethrow()));
        reovim_base::editor_globals::set_need_rethrow(false);
        ptr::addr_of_mut!((*saved).check_stack).write(i32::from(*native::check_stack()));
        *native::check_stack() = false;
        ptr::addr_of_mut!((*saved).current).write(*ex_exc::current());
        *ex_exc::current() = ptr::null_mut();
    }
}
/// # Safety
/// Debugger storage follows the original struct dbg_stuff layout and matching save lifetime.
pub unsafe extern "C" fn reovim_restore_debug(saved: *mut DebugState) {
    // SAFETY: `saved` came from `reovim_save_debug` on the editor main thread.
    unsafe {
        *ex_life::suppress() = false;
        *ex_exc::try_level() = (*saved).try_level;
        *ex_exc::force_abort() = (*saved).force_abort != 0;
        *ex_life::caught() = (*saved).caught.cast();
        super::ex_docmd_retired::v_exception((*saved).exception);
        super::ex_docmd_retired::v_throwpoint((*saved).throwpoint);
        *ex_exc::errors() = (*saved).errors;
        *ex_exc::interrupted().cast_mut() = (*saved).interrupted != 0;
        *ex_exc::thrown() = (*saved).thrown;
        reovim_base::editor_globals::set_need_rethrow((*saved).rethrow != 0);
        *native::check_stack() = (*saved).check_stack != 0;
        *ex_exc::current() = (*saved).current;
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_at(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let old_len = (*native::type_buffer()).length;
        (*cursor()).line = (*e).line2;
        crate::value::window::host::check_cursor_col(win());
        let register = if *(*e).arg == 0 {
            i32::from(b'@')
        } else {
            i32::from(*(*e).arg)
        };
        let cpo = *crate::command::ex_docmd_retired::filename_native::cpoptions();
        let option = !cpo.is_null()
            && core::ffi::CStr::from_ptr(cpo.cast())
                .to_bytes()
                .contains(&(id(0) as u8));
        if super::ex_docmd_retired::do_execreg(register, 1, i32::from(option), 1) == 0 {
            super::ex_docmd_retired::beep_flush();
            return;
        }
        let old = *native::from_register();
        *native::from_register() = true;
        loop {
            if super::ex_docmd_retired::stuff_empty() && (*native::type_buffer()).length <= old_len
            {
                break;
            }
            super::services::command(ptr::null_mut(), native::ex_getter(), ptr::null_mut(), id(1));
        }
        *native::from_register() = old;
    }
}
/// # Safety
/// Operator storage is initialized including Native padding; every Normal service may update typeahead/interrupt.
pub unsafe extern "C-unwind" fn reovim_execute_normal(typed: bool, peek: bool) {
    // SAFETY: Main-thread typeahead and interrupt globals are initialized.
    unsafe {
        let mut op = Operator::default();
        *native::finish() = false;
        loop {
            let available = !super::ex_docmd_retired::stuff_empty()
                || ((typed || super::ex_docmd_retired::typebuf_typed() == 0)
                    && (*native::type_buffer()).length > 0)
                || (peek && {
                    let c = super::ex_docmd_retired::vpeekc();
                    c != 0 && c != 3
                });
            if !available || *ex_exc::interrupted() {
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
        if !reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
            .read(reovim_state::typed_refs::buf::TERMINAL)
            .is_null()
            && *native::state() & id(2) != 0
        {
            emsg(
                c"Can't re-enter normal mode from terminal mode"
                    .as_ptr()
                    .cast(),
            );
            return;
        }
        if reovim_cmd_expression_locked() {
            emsg(filename_error_text(14));
            return;
        }
        if i64::from(reovim_base::editor_globals::ex_normal_busy()) >= *native::maximum_depth() {
            emsg(filename_error_text(15));
            return;
        }
        let arg_bytes = core::ffi::CStr::from_ptr((*e).arg.cast()).to_bytes();
        let mut escaped_arg =
            escape_normal_arg(arg_bytes, id(3) as u8, id(4) as u8, id(5) as u8, |tail| {
                utfc_ptr2len(tail.as_ptr()) as usize
            });
        reovim_base::editor_globals::add_ex_normal_busy(1);
        let mut saved = SavedState::default();
        if reovim_save_current_state(&raw mut saved) {
            loop {
                if (*e).addr_count != 0 {
                    (*cursor()).line = (*e).line1;
                    (*e).line1 += 1;
                    (*cursor()).col = 0;
                    super::ex_docmd_retired::check_cursor_moved(win());
                }
                let cmd_ptr = escaped_arg.as_mut().map_or((*e).arg, Vec::as_mut_ptr);
                reovim_execute_normal_command(
                    cmd_ptr,
                    if (*e).forceit != 0 { id(6) } else { id(7) },
                    false,
                );
                if (*e).addr_count <= 0 || (*e).line1 > (*e).line2 || *ex_exc::interrupted() {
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
        let mut extra = 0;
        let p = if matches!(*(*e).arg, b'g' | 7) {
            if *(*e).arg.add(1) == 0 {
                emsg(filename_error_text(13));
                return;
            }
            extra = i32::from(*(*e).arg.add(1));
            (*e).arg.add(2)
        } else {
            (*e).arg.add(1)
        };
        (*e).nextcmd = reovim_cmd_check_nextcmd(p);
        let p = crate::text::reovim_text_skipwhite(p);
        if *p != 0 && *p != b'"' && (*e).nextcmd.is_null() {
            emsg(filename_error_text(13));
        } else if (*e).skip == 0 {
            *native::postponed_flags() = *native::modifier_split();
            reovim_base::editor_globals::set_postponed_split_tab(*native::modifier_tab());
            super::ex_docmd_retired::do_window(
                i32::from(*(*e).arg as i8),
                if (*e).addr_count > 0 { (*e).line2 } else { 0 },
                extra,
            );
            *native::postponed_flags() = 0;
            reovim_base::editor_globals::set_postponed_split_tab(0);
        }
    }
}
/// # Safety
/// Scrollbind iteration follows live Native window lists and refreshes current-window options across callbacks.
pub extern "C" fn reovim_ex_syncbind() {
    // SAFETY: Main-thread `curwin` and `firstwin` lists are initialized.
    unsafe {
        let old = (*cursor()).line;
        crate::command::ex_docmd_retired::setpcmark();
        let mut top = 1;
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
            .read(reovim_state::typed_refs::win::SCROLLBIND)
            != 0
        {
            top = super::ex_docmd_retired::get_vtopline(win());
            let mut w = *super::ranges::first_window();
            while !w.is_null() {
                let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
                let b = win_ref.read(reovim_state::typed_refs::win::BUFFER);
                if win_ref.read(reovim_state::typed_refs::win::SCROLLBIND) != 0 && !b.is_null() {
                    let y = super::ex_docmd_retired::plines_m_win_fill(
                        w,
                        1,
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                            .read(reovim_state::typed_refs::buf::LINES),
                    ) - super::ex_docmd_retired::get_scrolloff_value(win()) as i32;
                    top = top.min(y);
                }
                w = win_ref.read(reovim_state::typed_refs::win::NEXT);
            }
            top = top.max(1);
        }
        let mut w = *super::ranges::first_window();
        while !w.is_null() {
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
            if win_ref.read(reovim_state::typed_refs::win::SCROLLBIND) != 0 {
                let y = top - super::ex_docmd_retired::get_vtopline(w);
                if y > 0 {
                    super::ex_docmd_retired::scrollup(w, y, true);
                } else {
                    super::ex_docmd_retired::scrolldown(w, -y, 1);
                }
                win_ref.write(reovim_state::typed_refs::win::SCROLLBIND_POS, top);
                redraw_later(w, id(8));
                super::ex_docmd_retired::cursor_correct(w);
                win_ref.write(reovim_state::typed_refs::win::REDR_STATUS, true);
            }
            w = win_ref.read(reovim_state::typed_refs::win::NEXT);
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
            .read(reovim_state::typed_refs::win::SCROLLBIND)
            != 0
        {
            reovim_base::editor_globals::set_did_syncbind(true);
            super::ex_docmd_retired::checkpcmark();
            if old != (*cursor()).line {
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
        *ex_life::no_wait() += 1;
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
        *ex_life::no_wait() -= 1;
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
    // SAFETY: `e` and `stack` are valid `Exarg` / `ConditionalStack` pointers on the main thread.
    unsafe {
        let cstack = &*stack.cast::<crate::ex_eval::cleanup::ConditionalStack>();
        let index = cstack.index;
        let active = |i: i32| cstack.flags[i as usize];
        if reovim_base::editor_globals::do_profiling() == id(9)
            && ((*e).skip == 0 || index == 0 || (index > 0 && active(index - 1) & id(10) != 0))
        {
            let mut skip = *ex_exc::errors() != 0 || *ex_exc::interrupted() || *ex_exc::thrown();
            if (*e).cmdidx == id(11) {
                skip = !skip
                    && !(index >= 0 && active(index) & id(12) != 0 && active(index) & id(13) == 0);
            } else if (*e).cmdidx == id(14) || (*e).cmdidx == id(15) {
                skip = skip || !(index >= 0 && active(index) & (id(10) | id(16)) == 0);
            } else if (*e).cmdidx == id(17) {
                skip = false;
            } else if !(18..22).any(|i| (*e).cmdidx == id(i)) {
                skip = (*e).skip != 0;
            }
            if !skip {
                let getter = getter.map_or(ptr::null(), |f| f as *const c_void);
                if reovim_cmd_getline_equal(getter, cookie, native::function_getter()) {
                    super::ex_docmd_retired::func_line_exec(reovim_cmd_getline_cookie(
                        getter, cookie,
                    ));
                } else if reovim_cmd_getline_equal(getter, cookie, native::source_getter()) {
                    super::ex_docmd_retired::script_line_exec();
                }
            }
        }
    }
}

/// # Safety
/// Exception/message ownership transfers exactly once; diagnostics can reenter and change the live exception stack.
pub extern "C-unwind" fn reovim_handle_did_throw() {
    // SAFETY: Main-thread exception globals and stack state are initialized and non-null on throw.
    unsafe {
        assert!(!(*ex_exc::current()).is_null());
        let mut text: Option<Vec<u8>> = None;
        let mut messages = ptr::null_mut();
        let exception = (*ex_exc::current()).cast::<crate::ex_eval::lifecycle::Exception>();
        match (*exception).kind {
            0 => {
                let val_bytes = if (*exception).value.is_null() {
                    &[][..]
                } else {
                    core::ffi::CStr::from_ptr((*exception).value.cast()).to_bytes()
                };
                text = Some(format_uncaught_exception(
                    val_bytes,
                    crate::command::ex_docmd_retired::filename_native::IO_SIZE - 1,
                ));
            }
            1 => {
                messages = (*exception).messages;
                (*exception).messages = ptr::null_mut();
            }
            _ => {}
        }
        crate::runtime::reovim_estack_push(
            id(22),
            (*exception).throw_name,
            (*exception).throw_line,
        );
        let stack_len = (*super::ex_docmd_retired::line_native::stack()).len;
        (*(*ex_exc::current()).cast::<crate::ex_eval::lifecycle::Exception>()).throw_name =
            ptr::null_mut();
        crate::ex_eval::lifecycle::reovim_discard_current_exception();
        if *ex_exc::silent() == 0 {
            *ex_life::suppress() = true;
            *ex_exc::force_abort() = true;
        }
        if !messages.is_null() {
            loop {
                let next = (*messages).next;
                super::ex_docmd_retired::reovim_normal_command_multiline(
                    (*messages).message,
                    (*messages).multiline,
                );
                reovim_xfree((*messages).message.cast());
                reovim_xfree((*messages).source.cast());
                reovim_xfree(messages.cast());
                messages = next;
                if messages.is_null() {
                    break;
                }
            }
        } else if let Some(msg) = text {
            emsg(msg.as_ptr());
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
    use super::{escape_normal_arg, format_uncaught_exception};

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
}
