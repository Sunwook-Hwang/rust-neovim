//! User-command lookup and completion context, borrowing Native parser storage.
use super::registry::{Command, RegistryHost};
use super::*;
pub mod usercmd_retired;
#[repr(C)]
pub struct ContextHost {
    pub registry: *const RegistryHost,
    pub command: usize,
    pub command_index: usize,
    pub flags: usize,
    pub user_index: usize,
    pub address: usize,
    pub expand_context: usize,
    pub pattern: usize,
    pub lua_reference: usize,
    pub argument: usize,
    pub script_context: usize,
    pub contexts: [i32; 9],
    pub file_flag: u32,
    pub menu: unsafe extern "C" fn(*mut c_void, *const u8, *const u8, bool) -> *const u8,
    pub mapping: unsafe extern "C" fn(*mut c_void, *const u8, bool) -> *const u8,
    pub cluster_length: unsafe extern "C" fn(*const u8) -> i32,
}
/// # Safety
/// All pointers and offsets obey the Native find_ucmd parser contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_find_ucmd(
    eap: *mut c_void,
    p: *mut u8,
    full: *mut i32,
    xp: *mut c_void,
    completion: *mut i32,
    host: *const ContextHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let registry = &*h.registry;
        let command = load::<*mut u8>(eap, h.command);
        let length = p.offset_from(command) as i32;
        let plain = length >= 8
            && !core::slice::from_raw_parts(command, length as usize)
                .iter()
                .any(u8::is_ascii_digit);
        let mut match_length = 0;
        let mut found = false;
        let mut possible = false;
        let mut ambiguous_local = false;
        let mut array = registry.local();
        loop {
            let global = array == registry.global;
            unsafe extern "C" {
                fn strncmp(
                    left: *const core::ffi::c_char,
                    right: *const core::ffi::c_char,
                    length: usize,
                ) -> i32;
            }
            let mut j = 0;
            if plain && (*array).len >= 16 {
                let commands = core::slice::from_raw_parts(
                    (*array).data.cast::<Command>(),
                    (*array).len as usize,
                );
                j = commands.partition_point(|entry| {
                    strncmp(entry.name.cast(), command.cast(), length as usize) < 0
                }) as i32;
            }
            while j < (*array).len {
                let uc = (*array).data.cast::<Command>().offset(j as isize);
                let mut np = (*uc).name;
                let mut k = 0;
                if plain {
                    if strncmp(np.cast(), command.cast(), length as usize) != 0 {
                        j += 1;
                        continue;
                    }
                    np = np.add(length as usize);
                    k = length;
                } else {
                    let mut cp = command;
                    while k < length && *np != 0 {
                        let equal = *cp == *np;
                        cp = cp.add(1);
                        np = np.add(1);
                        if !equal {
                            break;
                        }
                        k += 1;
                    }
                }
                if k == length || (*np == 0 && (*command.offset(k as isize)).is_ascii_digit()) {
                    if k == length && found && *np != 0 {
                        if global {
                            return ptr::null_mut();
                        }
                        ambiguous_local = true;
                    }
                    if !found || (k == length && *np == 0) {
                        if k == length {
                            found = true;
                        } else {
                            possible = true;
                        }
                        *field::<i32>(eap, h.command_index) = if global {
                            registry.user
                        } else {
                            registry.user_buffer
                        };
                        *field::<u32>(eap, h.flags) = (*uc).flags;
                        *field::<i32>(eap, h.user_index) = j;
                        *field::<i32>(eap, h.address) = (*uc).address;
                        if !completion.is_null() {
                            *completion = (*uc).completion;
                        }
                        if !xp.is_null() {
                            *field::<i32>(xp, h.lua_reference) = (*uc).completion_reference;
                            *field::<*mut u8>(xp, h.argument) = (*uc).completion_argument;
                            *field::<crate::value::expression::evaluator::parser::ScriptContext>(
                                xp,
                                h.script_context,
                            ) = (*uc).context;
                            (*field::<crate::value::expression::evaluator::parser::ScriptContext>(xp,h.script_context)).line += (registry.sourcing_line)();
                        }
                        match_length = k;
                        if k == length && *np == 0 {
                            if !full.is_null() {
                                *full = 1;
                            }
                            ambiguous_local = false;
                            break;
                        }
                    }
                }
                j += 1;
            }
            if j < (*array).len || global {
                break;
            }
            array = registry.global;
        }
        if ambiguous_local {
            if !xp.is_null() {
                *field::<i32>(xp, h.expand_context) = h.contexts[0];
            }
            return ptr::null_mut();
        }
        if found || possible {
            p.offset((match_length - length) as isize)
        } else {
            p
        }
    }
}
/// # Safety
/// Native expansion storage is writable and argument is NUL terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_context_in_user_cmd(
    xp: *mut c_void,
    argument: *const u8,
    host: *const ContextHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        let mut arg = argument;
        while *arg == b'-' {
            arg = arg.add(1);
            let p = crate::text::reovim_text_skiptowhite(arg);
            if *p == 0 {
                let equal = core::slice::from_raw_parts(arg, p.offset_from(arg) as usize)
                    .iter()
                    .position(|&b| b == b'=');
                let Some(equal) = equal else {
                    *field::<i32>(xp, h.expand_context) = h.contexts[1];
                    *field::<*const u8>(xp, h.pattern) = arg;
                    return ptr::null();
                };
                let attribute = &*(*h.registry).attributes;
                for (index, name) in [c"complete", c"nargs", c"addr"].iter().enumerate() {
                    if (attribute.compare)(arg, name.as_ptr().cast(), equal) == 0 {
                        *field::<i32>(xp, h.expand_context) = h.contexts[2 + index];
                        *field::<*const u8>(xp, h.pattern) = arg.add(equal + 1);
                        break;
                    }
                }
                return ptr::null();
            }
            arg = skipwhite(p);
        }
        let p = crate::text::reovim_text_skiptowhite(arg);
        if *p == 0 {
            *field::<i32>(xp, h.expand_context) = h.contexts[5];
            *field::<*const u8>(xp, h.pattern) = arg;
            return ptr::null();
        }
        skipwhite(p)
    }
}
/// # Safety
/// Arguments, Native expansion state and dispatch services obey the original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_context_in_user_cmdarg(
    cmd: *const u8,
    argument: *const u8,
    flags: u32,
    context: i32,
    xp: *mut c_void,
    force: bool,
    host: *const ContextHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if context == (*(*(*h.registry).attributes).user).nothing || flags & h.file_flag != 0 {
            return ptr::null();
        }
        if context == h.contexts[6] {
            return (h.menu)(xp, cmd, argument, force);
        }
        if context == h.contexts[7] {
            return argument;
        }
        if context == h.contexts[8] {
            return (h.mapping)(xp, argument, force);
        }
        let mut arg = argument;
        let mut p = argument;
        while *p != 0 {
            if *p == b' ' {
                arg = p.add(1);
            } else if *p == b'\\' && *p.add(1) != 0 {
                p = p.add(1);
            }
            // ASCII followed by ASCII cannot begin a multi-byte cluster.
            let step = if *p < 0x80 && *p.add(1) < 0x80 {
                1
            } else {
                (h.cluster_length)(p) as usize
            };
            p = p.add(step);
        }
        *field::<*const u8>(xp, h.pattern) = arg;
        *field::<i32>(xp, h.expand_context) = context;
        ptr::null()
    }
}
crate::foundations::layout!(
    reovim_user_context_host_layout,
    ContextHost {
        registry,
        command,
        command_index,
        flags,
        user_index,
        address,
        expand_context,
        pattern,
        lua_reference,
        argument,
        script_context,
        contexts,
        file_flag,
        menu,
        mapping,
        cluster_length
    }
);
