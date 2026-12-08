//! Augmented assignment stays in Rust through numeric and container operations.
use super::*;
fn tv_op_blob(a: &mut Value, b: &Value, op: u8) -> i32 {
    if op != b'+' || b.kind != BLOB {
        return 0;
    }
    // SAFETY: `a` and `b` have `BLOB` kind, so `data.blob` is the active union member.
    unsafe {
        let src = b.data.blob;
        if src.is_null() {
            return 1;
        }
        let dest = a.data.blob;
        if dest.is_null() {
            a.data.blob = src;
            (*src).refs += 1;
            return 1;
        }
        let n = (*src).array.len;
        if n > 0 {
            garray::grow(&raw mut (*dest).array, n);
            ptr::copy(
                (*src).array.data.cast::<u8>(),
                (*dest)
                    .array
                    .data
                    .cast::<u8>()
                    .add((*dest).array.len as usize),
                n as usize,
            );
            (*dest).array.len += n;
        }
        1
    }
}
fn tv_op_list(a: &mut Value, b: &Value, op: u8) -> i32 {
    if op != b'+' || b.kind != LIST {
        return 0;
    }
    // SAFETY: `a` and `b` have `LIST` kind, so `data.list` is the active union member.
    unsafe {
        let src = b.data.list;
        if src.is_null() {
            return 1;
        }
        if a.data.list.is_null() {
            a.data.list = src;
            (*src).refs += 1;
        } else {
            list_extend(a.data.list, src, ptr::null_mut());
        }
        1
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumericOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl NumericOp {
    fn from_byte(op: u8) -> Option<Self> {
        match op {
            b'+' => Some(Self::Add),
            b'-' => Some(Self::Sub),
            b'*' => Some(Self::Mul),
            b'/' => Some(Self::Div),
            b'%' => Some(Self::Mod),
            _ => None,
        }
    }
}

fn apply_float_op(lhs: f64, rhs: f64, op: Option<NumericOp>) -> Option<f64> {
    match op {
        Some(NumericOp::Mod) => None,
        Some(NumericOp::Add) => Some(lhs + rhs),
        Some(NumericOp::Sub) => Some(lhs - rhs),
        Some(NumericOp::Mul) => Some(lhs * rhs),
        Some(NumericOp::Div) => Some(lhs / rhs),
        None => Some(lhs),
    }
}

fn apply_int_op(lhs: i64, rhs: i64, op: Option<NumericOp>) -> i64 {
    match op {
        Some(NumericOp::Add) => lhs.wrapping_add(rhs),
        Some(NumericOp::Sub) => lhs.wrapping_sub(rhs),
        Some(NumericOp::Mul) => lhs.wrapping_mul(rhs),
        Some(NumericOp::Div) => vim_num_divide(lhs, rhs),
        Some(NumericOp::Mod) => vim_num_modulus(lhs, rhs),
        None => lhs,
    }
}

fn tv_op_number(a: &mut Value, b: &Value, op: u8) -> i32 {
    let parsed_op = NumericOp::from_byte(op);
    let n = crate::value::ValueRef::from_value(a).number_or_zero();
    if let Some(rhs_float) = safe_tv::as_float(b) {
        let Some(f) = apply_float_op(n as f64, rhs_float, parsed_op) else {
            return 0;
        };
        safe_tv::clear_val(a);
        safe_tv::set_float(a, f);
    } else {
        let rhs = if parsed_op.is_some() {
            crate::value::ValueRef::from_value(b).number_or_zero()
        } else {
            0
        };
        let result = apply_int_op(n, rhs, parsed_op);
        safe_tv::clear_val(a);
        ValueMut::from_value(a).set_number(result);
    }
    1
}
fn tv_op_string(a: &mut Value, b: &Value) -> i32 {
    if b.kind == FLOAT {
        return 0;
    }
    let mut buf = [0u8; 65];
    let rhs_bytes = safe_tv::get_string_buf(b, &mut buf).map_or(b"".as_slice(), |s| s.to_bytes());
    let mut left_buf = [0u8; 65];
    let lhs_bytes =
        safe_tv::get_string_buf(a, &mut left_buf).map_or(b"".as_slice(), |s| s.to_bytes());
    let mut combined = Vec::with_capacity(lhs_bytes.len() + rhs_bytes.len());
    combined.extend_from_slice(lhs_bytes);
    combined.extend_from_slice(rhs_bytes);
    safe_tv::clear_val(a);
    safe_tv::set_string_bytes(a, &combined);
    1
}
fn tv_op_nr_or_string(a: &mut Value, b: &Value, op: u8) -> i32 {
    if b.kind == LIST {
        return 0;
    }
    if matches!(op, b'+' | b'-' | b'*' | b'/' | b'%') {
        tv_op_number(a, b, op)
    } else {
        tv_op_string(a, b)
    }
}
fn tv_op_float(a: &mut Value, b: &Value, op: u8) -> i32 {
    if matches!(op, b'%' | b'.') || !matches!(b.kind, FLOAT | NUMBER | STRING) {
        return 0;
    }
    let Some(lhs) = safe_tv::as_float(a) else {
        return 0;
    };
    let rhs = safe_tv::as_float(b)
        .unwrap_or_else(|| crate::value::ValueRef::from_value(b).number_or_zero() as f64);
    if let Some(next) = apply_float_op(lhs, rhs, NumericOp::from_byte(op)) {
        safe_tv::set_float(a, next);
    }
    1
}
expression!(entry "eexe_mod_op", entry_eexe_mod_op, eexe_mod_op, (_e, a: *mut Value, b: *const Value, op: *const u8) -> i32, {
    // SAFETY: FFI caller passes distinct live `a` (mutable LHS) and `b` (RHS) plus NUL-terminated `op`.
    let (a, b, op_cstr) = unsafe { (&mut *a, &*b, core::ffi::CStr::from_ptr(op.cast())) };
    let op_byte = op_cstr.to_bytes().first().copied().unwrap_or(0);
    if matches!(b.kind, FUNC | DICT) || (matches!(b.kind, BOOL | SPECIAL) && op_byte == b'.') {
        safe_tv::emit_string_error(c"E734: Wrong variable type for %s=", op_cstr);
        return 0;
    }
    let result = match a.kind {
        BLOB => tv_op_blob(a, b, op_byte),
        LIST => tv_op_list(a, b, op_byte),
        NUMBER | STRING => tv_op_nr_or_string(a, b, op_byte),
        FLOAT => tv_op_float(a, b, op_byte),
        UNKNOWN => std::process::abort(),
        _ => 0,
    };
    if result != 1 {
        safe_tv::emit_string_error(c"E734: Wrong variable type for %s=", op_cstr);
    }
    result
});

#[cfg(test)]
mod numeric_op_tests {
    use super::{NumericOp, apply_float_op, apply_int_op};

    #[test]
    fn numeric_op_handles_int_and_float_arithmetic() {
        assert_eq!(NumericOp::from_byte(b'+'), Some(NumericOp::Add));
        assert_eq!(NumericOp::from_byte(b'?'), None);

        assert_eq!(apply_int_op(10, 3, Some(NumericOp::Add)), 13);
        assert_eq!(apply_int_op(10, 3, Some(NumericOp::Sub)), 7);
        assert_eq!(apply_int_op(10, 3, Some(NumericOp::Mul)), 30);
        assert_eq!(apply_int_op(10, 3, Some(NumericOp::Div)), 3);
        assert_eq!(apply_int_op(10, 3, Some(NumericOp::Mod)), 1);
        assert_eq!(apply_int_op(10, 0, Some(NumericOp::Mod)), 0);

        assert_eq!(apply_float_op(2.5, 1.5, Some(NumericOp::Add)), Some(4.0));
        assert_eq!(apply_float_op(2.5, 1.5, Some(NumericOp::Mod)), None);
        assert_eq!(apply_float_op(2.5, 1.5, None), Some(2.5));
    }
}
