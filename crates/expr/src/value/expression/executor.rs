//! Augmented assignment stays in Rust through numeric and container operations.
use super::*;
fn try_assign_null_container(a: &mut Value, b: &Value, kind: i32) -> Option<i32> {
    if safe_tv::is_null_container(b, kind) {
        return Some(1);
    }
    if safe_tv::is_null_container(a, kind) {
        let lock = a.lock;
        safe_tv::copy_temporary(b, a);
        a.lock = lock;
        return Some(1);
    }
    None
}

fn tv_op_blob(a: &mut Value, b: &Value, op: u8) -> i32 {
    if op != b'+' || b.kind != BLOB {
        return 0;
    }
    if let Some(done) = try_assign_null_container(a, b, BLOB) {
        return done;
    }
    // Snapshot source bytes first in case `a` and `b` alias the same underlying `Blob`.
    let src_bytes = safe_tv::blob_bytes(b).to_vec();
    safe_tv::with_blob_mut(a, |dest| {
        for byte in src_bytes {
            let len = dest.array.len.max(0) as usize;
            safe_tv::blob_insert_byte_at(dest, len, byte);
        }
    });
    1
}

fn tv_op_list(a: &mut Value, b: &Value, op: u8) -> i32 {
    if op != b'+' || b.kind != LIST {
        return 0;
    }
    if let Some(done) = try_assign_null_container(a, b, LIST) {
        return done;
    }
    // Bound iteration by the initial length so self-extension (`a += a`) terminates cleanly.
    let count = safe_tv::list_ref(b).map_or(0, |l| l.len.max(0) as usize);
    for item in safe_tv::list_values(b).take(count) {
        safe_tv::list_insert_at(a, item, None);
    }
    1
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
    let tail = safe_tv::get_string_buf(b, &mut buf).unwrap_or(c"");
    if !safe_tv::append_string(a, tail) {
        let mut head = [0u8; 65];
        let mut joined = safe_tv::get_string_buf(a, &mut head)
            .unwrap_or(c"")
            .to_bytes()
            .to_vec();
        joined.extend_from_slice(tail.to_bytes());
        safe_tv::clear_val(a);
        safe_tv::set_string_bytes(a, &joined);
    }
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
fn mod_op_value(a: &mut Value, b: &Value, op_cstr: &core::ffi::CStr) -> i32 {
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
}

/// Applies `op` to a value that stays where it is, a variable. False, with nothing changed, when
/// the operator may report an error: a message can run a script, which can remove the variable.
pub(crate) fn mod_op_in_place(a: &mut Value, b: &Value, op: &core::ffi::CStr) -> bool {
    let scalar = |v: &Value| matches!(v.kind, NUMBER | FLOAT | STRING);
    let refuses_float = matches!(op.to_bytes().first(), Some(b'.' | b'%'));
    let float = a.kind == FLOAT || b.kind == FLOAT;
    scalar(a) && scalar(b) && !(float && refuses_float) && mod_op_value(a, b, op) == 1
}

expression!(entry "eexe_mod_op", entry_eexe_mod_op, eexe_mod_op, (_e, a: *mut Value, b: *const Value, op: *const u8) -> i32, {
    let same = ptr::eq(a, b);
    // SAFETY: `a` and `b` are live values and `op` is NUL-terminated; `b` is borrowed only when it
    // is not `a`.
    let (a, b, op) = unsafe {
        let right = (!same).then(|| &*b);
        (&mut *a, right, core::ffi::CStr::from_ptr(op.cast()))
    };
    if let Some(b) = b {
        return mod_op_value(a, b, op);
    }
    // `let l[0:1] .= l`: the operator moves or frees what `a` holds while it reads the right side.
    let mut own = empty_value();
    safe_tv::copy_temporary(a, &mut own);
    let result = mod_op_value(a, &own, op);
    safe_tv::clear_val(&mut own);
    result
});

#[cfg(test)]
mod numeric_op_tests {
    use super::{
        BLOB, LIST, NUMBER, NumericOp, ScalarSnapshot, Value, apply_float_op, apply_int_op,
        tv_op_blob, tv_op_list,
    };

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

    #[test]
    fn blob_and_list_ops_handle_null_containers_and_invalid_ops() {
        let mut null_blob_a = Value::from_scalar(ScalarSnapshot::NullContainer(BLOB), 0);
        let null_blob_b = Value::from_scalar(ScalarSnapshot::NullContainer(BLOB), 0);
        let num = Value::from_scalar(ScalarSnapshot::Number(1), 0);
        assert_eq!(tv_op_blob(&mut null_blob_a, &null_blob_b, b'+'), 1);
        assert_eq!(tv_op_blob(&mut null_blob_a, &null_blob_b, b'-'), 0);
        assert_eq!(tv_op_blob(&mut null_blob_a, &num, b'+'), 0);

        let mut null_list_a = Value::from_scalar(ScalarSnapshot::NullContainer(LIST), 0);
        let null_list_b = Value::from_scalar(ScalarSnapshot::NullContainer(LIST), 0);
        assert_eq!(tv_op_list(&mut null_list_a, &null_list_b, b'+'), 1);
        assert_eq!(tv_op_list(&mut null_list_a, &null_list_b, b'-'), 0);
        assert_eq!(tv_op_list(&mut null_list_a, &num, b'+'), 0);
        assert_eq!(null_list_a.kind, LIST);
        assert_eq!(null_blob_a.kind, BLOB);
        assert_eq!(num.kind, NUMBER);
    }
}
