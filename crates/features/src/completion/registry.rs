//! User-command registration and ownership, on Native ordered arrays.
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::{garray::GArray, startup::globals_retired, value::abi_types::ScriptContext};
#[repr(C)]
pub struct Command {
    pub name: *mut u8,
    pub flags: u32,
    pub replacement: *mut u8,
    pub default: i64,
    pub completion: i32,
    pub address: i32,
    pub context: ScriptContext,
    pub completion_argument: *mut u8,
    pub completion_reference: i32,
    pub preview_reference: i32,
    pub lua_reference: i32,
    // Uses the tail padding of ucmd_T. Zero means no native callback.
    pub native_reference: i32,
}
fn compare_bounded_c_name(name: &[u8], candidate: &[u8]) -> core::cmp::Ordering {
    let nul_pos = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    let name_c = &name[..nul_pos];
    match name_c.cmp(candidate) {
        core::cmp::Ordering::Equal => name.len().cmp(&candidate.len()),
        ord => ord,
    }
}

fn find_insertion_index<'a, F>(len: usize, name: &[u8], mut candidate_at: F) -> usize
where
    F: FnMut(usize) -> &'a [u8],
{
    // Caller has already established that the first entry is smaller.
    let mut left = 1;
    let mut right = len;
    while left < right {
        let middle = left + (right - left) / 2;
        if compare_bounded_c_name(name, candidate_at(middle)).is_gt() {
            left = middle + 1;
        } else {
            right = middle;
        }
    }
    left
}

#[derive(Debug, PartialEq, Eq)]
struct DelCommandArg<'a> {
    buffer_only: bool,
    name: &'a [u8],
    name_offset: usize,
}

fn parse_delcommand_arg(arg: &[u8]) -> DelCommandArg<'_> {
    if let Some(rest) = arg.strip_prefix(b"-buffer")
        && matches!(rest.first(), Some(b' ' | b'\t'))
    {
        let spaces = rest
            .iter()
            .take_while(|&&b| matches!(b, b' ' | b'\t'))
            .count();
        let offset = 7 + spaces;
        DelCommandArg {
            buffer_only: true,
            name: &arg[offset..],
            name_offset: offset,
        }
    } else {
        DelCommandArg {
            buffer_only: false,
            name: arg,
            name_offset: 0,
        }
    }
}
unsafe fn entry(array: *mut GArray, index: i32) -> *mut Command {
    unsafe { (*array).data.cast::<Command>().offset(index as isize) }
}
#[inline]
pub(crate) unsafe fn local_commands() -> *mut GArray {
    unsafe {
        let window = crate::value::window::control::reovim_prevwin_curwin();
        let buffer = *window
            .cast::<u8>()
            .add(crate::value::window::WIN_BUFFER)
            .cast::<*mut u8>();
        buffer.add(retired::BUF_UCMDS).cast()
    }
}
unsafe fn current() -> *mut GArray {
    unsafe {
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *globals_retired::curbuf.get().cast(),
        )
        .field(reovim_state::typed_refs::buf::USER_COMMANDS)
        .cast()
    }
}
unsafe fn release_reference(reference: *mut i32) {
    unsafe {
        if *reference != retired::LUA_NOREF {
            retired::api_free_luaref(*reference);
            *reference = retired::LUA_NOREF;
        }
    }
}
fn release_native_reference(reference: &mut i32) {
    let id = core::mem::take(reference);
    if id != 0 {
        crate::script::free_ref(crate::script::ScriptEngine::Native, id);
    }
}

/// # Safety
/// Command owns Native strings and script references and host services obey Native unwind/reentry contracts.
pub unsafe extern "C-unwind" fn reovim_free_ucmd(command: *mut Command) {
    unsafe {
        reovim_base::allocation::ops::free((*command).name.cast());
        reovim_base::allocation::ops::free((*command).replacement.cast());
        reovim_base::allocation::ops::free((*command).completion_argument.cast());
        release_reference(ptr::addr_of_mut!((*command).completion_reference));
        release_reference(ptr::addr_of_mut!((*command).lua_reference));
        release_native_reference(&mut (*command).native_reference);
        release_reference(ptr::addr_of_mut!((*command).preview_reference));
    }
}
/// # Safety
/// Array owns initialized command entries and Native allocator storage.
pub unsafe extern "C-unwind" fn reovim_uc_clear(array: *mut GArray) {
    unsafe {
        if !(*array).data.is_null() {
            let mut index = 0;
            while index < (*array).len {
                reovim_free_ucmd(entry(array, index));
                index += 1;
            }
        }
        crate::garray::clear(array);
    }
}
/// # Safety
/// Global/current-buffer command arrays and Native services are valid.
pub unsafe extern "C-unwind" fn reovim_ex_comclear() {
    unsafe {
        reovim_uc_clear(retired::ucmds.get());
        if !(*globals_retired::curbuf.get().cast::<*mut c_void>()).is_null() {
            reovim_uc_clear(current());
        }
    }
}
/// # Safety
/// Index is in the Native completion range; command arrays and borrowed names remain valid.
pub unsafe extern "C" fn reovim_get_user_commands(mut index: i32) -> *mut u8 {
    // SAFETY: Caller guarantees command arrays and NUL-terminated command names are valid.
    unsafe {
        let local = local_commands();
        if index < (*local).len {
            return (*entry(local, index)).name;
        }
        index -= (*local).len;
        let global = retired::ucmds.get();
        if index < (*global).len {
            let name = (*entry(global, index)).name;
            if (*local).len > 0 {
                let commands = core::slice::from_raw_parts(
                    (*local).data.cast::<Command>(),
                    (*local).len as usize,
                );
                let target = bytes(name);
                if commands
                    .binary_search_by(|command| bytes(command.name).cmp(target))
                    .is_ok()
                {
                    return c"".as_ptr().cast_mut().cast();
                }
            }
            return name;
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Index follows the Native command enumeration contract; arrays remain valid.
pub unsafe extern "C" fn reovim_expand_user_command_name(index: i32) -> *mut u8 {
    unsafe { reovim_get_user_commands(index - retired::CMD_SIZE) }
}
/// # Safety
/// Index is nonnegative and Native cmdidx/arrays/borrowed names are valid.
pub unsafe extern "C" fn reovim_get_user_command_name(index: i32, kind: i32) -> *mut u8 {
    unsafe {
        let global = retired::ucmds.get();
        if kind == retired::CMD_USER && index < (*global).len {
            return (*entry(global, index)).name;
        }
        if kind == retired::CMD_USER_BUF {
            let local = local_commands();
            if index < (*local).len {
                return (*entry(local, index)).name;
            }
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Index is in the Native address completion range, including its terminating NULL entry.
pub unsafe extern "C" fn reovim_get_user_cmd_addr_type(index: i32) -> *mut u8 {
    unsafe {
        (*retired::addr_type_complete
            .0
            .as_ptr()
            .offset(index as isize))
        .name
        .cast_mut()
    }
}
/// # Safety
/// Argument is readable Native NUL storage; arrays/ownership/services follow Native command contracts.
pub unsafe extern "C-unwind" fn reovim_ex_delcommand(argument: *const u8) {
    // SAFETY: Caller guarantees `argument` is NUL-terminated and command arrays are valid.
    unsafe {
        let parsed = parse_delcommand_arg(bytes(argument));
        let arg = argument.add(parsed.name_offset);
        let global = retired::ucmds.get();
        let mut array = current();
        let mut command = ptr::null_mut();
        let mut ordering = core::cmp::Ordering::Less;
        let mut index;
        loop {
            index = 0;
            while index < (*array).len {
                command = entry(array, index);
                ordering = parsed.name.cmp(bytes((*command).name));
                if !ordering.is_gt() {
                    break;
                }
                index += 1;
            }
            if array == global || ordering.is_eq() || parsed.buffer_only {
                break;
            }
            array = global;
        }
        if !ordering.is_eq() {
            retired::reovim_usercmd_native_registry_error(
                if parsed.buffer_only { 2 } else { 1 },
                arg,
            );
            return;
        }
        reovim_free_ucmd(command);
        (*array).len -= 1;
        if index < (*array).len {
            ptr::copy(command.add(1), command, ((*array).len - index) as usize);
        }
    }
}
/// # Safety
/// Name has readable bounded bytes; replacement is terminated. Ownership of incoming completion
/// argument and script references is transferred, including failure cleanup. Arrays/context/services are valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn reovim_uc_add_command(
    name: *const u8,
    name_length: usize,
    replacement: *const u8,
    flags: u32,
    default: i64,
    local_flags: i32,
    completion: i32,
    completion_argument: *mut u8,
    completion_reference: i32,
    preview_reference: i32,
    address: i32,
    lua_reference: i32,
    mut native_reference: i32,
    force: bool,
) -> i32 {
    // SAFETY: Caller guarantees `name` has `name_length` readable bytes, `replacement` is
    // NUL-terminated, and command arrays and script contexts are valid.
    unsafe {
        let name_slice = core::slice::from_raw_parts(name, name_length);
        let context = globals_retired::current_sctx.get().cast::<ScriptContext>();
        let mut converted = ptr::null_mut();
        retired::replace_termcodes(
            replacement,
            bytes(replacement).len(),
            &mut converted,
            0,
            0,
            ptr::null_mut(),
            *globals_retired::p_cpo
                .get()
                .cast_const()
                .cast::<*const u8>(),
        );
        if converted.is_null() {
            converted = crate::allocation::reovim_xstrdup(replacement);
        }
        let array = if local_flags & retired::UC_BUFFER != 0 {
            let array = current();
            if (*array).itemsize == 0 {
                crate::garray::reovim_ga_init(array, core::mem::size_of::<Command>() as i32, 4);
            }
            array
        } else {
            retired::ucmds.get()
        };
        let mut command = ptr::null_mut();
        let mut comparison = core::cmp::Ordering::Greater;
        let mut index = 0;
        if (*array).len > 0 {
            command = entry(array, 0);
            comparison = compare_bounded_c_name(name_slice, bytes((*command).name));
            if comparison.is_gt() {
                index = find_insertion_index((*array).len as usize, name_slice, |i| {
                    bytes((*entry(array, i as i32)).name)
                }) as i32;
                if index < (*array).len {
                    command = entry(array, index);
                    comparison = compare_bounded_c_name(name_slice, bytes((*command).name));
                } else {
                    comparison = core::cmp::Ordering::Greater;
                }
            }
        }
        if comparison.is_eq() {
            if !force
                && ((*command).context.id != (*context).id
                    || (*command).context.sequence == (*context).sequence)
            {
                retired::reovim_usercmd_native_registry_error(0, name);
                reovim_base::allocation::ops::free(converted.cast());
                reovim_base::allocation::ops::free(completion_argument.cast());
                let mut lua = lua_reference;
                let mut complete = completion_reference;
                let mut preview = preview_reference;
                release_reference(&mut lua);
                release_native_reference(&mut native_reference);
                release_reference(&mut complete);
                release_reference(&mut preview);
                return 0;
            }
            reovim_base::allocation::ops::free((*command).replacement.cast());
            (*command).replacement = ptr::null_mut();
            reovim_base::allocation::ops::free((*command).completion_argument.cast());
            (*command).completion_argument = ptr::null_mut();
            release_reference(ptr::addr_of_mut!((*command).lua_reference));
            release_native_reference(&mut (*command).native_reference);
            release_reference(ptr::addr_of_mut!((*command).completion_reference));
            release_reference(ptr::addr_of_mut!((*command).preview_reference));
        }
        if !comparison.is_eq() {
            crate::garray::grow(array, 1);
            let stored = crate::allocation::reovim_xstrnsave(name, name_length);
            command = entry(array, index);
            ptr::copy(command, command.add(1), ((*array).len - index) as usize);
            (*array).len += 1;
            (*command).name = stored;
        }
        (*command).replacement = converted;
        (*command).flags = flags;
        (*command).default = default;
        (*command).completion = completion;
        (*command).context = ptr::read(context);
        (*command).context.line += retired::reovim_usercmd_native_registry_sourcing();
        retired::nlua_set_sctx(ptr::addr_of_mut!((*command).context));
        (*command).completion_argument = completion_argument;
        (*command).completion_reference = completion_reference;
        (*command).preview_reference = preview_reference;
        (*command).address = address;
        (*command).lua_reference = lua_reference;
        (*command).native_reference = native_reference;
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cmp::Ordering;

    #[test]
    fn compare_bounded_c_name_handles_prefixes_exact_and_embedded_nul() {
        assert_eq!(compare_bounded_c_name(b"Foo", b"Foo"), Ordering::Equal);
        assert_eq!(compare_bounded_c_name(b"Foo", b"FooBar"), Ordering::Less);
        assert_eq!(compare_bounded_c_name(b"FooBar", b"Foo"), Ordering::Greater);
        assert_eq!(compare_bounded_c_name(b"Alpha", b"Beta"), Ordering::Less);
        assert_eq!(compare_bounded_c_name(b"Foo\0x", b"Foo"), Ordering::Greater);
        assert_eq!(compare_bounded_c_name(b"Foo\0x", b"FooB"), Ordering::Less);
    }

    #[test]
    fn find_insertion_index_locates_sorted_slot_and_duplicates() {
        let names: &[&[u8]] = &[b"Alpha", b"Beta", b"Delta", b"Gamma"];
        assert_eq!(find_insertion_index(names.len(), b"Beta", |i| names[i]), 1);
        assert_eq!(
            find_insertion_index(names.len(), b"Charlie", |i| names[i]),
            2
        );
        assert_eq!(find_insertion_index(names.len(), b"Zeta", |i| names[i]), 4);
        assert_eq!(find_insertion_index(names.len(), b"Bet", |i| names[i]), 1);
    }

    #[test]
    fn parse_delcommand_arg_handles_buffer_flag_and_plain_names() {
        assert_eq!(
            parse_delcommand_arg(b"-buffer   MyCmd"),
            DelCommandArg {
                buffer_only: true,
                name: b"MyCmd",
                name_offset: 10,
            }
        );
        assert_eq!(
            parse_delcommand_arg(b"-buffer\tFoo"),
            DelCommandArg {
                buffer_only: true,
                name: b"Foo",
                name_offset: 8,
            }
        );
        assert_eq!(
            parse_delcommand_arg(b"-bufferExtra"),
            DelCommandArg {
                buffer_only: false,
                name: b"-bufferExtra",
                name_offset: 0,
            }
        );
        assert_eq!(
            parse_delcommand_arg(b"PlainCmd"),
            DelCommandArg {
                buffer_only: false,
                name: b"PlainCmd",
                name_offset: 0,
            }
        );
    }
}
