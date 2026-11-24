//! Retired `cmdhist.c` (REOVIM_RUST_CORE): its C entry points, the file-scope history
//! tables and the `reovim_input_host` table now live here. Every scalar is the value of
//! the original C initializer and every pointer names the same object or function
//! (checked by `tests/core_retired_state_cmdhist_debugger_verify.py`).
#![allow(non_upper_case_globals)]
use crate::input::{
    HistoryEntry, HistoryFunctionData, InputHost, reovim_add_to_history, reovim_clr_history,
    reovim_ex_history, reovim_f_histadd, reovim_f_histdel, reovim_f_histget, reovim_f_histnr,
    reovim_get_history_arg, reovim_hist_char2type, reovim_hist_get_array, reovim_hist_iter,
    reovim_history_index_pointer, reovim_history_length, reovim_history_number_pointer,
    reovim_history_set_table, reovim_history_table, reovim_init_history,
};
use crate::regex::Prog;
use crate::value::Value;
use core::ffi::c_void;
use core::ptr;

// IOSIZE
const IOSIZE: usize = 1024 + 1;
// HIST_COUNT
const HIST_COUNT: usize = 5;

use crate::ffi::libc_ext::snprintf;
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut IObuff: [u8; IOSIZE];
    static reovim_message_core_host: crate::message::Host;
    static reovim_write_host: crate::command::write_commands::WriteHost;
    fn os_time() -> u64;
    fn vim_regfree(prog: *mut Prog);
}

/// `static histentry_T *(history[HIST_COUNT])` of the retired `cmdhist.c`.
static mut history: [*mut HistoryEntry; HIST_COUNT] = [ptr::null_mut(); HIST_COUNT];
/// `static int hisidx[HIST_COUNT]`: last used entry.
static mut hisidx: [i32; HIST_COUNT] = [-1; HIST_COUNT];
/// `static int hisnum[HIST_COUNT]`: identifying number of the newest entry.
static mut hisnum: [i32; HIST_COUNT] = [0; HIST_COUNT];
/// `static int hislen`: actual length of the history tables.
static mut hislen: i32 = 0;
/// `static int last_maptick`: last seen maptick.
static mut last_maptick: i32 = -1;
/// `static char *(history_names[])`: names used by `:history` and the hist...() functions.
static mut history_names: [*mut u8; 6] = [
    c"cmd".as_ptr().cast_mut().cast(),
    c"search".as_ptr().cast_mut().cast(),
    c"expr".as_ptr().cast_mut().cast(),
    c"input".as_ptr().cast_mut().cast(),
    c"debug".as_ptr().cast_mut().cast(),
    ptr::null_mut(),
];

/// `reovim_input_history_row`: `snprintf(IObuff, IOSIZE, "%c%6d  ", marker, number)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_input_native_history_row(marker: i32, number: i32) -> i32 {
    unsafe {
        snprintf(
            (&raw mut IObuff).cast(),
            IOSIZE,
            c"%c%6d  ".as_ptr().cast(),
            marker,
            number,
        )
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for InputHost {}

/// `reovim_input_host` of the retired `cmdhist.c`.
#[unsafe(no_mangle)]
pub static reovim_input_host: InputHost = InputHost {
    history: (&raw mut history).cast(),
    indices: (&raw mut hisidx).cast(),
    numbers: (&raw mut hisnum).cast(),
    length: &raw mut hislen,
    option_length: (&raw const crate::startup::globals_retired::p_hi).cast::<i64>(),
    last_mapping_tick: &raw mut last_maptick,
    mapping_tick: (&raw const crate::startup::globals_retired::maptick).cast::<i32>(),
    // &*(&raw const crate::startup::globals_retired::cmdmod).cast::<u8>().cmod_flags: offsetof(cmdmod_T, cmod_flags) == 0
    command_flags: ((&raw const crate::startup::globals_retired::cmdmod).cast::<u8>()).cast(),
    history_names: (&raw const history_names).cast(),
    // offsetof(expand_T, xp_buf)
    expansion_buffer: 120,
    time: os_time,
    // reovim_input_compare_folded was STRNICMP: strncasecmp (_strnicmp on Windows).
    compare_folded: crate::text::case_compare::strncasecmp,
    free_regex: vim_regfree,
    // offsetof(exarg_T, arg)
    ex_argument: 0,
    interrupted: (&raw const crate::startup::globals_retired::got_int).cast::<bool>(),
    columns: (&raw const crate::startup::globals_retired::Columns).cast::<i32>(),
    io_buffer: (&raw mut IObuff).cast(),
    io_capacity: IOSIZE,
    // N_("'history' option is zero")
    zero_history_message: c"'history' option is zero".as_ptr().cast(),
    trailing_error: (&raw const crate::startup::globals_retired::e_trailing_arg).cast::<u8>(),
    large_value_error: (&raw const crate::startup::globals_retired::e_val_too_large).cast::<u8>(),
    history_row: reovim_input_native_history_row,
    messages: &raw const reovim_message_core_host,
    security: &raw const reovim_write_host,
};

const HOST: *const InputHost = &raw const reovim_input_host;

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `cmdhist.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("get_hislen",entry_get_hislen,()->i32,reovim_history_length(HOST));
entry!("get_histentry",entry_get_histentry,(kind:i32)->*mut HistoryEntry,reovim_history_table(kind,HOST));
entry!("set_histentry",entry_set_histentry,(kind:i32,entry:*mut HistoryEntry)->(),
    reovim_history_set_table(kind,entry,HOST));
entry!("get_hisidx",entry_get_hisidx,(kind:i32)->*mut i32,reovim_history_index_pointer(kind,HOST));
entry!("get_hisnum",entry_get_hisnum,(kind:i32)->*mut i32,reovim_history_number_pointer(kind,HOST));
entry!("hist_char2type",entry_hist_char2type,(c:i32)->i32,reovim_hist_char2type(c,HOST));
entry!("get_history_arg",entry_get_history_arg,(xp:*mut c_void,idx:i32)->*mut u8,
    reovim_get_history_arg(xp,idx,HOST));
entry!("init_history",entry_init_history,()->(),reovim_init_history(HOST));
entry!("add_to_history",entry_add_to_history,
    (kind:i32,text:*const u8,length:usize,in_map:bool,sep:i32)->(),
    reovim_add_to_history(kind,text,length,in_map,sep,HOST));
entry!("clr_history",entry_clr_history,(kind:i32)->i32,reovim_clr_history(kind,HOST));
entry!("f_histadd",entry_f_histadd,(argvars:*mut Value,rettv:*mut Value,fptr:HistoryFunctionData)->(),
    reovim_f_histadd(argvars,rettv,fptr,HOST));
entry!("f_histdel",entry_f_histdel,(argvars:*mut Value,rettv:*mut Value,fptr:HistoryFunctionData)->(),
    reovim_f_histdel(argvars,rettv,fptr,HOST));
entry!("f_histget",entry_f_histget,(argvars:*mut Value,rettv:*mut Value,fptr:HistoryFunctionData)->(),
    reovim_f_histget(argvars,rettv,fptr,HOST));
entry!("f_histnr",entry_f_histnr,(argvars:*mut Value,rettv:*mut Value,fptr:HistoryFunctionData)->(),
    reovim_f_histnr(argvars,rettv,fptr,HOST));
entry!("ex_history",entry_ex_history,(eap:*mut c_void)->(),reovim_ex_history(eap,HOST));
entry!("hist_iter",entry_hist_iter,
    (iter:*const c_void,kind:u8,zero:bool,hist:*mut HistoryEntry)->*const c_void,
    reovim_hist_iter(iter,kind,zero,hist,HOST));
entry!("hist_get_array",entry_hist_get_array,
    (kind:u8,new_hisidx:*mut *mut i32,new_hisnum:*mut *mut i32)->*mut HistoryEntry,
    reovim_hist_get_array(kind,new_hisidx,new_hisnum,HOST));
