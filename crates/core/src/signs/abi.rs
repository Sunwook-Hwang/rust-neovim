//! Native sign ABI delegates to direct Rust definition controllers.
use super::*;
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_undefine_multiple(
    l: *mut List,
    retlist: *mut List,
    host: *const Host,
) {
    unsafe { sign_undefine_multiple(l, retlist, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_define_multiple(
    l: *mut List,
    retlist: *mut List,
    host: *const Host,
) {
    unsafe { sign_define_multiple(l, retlist, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_define_from_dict(
    name: *mut u8,
    dict: *mut Dict,
    host: *const Host,
) -> i32 {
    unsafe { sign_define_from_dict(name, dict, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_get_nth_sign_name(idx: i32, host: *const Host) -> *mut u8 {
    unsafe { get_nth_sign_name(idx, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_free_signs(host: *const Host) {
    unsafe { free_signs(&*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_get_info_dict(
    sp: *mut Definition,
    host: *const Host,
) -> *mut Dict {
    unsafe { sign_get_info_dict(sp, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_undefine_by_name(
    name: *const u8,
    host: *const Host,
) -> i32 {
    unsafe { sign_undefine_by_name(name, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_define_by_name(
    name: *mut u8,
    icon: *mut u8,
    text: *mut u8,
    linehl: *mut u8,
    texthl: *mut u8,
    culhl: *mut u8,
    numhl: *mut u8,
    prio: i32,
    host: *const Host,
) -> i32 {
    unsafe { sign_define_by_name(name, icon, text, linehl, texthl, culhl, numhl, prio, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_init_sign_text(
    sp: *mut Definition,
    sign_text: *mut u32,
    text: *mut u8,
    host: *const Host,
) -> i32 {
    unsafe { init_sign_text(sp, sign_text, text, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_describe_sign_text(
    buf: *mut u8,
    sign_text: *mut u32,
    host: *const Host,
) -> usize {
    unsafe { describe_sign_text(buf, sign_text, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_cmd_idx(
    begin_cmd: *mut u8,
    end_cmd: *mut u8,
    _host: *const Host,
) -> i32 {
    unsafe { sign_cmd_idx(begin_cmd, end_cmd) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_buf_has_signs(buf: *mut c_void, host: *const Host) -> bool {
    unsafe { buf_has_signs(buf, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_get_name(
    sh: *mut SignHighlight,
    host: *const Host,
) -> *const u8 {
    unsafe { sign_get_name(sh, &*host) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_group_get_ns(group: *const u8, host: *const Host) -> i64 {
    unsafe { group_get_ns(group, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_unplace(
    buf: *mut c_void,
    id: i32,
    group: *mut u8,
    atlnum: i32,
    host: *const Host,
) -> i32 {
    unsafe { sign_unplace(buf, id, group, atlnum, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_unplace_inner(
    buf: *mut c_void,
    id: i32,
    group: *mut u8,
    atlnum: i32,
    host: *const Host,
) -> i32 {
    unsafe { sign_unplace_inner(buf, id, group, atlnum, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_place(
    id: *mut u32,
    group: *mut u8,
    name: *mut u8,
    buf: *mut c_void,
    lnum: i32,
    prio: i32,
    host: *const Host,
) -> i32 {
    unsafe { sign_place(id, group, name, buf, lnum, prio, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_buf_delete_signs(
    buf: *mut c_void,
    group: *mut u8,
    id: i32,
    atlnum: i32,
    host: *const Host,
) -> i32 {
    unsafe { buf_delete_signs(buf, group, id, atlnum, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_row_cmp(
    p1: *const c_void,
    p2: *const c_void,
    host: *const Host,
) -> i32 {
    unsafe { sign_row_cmp(p1, p2, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_buf_findsign(
    buf: *mut c_void,
    id: i32,
    group: *mut u8,
    host: *const Host,
) -> i32 {
    unsafe { buf_findsign(buf, id, group, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_buf_mod_sign(
    buf: *mut c_void,
    id: *mut u32,
    group: *mut u8,
    prio: i32,
    sp: *mut Definition,
    host: *const Host,
) -> i32 {
    unsafe { buf_mod_sign(buf, id, group, prio, sp, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_buf_set_sign(
    buf: *mut c_void,
    id: *mut u32,
    group: *mut u8,
    prio: i32,
    lnum: i32,
    sp: *mut Definition,
    host: *const Host,
) {
    unsafe { buf_set_sign(buf, id, group, prio, lnum, sp, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_get_nth_sign_group_name(
    idx: i32,
    host: *const Host,
) -> *mut u8 {
    unsafe { get_nth_sign_group_name(idx, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_get_placed(
    buf: *mut c_void,
    lnum: i32,
    id: i32,
    group: *const u8,
    retlist: *mut List,
    host: *const Host,
) {
    unsafe { sign_get_placed(buf, lnum, id, group, retlist, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_get_placed_in_buf(
    buf: *mut c_void,
    lnum: i32,
    sign_id: i32,
    group: *const u8,
    retlist: *mut List,
    host: *const Host,
) {
    unsafe { sign_get_placed_in_buf(buf, lnum, sign_id, group, retlist, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_get_buffer_signs(
    buf: *mut c_void,
    host: *const Host,
) -> *mut List {
    unsafe { get_buffer_signs(buf, &*host) }
}

/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_get_placed_info_dict(
    mark: crate::marktree::Key,
    host: *const Host,
) -> *mut Dict {
    unsafe { sign_get_placed_info_dict(mark, &*host) }
}

use crate::{command::ranges::Exarg, value::Value};

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_unplacelist(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_unplacelist(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_unplace(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_unplace(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_unplace_from_dict(
    group_tv: *mut Value,
    dict: *mut Dict,
    host: *const Host,
) -> i32 {
    unsafe { builtins::sign_unplace_from_dict(group_tv, dict, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_undefine(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_undefine(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_placelist(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_placelist(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_place(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_place(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_place_from_dict(
    id_tv: *mut Value,
    group_tv: *mut Value,
    name_tv: *mut Value,
    buf_tv: *mut Value,
    dict: *mut Dict,
    host: *const Host,
) -> i32 {
    unsafe { builtins::sign_place_from_dict(id_tv, group_tv, name_tv, buf_tv, dict, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_jump(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_jump(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_getplaced(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_getplaced(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_getdefined(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_getdefined(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_f_sign_define(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_sign_define(argvars, rettv, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_set_context_in_sign_cmd(
    xp: *mut c_void,
    arg: *mut u8,
    host: *const Host,
) {
    unsafe { commands::set_context_in_sign_cmd(xp, arg, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_get_sign_name(
    xp: *mut c_void,
    idx: i32,
    host: *const Host,
) -> *mut u8 {
    unsafe { commands::get_sign_name(xp, idx, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_ex_sign(eap: *mut Exarg, host: *const Host) {
    unsafe { commands::ex_sign(eap, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_parse_sign_cmd_args(
    cmd: i32,
    arg: *mut u8,
    name: *mut *mut u8,
    id: *mut i32,
    group: *mut *mut u8,
    prio: *mut i32,
    buf: *mut *mut c_void,
    lnum: *mut i32,
    host: *const Host,
) -> i32 {
    unsafe { commands::parse_sign_cmd_args(cmd, arg, name, id, group, prio, buf, lnum, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_jump_cmd(
    buf: *mut c_void,
    lnum: i32,
    name: *const u8,
    id: i32,
    group: *mut u8,
    host: *const Host,
) {
    unsafe { commands::sign_jump_cmd(buf, lnum, name, id, group, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_unplace_cmd(
    buf: *mut c_void,
    lnum: i32,
    name: *const u8,
    id: i32,
    group: *mut u8,
    host: *const Host,
) {
    unsafe { commands::sign_unplace_cmd(buf, lnum, name, id, group, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_place_cmd(
    buf: *mut c_void,
    lnum: i32,
    name: *mut u8,
    id: i32,
    group: *mut u8,
    prio: i32,
    host: *const Host,
) {
    unsafe { commands::sign_place_cmd(buf, lnum, name, id, group, prio, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_define_cmd(
    name: *mut u8,
    cmdline: *mut u8,
    host: *const Host,
) {
    unsafe { commands::sign_define_cmd(name, cmdline, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_jump(
    id: i32,
    group: *mut u8,
    buf: *mut c_void,
    host: *const Host,
) -> i32 {
    unsafe { sign_jump(id, group, buf, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_list_by_name(name: *mut u8, host: *const Host) {
    unsafe { commands::sign_list_by_name(name, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_list_defined(sp: *mut Definition, host: *const Host) {
    unsafe { commands::sign_list_defined(sp, &*host) }
}

/// # Safety
/// Arguments and host retain Native sign command/value ownership and reentrancy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sign_sign_list_placed(
    rbuf: *mut c_void,
    group: *mut u8,
    host: *const Host,
) {
    unsafe { commands::sign_list_placed(rbuf, group, &*host) }
}
