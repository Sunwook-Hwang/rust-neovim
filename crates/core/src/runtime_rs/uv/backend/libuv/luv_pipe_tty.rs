//! Native pipe and terminal calls for the Lua luv binding.

use crate::ffi::libuv as uv;

pub const PIPE_NO_TRUNCATE: u32 = 1;
pub const NONBLOCK_PIPE: i32 = 0x40;
pub const READABLE: i32 = 1;
pub const WRITABLE: i32 = 2;

pub fn pipe_fds(read_flags: i32, write_flags: i32) -> Result<[i32; 2], i32> {
    let mut fds = [-1; 2];
    // SAFETY: fds is writable for two uv_file values; ownership transfers on success.
    let status = unsafe {
        crate::runtime_rs::uv::native::helpers::uv_pipe(fds.as_mut_ptr(), read_flags, write_flags)
    };
    if status < 0 { Err(status) } else { Ok(fds) }
}

pub fn tty_reset_mode() -> i32 {
    uv::uv_tty_reset_mode()
}

pub fn tty_set_vterm_state(state: i32) {
    uv::uv_tty_set_vterm_state(state);
}

pub fn tty_get_vterm_state() -> Result<i32, i32> {
    let mut state = 0;
    // SAFETY: state is writable for the duration of the call.
    let status = unsafe { uv::uv_tty_get_vterm_state(&mut state) };
    if status < 0 { Err(status) } else { Ok(state) }
}
