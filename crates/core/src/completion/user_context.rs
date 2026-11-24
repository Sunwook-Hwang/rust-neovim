//! User-command lookup and completion context, borrowing Native parser storage.
use super::registry::Command;
use super::*;
pub mod usercmd_retired;
#[repr(C)]
pub struct ContextHost(pub u8);
/// # Safety
/// All pointers and offsets obey the Native find_ucmd parser contract.
pub unsafe extern "C" fn reovim_find_ucmd(
    eap: *mut c_void,
    p: *mut u8,
    full: *mut i32,
    xp: *mut c_void,
    completion: *mut i32,
    _host: *const ContextHost,
) -> *mut u8 {
    unsafe {
        let registry = &usercmd_retired::reovim_registry_host;
        let command = load::<*mut u8>(eap, usercmd_retired::EA_CMD);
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
            use crate::ffi::libc_ext::strncmp;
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
                        *field::<i32>(eap, usercmd_retired::EA_CMDIDX) = if global {
                            registry.user
                        } else {
                            registry.user_buffer
                        };
                        *field::<u32>(eap, usercmd_retired::EA_ARGT) = (*uc).flags;
                        *field::<i32>(eap, usercmd_retired::EA_USERIDX) = j;
                        *field::<i32>(eap, usercmd_retired::EA_ADDR_TYPE) = (*uc).address;
                        if !completion.is_null() {
                            *completion = (*uc).completion;
                        }
                        if !xp.is_null() {
                            *field::<i32>(xp, usercmd_retired::XP_LUAREF) =
                                (*uc).completion_reference;
                            *field::<*mut u8>(xp, usercmd_retired::XP_ARG) =
                                (*uc).completion_argument;
                            *field::<crate::value::expression::evaluator::parser::ScriptContext>(
                                xp,
                                usercmd_retired::XP_SCRIPT_CTX,
                            ) = (*uc).context;
                            (*field::<crate::value::expression::evaluator::parser::ScriptContext>(
                                xp,
                                usercmd_retired::XP_SCRIPT_CTX,
                            ))
                            .line += usercmd_retired::reovim_usercmd_native_registry_sourcing();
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
                *field::<i32>(xp, usercmd_retired::XP_CONTEXT) =
                    usercmd_retired::EXPAND_UNSUCCESSFUL;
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
pub unsafe extern "C" fn reovim_set_context_in_user_cmd(
    xp: *mut c_void,
    argument: *const u8,
    _host: *const ContextHost,
) -> *const u8 {
    unsafe {
        let mut arg = argument;
        while *arg == b'-' {
            arg = arg.add(1);
            let p = crate::text::reovim_text_skiptowhite(arg);
            if *p == 0 {
                let equal = core::slice::from_raw_parts(arg, p.offset_from(arg) as usize)
                    .iter()
                    .position(|&b| b == b'=');
                let Some(equal) = equal else {
                    *field::<i32>(xp, usercmd_retired::XP_CONTEXT) =
                        usercmd_retired::EXPAND_USER_CMD_FLAGS;
                    *field::<*const u8>(xp, usercmd_retired::XP_PATTERN) = arg;
                    return ptr::null();
                };
                let contexts = [
                    usercmd_retired::EXPAND_USER_COMPLETE,
                    usercmd_retired::EXPAND_USER_NARGS,
                    usercmd_retired::EXPAND_USER_ADDR_TYPE,
                ];
                for (index, name) in [c"complete", c"nargs", c"addr"].iter().enumerate() {
                    if usercmd_retired::strncasecmp(arg, name.as_ptr().cast(), equal) == 0 {
                        *field::<i32>(xp, usercmd_retired::XP_CONTEXT) = contexts[index];
                        *field::<*const u8>(xp, usercmd_retired::XP_PATTERN) = arg.add(equal + 1);
                        break;
                    }
                }
                return ptr::null();
            }
            arg = skipwhite(p);
        }
        let p = crate::text::reovim_text_skiptowhite(arg);
        if *p == 0 {
            *field::<i32>(xp, usercmd_retired::XP_CONTEXT) = usercmd_retired::EXPAND_USER_COMMANDS;
            *field::<*const u8>(xp, usercmd_retired::XP_PATTERN) = arg;
            return ptr::null();
        }
        skipwhite(p)
    }
}
/// # Safety
/// Arguments, Native expansion state and dispatch services obey the original contract.
pub unsafe extern "C" fn reovim_set_context_in_user_cmdarg(
    cmd: *const u8,
    argument: *const u8,
    flags: u32,
    context: i32,
    xp: *mut c_void,
    force: bool,
    _host: *const ContextHost,
) -> *const u8 {
    unsafe {
        if context == usercmd_retired::EXPAND_NOTHING || flags & usercmd_retired::EX_XFILE != 0 {
            return ptr::null();
        }
        if context == usercmd_retired::EXPAND_MENUS {
            return usercmd_retired::set_context_in_menu_cmd(xp, cmd, argument.cast_mut(), force)
                .cast_const();
        }
        if context == usercmd_retired::EXPAND_COMMANDS {
            return argument;
        }
        if context == usercmd_retired::EXPAND_MAPPINGS {
            return usercmd_retired::reovim_usercmd_native_context_mapping(xp, argument, force);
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
                usercmd_retired::utfc_ptr2len(p) as usize
            };
            p = p.add(step);
        }
        *field::<*const u8>(xp, usercmd_retired::XP_PATTERN) = arg;
        *field::<i32>(xp, usercmd_retired::XP_CONTEXT) = context;
        ptr::null()
    }
}
