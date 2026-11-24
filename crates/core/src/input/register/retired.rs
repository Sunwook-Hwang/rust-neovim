//! Retired `register.c` (REOVIM_RUST_CORE): its 40 C entry points, the three host tables
//! (`reovim_register_host`, `reovim_register_controller_host`, `reovim_register_put_host`),
//! the file-scope register state they pointed at (`y_regs`, `y_previous`, `expr_line`,
//! `execreg_lastc`, ...), the C string literals and the `static` plural callback now live
//! here. Every scalar host field is the value of the original C initializer and every pointer
//! names the same object or function (checked by `tests/input_retired_register_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    RegisterHost, YankRegister,
    controller::{self, ControllerHost},
    put::{self, PutHost},
};
use crate::{decoration::ApiString, input::buffer::OperatorArguments};
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_input_host: crate::input::InputHost;
    static reovim_value_host: crate::value::ValueHost;
    static reovim_array_host: crate::garray::ArrayHost;
    static reovim_input_buffer_host: crate::input::buffer::BufferHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_search_host: crate::search::patterns::SearchHost;
    static reovim_memline_host: crate::storage::memline::Host;
    static reovim_text_host: crate::value::expression::text::TextHost;
    static reovim_evaluator_host: crate::value::expression::evaluator::EvaluatorHost;
    static reovim_storage_change_host: crate::storage::change::ChangeHost;
    static reovim_insert_text_host: crate::input::edit::text::InsertTextHost;
    static reovim_mark_host: crate::value::marks::MarkHost;
    static reovim_extmark_host: crate::extmark::Host;

    static curwin: *mut c_void;
    static curbuf: *mut c_void;
    static mut restart_edit: i32;
    static last_cmdline: *mut u8;
    static mut new_last_cmdline: *mut u8;
    static VIsual_active: bool;
    static mut reg_executing: i32;
    static mut pending_end_reg_executing: bool;
    static mut reg_recording: i32;
    static mut reg_recorded: i32;
    static p_ch: i64;
    static p_sel: *mut u8;
    static p_cpo: *mut u8;
    static p_report: i64;
    /// `cmdmod_T`; `cmod_flags` is its first member.
    static cmdmod: i32;
    static must_redraw: i32;
    static mut textlock: i32;
    static mut msg_ext_skip_flush: bool;
    static redir_reg: i32;
    static e_nobufnr: u8;
    static e_nolastcmd: u8;
    static e_noinstext: u8;
    static e_noprevre: u8;
    static e_resulting_text_too_long: u8;

}
// Rust definitions of the C symbols this module calls (formerly `extern` declarations).
pub(super) use crate::paths::file_search::file_name_at_cursor;
pub(super) use crate::search::patterns::retired::entry_last_search_pat as last_search_pat;

/// `NUM_REGISTERS`
const NUM_REGISTERS: usize = 39;
/// `offsetof(win_T, w_alt_fnum)`
const WIN_ALT_FNUM: usize = 768;
/// `offsetof(win_T, w_curswant)`
const WIN_CURSWANT: usize = 148;
/// `offsetof(buf_T, b_fnum)`
const BUF_FNUM: usize = 0;
/// `offsetof(buf_T, b_fname)`
const BUF_FNAME: usize = 176;
/// `offsetof(buf_T, b_op_start)`
const BUF_OP_START: usize = 7704;
/// `offsetof(buf_T, b_op_end)`
const BUF_OP_END: usize = 7728;
/// `offsetof(buf_T, terminal)`
const BUF_TERMINAL: usize = 12480;
/// `offsetof(buf_T, b_visual.vi_start)`
const BUF_VISUAL_START: usize = 1424;
/// `offsetof(buf_T, b_visual.vi_end)`
const BUF_VISUAL_END: usize = 1436;
/// `offsetof(oparg_T, regname)`
const OPARG_REGNAME: usize = 4;
/// `EVENT_RECORDINGENTER`, `EVENT_RECORDINGLEAVE`, `EVENT_TEXTYANKPOST`
const RECORDING_EVENTS: [i32; 3] = [92, 93, 128];
/// `HLF_8`
const HLF_8: i32 = 1;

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

const EMPTY: YankRegister = YankRegister {
    lines: ptr::null_mut(),
    count: 0,
    motion: 0,
    width: 0,
    timestamp: 0,
    additional: ptr::null_mut(),
};

// File-scope state of the retired file.
/// `static yankreg_T y_regs[NUM_REGISTERS]`
static mut y_regs: [YankRegister; NUM_REGISTERS] = [EMPTY; NUM_REGISTERS];
/// Last written yank register.
static mut y_previous: *mut YankRegister = ptr::null_mut();
/// Last expression line, for repeating.
static mut expr_line: *mut u8 = ptr::null_mut();
static mut execreg_lastc: i32 = 0;
static mut reovim_recording_name: i32 = 0;
static mut reovim_empty_register: YankRegister = EMPTY;
static mut reovim_register_expression_depth: i32 = 0;
static mut reovim_yank_recursive: bool = false;

/// `NGETTEXT(one, many, count)` without libintl (`HAVE_WORKING_LIBINTL` is unset).
pub(super) unsafe extern "C" fn reovim_register_plural(
    one: *const u8,
    many: *const u8,
    count: usize,
) -> *const u8 {
    if count == 1 { one } else { many }
}

// SAFETY: the tables are immutable after initialization; the pointers they hold refer to
// process-lifetime C/Rust objects that Neovim only touches from the main thread.
unsafe impl Sync for RegisterHost {}
unsafe impl Sync for ControllerHost {}
unsafe impl Sync for PutHost {}

#[unsafe(no_mangle)]
pub static reovim_register_host: RegisterHost = RegisterHost {
    input: &raw const reovim_input_host,
    registers: (&raw mut y_regs).cast(),
    previous: &raw mut y_previous,
    empty: &raw mut reovim_empty_register,
    expression: &raw mut expr_line,
    expression_depth: &raw mut reovim_register_expression_depth,
    clipboard: (&raw const crate::input::clipboard::reovim_clipboard_host).cast(),
    current_window: &raw const curwin,
    alternate_number_offset: WIN_ALT_FNUM,
    buffer_number_offset: BUF_FNUM,
    values: &raw const reovim_value_host,
    arrays: &raw const reovim_array_host,
    buffers: &raw const reovim_input_buffer_host,
    restart_edit: &raw mut restart_edit,
    options: &raw const reovim_option_host,
    last_executed: &raw mut execreg_lastc,
    last_command: &raw const last_cmdline,
    new_command: &raw mut new_last_cmdline,
    visual_active: &raw const VIsual_active,
    executing: &raw mut reg_executing,
    pending_execution_end: &raw mut pending_end_reg_executing,
    recording: &raw mut reg_recording,
    recorded: &raw mut reg_recorded,
    recording_name: &raw mut reovim_recording_name,
    command_height: &raw const p_ch,
    recording_events: RECORDING_EVENTS,
    current_buffer: &raw const curbuf,
    filename_offset: BUF_FNAME,
    put_host: &raw const reovim_register_put_host,
    operator_register_offset: OPARG_REGNAME,
    controller: &raw const reovim_register_controller_host,
    search_owner: &raw const reovim_search_host,
    missing_buffer_format: &raw const e_nobufnr,
    multiline_error_text:
        c"E883: Search pattern and expression register may not contain two or more lines"
            .as_ptr()
            .cast(),
    execution_error_texts: [
        c"E748: No previously used register".as_ptr().cast(),
        &raw const e_nolastcmd,
        &raw const e_noinstext,
        &raw const e_noprevre,
    ],
};

#[unsafe(no_mangle)]
pub static reovim_register_controller_host: ControllerHost = ControllerHost {
    registers: &raw const reovim_register_host,
    memline: &raw const reovim_memline_host,
    text: &raw const reovim_text_host,
    evaluator: &raw const reovim_evaluator_host,
    selection: &raw const p_sel,
    compatibility: &raw const p_cpo,
    report: &raw const p_report,
    command_flags: &raw const cmdmod,
    operation_start: BUF_OP_START,
    operation_end: BUF_OP_END,
    cursor_want: WIN_CURSWANT,
    redraw: &raw const must_redraw,
    recursive: &raw mut reovim_yank_recursive,
    text_lock: &raw mut textlock,
    skip_flush: &raw mut msg_ext_skip_flush,
    redirect_register: &raw const redir_reg,
    highlight: HLF_8,
    yank_formats: [
        concat!("block of %", prid64!(), " line yanked%s\0").as_ptr(),
        concat!("block of %", prid64!(), " lines yanked%s\0").as_ptr(),
        concat!("%", prid64!(), " line yanked%s\0").as_ptr(),
        concat!("%", prid64!(), " lines yanked%s\0").as_ptr(),
    ],
};

#[unsafe(no_mangle)]
pub static reovim_register_put_host: PutHost = PutHost {
    controller: &raw const reovim_register_controller_host,
    changes: &raw const reovim_storage_change_host,
    insert: &raw const reovim_insert_text_host,
    terminal: BUF_TERMINAL,
    visual_start: BUF_VISUAL_START,
    visual_end: BUF_VISUAL_END,
    marks: &raw const reovim_mark_host,
    extmark_owner: &raw const reovim_extmark_host,
    too_long_text: &raw const e_resulting_text_too_long,
};

const HOST: *const RegisterHost = &raw const reovim_register_host;
const CONTROLLER: *const ControllerHost = &raw const reovim_register_controller_host;
const PUT: *const PutHost = &raw const reovim_register_put_host;

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `register.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Register = *mut YankRegister;
entry!("get_unname_register",entry_get_unname_register,()->i32,super::reovim_get_unname_register(HOST));
entry!("get_y_register",entry_get_y_register,(reg:i32)->Register,super::reovim_get_y_register(reg,HOST));
entry!("get_y_previous",entry_get_y_previous,()->Register,super::reovim_get_y_previous(HOST));
entry!("get_expr_register",entry_get_expr_register,()->i32,super::reovim_get_expr_register(HOST));
entry!("set_expr_line",entry_set_expr_line,(new_line:*mut u8)->(),super::reovim_set_expr_line(new_line,HOST));
entry!("get_expr_line",entry_get_expr_line,()->*mut u8,super::reovim_get_expr_line(HOST));
entry!("get_expr_line_src",entry_get_expr_line_src,()->*mut u8,super::reovim_get_expr_line_src(HOST));
entry!("valid_yank_reg",entry_valid_yank_reg,(regname:i32,writing:bool)->bool,
    super::reovim_valid_yank_reg(regname,writing,HOST));
entry!("get_default_register_name",entry_get_default_register_name,()->i32,
    super::reovim_get_default_register_name(HOST));
entry!("op_reg_iter",entry_op_reg_iter,
    (iter:*const c_void,regs:*const YankRegister,name:*mut u8,reg:Register,is_unnamed:*mut bool)->*const c_void,
    super::reovim_op_reg_iter(iter,regs,name,reg,is_unnamed,HOST));
entry!("op_global_reg_iter",entry_op_global_reg_iter,
    (iter:*const c_void,name:*mut u8,reg:Register,is_unnamed:*mut bool)->*const c_void,
    super::reovim_op_global_reg_iter(iter,name,reg,is_unnamed,HOST));
entry!("op_reg_amount",entry_op_reg_amount,()->usize,super::reovim_op_reg_amount(HOST));
entry!("op_reg_set",entry_op_reg_set,(name:i8,reg:YankRegister,is_unnamed:bool)->bool,
    super::reovim_op_reg_set(name,reg,is_unnamed,HOST));
entry!("op_reg_get",entry_op_reg_get,(name:i8)->*const YankRegister,super::reovim_op_reg_get(name,HOST));
entry!("op_reg_set_previous",entry_op_reg_set_previous,(name:i8)->bool,
    super::reovim_op_reg_set_previous(name,HOST));
entry!("update_yankreg_width",entry_update_yankreg_width,(reg:Register)->(),
    super::reovim_update_yankreg_width(reg,HOST));
entry!("get_yank_register",entry_get_yank_register,(regname:i32,mode:i32)->Register,
    super::reovim_get_yank_register(regname,mode,HOST));
entry!("yank_register_mline",entry_yank_register_mline,(regname:i32,reg:*mut Register)->bool,
    super::reovim_yank_register_mline(regname,reg,HOST));
entry!("copy_register",entry_copy_register,(name:i32)->Register,super::reovim_copy_register(name,HOST));
entry!("do_record",entry_do_record,(c:i32)->i32,super::reovim_do_record(c,HOST));
entry!("do_execreg",entry_do_execreg,(regname:i32,colon:i32,addcr:i32,silent:i32)->i32,
    super::reovim_do_execreg(regname,colon,addcr,silent,HOST));
entry!("insert_reg",entry_insert_reg,(regname:i32,reg:Register,literally_arg:bool)->i32,
    super::reovim_insert_reg(regname,reg,literally_arg,HOST));
entry!("get_spec_reg",entry_get_spec_reg,(regname:i32,argp:*mut *mut u8,allocated:*mut bool,errmsg:bool)->bool,
    super::reovim_get_spec_reg(regname,argp,allocated,errmsg,HOST));
entry!("cmdline_paste_reg",entry_cmdline_paste_reg,(regname:i32,literally_arg:bool,remcr:bool)->bool,
    super::reovim_cmdline_paste_reg(regname,literally_arg,remcr,HOST));
entry!("shift_delete_registers",entry_shift_delete_registers,(y_append:bool)->(),
    super::reovim_shift_delete_registers(y_append,HOST));
entry!("clear_registers",entry_clear_registers,()->(),super::reovim_clear_registers(HOST));
entry!("free_register",entry_free_register,(reg:Register)->(),super::reovim_free_register(reg,HOST));
entry!("op_yank_reg",entry_op_yank_reg,(oap:*mut OperatorArguments,message:bool,reg:Register,append:bool)->(),
    controller::reovim_op_yank_reg(oap,message,reg,append,CONTROLLER));
entry!("format_reg_type",entry_format_reg_type,(reg_type:i32,reg_width:i32,buf:*mut u8,buf_len:usize)->(),
    controller::reovim_format_reg_type(reg_type,reg_width,buf,buf_len));
entry!("do_autocmd_textyankpost",entry_do_autocmd_textyankpost,(oap:*mut OperatorArguments,reg:Register)->(),
    controller::reovim_do_autocmd_textyankpost(oap,reg,CONTROLLER));
entry!("op_yank",entry_op_yank,(oap:*mut c_void,message:bool)->bool,super::reovim_op_yank(oap,message,HOST));
entry!("do_put",entry_do_put,(regname:i32,reg:Register,dir:i32,count:i32,flags:i32)->(),
    put::reovim_do_put(regname,reg,dir,count,flags,PUT));
entry!("ex_display",entry_ex_display,(eap:*mut c_void)->(),controller::reovim_ex_display(eap,CONTROLLER));
entry!("get_reg_type",entry_get_reg_type,(regname:i32,reg_width:*mut i32)->i32,
    super::reovim_get_reg_type(regname,reg_width,HOST));
entry!("get_reg_contents",entry_get_reg_contents,(regname:i32,flags:i32)->*mut c_void,
    super::reovim_get_reg_contents(regname,flags,HOST));
entry!("write_reg_contents",entry_write_reg_contents,(name:i32,str:*const u8,len:isize,must_append:i32)->(),
    super::reovim_write_reg_contents(name,str,len,must_append,HOST));
entry!("write_reg_contents_lst",entry_write_reg_contents_lst,
    (name:i32,strings:*mut *mut u8,must_append:bool,yank_type:i32,block_len:i32)->(),
    super::reovim_write_reg_contents_lst(name,strings,must_append,yank_type,block_len,HOST));
entry!("write_reg_contents_ex",entry_write_reg_contents_ex,
    (name:i32,str:*const u8,len:isize,must_append:bool,yank_type:i32,block_len:i32)->(),
    super::reovim_write_reg_contents_ex(name,str,len,must_append,yank_type,block_len,HOST));
entry!("prepare_yankreg_from_object",entry_prepare_yankreg_from_object,
    (reg:Register,regtype:ApiString,lines:usize)->bool,
    super::reovim_prepare_yankreg_from_object(reg,regtype,lines,HOST));
entry!("finish_yankreg_from_object",entry_finish_yankreg_from_object,(reg:Register,clipboard_adjust:bool)->(),
    super::reovim_finish_yankreg_from_object(reg,clipboard_adjust,HOST));

#[cfg(test)]
mod tests {
    use super::reovim_register_plural;
    #[test]
    fn plural_matches_ngettext_fallback() {
        let (one, many) = (c"one".as_ptr().cast(), c"many".as_ptr().cast());
        unsafe {
            assert_eq!(reovim_register_plural(one, many, 1), one);
            assert_eq!(reovim_register_plural(one, many, 0), many);
            assert_eq!(reovim_register_plural(one, many, 2), many);
        }
    }
}
