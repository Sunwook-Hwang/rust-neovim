pub(super) use crate::value::mbyte::utf8_to_utf16;
use crate::{allocation::xfree, event::libuv_proc_host};
use core::{ffi::c_void, ptr, slice};
#[path = "quote.rs"]
use reovim_base::os_win_pty_quote as quote;
pub(super) unsafe fn build_cmd_line(argv: *mut *mut u8, cmdexe: bool) -> Result<*mut u16, i32> {
    unsafe {
        let line = quote::command(argv, cmdexe);
        let mut out = ptr::null_mut();
        let code = utf8_to_utf16(line.as_ptr(), -1, &mut out);
        if code == 0 { Ok(out) } else { Err(code) }
    }
}
pub(super) unsafe fn build_env_block(dict: *mut c_void) -> Result<Vec<u16>, i32> {
    unsafe {
        let env = libuv_proc_host::reovim_libuv_to_env(dict);
        let mut item = env.cast::<*mut u8>();
        let mut block = Vec::new();
        let mut code = 0;
        while !(*item).is_null() {
            let mut wide = ptr::null_mut();
            code = utf8_to_utf16(*item, -1, &mut wide);
            if code != 0 {
                break;
            }
            let mut len = 0;
            while *wide.add(len) != 0 {
                len += 1;
            }
            block.extend_from_slice(slice::from_raw_parts(wide, len + 1));
            xfree(wide.cast());
            item = item.add(1);
        }
        crate::environment::reovim_os_free_fullenv(env.cast());
        if code == 0 {
            block.push(0);
            Ok(block)
        } else {
            Err(code)
        }
    }
}
