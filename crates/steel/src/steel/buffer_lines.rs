//! Direct `nvim_buf_get_lines` -> `SteelVector<SteelString>` fast path
//! (relocated from `api/buffer.rs` in B3b-1).

use steel::SteelVal;
use steel::rvals::{SteelString, SteelVector};

use crate::script::api_object::ApiError;
use crate::storage::memline;

pub(crate) unsafe fn get_lines_steel(
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    error: *mut ApiError,
) -> SteelVal {
    // SAFETY: this runs inside the generated main-thread API wrapper and uses its error slot.
    let Some((buffer, first, size)) =
        (unsafe { crate::api::buffer::lines_range(id, start, end, strict, error) })
    else {
        return SteelVal::VectorV(SteelVector::from_iter(core::iter::empty()));
    };
    let host = crate::host_tables::memline();
    let build_line = |offset: usize, pool: Option<&mut steel::rvals::string_pool::StringPool>| {
        // SAFETY: the line is in the normalized range. Its bytes are copied before the next read.
        let (data, len) =
            unsafe { memline::ml_get_with_length(buffer, first + offset as i32, host) };
        if data.is_null() || len == 0 {
            return SteelVal::StringV(match pool {
                Some(p) => p.from_str(""),
                None => SteelString::from(""),
            });
        }
        // SAFETY: The memline lookup supplies an initialized slice of this length,
        // and `memchr` scans at most `len` bytes using platform SIMD.
        let bytes = unsafe { core::slice::from_raw_parts(data, len as usize) };
        // SAFETY: `data` is readable for `len` bytes as guaranteed by `ml_get_with_length`.
        let has_newline = unsafe {
            !crate::ffi::libc_ext::memchr(data.cast(), i32::from(b'\n'), len as usize).is_null()
        };
        if !has_newline
            && !bytes.contains(&0xF4)
            && let Ok(valid) = core::str::from_utf8(bytes)
        {
            return SteelVal::StringV(match pool {
                Some(p) => p.from_str(valid),
                None => SteelString::from(valid),
            });
        }
        if !has_newline {
            return SteelVal::StringV(crate::steel::convert::bytes_to_steel_string(bytes));
        }
        let mut owned = bytes.to_vec();
        if let Some(first_newline) = owned.iter().position(|&b| b == b'\n')
            && !owned[..first_newline].contains(&0)
        {
            for byte in &mut owned[first_newline..] {
                if *byte == 0 {
                    break;
                }
                if *byte == b'\n' {
                    *byte = 0;
                }
            }
        }
        SteelVal::StringV(crate::steel::convert::bytes_to_steel_string(&owned))
    };

    if let Some(vec) = steel::rvals::string_pool::with_pool(|pool| {
        SteelVector::from_iter((0..size).map(|offset| build_line(offset, Some(pool))))
    }) {
        return SteelVal::VectorV(vec);
    }
    SteelVal::VectorV(SteelVector::from_iter(
        (0..size).map(|offset| build_line(offset, None)),
    ))
}
