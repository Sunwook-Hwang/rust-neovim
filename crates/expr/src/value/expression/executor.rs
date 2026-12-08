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
    // SAFETY: `a` and `b` are live `Value`s; union reads are gated by `b.kind`.
    unsafe {
        let mut error = false;
        let n = value_number(a, &mut error);
        if b.kind == FLOAT {
            let Some(f) = apply_float_op(n as f64, b.data.float, parsed_op) else {
                return 0;
            };
            clear_value(a);
            a.kind = FLOAT;
            a.data.float = f;
        } else {
            let rhs = if parsed_op.is_some() {
                value_number(b, &mut error)
            } else {
                0
            };
            let result = apply_int_op(n, rhs, parsed_op);
            clear_value(a);
            a.kind = NUMBER;
            a.data.number = result;
        }
        1
    }
}
fn tv_op_string(e: &ExpressionFrame, a: &mut Value, b: &Value) -> i32 {
    if b.kind == FLOAT {
        return 0;
    }
    // SAFETY: `a` and `b` are live `Value`s; `dest` is allocated for `n1 + n2 + 1` bytes.
    unsafe {
        let mut buf = [0u8; 65];
        let rhs = value_string(b, buf.as_mut_ptr());
        let rhs = if rhs.is_null() {
            crate::value::host::empty()
        } else {
            rhs
        };
        if grow_string_tv(e, a, rhs) == 1 {
            return 1;
        }
        let mut left_buf = [0u8; 65];
        let lhs = value_string(a, left_buf.as_mut_ptr());
        let lhs = if lhs.is_null() {
            crate::value::host::empty()
        } else {
            lhs
        };
        let n1 = garray::string_len(lhs);
        let n2 = garray::string_len(rhs);
        let dest = crate::allocation::xmalloc(n1.wrapping_add(n2).wrapping_add(1)).cast::<u8>();
        ptr::copy_nonoverlapping(lhs, dest, n1);
        ptr::copy_nonoverlapping(rhs, dest.add(n1), n2 + 1);
        clear_value(a);
        a.kind = STRING;
        a.data.string = dest;
        1
    }
}
fn tv_op_nr_or_string(e: &ExpressionFrame, a: &mut Value, b: &Value, op: u8) -> i32 {
    if b.kind == LIST {
        return 0;
    }
    if matches!(op, b'+' | b'-' | b'*' | b'/' | b'%') {
        tv_op_number(a, b, op)
    } else {
        tv_op_string(e, a, b)
    }
}
fn tv_op_float(a: &mut Value, b: &Value, op: u8) -> i32 {
    if matches!(op, b'%' | b'.') || !matches!(b.kind, FLOAT | NUMBER | STRING) {
        return 0;
    }
    // SAFETY: `a` has `FLOAT` kind and `b` has `FLOAT | NUMBER | STRING` kind.
    unsafe {
        let mut error = false;
        let rhs = if b.kind == FLOAT {
            b.data.float
        } else {
            value_number(b, &mut error) as f64
        };
        match op {
            b'+' => a.data.float += rhs,
            b'-' => a.data.float -= rhs,
            b'*' => a.data.float *= rhs,
            b'/' => a.data.float /= rhs,
            _ => {}
        }
        1
    }
}
expression!(entry "eexe_mod_op", entry_eexe_mod_op, eexe_mod_op, (e, a: *mut Value, b: *const Value, op: *const u8) -> i32, {
    // SAFETY: FFI caller passes distinct live `a` (mutable LHS) and `b` (RHS) plus NUL-terminated `op`.
    unsafe {
        let a = &mut *a;
        let b = &*b;
        let op_byte = *op;
        if matches!(b.kind, FUNC | DICT) || (matches!(b.kind, BOOL | SPECIAL) && op_byte == b'.') {
            (crate::value::typval_retired::reovim_value_string_error)(c"E734: Wrong variable type for %s=".as_ptr().cast(), op); return 0;
        }
        let result = match a.kind {
            BLOB => tv_op_blob(a, b, op_byte),
            LIST => tv_op_list(a, b, op_byte),
            NUMBER | STRING => tv_op_nr_or_string(e, a, b, op_byte),
            FLOAT => tv_op_float(a, b, op_byte),
            UNKNOWN => std::process::abort(),
            _ => 0,
        };
        if result != 1 { (crate::value::typval_retired::reovim_value_string_error)(c"E734: Wrong variable type for %s=".as_ptr().cast(), op); }
        result
    }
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
