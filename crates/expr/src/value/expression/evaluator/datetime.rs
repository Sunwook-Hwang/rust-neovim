//! Locale conversion and date builtin control; native code supplies stack tm storage.
#[allow(unused_imports)]
use self::datetime_funcs_retired::*;
use super::*;
use crate::value::mbyte::{self, Conversion};
const DST_OFFSET: usize = TM_ISDST;
use crate::allocation::reovim_xstrdup as duplicate;
use reovim_features::safe_facade::tv_string_or_empty;

unsafe fn setup(c: &mut Conversion, from: *mut u8, to: *mut u8) {
    // SAFETY: `c` is a valid `Conversion` storage and `from`/`to` are null or NUL-terminated encoding names.
    unsafe {
        mbyte::reovim_convert_setup_ext(c, from, true, to, true);
    }
}

unsafe fn convert(c: &Conversion, p: *mut u8) -> *mut u8 {
    // SAFETY: `c` is an initialized `Conversion` and `p` is a NUL-terminated string.
    unsafe { mbyte::reovim_string_convert_ext(c, p, ptr::null_mut(), ptr::null_mut()) }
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
        setup(
            conv,
            *crate::startup::globals_retired::p_enc
                .get()
                .cast_const()
                .cast::<*mut u8>(),
            enc,
        );
        if conv.kind != 0 {
            format = convert(conv, format);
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
        setup(
            conv,
            enc,
            *crate::startup::globals_retired::p_enc
                .get()
                .cast_const()
                .cast::<*mut u8>(),
        );
        (*ret).data.string = if conv.kind != 0 {
            convert(conv, output.as_mut_ptr())
        } else {
            duplicate(output.as_ptr())
        };
        setup(conv, ptr::null_mut(), ptr::null_mut());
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
        setup(
            conv,
            *crate::startup::globals_retired::p_enc
                .get()
                .cast_const()
                .cast::<*mut u8>(),
            enc,
        );
        if conv.kind != 0 {
            fmt = convert(conv, fmt);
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
        setup(conv, ptr::null_mut(), ptr::null_mut());
        crate::allocation::xfree(enc.cast());
    }
}

#[path = "datetime_funcs_retired.rs"]
pub(crate) mod datetime_funcs_retired;
