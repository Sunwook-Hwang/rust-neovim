//! Modifier application and builtin/user-command dispatch compose Rust parser kernels.
use super::{
    filename::{FilenameHost, reovim_expand_filename},
    operations::{OperationHost, cursor, reovim_ex_print},
    ranges::{
        Exarg, RangeHost, lines, reovim_cmd_correct_range, reovim_cmd_invalid_range,
        reovim_cmd_parse_count, reovim_cmd_shift_args,
    },
    services::{ServiceHost, reovim_do_cmdline_end, reovim_do_cmdline_start},
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::cleanup::ConditionalStack,
    garray::string_len,
    regex::{Match, Prog},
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
#[repr(C)]
pub struct DispatchHost {
    pub range: *const RangeHost,
    pub operations: *const OperationHost,
    pub filename: *const FilenameHost,
    pub services: *const ServiceHost,
    pub modifiers: *mut NativeModifiers,
    pub ids: *const i32,
    pub offsets: *const usize,
    pub sandbox: *mut i32,
    pub verbose: *mut i64,
    pub silent: *mut i32,
    pub scroll: *mut i32,
    pub error_silent: *mut i32,
    pub errors: *const i32,
    pub message_col: *mut i32,
    pub eventignore: *const *mut u8,
    pub exmode: *const bool,
    pub exmode_plus: *mut u8,
    pub command_window: *const i32,
    pub global_busy: *const i32,
    pub set_eventignore: unsafe extern "C" fn(*const u8),
    pub free_regexp: unsafe extern "C" fn(*mut Prog),
    pub redirecting: unsafe extern "C" fn() -> i32,
    pub modifiable: unsafe extern "C" fn(*const c_void) -> bool,
    pub text_locked: unsafe extern "C-unwind" fn() -> bool,
    pub locked_message: unsafe extern "C" fn() -> *const u8,
    pub buffer_locked: unsafe extern "C-unwind" fn() -> bool,
    pub folding: unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut i32) -> bool,
    pub buffer_pattern: unsafe extern "C" fn(*const u8, *const u8, bool, bool, bool) -> i32,
    pub user_command: unsafe extern "C-unwind" fn(*mut Exarg, bool) -> i32,
    pub preview_namespace: unsafe extern "C" fn() -> i32,
    pub preview_buffer: unsafe extern "C" fn() -> i32,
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
unsafe fn id(h: &DispatchHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn allocation(h: &DispatchHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*h.range).lookup).arguments).allocation }
}
/// # Safety
/// Modifiers refer to live Native state; only the initialized regprog slot is read from the capture structure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_apply_cmdmod(
    mods: *mut NativeModifiers,
    host: *const DispatchHost,
) {
    unsafe {
        let h = &*host;
        if (*mods).flags & id(h, 0) != 0 && (*mods).sandbox == 0 {
            *h.sandbox += 1;
            (*mods).sandbox = 1;
        }
        if (*mods).verbose > 0 {
            if (*mods).saved_verbose == 0 {
                (*mods).saved_verbose = *h.verbose + 1;
            }
            *h.verbose = i64::from((*mods).verbose) - 1;
        }
        if (*mods).flags & (id(h, 1) | id(h, 2)) != 0 && (*mods).saved_silent == 0 {
            (*mods).saved_silent = *h.silent + 1;
            (*mods).saved_scroll = *h.scroll;
        }
        if (*mods).flags & id(h, 1) != 0 {
            *h.silent += 1;
        }
        if (*mods).flags & id(h, 2) != 0 {
            *h.silent = 0;
        }
        if (*mods).flags & id(h, 3) != 0 {
            *h.error_silent += 1;
            (*mods).error_silent += 1;
        }
        if (*mods).flags & id(h, 4) != 0 && (*mods).saved_eventignore.is_null() {
            (*mods).saved_eventignore = reovim_xstrdup(*h.eventignore, allocation(h));
            (h.set_eventignore)(c"all".as_ptr().cast());
        }
    }
}
/// # Safety
/// Modifier-owned pattern/regexp/eventignore values are released once after execution, preserving message counters.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_cmdmod(mods: *mut NativeModifiers, host: *const DispatchHost) {
    unsafe {
        let h = &*host;
        if (*mods).saved_verbose > 0 {
            *h.verbose = (*mods).saved_verbose - 1;
            (*mods).saved_verbose = 0;
        }
        if (*mods).sandbox != 0 {
            *h.sandbox -= 1;
            (*mods).sandbox = 0;
        }
        if !(*mods).saved_eventignore.is_null() {
            (h.set_eventignore)((*mods).saved_eventignore);
            crate::options::strings::free_string_option((*mods).saved_eventignore);
            (*mods).saved_eventignore = ptr::null_mut();
        }
        reovim_xfree((*mods).filter_pattern.cast(), allocation(h));
        (h.free_regexp)(ptr::addr_of!((*(*mods).filter_match.as_ptr()).prog).read());
        if (*mods).saved_silent > 0 {
            if *h.errors == 0 || *h.silent > (*mods).saved_silent - 1 {
                *h.silent = (*mods).saved_silent - 1;
            }
            *h.error_silent = (*h.error_silent - (*mods).error_silent).max(0);
            *h.scroll = (*mods).saved_scroll;
            if (h.redirecting)() != 0 {
                *h.message_col = 0;
            }
            (*mods).saved_silent = 0;
            (*mods).error_silent = 0;
        }
    }
}
/// # Safety
/// Exarg points inside a live command line; current buffer/window fields remain Native-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_range_without_command(
    e: *mut Exarg,
    host: *const DispatchHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut error = ptr::null_mut();
        if *(*e).cmd == b'|' || (*h.exmode && (*e).cmd != h.exmode_plus.add(1)) {
            (*e).cmdidx = id(h, 5);
            (*e).argt = id(h, 6) as u32;
            error = reovim_cmd_invalid_range(e, h.range);
            if error.is_null() {
                reovim_cmd_correct_range(e);
                reovim_ex_print(e, h.operations);
            }
        } else if (*e).addr_count != 0 {
            (*e).line2 = (*e).line2.min(lines(&*h.range));
            if (*e).line2 < 0 {
                error = dispatch_error_text(0).cast_mut();
            } else {
                (*cursor(&*h.operations)).line = if (*e).line2 == 0 { 1 } else { (*e).line2 };
                ((*h.operations).begin)(id(h, 7));
            }
        }
        error
    }
}
/// # Safety
/// Builtin table entries have validated callable signatures; Native preview IDs and user-command services remain synchronous.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_execute_cmd_body(
    result: *mut i32,
    e: *mut Exarg,
    error: *mut *const u8,
    preview: bool,
    host: *const DispatchHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*e).argt & id(h, 8) as u32 != 0
            && reovim_expand_filename(e, (*e).cmdlinep, error, h.filename) == 0
        {
            return 0;
        }
        if (*e).argt & id(h, 9) as u32 != 0
            && *(*e).arg != 0
            && (*e).addr_count == 0
            && (*e).cmdidx >= 0
        {
            if (*e).args.is_null() {
                let mut p;
                if (10..13).any(|i| (*e).cmdidx == id(h, i)) {
                    p = crate::text::reovim_text_skip_escaped((*e).arg);
                } else {
                    p = (*e).arg.add(string_len((*e).arg));
                    while p > (*e).arg && matches!(*p.sub(1), b' ' | b'\t') {
                        p = p.sub(1);
                    }
                }
                (*e).line2 = (h.buffer_pattern)(
                    (*e).arg,
                    p,
                    (*e).argt & id(h, 13) as u32 != 0,
                    false,
                    false,
                );
                (*e).addr_count = 1;
                (*e).arg = crate::text::reovim_text_skipwhite(p);
            } else {
                (*e).line2 = (h.buffer_pattern)(
                    *(*e).args,
                    (*(*e).args).add(*(*e).arglens),
                    (*e).argt & id(h, 13) as u32 != 0,
                    false,
                    false,
                );
                (*e).addr_count = 1;
                reovim_cmd_shift_args(e, h.range);
            }
            if (*e).line2 < 0 {
                return 0;
            }
        }
        if (*e).cmdidx == id(h, 14) && (*h.modifiers).error_silent > 0 {
            *h.error_silent = (*h.error_silent - (*h.modifiers).error_silent).max(0);
            (*h.modifiers).error_silent = 0;
        }
        if (*e).cmdidx < 0 {
            *result = (h.user_command)(e, preview);
        } else {
            (*e).errmsg = ptr::null_mut();
            let definition = (*(*h.range).lookup).commands.add((*e).cmdidx as usize);
            if preview {
                let callback: unsafe extern "C-unwind" fn(*mut Exarg, i32, i32) -> i32 =
                    mem::transmute((*definition).preview);
                *result = callback(e, (h.preview_namespace)(), (h.preview_buffer)());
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_execute_cmd(
    e: *mut Exarg,
    info: *mut c_void,
    preview: bool,
    host: *const DispatchHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut result = 0;
        if reovim_do_cmdline_start(h.services) == 0 {
            crate::message::emsg(dispatch_error_text(1));
            return result;
        }
        let mut error = ptr::null();
        let mut saved = mem::MaybeUninit::<NativeModifiers>::uninit();
        ptr::copy_nonoverlapping(h.modifiers, saved.as_mut_ptr(), 1);
        ptr::copy_nonoverlapping(info.cast::<NativeModifiers>(), h.modifiers, 1);
        reovim_apply_cmdmod(h.modifiers, host);
        let mut stack = mem::MaybeUninit::<ConditionalStack>::uninit();
        'execute: {
            let buffer = *(*h.range).buffer;
            let terminal = *buffer.cast::<u8>().add(*h.offsets).cast::<*mut c_void>();
            if !(h.modifiable)(buffer)
                && (*e).argt & id(h, 15) as u32 != 0
                && !(!terminal.is_null() && ((*e).cmdidx == id(h, 16) || (*e).cmdidx == id(h, 17)))
            {
                error = dispatch_error_text(2);
                break 'execute;
            }
            if (*e).cmdidx >= 0 {
                if *h.command_window != 0 && (*e).argt & id(h, 18) as u32 == 0 {
                    error = dispatch_error_text(3);
                    break 'execute;
                }
                if (h.text_locked)() && (*e).argt & id(h, 19) as u32 == 0 {
                    error = (h.locked_message)();
                    break 'execute;
                }
            }
            if (*e).argt & id(h, 18) as u32 == 0
                && (*e).cmdidx != id(h, 20)
                && (*e).cmdidx != id(h, 21)
                && !((*e).cmdidx == id(h, 22) && *(*e).arg == 0)
                && (*e).cmdidx >= 0
                && (h.buffer_locked)()
            {
                break 'execute;
            }
            reovim_cmd_correct_range(e);
            if (*e).cmdidx == id(h, 23) && (*e).addr_count > 0 {
                error = reovim_range_without_command(e, host);
                break 'execute;
            }
            if ((*e).argt & id(h, 24) as u32 != 0 || (*e).addr_count >= 2)
                && *h.global_busy == 0
                && (*e).addr_type == id(h, 25)
            {
                (h.folding)(
                    *(*h.range).window,
                    (*e).line1,
                    ptr::addr_of_mut!((*e).line1),
                    ptr::null_mut(),
                );
                (h.folding)(
                    *(*h.range).window,
                    (*e).line2,
                    ptr::null_mut(),
                    ptr::addr_of_mut!((*e).line2),
                );
            }
            if reovim_cmd_parse_count(e, &mut error, true, h.range) == 0 {
                break 'execute;
            }
            ptr::write_bytes(stack.as_mut_ptr(), 0, 1);
            ptr::addr_of_mut!((*stack.as_mut_ptr()).index).write(-1);
            (*e).cstack = stack.as_mut_ptr().cast();
            reovim_execute_cmd_body(&mut result, e, &mut error, preview, host);
        }
        if !error.is_null() && *error != 0 {
            crate::message::emsg(error);
        }
        reovim_undo_cmdmod(h.modifiers, host);
        ptr::copy_nonoverlapping(saved.as_ptr(), h.modifiers, 1);
        reovim_do_cmdline_end(h.services);
        result
    }
}

crate::foundations::layout!(
    reovim_ex_dispatch_nativemodifiers_layout,
    NativeModifiers {
        flags,
        split,
        tab,
        filter_pattern,
        filter_match,
        filter_force,
        verbose,
        saved_eventignore,
        sandbox,
        saved_verbose,
        saved_silent,
        saved_scroll,
        error_silent
    }
);

crate::foundations::layout!(
    reovim_ex_dispatch_dispatchhost_layout,
    DispatchHost {
        range,
        operations,
        filename,
        services,
        modifiers,
        ids,
        offsets,
        sandbox,
        verbose,
        silent,
        scroll,
        error_silent,
        errors,
        message_col,
        eventignore,
        exmode,
        exmode_plus,
        command_window,
        global_busy,
        set_eventignore,
        free_regexp,
        redirecting,
        modifiable,
        text_locked,
        locked_message,
        buffer_locked,
        folding,
        buffer_pattern,
        user_command,
        preview_namespace,
        preview_buffer
    }
);
