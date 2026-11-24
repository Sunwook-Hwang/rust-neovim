//! Complete highlight-group entry points reuse the existing Rust group controllers.
use super::*;
#[repr(C)]
pub struct BoundaryHost {
    pub groups: *const GroupHost,
}
/// # Safety
/// Host owns the Native group array, name map and arena, with no live consumers.
pub unsafe extern "C" fn reovim_group_free_highlight(_host: *const BoundaryHost) {
    unsafe {
        let groups = &super::retired::reovim_highlight_group_host;
        let alloc = &raw const crate::foundations::memory_retired::reovim_allocation_host;
        garray::reovim_ga_clear(groups.array(), groups.groups);
        crate::maps::reovim_map_destroy(&raw mut super::retired::highlight_unames, groups.array());
        let memory =
            crate::allocation::reovim_arena_finish(&raw mut super::retired::highlight_arena, alloc);
        crate::allocation::reovim_arena_mem_free(memory, alloc);
    }
}
/// # Safety
/// Expand and host obey the existing completion contract.
pub unsafe extern "C" fn reovim_group_get_highlight_name(
    expand: *mut c_void,
    index: i32,
    _host: *const BoundaryHost,
) -> *mut u8 {
    unsafe {
        reovim_get_highlight_name_ext(
            expand,
            index,
            true,
            &raw const super::retired::reovim_highlight_group_host,
        )
        .cast_mut()
    }
}
/// # Safety
/// Name is Native NUL-terminated text and the group host is live.
pub unsafe extern "C" fn reovim_group_highlight_exists(
    name: *const u8,
    host: *const BoundaryHost,
) -> i32 {
    unsafe { i32::from(reovim_group_syn_name2id(name, host) > 0) }
}
/// # Safety
/// Index is a valid zero-based Native highlight table slot.
pub unsafe extern "C" fn reovim_group_highlight_group_name(
    index: i32,
    _host: *const BoundaryHost,
) -> *mut u8 {
    unsafe { (*group(&super::retired::reovim_highlight_group_host, index)).name }
}
/// # Safety
/// Index is a valid zero-based Native highlight table slot.
pub unsafe extern "C" fn reovim_group_highlight_link_id(
    index: i32,
    _host: *const BoundaryHost,
) -> i32 {
    unsafe { (*group(&super::retired::reovim_highlight_group_host, index)).link }
}
/// # Safety
/// Count follows the Native list pacing range; host services obey message lifetimes.
pub unsafe extern "C" fn reovim_group_highlight_list_two(
    count: i32,
    id: i32,
    _host: *const BoundaryHost,
) {
    unsafe {
        let groups = &super::retired::reovim_highlight_group_host;
        crate::message::reovim_msg_puts_hl(
            c"N \x08I \x08!  \x08"
                .as_ptr()
                .cast::<u8>()
                .offset((count / 11) as isize),
            id,
            false,
            groups.messages,
        );
        crate::message::reovim_msg_clr_eos(groups.messages);
        crate::ui::reovim_ui_flush((*groups.messages).ui);
        super::retired::os_delay(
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
pub unsafe extern "C" fn reovim_group_highlight_num_groups(_host: *const BoundaryHost) -> i32 {
    unsafe { (*super::retired::reovim_highlight_group_host.groups).len }
}
/// # Safety
/// Current window and namespace/group services obey their Native lifetimes.
pub unsafe extern "C" fn reovim_group_syn_get_final_id(id: i32, _host: *const BoundaryHost) -> i32 {
    unsafe { current_final_id(&super::retired::reovim_highlight_group_host, id) }
}
/// # Safety
/// ID names a valid Native group.
pub unsafe extern "C" fn reovim_group_syn_id2attr(id: i32, _host: *const BoundaryHost) -> i32 {
    unsafe {
        let mut optional = false;
        reovim_syn_ns_id2attr(
            -1,
            id,
            &mut optional,
            &raw const super::retired::reovim_highlight_group_host,
        )
    }
}
/// # Safety
/// Host points to a live Native group array; result is borrowed storage.
pub unsafe extern "C" fn reovim_group_syn_id2name(id: i32, _host: *const BoundaryHost) -> *mut u8 {
    unsafe {
        let h = &super::retired::reovim_highlight_group_host;
        if id <= 0 || id > (*h.groups).len {
            c"".as_ptr().cast::<u8>().cast_mut()
        } else {
            (*group(h, id - 1)).name
        }
    }
}
/// # Safety
/// Command list and Native command execution services remain live through callbacks.
pub unsafe extern "C" fn reovim_group_syn_init_cmdline_highlight(
    reset: bool,
    init: bool,
    _host: *const BoundaryHost,
) {
    unsafe {
        let initial_commandline: *const *const u8 =
            super::retired::highlight_init_cmdline.as_ptr().cast();
        let mut index = 0;
        while !(*initial_commandline.add(index)).is_null() {
            highlight_command(
                &super::retired::reovim_highlight_group_host,
                *initial_commandline.add(index),
                reset,
                init,
            );
            index += 1;
        }
    }
}
/// # Safety
/// Name is Native NUL-terminated text and namespace callbacks obey Native lifetimes.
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
pub unsafe extern "C" fn reovim_group_syn_name2id(
    name: *const u8,
    _host: *const BoundaryHost,
) -> i32 {
    unsafe {
        let h = &super::retired::reovim_highlight_group_host;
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
