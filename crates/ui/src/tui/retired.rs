//! Layout of the input stream state inside the TUI, read by offset from `reovim-edit`.
use super::P_TTM;
use crate::event::rstream_host;
use core::{ffi::c_void, mem::offset_of, ptr};

const KEY_BUFFER_SIZE: usize = 0x1000;

#[repr(C)]
pub(super) struct TermInput {
    pub(super) in_fd: i32,
    pub(super) paste: i8,
    pub(super) key_encoding: i32,
    pub(super) ttimeout: bool,
    pub(super) ttimeoutlen: i64,
    pub(super) tk: *mut c_void,
    pub(super) tk_ti_hook_fn:
        Option<unsafe extern "C" fn(*const u8, *const u8, *mut c_void) -> *const u8>,
    pub(super) bg_query_timer: [u64; 40],
    pub(super) timer_handle: [u64; 40],
    pub(super) loop_: *mut c_void,
    pub(super) read_stream: [u64; 128],
    pub(super) key_buffer: [u8; KEY_BUFFER_SIZE],
    pub(super) key_buffer_len: usize,
    pub(super) tui_data: *mut c_void,
    pub(super) primary_device_attr_cb: Option<unsafe extern "C" fn(*mut c_void)>,
}

impl TermInput {
    pub(super) const fn new() -> Self {
        Self {
            in_fd: 0,
            paste: 0,
            key_encoding: 0,
            ttimeout: false,
            ttimeoutlen: 0,
            tk: ptr::null_mut(),
            tk_ti_hook_fn: None,
            bg_query_timer: [0; 40],
            timer_handle: [0; 40],
            loop_: ptr::null_mut(),
            read_stream: [0; 128],
            key_buffer: [0; KEY_BUFFER_SIZE],
            key_buffer_len: 0,
            tui_data: ptr::null_mut(),
            primary_device_attr_cb: None,
        }
    }

    /// Whether the terminal closed its end of the input.
    pub(super) fn did_eof(&self) -> bool {
        let bytes = self.read_stream[rstream_host::DID_EOF / 8].to_ne_bytes();
        bytes[rstream_host::DID_EOF % 8] != 0
    }

    /// Set whether reads from the terminal block, as other programs sharing it expect.
    pub(super) fn set_blocking(&self, blocking: bool) {
        // SAFETY: `in_fd` is the open descriptor the input stream reads.
        unsafe { crate::event::stream::entry_stream_set_blocking(self.in_fd, blocking) };
    }

    /// The tty's erase character, or 0 when it has none.
    pub(super) fn erase_char(&self) -> u8 {
        #[cfg(unix)]
        {
            #[cfg(target_os = "macos")]
            const VERASE_OFFSET: usize = 32 + 3;
            #[cfg(not(target_os = "macos"))]
            const VERASE_OFFSET: usize = 17 + 2;
            let mut termios = [0u8; 128];
            // SAFETY: `termios` is larger than the C struct on every supported system.
            let code =
                unsafe { crate::ffi::libc_ext::tcgetattr(self.in_fd, termios.as_mut_ptr().cast()) };
            if code != -1 {
                return termios[VERASE_OFFSET];
            }
        }
        0
    }
}

#[repr(C)]
pub struct TInputLayout {
    paste: usize,
    tk: usize,
    key_buffer: usize,
    key_buffer_len: usize,
    key_buffer_size: usize,
    initial_buffer_size: usize,
    tui: usize,
    primary_cb: usize,
    key_encoding: usize,
    bg_timer: usize,
    in_fd: usize,
    timeout: usize,
    timeoutlen: usize,
    hook: usize,
    timer: usize,
    loop_: usize,
    stream: usize,
    ttimeout_opt: &'static reovim_base::option_values::BoolOption,
    ttm_opt: *const i64,
}
unsafe impl Sync for TInputLayout {}

pub static REOVIM_TINPUT_LAYOUT: TInputLayout = TInputLayout {
    paste: offset_of!(TermInput, paste),
    tk: offset_of!(TermInput, tk),
    key_buffer: offset_of!(TermInput, key_buffer),
    key_buffer_len: offset_of!(TermInput, key_buffer_len),
    key_buffer_size: KEY_BUFFER_SIZE,
    initial_buffer_size: 256,
    tui: offset_of!(TermInput, tui_data),
    primary_cb: offset_of!(TermInput, primary_device_attr_cb),
    key_encoding: offset_of!(TermInput, key_encoding),
    bg_timer: offset_of!(TermInput, bg_query_timer),
    in_fd: offset_of!(TermInput, in_fd),
    timeout: offset_of!(TermInput, ttimeout),
    timeoutlen: offset_of!(TermInput, ttimeoutlen),
    hook: offset_of!(TermInput, tk_ti_hook_fn),
    timer: offset_of!(TermInput, timer_handle),
    loop_: offset_of!(TermInput, loop_),
    stream: offset_of!(TermInput, read_stream),
    ttimeout_opt: &reovim_base::option_values::TTIMEOUT,
    ttm_opt: P_TTM,
};
