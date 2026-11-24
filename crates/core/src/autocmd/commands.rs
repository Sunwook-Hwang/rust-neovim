//! Ex command parsing, listing and completion retain Native message semantics.
use super::{
    field, flag, groups, local_number, local_pattern, normalize, parse, pattern_span, registry,
    snprintf, strncmp, white,
};
use crate::{
    allocation::AllocationHost,
    decoration::ApiString,
    event::multiqueue::{self, Queue},
    garray::string_len,
};
use core::{ffi::c_void, ptr};
unsafe fn show(group: i32, event: i32, mut text: *const u8) {
    unsafe {
        let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
        if (*commands).size == 0 {
            return;
        }
        let mut length = 0;
        if *text != 0 {
            length = pattern_span(text, &mut text) as i32;
            if length == 0 {
                return;
            }
        }
        let mut normalized = [0u8; 25];
        let mut last_group = -2;
        loop {
            let mut last_pattern = ptr::null_mut();
            let end = text.add(length as usize);
            if local_pattern(text, length) {
                normalize(
                    normalized.as_mut_ptr(),
                    text,
                    length,
                    local_number(text, length),
                );
                text = normalized.as_ptr();
                length = string_len(text) as i32;
            }
            let mut i = 0;
            while i < (*commands).size {
                let ac = (*commands).items.add(i);
                i += 1;
                if (*ac).pattern.is_null() {
                    continue;
                }
                if (group != -3 && (*(*ac).pattern).group != group)
                    || (length != 0
                        && ((*(*ac).pattern).len != length
                            || strncmp(text, (*(*ac).pattern).pattern, length as usize) != 0))
                {
                    continue;
                }
                if (*(*ac).pattern).group != last_group {
                    last_group = (*(*ac).pattern).group;
                    let name = groups::name(last_group);
                    if *INTERRUPTED {
                        return;
                    }
                    super::retired::reovim_autocmd_command_message(5, ptr::null(), 0);
                    if *INTERRUPTED {
                        return;
                    }
                    if (*(*ac).pattern).group != -1 {
                        if name.is_null() {
                            super::retired::reovim_autocmd_command_message(
                                6,
                                groups::deleted(),
                                HIGHLIGHTS[0],
                            );
                        } else {
                            super::retired::reovim_autocmd_command_message(6, name, HIGHLIGHTS[1]);
                        }
                        super::retired::reovim_autocmd_command_message(2, c"  ".as_ptr().cast(), 0);
                    }
                    super::retired::reovim_autocmd_command_message(
                        6,
                        (*super::NAMES.add(event as usize)).name,
                        HIGHLIGHTS[1],
                    );
                }
                if last_pattern != (*ac).pattern {
                    last_pattern = (*ac).pattern;
                    super::retired::reovim_autocmd_command_message(5, ptr::null(), 0);
                    if *INTERRUPTED {
                        return;
                    }
                    super::retired::reovim_autocmd_command_message(7, ptr::null(), 4);
                    super::retired::reovim_autocmd_command_message(8, (*(*ac).pattern).pattern, 0);
                }
                if *INTERRUPTED {
                    return;
                }
                if *COLUMN >= 14 {
                    super::retired::reovim_autocmd_command_message(5, ptr::null(), 0);
                }
                super::retired::reovim_autocmd_command_message(7, ptr::null(), 14);
                if *INTERRUPTED {
                    return;
                }
                let handler = registry::reovim_autocmd_handler_string(ac, ptr::null());
                if !(*ac).desc.is_null() {
                    let msg = ((*crate::autocmd::registry::ARRAYS).alloc)(101).cast::<u8>();
                    *msg.add(100) = 0;
                    if !(*ac).command.is_null() {
                        snprintf(msg, 100, c"%s [%s]".as_ptr().cast(), handler, (*ac).desc);
                    } else {
                        super::retired::reovim_autocmd_command_message(6, handler, HIGHLIGHTS[2]);
                        snprintf(msg, 100, c" [%s]".as_ptr().cast(), (*ac).desc);
                    }
                    super::retired::reovim_autocmd_command_message(8, msg, 0);
                    ((*crate::autocmd::registry::ARRAYS).free)(msg.cast());
                } else if !(*ac).command.is_null() {
                    super::retired::reovim_autocmd_command_message(8, handler, 0);
                } else {
                    super::retired::reovim_autocmd_command_message(6, handler, HIGHLIGHTS[2]);
                }
                ((*crate::autocmd::registry::ARRAYS).free)(handler.cast());
                if *VERBOSE > 0 {
                    super::retired::last_set_msg((*ac).script);
                }
                if *INTERRUPTED {
                    return;
                }
            }
            length = pattern_span(end, &mut text) as i32;
            if length == 0 {
                break;
            }
        }
    }
}
unsafe fn show_all(group: i32, text: *const u8) {
    unsafe {
        for e in 0..crate::autocmd::registry::COUNT {
            if (*crate::autocmd::registry::COMMANDS.add(e as usize)).size != 0 {
                show(group, e, text);
            }
        }
    }
}
unsafe fn group(arg: *mut u8, delete: bool) {
    unsafe {
        if delete {
            if *arg == 0 {
                super::retired::reovim_autocmd_command_message(10, ptr::null(), 0);
            } else {
                groups::delete(arg, true);
            }
        } else if super::retired::reovim_autocmd_group_compare(arg, c"end".as_ptr().cast()) == 0 {
            *crate::autocmd::groups::CURRENT = -1;
        } else if *arg != 0 {
            *crate::autocmd::groups::CURRENT = groups::add(arg);
        } else {
            super::retired::reovim_autocmd_command_message(0, ptr::null(), 0);
            super::retired::reovim_autocmd_command_message(1, ptr::null(), 0);
            let mut i = 0;
            while i < (*crate::autocmd::registry::NAMES).set.hash.keys {
                let name = *(*crate::autocmd::registry::NAMES)
                    .set
                    .keys
                    .cast::<ApiString>()
                    .add(i as usize);
                let value = *(*crate::autocmd::registry::NAMES)
                    .values
                    .cast::<i32>()
                    .add(i as usize);
                super::retired::reovim_autocmd_command_message(
                    2,
                    if value > 0 {
                        name.data
                    } else {
                        groups::name(value)
                    },
                    0,
                );
                super::retired::reovim_autocmd_command_message(2, c"  ".as_ptr().cast(), 0);
                i += 1;
            }
            super::retired::reovim_autocmd_command_message(3, ptr::null(), 0);
            super::retired::reovim_autocmd_command_message(4, ptr::null(), 0);
        }
    }
}
unsafe fn command(eap: *mut c_void, mut arg: *mut u8, force: i32) {
    unsafe {
        let mut environment = ptr::null_mut::<u8>();
        let mut need_free = false;
        let mut once = false;
        let mut nested = false;
        let group;
        if *arg == b'|' {
            *field::<*mut u8>(eap, NEXT_COMMAND) = arg.add(1);
            arg = c"".as_ptr().cast_mut().cast();
            group = -3;
        } else {
            group = groups::argument_group(&mut arg);
        }
        let mut pattern = groups::event_skip(arg, group != -3);
        if pattern.is_null() {
            return;
        }
        pattern = crate::text::reovim_text_skipwhite(pattern);
        let mut cmd;
        if *pattern == b'|' {
            *field::<*mut u8>(eap, NEXT_COMMAND) = pattern.add(1);
            pattern = c"".as_ptr().cast_mut().cast();
            cmd = pattern;
        } else {
            cmd = pattern;
            let mut expand = false;
            while *cmd != 0 && (!white(*cmd) || *cmd.sub(1) == b'\\') {
                expand |= *cmd == b'$' || *cmd == b'~';
                cmd = cmd.add(1);
            }
            if *cmd != 0 {
                *cmd = 0;
                cmd = cmd.add(1);
            }
            if expand {
                let saved = if SHELLSLASH.is_null() {
                    0
                } else {
                    let old = *SHELLSLASH;
                    *SHELLSLASH = 1;
                    old
                };
                environment = super::retired::expand_env_save(pattern);
                if !SHELLSLASH.is_null() {
                    *SHELLSLASH = saved;
                }
                if !environment.is_null() {
                    pattern = environment;
                }
            }
            cmd = crate::text::reovim_text_skipwhite(cmd);
            let mut invalid = false;
            for _ in 0..2 {
                if *cmd == 0 {
                    continue;
                }
                invalid |= flag(&mut once, &mut cmd, c"++once".as_ptr().cast(), 6);
                invalid |= flag(&mut nested, &mut cmd, c"++nested".as_ptr().cast(), 8);
                invalid |= flag(&mut nested, &mut cmd, c"nested".as_ptr().cast(), 6);
            }
            if invalid {
                return;
            }
            if *cmd != 0 {
                cmd = super::retired::expand_sfile(cmd);
                if cmd.is_null() {
                    return;
                }
                need_free = true;
            }
        }
        if force == 0 && *cmd == 0 {
            super::retired::reovim_autocmd_command_message(1, ptr::null(), 0);
            super::retired::reovim_autocmd_command_message(9, ptr::null(), 0);
            if *arg == b'*' || *arg == b'|' || *arg == 0 {
                show_all(group, pattern);
            } else {
                let event = parse(arg, &mut arg);
                debug_assert!(event < super::COUNT);
                show(group, event, pattern);
            }
        } else if *arg == b'*' || *arg == 0 || *arg == b'|' {
            if *cmd != 0 {
                super::retired::reovim_autocmd_command_message(11, ptr::null(), 0);
            } else {
                super::registration::reovim_autocmd_all_events(
                    pattern,
                    once,
                    i32::from(nested),
                    cmd,
                    force != 0,
                    group,
                    ptr::null(),
                );
            }
        } else {
            while *arg != 0 && *arg != b'|' && !white(*arg) {
                let event = parse(arg, &mut arg);
                debug_assert!(event < super::COUNT);
                if super::registration::reovim_autocmd_event_modify(
                    event,
                    pattern,
                    once,
                    i32::from(nested),
                    cmd,
                    force != 0,
                    group,
                    ptr::null(),
                ) == 0
                {
                    break;
                }
            }
        }
        if need_free {
            ((*crate::autocmd::registry::ARRAYS).free)(cmd.cast());
        }
        ((*crate::autocmd::registry::ARRAYS).free)(environment.cast());
    }
}
unsafe fn context(xp: *mut c_void, mut arg: *mut u8, doautocmd: bool) -> *mut u8 {
    unsafe {
        *crate::autocmd::groups::INCLUDE.cast_mut() = false;
        let mut p = arg;
        let mut group = groups::argument_group(&mut arg);
        if *arg == 0 && group != -3 && !white(*arg.sub(1)) {
            arg = p;
            group = -3;
        }
        p = arg;
        while *p != 0 && !white(*p) {
            if *p == b',' {
                arg = p.add(1);
            }
            p = p.add(1);
        }
        if *p == 0 {
            if group == -3 {
                *crate::autocmd::groups::INCLUDE.cast_mut() = true;
            }
            *field::<i32>(xp, CONTEXT) = CONTEXTS[0];
            *field::<*mut u8>(xp, PATTERN) = arg;
            return ptr::null_mut();
        }
        arg = crate::text::reovim_text_skipwhite(p);
        while *arg != 0 && (!white(*arg) || *arg.sub(1) == b'\\') {
            arg = arg.add(1);
        }
        if *arg != 0 {
            return arg;
        }
        *field::<i32>(xp, CONTEXT) = if doautocmd { CONTEXTS[1] } else { CONTEXTS[2] };
        ptr::null_mut()
    }
}
macro_rules! export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
/// # Safety
/// Host and mutable Native argument/expand storage follow original command contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*_h:*const c_void)->$ret {unsafe{($body)()}}
};}
export!(reovim_autocmd_show_event,(group:i32,event:i32,text:*const u8)->(),||show(group,event,text));
export!(reovim_autocmd_show_all,(group:i32,text:*const u8)->(),||show_all(group,text));
export!(reovim_autocmd_group_command,(arg:*mut u8,delete:bool)->(),||group(arg,delete));
export!(reovim_autocmd_command,(eap:*mut c_void,arg:*mut u8,force:i32)->(),||command(eap,arg,force));
export!(reovim_autocmd_context,(xp:*mut c_void,arg:*mut u8,doautocmd:bool)->*mut u8,||context(xp,arg,doautocmd));
export!(reovim_autocmd_queue_init,()->(),||{*DEFERRED=multiqueue::reovim_multiqueue_new_child(*PARENT,ALLOCATION);});

pub(crate) unsafe fn init() {
    unsafe { reovim_autocmd_queue_init(ptr::null()) }
}
export!(reovim_autocmd_queue_free,()->(),||{multiqueue::reovim_multiqueue_free(*DEFERRED,ALLOCATION);});

// Compile-time values that replaced `CommandHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&got_int`
pub(crate) const INTERRUPTED: *const bool =
    (&raw const crate::startup::globals_retired::got_int).cast();
/// `&msg_col`
pub(crate) const COLUMN: *const i32 = (&raw const crate::startup::globals_retired::msg_col).cast();
/// `&p_verbose`
pub(crate) const VERBOSE: *const i64 =
    (&raw const crate::startup::globals_retired::p_verbose).cast();
/// `{HLF_E, HLF_T, HLF_8}`
pub(crate) const HIGHLIGHTS: [i32; 3] = [6, 23, 1];
/// `{EXPAND_EVENTS, EXPAND_FILES, EXPAND_NOTHING}`
pub(crate) const CONTEXTS: [i32; 3] = [10, 2, 0];
/// `offsetof(exarg_T, nextcmd)`
pub(crate) const NEXT_COMMAND: usize = 32;
/// `offsetof(expand_T, xp_context)`
pub(crate) const CONTEXT: usize = 8;
/// `offsetof(expand_T, xp_pattern)`
pub(crate) const PATTERN: usize = 0;
/// `&reovim_allocation_host`
pub(crate) const ALLOCATION: *const AllocationHost =
    &raw const crate::foundations::memory_retired::reovim_allocation_host;
/// `&main_loop.events`
pub(crate) const PARENT: *const *mut Queue =
    (&raw const crate::startup::globals_retired::main_loop)
        .wrapping_byte_add(crate::autocmd::retired::LOOP_EVENTS)
        .cast();
/// `&deferred_events`
pub(crate) const DEFERRED: *mut *mut Queue =
    (&raw mut crate::startup::globals_retired::deferred_events).cast();
/// `&p_ssl` with `BACKSLASH_IN_FILENAME` (MSWIN), else `NULL`.
#[cfg(windows)]
pub(crate) const SHELLSLASH: *mut i32 = &raw mut crate::autocmd::retired::p_ssl;
/// `&p_ssl` with `BACKSLASH_IN_FILENAME` (MSWIN), else `NULL`.
#[cfg(not(windows))]
pub(crate) const SHELLSLASH: *mut i32 = ptr::null_mut();
