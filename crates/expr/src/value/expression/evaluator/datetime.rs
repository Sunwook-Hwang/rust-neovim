//! `strftime()` and `strptime()`, in the encoding of the locale.
use super::*;
use crate::os_time::{LocalTime, parse_local};
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use crate::value::mbyte;
use core::ffi::CStr;
use reovim_base::conversion::Conversion;
use std::borrow::Cow;

/// The conversions from 'encoding' to the encoding of the locale, and back.
fn locale_conversions() -> (Conversion, Conversion) {
    let editor = reovim_base::option_values::ENCODING.read();
    let locale = mbyte::enc_locale_bytes().unwrap_or_default();
    let between = |from, to| Conversion::new(from, to).unwrap_or_default();
    (
        between(editor.to_bytes(), &locale),
        between(&locale, editor.to_bytes()),
    )
}

/// `text` in the encoding of the locale, up to a NUL in it. `None` when it cannot be converted.
fn in_locale<'a>(to_locale: &Conversion, text: &'a CStr) -> Option<Cow<'a, CStr>> {
    if to_locale.is_none() {
        return Some(Cow::Borrowed(text));
    }
    let mut converted = to_locale.convert(text.to_bytes())?;
    converted.push(0);
    CStr::from_bytes_until_nul(&converted)
        .ok()
        .map(|text| Cow::Owned(text.to_owned()))
}

pub fn reovim_f_strftime(args: &mut [Value], ret: &mut Value) {
    let mut buffer = [0u8; 65];
    let format_cstr = safe_tv::get_string_buf(&args[0], &mut buffer).unwrap_or(c"");
    let seconds = match args.get(1) {
        Some(arg1) => safe_tv::number_or_zero(arg1),
        None => datetime_funcs_retired::datetime_now(),
    };
    let Some(local) = LocalTime::of(seconds) else {
        safe_tv::set_string_bytes(ret, b"(Invalid)");
        return;
    };
    let (to_locale, to_editor) = locale_conversions();
    let mut output = [0u8; 256];
    if let Some(format) = in_locale(&to_locale, format_cstr)
        && local.format_into(&format, &mut output) == 0
    {
        output[0] = 0;
    }
    let bytes = CStr::from_bytes_until_nul(&output).map_or(&[][..], CStr::to_bytes);
    if to_editor.is_none() {
        safe_tv::set_string_bytes(ret, bytes);
    } else if let Some(converted) = to_editor.convert(bytes) {
        safe_tv::set_string_bytes(ret, &converted);
    } else {
        ValueMut::from_value(ret).set_owned_string(ptr::null_mut());
    }
}

pub fn reovim_f_strptime(args: &mut [Value], ret: &mut Value) {
    let mut fmtbuf = [0u8; 65];
    let mut textbuf = [0u8; 65];
    let fmt_cstr = safe_tv::get_string_buf(&args[0], &mut fmtbuf).unwrap_or(c"");
    let text_cstr = safe_tv::get_string_buf(&args[1], &mut textbuf).unwrap_or(c"");
    let (to_locale, _) = locale_conversions();
    let epoch = in_locale(&to_locale, fmt_cstr)
        .and_then(|format| parse_local(text_cstr, &format))
        .unwrap_or(0);
    safe_tv::set_number(ret, epoch);
}

#[path = "datetime_funcs_retired.rs"]
pub(crate) mod datetime_funcs_retired;
