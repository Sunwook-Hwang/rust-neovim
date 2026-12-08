//! Locale conversion and date builtin control; native code supplies stack tm storage.
use self::datetime_funcs_retired::{TM_ISDST, Tm};
use super::*;
use crate::value::mbyte::{self, Conversion};
use core::ffi::CStr;
const DST_OFFSET: usize = TM_ISDST;
use crate::allocation::reovim_xstrdup as duplicate;
use reovim_features::safe_facade::tv_string_or_empty;

fn setup(c: &mut Conversion, from: Option<&CStr>, to: Option<&CStr>) {
    let from_ptr = from.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let to_ptr = to.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `c` is valid `Conversion` storage and `from_ptr`/`to_ptr` are null or valid NUL-terminated encoding names.
    unsafe {
        mbyte::reovim_convert_setup_ext(c, from_ptr, true, to_ptr, true);
    }
}

fn convert(c: &Conversion, p: &CStr) -> *mut u8 {
    // SAFETY: `c` is an initialized `Conversion` and `p` is a valid NUL-terminated C string.
    unsafe {
        mbyte::reovim_string_convert_ext(
            c,
            p.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}

pub(crate) unsafe fn reovim_f_strftime(args: *mut Value, ret: *mut Value, tm: &mut Tm) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        (*ret).kind = STRING;
        let mut buffer = [0u8; 65];
        let mut format = tv_string_or_empty(args, buffer.as_mut_ptr()).cast_mut();
        let seconds = if (*args.add(1)).kind == UNKNOWN {
            datetime_funcs_retired::datetime_now()
        } else {
            crate::value::reovim_tv_get_number_chk(args.add(1), ptr::null_mut())
        };
        let local = datetime_funcs_retired::datetime_local(seconds, tm);
        if local.is_null() {
            (*ret).data.string = duplicate(crate::value::typval_retired::reovim_value_translate(
                c"(Invalid)".as_ptr().cast(),
            ));
            return;
        }
        const CONV_WORDS: usize =
            core::mem::size_of::<Conversion>().div_ceil(core::mem::size_of::<usize>());
        const _: () =
            assert!(core::mem::align_of::<Conversion>() <= core::mem::align_of::<usize>());
        let mut conv_buf = [0usize; CONV_WORDS];
        let conv = &mut *conv_buf.as_mut_ptr().cast::<Conversion>();
        let enc = mbyte::reovim_enc_locale();
        let p_enc_ptr = *crate::startup::globals_retired::p_enc
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let p_enc_cstr = (!p_enc_ptr.is_null()).then(|| CStr::from_ptr(p_enc_ptr.cast()));
        let enc_cstr = (!enc.is_null()).then(|| CStr::from_ptr(enc.cast()));
        setup(conv, p_enc_cstr, enc_cstr);
        if conv.kind != 0 {
            format = convert(conv, CStr::from_ptr(format.cast()));
        }
        let mut output = [0u8; 256];
        if format.is_null()
            || datetime_funcs_retired::reovim_datetime_format(
                output.as_mut_ptr(),
                256,
                format,
                local,
            ) == 0
        {
            output[0] = 0;
        }
        if conv.kind != 0 {
            crate::allocation::xfree(format.cast());
        }
        setup(conv, enc_cstr, p_enc_cstr);
        (*ret).data.string = if conv.kind != 0 {
            convert(conv, CStr::from_ptr(output.as_ptr().cast()))
        } else {
            duplicate(output.as_ptr())
        };
        setup(conv, None, None);
        crate::allocation::xfree(enc.cast());
    }
}

pub(crate) unsafe fn reovim_f_strptime(args: *mut Value, ret: *mut Value, tm: &mut Tm) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        tm.fill(0);
        let tm_ptr: *mut c_void = tm.as_mut_ptr().cast();
        tm_ptr.cast::<u8>().add(DST_OFFSET).cast::<i32>().write(-1);
        let mut fmtbuf = [0u8; 65];
        let mut textbuf = [0u8; 65];
        let mut fmt = tv_string_or_empty(args, fmtbuf.as_mut_ptr()).cast_mut();
        let text = tv_string_or_empty(args.add(1), textbuf.as_mut_ptr()).cast_mut();
        const CONV_WORDS: usize =
            core::mem::size_of::<Conversion>().div_ceil(core::mem::size_of::<usize>());
        const _: () =
            assert!(core::mem::align_of::<Conversion>() <= core::mem::align_of::<usize>());
        let mut conv_buf = [0usize; CONV_WORDS];
        let conv = &mut *conv_buf.as_mut_ptr().cast::<Conversion>();
        let enc = mbyte::reovim_enc_locale();
        let p_enc_ptr = *crate::startup::globals_retired::p_enc
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let p_enc_cstr = (!p_enc_ptr.is_null()).then(|| CStr::from_ptr(p_enc_ptr.cast()));
        let enc_cstr = (!enc.is_null()).then(|| CStr::from_ptr(enc.cast()));
        setup(conv, p_enc_cstr, enc_cstr);
        if conv.kind != 0 {
            fmt = convert(conv, CStr::from_ptr(fmt.cast()));
        }
        if fmt.is_null()
            || datetime_funcs_retired::reovim_datetime_parse(text, fmt, tm_ptr).is_null()
        {
            (*ret).data.number = 0;
        } else {
            let epoch = datetime_funcs_retired::reovim_datetime_epoch(tm_ptr);
            (*ret).data.number = if epoch == -1 { 0 } else { epoch };
        }
        if conv.kind != 0 {
            crate::allocation::xfree(fmt.cast());
        }
        setup(conv, None, None);
        crate::allocation::xfree(enc.cast());
    }
}

#[path = "datetime_funcs_retired.rs"]
pub(crate) mod datetime_funcs_retired;
