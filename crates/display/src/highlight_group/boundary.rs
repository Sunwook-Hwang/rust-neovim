//! Complete highlight-group entry points reuse the existing Rust group controllers.
use super::*;
/// # Safety
/// Host owns the Native group array, name map and arena, with no live consumers.
pub unsafe extern "C" fn reovim_group_free_highlight() {
    super::retired::clear_groups();
    super::retired::clear_highlight_unames();
    // SAFETY: No live consumers remain when freeing the highlight name arena.
    unsafe {
        let memory = crate::allocation::reovim_arena_finish(super::retired::highlight_arena_ptr());
        crate::allocation::reovim_arena_mem_free(memory);
    }
}
/// # Safety
/// Expand and host obey the existing completion contract.
pub unsafe extern "C" fn reovim_group_get_highlight_name(
    expand: *mut c_void,
    index: i32,
) -> *mut u8 {
    // SAFETY: Caller supplies a valid completion expand pointer and index.
    unsafe { reovim_get_highlight_name_ext(expand, index, true).cast_mut() }
}
/// # Safety
/// Name is Native NUL-terminated text and the group host is live.
pub unsafe extern "C" fn reovim_group_highlight_exists(name: *const u8) -> i32 {
    // SAFETY: Caller supplies valid NUL-terminated `name` text.
    unsafe { i32::from(reovim_group_syn_name2id(name) > 0) }
}
/// # Safety
/// Index is a valid zero-based Native highlight table slot.
pub unsafe extern "C" fn reovim_group_highlight_group_name(index: i32) -> *mut u8 {
    super::get_group(index).name
}
/// # Safety
/// Index is a valid zero-based Native highlight table slot.
pub unsafe extern "C" fn reovim_group_highlight_link_id(index: i32) -> i32 {
    super::get_group(index).link
}
/// # Safety
/// Count follows the Native list pacing range; host services obey message lifetimes.
pub unsafe extern "C" fn reovim_group_highlight_list_two(count: i32, id: i32) {
    const LIST_PROGRESS: &[u8] = b"N \x08I \x08!  \x08\0";
    let offset = (count / 11).clamp(0, (LIST_PROGRESS.len() - 1) as i32) as usize;
    // SAFETY: `LIST_PROGRESS[offset..]` is a static NUL-terminated string; message/UI hosts are live.
    unsafe {
        crate::message::reovim_msg_puts_hl(LIST_PROGRESS[offset..].as_ptr(), id, false);
        crate::message::reovim_msg_clr_eos();
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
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
pub unsafe extern "C" fn reovim_group_highlight_num_groups() -> i32 {
    super::groups_len()
}
/// # Safety
/// Current window and namespace/group services obey their Native lifetimes.
pub use super::current_final_id as reovim_group_syn_get_final_id;
/// # Safety
/// ID names a valid Native group.
pub unsafe extern "C" fn reovim_group_syn_id2attr(id: i32) -> i32 {
    let mut optional = false;
    // SAFETY: Group/namespace host storage is live for `id`.
    unsafe { reovim_syn_ns_id2attr(-1, id, &mut optional) }
}
/// # Safety
/// Host points to a live Native group array; result is borrowed storage.
pub unsafe extern "C" fn reovim_group_syn_id2name(id: i32) -> *mut u8 {
    if id <= 0 || id > super::groups_len() {
        c"".as_ptr().cast::<u8>().cast_mut()
    } else {
        super::get_group(id - 1).name
    }
}
/// # Safety
/// Command list and Native command execution services remain live through callbacks.
pub use super::apply_init_cmdline as reovim_group_syn_init_cmdline_highlight;
/// # Safety
/// Name is Native NUL-terminated text and namespace callbacks obey Native lifetimes.
pub unsafe extern "C" fn reovim_group_syn_name2attr(name: *const u8) -> i32 {
    // SAFETY: Caller supplies valid NUL-terminated `name` text; namespace/group tables are live.
    unsafe {
        let id = reovim_group_syn_name2id(name);
        if id != 0 {
            reovim_group_syn_id2attr(id)
        } else {
            0
        }
    }
}
/// # Safety
/// Name is Native NUL-terminated text; @ lookup can add parent groups.
pub unsafe extern "C" fn reovim_group_syn_name2id(name: *const u8) -> i32 {
    // SAFETY: Caller supplies valid NUL-terminated `name` text.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        if bytes.first() == Some(&b'@') {
            check_group(bytes.as_ptr(), bytes.len())
        } else {
            lookup(bytes.as_ptr(), bytes.len())
        }
    }
}

pub use self::{reovim_group_syn_id2attr as syn_id2attr, reovim_group_syn_name2id as syn_name2id};
