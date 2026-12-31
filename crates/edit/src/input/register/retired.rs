//! Retired `register.c` (REOVIM_RUST_CORE): its 40 C entry points, the three host tables
//! (`reovim_register_host`, `reovim_register_controller_host`, `reovim_register_put_host`),
//! the file-scope register state they pointed at (`y_regs`, `y_previous`, `expr_line`,
//! `execreg_lastc`, ...), the C string literals and the `static` plural callback now live
//! here. Every scalar host field is the value of the original C initializer and every pointer
//! names the same object or function (checked by `tests/input_retired_register_verify.py`).
#![allow(non_upper_case_globals)]
use super::{SpecialRegister, controller, put};
use crate::{decoration::ApiString, input::buffer::OperatorArguments};
use core::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
    ptr, slice,
};
use reovim_base::{
    c_memory::{CArray, CText},
    c_register::{CRegister, LentRegister},
    registers::{self, Slot},
};

// Rust definitions of the C symbols this module calls (formerly `extern` declarations).
pub(super) use crate::paths::file_search::file_name_at_cursor;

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

/// The four yank messages of `op_yank_reg` (`register.c`).
pub(crate) const YANK_FORMATS: [&core::ffi::CStr; 4] = [
    c"block of %lld line yanked%s",
    c"block of %lld lines yanked%s",
    c"%lld line yanked%s",
    c"%lld lines yanked%s",
];

/// `NGETTEXT(one, many, count)` without libintl (`HAVE_WORKING_LIBINTL` is unset).
pub(super) fn reovim_register_plural<'a>(
    one: &'a core::ffi::CStr,
    many: &'a core::ffi::CStr,
    count: usize,
) -> &'a core::ffi::CStr {
    if count == 1 { one } else { many }
}

// C entry points of the retired file.
macro_rules! entry {
    (safe $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// Retains the C entry point of the retired `register.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub extern "C-unwind" fn $name($($arg:$ty),*)->$ret{$body}
    };
}
type Register = *mut CRegister;

/// The address of a register, which C may keep.
fn address(slot: Slot) -> Register {
    registers::record(slot).as_ptr()
}

entry!(safe "get_unname_register",entry_get_unname_register,()->i32,
    registers::previous().map_or(-1,|slot| slot.index() as i32));
entry!(safe "get_y_register",entry_get_y_register,(reg:i32)->Register,
    usize::try_from(reg).ok().and_then(Slot::at).map_or(ptr::null_mut(),address));
entry!(safe "get_y_previous",entry_get_y_previous,()->Register,
    registers::previous().map_or(ptr::null_mut(),address));
entry!(safe "get_expr_register",entry_get_expr_register,()->i32,super::reovim_get_expr_register());

entry!(safe "set_expr_line",entry_set_expr_line,(new_line:Option<CText>)->(),
    super::set_expression(new_line.as_deref().map(CStr::to_bytes)));

entry!(safe "get_expr_line",entry_get_expr_line,()->*mut u8,
    super::expression_result().map_or(ptr::null_mut(),|text| text.to_c()));
entry!(safe "get_expr_line_src",entry_get_expr_line_src,()->*mut u8,
    super::expression_source().map_or(ptr::null_mut(),|text| text.to_c()));
entry!(safe "valid_yank_reg",entry_valid_yank_reg,(regname:i32,writing:bool)->bool,
    super::reovim_valid_yank_reg(regname,writing));
entry!(safe "get_default_register_name",entry_get_default_register_name,()->i32,
    super::reovim_get_default_register_name());

/// C `op_reg_iter()`: goes on at `iter`, a register of `regs`, and returns the next one.
#[unsafe(export_name = "op_reg_iter")]
pub extern "C-unwind" fn entry_op_reg_iter(
    iter: *const c_void,
    regs: &[Cell<CRegister>; Slot::OWN],
    name: &mut u8,
    reg: &mut MaybeUninit<LentRegister>,
    is_unnamed: &mut bool,
) -> *const c_void {
    *name = 0;
    let from = if iter.is_null() {
        0
    } else {
        iter.addr().wrapping_sub(regs.as_ptr().addr()) / size_of::<CRegister>()
    };
    let next = |from: usize| (from..Slot::OWN).find(|&index| !CRegister::shape(&regs[index]).empty);
    let Some(slot) = next(from).and_then(Slot::at) else {
        return ptr::null();
    };
    let found = &regs[slot.index()];
    *name = slot.name();
    reg.write(CRegister::lend(found));
    *is_unnamed = registers::slot_of(found).is_some_and(|slot| registers::previous() == Some(slot));
    next(slot.index() + 1).map_or(ptr::null(), |index| ptr::from_ref(&regs[index]).cast())
}

/// The iterator is the number of the next register: the table is not one array.
#[unsafe(export_name = "op_global_reg_iter")]
pub extern "C-unwind" fn entry_op_global_reg_iter(
    iter: *const c_void,
    name: &mut u8,
    reg: &mut MaybeUninit<LentRegister>,
    is_unnamed: &mut bool,
) -> *const c_void {
    *name = 0;
    let Some(slot) = super::next_filled(iter.addr()) else {
        return ptr::null();
    };
    *name = slot.name();
    reg.write(CRegister::lend(registers::record(slot)));
    *is_unnamed = registers::previous() == Some(slot);
    super::next_filled(slot.index() + 1)
        .map_or(ptr::null(), |slot| ptr::without_provenance(slot.index()))
}

entry!(safe "op_reg_amount",entry_op_reg_amount,()->usize,super::filled_count());
entry!(safe "op_reg_get",entry_op_reg_get,(name:c_char)->*const CRegister,
    Slot::of_name(i32::from(name)).map_or(ptr::null(),|slot| address(slot).cast_const()));
entry!(safe "op_reg_set_previous",entry_op_reg_set_previous,(name:c_char)->bool,
    super::set_previous_by_name(name as i8));
entry!(safe "update_yankreg_width",entry_update_yankreg_width,(reg:&Cell<CRegister>)->(),
    CRegister::change(reg,super::widen_block));
entry!(safe "get_yank_register",entry_get_yank_register,(regname:i32,mode:i32)->Register,{
    let slot = super::yank_register(regname,mode);
    if mode == 1 {
        reovim_base::clipboard_screens::unnamed_written();
    }
    address(slot)
});
entry!(safe "yank_register_mline",entry_yank_register_mline,(regname:i32,reg:&mut Register)->bool,{
    *reg=ptr::null_mut();
    if (regname!=0 && !super::reovim_valid_yank_reg(regname,false)) || regname==95 {return false;}
    let slot=super::yank_register(regname,0);
    *reg=address(slot);
    registers::shape(slot).motion==1
});
entry!(safe "copy_register",entry_copy_register,(name:i32)->Register,{
    let register=registers::get(super::yank_register(name,0));
    let mut copy=CRegister::from(&*register);
    if register.lines().is_empty() {copy.clear();}
    // C frees the block with `free_register` and `xfree`.
    let mut block=CArray::<CRegister>::NONE;
    block.append(1,|spare| spare.push(copy));
    block.into_raw()
});
entry!(safe "do_record",entry_do_record,(c:i32)->i32,i32::from(super::do_record(c)));
entry!(safe "do_execreg",entry_do_execreg,(regname:i32,colon:i32,addcr:i32,silent:i32)->i32,
    i32::from(super::do_execreg(regname,colon!=0,addcr!=0,silent!=0)));
entry!(safe "insert_reg",entry_insert_reg,(regname:i32,reg:Option<&Cell<CRegister>>,literally_arg:bool)->i32,
    i32::from(super::insert_reg(regname,reg.map(CRegister::read).as_ref(),literally_arg)));
entry!(safe "get_spec_reg",entry_get_spec_reg,(regname:i32,argp:&mut *mut u8,allocated:&mut bool,errmsg:bool)->bool,{
    let text=match super::special_register(regname,errmsg) {
        SpecialRegister::Text(text)=>text.to_c(),
        SpecialRegister::Missing=>ptr::null_mut(),
        SpecialRegister::NotSpecial=>{*argp=ptr::null_mut();*allocated=false;return false;}
    };
    *argp=text;*allocated=true;
    true
});
entry!(safe "cmdline_paste_reg",entry_cmdline_paste_reg,(regname:i32,literally_arg:bool,remcr:bool)->bool,
    super::cmdline_paste_reg(regname,literally_arg,remcr));
entry!(safe "shift_delete_registers",entry_shift_delete_registers,(y_append:bool)->(),
    super::reovim_shift_delete_registers(y_append));
entry!(safe "free_register",entry_free_register,(reg:Option<&mut CRegister>)->(),
    if let Some(reg)=reg {reg.clear();});
entry!(safe "op_yank_reg",entry_op_yank_reg,(oap:&mut OperatorArguments,message:bool,reg:&Cell<CRegister>,append:bool)->(),{
    let mut register=CRegister::read(reg);
    controller::op_yank_into(oap,message,&mut register,append);
    CRegister::write(reg,&register);
});

/// # Safety
/// `buf` points to at least `buf_len` writable bytes (`buf_len > 1`).
#[unsafe(export_name = "format_reg_type")]
pub unsafe extern "C-unwind" fn entry_format_reg_type(
    reg_type: i32,
    reg_width: i32,
    buf: *mut u8,
    buf_len: usize,
) {
    debug_assert!(buf_len > 1);
    // SAFETY: Caller supplies a writable buffer of `buf_len` bytes.
    let out = unsafe { slice::from_raw_parts_mut(buf, buf_len) };
    let _ = controller::format_reg_type_into(reg_type, reg_width, out);
}

entry!(safe "do_autocmd_textyankpost",entry_do_autocmd_textyankpost,(oap:&OperatorArguments,reg:&Cell<CRegister>)->(),
    controller::do_autocmd_textyankpost(oap,&CRegister::read(reg)));
entry!(safe "op_yank",entry_op_yank,(oap:&mut OperatorArguments,message:bool)->bool,
    super::op_yank(oap,message));
entry!(safe "do_put",entry_do_put,(regname:i32,reg:Option<&Cell<CRegister>>,dir:i32,count:i32,flags:i32)->(),
    put::do_put(regname,reg.map(CRegister::read).as_ref(),dir,count,flags));
entry!(safe "get_reg_type",entry_get_reg_type,(regname:i32,reg_width:Option<&mut i32>)->i32,{
    let Some((motion,width))=super::register_type(regname) else {return -1;};
    if let (Some(width),Some(output))=(width,reg_width) {*output=width;}
    motion
});
entry!(safe "get_reg_contents",entry_get_reg_contents,(regname:i32,flags:i32)->*mut c_void,
    super::register_contents_raw(regname,flags));

/// # Safety
/// `str` points to `len` readable bytes (when `len >= 0`) or a NUL-terminated C string.
#[unsafe(export_name = "write_reg_contents")]
pub unsafe extern "C-unwind" fn entry_write_reg_contents(
    name: i32,
    str: *const u8,
    len: isize,
    must_append: i32,
) {
    // SAFETY: Same contract as `write_reg_contents_ex`.
    unsafe { entry_write_reg_contents_ex(name, str, len, must_append != 0, -1, -1) }
}

/// # Safety
/// `strings` points to a NULL-terminated array of NUL-terminated C strings.
#[unsafe(export_name = "write_reg_contents_lst")]
pub unsafe extern "C-unwind" fn entry_write_reg_contents_lst(
    name: i32,
    strings: *mut *mut u8,
    must_append: bool,
    yank_type: i32,
    block_len: i32,
) {
    // SAFETY: Caller supplies a NULL-terminated list of valid C strings.
    let texts: Vec<&[u8]> = unsafe {
        let count = (0..)
            .take_while(|&index| !(*strings.add(index)).is_null())
            .count();
        slice::from_raw_parts(strings, count)
            .iter()
            .map(|&text| CStr::from_ptr(text.cast()).to_bytes())
            .collect()
    };
    super::write_register_lines(name, &texts, must_append, yank_type, block_len);
}

/// # Safety
/// `str` points to `len` readable bytes (when `len >= 0`) or a NUL-terminated C string.
#[unsafe(export_name = "write_reg_contents_ex")]
pub unsafe extern "C-unwind" fn entry_write_reg_contents_ex(
    name: i32,
    str: *const u8,
    len: isize,
    must_append: bool,
    yank_type: i32,
    block_len: i32,
) {
    // SAFETY: Caller provides `len` readable bytes or a NUL-terminated string at `str`.
    let text = unsafe {
        let length =
            usize::try_from(len).unwrap_or_else(|_| CStr::from_ptr(str.cast()).count_bytes());
        if length == 0 || str.is_null() {
            &[]
        } else {
            slice::from_raw_parts(str, length)
        }
    };
    super::write_register(name, text, must_append, yank_type, block_len);
}

// C fills in the lines afterwards, so the old fields are overwritten and not freed.
entry!(safe "prepare_yankreg_from_object",entry_prepare_yankreg_from_object,(reg:&mut MaybeUninit<CRegister>,regtype:ApiString,_lines:usize)->bool,{
    let bytes=crate::script::api_value::string_bytes(&regtype);
    if let Some(register)=super::prepare_register(bytes) {
        reg.write(CRegister::from(&register));
        true
    } else {
        false
    }
});

entry!(safe "finish_yankreg_from_object",entry_finish_yankreg_from_object,(reg:&Cell<CRegister>,clipboard_adjust:bool)->(),
    CRegister::change(reg,|register| super::finish_register(register,clipboard_adjust)));

#[cfg(test)]
mod tests {
    use super::reovim_register_plural;

    #[test]
    fn plural_matches_ngettext_fallback() {
        let (one, many) = (c"one", c"many");
        assert_eq!(reovim_register_plural(one, many, 1), one);
        assert_eq!(reovim_register_plural(one, many, 0), many);
        assert_eq!(reovim_register_plural(one, many, 2), many);
    }
}
