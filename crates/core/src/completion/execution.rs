//! User-command execution and substitution, preserving reentrant command lifetimes.
use super::expansion::{ExpansionHost, ExpansionState, reovim_uc_check_code};
use super::modifiers::CommandModifiers;
use super::registry::{Command, RegistryHost};
use super::*;
#[repr(C)]
pub struct ExecutionHost {
    pub registry: *const RegistryHost,
    pub expansion: *const ExpansionHost,
    pub offsets: [usize; 12],
    pub modifiers: *mut c_void,
    pub modifier_offsets: [usize; 4],
    pub special: [u8; 3],
    pub command_flags: i32,
    pub lua: unsafe extern "C-unwind" fn(*mut Command, *mut c_void, bool) -> i32,
    pub execute: unsafe extern "C-unwind" fn(*mut u8, *mut c_void, i32),
}
unsafe extern "C" {
    fn strchr(p: *const u8, c: i32) -> *mut u8;
}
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

unsafe fn state(eap: *mut c_void, cmd: *mut Command, h: &ExecutionHost) -> ExpansionState {
    unsafe {
        ExpansionState {
            argument: load(eap, h.offsets[2]),
            arguments: load(eap, h.offsets[3]),
            lengths: load(eap, h.offsets[4]),
            count: load(eap, h.offsets[5]),
            line1: load::<i32>(eap, h.offsets[6]) as i64,
            line2: load::<i32>(eap, h.offsets[7]) as i64,
            default: (*cmd).default,
            address_count: load(eap, h.offsets[8]),
            register: load(eap, h.offsets[9]),
            force: load::<i32>(eap, h.offsets[10]) != 0,
            single_argument: load::<u32>(eap, h.offsets[11]) & (*(*h.registry).attributes).masks[5]
                != 0,
            modifiers: CommandModifiers {
                flags: load(h.modifiers, h.modifier_offsets[0]),
                split: load(h.modifiers, h.modifier_offsets[1]),
                tab: load(h.modifiers, h.modifier_offsets[2]),
                verbose: load(h.modifiers, h.modifier_offsets[3]),
            },
        }
    }
}
/// # Safety
/// Native parser/command storage and services follow do_ucmd's original lifetime contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_ucmd(
    eap: *mut c_void,
    preview: bool,
    host: *const ExecutionHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let registry = &*h.registry;
        let array = if load::<i32>(eap, h.offsets[0]) == registry.user {
            registry.global
        } else {
            (registry.local)()
        };
        let cmd = (*array)
            .data
            .cast::<Command>()
            .offset(load::<i32>(eap, h.offsets[1]) as isize);
        if preview {
            assert!((*cmd).preview_reference > 0);
            return (h.lua)(cmd, eap, true);
        }
        if (*cmd).lua_reference > 0 {
            (h.lua)(cmd, eap, false);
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
                    while *special != 0 && *special != h.special[0] {
                        special = special.add(1);
                        if special.offset_from(p) == 16 {
                            special = strchr(special, h.special[0] as i32);
                            break;
                        }
                    }
                    if !special.is_null()
                        && *special == h.special[0]
                        && (start.is_null() || special < start || end.is_null())
                        && *special.add(1) == h.special[1]
                        && *special.add(2) == h.special[2]
                    {
                        let length = special.offset_from(p) as usize;
                        if length != 0 {
                            ptr::copy(p, q, length);
                            q = q.add(length);
                        }
                        *q = h.special[0];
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
                let snapshot = state(eap, cmd, h);
                let mut length = reovim_uc_check_code(
                    start,
                    end.offset_from(start) as usize,
                    q,
                    &snapshot,
                    &mut split_buffer,
                    &mut split_length,
                    h.expansion,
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
            buffer = ((*registry.allocation).malloc)(total + 1).cast::<u8>();
        }
        let restore = (*cmd).flags & (*registry.attributes).masks[2] == 0;
        let saved = ptr::read(registry.context);
        if restore {
            (*registry.context).id = (*cmd).context.id;
        }
        (h.execute)(buffer, eap, h.command_flags);
        // execute can redefine commands and invalidate cmd; do not dereference it again.
        if restore {
            ptr::write(registry.context, saved);
        }
        ((*registry.allocation).free)(buffer.cast());
        ((*registry.allocation).free)(split_buffer.cast());
        0
    }
}
crate::foundations::layout!(
    reovim_execution_host_layout,
    ExecutionHost {
        registry,
        expansion,
        offsets,
        modifiers,
        modifier_offsets,
        special,
        command_flags,
        lua,
        execute
    }
);
