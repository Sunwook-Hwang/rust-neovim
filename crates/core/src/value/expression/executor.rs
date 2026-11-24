//! Augmented assignment stays in Rust through numeric and container operations.
use super::*;
unsafe fn tv_op_blob(
    e: &ExpressionFrame<'_>,
    a: *mut Value,
    b: *const Value,
    op: *const u8,
) -> i32 {
    unsafe {
        if *op != b'+' || (*b).kind != BLOB {
            return 0;
        }
        let src = (*b).data.blob;
        if src.is_null() {
            return 1;
        }
        let dest = (*a).data.blob;
        if dest.is_null() {
            (*a).data.blob = src;
            (*src).refs += 1;
            return 1;
        }
        let n = (*src).array.len;
        if n > 0 {
            garray::grow(values(e).array(), &raw mut (*dest).array, n);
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
unsafe fn tv_op_list(
    e: &ExpressionFrame<'_>,
    a: *mut Value,
    b: *const Value,
    op: *const u8,
) -> i32 {
    unsafe {
        if *op != b'+' || (*b).kind != LIST {
            return 0;
        }
        let src = (*b).data.list;
        if src.is_null() {
            return 1;
        }
        if (*a).data.list.is_null() {
            (*a).data.list = src;
            (*src).refs += 1;
        } else {
            list_extend(values(e), (*a).data.list, src, ptr::null_mut());
        }
        1
    }
}
unsafe fn tv_op_number(
    e: &ExpressionFrame<'_>,
    a: *mut Value,
    b: *const Value,
    op: *const u8,
) -> i32 {
    unsafe {
        let mut error = false;
        let mut n = value_number(values(e), a, &mut error);
        if (*b).kind == FLOAT {
            if *op == b'%' {
                return 0;
            }
            let mut f = n as f64;
            let rhs = (*b).data.float;
            match *op {
                b'+' => f += rhs,
                b'-' => f -= rhs,
                b'*' => f *= rhs,
                b'/' => f /= rhs,
                _ => {}
            }
            clear_value(values(e), a);
            (*a).kind = FLOAT;
            (*a).data.float = f;
        } else {
            match *op {
                b'+' => n = n.wrapping_add(value_number(values(e), b, &mut error)),
                b'-' => n = n.wrapping_sub(value_number(values(e), b, &mut error)),
                b'*' => n = n.wrapping_mul(value_number(values(e), b, &mut error)),
                b'/' => n = num_divide(e, n, value_number(values(e), b, &mut error)),
                b'%' => n = num_modulus(e, n, value_number(values(e), b, &mut error)),
                _ => {}
            }
            clear_value(values(e), a);
            (*a).kind = NUMBER;
            (*a).data.number = n;
        }
        1
    }
}
unsafe fn tv_op_string(
    e: &ExpressionFrame<'_>,
    a: *mut Value,
    b: *const Value,
    _op: *const u8,
) -> i32 {
    unsafe {
        if (*b).kind == FLOAT {
            return 0;
        }
        let mut buf = [0u8; 65];
        let rhs = value_string(values(e), b, buf.as_mut_ptr());
        let rhs = if rhs.is_null() {
            values(e).empty()
        } else {
            rhs
        };
        if grow_string_tv(e, a, rhs) == 1 {
            return 1;
        }
        let mut left_buf = [0u8; 65];
        let lhs = value_string(values(e), a, left_buf.as_mut_ptr());
        let lhs = if lhs.is_null() {
            values(e).empty()
        } else {
            lhs
        };
        let n1 = garray::string_len(lhs);
        let n2 = garray::string_len(rhs);
        let dest = crate::allocation::xmalloc(n1.wrapping_add(n2).wrapping_add(1)).cast::<u8>();
        ptr::copy_nonoverlapping(lhs, dest, n1);
        ptr::copy_nonoverlapping(rhs, dest.add(n1), n2 + 1);
        clear_value(values(e), a);
        (*a).kind = STRING;
        (*a).data.string = dest;
        1
    }
}
unsafe fn tv_op_nr_or_string(
    e: &ExpressionFrame<'_>,
    a: *mut Value,
    b: *const Value,
    op: *const u8,
) -> i32 {
    unsafe {
        if (*b).kind == LIST {
            return 0;
        }
        if matches!(*op, b'+' | b'-' | b'*' | b'/' | b'%') {
            tv_op_number(e, a, b, op)
        } else {
            tv_op_string(e, a, b, op)
        }
    }
}
unsafe fn tv_op_float(
    e: &ExpressionFrame<'_>,
    a: *mut Value,
    b: *const Value,
    op: *const u8,
) -> i32 {
    unsafe {
        if matches!(*op, b'%' | b'.') || !matches!((*b).kind, FLOAT | NUMBER | STRING) {
            return 0;
        }
        let mut error = false;
        let rhs = if (*b).kind == FLOAT {
            (*b).data.float
        } else {
            value_number(values(e), b, &mut error) as f64
        };
        match *op {
            b'+' => (*a).data.float += rhs,
            b'-' => (*a).data.float -= rhs,
            b'*' => (*a).data.float *= rhs,
            b'/' => (*a).data.float /= rhs,
            _ => {}
        }
        1
    }
}
expression!(entry "eexe_mod_op", entry_eexe_mod_op, eexe_mod_op, (e: *const ExpressionHost, a: *mut Value, b: *const Value, op: *const u8) -> i32, {
    unsafe {
        if matches!((*b).kind, FUNC | DICT) || (matches!((*b).kind, BOOL | SPECIAL) && *op == b'.') {
            (crate::value::typval_retired::reovim_value_string_error)(c"E734: Wrong variable type for %s=".as_ptr().cast(), op); return 0;
        }
        let result = match (*a).kind {
            BLOB => tv_op_blob(e, a, b, op),
            LIST => tv_op_list(e, a, b, op),
            NUMBER | STRING => tv_op_nr_or_string(e, a, b, op),
            FLOAT => tv_op_float(e, a, b, op),
            UNKNOWN => std::process::abort(),
            _ => 0,
        };
        if result != 1 { (crate::value::typval_retired::reovim_value_string_error)(c"E734: Wrong variable type for %s=".as_ptr().cast(), op); }
        result
    }
});
