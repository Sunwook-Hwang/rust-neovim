//! Standalone pure-Rust `rvi` binary crate.
//!
//! Links `reovim-core` (which provides the `nvim-main` C entry point `main(argc, argv)`)
//! together with only the external and vendored C libraries configured by `build.rs`.
//! Zero Neovim core `.c` files are compiled or linked.
#![no_main]

extern crate reovim_core;

/// Temporary C ABI shim for vendored C `libvterm` (`keyboard.c`/`mouse.c`), which
/// previously resolved `fill_utf8` from vendored `termkey.c`. Remove once `vterm` is ported.
///
/// # Safety
/// `out` must point to at least 7 writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fill_utf8(cp: i32, out: *mut u8) -> i32 {
    let c = cp as u32;
    let mut buf = [0u8; 7];
    let n = if cp < 0x80 {
        buf[0] = c as u8;
        1
    } else if c < 0x800 {
        buf[0] = (0xc0 | (c >> 6)) as u8;
        buf[1] = (0x80 | (c & 0x3f)) as u8;
        2
    } else if c < 0x10000 {
        buf[0] = (0xe0 | (c >> 12)) as u8;
        buf[1] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        buf[2] = (0x80 | (c & 0x3f)) as u8;
        3
    } else if c < 0x200000 {
        buf[0] = (0xf0 | (c >> 18)) as u8;
        buf[1] = (0x80 | ((c >> 12) & 0x3f)) as u8;
        buf[2] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        buf[3] = (0x80 | (c & 0x3f)) as u8;
        4
    } else if c < 0x4000000 {
        buf[0] = (0xf8 | (c >> 24)) as u8;
        buf[1] = (0x80 | ((c >> 18) & 0x3f)) as u8;
        buf[2] = (0x80 | ((c >> 12) & 0x3f)) as u8;
        buf[3] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        buf[4] = (0x80 | (c & 0x3f)) as u8;
        5
    } else {
        buf[0] = (0xfc | (c >> 30)) as u8;
        buf[1] = (0x80 | ((c >> 24) & 0x3f)) as u8;
        buf[2] = (0x80 | ((c >> 18) & 0x3f)) as u8;
        buf[3] = (0x80 | ((c >> 12) & 0x3f)) as u8;
        buf[4] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        buf[5] = (0x80 | (c & 0x3f)) as u8;
        6
    };
    buf[n] = 0;
    unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), out, n + 1) };
    n as i32
}
