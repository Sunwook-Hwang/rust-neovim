//! User-command registration and ownership, on Native ordered arrays.
use super::attributes::AttributeHost;
use super::*;
use crate::{
    allocation::AllocationHost,
    garray::{ArrayHost, GArray},
    value::expression::evaluator::parser::ScriptContext,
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
}
#[repr(C)]
pub struct RegistryHost {
    pub window_control: *const crate::value::window::control::ControlHost,
    pub global: *mut GArray,
    pub current_buffer: *mut *mut c_void,
    pub buffer_commands: usize,

    pub array: *const ArrayHost,
    pub allocation: *const AllocationHost,
    pub attributes: *const AttributeHost,
    pub context: *mut ScriptContext,
    pub sourcing_line: unsafe extern "C" fn() -> i32,
    pub set_context: unsafe extern "C-unwind" fn(*mut ScriptContext),
    pub lua_free: unsafe extern "C-unwind" fn(i32),
    pub no_reference: i32,
    pub buffer_flag: i32,
    pub user: i32,
    pub user_buffer: i32,
    pub command_size: i32,
    pub cpo: *const *const u8,
    pub termcodes: unsafe extern "C" fn(
        *const u8,
        usize,
        *mut *mut u8,
        i32,
        i32,
        *mut bool,
        *const u8,
    ) -> *mut u8,
    pub error: unsafe extern "C" fn(i32, *const u8),
}
unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, n: usize) -> i32;
}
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
unsafe fn current(host: &RegistryHost) -> *mut GArray {
    unsafe { field(*host.current_buffer, host.buffer_commands) }
}
unsafe fn release_reference(reference: *mut i32, host: &RegistryHost) {
    unsafe {
        if *reference != host.no_reference {
            (host.lua_free)(*reference);
            *reference = host.no_reference;
        }
    }
}
/// # Safety
/// Command owns Native strings/Lua references and host services obey Native unwind/reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_free_ucmd(command: *mut Command, host: *const RegistryHost) {
    unsafe {
        let h = &*host;
        ((*h.allocation).free)((*command).name.cast());
        ((*h.allocation).free)((*command).replacement.cast());
        ((*h.allocation).free)((*command).completion_argument.cast());
        release_reference(ptr::addr_of_mut!((*command).completion_reference), h);
        release_reference(ptr::addr_of_mut!((*command).lua_reference), h);
        release_reference(ptr::addr_of_mut!((*command).preview_reference), h);
    }
}
/// # Safety
/// Array owns initialized command entries and Native allocator storage; host is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_uc_clear(array: *mut GArray, host: *const RegistryHost) {
    unsafe {
        let h = &*host;
        if !(*array).data.is_null() {
            let mut index = 0;
            while index < (*array).len {
                reovim_free_ucmd(entry(array, index), host);
                index += 1;
            }
        }
        crate::garray::clear(h.array, array);
    }
}
/// # Safety
/// Global/current-buffer command arrays and Native services are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_comclear(host: *const RegistryHost) {
    unsafe {
        let h = &*host;
        reovim_uc_clear(h.global, host);
        if !(*h.current_buffer).is_null() {
            reovim_uc_clear(current(h), host);
        }
    }
}
/// # Safety
/// Index is in the Native completion range; command arrays and borrowed names remain valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_user_commands(
    mut index: i32,
    host: *const RegistryHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let local = h.local();
        if index < (*local).len {
            return (*entry(local, index)).name;
        }
        index -= (*local).len;
        if index < (*h.global).len {
            let name = (*entry(h.global, index)).name;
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_expand_user_command_name(
    index: i32,
    host: *const RegistryHost,
) -> *mut u8 {
    unsafe { reovim_get_user_commands(index - (*host).command_size, host) }
}
/// # Safety
/// Index is nonnegative and Native cmdidx/arrays/borrowed names are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_user_command_name(
    index: i32,
    kind: i32,
    host: *const RegistryHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if kind == h.user && index < (*h.global).len {
            return (*entry(h.global, index)).name;
        }
        if kind == h.user_buffer {
            let local = h.local();
            if index < (*local).len {
                return (*entry(local, index)).name;
            }
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Index is in the Native address completion range, including its terminating NULL entry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_user_cmd_addr_type(
    index: i32,
    host: *const RegistryHost,
) -> *mut u8 {
    unsafe {
        (*(*(*host).attributes).addresses.offset(index as isize))
            .name
            .cast_mut()
    }
}
/// # Safety
/// Argument is readable Native NUL storage; arrays/ownership/services follow Native command contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_delcommand(
    argument: *const u8,
    host: *const RegistryHost,
) {
    unsafe {
        let h = &*host;
        let mut arg = argument;
        let mut buffer_only = false;
        if has_prefix(arg, b"-buffer") && matches!(*arg.add(7), b' ' | b'\t') {
            buffer_only = true;
            arg = arg.add(7);
            while matches!(*arg, b' ' | b'\t') {
                arg = arg.add(1);
            }
        }
        let mut array = current(h);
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
            if array == h.global || result == 0 || buffer_only {
                break;
            }
            array = h.global;
        }
        if result != 0 {
            (h.error)(if buffer_only { 2 } else { 1 }, arg);
            return;
        }
        reovim_free_ucmd(command, host);
        (*array).len -= 1;
        if index < (*array).len {
            ptr::copy(command.add(1), command, ((*array).len - index) as usize);
        }
    }
}
/// # Safety
/// Name has readable bounded bytes; replacement is terminated. Ownership of incoming completion
/// argument/Lua references is transferred, including failure cleanup. Arrays/context/services are valid.
#[unsafe(no_mangle)]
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
    force: bool,
    host: *const RegistryHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut converted = ptr::null_mut();
        (h.termcodes)(
            replacement,
            bytes(replacement).len(),
            &mut converted,
            0,
            0,
            ptr::null_mut(),
            *h.cpo,
        );
        if converted.is_null() {
            converted = crate::allocation::reovim_xstrdup(replacement, h.allocation);
        }
        let array = if local_flags & h.buffer_flag != 0 {
            let array = current(h);
            if (*array).itemsize == 0 {
                crate::garray::reovim_ga_init(
                    h.array,
                    array,
                    core::mem::size_of::<Command>() as i32,
                    4,
                );
            }
            array
        } else {
            h.global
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
                && ((*command).context.id != (*h.context).id
                    || (*command).context.sequence == (*h.context).sequence)
            {
                (h.error)(0, name);
                ((*h.allocation).free)(converted.cast());
                ((*h.allocation).free)(completion_argument.cast());
                let mut lua = lua_reference;
                let mut complete = completion_reference;
                let mut preview = preview_reference;
                release_reference(&mut lua, h);
                release_reference(&mut complete, h);
                release_reference(&mut preview, h);
                return 0;
            }
            ((*h.allocation).free)((*command).replacement.cast());
            (*command).replacement = ptr::null_mut();
            ((*h.allocation).free)((*command).completion_argument.cast());
            (*command).completion_argument = ptr::null_mut();
            release_reference(ptr::addr_of_mut!((*command).lua_reference), h);
            release_reference(ptr::addr_of_mut!((*command).completion_reference), h);
            release_reference(ptr::addr_of_mut!((*command).preview_reference), h);
        }
        if comparison != 0 {
            crate::garray::grow(h.array, array, 1);
            let stored = crate::allocation::reovim_xstrnsave(name, name_length, h.allocation);
            command = entry(array, index);
            ptr::copy(command, command.add(1), ((*array).len - index) as usize);
            (*array).len += 1;
            (*command).name = stored;
        }
        (*command).replacement = converted;
        (*command).flags = flags;
        (*command).default = default;
        (*command).completion = completion;
        (*command).context = ptr::read(h.context);
        (*command).context.line += (h.sourcing_line)();
        (h.set_context)(ptr::addr_of_mut!((*command).context));
        (*command).completion_argument = completion_argument;
        (*command).completion_reference = completion_reference;
        (*command).preview_reference = preview_reference;
        (*command).address = address;
        (*command).lua_reference = lua_reference;
        1
    }
}
crate::foundations::layout!(
    reovim_registry_command_layout,
    Command {
        name,
        flags,
        replacement,
        default,
        completion,
        address,
        context,
        completion_argument,
        completion_reference,
        preview_reference,
        lua_reference
    }
);
crate::foundations::layout!(
    reovim_registry_host_layout,
    RegistryHost {
        window_control,
        global,
        current_buffer,
        buffer_commands,
        array,
        allocation,
        attributes,
        context,
        sourcing_line,
        set_context,
        lua_free,
        no_reference,
        buffer_flag,
        user,
        user_buffer,
        command_size,
        cpo,
        termcodes,
        error
    }
);

impl RegistryHost {
    #[inline]
    pub(crate) unsafe fn local(&self) -> *mut GArray {
        unsafe {
            let w = &*(*self.window_control).windows;
            let window = crate::value::window::control::reovim_prevwin_curwin(self.window_control);
            let buffer = *window.cast::<u8>().add(w.win_buffer).cast::<*mut u8>();
            buffer.add(self.buffer_commands).cast()
        }
    }
}
