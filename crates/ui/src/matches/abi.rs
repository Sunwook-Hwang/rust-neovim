//! Match Native ABI exports preserve public signatures and use direct Rust controllers.
use super::*;
use crate::value::Value;
use crate::value::abi_types::Exarg;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::ex_match as reovim_match_ex_match;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_clearmatches as reovim_match_f_clearmatches;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_getmatches as reovim_match_f_getmatches;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matchadd as reovim_match_f_matchadd;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matchaddpos as reovim_match_f_matchaddpos;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matcharg as reovim_match_f_matcharg;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matchdelete as reovim_match_f_matchdelete;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_setmatches as reovim_match_f_setmatches;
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
pub use super::get_prevcol_hl_flag as reovim_match_get_prevcol_hl_flag;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::get_search_match_hl as reovim_match_get_search_match_hl;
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
pub use super::check_cur_search_hl as reovim_match_check_cur_search_hl;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::prepare_search_hl as reovim_match_prepare_search_hl;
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
pub use super::clear_matches as reovim_match_clear_matches;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::get_match as reovim_match_get_match;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::init_search_hl as reovim_match_init_search_hl;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::match_add as reovim_match_match_add;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::match_delete as reovim_match_match_delete;
