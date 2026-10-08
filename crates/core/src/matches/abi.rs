//! Match Native ABI exports preserve public signatures and use direct Rust controllers.
use super::*;
use crate::command::ranges::Exarg;
use crate::value::Value;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_ex_match(eap: *mut Exarg, host: *const Host) {
    unsafe { builtins::ex_match(eap, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_f_matchdelete(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_matchdelete(argvars, rettv, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_f_matcharg(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_matcharg(argvars, rettv, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_f_matchaddpos(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_matchaddpos(argvars, rettv, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_f_matchadd(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_matchadd(argvars, rettv, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_f_setmatches(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_setmatches(argvars, rettv, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_f_getmatches(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_getmatches(argvars, rettv, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_f_clearmatches(
    argvars: *mut Value,
    rettv: *mut Value,
    host: *const Host,
) {
    unsafe { builtins::f_clearmatches(argvars, rettv, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_matchadd_dict_arg(
    tv: *mut Value,
    conceal_char: *mut *const u8,
    win: *mut *mut c_void,
    host: *const Host,
) -> i32 {
    unsafe { builtins::matchadd_dict_arg(tv, conceal_char, win, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_get_search_match_hl(
    wp: *mut c_void,
    search_hl: *mut Search,
    col: i32,
    char_attr: *mut i32,
    host: *const Host,
) {
    unsafe { get_search_match_hl(wp, search_hl, col, char_attr, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_get_prevcol_hl_flag(
    wp: *mut c_void,
    search_hl: *mut Search,
    curcol: i32,
    host: *const Host,
) -> bool {
    unsafe { get_prevcol_hl_flag(wp, search_hl, curcol, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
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
    host: *const Host,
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
            &*host,
        )
    }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_prepare_search_hl_line(
    wp: *mut c_void,
    lnum: i32,
    mincol: i32,
    line: *mut *mut u8,
    search_hl: *mut Search,
    search_attr: *mut i32,
    search_attr_from_match: *mut bool,
    host: *const Host,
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
            &*host,
        )
    }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_check_cur_search_hl(
    wp: *mut c_void,
    shl: *mut Search,
    host: *const Host,
) {
    unsafe { check_cur_search_hl(wp, shl, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_prepare_search_hl(
    wp: *mut c_void,
    search_hl: *mut Search,
    lnum: i32,
    host: *const Host,
) {
    unsafe { prepare_search_hl(wp, search_hl, lnum, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_next_search_hl(
    win: *mut c_void,
    search_hl: *mut Search,
    shl: *mut Search,
    lnum: i32,
    mincol: i32,
    cur: *mut Item,
    host: *const Host,
) {
    unsafe { next_search_hl(win, search_hl, shl, lnum, mincol, cur, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_next_search_hl_pos(
    shl: *mut Search,
    lnum: i32,
    r#match: *mut Item,
    mincol: i32,
    _host: *const Host,
) -> i32 {
    unsafe { next_search_hl_pos(shl, lnum, r#match, mincol) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_init_search_hl(
    wp: *mut c_void,
    search_hl: *mut Search,
    host: *const Host,
) {
    unsafe { init_search_hl(wp, search_hl, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_get_match(
    wp: *mut c_void,
    id: i32,
    host: *const Host,
) -> *mut Item {
    unsafe { get_match(wp, id, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_clear_matches(wp: *mut c_void, host: *const Host) {
    unsafe { clear_matches(wp, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_match_delete(
    wp: *mut c_void,
    id: i32,
    perr: bool,
    host: *const Host,
) -> i32 {
    unsafe { match_delete(wp, id, perr, &*host) }
}
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_match_match_add(
    wp: *mut c_void,
    grp: *const u8,
    pat: *const u8,
    prio: i32,
    id: i32,
    pos_list: *mut List,
    conceal_char: *const u8,
    host: *const Host,
) -> i32 {
    unsafe { match_add(wp, grp, pat, prio, id, pos_list, conceal_char, &*host) }
}
