//! One-command execution composes Rust parsing, range, argument and dispatch controllers.
use super::{
    arguments::*,
    dispatch::*,
    filename::*,
    lines::{Getter, reovim_cmd_getline_equal},
    lookup::*,
    normal::reovim_ex_profile_command,
    operations::cursor,
    parser::*,
    ranges::*,
};
use crate::command::ex_docmd_retired::dispatch_native;
use crate::command::ex_docmd_retired::normal_native;
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz},
    ex_eval::{
        cleanup::ConditionalStack,
        lifecycle::{reovim_do_errthrow, reovim_do_intthrow},
        reovim_aborting,
    },
    garray::string_len,
    text::reovim_text_skipwhite,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
fn error_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"E464: Ambiguous use of user-defined command"
            .as_ptr()
            .cast(),
        1 => c"E492: Not an editor command".as_ptr().cast(),
        2 => c"E48: Not allowed in sandbox".as_ptr().cast(),
        3 => c"E21: Cannot make changes, 'modifiable' is off"
            .as_ptr()
            .cast(),
        4 => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
            .as_ptr()
            .cast(),
        5 => c"E481: No range allowed".as_ptr().cast(),
        6 => c"E477: No ! allowed".as_ptr().cast(),
        7 => c"E493: Backwards range given".as_ptr().cast(),
        8 => c"E474: Invalid argument".as_ptr().cast(),
        9 => c"E494: Use w or w>>".as_ptr().cast(),
        _ => c"E471: Argument required".as_ptr().cast(),
    }
}
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_command_execution_ids[i]
}
// Native globals formerly reached through ExecutionHost; casts match the retired initializer.
pub(super) fn nesting() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::ex_nesting_level).cast::<i32>()
}
pub(super) fn syntax_error() -> *mut bool {
    (&raw mut crate::startup::globals_retired::did_emsg_syntax).cast::<bool>()
}
fn exiting() -> *const bool {
    (&raw const crate::startup::globals_retired::exiting).cast::<bool>()
}
const TERMINAL_OFFSET: usize = 12480;
unsafe fn copy_error(source: *const u8, io: *mut u8, size: usize) {
    unsafe {
        let count = string_len(source).min(size - 1);
        ptr::copy_nonoverlapping(source, io, count);
        *io.add(count) = 0;
    }
}
/// # Safety
/// Command bytes and Native globals remain live throughout synchronous callbacks; modifiers are copied as raw bytes to preserve inactive capture storage.
pub unsafe extern "C-unwind" fn reovim_do_one_cmd(
    cmdline: *mut *mut u8,
    flags: i32,
    stack: *mut ConditionalStack,
    getter: Option<Getter>,
    cookie: *mut c_void,
) -> *mut u8 {
    unsafe {
        let r = &*dispatch_native::range();
        let l = &*r.lookup();
        let a = &*l.arguments();
        let life = &*normal_native::exceptions();
        let ex = &*life.primitive();
        let saved_register = *normal_native::register();
        let saved_pending = *normal_native::pending_register();
        let mut e: Exarg = core::mem::zeroed();
        e.line1 = 1;
        e.line2 = 1;
        *nesting() += 1;
        let raw_getter = getter.map_or(ptr::null(), |g| g as *const c_void);
        if *(*normal_native::lifecycle()).quit_more() != 0
            && !reovim_cmd_getline_equal(raw_getter, cookie, normal_native::function_getter())
            && !reovim_cmd_getline_equal(
                raw_getter,
                cookie,
                crate::autocmd::retired::getnextac as *const c_void,
            )
        {
            *(*normal_native::lifecycle()).quit_more() -= 1;
        }
        let mut saved_mods = MaybeUninit::<NativeModifiers>::uninit();
        ptr::copy_nonoverlapping(dispatch_native::modifiers(), saved_mods.as_mut_ptr(), 1);
        let mut error: *const u8 = ptr::null();
        'command: {
            if **cmdline == b'#' && *(*cmdline).add(1) == b'!' {
                break 'command;
            }
            e.cmd = *cmdline;
            e.cmdlinep = cmdline;
            e.ea_getline = raw_getter;
            e.cookie = cookie;
            e.cstack = stack.cast();
            if reovim_parse_modifiers(&mut e, &mut error, dispatch_native::modifiers(), false) == 0
            {
                break 'command;
            }
            reovim_apply_cmdmod(dispatch_native::modifiers());
            let after_modifier = e.cmd;
            e.skip = (*ex.errors() != 0
                || *ex.interrupted()
                || *ex.thrown()
                || ((*stack).index >= 0 && (*stack).flags[(*stack).index as usize] & 2 == 0))
                as i32;
            let mut tail = reovim_cmd_after_range((&mut e as *mut Exarg).cast(), r.lookup());
            reovim_ex_profile_command(&e, stack.cast(), getter, cookie);
            if !*exiting() {
                super::ex_docmd_retired::dbg_check_breakpoint(&mut e);
            }
            if e.skip == 0 && *ex.interrupted() {
                e.skip = 1;
                reovim_do_intthrow(stack.cast(), normal_native::exceptions());
            }
            reovim_cmd_set_address(&mut e, tail, dispatch_native::range());
            if reovim_parse_address(&mut e, &mut error, false) == 0 {
                break 'command;
            }
            e.cmd = super::colon_white(e.cmd, true);
            if *e.cmd == 0 || *e.cmd == b'"' {
                if e.skip == 0 {
                    error = reovim_range_without_command(&mut e);
                }
                break 'command;
            }
            e.nextcmd = reovim_cmd_check_nextcmd(e.cmd);
            if !e.nextcmd.is_null() {
                if e.skip == 0 {
                    error = reovim_range_without_command(&mut e);
                }
                break 'command;
            }
            if !tail.is_null()
                && e.cmdidx == l.count()
                && e.skip == 0
                && (*e.cmd).is_ascii_uppercase()
                && crate::autocmd::dispatch::direct::has_event(id(15))
            {
                let mut end = e.cmd;
                while (*end).is_ascii_alphanumeric() {
                    end = end.add(1);
                }
                let name = reovim_xmemdupz(
                    e.cmd.cast(),
                    end.offset_from(e.cmd) as usize,
                    a.allocation(),
                )
                .cast::<u8>();
                let result = i32::from(crate::autocmd::apply_autocmds(
                    id(15),
                    name,
                    name,
                    true,
                    ptr::null_mut(),
                ));
                reovim_xfree(name.cast(), a.allocation());
                tail = if result != 0 && !reovim_aborting(life.primitive()) {
                    reovim_cmd_find_ex_command(
                        (&mut e as *mut Exarg).cast(),
                        ptr::null_mut(),
                        r.lookup(),
                    )
                } else {
                    e.cmd
                };
            }
            if tail.is_null() {
                if e.skip == 0 {
                    error = error_text(0);
                }
                break 'command;
            }
            if e.cmdidx == l.count() {
                if e.skip == 0 {
                    copy_error(
                        error_text(1),
                        crate::command::ex_docmd_retired::filename_native::io(),
                        crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                    );
                    let name = if after_modifier.is_null() {
                        *cmdline
                    } else {
                        after_modifier
                    };
                    if flags & id(0) == 0 {
                        reovim_append_command(name);
                    }
                    error = crate::command::ex_docmd_retired::filename_native::io();
                    *syntax_error() = true;
                    reovim_verify_command(name);
                }
                break 'command;
            }
            let ni = reovim_cmd_is_ni(e.cmdidx, r.lookup());
            e.forceit =
                reovim_cmd_parse_bang((&e as *const Exarg).cast(), &mut tail, l.arguments()) as i32;
            if e.cmdidx >= 0 {
                e.argt = (*l.commands().add(e.cmdidx as usize)).flags;
            }
            if e.skip == 0 {
                if *dispatch_native::sandbox() != 0 && e.argt & 0x40000 == 0 {
                    error = error_text(2);
                    break 'command;
                }
                let terminal = *(*r.buffer())
                    .cast::<u8>()
                    .add(TERMINAL_OFFSET)
                    .cast::<*mut c_void>();
                if !crate::command::ex_docmd_retired::reovim_dispatch_modifiable(*r.buffer())
                    && e.argt & 0x100000 != 0
                    && !(!terminal.is_null() && (e.cmdidx == id(1) || e.cmdidx == id(2)))
                {
                    error = error_text(3);
                    break 'command;
                }
                if e.cmdidx >= 0 {
                    if *dispatch_native::command_window() != 0 && e.argt & 0x80000 == 0 {
                        error = error_text(4);
                        break 'command;
                    }
                    if dispatch_native::text_locked() && e.argt & 0x1000000 == 0 {
                        error = crate::command::ex_docmd_retired::reovim_dispatch_locked_message();
                        break 'command;
                    }
                }
                if e.argt & 0x80000 == 0
                    && e.cmdidx != id(3)
                    && e.cmdidx != id(4)
                    && e.cmdidx != id(5)
                    && e.cmdidx >= 0
                    && dispatch_native::buffer_locked()
                {
                    break 'command;
                }
                if !ni && e.argt & 1 == 0 && e.addr_count > 0 {
                    error = error_text(5);
                    break 'command;
                }
            }
            if !ni && e.argt & 2 == 0 && e.forceit != 0 {
                error = error_text(6);
                break 'command;
            }
            if e.skip == 0 && !ni && e.argt & 1 != 0 {
                if *dispatch_native::global_busy() == 0 && e.line1 > e.line2 {
                    if *dispatch_native::silent() == 0 {
                        if flags & id(0) != 0 || *dispatch_native::exmode() {
                            error = error_text(7);
                            break 'command;
                        }
                        if super::ex_docmd_retired::reovim_command_execution_ask() != b'y' as i32 {
                            break 'command;
                        }
                    }
                    core::mem::swap(&mut e.line1, &mut e.line2);
                }
                error = reovim_cmd_invalid_range(&mut e, dispatch_native::range());
                if !error.is_null() {
                    break 'command;
                }
            }
            if e.addr_type == 10 && e.addr_count == 0 {
                e.line2 = 1;
            }
            reovim_cmd_correct_range(&mut e);
            if (e.argt & 0x40 != 0 || e.addr_count >= 2)
                && *dispatch_native::global_busy() == 0
                && e.addr_type == 0
            {
                crate::command::ex_docmd_retired::hasFolding(
                    *r.window(),
                    e.line1,
                    &mut e.line1,
                    ptr::null_mut(),
                );
                crate::command::ex_docmd_retired::hasFolding(
                    *r.window(),
                    e.line2,
                    ptr::null_mut(),
                    &mut e.line2,
                );
            }
            tail = reovim_replace_makeprg(&mut e, tail, cmdline);
            if tail.is_null() {
                break 'command;
            }
            e.arg = if e.cmdidx == id(6) {
                tail
            } else {
                reovim_text_skipwhite(tail)
            };
            if e.cmdidx == id(5) && *e.arg != 0 && dispatch_native::buffer_locked() {
                break 'command;
            }
            if e.argt & 0x20000 != 0 {
                while *e.arg == b'+' && *e.arg.add(1) == b'+' {
                    if reovim_cmd_getargopt((&mut e as *mut Exarg).cast(), l.arguments()) == 0
                        && !ni
                    {
                        error = error_text(8);
                        break 'command;
                    }
                }
            }
            if e.cmdidx == id(7) || e.cmdidx == id(8) {
                if *e.arg == b'>' {
                    e.arg = e.arg.add(1);
                    if *e.arg != b'>' {
                        error = error_text(9);
                        break 'command;
                    }
                    e.arg = reovim_text_skipwhite(e.arg.add(1));
                    e.append = 1;
                } else if *e.arg == b'!' && e.cmdidx == id(7) {
                    e.arg = e.arg.add(1);
                    e.usefilter = 1;
                }
            } else if e.cmdidx == id(9) {
                if e.forceit != 0 {
                    e.usefilter = 1;
                    e.forceit = 0;
                } else if *e.arg == b'!' {
                    e.arg = e.arg.add(1);
                    e.usefilter = 1;
                }
            } else if e.cmdidx == id(10) || e.cmdidx == id(11) {
                e.amount = 1;
                while *e.arg == *e.cmd {
                    e.arg = e.arg.add(1);
                    e.amount += 1;
                }
                e.arg = reovim_text_skipwhite(e.arg);
            }
            if e.argt & 0x4000 != 0 && e.usefilter == 0 {
                e.do_ecmd_cmd = reovim_cmd_getargcmd(&mut e.arg, l.arguments());
            }
            if e.argt & 0x100 != 0 && e.usefilter == 0 {
                reovim_separate_nextcmd(&mut e);
            } else if e.cmdidx == id(6) || (12..15).any(|i| e.cmdidx == id(i)) || e.usefilter != 0 {
                let mut s = e.arg;
                while *s != 0 {
                    if *s == b'\\' && *s.add(1) == b'\n' {
                        ptr::copy(s.add(1), s, string_len(s.add(1)) + 1);
                    } else if *s == b'\n' {
                        e.nextcmd = s.add(1);
                        *s = 0;
                        break;
                    }
                    s = s.add(1);
                }
            }
            if e.argt & 0x20 != 0 && e.addr_count == 0 {
                reovim_cmd_all_range(&mut e, dispatch_native::range());
            }
            reovim_cmd_parse_register((&mut e as *mut Exarg).cast(), l.arguments());
            if reovim_cmd_parse_count(&mut e, &mut error, true, dispatch_native::range()) == 0 {
                break 'command;
            }
            if e.argt & 0x200000 != 0 {
                reovim_cmd_get_flags((&mut e as *mut Exarg).cast(), l.arguments());
            }
            if !ni
                && e.argt & 4 == 0
                && *e.arg != 0
                && *e.arg != b'"'
                && (*e.arg != b'|' || e.argt & 0x100 == 0)
            {
                error = super::services::reovim_ex_errmsg(
                    c"E488: Trailing characters: %s".as_ptr().cast(),
                    e.arg,
                    dispatch_native::services(),
                );
                break 'command;
            }
            if !ni && e.argt & 0x80 != 0 && *e.arg == 0 {
                error = error_text(10);
                break 'command;
            }
            if reovim_skip_command(&e) {
                break 'command;
            }
            let mut result = 0;
            if reovim_execute_cmd_body(&mut result, &mut e, &mut error, false) == 0 {
                break 'command;
            }
            if *ex.rethrow() {
                (life.do_throw())(stack.cast());
            } else if *normal_native::check_stack() {
                if crate::runtime::lines::reovim_source_finished(getter, cookie) {
                    super::ex_docmd_retired::do_finish(&mut e, true);
                } else if reovim_cmd_getline_equal(
                    raw_getter,
                    cookie,
                    normal_native::function_getter(),
                ) && super::ex_docmd_retired::current_func_returned() != 0
                {
                    super::ex_docmd_retired::do_return(&mut e, true, false, ptr::null_mut());
                }
            }
            *ex.rethrow() = false;
            *normal_native::check_stack() = false;
        }
        let position = cursor(&*dispatch_native::operations());
        if (*position).line == 0 {
            (*position).line = 1;
            (*position).col = 0;
        }
        if !error.is_null() && *error != 0 && *ex.errors() == 0 {
            if flags & id(0) != 0 {
                if error != crate::command::ex_docmd_retired::filename_native::io() {
                    copy_error(
                        error,
                        crate::command::ex_docmd_retired::filename_native::io(),
                        crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                    );
                    error = crate::command::ex_docmd_retired::filename_native::io();
                }
                reovim_append_command(*e.cmdlinep);
            }
            crate::message::emsg(error);
        }
        reovim_do_errthrow(
            stack.cast(),
            if e.cmdidx != l.count() && e.cmdidx >= 0 {
                (*l.commands().add(e.cmdidx as usize)).name
            } else {
                ptr::null()
            },
            normal_native::exceptions(),
        );
        reovim_undo_cmdmod(dispatch_native::modifiers());
        ptr::copy_nonoverlapping(saved_mods.as_ptr(), dispatch_native::modifiers(), 1);
        *normal_native::register() = saved_register;
        *normal_native::pending_register() = saved_pending;
        if !e.nextcmd.is_null() && *e.nextcmd == 0 {
            e.nextcmd = ptr::null_mut();
        }
        *nesting() -= 1;
        reovim_xfree(e.cmdline_tofree.cast(), a.allocation());
        e.nextcmd
    }
}
