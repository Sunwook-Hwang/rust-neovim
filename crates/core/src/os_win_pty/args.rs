use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmalloc},
    event::libuv_proc_host,
};
use core::{ffi::c_void, ptr, slice};
#[path = "quote.rs"]
mod quote;
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    pub(super) fn utf8_to_utf16(src: *const u8, len: i32, out: *mut *mut u16) -> i32;
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_build_cmd_line(
    argv: *mut *mut u8,
    out: *mut *mut u16,
    cmdexe: bool,
) -> i32 {
    unsafe {
        let line = quote::command(argv, cmdexe);
        utf8_to_utf16(line.as_ptr(), -1, out)
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_build_env_block(
    dict: *mut c_void,
    out: *mut *mut u16,
) -> i32 {
    unsafe {
        let uv = libuv_proc_host::native_host();
        let env = (uv.to_env)(dict);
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
            reovim_xfree(wide.cast(), &raw const reovim_allocation_host);
            item = item.add(1);
        }
        (uv.free_env)(env);
        if code == 0 {
            block.push(0);
            *out = reovim_xmalloc(
                size_of_val(block.as_slice()),
                &raw const reovim_allocation_host,
            )
            .cast();
            ptr::copy_nonoverlapping(block.as_ptr(), *out, block.len());
        }
        code
    }
}
