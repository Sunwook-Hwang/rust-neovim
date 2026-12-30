//! `printf()` and `id()`: the values of a call as the arguments of a format string.
use super::*;
use crate::format::printf::{Arguments, format_into};
use crate::value::expression::text::{check_printf_format, printf_width_error};
use core::cell::Cell;

/// The values after the format string, without the end marker.
struct PrintfValues<'a>(&'a mut [Value]);

impl Arguments for PrintfValues<'_> {
    const REJECT_WIDE: bool = true;
    fn count(&self) -> usize {
        self.0.len()
    }
    fn missing(&mut self) {
        safe_tv::emit_error(c"E766: Insufficient arguments for printf()");
    }
    fn number(&mut self, index: usize) -> i64 {
        let (number, error) = safe_tv::get_number_checked(&self.0[index]);
        if error { 0 } else { number }
    }
    fn float(&mut self, index: usize) -> f64 {
        let value = &self.0[index];
        if let Some(float) = safe_tv::as_float(value) {
            float
        } else if value.kind() == NUMBER {
            safe_tv::number_or_minus_one(value) as f64
        } else {
            safe_tv::emit_error(c"E807: Expected Float argument for printf()");
            0.0
        }
    }
    fn address(&mut self, index: usize) -> usize {
        self.0[index].identity()
    }
    fn text(&mut self, index: usize) -> Option<Cow<'_, [u8]>> {
        let value = &mut self.0[index];
        if value.kind() == NUMBER {
            let number = safe_tv::number_or_zero(value);
            return Some(Cow::Owned(number.to_string().into_bytes()));
        }
        if value.kind() == STRING {
            return TypvalRef::from_ref(value).as_str_bytes().map(Cow::Borrowed);
        }
        Some(Cow::Owned(encode::echo(value)))
    }
}

/// A buffer above this size is not kept for the next call.
const KEPT_BUFFER: usize = 1 << 20;

thread_local! {
    /// The text buffer of the last call: a new one for each call costs a large text more than the
    /// formatting does.
    static BUFFER: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

/// Sets `ret` to the text `format` gives with `values`, unless that gave an error.
fn printf_into(ret: &mut Value, format: &CStr, values: &mut [Value]) {
    let mut text = BUFFER.take();
    text.clear();
    let errors = reovim_base::editor_globals::called_emsg();
    append_printf(&mut text, format, values);
    if reovim_base::editor_globals::did_emsg() == 0 {
        if reovim_base::editor_globals::called_emsg() != errors {
            // The error did not end the command (":silent!"). nvim measures the text and then
            // writes it, so it reports the error a second time.
            text.clear();
            append_printf(&mut text, format, values);
        }
        ValueMut::from_value(ret).set_bytes(&text);
    }
    if text.capacity() <= KEPT_BUFFER {
        BUFFER.set(text);
    }
}

/// Appends the text `format` gives with `values`. What is wrong with either is reported as an error.
fn append_printf(text: &mut Vec<u8>, format: &CStr, values: &mut [Value]) {
    let given = values.len();
    let Some(positions) = check_printf_format(format, given) else {
        return;
    };
    match format_into(text, format.to_bytes(), &mut PrintfValues(values)) {
        Ok(taken) => {
            if given > if positions > 0 { positions } else { taken } {
                safe_tv::emit_error(c"E767: Too many arguments to printf()");
            }
        }
        Err(wide) => printf_width_error(&format.to_bytes()[wide.at..]),
    }
}

pub fn reovim_f_printf(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let Some((format, values)) = args.split_first_mut() else {
        return;
    };
    let mut buf = [0u8; 65];
    let format = safe_tv::get_string_buf(format, &mut buf).unwrap_or(c"");
    let given = values
        .iter()
        .position(|value| value.kind() == UNKNOWN)
        .unwrap_or(values.len());
    let saved = reovim_base::editor_globals::take_did_emsg();
    printf_into(ret, format, &mut values[..given]);
    reovim_base::editor_globals::set_did_emsg(reovim_base::editor_globals::did_emsg() | saved);
}

pub fn reovim_f_id(args: &mut [Value], ret: &mut Value) {
    let mut text = Vec::new();
    // nvim formats twice, first for the length. A value without a kind is a missing argument to both.
    if args[0].kind() == UNKNOWN {
        let mut nothing = PrintfValues(&mut []);
        nothing.missing();
        nothing.missing();
    }
    append_printf(&mut text, c"%p", &mut args[..1]);
    ValueMut::from_value(ret).set_bytes(&text);
}
