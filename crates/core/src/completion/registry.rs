//! User-command registration and ownership, on Native ordered arrays.
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::{
    garray::GArray, startup::globals_retired, value::expression::evaluator::parser::ScriptContext,
};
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
    // Uses the tail padding of ucmd_T. Zero means no Steel callback.
    pub steel_reference: i32,
}
use crate::ffi::libc_ext::strcmp;
use crate::ffi::libc_ext::strncmp;
unsafe fn ordered_comparison(name: *const u8, length: usize, candidate: *const u8) -> i32 {
    unsafe {
        let comparison = strncmp(name.cast(), candidate.cast(), length);
        if comparison != 0 {
            comparison
        } else {
            length.cmp(&bytes(candidate).len()) as i32
        }
    }
}
unsafe fn insertion_index(name: *const u8, length: usize, array: *mut GArray) -> i32 {
    unsafe {
        // Caller has already established that the first entry is smaller.
        let mut left = 1;
        let mut right = (*array).len;
        while left < right {
            let middle = left + (right - left) / 2;
            let candidate = (*entry(array, middle)).name;
            let comparison = strncmp(name.cast(), candidate.cast(), length);
            let greater = comparison > 0 || (comparison == 0 && length > bytes(candidate).len());
            if greater {
                left = middle + 1;
            } else {
                right = middle;
            }
        }
        left
    }
}
unsafe fn entry(array: *mut GArray, index: i32) -> *mut Command {
    unsafe { (*array).data.cast::<Command>().offset(index as isize) }
}
#[inline]
pub(crate) unsafe fn local_commands() -> *mut GArray {
    unsafe {
        let window = crate::value::window::control::reovim_prevwin_curwin(
            &raw const crate::value::window::retired::reovim_window_control_host,
        );
        let buffer = *window
            .cast::<u8>()
            .add(crate::value::window::WIN_BUFFER)
            .cast::<*mut u8>();
        buffer.add(retired::BUF_UCMDS).cast()
    }
}
unsafe fn current() -> *mut GArray {
    unsafe {
        field(
            *(&raw mut globals_retired::curbuf).cast(),
            retired::BUF_UCMDS,
        )
    }
}
unsafe fn release_reference(reference: *mut i32) {
    unsafe {
        if let Some(id) = crate::script::steel_keymap_ref(*reference) {
            crate::script::free_ref(crate::script::ScriptEngine::Steel, id);
            *reference = retired::LUA_NOREF;
        } else if *reference != retired::LUA_NOREF {
            retired::api_free_luaref(*reference);
            *reference = retired::LUA_NOREF;
        }
    }
}
fn release_steel_reference(reference: &mut i32) {
    let id = core::mem::take(reference);
    if id > 0 {
        crate::script::free_ref(crate::script::ScriptEngine::Steel, id);
    } else if id < 0 {
        crate::script::free_ref(crate::script::ScriptEngine::Native, -id);
    }
}

/// # Safety
/// Command owns Native strings and script references and host services obey Native unwind/reentry contracts.
pub unsafe extern "C-unwind" fn reovim_free_ucmd(command: *mut Command) {
    unsafe {
        let alloc = &crate::foundations::memory_retired::reovim_allocation_host;
        alloc.free((*command).name.cast());
        alloc.free((*command).replacement.cast());
        alloc.free((*command).completion_argument.cast());
        release_reference(ptr::addr_of_mut!((*command).completion_reference));
        release_reference(ptr::addr_of_mut!((*command).lua_reference));
        release_steel_reference(&mut (*command).steel_reference);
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
        crate::garray::clear(&raw const retired::reovim_array_host, array);
    }
}
/// # Safety
/// Global/current-buffer command arrays and Native services are valid.
pub unsafe extern "C-unwind" fn reovim_ex_comclear() {
    unsafe {
        reovim_uc_clear(&raw mut retired::ucmds);
        if !(*(&raw mut globals_retired::curbuf).cast::<*mut c_void>()).is_null() {
            reovim_uc_clear(current());
        }
    }
}
/// # Safety
/// Index is in the Native completion range; command arrays and borrowed names remain valid.
pub unsafe extern "C" fn reovim_get_user_commands(mut index: i32) -> *mut u8 {
    unsafe {
        let local = local_commands();
        if index < (*local).len {
            return (*entry(local, index)).name;
        }
        index -= (*local).len;
        let global = &raw mut retired::ucmds;
        if index < (*global).len {
            let name = (*entry(global, index)).name;
            if (*local).len > 0 {
                let commands = core::slice::from_raw_parts(
                    (*local).data.cast::<Command>(),
                    (*local).len as usize,
                );
                if commands
                    .binary_search_by(|command| strcmp(command.name, name).cmp(&0))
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
        let global = &raw mut retired::ucmds;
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
    unsafe {
        let mut arg = argument;
        let mut buffer_only = false;
        if has_prefix(arg, b"-buffer") && matches!(*arg.add(7), b' ' | b'\t') {
            buffer_only = true;
            arg = arg.add(7);
            while matches!(*arg, b' ' | b'\t') {
                arg = arg.add(1);
            }
        }
        let global = &raw mut retired::ucmds;
        let mut array = current();
        let mut command = ptr::null_mut();
        let mut result = -1;
        let mut index;
        loop {
            index = 0;
            while index < (*array).len {
                command = entry(array, index);
                result = strcmp(arg.cast(), (*command).name.cast());
                if result <= 0 {
                    break;
                }
                index += 1;
            }
            if array == global || result == 0 || buffer_only {
                break;
            }
            array = global;
        }
        if result != 0 {
            retired::reovim_usercmd_native_registry_error(if buffer_only { 2 } else { 1 }, arg);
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
    mut steel_reference: i32,
    force: bool,
) -> i32 {
    unsafe {
        let alloc_ptr = &raw const crate::foundations::memory_retired::reovim_allocation_host;
        let alloc = &*alloc_ptr;
        let array_host = &raw const retired::reovim_array_host;
        let context = (&raw mut globals_retired::current_sctx).cast::<ScriptContext>();
        let mut converted = ptr::null_mut();
        retired::replace_termcodes(
            replacement,
            bytes(replacement).len(),
            &mut converted,
            0,
            0,
            ptr::null_mut(),
            *(&raw const globals_retired::p_cpo).cast::<*const u8>(),
        );
        if converted.is_null() {
            converted = crate::allocation::reovim_xstrdup(replacement, alloc_ptr);
        }
        let array = if local_flags & retired::UC_BUFFER != 0 {
            let array = current();
            if (*array).itemsize == 0 {
                crate::garray::reovim_ga_init(
                    array_host,
                    array,
                    core::mem::size_of::<Command>() as i32,
                    4,
                );
            }
            array
        } else {
            &raw mut retired::ucmds
        };
        let mut command = ptr::null_mut();
        let mut comparison = 1;
        let mut index = 0;
        if (*array).len > 0 {
            command = entry(array, 0);
            comparison = ordered_comparison(name, name_length, (*command).name);
            if comparison > 0 {
                index = insertion_index(name, name_length, array);
                if index < (*array).len {
                    command = entry(array, index);
                    comparison = ordered_comparison(name, name_length, (*command).name);
                } else {
                    comparison = 1;
                }
            }
        }
        if comparison == 0 {
            if !force
                && ((*command).context.id != (*context).id
                    || (*command).context.sequence == (*context).sequence)
            {
                retired::reovim_usercmd_native_registry_error(0, name);
                alloc.free(converted.cast());
                alloc.free(completion_argument.cast());
                let mut lua = lua_reference;
                let mut complete = completion_reference;
                let mut preview = preview_reference;
                release_reference(&mut lua);
                release_steel_reference(&mut steel_reference);
                release_reference(&mut complete);
                release_reference(&mut preview);
                return 0;
            }
            alloc.free((*command).replacement.cast());
            (*command).replacement = ptr::null_mut();
            alloc.free((*command).completion_argument.cast());
            (*command).completion_argument = ptr::null_mut();
            release_reference(ptr::addr_of_mut!((*command).lua_reference));
            release_steel_reference(&mut (*command).steel_reference);
            release_reference(ptr::addr_of_mut!((*command).completion_reference));
            release_reference(ptr::addr_of_mut!((*command).preview_reference));
        }
        if comparison != 0 {
            crate::garray::grow(array_host, array, 1);
            let stored = crate::allocation::reovim_xstrnsave(name, name_length, alloc_ptr);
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
        (*command).steel_reference = steel_reference;
        1
    }
}
