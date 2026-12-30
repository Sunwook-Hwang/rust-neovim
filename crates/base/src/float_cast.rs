//! A float that does not fit an integer, as the machine converts it for nvim's casts in C.
//!
//! x86-64 gives the smallest integer for every such value, NaN too. Rust and ARM give the nearest one, and 0 for NaN.

const X86: bool = cfg!(target_arch = "x86_64");

/// `(int)number`.
pub fn to_i32(number: f64) -> i32 {
    if X86 && !(number > -2_147_483_649.0 && number < 2_147_483_648.0) {
        i32::MIN
    } else {
        number as i32
    }
}

/// `(int64_t)number`.
pub fn to_i64(number: f64) -> i64 {
    const LIMIT: f64 = i64::MIN as f64;
    if X86 && !(LIMIT..-LIMIT).contains(&number) {
        i64::MIN
    } else {
        number as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_fit_lose_their_fraction() {
        assert_eq!(
            [
                to_i32(-2_147_483_648.9),
                to_i32(1.9),
                to_i32(2_147_483_647.5)
            ],
            [i32::MIN, 1, i32::MAX]
        );
        assert_eq!(
            [
                to_i64(-(2f64.powi(63))),
                to_i64(-1.9),
                to_i64(2f64.powi(62))
            ],
            [i64::MIN, -1, 1 << 62]
        );
    }

    #[test]
    fn others_follow_the_machine() {
        let (many, more, none) = if X86 {
            (i32::MIN, i64::MIN, i64::MIN)
        } else {
            (i32::MAX, i64::MAX, 0)
        };
        assert_eq!([to_i32(2f64.powi(31)), to_i32(f64::INFINITY)], [many; 2]);
        assert_eq!([to_i64(2f64.powi(63)), to_i64(1e300)], [more; 2]);
        assert_eq!(to_i64(f64::NAN), none);
    }
}
