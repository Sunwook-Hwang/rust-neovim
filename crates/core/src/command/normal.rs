//! Ex Normal execution, saved typeahead and debugger state on Native-owned storage.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    ex_docmd_retired::normal_native as native,
    filename::filename_error_text,
    lifecycle::reovim_cmd_expression_locked,
    lines::{Getter, reovim_cmd_getline_cookie, reovim_cmd_getline_equal},
    operations::{Operator, cursor},
    ranges::{Exarg, read},
    services::format_single_string,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    garray::string_len,
    grapheme::utfc_ptr2len,
    input::buffer::SavedTypeahead,
    message::{FormatArg, emsg, smsg_fmt},
    screen::redraw_later,
};
use core::{ffi::c_void, mem, ptr};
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
unsafe fn id(i: usize) -> i32 {
    unsafe { *native::ids().add(i) }
}
unsafe fn slot<T>(p: *mut c_void, i: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(*native::offsets().add(i)).cast() }
}
unsafe fn win() -> *mut c_void {
    unsafe { *(*native::range()).window() }
}
/// # Safety
/// Saved storage is uninitialized but aligned; active fields are filled before typeahead service reads them.
pub unsafe extern "C" fn reovim_save_current_state(saved: *mut SavedState) -> bool {
    unsafe {
        ptr::addr_of_mut!((*saved).scroll).write(*native::scroll());
        ptr::addr_of_mut!((*saved).restart).write(*native::restart());
        ptr::addr_of_mut!((*saved).did_out).write(*native::did_out());
        ptr::addr_of_mut!((*saved).state).write(*native::state());
        ptr::addr_of_mut!((*saved).finish).write(*native::finish());
        ptr::addr_of_mut!((*saved).count).write(*native::count());
        ptr::addr_of_mut!((*saved).register).write(*native::register());
        ptr::addr_of_mut!((*saved).pending_register).write(*native::pending_register());
        *native::scroll() = 0;
        *native::restart() = 0;
        native::save_typeahead(ptr::addr_of_mut!((*saved).typeahead));
        (*saved).typeahead.valid
    }
}
/// # Safety
/// Saved storage came from the matching Native/Rust save and retains owned typeahead buffers.
pub unsafe extern "C" fn reovim_restore_current_state(saved: *mut SavedState) {
    unsafe {
        native::restore_typeahead(ptr::addr_of_mut!((*saved).typeahead));
        *native::scroll() = (*saved).scroll;
        if *native::force_restart() {
            *native::force_restart() = false;
        } else {
            *native::restart() = (*saved).restart;
        }
        *native::finish() = (*saved).finish;
        *native::count() = (*saved).count;
        *native::register() = (*saved).register;
        *native::pending_register() = (*saved).pending_register;
        *native::did_out() |= (*saved).did_out;
        *native::state() = (*saved).state;
        super::ex_docmd_retired::ui_cursor_shape();
    }
}
/// # Safety
/// Debugger state stores each active global; Native variable setters transfer borrowed values as before.
pub unsafe extern "C" fn reovim_save_debug(saved: *mut DebugState) {
    unsafe {
        let life = &*native::exceptions();
        let e = &*life.primitive();
        ptr::addr_of_mut!((*saved).try_level).write(*e.try_level());
        *e.try_level() = 0;
        ptr::addr_of_mut!((*saved).force_abort).write(i32::from(*e.force_abort()));
        *e.force_abort() = false;
        ptr::addr_of_mut!((*saved).caught).write((*life.caught()).cast());
        *life.caught() = ptr::null_mut();
        ptr::addr_of_mut!((*saved).exception)
            .write(super::ex_docmd_retired::v_exception(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).throwpoint)
            .write(super::ex_docmd_retired::v_throwpoint(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).errors).write(*e.errors());
        *e.errors() = 0;
        ptr::addr_of_mut!((*saved).interrupted).write(i32::from(*e.interrupted()));
        *e.interrupted().cast_mut() = false;
        ptr::addr_of_mut!((*saved).thrown).write(*e.thrown());
        *e.thrown() = false;
        ptr::addr_of_mut!((*saved).rethrow).write(i32::from(*e.rethrow()));
        *e.rethrow() = false;
        ptr::addr_of_mut!((*saved).check_stack).write(i32::from(*native::check_stack()));
        *native::check_stack() = false;
        ptr::addr_of_mut!((*saved).current).write(*e.current());
        *e.current() = ptr::null_mut();
    }
}
/// # Safety
/// Debugger storage follows the original struct dbg_stuff layout and matching save lifetime.
pub unsafe extern "C" fn reovim_restore_debug(saved: *mut DebugState) {
    unsafe {
        let life = &*native::exceptions();
        let e = &*life.primitive();
        *life.suppress() = false;
        *e.try_level() = (*saved).try_level;
        *e.force_abort() = (*saved).force_abort != 0;
        *life.caught() = (*saved).caught.cast();
        super::ex_docmd_retired::v_exception((*saved).exception);
        super::ex_docmd_retired::v_throwpoint((*saved).throwpoint);
        *e.errors() = (*saved).errors;
        *e.interrupted().cast_mut() = (*saved).interrupted != 0;
        *e.thrown() = (*saved).thrown;
        *e.rethrow() = (*saved).rethrow != 0;
        *native::check_stack() = (*saved).check_stack != 0;
        *e.current() = (*saved).current;
    }
}
/// # Safety
/// Register/typeahead callbacks may execute nested commands; globals are refreshed on every loop iteration.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_at(e: *mut Exarg) {
    unsafe {
        let old_len = (*native::type_buffer()).length;
        (*cursor(&*native::operations())).line = (*e).line2;
        (*crate::host_tables::window()).check_cursor_col(win());
        let register = if *(*e).arg == 0 {
            i32::from(b'@')
        } else {
            i32::from(*(*e).arg)
        };
        let mut p = *crate::command::ex_docmd_retired::filename_native::cpoptions();
        let mut option = false;
        while *p != 0 {
            if *p == id(0) as u8 {
                option = true;
                break;
            }
            p = p.add(1);
        }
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
            (*native::services()).command(
                ptr::null_mut(),
                native::ex_getter(),
                ptr::null_mut(),
                id(1),
            );
        }
        *native::from_register() = old;
    }
}
/// # Safety
/// Operator storage is initialized including Native padding; every Normal service may update typeahead/interrupt.
pub unsafe extern "C-unwind" fn reovim_execute_normal(typed: bool, peek: bool) {
    unsafe {
        let mut op = mem::MaybeUninit::<Operator>::zeroed();
        *native::finish() = false;
        loop {
            let available = !super::ex_docmd_retired::stuff_empty()
                || ((typed || super::ex_docmd_retired::typebuf_typed() == 0)
                    && (*native::type_buffer()).length > 0)
                || (peek && {
                    let c = super::ex_docmd_retired::vpeekc();
                    c != 0 && c != 3
                });
            if !available || *(*(*native::exceptions()).primitive()).interrupted() {
                break;
            }
            super::ex_docmd_retired::update_topline_cursor();
            super::ex_docmd_retired::normal_cmd(op.as_mut_ptr(), true);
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
    unsafe {
        super::ex_docmd_retired::ins_typebuf(cmd, remap, 0, true, silent);
        reovim_execute_normal(false, false);
    }
}
/// # Safety
/// Range and character callbacks retain Native cursor, trailing special-byte and recursive Normal semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_normal(e: *mut Exarg) {
    unsafe {
        if !(*slot::<*mut c_void>(*(*native::range()).buffer(), 0)).is_null()
            && *native::state() & id(2) != 0
        {
            emsg(
                c"Can't re-enter normal mode from terminal mode"
                    .as_ptr()
                    .cast(),
            );
            return;
        }
        if reovim_cmd_expression_locked(native::lifecycle()) {
            emsg(filename_error_text(14));
            return;
        }
        if i64::from(*native::normal_busy()) >= *native::maximum_depth() {
            emsg(filename_error_text(15));
            return;
        }
        let mut extra = 0;
        let mut p = (*e).arg;
        while *p != 0 {
            let mut n = utfc_ptr2len(p) - 1;
            while n > 0 {
                p = p.add(1);
                if *p == id(3) as u8 {
                    extra += 2;
                }
                n -= 1;
            }
            p = p.add(1);
        }
        let mut arg = ptr::null_mut();
        if extra > 0 {
            arg = reovim_xmalloc(
                string_len((*e).arg) + extra as usize + 1,
                (*(*(*native::range()).lookup()).arguments()).allocation(),
            )
            .cast::<u8>();
            let mut len = 0;
            p = (*e).arg;
            while *p != 0 {
                *arg.add(len) = *p;
                len += 1;
                let mut n = utfc_ptr2len(p) - 1;
                while n > 0 {
                    p = p.add(1);
                    *arg.add(len) = *p;
                    len += 1;
                    if *p == id(3) as u8 {
                        *arg.add(len) = id(4) as u8;
                        *arg.add(len + 1) = id(5) as u8;
                        len += 2;
                    }
                    n -= 1;
                }
                *arg.add(len) = 0;
                p = p.add(1);
            }
        }
        *native::normal_busy() += 1;
        let mut saved = mem::MaybeUninit::<SavedState>::uninit();
        if reovim_save_current_state(saved.as_mut_ptr()) {
            loop {
                if (*e).addr_count != 0 {
                    (*cursor(&*native::operations())).line = (*e).line1;
                    (*e).line1 += 1;
                    (*cursor(&*native::operations())).col = 0;
                    super::ex_docmd_retired::check_cursor_moved(win());
                }
                reovim_execute_normal_command(
                    if arg.is_null() { (*e).arg } else { arg },
                    if (*e).forceit != 0 { id(6) } else { id(7) },
                    false,
                );
                if (*e).addr_count <= 0
                    || (*e).line1 > (*e).line2
                    || *(*(*native::exceptions()).primitive()).interrupted()
                {
                    break;
                }
            }
        }
        super::ex_docmd_retired::update_topline_cursor();
        reovim_restore_current_state(saved.as_mut_ptr());
        *native::normal_busy() -= 1;
        super::ex_docmd_retired::setmouse();
        super::ex_docmd_retired::ui_cursor_shape();
        reovim_xfree(
            arg.cast(),
            (*(*(*native::range()).lookup()).arguments()).allocation(),
        );
    }
}
/// # Safety
/// Parser has ensured a command character; postponed modifiers remain shared globals across window dispatch.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_wincmd(e: *mut Exarg) {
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
            *native::postponed_tab() = *native::modifier_tab();
            super::ex_docmd_retired::do_window(
                i32::from(*(*e).arg as i8),
                if (*e).addr_count > 0 { (*e).line2 } else { 0 },
                extra,
            );
            *native::postponed_flags() = 0;
            *native::postponed_tab() = 0;
        }
    }
}
/// # Safety
/// Scrollbind iteration follows live Native window lists and refreshes current-window options across callbacks.
pub unsafe extern "C" fn reovim_ex_syncbind() {
    unsafe {
        let old = (*cursor(&*native::operations())).line;
        crate::command::ex_docmd_retired::setpcmark();
        let mut top = 1;
        if *slot::<i32>(win(), 1) != 0 {
            top = super::ex_docmd_retired::get_vtopline(win());
            let mut w = *(*native::range()).first_window();
            while !w.is_null() {
                let b = *slot::<*mut c_void>(w, 3);
                if *slot::<i32>(w, 1) != 0 && !b.is_null() {
                    let y = super::ex_docmd_retired::plines_m_win_fill(
                        w,
                        1,
                        read(b, 4, &*native::range()),
                    ) - super::ex_docmd_retired::get_scrolloff_value(win()) as i32;
                    top = top.min(y);
                }
                w = read(w, 5, &*native::range());
            }
            top = top.max(1);
        }
        let mut w = *(*native::range()).first_window();
        while !w.is_null() {
            if *slot::<i32>(w, 1) != 0 {
                let y = top - super::ex_docmd_retired::get_vtopline(w);
                if y > 0 {
                    super::ex_docmd_retired::scrollup(w, y, true);
                } else {
                    super::ex_docmd_retired::scrolldown(w, -y, 1);
                }
                *slot::<i32>(w, 4) = top;
                redraw_later(w, id(8));
                super::ex_docmd_retired::cursor_correct(w);
                *slot::<bool>(w, 5) = true;
            }
            w = read(w, 5, &*native::range());
        }
        if *slot::<i32>(win(), 1) != 0 {
            *native::synced() = true;
            super::ex_docmd_retired::checkpcmark();
            if old != (*cursor(&*native::operations())).line {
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
    unsafe {
        let life = &*native::exceptions();
        *life.no_wait() += 1;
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
        if *life.silent() == 0 {
            super::ex_docmd_retired::msg_puts(c"\n".as_ptr().cast());
        }
        super::ex_docmd_retired::verbose_leave_scroll();
        *life.no_wait() -= 1;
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
    unsafe {
        let index = *slot::<i32>(stack, 6);
        let flags = slot::<i32>(stack, 7);
        let active = |i: i32| *flags.offset(i as isize);
        if *native::profiling() == id(9)
            && ((*e).skip == 0 || index == 0 || (index > 0 && active(index - 1) & id(10) != 0))
        {
            let ex = &*(*native::exceptions()).primitive();
            let mut skip = *ex.errors() != 0 || *ex.interrupted() || *ex.thrown();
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
pub unsafe extern "C-unwind" fn reovim_handle_did_throw() {
    unsafe {
        let life = &*native::exceptions();
        let primitive = &*life.primitive();
        assert!(!(*primitive.current()).is_null());
        let mut text = ptr::null_mut();
        let mut messages = ptr::null_mut();
        let exception = (*primitive.current()).cast::<crate::ex_eval::lifecycle::Exception>();
        let allocation = (*(*(*native::range()).lookup()).arguments()).allocation();
        match (*exception).kind {
            0 => {
                format_single_string(
                    crate::command::ex_docmd_retired::filename_native::io(),
                    crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                    c"E605: Exception not caught: %s".as_ptr().cast(),
                    (*exception).value,
                );
                text = crate::allocation::reovim_xstrdup(
                    crate::command::ex_docmd_retired::filename_native::io(),
                    allocation,
                );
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
        (*(*primitive.current()).cast::<crate::ex_eval::lifecycle::Exception>()).throw_name =
            ptr::null_mut();
        crate::ex_eval::lifecycle::reovim_discard_current_exception(native::exceptions());
        if *primitive.silent() == 0 {
            *life.suppress() = true;
            *primitive.force_abort() = true;
        }
        if !messages.is_null() {
            loop {
                let next = (*messages).next;
                super::ex_docmd_retired::reovim_normal_command_multiline(
                    (*messages).message,
                    (*messages).multiline,
                );
                reovim_xfree((*messages).message.cast(), allocation);
                reovim_xfree((*messages).source.cast(), allocation);
                reovim_xfree(messages.cast(), allocation);
                messages = next;
                if messages.is_null() {
                    break;
                }
            }
        } else if !text.is_null() {
            emsg(text);
            reovim_xfree(text.cast(), allocation);
        }
        reovim_xfree(
            crate::command::ex_docmd_retired::filename_native::sourcing_name()
                .cast_mut()
                .cast(),
            allocation,
        );
        super::ex_docmd_retired::reovim_normal_command_stack_check(stack_len);
        crate::runtime::reovim_estack_pop();
    }
}
