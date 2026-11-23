//! Retired `match.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its fifteen
//! exported entry points, `reovim_match_host`, the file-scope conceal scratch buffer, the
//! error-text table and the one static C callback the host named (`folding`) live here.
//! Every scalar host field is the value of the original C initializer on the build target
//! (checked by `tests/misc_retired_match_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    Host, Search, builtins, clear_matches, get_prevcol_hl_flag, get_search_match_hl,
    init_search_hl, prepare_search_hl, prepare_search_hl_line, update_search_hl,
};
use crate::{command::ranges::Exarg, value::Value};
use core::ffi::{c_char, c_void};

// C globals and host tables the original initializer named; other modules spell some of
// them with other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_allocation_host: u8;
    static reovim_regex_host: u8;
    static reovim_highlight_group_boundary_host: u8;
    static reovim_highlight_core_host: u8;
    static reovim_memline_host: u8;
    static reovim_screen_host: u8;
    static reovim_ex_setting_host: u8;
    static reovim_value_host: u8;
    static reovim_window_host: u8;
    static reovim_cursor_builtin_host: u8;
    static reovim_ex_service_host: u8;
    static mut curwin: *mut c_void;
    static called_emsg: i32;
    static mut got_int: bool;
    static p_rdt: i64;
    static search_first_line: i32;
    static search_last_line: i32;
    static mut search_hl_has_cursor_lnum: i32;
    static p_cpo: *const u8;
    static e_invarg2: c_char;
    static e_dictreq: c_char;
    static e_invalwindow: c_char;
    static e_listreq: c_char;
    static e_listarg: c_char;
    static e_invcmd: c_char;
    static e_trailing_arg: c_char;
    fn uv_hrtime() -> u64;
    fn hasFolding(window: *mut c_void, line: i32, first: *mut i32, last: *mut i32) -> bool;
}

/// `HLF_L` and `HLF_LC` (highlight_defs.h).
const HLF_L: i32 = 8;
const HLF_LC: i32 = 9;
/// `UPD_SOME_VALID` and `UPD_VALID` (drawscreen.h).
const UPD_SOME_VALID: i32 = 35;
const UPD_VALID: i32 = 10;
/// `NUMBUFLEN` (vim_defs.h).
const NUMBUFLEN: usize = 65;
// `win_T` field offsets of the original initializer, in `offsets[]` order.
const W_MATCH_HEAD: usize = 9000;
const W_NEXT_MATCH_ID: usize = 9008;
const W_BUFFER: usize = 8;
const W_CURSOR: usize = 136;
const W_TOPLINE: usize = 364;
const W_NS_HL_ATTR: usize = 40;
const W_P_LIST: usize = 948;
const W_P_WRAP: usize = 1108;
const W_SKIPCOL: usize = 388;
const W_LEFTCOL: usize = 384;

// File-scope state of the retired C file.
/// `reovim_match_conceal_scratch`: the `NUMBUFLEN` buffer for the conceal character.
static mut conceal_scratch: [u8; NUMBUFLEN] = [0; NUMBUFLEN];

/// A NUL-terminated `$a PRId64 $b` for the target C library.
#[cfg(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
))]
macro_rules! prid64 {
    ($a:literal,$b:literal) => {
        concat!($a, "%ld", $b, "\0")
    };
}
#[cfg(not(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
)))]
macro_rules! prid64 {
    ($a:literal,$b:literal) => {
        concat!($a, "%lld", $b, "\0")
    };
}
/// The error-text table: untranslated `N_()` literals and C error globals, in C order.
#[repr(transparent)]
pub struct Texts([*const u8; 16]);
// SAFETY: immutable pointers to static strings.
unsafe impl Sync for Texts {}
#[unsafe(no_mangle)]
pub static reovim_match_error_texts: Texts = Texts([
    prid64!(
        "E799: Invalid ID: ",
        " (must be greater than or equal to 1)"
    )
    .as_ptr(),
    prid64!("E801: ID already taken: ", "").as_ptr(),
    &raw const e_invarg2 as *const u8,
    c"E5030: Empty list at position %d".as_ptr().cast(),
    c"E5031: List or number required at position %d"
        .as_ptr()
        .cast(),
    prid64!(
        "E802: Invalid ID: ",
        " (must be greater than or equal to 1)"
    )
    .as_ptr(),
    prid64!("E803: ID not found: ", "").as_ptr(),
    &raw const e_dictreq as *const u8,
    &raw const e_invalwindow as *const u8,
    &raw const e_listreq as *const u8,
    c"E474: List item %d is either not a dictionary or an empty one"
        .as_ptr()
        .cast(),
    c"E474: List item %d is missing one of the required keys"
        .as_ptr()
        .cast(),
    &raw const e_listarg as *const u8,
    c"E798: ID is reserved for \":match\": %d".as_ptr().cast(),
    c"E798: ID is reserved for \"match\": %d".as_ptr().cast(),
    &raw const e_invcmd as *const u8,
]);

/// The static C callback `reovim_match_folding`, ported.
unsafe extern "C" fn reovim_match_folding(win: *mut c_void, line: i32) -> bool {
    unsafe { hasFolding(win, line, core::ptr::null_mut(), core::ptr::null_mut()) }
}
/// The ported static callback, for `tests/misc_retired_match_verify.py`.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: immutable code address.
unsafe impl Sync for Callback {}
#[unsafe(no_mangle)]
pub static reovim_match_native_callbacks: [Callback; 1] =
    [Callback(reovim_match_folding as *const ())];

// SAFETY: the table is immutable; its pointers name process-lifetime C globals and code.
unsafe impl Sync for Host {}
#[unsafe(no_mangle)]
pub static reovim_match_host: Host = Host {
    allocation: (&raw const reovim_allocation_host).cast(),
    regex: (&raw const reovim_regex_host).cast(),
    groups: (&raw const reovim_highlight_group_boundary_host).cast(),
    highlight: (&raw const reovim_highlight_core_host).cast(),
    memline: (&raw const reovim_memline_host).cast(),
    screen: (&raw const reovim_screen_host).cast(),
    settings: (&raw const reovim_ex_setting_host).cast(),
    values: (&raw const reovim_value_host).cast(),
    current_window: &raw mut curwin,
    offsets: [
        W_MATCH_HEAD,
        W_NEXT_MATCH_ID,
        W_BUFFER,
        W_CURSOR,
        W_TOPLINE,
        W_NS_HL_ATTR,
        W_P_LIST,
        W_P_WRAP,
        W_SKIPCOL,
        W_LEFTCOL,
    ],
    called_error: &raw const called_emsg,
    interrupted: &raw mut got_int,
    redraw_time: &raw const p_rdt,
    first_line: &raw const search_first_line,
    last_line: &raw const search_last_line,
    cursor_line: &raw mut search_hl_has_cursor_lnum,
    compatibility: &raw const p_cpo,
    search_attr: HLF_L,
    cursor_attr: HLF_LC,
    redraw_some: UPD_SOME_VALID,
    redraw_valid: UPD_VALID,
    clock: uv_hrtime,
    folding: reovim_match_folding,
    error_texts: (&raw const reovim_match_error_texts).cast(),
    windows: (&raw const reovim_window_host).cast(),
    evaluator_cursor: (&raw const reovim_cursor_builtin_host).cast(),
    services: (&raw const reovim_ex_service_host).cast(),
    conceal_scratch: (&raw mut conceal_scratch).cast(),
    trailing_error: &raw const e_trailing_arg as *const u8,
};

// C entry points of the retired file.
const HOST: &Host = &reovim_match_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `match.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("clear_matches",entry_clear_matches,(wp:*mut c_void)->(),clear_matches(wp,HOST));
entry!("init_search_hl",entry_init_search_hl,(wp:*mut c_void,search_hl:*mut Search)->(),
    init_search_hl(wp,search_hl,HOST));
entry!("prepare_search_hl",entry_prepare_search_hl,(wp:*mut c_void,search_hl:*mut Search,lnum:i32)->(),
    prepare_search_hl(wp,search_hl,lnum,HOST));
entry!("prepare_search_hl_line",entry_prepare_search_hl_line,(wp:*mut c_void,lnum:i32,mincol:i32,
    line:*mut *mut u8,search_hl:*mut Search,search_attr:*mut i32,from_match:*mut bool)->bool,
    prepare_search_hl_line(wp,lnum,mincol,line,search_hl,search_attr,from_match,HOST));
entry!("update_search_hl",entry_update_search_hl,(wp:*mut c_void,lnum:i32,col:i32,line:*mut *mut u8,
    search_hl:*mut Search,has_match_conc:*mut i32,match_conc:*mut i32,lcs_eol_todo:bool,
    on_last_col:*mut bool,from_match:*mut bool)->i32,
    update_search_hl(wp,lnum,col,line,search_hl,has_match_conc,match_conc,lcs_eol_todo,on_last_col,
        from_match,HOST));
entry!("get_prevcol_hl_flag",entry_get_prevcol_hl_flag,(wp:*mut c_void,search_hl:*mut Search,
    curcol:i32)->bool,get_prevcol_hl_flag(wp,search_hl,curcol,HOST));
entry!("get_search_match_hl",entry_get_search_match_hl,(wp:*mut c_void,search_hl:*mut Search,col:i32,
    char_attr:*mut i32)->(),get_search_match_hl(wp,search_hl,col,char_attr,HOST));
// `fptr` is the pointer-sized `EvalFuncData` union; the builtins do not read it.
entry!("f_clearmatches",entry_f_clearmatches,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void)->(),
    builtins::f_clearmatches(argvars,rettv,HOST));
entry!("f_getmatches",entry_f_getmatches,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void)->(),
    builtins::f_getmatches(argvars,rettv,HOST));
entry!("f_setmatches",entry_f_setmatches,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void)->(),
    builtins::f_setmatches(argvars,rettv,HOST));
entry!("f_matchadd",entry_f_matchadd,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void)->(),
    builtins::f_matchadd(argvars,rettv,HOST));
entry!("f_matchaddpos",entry_f_matchaddpos,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void)->(),
    builtins::f_matchaddpos(argvars,rettv,HOST));
entry!("f_matcharg",entry_f_matcharg,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void)->(),
    builtins::f_matcharg(argvars,rettv,HOST));
entry!("f_matchdelete",entry_f_matchdelete,(argvars:*mut Value,rettv:*mut Value,_fptr:*mut c_void)->(),
    builtins::f_matchdelete(argvars,rettv,HOST));
entry!("ex_match",entry_ex_match,(eap:*mut Exarg)->(),builtins::ex_match(eap,HOST));
