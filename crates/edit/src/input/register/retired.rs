//! Retired `register.c` (REOVIM_RUST_CORE): its 40 C entry points, the three host tables
//! (`reovim_register_host`, `reovim_register_controller_host`, `reovim_register_put_host`),
//! the file-scope register state they pointed at (`y_regs`, `y_previous`, `expr_line`,
//! `execreg_lastc`, ...), the C string literals and the `static` plural callback now live
//! here. Every scalar host field is the value of the original C initializer and every pointer
//! names the same object or function (checked by `tests/input_retired_register_verify.py`).
#![allow(non_upper_case_globals)]
use super::{SpecialRegister, YankRegister, controller, put};
use crate::{decoration::ApiString, input::buffer::OperatorArguments};
use core::{
    ffi::{CStr, c_char, c_void},
    ptr, slice,
};
use reovim_base::{
    registers::{self, Slot},
    yank_register::RegisterLine,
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
type Register = *mut YankRegister;

entry!(safe "get_unname_register",entry_get_unname_register,()->i32,
    registers::previous().map_or(-1,|slot| slot.index() as i32));
entry!(safe "get_y_register",entry_get_y_register,(reg:i32)->Register,
    usize::try_from(reg).ok().and_then(Slot::at).map_or(ptr::null_mut(),registers::address));
entry!(safe "get_y_previous",entry_get_y_previous,()->Register,
    registers::previous().map_or(ptr::null_mut(),registers::address));
entry!(safe "get_expr_register",entry_get_expr_register,()->i32,super::reovim_get_expr_register());

/// # Safety
/// `new_line` is null or an `xmalloc`-allocated NUL-terminated C string handed over for release.
#[unsafe(export_name = "set_expr_line")]
pub unsafe extern "C-unwind" fn entry_set_expr_line(new_line: *mut u8) {
    let line = (!new_line.is_null()).then(|| {
        // SAFETY: Caller hands over an `xmalloc`-allocated NUL-terminated string.
        unsafe { RegisterLine::from_raw(new_line, CStr::from_ptr(new_line.cast()).count_bytes()) }
    });
    super::set_expression(line.as_ref().map(RegisterLine::as_bytes));
}

entry!(safe "get_expr_line",entry_get_expr_line,()->*mut u8,
    super::expression_result().map_or(ptr::null_mut(),RegisterLine::into_raw));
entry!(safe "get_expr_line_src",entry_get_expr_line_src,()->*mut u8,
    super::expression_source().map_or(ptr::null_mut(),RegisterLine::into_raw));
entry!(safe "valid_yank_reg",entry_valid_yank_reg,(regname:i32,writing:bool)->bool,
    super::reovim_valid_yank_reg(regname,writing));
entry!(safe "get_default_register_name",entry_get_default_register_name,()->i32,
    super::reovim_get_default_register_name());

/// # Safety
/// `regs` points to an array of `Slot::OWN` initialized `YankRegister`s, `iter` is null or a
/// pointer within `regs`, and `reg` is writable.
#[unsafe(export_name = "op_reg_iter")]
pub unsafe extern "C-unwind" fn entry_op_reg_iter(
    iter: *const c_void,
    regs: *const YankRegister,
    name: &mut u8,
    reg: Register,
    is_unnamed: &mut bool,
) -> *const c_void {
    *name = 0;
    // SAFETY: Caller provides a `Slot::OWN`-element register array, valid iterator, and writable `reg`.
    unsafe {
        let from = if iter.is_null() {
            0
        } else {
            iter.cast::<YankRegister>().offset_from(regs) as usize
        };
        let all = slice::from_raw_parts(regs, Slot::OWN);
        let next = |from: usize| (from..Slot::OWN).find(|&index| !all[index].is_empty());
        let Some(slot) = next(from).and_then(Slot::at) else {
            return ptr::null();
        };
        let found = &raw const all[slot.index()];
        *name = slot.name();
        ptr::copy_nonoverlapping(found, reg, 1);
        *is_unnamed =
            registers::previous().is_some_and(|slot| ptr::eq(registers::address(slot), found));
        next(slot.index() + 1).map_or(ptr::null(), |index| regs.add(index).cast())
    }
}

/// The iterator is the number of the next register: the table is not one array.
///
/// # Safety
/// `reg` is writable for a shallow `YankRegister` copy.
#[unsafe(export_name = "op_global_reg_iter")]
pub unsafe extern "C-unwind" fn entry_op_global_reg_iter(
    iter: *const c_void,
    name: &mut u8,
    reg: Register,
    is_unnamed: &mut bool,
) -> *const c_void {
    *name = 0;
    let Some(slot) = super::next_filled(iter.addr()) else {
        return ptr::null();
    };
    *name = slot.name();
    // SAFETY: Caller provides a writable `YankRegister` destination for a shallow snapshot.
    unsafe {
        ptr::copy_nonoverlapping(registers::address(slot), reg, 1);
    }
    *is_unnamed = registers::previous() == Some(slot);
    super::next_filled(slot.index() + 1)
        .map_or(ptr::null(), |slot| ptr::without_provenance(slot.index()))
}

entry!(safe "op_reg_amount",entry_op_reg_amount,()->usize,super::filled_count());
entry!(safe "op_reg_get",entry_op_reg_get,(name:c_char)->*const YankRegister,
    Slot::of_name(i32::from(name)).map_or(ptr::null(),|slot| registers::address(slot).cast_const()));
entry!(safe "op_reg_set_previous",entry_op_reg_set_previous,(name:c_char)->bool,
    super::set_previous_by_name(name as i8));
entry!(safe "update_yankreg_width",entry_update_yankreg_width,(reg:&mut YankRegister)->(),
    super::widen_block(reg));
entry!(safe "get_yank_register",entry_get_yank_register,(regname:i32,mode:i32)->Register,
    registers::address(super::yank_register(regname,mode)));
entry!(safe "yank_register_mline",entry_yank_register_mline,(regname:i32,reg:&mut Register)->bool,{
    *reg=ptr::null_mut();
    if (regname!=0 && !super::reovim_valid_yank_reg(regname,false)) || regname==95 {return false;}
    let slot=super::yank_register(regname,0);
    *reg=registers::address(slot);
    registers::get(slot).motion==1
});
entry!(safe "copy_register",entry_copy_register,(name:i32)->Register,{
    let copy=YankRegister::clone(&registers::get(super::yank_register(name,0)));
    // SAFETY: the allocation has the size of a register; C frees it with `free_register` and `xfree`.
    unsafe {
        let place=crate::input::allocate(size_of::<YankRegister>()).cast::<YankRegister>();
        place.write(copy);
        place
    }
});
entry!(safe "do_record",entry_do_record,(c:i32)->i32,i32::from(super::do_record(c)));
entry!(safe "do_execreg",entry_do_execreg,(regname:i32,colon:i32,addcr:i32,silent:i32)->i32,
    i32::from(super::do_execreg(regname,colon!=0,addcr!=0,silent!=0)));
entry!(safe "insert_reg",entry_insert_reg,(regname:i32,reg:Option<&YankRegister>,literally_arg:bool)->i32,
    i32::from(super::insert_reg(regname,reg,literally_arg)));
entry!(safe "get_spec_reg",entry_get_spec_reg,(regname:i32,argp:&mut *mut u8,allocated:&mut bool,errmsg:bool)->bool,{
    let text=match super::special_register(regname,errmsg) {
        SpecialRegister::Text(text)=>text.into_raw(),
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
entry!(safe "free_register",entry_free_register,(reg:Option<&mut YankRegister>)->(),
    if let Some(reg)=reg {reg.clear();});
entry!(safe "op_yank_reg",entry_op_yank_reg,(oap:&mut OperatorArguments,message:bool,reg:&mut YankRegister,append:bool)->(),
    controller::op_yank_into(oap,message,reg,append));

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

entry!(safe "do_autocmd_textyankpost",entry_do_autocmd_textyankpost,(oap:&OperatorArguments,reg:&YankRegister)->(),
    controller::do_autocmd_textyankpost(oap,reg));
entry!(safe "op_yank",entry_op_yank,(oap:&mut OperatorArguments,message:bool)->bool,
    super::op_yank(oap,message));
entry!(safe "do_put",entry_do_put,(regname:i32,reg:Option<&YankRegister>,dir:i32,count:i32,flags:i32)->(),
    put::do_put(regname,reg,dir,count,flags));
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

/// C fills in the lines afterwards, so the old fields are overwritten and not freed.
///
/// # Safety
/// `reg` is writable and `regtype` borrows `regtype.size` readable bytes when non-empty.
#[unsafe(export_name = "prepare_yankreg_from_object")]
pub unsafe extern "C-unwind" fn entry_prepare_yankreg_from_object(
    reg: Register,
    regtype: ApiString,
    _lines: usize,
) -> bool {
    // SAFETY: Caller provides a valid `ApiString` and writable `reg` slot.
    unsafe {
        let bytes = if regtype.size == 0 || regtype.data.is_null() {
            &[]
        } else {
            slice::from_raw_parts(regtype.data, regtype.size)
        };
        let register = super::prepare_register(bytes);
        let valid = register.is_some();
        if let Some(register) = register {
            reg.write(register);
        }
        valid
    }
}

entry!(safe "finish_yankreg_from_object",entry_finish_yankreg_from_object,(reg:&mut YankRegister,clipboard_adjust:bool)->(),
    super::finish_register(reg,clipboard_adjust));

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
