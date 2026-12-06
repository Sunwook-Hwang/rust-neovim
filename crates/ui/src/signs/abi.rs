//! Native sign ABI delegates to direct Rust definition controllers.
pub use super::free_signs as reovim_sign_free_signs;
pub use super::get_nth_sign_name as reovim_sign_get_nth_sign_name;
pub use super::sign_define_from_dict as reovim_sign_sign_define_from_dict;
pub use super::sign_define_multiple as reovim_sign_sign_define_multiple;
pub use super::sign_get_info_dict as reovim_sign_sign_get_info_dict;
pub use super::sign_undefine_by_name as reovim_sign_sign_undefine_by_name;
pub use super::sign_undefine_multiple as reovim_sign_sign_undefine_multiple;
use super::*;
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn reovim_sign_sign_define_by_name(
    name: *mut u8,
    icon: *mut u8,
    text: *mut u8,
    linehl: *mut u8,
    texthl: *mut u8,
    culhl: *mut u8,
    numhl: *mut u8,
    prio: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { sign_define_by_name(name, icon, text, linehl, texthl, culhl, numhl, prio) }
}
pub use super::buf_has_signs as reovim_sign_buf_has_signs;
pub use super::describe_sign_text as reovim_sign_describe_sign_text;
pub use super::group_get_ns as reovim_sign_group_get_ns;
pub use super::init_sign_text as reovim_sign_init_sign_text;
pub use super::sign_cmd_idx as reovim_sign_sign_cmd_idx;
pub use super::sign_get_name as reovim_sign_sign_get_name;

pub use super::sign_unplace as reovim_sign_sign_unplace;

pub use super::sign_unplace_inner as reovim_sign_sign_unplace_inner;

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn reovim_sign_sign_place(
    id: *mut u32,
    group: *mut u8,
    name: *mut u8,
    buf: *mut c_void,
    lnum: i32,
    prio: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { sign_place(id, group, name, buf, lnum, prio) }
}

pub use super::buf_delete_signs as reovim_sign_buf_delete_signs;

pub use super::sign_row_cmp as reovim_sign_sign_row_cmp;

pub use super::buf_findsign as reovim_sign_buf_findsign;

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn reovim_sign_buf_mod_sign(
    buf: *mut c_void,
    id: *mut u32,
    group: *mut u8,
    prio: i32,
    sp: *mut Definition,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { buf_mod_sign(buf, id, group, prio, sp) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn reovim_sign_buf_set_sign(
    buf: *mut c_void,
    id: *mut u32,
    group: *mut u8,
    prio: i32,
    lnum: i32,
    sp: *mut Definition,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { buf_set_sign(buf, id, group, prio, lnum, sp) }
}

pub use super::get_nth_sign_group_name as reovim_sign_get_nth_sign_group_name;

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn reovim_sign_sign_get_placed(
    buf: *mut c_void,
    lnum: i32,
    id: i32,
    group: *const u8,
    retlist: *mut List,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { sign_get_placed(buf, lnum, id, group, retlist) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn reovim_sign_sign_get_placed_in_buf(
    buf: *mut c_void,
    lnum: i32,
    sign_id: i32,
    group: *const u8,
    retlist: *mut List,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { sign_get_placed_in_buf(buf, lnum, sign_id, group, retlist) }
}

pub use super::get_buffer_signs as reovim_sign_get_buffer_signs;

pub use super::sign_get_placed_info_dict as reovim_sign_sign_get_placed_info_dict;

use crate::{value::Value, value::abi_types::Exarg};

pub use super::builtins::f_sign_unplacelist as reovim_sign_f_sign_unplacelist;

pub use super::builtins::f_sign_unplace as reovim_sign_f_sign_unplace;

pub use super::builtins::sign_unplace_from_dict as reovim_sign_sign_unplace_from_dict;

pub use super::builtins::f_sign_undefine as reovim_sign_f_sign_undefine;

pub use super::builtins::f_sign_placelist as reovim_sign_f_sign_placelist;

pub use super::builtins::f_sign_place as reovim_sign_f_sign_place;

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
pub unsafe extern "C" fn reovim_sign_sign_place_from_dict(
    id_tv: *mut Value,
    group_tv: *mut Value,
    name_tv: *mut Value,
    buf_tv: *mut Value,
    dict: *mut Dict,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { builtins::sign_place_from_dict(id_tv, group_tv, name_tv, buf_tv, dict) }
}

pub use super::builtins::f_sign_jump as reovim_sign_f_sign_jump;

pub use super::builtins::f_sign_getplaced as reovim_sign_f_sign_getplaced;

pub use super::builtins::f_sign_getdefined as reovim_sign_f_sign_getdefined;

pub use super::builtins::f_sign_define as reovim_sign_f_sign_define;

pub use super::commands::set_context_in_sign_cmd as reovim_sign_set_context_in_sign_cmd;

pub use super::commands::get_sign_name as reovim_sign_get_sign_name;

pub use super::commands::ex_sign as reovim_sign_ex_sign;

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
pub unsafe extern "C" fn reovim_sign_parse_sign_cmd_args(
    cmd: i32,
    arg: *mut u8,
    name: *mut *mut u8,
    id: *mut i32,
    group: *mut *mut u8,
    prio: *mut i32,
    buf: *mut *mut c_void,
    lnum: *mut i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { commands::parse_sign_cmd_args(cmd, arg, name, id, group, prio, buf, lnum) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
pub unsafe extern "C" fn reovim_sign_sign_jump_cmd(
    buf: *mut c_void,
    lnum: i32,
    name: *const u8,
    id: i32,
    group: *mut u8,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { commands::sign_jump_cmd(buf, lnum, name, id, group) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
pub unsafe extern "C" fn reovim_sign_sign_unplace_cmd(
    buf: *mut c_void,
    lnum: i32,
    name: *const u8,
    id: i32,
    group: *mut u8,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { commands::sign_unplace_cmd(buf, lnum, name, id, group) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
pub unsafe extern "C" fn reovim_sign_sign_place_cmd(
    buf: *mut c_void,
    lnum: i32,
    name: *mut u8,
    id: i32,
    group: *mut u8,
    prio: i32,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { commands::sign_place_cmd(buf, lnum, name, id, group, prio) }
}

pub use super::commands::sign_define_cmd as reovim_sign_sign_define_cmd;

pub use super::sign_jump as reovim_sign_sign_jump;

pub use super::commands::sign_list_by_name as reovim_sign_sign_list_by_name;

pub use super::commands::sign_list_defined as reovim_sign_sign_list_defined;

pub use super::commands::sign_list_placed as reovim_sign_sign_list_placed;
