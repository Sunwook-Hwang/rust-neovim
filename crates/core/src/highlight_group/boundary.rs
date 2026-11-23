//! Complete highlight-group entry points reuse the existing Rust group controllers.
use super::*;
#[repr(C)]
pub struct BoundaryHost {
    pub groups: *const GroupHost,
    pub allocation: *const crate::allocation::AllocationHost,
    pub names: *mut crate::maps::Map,
    pub arena: *mut crate::allocation::Arena,
    pub initial_commandline: *const *const u8,
    pub delay: unsafe extern "C" fn(u64, bool),
}
/// # Safety
/// Host owns the Native group array, name map and arena, with no live consumers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_free_highlight(host: *const BoundaryHost) {
    unsafe {
        let h = &*host;
        let groups = &*h.groups;
        garray::reovim_ga_clear(groups.array, groups.groups);
        crate::maps::reovim_map_destroy(h.names, groups.array);
        let memory = crate::allocation::reovim_arena_finish(h.arena, h.allocation);
        crate::allocation::reovim_arena_mem_free(memory, h.allocation);
    }
}
/// # Safety
/// Expand and host obey the existing completion contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_get_highlight_name(
    expand: *mut c_void,
    index: i32,
    host: *const BoundaryHost,
) -> *mut u8 {
    unsafe { reovim_get_highlight_name_ext(expand, index, true, (*host).groups).cast_mut() }
}
/// # Safety
/// Name is Native NUL-terminated text and the group host is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_highlight_exists(
    name: *const u8,
    host: *const BoundaryHost,
) -> i32 {
    unsafe { i32::from(reovim_group_syn_name2id(name, host) > 0) }
}
/// # Safety
/// Index is a valid zero-based Native highlight table slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_highlight_group_name(
    index: i32,
    host: *const BoundaryHost,
) -> *mut u8 {
    unsafe { (*group(&*(*host).groups, index)).name }
}
/// # Safety
/// Index is a valid zero-based Native highlight table slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_highlight_link_id(
    index: i32,
    host: *const BoundaryHost,
) -> i32 {
    unsafe { (*group(&*(*host).groups, index)).link }
}
/// # Safety
/// Count follows the Native list pacing range; host services obey message lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_highlight_list_two(
    count: i32,
    id: i32,
    host: *const BoundaryHost,
) {
    unsafe {
        let h = &*host;
        crate::message::reovim_msg_puts_hl(
            c"N \x08I \x08!  \x08"
                .as_ptr()
                .cast::<u8>()
                .offset((count / 11) as isize),
            id,
            false,
            (*h.groups).messages,
        );
        crate::message::reovim_msg_clr_eos((*h.groups).messages);
        crate::ui::reovim_ui_flush((*(*h.groups).messages).ui);
        (h.delay)(
            if count == 99 {
                40
            } else {
                (count as u64).wrapping_mul(50)
            },
            false,
        );
    }
}
/// # Safety
/// Group array is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_highlight_num_groups(host: *const BoundaryHost) -> i32 {
    unsafe { (*(*(*host).groups).groups).len }
}
/// # Safety
/// Current window and namespace/group services obey their Native lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_syn_get_final_id(id: i32, host: *const BoundaryHost) -> i32 {
    unsafe { current_final_id(&*(*host).groups, id) }
}
/// # Safety
/// ID names a valid Native group.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_syn_id2attr(id: i32, host: *const BoundaryHost) -> i32 {
    unsafe {
        let mut optional = false;
        reovim_syn_ns_id2attr(-1, id, &mut optional, (*host).groups)
    }
}
/// # Safety
/// Host points to a live Native group array; result is borrowed storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_syn_id2name(id: i32, host: *const BoundaryHost) -> *mut u8 {
    unsafe {
        let h = &*(*host).groups;
        if id <= 0 || id > (*h.groups).len {
            c"".as_ptr().cast::<u8>().cast_mut()
        } else {
            (*group(h, id - 1)).name
        }
    }
}
/// # Safety
/// Command list and Native command execution services remain live through callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_syn_init_cmdline_highlight(
    reset: bool,
    init: bool,
    host: *const BoundaryHost,
) {
    unsafe {
        let h = &*host;
        let mut index = 0;
        while !(*h.initial_commandline.add(index)).is_null() {
            highlight_command(&*h.groups, *h.initial_commandline.add(index), reset, init);
            index += 1;
        }
    }
}
/// # Safety
/// Name is Native NUL-terminated text and namespace callbacks obey Native lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_syn_name2attr(
    name: *const u8,
    host: *const BoundaryHost,
) -> i32 {
    unsafe {
        let id = reovim_group_syn_name2id(name, host);
        if id != 0 {
            reovim_group_syn_id2attr(id, host)
        } else {
            0
        }
    }
}
/// # Safety
/// Name is Native NUL-terminated text; @ lookup can add parent groups.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_group_syn_name2id(
    name: *const u8,
    host: *const BoundaryHost,
) -> i32 {
    unsafe {
        let h = &*(*host).groups;
        let length = garray::string_len(name);
        if *name == b'@' {
            check_group(h, name, length)
        } else {
            lookup(h, name, length)
        }
    }
}

pub(crate) unsafe fn syn_name2id(name: *const u8) -> i32 {
    unsafe { reovim_group_syn_name2id(name, crate::api::helpers::reovim_api_helpers_host.groups) }
}

pub(crate) unsafe fn syn_id2attr(id: i32) -> i32 {
    unsafe { reovim_group_syn_id2attr(id, crate::api::helpers::reovim_api_helpers_host.groups) }
}
