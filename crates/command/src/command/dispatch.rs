//! Modifier application and builtin/user-command dispatch compose Rust parser kernels.
use super::{
    ex_docmd_retired::dispatch_native as native,
    filename::reovim_expand_filename,
    operations::{cursor, reovim_ex_print},
    ranges::{
        Exarg, lines, reovim_cmd_correct_range, reovim_cmd_invalid_range, reovim_cmd_parse_count,
        reovim_cmd_shift_args,
    },
    services::{reovim_do_cmdline_end, reovim_do_cmdline_start},
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::cleanup::ConditionalStack,
    garray::string_len,
    regex::Match,
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct NativeModifiers {
    pub flags: i32,
    pub split: i32,
    pub tab: i32,
    pub filter_pattern: *mut u8,
    pub filter_match: mem::MaybeUninit<Match>,
    pub filter_force: bool,
    pub verbose: i32,
    pub saved_eventignore: *mut u8,
    pub sandbox: i32,
    pub saved_verbose: i64,
    pub saved_silent: i32,
    pub saved_scroll: i32,
    pub error_silent: i32,
}
fn dispatch_error_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"E16: Invalid range".as_ptr().cast(),
        1 => c"E169: Command too recursive".as_ptr().cast(),
        2 => c"E21: Cannot make changes, 'modifiable' is off"
            .as_ptr()
            .cast(),
        _ => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
            .as_ptr()
            .cast(),
    }
}
fn id(i: usize) -> i32 {
    native::id(i)
}
/// # Safety
/// Modifiers refer to live Native state; only the initialized regprog slot is read from the capture structure.
pub unsafe extern "C" fn reovim_apply_cmdmod(mods: *mut NativeModifiers) {
    unsafe {
        if (*mods).flags & id(0) != 0 && (*mods).sandbox == 0 {
            reovim_base::editor_globals::adjust_sandbox(1);
            (*mods).sandbox = 1;
        }
        if (*mods).verbose > 0 {
            if (*mods).saved_verbose == 0 {
                (*mods).saved_verbose = reovim_base::option_values::VERBOSE.get() + 1;
            }
            reovim_base::option_values::VERBOSE.set(i64::from((*mods).verbose) - 1);
        }
        if (*mods).flags & (id(1) | id(2)) != 0 && (*mods).saved_silent == 0 {
            (*mods).saved_silent = reovim_base::editor_globals::msg_silent() + 1;
            (*mods).saved_scroll = reovim_base::editor_globals::msg_scroll();
        }
        if (*mods).flags & id(1) != 0 {
            reovim_base::editor_globals::add_msg_silent(1);
        }
        if (*mods).flags & id(2) != 0 {
            reovim_base::editor_globals::set_msg_silent(0);
        }
        if (*mods).flags & id(3) != 0 {
            reovim_base::editor_globals::adjust_emsg_silent(1);
            (*mods).error_silent += 1;
        }
        if (*mods).flags & id(4) != 0 && (*mods).saved_eventignore.is_null() {
            (*mods).saved_eventignore = reovim_xstrdup(
                reovim_base::option_values::EVENTIGNORE
                    .read()
                    .as_ptr()
                    .cast(),
            );
            super::ex_docmd_retired::reovim_dispatch_eventignore(c"all".as_ptr().cast());
        }
    }
}
/// # Safety
/// Modifier-owned pattern/regexp/eventignore values are released once after execution, preserving message counters.
pub unsafe extern "C" fn reovim_undo_cmdmod(mods: *mut NativeModifiers) {
    unsafe {
        if (*mods).saved_verbose > 0 {
            reovim_base::option_values::VERBOSE.set((*mods).saved_verbose - 1);
            (*mods).saved_verbose = 0;
        }
        if (*mods).sandbox != 0 {
            reovim_base::editor_globals::adjust_sandbox(-1);
            (*mods).sandbox = 0;
        }
        if !(*mods).saved_eventignore.is_null() {
            super::ex_docmd_retired::reovim_dispatch_eventignore((*mods).saved_eventignore);
            crate::options::strings::free_string_option((*mods).saved_eventignore);
            (*mods).saved_eventignore = ptr::null_mut();
        }
        reovim_xfree((*mods).filter_pattern.cast());
        super::ex_docmd_retired::vim_regfree(
            ptr::addr_of!((*(*mods).filter_match.as_ptr()).prog)
                .read()
                .cast(),
        );
        if (*mods).saved_silent > 0 {
            if reovim_base::editor_globals::did_emsg() == 0
                || reovim_base::editor_globals::msg_silent() > (*mods).saved_silent - 1
            {
                reovim_base::editor_globals::set_msg_silent((*mods).saved_silent - 1);
            }
            reovim_base::editor_globals::set_emsg_silent(
                (reovim_base::editor_globals::emsg_silent() - (*mods).error_silent).max(0),
            );
            reovim_base::editor_globals::set_msg_scroll((*mods).saved_scroll);
            if super::ex_docmd_retired::redirecting() != 0 {
                reovim_base::editor_globals::set_msg_col(0);
            }
            (*mods).saved_silent = 0;
            (*mods).error_silent = 0;
        }
    }
}
/// # Safety
/// Exarg points inside a live command line; current buffer/window fields remain Native-owned.
pub unsafe extern "C-unwind" fn reovim_range_without_command(e: *mut Exarg) -> *mut u8 {
    unsafe {
        let mut error = ptr::null_mut();
        if *(*e).cmd == b'|'
            || (reovim_base::editor_globals::exmode_active()
                && (*e).cmd != native::exmode_plus().add(1))
        {
            (*e).cmdidx = id(5);
            (*e).argt = id(6) as u32;
            error = reovim_cmd_invalid_range(e);
            if error.is_null() {
                reovim_cmd_correct_range(e);
                super::ex_docmd_retired::ex_print(&mut *e);
            }
        } else if (*e).addr_count != 0 {
            (*e).line2 = (*e).line2.min(lines());
            if (*e).line2 < 0 {
                error = dispatch_error_text(0).cast_mut();
            } else {
                (*cursor()).line = if (*e).line2 == 0 { 1 } else { (*e).line2 };
                crate::command::ex_docmd_retired::beginline(id(7));
            }
        }
        error
    }
}
/// # Safety
/// Builtin table entries have validated callable signatures; Native preview IDs and user-command services remain synchronous.
pub unsafe extern "C-unwind" fn reovim_execute_cmd_body(
    result: *mut i32,
    e: *mut Exarg,
    error: *mut *const u8,
    preview: bool,
) -> i32 {
    unsafe {
        if (*e).argt & id(8) as u32 != 0 && reovim_expand_filename(e, (*e).cmdlinep, error) == 0 {
            return 0;
        }
        if (*e).argt & id(9) as u32 != 0
            && *(*e).arg != 0
            && (*e).addr_count == 0
            && (*e).cmdidx >= 0
        {
            if (*e).args.is_null() {
                let mut p;
                if (10..13).any(|i| (*e).cmdidx == id(i)) {
                    p = crate::text::reovim_text_skip_escaped((*e).arg);
                } else {
                    p = (*e).arg.add(string_len((*e).arg));
                    while p > (*e).arg && matches!(*p.sub(1), b' ' | b'\t') {
                        p = p.sub(1);
                    }
                }
                (*e).line2 = super::ex_docmd_retired::buflist_findpat(
                    (*e).arg,
                    p,
                    (*e).argt & id(13) as u32 != 0,
                    false,
                    false,
                );
                (*e).addr_count = 1;
                (*e).arg = crate::text::reovim_text_skipwhite(p);
            } else {
                (*e).line2 = super::ex_docmd_retired::buflist_findpat(
                    *(*e).args,
                    (*(*e).args).add(*(*e).arglens),
                    (*e).argt & id(13) as u32 != 0,
                    false,
                    false,
                );
                (*e).addr_count = 1;
                reovim_cmd_shift_args(e);
            }
            if (*e).line2 < 0 {
                return 0;
            }
        }
        if (*e).cmdidx == id(14) && (*native::modifiers()).error_silent > 0 {
            reovim_base::editor_globals::set_emsg_silent(
                (reovim_base::editor_globals::emsg_silent() - (*native::modifiers()).error_silent)
                    .max(0),
            );
            (*native::modifiers()).error_silent = 0;
        }
        if (*e).cmdidx < 0 {
            *result = super::ex_docmd_retired::do_ucmd(e.cast(), preview);
        } else {
            (*e).errmsg = ptr::null_mut();
            let definition = super::lookup::commands().add((*e).cmdidx as usize);
            if preview {
                let callback: unsafe extern "C-unwind" fn(*mut Exarg, i32, i32) -> i32 =
                    mem::transmute((*definition).preview);
                *result = callback(
                    e,
                    super::ex_docmd_retired::cmdpreview_get_ns(),
                    native::preview_buffer(),
                );
            } else {
                let callback: unsafe extern "C-unwind" fn(*mut Exarg) =
                    mem::transmute((*definition).function);
                callback(e);
            }
            if !(*e).errmsg.is_null() {
                *error = (*e).errmsg;
            }
        }
        1
    }
}
/// # Safety
/// CmdParseInfo begins with Native cmdmod_T; raw copies preserve potentially inactive regex capture bytes without reading them.
pub unsafe extern "C-unwind" fn reovim_execute_cmd(
    e: *mut Exarg,
    info: *mut c_void,
    preview: bool,
) -> i32 {
    unsafe {
        let mut result = 0;
        if reovim_do_cmdline_start() == 0 {
            crate::message::emsg(dispatch_error_text(1));
            return result;
        }
        let mut error = ptr::null();
        let mut saved = super::ex_docmd_retired::empty_native_modifiers();
        ptr::copy_nonoverlapping(native::modifiers(), &raw mut saved, 1);
        ptr::copy_nonoverlapping(info.cast::<NativeModifiers>(), native::modifiers(), 1);
        reovim_apply_cmdmod(native::modifiers());
        let mut stack = ConditionalStack::default();
        'execute: {
            let buffer = super::ranges::cur_buffer();
            let terminal = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::TERMINAL);
            if super::ranges::live_buffer().modifiable() == 0
                && (*e).argt & id(15) as u32 != 0
                && !(!terminal.is_null() && ((*e).cmdidx == id(16) || (*e).cmdidx == id(17)))
            {
                error = dispatch_error_text(2);
                break 'execute;
            }
            if (*e).cmdidx >= 0 {
                if reovim_base::editor_globals::cmdwin_type() != 0 && (*e).argt & id(18) as u32 == 0
                {
                    error = dispatch_error_text(3);
                    break 'execute;
                }
                if native::text_locked() && (*e).argt & id(19) as u32 == 0 {
                    error = super::ex_docmd_retired::reovim_dispatch_locked_message();
                    break 'execute;
                }
            }
            if (*e).argt & id(18) as u32 == 0
                && (*e).cmdidx != id(20)
                && (*e).cmdidx != id(21)
                && !((*e).cmdidx == id(22) && *(*e).arg == 0)
                && (*e).cmdidx >= 0
                && native::buffer_locked()
            {
                break 'execute;
            }
            reovim_cmd_correct_range(e);
            if (*e).cmdidx == id(23) && (*e).addr_count > 0 {
                error = reovim_range_without_command(e);
                break 'execute;
            }
            if ((*e).argt & id(24) as u32 != 0 || (*e).addr_count >= 2)
                && reovim_base::editor_globals::global_busy() == 0
                && (*e).addr_type == id(25)
            {
                super::ex_docmd_retired::hasFolding(
                    super::ranges::cur_window().cast(),
                    (*e).line1,
                    ptr::addr_of_mut!((*e).line1),
                    ptr::null_mut(),
                );
                super::ex_docmd_retired::hasFolding(
                    super::ranges::cur_window().cast(),
                    (*e).line2,
                    ptr::null_mut(),
                    ptr::addr_of_mut!((*e).line2),
                );
            }
            if reovim_cmd_parse_count(e, &mut error, true) == 0 {
                break 'execute;
            }
            (*e).cstack = (&raw mut stack).cast();
            reovim_execute_cmd_body(&mut result, e, &mut error, preview);
        }
        if !error.is_null() && *error != 0 {
            crate::message::emsg(error);
        }
        reovim_undo_cmdmod(native::modifiers());
        ptr::copy_nonoverlapping(&raw const saved, native::modifiers(), 1);
        reovim_do_cmdline_end();
        result
    }
}
