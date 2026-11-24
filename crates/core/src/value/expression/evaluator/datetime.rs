//! Locale conversion and date builtin control; native code supplies stack tm storage.
#[allow(unused_imports)]
use self::datetime_funcs_retired::*;
use super::*;
use crate::value::mbyte::{self, Conversion, MbyteHost};
const MBYTE: *const MbyteHost = &raw const reovim_mbyte_host;
const HOST_TM_SIZE: usize = TM_SIZE;
const DST_OFFSET: usize = TM_ISDST;
unsafe fn values() -> &'static ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
unsafe fn string(tv: *const Value, buf: *mut u8) -> *mut u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(), tv, buf);
        if p.is_null() {
            values().empty().cast_mut()
        } else {
            p.cast_mut()
        }
    }
}
unsafe fn duplicate(p: *const u8) -> *mut u8 {
    unsafe {
        let n = garray::string_len(p);
        let out = crate::allocation::xmalloc(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(p, out, n + 1);
        out
    }
}
unsafe fn setup(c: *mut Conversion, from: *mut u8, to: *mut u8) {
    unsafe {
        mbyte::reovim_convert_setup_ext(c, from, true, to, true, MBYTE);
    }
}
unsafe fn convert(c: *const Conversion, p: *mut u8) -> *mut u8 {
    unsafe { mbyte::reovim_string_convert_ext(c, p, ptr::null_mut(), ptr::null_mut(), MBYTE) }
}
/// # Safety
/// tm points to native aligned stack storage of tm_size bytes; values follow builtin ABI.
pub unsafe extern "C" fn reovim_f_strftime(args: *mut Value, ret: *mut Value, tm: *mut c_void) {
    unsafe {
        let v = values();
        (*ret).kind = STRING;
        let mut buffer = [0u8; 65];
        let mut format = string(args, buffer.as_mut_ptr());
        let seconds = if (*args.add(1)).kind == UNKNOWN {
            datetime_funcs_retired::reovim_datetime_now()
        } else {
            crate::value::reovim_tv_get_number_chk(v, args.add(1), ptr::null_mut())
        };
        let local = datetime_funcs_retired::reovim_datetime_local(seconds, tm);
        if local.is_null() {
            (*ret).data.string = duplicate(crate::value::typval_retired::reovim_value_translate(
                c"(Invalid)".as_ptr().cast(),
            ));
            return;
        }
        let mut conv = core::mem::MaybeUninit::<Conversion>::uninit();
        ptr::addr_of_mut!((*conv.as_mut_ptr()).kind).write(0);
        let enc = mbyte::reovim_enc_locale(MBYTE);
        setup(
            conv.as_mut_ptr(),
            *(&raw const crate::startup::globals_retired::p_enc).cast::<*mut u8>(),
            enc,
        );
        if (*conv.as_ptr()).kind != 0 {
            format = convert(conv.as_ptr(), format);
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
        if (*conv.as_ptr()).kind != 0 {
            crate::allocation::xfree(format.cast());
        }
        setup(
            conv.as_mut_ptr(),
            enc,
            *(&raw const crate::startup::globals_retired::p_enc).cast::<*mut u8>(),
        );
        (*ret).data.string = if (*conv.as_ptr()).kind != 0 {
            convert(conv.as_ptr(), output.as_mut_ptr())
        } else {
            duplicate(output.as_ptr())
        };
        setup(conv.as_mut_ptr(), ptr::null_mut(), ptr::null_mut());
        crate::allocation::xfree(enc.cast());
    }
}
/// # Safety
/// tm points to native aligned stack storage of tm_size bytes; values follow builtin ABI.
pub unsafe extern "C" fn reovim_f_strptime(args: *mut Value, ret: *mut Value, tm: *mut c_void) {
    unsafe {
        let _v = values();
        ptr::write_bytes(tm.cast::<u8>(), 0, HOST_TM_SIZE);
        tm.cast::<u8>().add(DST_OFFSET).cast::<i32>().write(-1);
        let mut fmtbuf = [0u8; 65];
        let mut textbuf = [0u8; 65];
        let mut fmt = string(args, fmtbuf.as_mut_ptr());
        let text = string(args.add(1), textbuf.as_mut_ptr());
        let mut conv = core::mem::MaybeUninit::<Conversion>::zeroed();
        let enc = mbyte::reovim_enc_locale(MBYTE);
        setup(
            conv.as_mut_ptr(),
            *(&raw const crate::startup::globals_retired::p_enc).cast::<*mut u8>(),
            enc,
        );
        if (*conv.as_ptr()).kind != 0 {
            fmt = convert(conv.as_ptr(), fmt);
        }
        if fmt.is_null() || datetime_funcs_retired::reovim_datetime_parse(text, fmt, tm).is_null() {
            (*ret).data.number = 0;
        } else {
            let epoch = datetime_funcs_retired::reovim_datetime_epoch(tm);
            (*ret).data.number = if epoch == -1 { 0 } else { epoch };
        }
        if (*conv.as_ptr()).kind != 0 {
            crate::allocation::xfree(fmt.cast());
        }
        setup(conv.as_mut_ptr(), ptr::null_mut(), ptr::null_mut());
        crate::allocation::xfree(enc.cast());
    }
}

#[path = "datetime_funcs_retired.rs"]
pub(crate) mod datetime_funcs_retired;
