//! Locale conversion and date builtin control; native code supplies stack tm storage.
use super::*;
use crate::value::mbyte::{self, Conversion, MbyteHost};
#[repr(C)]
pub struct DateTimeHost {
    evaluator: *const EvaluatorHost,
    mbyte: *const MbyteHost,
    tm_size: usize,
    dst_offset: usize,
    now: unsafe extern "C" fn() -> i64,
    local: unsafe extern "C" fn(i64, *mut c_void) -> *mut c_void,
    format: unsafe extern "C" fn(*mut u8, usize, *const u8, *const c_void) -> usize,
    parse: unsafe extern "C" fn(*const u8, *const u8, *mut c_void) -> *mut u8,
    epoch: unsafe extern "C" fn(*mut c_void) -> i64,
}
unsafe fn values(h: &DateTimeHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn string(h: &DateTimeHost, tv: *const Value, buf: *mut u8) -> *mut u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(h), tv, buf);
        if p.is_null() {
            values(h).empty.cast_mut()
        } else {
            p.cast_mut()
        }
    }
}
unsafe fn duplicate(h: &DateTimeHost, p: *const u8) -> *mut u8 {
    unsafe {
        let n = garray::string_len(p);
        let out = (values(h).malloc)(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(p, out, n + 1);
        out
    }
}
unsafe fn setup(h: &DateTimeHost, c: *mut Conversion, from: *mut u8, to: *mut u8) {
    unsafe {
        mbyte::reovim_convert_setup_ext(c, from, true, to, true, h.mbyte);
    }
}
unsafe fn convert(h: &DateTimeHost, c: *const Conversion, p: *mut u8) -> *mut u8 {
    unsafe { mbyte::reovim_string_convert_ext(c, p, ptr::null_mut(), ptr::null_mut(), h.mbyte) }
}
/// # Safety
/// tm points to native aligned stack storage of tm_size bytes; values follow builtin ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_f_strftime(
    host: *const DateTimeHost,
    args: *mut Value,
    ret: *mut Value,
    tm: *mut c_void,
) {
    unsafe {
        let h = &*host;
        let v = values(h);
        (*ret).kind = STRING;
        let mut buffer = [0u8; 65];
        let mut format = string(h, args, buffer.as_mut_ptr());
        let seconds = if (*args.add(1)).kind == UNKNOWN {
            (h.now)()
        } else {
            crate::value::reovim_tv_get_number_chk(v, args.add(1), ptr::null_mut())
        };
        let local = (h.local)(seconds, tm);
        if local.is_null() {
            (*ret).data.string = duplicate(h, (v.translate_text)(c"(Invalid)".as_ptr().cast()));
            return;
        }
        let mut conv = core::mem::MaybeUninit::<Conversion>::uninit();
        ptr::addr_of_mut!((*conv.as_mut_ptr()).kind).write(0);
        let enc = mbyte::reovim_enc_locale(h.mbyte);
        setup(h, conv.as_mut_ptr(), *(*h.mbyte).internal_encoding, enc);
        if (*conv.as_ptr()).kind != 0 {
            format = convert(h, conv.as_ptr(), format);
        }
        let mut output = [0u8; 256];
        if format.is_null() || (h.format)(output.as_mut_ptr(), 256, format, local) == 0 {
            output[0] = 0;
        }
        if (*conv.as_ptr()).kind != 0 {
            (v.free)(format.cast());
        }
        setup(h, conv.as_mut_ptr(), enc, *(*h.mbyte).internal_encoding);
        (*ret).data.string = if (*conv.as_ptr()).kind != 0 {
            convert(h, conv.as_ptr(), output.as_mut_ptr())
        } else {
            duplicate(h, output.as_ptr())
        };
        setup(h, conv.as_mut_ptr(), ptr::null_mut(), ptr::null_mut());
        (v.free)(enc.cast());
    }
}
/// # Safety
/// tm points to native aligned stack storage of tm_size bytes; values follow builtin ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_f_strptime(
    host: *const DateTimeHost,
    args: *mut Value,
    ret: *mut Value,
    tm: *mut c_void,
) {
    unsafe {
        let h = &*host;
        let v = values(h);
        ptr::write_bytes(tm.cast::<u8>(), 0, h.tm_size);
        tm.cast::<u8>().add(h.dst_offset).cast::<i32>().write(-1);
        let mut fmtbuf = [0u8; 65];
        let mut textbuf = [0u8; 65];
        let mut fmt = string(h, args, fmtbuf.as_mut_ptr());
        let text = string(h, args.add(1), textbuf.as_mut_ptr());
        let mut conv = core::mem::MaybeUninit::<Conversion>::zeroed();
        let enc = mbyte::reovim_enc_locale(h.mbyte);
        setup(h, conv.as_mut_ptr(), *(*h.mbyte).internal_encoding, enc);
        if (*conv.as_ptr()).kind != 0 {
            fmt = convert(h, conv.as_ptr(), fmt);
        }
        if fmt.is_null() || (h.parse)(text, fmt, tm).is_null() {
            (*ret).data.number = 0;
        } else {
            let epoch = (h.epoch)(tm);
            (*ret).data.number = if epoch == -1 { 0 } else { epoch };
        }
        if (*conv.as_ptr()).kind != 0 {
            (v.free)(fmt.cast());
        }
        setup(h, conv.as_mut_ptr(), ptr::null_mut(), ptr::null_mut());
        (v.free)(enc.cast());
    }
}
crate::foundations::layout!(
    reovim_datetime_layout,
    DateTimeHost {
        evaluator,
        mbyte,
        tm_size,
        dst_offset,
        now,
        local,
        format,
        parse,
        epoch
    }
);

#[path = "datetime_funcs_retired.rs"]
pub(crate) mod datetime_funcs_retired;
