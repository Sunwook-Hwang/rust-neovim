//! Modifier application and builtin/user-command dispatch compose Rust parser kernels.
use super::{
    ex_docmd_retired::dispatch_native as native,
    filename::reovim_expand_filename,
    operations::reovim_ex_print,
    ranges::{
        Exarg, correct_zero_range, lines, reovim_cmd_correct_range, reovim_cmd_invalid_range,
        reovim_cmd_parse_count, reovim_cmd_shift_args,
    },
    services::{reovim_do_cmdline_end, reovim_do_cmdline_start},
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::conditionals::ConditionalStack,
    garray::string_len,
    regex::Match,
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_features::ex_command::ExCommand;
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
fn dispatch_error_text(kind: i32) -> &'static core::ffi::CStr {
    match kind {
        0 => c"E16: Invalid range",
        1 => c"E169: Command too recursive",
        2 => c"E21: Cannot make changes, 'modifiable' is off",
        _ => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits",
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
            super::ex_docmd_retired::reovim_dispatch_eventignore(Some(c"all"));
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
            super::ex_docmd_retired::reovim_dispatch_eventignore(Some(CStr::from_ptr(
                (*mods).saved_eventignore.cast(),
            )));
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
pub(crate) fn reovim_range_without_command(e: &mut ExCommand<'_>) -> *mut u8 {
    let mut error = ptr::null_mut();
    if e.cmd().first() == Some(&b'|')
        || (reovim_base::editor_globals::exmode_active()
            && e.cmd.cast_const() != super::parser::EXMODE_PLUS.as_ptr().wrapping_add(1).cast())
    {
        e.set_cmdidx(id(5));
        e.set_argt(id(6) as u32);
        error = reovim_cmd_invalid_range(e);
        if error.is_null() {
            let (mut line1, mut line2) = (e.line1, e.line2);
            correct_zero_range(e.argt, &mut line1, &mut line2);
            e.set_line1(line1);
            e.set_line2(line2);
        }
        if error.is_null() {
            reovim_ex_print(e);
        }
    } else if e.addr_count != 0 {
        let line2 = e.line2.min(lines());
        e.set_line2(line2);
        if line2 < 0 {
            error = dispatch_error_text(0).as_ptr().cast_mut().cast();
        } else {
            if let Some(mut win) = crate::value::window::host::curwin_live_mut() {
                let mut pos = win.read(reovim_state::typed_refs::win::CURSOR);
                pos.line = if line2 == 0 { 1 } else { line2 };
                win.write(reovim_state::typed_refs::win::CURSOR, pos);
            }
            crate::command::ex_docmd_retired::beginline(id(7));
        }
    }
    error
}
/// # Safety
/// `cmdlinep`, `args` and `arglens` of `e` follow the contract of the live command line.
pub(crate) unsafe fn reovim_execute_cmd_body(
    result: &mut i32,
    e: &mut ExCommand<'_>,
    error: &mut *const u8,
    preview: bool,
) -> i32 {
    // SAFETY: `ExCommand` upholds the live `Exarg` contract for filename/buffer/command dispatch.
    unsafe {
        let raw = e.as_mut_ptr();
        if (*raw).argt & id(8) as u32 != 0
            && let Err(message) = reovim_expand_filename(e)
        {
            *error = message.map_or(ptr::null(), |message| message.as_ptr().cast());
            return 0;
        }
        let raw = e.as_mut_ptr();
        if (*raw).argt & id(9) as u32 != 0
            && *(*raw).arg != 0
            && (*raw).addr_count == 0
            && (*raw).cmdidx >= 0
        {
            if (*raw).args.is_null() {
                let mut p;
                if (10..13).any(|i| (*raw).cmdidx == id(i)) {
                    p = crate::text::reovim_text_skip_escaped((*raw).arg);
                } else {
                    p = (*raw).arg.add(string_len((*raw).arg));
                    while p > (*raw).arg && matches!(*p.sub(1), b' ' | b'\t') {
                        p = p.sub(1);
                    }
                }
                (*raw).line2 = super::ex_docmd_retired::buflist_findpat(
                    (*raw).arg,
                    p,
                    (*raw).argt & id(13) as u32 != 0,
                    false,
                    false,
                );
                (*raw).addr_count = 1;
                (*raw).arg = crate::text::reovim_text_skipwhite(p);
            } else {
                (*raw).line2 = super::ex_docmd_retired::buflist_findpat(
                    *(*raw).args,
                    (*(*raw).args).add(*(*raw).arglens),
                    (*raw).argt & id(13) as u32 != 0,
                    false,
                    false,
                );
                (*raw).addr_count = 1;
                reovim_cmd_shift_args(raw);
            }
            if (*raw).line2 < 0 {
                return 0;
            }
        }
        if (*raw).cmdidx == id(14) && (*native::modifiers()).error_silent > 0 {
            reovim_base::editor_globals::set_emsg_silent(
                (reovim_base::editor_globals::emsg_silent() - (*native::modifiers()).error_silent)
                    .max(0),
            );
            (*native::modifiers()).error_silent = 0;
        }
        if (*raw).cmdidx < 0 {
            *result = super::ex_docmd_retired::do_ucmd(&mut *raw, preview);
            return 1;
        }
        (*raw).errmsg = ptr::null_mut();
    }
    let definition = &super::lookup::commands()[e.cmdidx as usize];
    if !preview {
        super::handlers::run(definition.handler, e);
    } else if let Some(callback) = definition.preview {
        *result = super::handlers::preview(
            callback,
            e,
            super::ex_docmd_retired::cmdpreview_get_ns(),
            native::preview_buffer(),
        );
    }
    if !e.errmsg.is_null() {
        *error = e.errmsg;
    }
    1
}
/// # Safety
/// CmdParseInfo begins with Native cmdmod_T; raw copies preserve potentially inactive regex capture bytes without reading them.
pub unsafe extern "C-unwind" fn reovim_execute_cmd(
    e: *mut Exarg,
    info: *mut c_void,
    preview: bool,
) -> i32 {
    let _script = reovim_base::own_work::Script::runs();
    unsafe {
        let mut result = 0;
        if reovim_do_cmdline_start() == 0 {
            crate::message::emsg_cstr(dispatch_error_text(1));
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
                error = dispatch_error_text(2).as_ptr().cast();
                break 'execute;
            }
            if (*e).cmdidx >= 0 {
                if reovim_base::editor_globals::cmdwin_type() != 0 && (*e).argt & id(18) as u32 == 0
                {
                    error = dispatch_error_text(3).as_ptr().cast();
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
            reovim_cmd_correct_range(&mut *e);
            if (*e).cmdidx == id(23) && (*e).addr_count > 0 {
                error = reovim_range_without_command(&mut ExCommand::new(&mut *e));
                break 'execute;
            }
            if ((*e).argt & id(24) as u32 != 0 || (*e).addr_count >= 2)
                && reovim_base::editor_globals::global_busy() == 0
                && (*e).addr_type == id(25)
            {
                crate::fold::has_folding(
                    super::ranges::live_window(),
                    (*e).line1,
                    Some(&mut (*e).line1),
                    None,
                );
                crate::fold::has_folding(
                    super::ranges::live_window(),
                    (*e).line2,
                    None,
                    Some(&mut (*e).line2),
                );
            }
            if let Err(text) = reovim_cmd_parse_count(&mut ExCommand::new(&mut *e), true) {
                error = text;
                break 'execute;
            }
            (*e).cstack = (&raw mut stack).cast();
            reovim_execute_cmd_body(
                &mut result,
                &mut ExCommand::new(&mut *e),
                &mut error,
                preview,
            );
        }
        if !error.is_null() && *error != 0 {
            crate::message::emsg_cstr(core::ffi::CStr::from_ptr(error.cast()));
        }
        reovim_undo_cmdmod(native::modifiers());
        ptr::copy_nonoverlapping(&raw const saved, native::modifiers(), 1);
        reovim_do_cmdline_end();
        result
    }
}
