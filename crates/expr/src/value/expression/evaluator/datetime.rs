//! Locale conversion and date builtin control; native code supplies stack tm storage.
use self::datetime_funcs_retired::{TM_ISDST, Tm};
use super::*;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use crate::value::mbyte::{self, Conversion};
use core::ffi::CStr;
const DST_OFFSET: usize = TM_ISDST;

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

fn with_locale_conversion<R>(
    f: impl FnOnce(&mut Conversion, Option<&CStr>, Option<&CStr>) -> R,
) -> R {
    const CONV_WORDS: usize =
        core::mem::size_of::<Conversion>().div_ceil(core::mem::size_of::<usize>());
    const _: () = assert!(core::mem::align_of::<Conversion>() <= core::mem::align_of::<usize>());
    let mut conv_buf = [0usize; CONV_WORDS];
    let enc = mbyte::reovim_enc_locale();
    // SAFETY: `conv_buf` provides aligned zeroed storage for `Conversion`; `p_enc` and `enc` are null or valid NUL-terminated C strings.
    unsafe {
        let conv = &mut *conv_buf.as_mut_ptr().cast::<Conversion>();
        let p_enc_ptr = *crate::startup::globals_retired::p_enc
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let p_enc_cstr = (!p_enc_ptr.is_null()).then(|| CStr::from_ptr(p_enc_ptr.cast()));
        let enc_cstr = (!enc.is_null()).then(|| CStr::from_ptr(enc.cast()));
        setup(conv, p_enc_cstr, enc_cstr);
        let result = f(conv, enc_cstr, p_enc_cstr);
        setup(conv, None, None);
        crate::allocation::xfree(enc.cast());
        result
    }
}

pub(crate) fn reovim_f_strftime(args: &mut [Value], ret: &mut Value, tm: &mut Tm) {
    let mut buffer = [0u8; 65];
    let format_cstr = safe_tv::get_string_buf(&args[0], &mut buffer).unwrap_or(c"");
    let seconds = match args.get(1) {
        Some(arg1) => safe_tv::number_or_zero(arg1),
        None => datetime_funcs_retired::datetime_now(),
    };
    let local = datetime_funcs_retired::datetime_local(seconds, tm);
    if local.is_null() {
        safe_tv::set_string_bytes(ret, b"(Invalid)");
        return;
    }
    enum StrftimeOut {
        Owned(*mut u8),
        Bytes(Vec<u8>),
    }
    let converted_out = with_locale_conversion(|conv, enc_cstr, p_enc_cstr| {
        let mut output = [0u8; 256];
        // SAFETY: `format_cstr` is a valid `CStr`, `local` is a valid `struct tm` pointer, and `output` has 256 writable bytes.
        unsafe {
            let format = if conv.kind != 0 {
                convert(conv, format_cstr)
            } else {
                format_cstr.as_ptr().cast_mut().cast()
            };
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
        }
        setup(conv, enc_cstr, p_enc_cstr);
        if conv.kind != 0 {
            let out_cstr = CStr::from_bytes_until_nul(&output).unwrap_or(c"");
            StrftimeOut::Owned(convert(conv, out_cstr))
        } else {
            let bytes = CStr::from_bytes_until_nul(&output).map_or(&[][..], CStr::to_bytes);
            StrftimeOut::Bytes(bytes.to_vec())
        }
    });
    match converted_out {
        StrftimeOut::Owned(owned_ptr) => ValueMut::from_value(ret).set_owned_string(owned_ptr),
        StrftimeOut::Bytes(bytes) => safe_tv::set_string_bytes(ret, &bytes),
    }
}

pub(crate) fn reovim_f_strptime(args: &mut [Value], ret: &mut Value, tm: &mut Tm) {
    tm.fill(0);
    let mut fmtbuf = [0u8; 65];
    let mut textbuf = [0u8; 65];
    let fmt_cstr = safe_tv::get_string_buf(&args[0], &mut fmtbuf).unwrap_or(c"");
    let text_cstr = safe_tv::get_string_buf(&args[1], &mut textbuf).unwrap_or(c"");
    let epoch = with_locale_conversion(|conv, _, _| {
        let tm_ptr: *mut c_void = tm.as_mut_ptr().cast();
        // SAFETY: `tm_ptr` points to 56-byte `struct tm` storage (`DST_OFFSET` in bounds); `fmt_cstr`/`text_cstr` are valid `CStr`s.
        unsafe {
            tm_ptr.cast::<u8>().add(DST_OFFSET).cast::<i32>().write(-1);
            let fmt = if conv.kind != 0 {
                convert(conv, fmt_cstr)
            } else {
                fmt_cstr.as_ptr().cast_mut().cast()
            };
            let result = if fmt.is_null()
                || datetime_funcs_retired::reovim_datetime_parse(
                    text_cstr.as_ptr().cast_mut().cast(),
                    fmt,
                    tm_ptr,
                )
                .is_null()
            {
                0
            } else {
                let epoch = datetime_funcs_retired::reovim_datetime_epoch(tm_ptr);
                if epoch == -1 { 0 } else { epoch }
            };
            if conv.kind != 0 {
                crate::allocation::xfree(fmt.cast());
            }
            result
        }
    });
    safe_tv::set_number(ret, epoch);
}

#[path = "datetime_funcs_retired.rs"]
pub(crate) mod datetime_funcs_retired;
