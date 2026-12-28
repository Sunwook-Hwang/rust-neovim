//! Complete highlight-group entry points reuse the existing Rust group controllers.
use super::*;
/// Frees the thread-local highlight group table and lookup map.
pub extern "C" fn reovim_group_free_highlight() {
    super::retired::clear_groups();
    super::retired::clear_highlight_unames();
}
pub fn reovim_group_get_highlight_name(
    _expand: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    highlight_name_ext(index, true).map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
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
    super::retired::os_delay(
        if count == 99 {
            40
        } else {
            (count as u64).wrapping_mul(50)
        },
        false,
    );
}
pub extern "C" fn reovim_group_highlight_num_groups() -> i32 {
    super::group_count()
}
/// # Safety
/// Current window and namespace/group services obey their Native lifetimes.
pub use super::current_final_id as reovim_group_syn_get_final_id;
pub extern "C" fn reovim_group_syn_id2attr(id: i32) -> i32 {
    let mut optional = false;
    syn_ns_id2attr_ref(-1, id, &mut optional)
}
pub extern "C" fn reovim_group_syn_id2name(id: i32) -> *mut u8 {
    super::group_name(id).as_ptr().cast_mut().cast()
}
/// Returns the borrowed highlight group name and its byte length for `id`.
pub(crate) fn syn_id2name_api_string(id: i32) -> crate::decoration::ApiString {
    let name = super::group_name(id);
    crate::decoration::ApiString {
        data: name.as_ptr().cast_mut().cast(),
        size: name.count_bytes(),
    }
}
/// # Safety
/// Command list and Native command execution services remain live through callbacks.
pub use super::apply_init_cmdline as reovim_group_syn_init_cmdline_highlight;
/// The attributes of the highlight group `name`, 0 when there is none.
pub fn syn_name_attr(name: &[u8]) -> i32 {
    let id = if name.first() == Some(&b'@') {
        check_group(name)
    } else {
        lookup_slice(name)
    };
    if id == 0 {
        return 0;
    }
    syn_ns_id2attr_ref(-1, id, &mut false)
}
/// # Safety
/// Name is Native NUL-terminated text and namespace callbacks obey Native lifetimes.
pub unsafe extern "C" fn reovim_group_syn_name2attr(name: *const u8) -> i32 {
    // SAFETY: Caller supplies valid NUL-terminated `name` text.
    syn_name_attr(unsafe { core::ffi::CStr::from_ptr(name.cast()) }.to_bytes())
}
/// The highlight group `name`; the lookup of a name with an `@` can add its parent groups.
pub fn reovim_group_syn_name2id(name: &core::ffi::CStr) -> i32 {
    let bytes = name.to_bytes();
    if bytes.first() == Some(&b'@') {
        check_group(bytes)
    } else {
        lookup_slice(bytes)
    }
}

pub use self::{reovim_group_syn_id2attr as syn_id2attr, reovim_group_syn_name2id as syn_name2id};
