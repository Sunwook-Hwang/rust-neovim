use crate::allocation::xfree;
pub(super) use crate::value::mbyte::utf8_to_utf16;
use core::{ptr, slice};
#[path = "quote.rs"]
use reovim_base::os_win_pty_quote as quote;
use std::ffi::CString;
pub(super) unsafe fn build_cmd_line(argv: *mut *mut u8, cmdexe: bool) -> Result<*mut u16, i32> {
    unsafe {
        let line = quote::command(argv, cmdexe);
        let mut out = ptr::null_mut();
        let code = utf8_to_utf16(line.as_ptr(), -1, &mut out);
        if code == 0 { Ok(out) } else { Err(code) }
    }
}
pub(super) fn build_env_block(env: &[CString]) -> Result<Vec<u16>, i32> {
    let mut block = Vec::new();
    for entry in env {
        let mut wide = ptr::null_mut();
        // SAFETY: The entry ends with a NUL, and the text that it becomes is an allocation of ours that ends with
        // one too and is freed here.
        unsafe {
            let code = utf8_to_utf16(entry.as_ptr().cast(), -1, &mut wide);
            if code != 0 {
                return Err(code);
            }
            let mut len = 0;
            while *wide.add(len) != 0 {
                len += 1;
            }
            block.extend_from_slice(slice::from_raw_parts(wide, len + 1));
            xfree(wide.cast());
        }
    }
    block.push(0);
    Ok(block)
}
