//! Complete highlight-group entry points reuse the existing Rust group controllers.
use super::*;
/// Frees the thread-local highlight group table, lookup map, and owned name buffers.
pub extern "C" fn reovim_group_free_highlight() {
    super::retired::clear_groups();
    super::retired::clear_highlight_unames();
    super::retired::clear_highlight_names();
}
pub extern "C" fn reovim_group_get_highlight_name(
    _expand: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    reovim_get_highlight_name_ext(index, true).cast_mut()
}
/// # Safety
/// Name is Native NUL-terminated text and the group host is live.
pub unsafe extern "C" fn reovim_group_highlight_exists(name: *const u8) -> i32 {
    // SAFETY: Caller supplies valid NUL-terminated `name` text.
    unsafe { i32::from(reovim_group_syn_name2id(name) > 0) }
}
pub extern "C" fn reovim_group_highlight_group_name(index: i32) -> *mut u8 {
    super::get_group(index).name
}
pub extern "C" fn reovim_group_highlight_link_id(index: i32) -> i32 {
    super::group_link(index)
}
pub extern "C" fn reovim_group_highlight_list_two(count: i32, id: i32) {
    const LIST_PROGRESS: &[u8] = b"N \x08I \x08!  \x08";
    let offset = (count / 11).clamp(0, LIST_PROGRESS.len() as i32) as usize;
    crate::message::msg_puts_hl_bytes(&LIST_PROGRESS[offset..], id, false);
    crate::message::reovim_msg_clr_eos();
    crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    // SAFETY: Delay helper is invoked on the main editor thread.
    unsafe {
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
pub extern "C" fn reovim_group_highlight_num_groups() -> i32 {
    super::group_count()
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
pub extern "C" fn reovim_group_syn_id2name(id: i32) -> *mut u8 {
    if id <= 0 || id > super::groups_len() {
        c"".as_ptr().cast::<u8>().cast_mut()
    } else {
        super::get_group(id - 1).name
    }
}
/// Returns the borrowed highlight group name and its byte length for `id`.
pub(crate) fn syn_id2name_api_string(id: i32) -> crate::decoration::ApiString {
    if id <= 0 || id > super::groups_len() {
        crate::decoration::ApiString {
            data: c"".as_ptr().cast::<u8>().cast_mut(),
            size: 0,
        }
    } else {
        let (data, size) = super::retired::group_name_ptr_len(id - 1);
        crate::decoration::ApiString { data, size }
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
