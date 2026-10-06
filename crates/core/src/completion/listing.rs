//! User-command list output and interrupt boundaries borrow Native message state.
use super::registry::{Command, RegistryHost};
use super::user::reovim_get_command_complete;
use super::*;
use crate::value::expression::evaluator::parser::ScriptContext;
#[repr(C)]
pub struct ListingHost {
    pub registry: *const RegistryHost,
    pub buffer: *mut u8,
    pub capacity: usize,
    pub interrupt: *const bool,
    pub columns: *const i32,
    pub verbose: *const i64,
    pub name_highlight: i32,
    pub lua_highlight: i32,
    pub kind: unsafe extern "C-unwind" fn(*const u8),
    pub filter: unsafe extern "C-unwind" fn(*const u8) -> bool,
    pub title: unsafe extern "C-unwind" fn(),
    pub character: unsafe extern "C-unwind" fn(i32),
    pub put: unsafe extern "C-unwind" fn(*const u8),
    pub translate: unsafe extern "C-unwind" fn(*const u8, i32, bool) -> i32,
    pub highlight: unsafe extern "C-unwind" fn(*const u8, i32, bool),
    pub reference: unsafe extern "C-unwind" fn(i32, *mut c_void) -> *mut u8,
    pub special: unsafe extern "C-unwind" fn(*const u8, bool, i32) -> i32,
    pub last_set: unsafe extern "C-unwind" fn(ScriptContext),
    pub break_check: unsafe extern "C-unwind" fn(),
    pub none: unsafe extern "C-unwind" fn(),
    pub number: unsafe extern "C" fn(*mut u8, usize, i64, bool) -> usize,
    pub text: unsafe extern "C" fn(*mut u8, usize, *const u8) -> usize,
}
unsafe extern "C" {
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, n: usize) -> i32;
}
unsafe fn write_number(output: *mut u8, _capacity: usize, value: i64, count: bool) -> usize {
    let mut buffer = [0u8; 20];
    let mut end = buffer.len();
    let mut magnitude = value.unsigned_abs();
    loop {
        end -= 1;
        buffer[end] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if value < 0 {
        end -= 1;
        buffer[end] = b'-';
    }
    let mut length = buffer.len() - end;
    unsafe {
        ptr::copy_nonoverlapping(buffer.as_ptr().add(end), output, length);
        if count {
            *output.add(length) = b'c';
            length += 1;
        }
        *output.add(length) = 0;
    }
    length
}
unsafe fn write_text(output: *mut u8, _capacity: usize, text: *const u8) -> usize {
    unsafe {
        let length = bytes(text).len();
        ptr::copy(text, output, length + 1);
        length
    }
}
unsafe fn padding(buffer: *mut u8, length: &mut usize, target: i64) {
    unsafe {
        loop {
            *buffer.add(*length) = b' ';
            *length += 1;
            if *length as i64 >= target {
                break;
            }
        }
    }
}
/// # Safety
/// Prefix, ordered arrays and message storage/services obey the original uc_list contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_uc_list(
    name: *mut u8,
    name_length: usize,
    host: *const ListingHost,
) {
    unsafe {
        let h = &*host;
        let registry = &*h.registry;
        let attributes = &*registry.attributes;
        let mut found = false;
        (h.kind)(c"list_cmd".as_ptr().cast());
        let mut array = (registry.local)();
        loop {
            let mut i = 0;
            while i < (*array).len {
                let cmd = (*array).data.cast::<Command>().offset(i as isize);
                let flags = (*cmd).flags;
                if strncmp(name.cast(), (*cmd).name.cast(), name_length) != 0
                    || (h.filter)((*cmd).name)
                {
                    i += 1;
                    continue;
                }
                if !found {
                    (h.title)();
                }
                found = true;
                (h.character)(b'\n' as i32);
                if *h.interrupt {
                    break;
                }
                let mut spaces = 4;
                for (mask, byte) in [(attributes.masks[0], b'!'), (attributes.masks[1], b'"')] {
                    if flags & mask != 0 {
                        (h.character)(byte as i32);
                        spaces -= 1;
                    }
                }
                if array != registry.global {
                    (h.character)(b'b' as i32);
                    spaces -= 1;
                }
                if flags & attributes.masks[3] != 0 {
                    (h.character)(b'|' as i32);
                    spaces -= 1;
                }
                if spaces != 0 {
                    (h.put)(c"    ".as_ptr().cast::<u8>().add(4 - spaces));
                }
                (h.translate)((*cmd).name, h.name_highlight, false);
                let mut length = bytes((*cmd).name).len() + 4;
                if length < 21 {
                    (h.put)(c"                 ".as_ptr().cast::<u8>().add(length - 4));
                    length = 21;
                }
                (h.character)(b' ' as i32);
                length += 1;
                let over = length as i64 - 22;
                length = 0;
                let extra = attributes.masks[4];
                let single = attributes.masks[5];
                let required = attributes.masks[6];
                let arguments = flags & (extra | single | required);
                let nargs = if arguments == 0 {
                    Some(b'0')
                } else if arguments == extra {
                    Some(b'*')
                } else if arguments == extra | single {
                    Some(b'?')
                } else if arguments == extra | required {
                    Some(b'+')
                } else if arguments == extra | single | required {
                    Some(b'1')
                } else {
                    None
                };
                if let Some(byte) = nargs {
                    *h.buffer.add(length) = byte;
                    length += 1;
                }
                padding(h.buffer, &mut length, 5 - over);
                if flags & (attributes.masks[7] | attributes.masks[10]) != 0 {
                    if flags & attributes.masks[10] != 0 {
                        length += write_number(
                            h.buffer.add(length),
                            h.capacity - length,
                            (*cmd).default,
                            true,
                        );
                    } else if flags & attributes.masks[8] != 0 {
                        *h.buffer.add(length) = b'%';
                        length += 1;
                    } else if (*cmd).default >= 0 {
                        length += write_number(
                            h.buffer.add(length),
                            h.capacity - length,
                            (*cmd).default,
                            false,
                        );
                    } else {
                        *h.buffer.add(length) = b'.';
                        length += 1;
                    }
                }
                padding(h.buffer, &mut length, 8 - over);
                for j in 0..attributes.address_count {
                    let candidate = &*attributes.addresses.add(j);
                    if candidate.kind != attributes.contexts[1] && candidate.kind == (*cmd).address
                    {
                        length += write_text(
                            h.buffer.add(length),
                            h.capacity - length,
                            candidate.short_name,
                        );
                        break;
                    }
                }
                padding(h.buffer, &mut length, 13 - over);
                let completion = reovim_get_command_complete((*cmd).completion, attributes.user);
                if !completion.is_null() {
                    length += write_text(h.buffer.add(length), h.capacity - length, completion);
                }
                padding(h.buffer, &mut length, 25 - over);
                *h.buffer.add(length) = 0;
                (h.translate)(h.buffer, 0, false);
                if (*cmd).lua_reference != registry.no_reference {
                    let reference = (h.reference)((*cmd).lua_reference, ptr::null_mut());
                    (h.highlight)(reference, h.lua_highlight, false);
                    ((*registry.allocation).free)(reference.cast());
                    if *(*cmd).replacement != 0 {
                        (h.put)(
                            c"\n                                               "
                                .as_ptr()
                                .cast(),
                        );
                    }
                }
                (h.special)(
                    (*cmd).replacement,
                    false,
                    if name_length == 0 { *h.columns - 47 } else { 0 },
                );
                if *h.verbose > 0 {
                    (h.last_set)((*cmd).context);
                }
                (h.break_check)();
                if *h.interrupt {
                    break;
                }
                i += 1;
            }
            if array == registry.global || i < (*array).len {
                break;
            }
            array = registry.global;
        }
        if !found {
            (h.none)();
        }
    }
}
crate::foundations::layout!(
    reovim_listing_host_layout,
    ListingHost {
        registry,
        buffer,
        capacity,
        interrupt,
        columns,
        verbose,
        name_highlight,
        lua_highlight,
        kind,
        filter,
        title,
        character,
        put,
        translate,
        highlight,
        reference,
        special,
        last_set,
        break_check,
        none,
        number,
        text
    }
);
