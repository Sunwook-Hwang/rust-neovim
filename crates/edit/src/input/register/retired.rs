//! Retired `register.c` (REOVIM_RUST_CORE): its 40 C entry points, the three host tables
//! (`reovim_register_host`, `reovim_register_controller_host`, `reovim_register_put_host`),
//! the file-scope register state they pointed at (`y_regs`, `y_previous`, `expr_line`,
//! `execreg_lastc`, ...), the C string literals and the `static` plural callback now live
//! here. Every scalar host field is the value of the original C initializer and every pointer
//! names the same object or function (checked by `tests/input_retired_register_verify.py`).
#![allow(non_upper_case_globals)]
use super::{YankRegister, controller, put};
use crate::{decoration::ApiString, input::buffer::OperatorArguments};
use core::{
    cell::UnsafeCell,
    ffi::{c_char, c_void},
    ptr,
};

// Rust definitions of the C symbols this module calls (formerly `extern` declarations).
pub(super) use crate::paths::file_search::file_name_at_cursor;
pub(super) use crate::search::patterns::retired::entry_last_search_pat as last_search_pat;

/// `NUM_REGISTERS`
const NUM_REGISTERS: usize = 39;
/// `offsetof(win_T, w_alt_fnum)`
/// `offsetof(win_T, w_curswant)`
pub(crate) const WIN_CURSWANT: usize = 148;
/// `offsetof(buf_T, b_fnum)`
/// `offsetof(buf_T, b_fname)`
/// `offsetof(buf_T, b_op_start)`
pub(crate) const BUF_OP_START: usize = 7704;
/// `offsetof(buf_T, b_op_end)`
pub(crate) const BUF_OP_END: usize = 7728;
/// `offsetof(buf_T, terminal)`
pub(crate) const BUF_TERMINAL: usize = 12480;
/// `offsetof(buf_T, b_visual.vi_start)`
pub(crate) const BUF_VISUAL_START: usize = 1424;
/// `offsetof(buf_T, b_visual.vi_end)`
pub(crate) const BUF_VISUAL_END: usize = 1436;
/// `offsetof(oparg_T, regname)`
/// `EVENT_RECORDINGENTER`, `EVENT_RECORDINGLEAVE`, `EVENT_TEXTYANKPOST`
pub(super) const RECORDING_EVENTS: [i32; 3] = [92, 93, 128];
/// `HLF_8`
pub(crate) const HLF_8: i32 = 1;

#[cfg(target_os = "macos")]
macro_rules! prid64 {
    () => {
        "lld"
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! prid64 {
    () => {
        "ld"
    };
}
/// The four `"%" PRId64` yank messages of `op_yank_reg` (`register.c`).
pub(crate) const YANK_FORMATS: [*const u8; 4] = [
    concat!("block of %", prid64!(), " line yanked%s\0").as_ptr(),
    concat!("block of %", prid64!(), " lines yanked%s\0").as_ptr(),
    concat!("%", prid64!(), " line yanked%s\0").as_ptr(),
    concat!("%", prid64!(), " lines yanked%s\0").as_ptr(),
];

pub(super) const EMPTY: YankRegister = YankRegister {
    lines: ptr::null_mut(),
    count: 0,
    motion: 0,
    width: 0,
    timestamp: 0,
    additional: ptr::null_mut(),
};

// Thread-local register storage replacing `y_regs` and `reovim_empty_register` `SyncCell`s
// (0 `SyncCell`s in `register/retired.rs`).
thread_local! {
    static Y_REGS: UnsafeCell<[YankRegister; NUM_REGISTERS]> =
        const { UnsafeCell::new([EMPTY; NUM_REGISTERS]) };
    static EMPTY_REGISTER: UnsafeCell<YankRegister> = const { UnsafeCell::new(EMPTY) };
}

#[inline]
pub(super) fn registers_ptr() -> *mut YankRegister {
    Y_REGS.with(|cell| cell.get().cast())
}

#[inline]
pub(super) fn empty_register_ptr() -> *mut YankRegister {
    EMPTY_REGISTER.with(UnsafeCell::get)
}

/// `NGETTEXT(one, many, count)` without libintl (`HAVE_WORKING_LIBINTL` is unset).
pub(super) fn reovim_register_plural(one: *const u8, many: *const u8, count: usize) -> *const u8 {
    if count == 1 { one } else { many }
}

// SAFETY: the tables are immutable after initialization; the pointers they hold refer to
// process-lifetime C/Rust objects that Neovim only touches from the main thread.

// C entry points of the retired file.
macro_rules! entry {
    (safe $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit [] $c,$name,($($arg:$ty),*)->$ret,$body);
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit [unsafe] $c,$name,($($arg:$ty),*)->$ret,{
            // SAFETY: Caller upholds the C entry-point contract of the retired `register.c`.
            unsafe{$body}
        });
    };
    (@emit [$($uns:tt)*] $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `register.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub $($uns)* extern "C-unwind" fn $name($($arg:$ty),*)->$ret{$body}
    };
}
type Register = *mut YankRegister;
entry!(safe "get_unname_register",entry_get_unname_register,()->i32,super::reovim_get_unname_register());
entry!(safe "get_y_register",entry_get_y_register,(reg:i32)->Register,super::reovim_get_y_register(reg));
entry!(safe "get_y_previous",entry_get_y_previous,()->Register,super::reovim_get_y_previous());
entry!(safe "get_expr_register",entry_get_expr_register,()->i32,super::reovim_get_expr_register());
entry!("set_expr_line",entry_set_expr_line,(new_line:*mut u8)->(),super::reovim_set_expr_line(new_line));
entry!(safe "get_expr_line",entry_get_expr_line,()->*mut u8,super::reovim_get_expr_line());
entry!(safe "get_expr_line_src",entry_get_expr_line_src,()->*mut u8,super::reovim_get_expr_line_src());
entry!(safe "valid_yank_reg",entry_valid_yank_reg,(regname:i32,writing:bool)->bool,
    super::reovim_valid_yank_reg(regname,writing));
entry!(safe "get_default_register_name",entry_get_default_register_name,()->i32,
    super::reovim_get_default_register_name());
entry!("op_reg_iter",entry_op_reg_iter,
    (iter:*const c_void,regs:*const YankRegister,name:*mut u8,reg:Register,is_unnamed:*mut bool)->*const c_void,
    super::reovim_op_reg_iter(iter,regs,name,reg,is_unnamed));
entry!("op_global_reg_iter",entry_op_global_reg_iter,
    (iter:*const c_void,name:*mut u8,reg:Register,is_unnamed:*mut bool)->*const c_void,
    super::reovim_op_global_reg_iter(iter,name,reg,is_unnamed));
entry!(safe "op_reg_amount",entry_op_reg_amount,()->usize,super::reovim_op_reg_amount());
entry!("op_reg_set",entry_op_reg_set,(name:c_char,reg:YankRegister,is_unnamed:bool)->bool,
    super::reovim_op_reg_set(name as i8,reg,is_unnamed));
entry!(safe "op_reg_get",entry_op_reg_get,(name:c_char)->*const YankRegister,super::reovim_op_reg_get(name as i8));
entry!(safe "op_reg_set_previous",entry_op_reg_set_previous,(name:c_char)->bool,
    super::reovim_op_reg_set_previous(name as i8));
entry!("update_yankreg_width",entry_update_yankreg_width,(reg:Register)->(),
    super::reovim_update_yankreg_width(reg));
entry!(safe "get_yank_register",entry_get_yank_register,(regname:i32,mode:i32)->Register,
    super::reovim_get_yank_register(regname,mode));
entry!("yank_register_mline",entry_yank_register_mline,(regname:i32,reg:*mut Register)->bool,
    super::reovim_yank_register_mline(regname,reg));
entry!(safe "copy_register",entry_copy_register,(name:i32)->Register,super::reovim_copy_register(name));
entry!(safe "do_record",entry_do_record,(c:i32)->i32,super::reovim_do_record(c));
entry!(safe "do_execreg",entry_do_execreg,(regname:i32,colon:i32,addcr:i32,silent:i32)->i32,
    super::reovim_do_execreg(regname,colon,addcr,silent));
entry!("insert_reg",entry_insert_reg,(regname:i32,reg:Register,literally_arg:bool)->i32,
    super::reovim_insert_reg(regname,reg,literally_arg));
entry!("get_spec_reg",entry_get_spec_reg,(regname:i32,argp:*mut *mut u8,allocated:*mut bool,errmsg:bool)->bool,
    super::reovim_get_spec_reg(regname,argp,allocated,errmsg));
entry!(safe "cmdline_paste_reg",entry_cmdline_paste_reg,(regname:i32,literally_arg:bool,remcr:bool)->bool,
    super::reovim_cmdline_paste_reg(regname,literally_arg,remcr));
entry!(safe "shift_delete_registers",entry_shift_delete_registers,(y_append:bool)->(),
    super::reovim_shift_delete_registers(y_append));
entry!(safe "clear_registers",entry_clear_registers,()->(),super::reovim_clear_registers());
entry!("free_register",entry_free_register,(reg:Register)->(),super::reovim_free_register(reg));
entry!("op_yank_reg",entry_op_yank_reg,(oap:*mut OperatorArguments,message:bool,reg:Register,append:bool)->(),
    controller::reovim_op_yank_reg(oap,message,reg,append));
entry!("format_reg_type",entry_format_reg_type,(reg_type:i32,reg_width:i32,buf:*mut u8,buf_len:usize)->(),
    controller::reovim_format_reg_type(reg_type,reg_width,buf,buf_len));
entry!("do_autocmd_textyankpost",entry_do_autocmd_textyankpost,(oap:*mut OperatorArguments,reg:Register)->(),
    controller::reovim_do_autocmd_textyankpost(oap,reg));
entry!("op_yank",entry_op_yank,(oap:*mut c_void,message:bool)->bool,super::reovim_op_yank(oap,message));
entry!("do_put",entry_do_put,(regname:i32,reg:Register,dir:i32,count:i32,flags:i32)->(),
    put::reovim_do_put(regname,reg,dir,count,flags));
entry!("ex_display",entry_ex_display,(eap:*mut crate::value::abi_types::Exarg)->(),controller::reovim_ex_display(eap.cast()));
entry!("get_reg_type",entry_get_reg_type,(regname:i32,reg_width:*mut i32)->i32,
    super::reovim_get_reg_type(regname,reg_width));
entry!(safe "get_reg_contents",entry_get_reg_contents,(regname:i32,flags:i32)->*mut c_void,
    super::reovim_get_reg_contents(regname,flags));
entry!("write_reg_contents",entry_write_reg_contents,(name:i32,str:*const u8,len:isize,must_append:i32)->(),
    super::reovim_write_reg_contents(name,str,len,must_append));
entry!("write_reg_contents_lst",entry_write_reg_contents_lst,
    (name:i32,strings:*mut *mut u8,must_append:bool,yank_type:i32,block_len:i32)->(),
    super::reovim_write_reg_contents_lst(name,strings,must_append,yank_type,block_len));
entry!("write_reg_contents_ex",entry_write_reg_contents_ex,
    (name:i32,str:*const u8,len:isize,must_append:bool,yank_type:i32,block_len:i32)->(),
    super::reovim_write_reg_contents_ex(name,str,len,must_append,yank_type,block_len));
entry!("prepare_yankreg_from_object",entry_prepare_yankreg_from_object,
    (reg:Register,regtype:ApiString,lines:usize)->bool,
    super::reovim_prepare_yankreg_from_object(reg,regtype,lines));
entry!("finish_yankreg_from_object",entry_finish_yankreg_from_object,(reg:Register,clipboard_adjust:bool)->(),
    super::reovim_finish_yankreg_from_object(reg,clipboard_adjust));

#[cfg(test)]
mod tests {
    use super::{EMPTY, NUM_REGISTERS, empty_register_ptr, registers_ptr, reovim_register_plural};

    #[test]
    fn plural_matches_ngettext_fallback() {
        let (one, many) = (c"one".as_ptr().cast(), c"many".as_ptr().cast());
        assert_eq!(reovim_register_plural(one, many, 1), one);
        assert_eq!(reovim_register_plural(one, many, 0), many);
        assert_eq!(reovim_register_plural(one, many, 2), many);
    }

    #[test]
    fn register_table_slots_are_disjoint_and_stable() {
        assert_eq!(NUM_REGISTERS, 39);
        assert!(EMPTY.lines.is_null() && EMPTY.count == 0);
        let regs = registers_ptr();
        let empty = empty_register_ptr();
        assert!(!regs.is_null());
        assert!(!empty.is_null());
        assert_ne!(regs, empty);
        assert_eq!(regs, registers_ptr());
        assert_eq!(empty, empty_register_ptr());
    }
}
