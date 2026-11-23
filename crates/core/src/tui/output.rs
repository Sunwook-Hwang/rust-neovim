//! Buffer terminal output and flush complete control sequences with cursor visibility updates.
use super::{Tui, read, reovim_tui_modes, write};
use crate::{
    decoration::ApiString,
    terminfo::{Param, terminfo_fmt},
};
use core::{ffi::CStr, ptr};

#[repr(C)]
struct Output {
    buf: usize,
    capacity: usize,
    pos: usize,
    alternate: usize,
    defs: usize,
    rgb: usize,
    sync_output: usize,
    invisible: usize,
    busy: usize,
    want_invisible: usize,
    screenshot: usize,
    screen_or_tmux: usize,
    caps: i32,
    normal: i32,
    hide: i32,
    fg: i32,
    bg: i32,
}
unsafe extern "C" {
    static reovim_tui_output: Output;
    fn reovim_tui_write(tui: Tui, parts: *const ApiString, count: u32, caller: *const u8);
    fn reovim_tui_vprint(buf: *mut u8, size: usize, fmt: *const u8, args: Tui) -> i32;
    fn fwrite(buf: *const core::ffi::c_void, size: usize, count: usize, file: Tui) -> usize;
    fn uv_sleep(ms: u32);
}

pub(super) unsafe fn cap(tui: Tui, what: i32) -> *mut *const u8 {
    unsafe {
        tui.byte_add(reovim_tui_output.defs)
            .cast::<*const u8>()
            .add(what as usize)
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_terminfo_set_str(tui: Tui, what: i32, val: *const u8) {
    unsafe {
        *cap(tui, what) = val;
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_terminfo_set_if_empty(
    tui: Tui,
    what: i32,
    val: *const u8,
) {
    unsafe {
        let slot = cap(tui, what);
        if (*slot).is_null() {
            *slot = val;
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_term_has_truecolor(
    tui: Tui,
    colorterm: *const u8,
) -> bool {
    unsafe {
        let h = &reovim_tui_output;
        (!colorterm.is_null()
            && matches!(
                CStr::from_ptr(colorterm.cast()).to_bytes(),
                b"truecolor" | b"24bit"
            ))
            || read::<bool>(tui, h.rgb)
            || !(*cap(tui, h.fg)).is_null() && !(*cap(tui, h.bg)).is_null()
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_terminfo_print(
    tui: Tui,
    what: i32,
    params: *mut [Param; 9],
) {
    unsafe {
        let h = &reovim_tui_output;
        if what as u32 >= h.caps as u32 {
            std::process::abort();
        }
        let text = *cap(tui, what);
        if text.is_null() || *text == 0 {
            return;
        }
        let buf = tui.byte_add(h.buf).cast::<u8>();
        let end = buf.add(h.capacity);
        let pos = read::<usize>(tui, h.pos);
        if h.capacity - pos > 128 {
            // Expansion may mutate the parameter set before running out of space.
            let mut copy = *params;
            let n = terminfo_fmt(buf.add(pos), end, text, &mut copy);
            if n != 0 {
                write(tui, h.pos, pos + n);
                return;
            }
        }
        reovim_tui_flush_buf(tui);
        let pos = read::<usize>(tui, h.pos);
        let n = terminfo_fmt(buf.add(pos), end, text, params);
        write(tui, h.pos, pos + n);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_terminfo_out(tui: Tui, what: i32) {
    unsafe {
        reovim_tui_terminfo_print(tui, what, &mut [Param::default(); 9]);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_terminfo_print_num(
    tui: Tui,
    what: i32,
    n1: i32,
    n2: i32,
    n3: i32,
) {
    let mut params = [Param::default(); 9];
    for (param, n) in params.iter_mut().zip([n1, n2, n3]) {
        *param = Param::number(n.into());
    }
    unsafe {
        reovim_tui_terminfo_print(tui, what, &mut params);
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_out(tui: Tui, data: *const u8, len: usize) {
    unsafe {
        let h = &reovim_tui_output;
        if len > h.capacity - read::<usize>(tui, h.pos) {
            reovim_tui_flush_buf(tui);
            if len > h.capacity {
                write(tui, h.alternate, data.cast_mut());
                write(tui, h.pos, len);
                reovim_tui_flush_buf(tui);
                return;
            }
        }
        let pos = read::<usize>(tui, h.pos);
        if len != 0 {
            ptr::copy_nonoverlapping(data, tui.byte_add(h.buf + pos).cast(), len);
        }
        write(tui, h.pos, pos + len);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_out_len(tui: Tui, data: *const u8) {
    if !data.is_null() {
        unsafe {
            reovim_tui_out(tui, data, CStr::from_ptr(data.cast()).to_bytes().len());
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_out_printf(tui: Tui, limit: usize, fmt: *const u8, args: Tui) {
    unsafe {
        let h = &reovim_tui_output;
        if h.capacity - read::<usize>(tui, h.pos) < limit {
            reovim_tui_flush_buf(tui);
        }
        let pos = read::<usize>(tui, h.pos);
        let printed = reovim_tui_vprint(tui.byte_add(h.buf + pos).cast(), limit, fmt, args);
        if printed > 0 {
            write(tui, h.pos, pos + printed as usize);
        }
    }
}

unsafe fn should_invisible(tui: Tui) -> bool {
    unsafe {
        let h = &reovim_tui_output;
        read::<bool>(tui, h.busy) || read::<bool>(tui, h.want_invisible)
    }
}
unsafe fn sync(tui: Tui) -> bool {
    unsafe {
        read::<bool>(tui, reovim_tui_output.sync_output)
            && read::<bool>(tui, reovim_tui_modes.sync_mode)
    }
}
unsafe fn cursor_cap(tui: Tui, what: i32, buf: &mut [u8]) -> usize {
    unsafe {
        let text = *cap(tui, what);
        if text.is_null() {
            return 0;
        }
        terminfo_fmt(
            buf.as_mut_ptr(),
            buf.as_mut_ptr().add(buf.len()),
            text,
            &mut [Param::default(); 9],
        )
    }
}
unsafe fn flush_buf_start(tui: Tui, buf: &mut [u8; 32]) -> usize {
    unsafe {
        let h = &reovim_tui_output;
        if sync(tui) {
            let seq = b"\x1b[?2026h";
            buf[..seq.len()].copy_from_slice(seq);
            return seq.len();
        }
        if read::<bool>(tui, h.invisible) {
            return 0;
        }
        write(tui, h.invisible, true);
        cursor_cap(tui, h.hide, buf)
    }
}
unsafe fn flush_buf_end(tui: Tui, buf: &mut [u8; 32]) -> usize {
    unsafe {
        let h = &reovim_tui_output;
        let mut offset = 0;
        if sync(tui) {
            let seq = b"\x1b[?2026l";
            buf[..seq.len()].copy_from_slice(seq);
            offset = seq.len();
        }
        let hide = should_invisible(tui);
        if read::<bool>(tui, h.invisible) != hide {
            write(tui, h.invisible, hide);
            offset += cursor_cap(
                tui,
                if hide { h.hide } else { h.normal },
                &mut buf[offset..],
            );
        }
        offset
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_flush_buf(tui: Tui) {
    unsafe {
        let h = &reovim_tui_output;
        let len = read::<usize>(tui, h.pos);
        if len == 0 && read::<bool>(tui, h.invisible) == should_invisible(tui) {
            return;
        }
        let mut pre = [0; 32];
        let mut post = [0; 32];
        let mut data = read::<*mut u8>(tui, h.alternate);
        if data.is_null() {
            data = tui.byte_add(h.buf).cast();
        }
        let pre_len = flush_buf_start(tui, &mut pre);
        let post_len = flush_buf_end(tui, &mut post);
        let parts = [
            ApiString {
                data: pre.as_mut_ptr(),
                size: pre_len,
            },
            ApiString { data, size: len },
            ApiString {
                data: post.as_mut_ptr(),
                size: post_len,
            },
        ];
        let file: Tui = read(tui, h.screenshot);
        if file.is_null() {
            reovim_tui_write(tui, parts.as_ptr(), 3, c"flush_buf".as_ptr().cast());
        } else {
            for part in parts {
                #[cfg(windows)]
                let size = part.size as u32 as usize;
                #[cfg(not(windows))]
                let size = part.size;
                fwrite(part.data.cast(), size, 1, file);
            }
        }
        write(tui, h.alternate, ptr::null_mut::<u8>());
        write(tui, h.pos, 0usize);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_busy_start(tui: Tui) {
    unsafe {
        write(tui, reovim_tui_output.busy, true);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_busy_stop(tui: Tui) {
    unsafe {
        write(tui, reovim_tui_output.busy, false);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_bell(tui: Tui) {
    unsafe {
        super::out(tui, b"\x07");
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_visual_bell(tui: Tui) {
    unsafe {
        if read::<bool>(tui, reovim_tui_output.screen_or_tmux) {
            super::out(tui, b"\x1bg");
        } else {
            super::out(tui, b"\x1b[?5h");
            reovim_tui_flush_buf(tui);
            uv_sleep(100);
            super::out(tui, b"\x1b[?5l");
        }
        reovim_tui_flush_buf(tui);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_ui_send(tui: Tui, content: ApiString) {
    unsafe {
        reovim_tui_write(tui, &content, 1, c"tui_ui_send".as_ptr().cast());
    }
}

pub(super) unsafe fn spaces(tui: Tui, mut left: usize) {
    unsafe {
        let h = &reovim_tui_output;
        loop {
            let pos = read::<usize>(tui, h.pos);
            let copied = left.min(h.capacity - pos);
            ptr::write_bytes(tui.byte_add(h.buf + pos).cast::<u8>(), b' ', copied);
            write(tui, h.pos, pos + copied);
            left -= copied;
            if left == 0 {
                return;
            }
            reovim_tui_flush_buf(tui);
        }
    }
}
