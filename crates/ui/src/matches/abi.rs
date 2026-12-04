//! Match Native ABI exports preserve public signatures and use direct Rust controllers.
use super::*;
use crate::value::Value;
use crate::value::abi_types::Exarg;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_ex_match(eap: *mut Exarg) {
    unsafe { builtins::ex_match(eap) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_f_matchdelete(argvars: *mut Value, rettv: *mut Value) {
    unsafe { builtins::f_matchdelete(argvars, rettv) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_f_matcharg(argvars: *mut Value, rettv: *mut Value) {
    unsafe { builtins::f_matcharg(argvars, rettv) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_f_matchaddpos(argvars: *mut Value, rettv: *mut Value) {
    unsafe { builtins::f_matchaddpos(argvars, rettv) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_f_matchadd(argvars: *mut Value, rettv: *mut Value) {
    unsafe { builtins::f_matchadd(argvars, rettv) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_f_setmatches(argvars: *mut Value, rettv: *mut Value) {
    unsafe { builtins::f_setmatches(argvars, rettv) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_f_getmatches(argvars: *mut Value, rettv: *mut Value) {
    unsafe { builtins::f_getmatches(argvars, rettv) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_f_clearmatches(argvars: *mut Value, rettv: *mut Value) {
    unsafe { builtins::f_clearmatches(argvars, rettv) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_matchadd_dict_arg(
    tv: *mut Value,
    conceal_char: *mut *const u8,
    win: *mut *mut c_void,
) -> i32 {
    unsafe { builtins::matchadd_dict_arg(tv, conceal_char, win) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_get_search_match_hl(
    wp: *mut c_void,
    search_hl: *mut Search,
    col: i32,
    char_attr: *mut i32,
) {
    unsafe { get_search_match_hl(wp, search_hl, col, char_attr) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_get_prevcol_hl_flag(
    wp: *mut c_void,
    search_hl: *mut Search,
    curcol: i32,
) -> bool {
    unsafe { get_prevcol_hl_flag(wp, search_hl, curcol) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_update_search_hl(
    wp: *mut c_void,
    lnum: i32,
    col: i32,
    line: *mut *mut u8,
    search_hl: *mut Search,
    has_match_conc: *mut i32,
    match_conc: *mut i32,
    lcs_eol_todo: bool,
    on_last_col: *mut bool,
    search_attr_from_match: *mut bool,
) -> i32 {
    unsafe {
        update_search_hl(
            wp,
            lnum,
            col,
            line,
            search_hl,
            has_match_conc,
            match_conc,
            lcs_eol_todo,
            on_last_col,
            search_attr_from_match,
        )
    }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_prepare_search_hl_line(
    wp: *mut c_void,
    lnum: i32,
    mincol: i32,
    line: *mut *mut u8,
    search_hl: *mut Search,
    search_attr: *mut i32,
    search_attr_from_match: *mut bool,
) -> bool {
    unsafe {
        prepare_search_hl_line(
            wp,
            lnum,
            mincol,
            line,
            search_hl,
            search_attr,
            search_attr_from_match,
        )
    }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_check_cur_search_hl(wp: *mut c_void, shl: *mut Search) {
    unsafe { check_cur_search_hl(wp, shl) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_prepare_search_hl(
    wp: *mut c_void,
    search_hl: *mut Search,
    lnum: i32,
) {
    unsafe { prepare_search_hl(wp, search_hl, lnum) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_next_search_hl(
    win: *mut c_void,
    search_hl: *mut Search,
    shl: *mut Search,
    lnum: i32,
    mincol: i32,
    cur: *mut Item,
) {
    unsafe { next_search_hl(win, search_hl, shl, lnum, mincol, cur) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_next_search_hl_pos(
    shl: *mut Search,
    lnum: i32,
    r#match: *mut Item,
    mincol: i32,
) -> i32 {
    unsafe { next_search_hl_pos(shl, lnum, r#match, mincol) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_init_search_hl(wp: *mut c_void, search_hl: *mut Search) {
    unsafe { init_search_hl(wp, search_hl) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_get_match(wp: *mut c_void, id: i32) -> *mut Item {
    unsafe { get_match(wp, id) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_clear_matches(wp: *mut c_void) {
    unsafe { clear_matches(wp) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_match_delete(wp: *mut c_void, id: i32, perr: bool) -> i32 {
    unsafe { match_delete(wp, id, perr) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub unsafe extern "C" fn reovim_match_match_add(
    wp: *mut c_void,
    grp: *const u8,
    pat: *const u8,
    prio: i32,
    id: i32,
    pos_list: *mut List,
    conceal_char: *const u8,
) -> i32 {
    unsafe { match_add(wp, grp, pat, prio, id, pos_list, conceal_char) }
}
