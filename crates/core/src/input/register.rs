//! Register storage remains native-owned; selection, copying and metadata run in Rust.
pub mod controller;
pub mod put;
pub mod retired;
use super::InputHost;
use crate::decoration::ApiString;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct YankRegister {
    pub lines: *mut ApiString,
    pub count: usize,
    pub motion: i32,
    pub width: i32,
    pub timestamp: u64,
    pub additional: *mut c_void,
}
#[repr(C)]
pub struct BlockDefinition {
    pub start_spaces: i32,
    pub end_spaces: i32,
    pub text_length: i32,
    pub text: *mut u8,
    pub remaining_fields: [i32; 10],
}
pub(crate) const ALTERNATE_NUMBER_OFFSET: usize = 768;
pub(crate) const BUFFER_NUMBER_OFFSET: usize = 0;
pub(crate) const FILENAME_OFFSET: usize = 176;
pub(crate) const OPERATOR_REGISTER_OFFSET: usize = 4;
#[repr(C)]
pub struct RegisterHost(pub u8);
#[allow(unused)]
pub(crate) mod reg_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn input() -> *const InputHost {
        &raw const crate::foundations::cmdhist_retired::reovim_input_host
    }
    #[inline(always)]
    pub(crate) fn registers() -> *mut YankRegister {
        (&raw mut retired::y_regs).cast()
    }
    #[inline(always)]
    pub(crate) fn previous() -> *mut *mut YankRegister {
        &raw mut retired::y_previous
    }
    #[inline(always)]
    pub(crate) fn empty() -> *mut YankRegister {
        &raw mut retired::reovim_empty_register
    }
    #[inline(always)]
    pub(crate) fn expression() -> *mut *mut u8 {
        &raw mut retired::expr_line
    }
    #[inline(always)]
    pub(crate) fn expression_depth() -> *mut i32 {
        &raw mut retired::reovim_register_expression_depth
    }
    #[inline(always)]
    pub(crate) fn clipboard() -> *const c_void {
        (&raw const crate::input::clipboard::reovim_clipboard_host).cast()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::curwin).cast()
    }
    #[inline(always)]
    pub(crate) fn values() -> *const crate::value::ValueHost {
        &raw const crate::value::typval_retired::reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn arrays() -> *const crate::garray::ArrayHost {
        &raw const crate::foundations::garray_retired::reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn buffers() -> *const crate::input::buffer::BufferHost {
        &raw const crate::input::buffer::retired::reovim_input_buffer_host
    }
    #[inline(always)]
    pub(crate) fn restart_edit() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::restart_edit).cast()
    }
    #[inline(always)]
    pub(crate) fn options() -> *const crate::options::OptionHost {
        (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn last_executed() -> *mut i32 {
        &raw mut retired::execreg_lastc
    }
    #[inline(always)]
    pub(crate) fn last_command() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::last_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn new_command() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::new_last_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *const bool {
        (&raw const crate::startup::globals_retired::VIsual_active).cast()
    }
    #[inline(always)]
    pub(crate) fn executing() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::reg_executing).cast()
    }
    #[inline(always)]
    pub(crate) fn pending_execution_end() -> *mut bool {
        (&raw mut crate::startup::globals_retired::pending_end_reg_executing).cast()
    }
    #[inline(always)]
    pub(crate) fn recording() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::reg_recording).cast()
    }
    #[inline(always)]
    pub(crate) fn recorded() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::reg_recorded).cast()
    }
    #[inline(always)]
    pub(crate) fn recording_name() -> *mut i32 {
        &raw mut retired::reovim_recording_name
    }
    #[inline(always)]
    pub(crate) fn command_height() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_ch).cast()
    }
    #[inline(always)]
    pub(crate) fn recording_events() -> [i32; 3] {
        retired::RECORDING_EVENTS
    }
    #[inline(always)]
    pub(crate) fn current_buffer() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn put_host() -> *const put::PutHost {
        &raw const retired::reovim_register_put_host
    }
    #[inline(always)]
    pub(crate) fn controller() -> *const controller::ControllerHost {
        &raw const retired::reovim_register_controller_host
    }
    #[inline(always)]
    pub(crate) fn search_owner() -> *const crate::search::patterns::SearchHost {
        &raw const crate::search::patterns::retired::reovim_search_host
    }
    #[inline(always)]
    pub(crate) fn missing_buffer_format() -> *const u8 {
        (&raw const crate::startup::globals_retired::e_nobufnr).cast()
    }
    #[inline(always)]
    pub(crate) fn multiline_error_text() -> *const u8 {
        c"E883: Search pattern and expression register may not contain two or more lines"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn execution_error_texts() -> [*const u8; 4] {
        [
            c"E748: No previously used register".as_ptr().cast(),
            (&raw const crate::startup::globals_retired::e_nolastcmd).cast(),
            (&raw const crate::startup::globals_retired::e_noinstext).cast(),
            (&raw const crate::startup::globals_retired::e_noprevre).cast(),
        ]
    }
}
impl RegisterHost {
    #[inline]
    pub(crate) unsafe fn recording_event(&self, entering: bool) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                reg_hf::recording_events()[usize::from(!entering)],
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *reg_hf::current_buffer(),
                crate::host_tables::autocmd_dispatch(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor_identifier(
        &self,
        text: *mut *mut u8,
        flags: i32,
        offset: *mut i32,
    ) -> usize {
        unsafe {
            crate::value::normal_mode::ident::reovim_find_ident_under_cursor(
                text,
                flags,
                offset,
                crate::input::hosts::normal_mode(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn command_line(
        &self,
        first: i32,
        count: i32,
        indent: i32,
        _do_concat: bool,
    ) -> *mut u8 {
        unsafe {
            crate::completion::boundary::reovim_getcmdline(
                first,
                count,
                indent,
                &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn evaluate(&self, source: *mut u8, join: bool, simple: bool) -> *mut u8 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::expression::evaluator::reovim_eval_to_string_eap(
                (*m).evaluator(),
                source,
                join,
                ptr::null_mut(),
                simple,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cells(&self, text: *const u8, size: usize) -> usize {
        unsafe {
            let m = crate::input::input_hf::messages();
            let o = &*(*m).options();
            let widths = crate::value::mbyte::retired::reovim_width_options();
            crate::unicode::reovim_string_cells(
                text,
                size,
                true,
                &widths,
                o.unicode_property(),
                crate::options::retired::utf8proc_grapheme_break_stateful,
                *o.arabic_shape() != 0 && *o.terminal_bidi() == 0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn digits(&self, cursor: *mut *mut u8, strict: bool, default: i32) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::expression::text::reovim_getdigits_int(
                (*m).text(),
                cursor,
                strict,
                default,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn reallocate(&self, allocation: *mut c_void, size: usize) -> *mut c_void {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::allocation::reovim_xrealloc(allocation, size, (*m).allocation())
        }
    }
    #[inline]
    pub(crate) unsafe fn character_cells(&self, text: *const u8, size: i32) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            if size <= 0 || *text < 128 {
                return 1;
            }
            let o = &*(*m).options();
            let widths = crate::value::mbyte::retired::reovim_width_options();
            crate::unicode::reovim_unicode_ptr2cells_len(text, size, &widths, o.unicode_property())
        }
    }
    #[inline]
    pub(crate) unsafe fn invalid_register(&self, name: i32) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::reovim_emsg_invreg(name, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_search(&self, text: *const u8) {
        unsafe {
            crate::search::patterns::reovim_set_last_search_pat(
                text,
                0,
                1,
                true,
                reg_hf::search_owner(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_number(&self, number: i32) -> *mut c_void {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::window::reovim_buflist_findnr(
                number,
                (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn buffer_pattern(
        &self,
        pattern: *const u8,
        end: *const u8,
        unlisted: bool,
        diff: bool,
        current_tab: bool,
    ) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::window::reovim_buflist_findpat(
                pattern,
                end,
                unlisted,
                diff,
                current_tab,
                (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn missing_buffer(&self, number: i32) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::typed_error_value(
                reg_hf::missing_buffer_format(),
                number_value(i64::from(number)),
                false,
                &*m,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn multiline_error(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::reovim_emsg(
                (crate::input::prompt::prompt_hf::translate)(reg_hf::multiline_error_text()),
                m,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn execution_error(&self, kind: i32) {
        unsafe {
            let m = crate::input::input_hf::messages();
            let index = if kind == 0 {
                0
            } else if kind == 1 {
                1
            } else if kind == 2 {
                2
            } else {
                3
            };
            crate::message::reovim_emsg(
                (crate::input::prompt::prompt_hf::translate)(
                    reg_hf::execution_error_texts()[index],
                ),
                m,
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn ui_messages(&self) -> bool {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::upcalls_l6_ui::reovim_upcall_l6u_has(4)
        }
    }
    #[inline]
    pub(crate) unsafe fn show_mode(&self) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::upcalls_l6_screen::reovim_upcall_l6s_showmode()
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_recording_message(&self) {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::reovim_msg(c"".as_ptr().cast(), 0, m);
        }
    }
    #[inline]
    pub(crate) unsafe fn check_filename(&self) -> i32 {
        unsafe { crate::command::ex_cmds_retired::retired_check_fname() }
    }
    #[inline]
    pub(crate) unsafe fn alternate_filename(&self, message: bool) -> *mut u8 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::value::window::reovim_getaltfname(
                message,
                (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor_line(&self) -> *mut u8 {
        unsafe {
            let win = (*reg_hf::current_window()).cast::<u8>();
            let buffer = *win
                .add(crate::value::window::WIN_BUFFER)
                .cast::<*mut c_void>();
            let position = win
                .add(crate::input::buffer::WINDOW_CURSOR)
                .cast::<crate::value::mbyte::Position>();
            crate::storage::memline::reovim_ml_get_buf(
                buffer,
                (*position).line,
                (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
                    .cast::<crate::storage::memline::Host>(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn save_cursor(&self) -> i32 {
        unsafe {
            crate::storage::undo::reovim_undo_save_cursor(
                crate::storage::change::retired::reovim_storage_change_host.undo(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn delete_characters(&self, count: i32, fix: i32) -> i32 {
        unsafe {
            crate::storage::change::reovim_change_delete_characters(
                count,
                fix,
                (&raw const crate::storage::change::retired::reovim_storage_change_host),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn character_count(&self, text: *const u8) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            let o = &*(*m).options();
            crate::text_unicode::reovim_text_clusters(
                text,
                0,
                false,
                crate::options::retired::utf8proc_grapheme_break_stateful,
                *o.arabic_shape() != 0 && *o.terminal_bidi() == 0,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn pointer_cells(&self, text: *const u8) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            if *text < 128 {
                i32::from(*(*(*m).text()).chartab().add(*text as usize) & 7)
            } else {
                let o = &*(*m).options();
                let widths = crate::value::mbyte::retired::reovim_width_options();
                crate::unicode::reovim_unicode_ptr2cells(text, &widths, o.unicode_property())
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn outtrans(
        &self,
        text: *const u8,
        length: i32,
        highlight: i32,
        history: bool,
    ) -> i32 {
        unsafe {
            let m = crate::input::input_hf::messages();
            crate::message::reovim_msg_outtrans_len(text, length, highlight, history, m)
        }
    }
}
fn number_value(number: i64) -> crate::value::Value {
    crate::value::Value {
        kind: 1,
        lock: 0,
        data: crate::value::Payload { number },
    }
}
fn string_value(text: *const u8) -> crate::value::Value {
    crate::value::Value {
        kind: 2,
        lock: 0,
        data: crate::value::Payload {
            string: text.cast_mut(),
        },
    }
}
fn end_value() -> crate::value::Value {
    crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }
}
unsafe fn format(
    out: *mut u8,
    size: usize,
    fmt: *const u8,
    args: *mut crate::value::Value,
    m: *const crate::message::Host,
) {
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(out, size, fmt, ptr::null_mut(), args);
    }
}
use crate::ffi::libc_ext::atoi;
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Storage and arguments satisfy the corresponding native register contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const RegisterHost)->$ret {
            unsafe {let $h=&*host;let _=$h;$body}
        }
    };
}
fn index(name: i32) -> i32 {
    match name {
        48..=57 => name - 48,
        97..=122 => name - 97 + 10,
        65..=90 => name - 65 + 10,
        45 => 36,
        42 => 37,
        43 => 38,
        _ => -1,
    }
}
pub(super) fn name(index: i32) -> u8 {
    match index {
        -1 => 34,
        0..=9 => (index + 48) as u8,
        36 => 45,
        37 => 42,
        38 => 43,
        _ => (index + 97 - 10) as u8,
    }
}
unsafe fn empty(register: *const YankRegister) -> bool {
    unsafe {
        (*register).lines.is_null()
            || (*register).count == 0
            || ((*register).count == 1 && (*register).motion == 0 && (*(*register).lines).size == 0)
    }
}
unsafe fn duplicate(_h: &RegisterHost, text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let result = (*reg_hf::input()).allocate(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, result, length);
        *result.add(length) = 0;
        result
    }
}
export!(reovim_get_unname_register,()->i32,h,{if (*reg_hf::previous()).is_null() {-1} else {(*reg_hf::previous()).offset_from(reg_hf::registers()) as i32}});
export!(reovim_get_y_register,(index:i32)->*mut YankRegister,h,{reg_hf::registers().add(index as usize)});
export!(reovim_get_y_previous,()->*mut YankRegister,h,{*reg_hf::previous()});
export!(reovim_set_expr_line,(line:*mut u8)->(),h,{(*reg_hf::input()).free((*reg_hf::expression()).cast());*reg_hf::expression()=line;});
export!(reovim_get_expr_register,()->i32,h,{
    let line=h.command_line(61,0,0,true);
    if line.is_null() {return 0;}
    if *line==0 {(*reg_hf::input()).free(line.cast());} else {reovim_set_expr_line(line,h);}
    61
});
export!(reovim_get_expr_line,()->*mut u8,h,{
    let expression= *reg_hf::expression();if expression.is_null() {return ptr::null_mut();}
    let copy=duplicate(h,expression,CStr::from_ptr(expression.cast()).count_bytes());
    if *reg_hf::expression_depth()>=10 {return copy;}
    *reg_hf::expression_depth()+=1;let result=h.evaluate(copy,true,false);*reg_hf::expression_depth()-=1;
    (*reg_hf::input()).free(copy.cast());result
});
export!(reovim_get_expr_line_src,()->*mut u8,h,{
    if (*reg_hf::expression()).is_null() {ptr::null_mut()} else {duplicate(h,*reg_hf::expression(),CStr::from_ptr((*reg_hf::expression()).cast()).count_bytes())}
});
export!(reovim_valid_yank_reg,(register:i32,writing:bool)->bool,_h,{
    matches!(register,48..=57|65..=90|97..=122|35|34|45|95|42|43)
        || (!writing && matches!(register,47|46|37|58|61))
});
export!(reovim_get_default_register_name,()->i32,_h,{let mut name=0;super::clipboard::reovim_clipboard_adjust(&mut name,true,false);name});
export!(reovim_op_reg_iter,(iterator:*const c_void,registers:*const YankRegister,output_name:*mut u8,output:*mut YankRegister,unnamed:*mut bool)->*const c_void,h,{
    *output_name=0;
    let mut current=if iterator.is_null() {registers} else {iterator.cast::<YankRegister>()};
    while current.offset_from(registers)<37 && empty(current) {current=current.add(1);}
    if current.offset_from(registers)==37 || empty(current) {return ptr::null();}
    *output_name=name(current.offset_from(registers) as i32);*output= *current;*unnamed=current== *reg_hf::previous();
    current=current.add(1);
    while current.offset_from(registers)<37 {if !empty(current) {return current.cast();}current=current.add(1);}
    ptr::null()
});
export!(reovim_op_global_reg_iter,(iterator:*const c_void,name:*mut u8,output:*mut YankRegister,unnamed:*mut bool)->*const c_void,h,{
    reovim_op_reg_iter(iterator,reg_hf::registers(),name,output,unnamed,h)
});
export!(reovim_op_reg_amount,()->usize,h,{(0..37).filter(|&index|!empty(reg_hf::registers().add(index))).count()});
export!(reovim_op_reg_set,(name:i8,value:YankRegister,unnamed:bool)->bool,h,{
    let index=index(name as i32);if index== -1 {return false;}
    let target=reg_hf::registers().add(index as usize);reovim_free_register(target,h);*target=value;
    if unnamed {*reg_hf::previous()=target;}true
});
export!(reovim_op_reg_get,(name:i8)->*const YankRegister,h,{
    let index=index(name as i32);if index== -1 {ptr::null()} else {reg_hf::registers().add(index as usize)}
});
export!(reovim_op_reg_set_previous,(name:i8)->bool,h,{
    let index=index(name as i32);if index== -1 {return false;}*reg_hf::previous()=reg_hf::registers().add(index as usize);true
});
export!(reovim_update_yankreg_width,(register:*mut YankRegister)->(),h,{
    if (*register).motion==2 {
        let mut width=0usize;
        for index in 0..(*register).count {let line= *(*register).lines.add(index);width=width.max(h.cells(line.data,line.size));}
        debug_assert!(width<=i32::MAX as usize);(*register).width=(*register).width.max(width as i32-1);
    }
});
export!(reovim_get_yank_register,(name:i32,mode:i32)->*mut YankRegister,h,{
    let mut result=ptr::null_mut();
    if (mode==0 || mode==2) && super::clipboard::reovim_clipboard_get(name,&mut result,false) {return result;}
    if mode==2 && matches!(name,42|43) {return reg_hf::empty();}
    if mode!=1 && matches!(name,0|34|42|43) && !(*reg_hf::previous()).is_null() {return *reg_hf::previous();}
    let index=index(name).max(0);result=reg_hf::registers().add(index as usize);
    if mode==1 {*reg_hf::previous()=result;}result
});
export!(reovim_yank_register_mline,(name:i32,register:*mut *mut YankRegister)->bool,h,{
    *register=ptr::null_mut();if (name!=0 && !reovim_valid_yank_reg(name,false,h)) || name==95 {return false;}
    *register=reovim_get_yank_register(name,0,h);(**register).motion==1
});
export!(reovim_copy_register,(name:i32)->*mut YankRegister,h,{
    let source=reovim_get_yank_register(name,0,h);
    let result=(*reg_hf::input()).allocate(core::mem::size_of::<YankRegister>()).cast::<YankRegister>();*result= *source;
    if (*result).count==0 {(*result).lines=ptr::null_mut();}
    else {
        (*result).lines=(*reg_hf::input()).allocate((*result).count*core::mem::size_of::<ApiString>()).cast();
        for index in 0..(*result).count {
            let line= *(*source).lines.add(index);
            *(*result).lines.add(index)=if line.data.is_null() {ApiString {data:ptr::null_mut(),size:0}} else {ApiString {data:duplicate(h,line.data,line.size),size:line.size}};
        }
    }
    result
});
export!(reovim_shift_delete_registers,(append:bool)->(),h,{
    reovim_free_register(reg_hf::registers().add(9),h);
    ptr::copy(reg_hf::registers().add(1),reg_hf::registers().add(2),8);
    if !append {*reg_hf::previous()=reg_hf::registers().add(1);}(*reg_hf::registers().add(1)).lines=ptr::null_mut();
});
export!(reovim_clear_registers,()->(),h,{for index in 0..39 {reovim_free_register(reg_hf::registers().add(index),h);}});
export!(reovim_free_register,(register:*mut YankRegister)->(),h,{
    (*reg_hf::input()).free((*register).additional);(*register).additional=ptr::null_mut();
    if (*register).lines.is_null() {return;}
    for index in (0..(*register).count).rev() {
        let line=(*register).lines.add(index);(*reg_hf::input()).free((*line).data.cast());
        (*line).data=ptr::null_mut();(*line).size=0;
    }
    (*reg_hf::input()).free((*register).lines.cast());(*register).lines=ptr::null_mut();
});
export!(reovim_prepare_yankreg_from_object,(register:*mut YankRegister,regtype:ApiString,_lines:usize)->bool,h,{
    (*register).motion=match if regtype.data.is_null() {0} else {*regtype.data} {
        0=>-1,b'v'|b'c'=>0,b'V'|b'l'=>1,b'b'|22=>2,_=>return false,
    };
    (*register).width=0;
    if regtype.size>1 {
        if (*register).motion!=2 || !(*regtype.data.add(1)).is_ascii_digit() {return false;}
        let mut cursor=regtype.data.add(1);(*register).width=h.digits(&mut cursor,false,1)-1;
        if regtype.size>cursor.offset_from(regtype.data) as usize {return false;}
    }
    (*register).additional=ptr::null_mut();(*register).timestamp=0;true
});
export!(reovim_finish_yankreg_from_object,(register:*mut YankRegister,clipboard_adjust:bool)->(),h,{
    if (*register).count>0 && (*(*register).lines.add((*register).count-1)).size==0 {
        if (*register).motion!=0 {
            if (*register).motion== -1 || clipboard_adjust {(*register).count-=1;}
            if (*register).motion== -1 {(*register).motion=1;}
        }
    } else if (*register).motion== -1 {(*register).motion=0;}
    reovim_update_yankreg_width(register,h);
});

export!(reovim_stuff_yank,(name:i32,text:*mut u8)->i32,h,{
    if name!=0 && !reovim_valid_yank_reg(name,true,h) {(*reg_hf::input()).free(text.cast());return 0;}
    if name==95 {(*reg_hf::input()).free(text.cast());return 1;}
    let length=CStr::from_ptr(text.cast()).count_bytes();
    let register=reovim_get_yank_register(name,1,h);
    if matches!(name,65..=90) && !(*register).lines.is_null() {
        let line=(*register).lines.add((*register).count-1);let total=(*line).size+length;
        let copy=(*reg_hf::input()).allocate(total+1).cast::<u8>();
        ptr::copy_nonoverlapping((*line).data,copy,(*line).size);
        ptr::copy_nonoverlapping(text,copy.add((*line).size),length);*copy.add(total)=0;
        (*reg_hf::input()).free(text.cast());(*reg_hf::input()).free((*line).data.cast());
        *line=ApiString {data:copy,size:total};
    } else {
        reovim_free_register(register,h);(*register).additional=ptr::null_mut();
        (*register).lines=(*reg_hf::input()).allocate(core::mem::size_of::<ApiString>()).cast();
        *(*register).lines=ApiString {data:text,size:length};(*register).count=1;(*register).motion=0;
    }
    (*register).timestamp=crate::os_time::entry_os_time();1
});
export!(reovim_init_write_reg,(name:i32,previous:*mut *mut YankRegister,append:bool)->*mut YankRegister,h,{
    if !reovim_valid_yank_reg(name,true,h) {h.invalid_register(name);return ptr::null_mut();}
    *previous= *reg_hf::previous();
    let register=reovim_get_yank_register(name,1,h);
    if !matches!(name,65..=90) && !append {reovim_free_register(register,h);}
    register
});
export!(reovim_finish_write_reg,(name:i32,register:*mut YankRegister,previous:*mut YankRegister)->(),h,{
    super::clipboard::reovim_clipboard_set(name,register);if name!=34 {*reg_hf::previous()=previous;}
});
export!(reovim_str_to_reg,(register:*mut YankRegister,motion:i32,text:*const u8,length:usize,block_width:i32,list:bool)->(),h,{
    if (*register).lines.is_null() {(*register).count=0;}
    let motion=if motion== -1 {if list || (length>0 && matches!(*text.add(length-1),10|13)) {1} else {0}} else {motion};
    let mut added=0usize;let mut extra_line=false;let mut append=false;
    if list {
        let mut lines=text.cast::<*mut u8>();while !(*lines).is_null() {added+=1;lines=lines.add(1);}
    } else {
        added=core::slice::from_raw_parts(text,length).iter().filter(|&&byte|byte==10).count();
        if motion==0 || length==0 || *text.add(length-1)!=10 {extra_line=true;added+=1;}
        if (*register).count>0 && (*register).motion==0 {append=true;added-=1;}
    }
    if (*register).count+added==0 {
        (*reg_hf::input()).free((*register).lines.cast());(*register).lines=ptr::null_mut();return;
    }
    (*register).lines=h.reallocate((*register).lines.cast(),((*register).count+added)*core::mem::size_of::<ApiString>()).cast();
    let lines=(*register).lines;let mut line_number=(*register).count;let mut max_width=0usize;
    if list {
        let mut source=text.cast::<*mut u8>();
        while !(*source).is_null() {
            let length=CStr::from_ptr((*source).cast()).count_bytes();
            *lines.add(line_number)=ApiString {data:duplicate(h,*source,length),size:length};
            if motion==2 {max_width=max_width.max(h.cells(*source,length));}
            line_number+=1;source=source.add(1);
        }
    } else {
        let mut start=0usize;
        while start<length+usize::from(extra_line) {
            let mut end=start;let mut width=0i32;
            while end<length {
                if *text.add(end)==10 {break;}
                if motion==2 {width=width.wrapping_add(h.character_cells(text.add(end),(length-end) as i32));}
                end+=if *text.add(end)==0 {1} else {crate::utf8::reovim_utf_ptr2len_len(text.add(end),(length-end) as i32) as usize};
            }
            let line_length=end-start;max_width=max_width.max(width as usize);
            let extra=if append {line_number-=1;(*lines.add(line_number)).size} else {0};
            let copy=(*reg_hf::input()).allocate(line_length+extra+1).cast::<u8>();
            if extra>0 {ptr::copy_nonoverlapping((*lines.add(line_number)).data,copy,extra);}
            if line_length>0 {ptr::copy_nonoverlapping(text.add(start),copy.add(extra),line_length);}
            let size=extra+line_length;*copy.add(size)=0;
            if append {(*reg_hf::input()).free((*lines.add(line_number)).data.cast());append=false;}
            *lines.add(line_number)=ApiString {data:copy,size};
            for byte in core::slice::from_raw_parts_mut(copy,size) {if *byte==0 {*byte=10;}}
            start+=line_length+1;line_number+=1;
        }
    }
    (*register).motion=motion;(*register).count=line_number;
    (*reg_hf::input()).free((*register).additional);(*register).additional=ptr::null_mut();
    (*register).timestamp=crate::os_time::entry_os_time();
    (*register).width=if motion==2 {if block_width== -1 {max_width as i32-1} else {block_width}} else {0};
});

export!(reovim_write_reg_contents_ex,(name:i32,text:*const u8,length:isize,append:bool,motion:i32,width:i32)->(),h,{
    let length=if length<0 {CStr::from_ptr(text.cast()).count_bytes()} else {length as usize};
    if name==47 {h.set_search(text);return;}
    if name==35 {
        let buffer=if (*text).is_ascii_digit() {
            let number=atoi(text);let buffer=h.buffer_number(number);
            if buffer.is_null() {h.missing_buffer(number);}buffer
        } else {h.buffer_number(h.buffer_pattern(text,text.add(length),true,false,false))};
        if !buffer.is_null() {
            *(*reg_hf::current_window()).cast::<u8>().add(ALTERNATE_NUMBER_OFFSET).cast::<i32>()=
                *buffer.cast::<u8>().add(BUFFER_NUMBER_OFFSET).cast::<i32>();
        }
        return;
    }
    if name==61 {
        let offset=if append && !(*reg_hf::expression()).is_null() {CStr::from_ptr((*reg_hf::expression()).cast()).count_bytes()} else {0};
        let total=length+offset;
        *reg_hf::expression()=h.reallocate((*reg_hf::expression()).cast(),total+1).cast();
        ptr::copy_nonoverlapping(text,(*reg_hf::expression()).add(offset),length);*(*reg_hf::expression()).add(total)=0;
        return;
    }
    if name==95 {return;}
    let mut previous=ptr::null_mut();let register=reovim_init_write_reg(name,&mut previous,append,h);
    if register.is_null() {return;}
    reovim_str_to_reg(register,motion,text,length,width,false,h);
    reovim_finish_write_reg(name,register,previous,h);
});
export!(reovim_write_reg_contents,(name:i32,text:*const u8,length:isize,append:i32)->(),h,{
    reovim_write_reg_contents_ex(name,text,length,append!=0,-1,-1,h);
});
export!(reovim_write_reg_contents_lst,(name:i32,strings:*mut *mut u8,append:bool,motion:i32,width:i32)->(),h,{
    if matches!(name,47|61) {
        let text=if (*strings).is_null() {c"".as_ptr().cast::<u8>()}
            else {if !(*strings.add(1)).is_null() {h.multiline_error();return;}*strings};
        reovim_write_reg_contents_ex(name,text,-1,append,motion,width,h);return;
    }
    if name==95 {return;}
    let mut previous=ptr::null_mut();let register=reovim_init_write_reg(name,&mut previous,append,h);
    if register.is_null() {return;}
    // The list branch does not inspect length. Preserve the native call argument.
    let length=CStr::from_ptr(strings.cast()).count_bytes();
    reovim_str_to_reg(register,motion,strings.cast(),length,width,true,h);
    reovim_finish_write_reg(name,register,previous,h);
});
export!(reovim_get_reg_type,(name:i32,width:*mut i32)->i32,h,{
    if matches!(name,37|35|61|58|47|46|6|16|23|1|95) {return 0;}
    if name!=0 && !reovim_valid_yank_reg(name,false,h) {return -1;}
    let register=reovim_get_yank_register(name,0,h);
    if (*register).lines.is_null() {return -1;}
    if !width.is_null() && (*register).motion==2 {*width=(*register).width;}
    (*register).motion
});

export!(reovim_get_reg_wrap_one_line,(text:*mut u8,flags:i32)->*mut c_void,h,{
    if flags & 4==0 {return text.cast();}
    let list=crate::value::reovim_tv_list_alloc(reg_hf::values(),1);
    crate::value::reovim_tv_list_append_allocated_string(reg_hf::values(),list,text);list.cast()
});
export!(reovim_get_reg_contents,(name:i32,flags:i32)->*mut c_void,h,{
    if name==61 {
        if flags & 1!=0 {return ptr::null_mut();}
        let expression=if flags & 2!=0 {reovim_get_expr_line_src(h)} else {reovim_get_expr_line(h)};
        return reovim_get_reg_wrap_one_line(expression,flags,h);
    }
    let name=if name==64 {34} else {name};
    if name!=0 && !reovim_valid_yank_reg(name,false,h) {return ptr::null_mut();}
    let mut text=ptr::null_mut();let mut allocated=false;
    if reovim_get_spec_reg(name,&mut text,&mut allocated,false,h) {
        if text.is_null() {return ptr::null_mut();}
        if !allocated {text=duplicate(h,text,CStr::from_ptr(text.cast()).count_bytes());}
        return reovim_get_reg_wrap_one_line(text,flags,h);
    }
    let register=reovim_get_yank_register(name,2,h);
    if (*register).lines.is_null() {return ptr::null_mut();}
    if flags & 4!=0 {
        let list=crate::value::reovim_tv_list_alloc(reg_hf::values(),(*register).count as isize);
        for index in 0..(*register).count {
            let line= *(*register).lines.add(index);
            crate::value::reovim_tv_list_append_string(reg_hf::values(),list,line.data,line.size as i32 as isize);
        }
        return list.cast();
    }
    let mut length=0usize;
    for index in 0..(*register).count {
        length+=(*(*register).lines.add(index)).size;
        if (*register).motion==1 || index<(*register).count-1 {length+=1;}
    }
    let output=(*reg_hf::input()).allocate(length+1).cast::<u8>();length=0;
    for index in 0..(*register).count {
        let line= *(*register).lines.add(index);
        let copied=CStr::from_ptr(line.data.cast()).count_bytes()+1;
        ptr::copy_nonoverlapping(line.data,output.add(length),copied);length+=line.size;
        if (*register).motion==1 || index<(*register).count-1 {*output.add(length)=10;length+=1;}
    }
    *output.add(length)=0;output.cast()
});
export!(reovim_put_reedit_in_typebuf,(silent:i32)->(),h,{
    let restart= *reg_hf::restart_edit();if restart==0 {return;}
    let mut bytes=[0u8;3];
    if restart==86 {bytes[0]=b'g';bytes[1]=b'R';}
    else {bytes[0]=if restart==73 {b'i'} else {restart as u8};}
    if super::buffer::reovim_ins_typebuf(bytes.as_mut_ptr(),-1,0,true,silent!=0,reg_hf::buffers())==1 {*reg_hf::restart_edit()=0;}
});
export!(reovim_put_in_typebuf,(text:*mut u8,escape:bool,colon:bool,silent:i32)->i32,h,{
    let mut result=1;
    reovim_put_reedit_in_typebuf(silent,h);
    if colon {result=super::buffer::reovim_ins_typebuf(c"\n".as_ptr().cast_mut().cast(),-1,0,true,silent!=0,reg_hf::buffers());}
    if result==1 {
        let value=if escape {crate::text_unicode::reovim_text_escape_keys(text,128,254,88,crate::options::retired::xmalloc)} else {text};
        result=if value.is_null() {0}
            else {super::buffer::reovim_ins_typebuf(value,if escape {-1} else {0},0,true,silent!=0,reg_hf::buffers())};
        if escape {(*reg_hf::input()).free(value.cast());}
    }
    if colon && result==1 {result=super::buffer::reovim_ins_typebuf(c":".as_ptr().cast_mut().cast(),-1,0,true,silent!=0,reg_hf::buffers());}
    result
});
export!(reovim_execreg_line_continuation,(lines:*mut ApiString,index:*mut usize)->*mut u8,h,{
    let end= *index;debug_assert!(end>0);let mut start=end;
    let mut array=crate::garray::GArray {len:0,maxlen:0,itemsize:1,growsize:400,data:ptr::null_mut()};
    loop {
        start-=1;if start==0 {break;}
        let mut text=(*lines.add(start)).data;while matches!(*text,b' '|b'\t') {text=text.add(1);}
        if *text!=92 && (*text!=34 || *text.add(1)!=92 || *text.add(2)!=32) {break;}
    }
    let first= *lines.add(start);crate::garray::reovim_ga_concat_len(reg_hf::arrays(),&mut array,first.data,first.size);
    for position in start+1..=end {
        let line= *lines.add(position);let mut text=line.data;while matches!(*text,b' '|b'\t') {text=text.add(1);}
        if *text==92 {
            if array.len>400 {array.growsize=array.len.min(8000);}
            text=text.add(1);
            crate::garray::reovim_ga_concat_len(reg_hf::arrays(),&mut array,text,line.size-text.offset_from(line.data) as usize);
        }
    }
    crate::garray::reovim_ga_append(reg_hf::arrays(),&mut array,0);
    let result=duplicate(h,array.data,array.len as usize);crate::garray::clear(reg_hf::arrays(),&mut array);
    *index=start;result
});

export!(reovim_do_execreg,(name:i32,colon:i32,add_newline:i32,silent:i32)->i32,h,{
    let name=if name==64 {
        if *reg_hf::last_executed()==0 {h.execution_error(0);return 0;}*reg_hf::last_executed()
    } else {name};
    if matches!(name,37|35) || !reovim_valid_yank_reg(name,false,h) {h.invalid_register(name);return 0;}
    *reg_hf::last_executed()=name;
    if name==95 {return 1;}
    if name==58 {
        if (*reg_hf::last_command()).is_null() {h.execution_error(1);return 0;}
        (*reg_hf::input()).free((*reg_hf::new_command()).cast());*reg_hf::new_command()=ptr::null_mut();
        let options=&*reg_hf::options();
        let escaped=crate::text_unicode::reovim_text_escape(*reg_hf::last_command(),
            c"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1a\x1b\x1c\x1d\x1e\x1f".as_ptr().cast(),
            22,false,crate::options::retired::rem_backslash,crate::options::retired::utf8proc_grapheme_break_stateful,*options.arabic_shape()!=0 && *options.terminal_bidi()==0,crate::options::retired::xmalloc);
        let text=if *reg_hf::visual_active() && CStr::from_ptr(escaped.cast()).to_bytes().starts_with(b"'<,'>") {escaped.add(5)} else {escaped};
        let result=reovim_put_in_typebuf(text,true,true,silent,h);(*reg_hf::input()).free(escaped.cast());return result;
    }
    if name==61 || name==46 {
        let text=if name==61 {reovim_get_expr_line(h)} else {super::edit::reovim_get_last_insert_save(&raw const crate::input::edit::retired::reovim_edit_host)};
        if text.is_null() {if name==46 {h.execution_error(2);}return 0;}
        let result=reovim_put_in_typebuf(text,name==61,colon!=0,silent,h);(*reg_hf::input()).free(text.cast());return result;
    }
    let register=reovim_get_yank_register(name,0,h);if (*register).lines.is_null() {return 0;}
    let remap=if colon!=0 {-1} else {0};reovim_put_reedit_in_typebuf(silent,h);
    let mut index=(*register).count;
    while index!=0 {
        index-=1;
        if ((*register).motion==1 || index<(*register).count-1 || add_newline!=0)
            && super::buffer::reovim_ins_typebuf(c"\n".as_ptr().cast_mut().cast(),remap,0,true,silent!=0,reg_hf::buffers())==0 {return 0;}
        let mut text=(*(*register).lines.add(index)).data;let mut allocated=false;
        if colon!=0 && index>0 {
            let mut content=text;while matches!(*content,b' '|b'\t') {content=content.add(1);}
            if *content==92 || (*content==34 && *content.add(1)==92 && *content.add(2)==32) {
                text=reovim_execreg_line_continuation((*register).lines,&mut index,h);allocated=true;
            }
        }
        let escaped=crate::text_unicode::reovim_text_escape_keys(text,128,254,88,crate::options::retired::xmalloc);
        if allocated {(*reg_hf::input()).free(text.cast());}
        let result=super::buffer::reovim_ins_typebuf(escaped,remap,0,true,silent!=0,reg_hf::buffers());
        (*reg_hf::input()).free(escaped.cast());if result==0 {return 0;}
        if colon!=0 && super::buffer::reovim_ins_typebuf(c":".as_ptr().cast_mut().cast(),remap,0,true,silent!=0,reg_hf::buffers())==0 {return 0;}
    }
    *reg_hf::executing()=if name==0 {34} else {name};*reg_hf::pending_execution_end()=false;1
});

export!(reovim_do_record,(character:i32)->i32,h,{
    if *reg_hf::recording()==0 {
        if !matches!(character,48..=57|65..=90|97..=122|34) {return 0;}
        *reg_hf::recording()=character;h.show_mode();*reg_hf::recording_name()=character;
        h.recording_event(true);return 1;
    }
    use crate::value::expression::evaluator::parser::{SavedEvent,reovim_get_v_event,reovim_restore_v_event};
    let evaluator=crate::input::state::state_hf::evaluator();
    let mut saved:SavedEvent=core::mem::zeroed();let event=reovim_get_v_event(evaluator,&mut saved);
    let text=super::buffer::reovim_get_recorded(reg_hf::buffers());
    if !text.is_null() {
        crate::text_unicode::reovim_text_unescape_keys(text,128,254,88);
        crate::value::reovim_tv_dict_add_str_len(reg_hf::values(),event,c"regcontents".as_ptr().cast(),11,text,-1);
    }
    let register_name=[*reg_hf::recording_name() as u8,0];
    crate::value::reovim_tv_dict_add_str_len(reg_hf::values(),event,c"regname".as_ptr().cast(),7,register_name.as_ptr(),-1);
    crate::value::reovim_tv_dict_set_keys_readonly(reg_hf::values(),event);
    h.recording_event(false);reovim_restore_v_event(evaluator,event,&mut saved);
    *reg_hf::recorded()= *reg_hf::recording();*reg_hf::recording()=0;
    if *reg_hf::command_height()==0 || h.ui_messages() {h.show_mode();} else {h.clear_recording_message();}
    if text.is_null() {return 0;}
    let previous= *reg_hf::previous();let result=reovim_stuff_yank(*reg_hf::recording_name(),text,h);
    *reg_hf::previous()=previous;result
});

export!(reovim_get_spec_reg,(name:i32,output:*mut *mut u8,allocated:*mut bool,error:bool)->bool,h,{
    *output=ptr::null_mut();*allocated=false;
    match name {
        37=>{if error {h.check_filename();}*output= *(*reg_hf::current_buffer()).cast::<u8>().add(FILENAME_OFFSET).cast::<*mut u8>();}
        35=>*output=h.alternate_filename(error),
        61=>{*output=reovim_get_expr_line(h);*allocated=true;}
        58=>{if (*reg_hf::last_command()).is_null() && error {h.execution_error(1);}*output= *reg_hf::last_command();}
        47=>{if retired::last_search_pat().is_null() && error {h.execution_error(3);}*output=retired::last_search_pat();}
        46=>{*output=super::edit::reovim_get_last_insert_save(&raw const crate::input::edit::retired::reovim_edit_host);*allocated=true;if (*output).is_null() && error {h.execution_error(2);}}
        6|16=>{
            if !error {return false;}
            *output=retired::file_name_at_cursor(1|4|if name==16 {2} else {0},1,ptr::null_mut());*allocated=true;
        }
        23|1=>{
            if !error {return false;}
            let length=h.cursor_identifier(output,if name==23 {1|2} else {2},ptr::null_mut());
            *output=if length!=0 {duplicate(h,*output,length)} else {ptr::null_mut()};*allocated=true;
        }
        12=>{if !error {return false;}*output=h.cursor_line();}
        95=>*output=c"".as_ptr().cast_mut().cast(),
        _=>return false,
    }
    true
});

export!(reovim_cmdline_paste_reg,(name:i32,literal:bool,remove_newline:bool)->bool,h,{
    let literal=literal || matches!(name,42|43|48..=57|65..=90|97..=122);
    let register=reovim_get_yank_register(name,0,h);if (*register).lines.is_null() {return false;}
    let mut index=0;
    while index<(*register).count {
        crate::completion::reovim_cmdline_paste_str((*(*register).lines.add(index)).data,literal,reg_hf::options());
        if index<(*register).count-1 && !remove_newline {
            crate::completion::reovim_cmdline_paste_str(c"\r".as_ptr().cast(),literal,reg_hf::options());
        }
        super::os::reovim_os_breakcheck(super::reader::rh_hf::os());if *crate::input::input_hf::interrupted() {return false;}index+=1;
    }
    true
});
export!(reovim_insert_reg,(name:i32,register:*mut YankRegister,literal:bool)->i32,h,{
    let literal=literal || matches!(name,42|43|48..=57|65..=90|97..=122);
    super::os::reovim_os_breakcheck(super::reader::rh_hf::os());if *crate::input::input_hf::interrupted() {return 0;}
    if name!=0 && !reovim_valid_yank_reg(name,false,h) {return 0;}
    if name==46 {return super::edit::text::reovim_stuff_inserted(0,1,1,(&raw const crate::input::edit::retired::reovim_insert_text_host));}
    let mut text=ptr::null_mut();let mut allocated=false;
    if reovim_get_spec_reg(name,&mut text,&mut allocated,true,h) {
        if text.is_null() {return 0;}
        super::buffer::reovim_stuffescaped(text,literal,reg_hf::buffers());
        if allocated {(*reg_hf::input()).free(text.cast());}return 1;
    }
    let register=if register.is_null() {reovim_get_yank_register(name,0,h)} else {register};
    if (*register).lines.is_null() {return 0;}
    let mut index=0;
    while index<(*register).count {
        if name==45 && (*register).motion==0 {
            let mut direction= -1;
            if *(*reg_hf::options()).state() & 0x100!=0 {
                if h.save_cursor()==0 {return 0;}
                h.delete_characters(h.character_count((*(*register).lines).data),1);
                let position= *(*reg_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
                if super::edit::motion::reovim_oneright(&raw const crate::input::edit::retired::reovim_insert_motion_host)==0 {direction=1;}
                *(*reg_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>()=position;
            }
            super::buffer::reovim_AppendCharToRedobuff(18,reg_hf::buffers());
            super::buffer::reovim_AppendCharToRedobuff(name,reg_hf::buffers());
            put::reovim_do_put(name,ptr::null_mut(),direction,1,2,reg_hf::put_host());
        } else {
            super::buffer::reovim_stuffescaped((*(*register).lines.add(index)).data,literal,reg_hf::buffers());
            if (*register).motion==1 || index<(*register).count-1 {super::buffer::reovim_stuffcharReadbuff(10,reg_hf::buffers());}
        }
        index+=1;
    }
    1
});
export!(reovim_yank_copy_line,(register:*mut YankRegister,block:*mut BlockDefinition,index:usize,exclude_spaces:bool)->(),h,{
    if exclude_spaces {(*block).end_spaces=0;}
    let length=(*block).start_spaces+(*block).end_spaces+(*block).text_length;debug_assert!(length>=0);
    let output=(*reg_hf::input()).allocate(length as usize+1).cast::<u8>();
    (*(*register).lines.add(index)).data=output;
    ptr::write_bytes(output,32,(*block).start_spaces as usize);
    let content=output.add((*block).start_spaces as usize);
    ptr::copy((*block).text,content,(*block).text_length as usize);
    let mut end=content.add((*block).text_length as usize);
    ptr::write_bytes(end,32,(*block).end_spaces as usize);end=end.add((*block).end_spaces as usize);
    if exclude_spaces {
        let mut remaining=(*block).text_length+(*block).end_spaces;
        while remaining>0 && matches!(*(*block).text.add(remaining as usize-1),b' '|b'\t') {
            remaining-=crate::value::mbyte::reovim_utf_head_off((*block).text,(*block).text.add(remaining as usize-1),(*reg_hf::options()).mbyte())+1;
            end=end.sub(1);
        }
    }
    *end=0;(*(*register).lines.add(index)).size=end.offset_from(output) as usize;
});
export!(reovim_dis_msg,(text:*const u8,skip_escape:bool)->(),h,{
    let mut remaining= *crate::input::input_hf::columns()-6;let mut text=text;
    let options=&*reg_hf::options();
    while *text!=0 && !(*text==27 && skip_escape && *text.add(1)==0) {
        remaining-=h.pointer_cells(text);if remaining<0 {break;}
        let length=crate::grapheme::reovim_cluster_len(text,0,false,crate::options::retired::utf8proc_grapheme_break_stateful,*options.arabic_shape()!=0 && *options.terminal_bidi()==0);
        let length=length.max(1);h.outtrans(text,length,0,false);text=text.add(length as usize);
    }
    super::os::reovim_os_breakcheck(super::reader::rh_hf::os());
});
export!(reovim_op_yank,(operator:*mut c_void,message:bool)->bool,h,{
    let name= *operator.cast::<u8>().add(OPERATOR_REGISTER_OFFSET).cast::<i32>();
    if name!=0 && !reovim_valid_yank_reg(name,true,h) {super::reader::reovim_beep_flush(super::reader::rh_hf::mapping());return false;}
    if name==95 {return true;}
    let register=reovim_get_yank_register(name,1,h);
    controller::reovim_op_yank_reg(operator.cast(),message,register,matches!(name,65..=90),reg_hf::controller());
    let name= *operator.cast::<u8>().add(OPERATOR_REGISTER_OFFSET).cast::<i32>();
    super::clipboard::reovim_clipboard_set(name,register);controller::reovim_do_autocmd_textyankpost(operator.cast(),register,reg_hf::controller());true
});

pub(crate) unsafe fn get_default_register_name() -> i32 {
    unsafe { reovim_get_default_register_name(crate::host_tables::register()) }
}

pub(crate) unsafe fn op_global_reg_iter(
    iterator: *const c_void,
    name: *mut u8,
    output: *mut YankRegister,
    unnamed: *mut bool,
) -> *const c_void {
    unsafe {
        reovim_op_global_reg_iter(
            iterator,
            name,
            output,
            unnamed,
            crate::host_tables::register(),
        )
    }
}

pub(crate) unsafe fn op_reg_get(name: i8) -> *const YankRegister {
    unsafe { reovim_op_reg_get(name, crate::host_tables::register()) }
}

pub(crate) unsafe fn op_reg_set(name: i8, value: YankRegister, unnamed: bool) -> bool {
    unsafe { reovim_op_reg_set(name, value, unnamed, crate::host_tables::register()) }
}
