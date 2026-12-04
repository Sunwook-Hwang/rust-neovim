//! User-command execution and substitution, preserving reentrant command lifetimes.
use super::expansion::{ExpansionState, reovim_uc_check_code};
use super::modifiers::CommandModifiers;
use super::registry::Command;
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::ffi::libc_ext::strchr;
use crate::startup::globals_retired;
unsafe fn find(mut p: *mut u8, target: u8) -> *mut u8 {
    unsafe {
        for _ in 0..8 {
            let byte = *p;
            if byte == target {
                return p;
            }
            if byte == 0 {
                return ptr::null_mut();
            }
            p = p.add(1);
        }
        strchr(p, target as i32)
    }
}

unsafe fn state(eap: *mut c_void, cmd: *mut Command) -> ExpansionState {
    unsafe {
        let modifiers: *mut c_void = (&raw mut globals_retired::cmdmod).cast();
        ExpansionState {
            argument: load(eap, retired::EA_ARG),
            arguments: load(eap, retired::EA_ARGS),
            lengths: load(eap, retired::EA_ARGLENS),
            count: load(eap, retired::EA_ARGC),
            line1: load::<i32>(eap, retired::EA_LINE1) as i64,
            line2: load::<i32>(eap, retired::EA_LINE2) as i64,
            default: (*cmd).default,
            address_count: load(eap, retired::EA_ADDR_COUNT),
            register: load(eap, retired::EA_REGNAME),
            force: load::<i32>(eap, retired::EA_FORCEIT) != 0,
            single_argument: load::<u32>(eap, retired::EA_ARGT) & retired::ATTRIBUTE_MASKS[5] != 0,
            modifiers: CommandModifiers {
                flags: load(modifiers, retired::CMOD_FLAGS_AT),
                split: load(modifiers, retired::CMOD_SPLIT_AT),
                tab: load(modifiers, retired::CMOD_TAB_AT),
                verbose: load(modifiers, retired::CMOD_VERBOSE_AT),
            },
        }
    }
}

/// # Safety
/// Native parser/command storage and services follow do_ucmd's original lifetime contract.
pub unsafe extern "C-unwind" fn reovim_do_ucmd(eap: *mut c_void, preview: bool) -> i32 {
    unsafe {
        let array = if load::<i32>(eap, retired::EA_CMDIDX) == retired::CMD_USER {
            &raw mut retired::ucmds
        } else {
            super::registry::local_commands()
        };
        let cmd = (*array)
            .data
            .cast::<Command>()
            .offset(load::<i32>(eap, retired::EA_USERIDX) as isize);
        if preview {
            assert!((*cmd).preview_reference > 0);
            return retired::nlua_do_ucmd(cmd.cast(), eap, true);
        }
        if (*cmd).native_reference != 0 {
            let id = (*cmd).native_reference;
            let _ = crate::script::native::call(
                crate::script::native::NativeRef(id),
                &crate::script::native::NativeEvent::Call(&[]),
            );
            return 0;
        }
        if (*cmd).lua_reference > 0 {
            retired::nlua_do_ucmd(cmd.cast(), eap, false);
            return 0;
        }
        let mut split_length = 0;
        let mut split_buffer = ptr::null_mut();
        let mut buffer: *mut u8 = ptr::null_mut();
        loop {
            let mut p = (*cmd).replacement;
            let mut q = buffer;
            let mut total = 0;
            loop {
                let start = find(p, b'<');
                let mut end = if start.is_null() {
                    ptr::null_mut()
                } else {
                    find(start.add(1), b'>')
                };
                if !buffer.is_null() {
                    let mut special = p;
                    while *special != 0 && *special != retired::K_SPECIAL {
                        special = special.add(1);
                        if special.offset_from(p) == 16 {
                            special = strchr(special, retired::K_SPECIAL as i32);
                            break;
                        }
                    }
                    if !special.is_null()
                        && *special == retired::K_SPECIAL
                        && (start.is_null() || special < start || end.is_null())
                        && *special.add(1) == retired::KS_SPECIAL
                        && *special.add(2) == retired::KE_FILLER
                    {
                        let length = special.offset_from(p) as usize;
                        if length != 0 {
                            ptr::copy(p, q, length);
                            q = q.add(length);
                        }
                        *q = retired::K_SPECIAL;
                        q = q.add(1);
                        p = special.add(3);
                        continue;
                    }
                }
                if start.is_null() || end.is_null() {
                    break;
                }
                end = end.add(1);
                let prefix = start.offset_from(p) as usize;
                if buffer.is_null() {
                    total += prefix;
                } else {
                    ptr::copy(p, q, prefix);
                    q = q.add(prefix);
                }
                // Snapshot each token at the original call site, without caching across services.
                let snapshot = state(eap, cmd);
                let mut length = reovim_uc_check_code(
                    start,
                    end.offset_from(start) as usize,
                    q,
                    &snapshot,
                    &mut split_buffer,
                    &mut split_length,
                );
                if length == usize::MAX {
                    p = start.add(1);
                    length = 1;
                } else {
                    p = end;
                }
                if buffer.is_null() {
                    total += length;
                } else {
                    q = q.add(length);
                }
            }
            if !buffer.is_null() {
                ptr::copy(p, q, bytes(p).len() + 1);
                break;
            }
            total += bytes(p).len();
            buffer = crate::foundations::memory_retired::reovim_allocation_host
                .malloc(total + 1)
                .cast::<u8>();
        }
        let restore = (*cmd).flags & retired::ATTRIBUTE_MASKS[2] == 0;
        let context = (&raw mut globals_retired::current_sctx)
            .cast::<crate::value::abi_types::ScriptContext>();
        let saved = ptr::read(context);
        if restore {
            (*context).id = (*cmd).context.id;
        }
        retired::reovim_usercmd_native_execution_command(buffer, eap, retired::DOCMD_FLAGS);
        // execute can redefine commands and invalidate cmd; do not dereference it again.
        if restore {
            ptr::write(context, saved);
        }
        crate::foundations::memory_retired::reovim_allocation_host.free(buffer.cast());
        crate::foundations::memory_retired::reovim_allocation_host.free(split_buffer.cast());
        0
    }
}
