//! Ex command parsing, listing and completion retain Native message semantics.
use super::{
    field, flag, groups, local_number, local_pattern, normalize, parse, pattern_span,
    registration::RegistrationHost, registry, snprintf, strncmp, white,
};
use crate::{
    allocation::AllocationHost,
    decoration::ApiString,
    event::multiqueue::{self, Queue},
    garray::string_len,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct CommandHost {
    pub registration: *const RegistrationHost,
    pub interrupted: *const bool,
    pub column: *const i32,
    pub verbose: *const i64,
    pub highlights: [i32; 3],
    pub contexts: [i32; 3],
    pub next_command: usize,
    pub context: usize,
    pub pattern: usize,
    pub shellslash: *mut i32,
    pub allocation: *const AllocationHost,
    pub parent: *const *mut Queue,
    pub deferred: *mut *mut Queue,
}
unsafe fn show(h: &CommandHost, group: i32, event: i32, mut text: *const u8) {
    unsafe {
        let g = &*(*h.registration).groups;
        let r = &*g.registry;
        let m = &*g.metadata;
        let commands = r.commands.add(event as usize);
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
                    m,
                    normalized.as_mut_ptr(),
                    text,
                    length,
                    local_number(m, text, length),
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
                    let name = groups::name(g, last_group);
                    if *h.interrupted {
                        return;
                    }
                    super::retired::reovim_autocmd_command_message(5, ptr::null(), 0);
                    if *h.interrupted {
                        return;
                    }
                    if (*(*ac).pattern).group != -1 {
                        if name.is_null() {
                            super::retired::reovim_autocmd_command_message(
                                6,
                                groups::deleted(g),
                                h.highlights[0],
                            );
                        } else {
                            super::retired::reovim_autocmd_command_message(
                                6,
                                name,
                                h.highlights[1],
                            );
                        }
                        super::retired::reovim_autocmd_command_message(2, c"  ".as_ptr().cast(), 0);
                    }
                    super::retired::reovim_autocmd_command_message(
                        6,
                        (*m.names.add(event as usize)).name,
                        h.highlights[1],
                    );
                }
                if last_pattern != (*ac).pattern {
                    last_pattern = (*ac).pattern;
                    super::retired::reovim_autocmd_command_message(5, ptr::null(), 0);
                    if *h.interrupted {
                        return;
                    }
                    super::retired::reovim_autocmd_command_message(7, ptr::null(), 4);
                    super::retired::reovim_autocmd_command_message(8, (*(*ac).pattern).pattern, 0);
                }
                if *h.interrupted {
                    return;
                }
                if *h.column >= 14 {
                    super::retired::reovim_autocmd_command_message(5, ptr::null(), 0);
                }
                super::retired::reovim_autocmd_command_message(7, ptr::null(), 14);
                if *h.interrupted {
                    return;
                }
                let handler = registry::reovim_autocmd_handler_string(ac, r);
                if !(*ac).desc.is_null() {
                    let msg = ((*r.arrays).alloc)(101).cast::<u8>();
                    *msg.add(100) = 0;
                    if !(*ac).command.is_null() {
                        snprintf(msg, 100, c"%s [%s]".as_ptr().cast(), handler, (*ac).desc);
                    } else {
                        super::retired::reovim_autocmd_command_message(6, handler, h.highlights[2]);
                        snprintf(msg, 100, c" [%s]".as_ptr().cast(), (*ac).desc);
                    }
                    super::retired::reovim_autocmd_command_message(8, msg, 0);
                    ((*r.arrays).free)(msg.cast());
                } else if !(*ac).command.is_null() {
                    super::retired::reovim_autocmd_command_message(8, handler, 0);
                } else {
                    super::retired::reovim_autocmd_command_message(6, handler, h.highlights[2]);
                }
                ((*r.arrays).free)(handler.cast());
                if *h.verbose > 0 {
                    super::retired::last_set_msg((*ac).script);
                }
                if *h.interrupted {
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
unsafe fn show_all(h: &CommandHost, group: i32, text: *const u8) {
    unsafe {
        for e in 0..(*(*(*h.registration).groups).registry).count {
            if (*(*(*(*h.registration).groups).registry)
                .commands
                .add(e as usize))
            .size
                != 0
            {
                show(h, group, e, text);
            }
        }
    }
}
unsafe fn group(h: &CommandHost, arg: *mut u8, delete: bool) {
    unsafe {
        let g = &*(*h.registration).groups;
        let r = &*g.registry;
        if delete {
            if *arg == 0 {
                super::retired::reovim_autocmd_command_message(10, ptr::null(), 0);
            } else {
                groups::delete(g, arg, true);
            }
        } else if super::retired::reovim_autocmd_group_compare(arg, c"end".as_ptr().cast()) == 0 {
            *g.current = -1;
        } else if *arg != 0 {
            *g.current = groups::add(g, arg);
        } else {
            super::retired::reovim_autocmd_command_message(0, ptr::null(), 0);
            super::retired::reovim_autocmd_command_message(1, ptr::null(), 0);
            let mut i = 0;
            while i < (*r.names).set.hash.keys {
                let name = *(*r.names).set.keys.cast::<ApiString>().add(i as usize);
                let value = *(*r.names).values.cast::<i32>().add(i as usize);
                super::retired::reovim_autocmd_command_message(
                    2,
                    if value > 0 {
                        name.data
                    } else {
                        groups::name(g, value)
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
unsafe fn command(h: &CommandHost, eap: *mut c_void, mut arg: *mut u8, force: i32) {
    unsafe {
        let reg = &*h.registration;
        let g = &*reg.groups;
        let r = &*g.registry;
        let m = &*g.metadata;
        let mut environment = ptr::null_mut::<u8>();
        let mut need_free = false;
        let mut once = false;
        let mut nested = false;
        let group;
        if *arg == b'|' {
            *field::<*mut u8>(eap, h.next_command) = arg.add(1);
            arg = c"".as_ptr().cast_mut().cast();
            group = -3;
        } else {
            group = groups::argument_group(g, &mut arg);
        }
        let mut pattern = groups::event_skip(g, arg, group != -3);
        if pattern.is_null() {
            return;
        }
        pattern = crate::text::reovim_text_skipwhite(pattern);
        let mut cmd;
        if *pattern == b'|' {
            *field::<*mut u8>(eap, h.next_command) = pattern.add(1);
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
                let saved = if h.shellslash.is_null() {
                    0
                } else {
                    let old = *h.shellslash;
                    *h.shellslash = 1;
                    old
                };
                environment = super::retired::expand_env_save(pattern);
                if !h.shellslash.is_null() {
                    *h.shellslash = saved;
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
                show_all(h, group, pattern);
            } else {
                let event = parse(m, arg, &mut arg);
                debug_assert!(event < m.count);
                show(h, group, event, pattern);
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
                    reg,
                );
            }
        } else {
            while *arg != 0 && *arg != b'|' && !white(*arg) {
                let event = parse(m, arg, &mut arg);
                debug_assert!(event < m.count);
                if super::registration::reovim_autocmd_event_modify(
                    event,
                    pattern,
                    once,
                    i32::from(nested),
                    cmd,
                    force != 0,
                    group,
                    reg,
                ) == 0
                {
                    break;
                }
            }
        }
        if need_free {
            ((*r.arrays).free)(cmd.cast());
        }
        ((*r.arrays).free)(environment.cast());
    }
}
unsafe fn context(h: &CommandHost, xp: *mut c_void, mut arg: *mut u8, doautocmd: bool) -> *mut u8 {
    unsafe {
        let g = &*(*h.registration).groups;
        *g.include.cast_mut() = false;
        let mut p = arg;
        let mut group = groups::argument_group(g, &mut arg);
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
                *g.include.cast_mut() = true;
            }
            *field::<i32>(xp, h.context) = h.contexts[0];
            *field::<*mut u8>(xp, h.pattern) = arg;
            return ptr::null_mut();
        }
        arg = crate::text::reovim_text_skipwhite(p);
        while *arg != 0 && (!white(*arg) || *arg.sub(1) == b'\\') {
            arg = arg.add(1);
        }
        if *arg != 0 {
            return arg;
        }
        *field::<i32>(xp, h.context) = if doautocmd {
            h.contexts[1]
        } else {
            h.contexts[2]
        };
        ptr::null_mut()
    }
}
macro_rules! export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
/// # Safety
/// Host and mutable Native argument/expand storage follow original command contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const CommandHost)->$ret {unsafe{($body)(&*host)}}
};}
export!(reovim_autocmd_show_event,(group:i32,event:i32,text:*const u8)->(),|h|show(h,group,event,text));
export!(reovim_autocmd_show_all,(group:i32,text:*const u8)->(),|h|show_all(h,group,text));
export!(reovim_autocmd_group_command,(arg:*mut u8,delete:bool)->(),|h|group(h,arg,delete));
export!(reovim_autocmd_command,(eap:*mut c_void,arg:*mut u8,force:i32)->(),|h|command(h,eap,arg,force));
export!(reovim_autocmd_context,(xp:*mut c_void,arg:*mut u8,doautocmd:bool)->*mut u8,|h|context(h,xp,arg,doautocmd));
export!(reovim_autocmd_queue_init,()->(),|h:&CommandHost|{*h.deferred=multiqueue::reovim_multiqueue_new_child(*h.parent,h.allocation);});

pub(crate) unsafe fn init() {
    unsafe { reovim_autocmd_queue_init((*crate::diff::autocmd_context_host()).command_host) }
}
export!(reovim_autocmd_queue_free,()->(),|h:&CommandHost|{multiqueue::reovim_multiqueue_free(*h.deferred,h.allocation);});
crate::foundations::layout!(
    reovim_autocmd_commands_layout,
    CommandHost {
        registration,
        interrupted,
        column,
        verbose,
        highlights,
        contexts,
        next_command,
        context,
        pattern,
        shellslash,
        allocation,
        parent,
        deferred
    }
);
