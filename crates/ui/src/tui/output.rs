//! Buffer terminal output and flush complete control sequences with cursor visibility updates.
use super::{Tui, read, write};
use crate::{
    decoration::ApiString,
    terminfo::{Param, terminfo_fmt},
};
use core::{ffi::CStr, ptr};

#[repr(C)]
pub(super) struct Output {
    pub(super) buf: usize,
    pub(super) capacity: usize,
    pub(super) pos: usize,
    pub(super) alternate: usize,
    pub(super) defs: usize,
    pub(super) rgb: usize,
    pub(super) sync_output: usize,
    pub(super) invisible: usize,
    pub(super) busy: usize,
    pub(super) want_invisible: usize,
    pub(super) screenshot: usize,
    pub(super) screen_or_tmux: usize,
    pub(super) caps: i32,
    pub(super) normal: i32,
    pub(super) hide: i32,
    pub(super) fg: i32,
    pub(super) bg: i32,
}
use crate::ffi::libc_ext::fwrite;
use crate::runtime_rs::uv::os;

pub(super) unsafe fn cap(tui: Tui, what: i32) -> *mut *const u8 {
    unsafe {
        tui.byte_add(super::retired::output_host().defs)
            .cast::<*const u8>()
            .add(what as usize)
    }
}
pub(super) unsafe extern "C" fn reovim_tui_terminfo_set_str(tui: Tui, what: i32, val: *const u8) {
    unsafe {
        *cap(tui, what) = val;
    }
}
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
fn colorterm_has_truecolor(colorterm: Option<&[u8]>) -> bool {
    matches!(colorterm, Some(b"truecolor" | b"24bit"))
}
pub(super) unsafe extern "C" fn reovim_tui_term_has_truecolor(
    tui: Tui,
    colorterm: *const u8,
) -> bool {
    // SAFETY: `colorterm` is either null or a live NUL-terminated env string; `tui` is a live TUI instance.
    unsafe {
        let colorterm_bytes = if colorterm.is_null() {
            None
        } else {
            Some(CStr::from_ptr(colorterm.cast()).to_bytes())
        };
        let h = super::retired::output_host();
        colorterm_has_truecolor(colorterm_bytes)
            || read::<bool>(tui, h.rgb)
            || !(*cap(tui, h.fg)).is_null() && !(*cap(tui, h.bg)).is_null()
    }
}

pub(super) unsafe extern "C" fn reovim_tui_terminfo_print(
    tui: Tui,
    what: i32,
    params: *mut [Param; 9],
) {
    unsafe {
        let h = super::retired::output_host();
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
pub(super) unsafe extern "C" fn reovim_tui_terminfo_out(tui: Tui, what: i32) {
    unsafe {
        reovim_tui_terminfo_print(tui, what, &mut [Param::default(); 9]);
    }
}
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

pub(super) unsafe extern "C" fn reovim_tui_out(tui: Tui, data: *const u8, len: usize) {
    unsafe {
        let h = super::retired::output_host();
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
pub(super) unsafe extern "C" fn reovim_tui_out_len(tui: Tui, data: *const u8) {
    if !data.is_null() {
        unsafe {
            reovim_tui_out(tui, data, CStr::from_ptr(data.cast()).to_bytes().len());
        }
    }
}
struct StackOut<const N: usize> {
    buf: [u8; N],
    len: usize,
    overflow: Option<Vec<u8>>,
}

impl<const N: usize> StackOut<N> {
    #[inline]
    const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
            overflow: None,
        }
    }

    #[inline]
    fn as_slice(&self) -> &[u8] {
        match &self.overflow {
            Some(v) => v.as_slice(),
            None => &self.buf[..self.len],
        }
    }
}

impl<const N: usize> core::fmt::Write for StackOut<N> {
    #[inline]
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let bytes = s.as_bytes();
        if let Some(v) = &mut self.overflow {
            v.extend_from_slice(bytes);
            return Ok(());
        }
        if self.len + bytes.len() <= N {
            self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
            self.len += bytes.len();
        } else {
            let mut v = Vec::with_capacity(self.len + bytes.len());
            v.extend_from_slice(&self.buf[..self.len]);
            v.extend_from_slice(bytes);
            self.overflow = Some(v);
        }
        Ok(())
    }
}

pub(in crate::tui) unsafe fn out_fmt(tui: Tui, args: core::fmt::Arguments<'_>) {
    let mut buf = StackOut::<128>::new();
    let _ = core::fmt::Write::write_fmt(&mut buf, args);
    let bytes = buf.as_slice();
    unsafe {
        reovim_tui_out(tui, bytes.as_ptr(), bytes.len());
    }
}

unsafe fn should_invisible(tui: Tui) -> bool {
    unsafe {
        let h = super::retired::output_host();
        read::<bool>(tui, h.busy) || read::<bool>(tui, h.want_invisible)
    }
}
unsafe fn sync(tui: Tui) -> bool {
    unsafe {
        read::<bool>(tui, super::retired::output_host().sync_output)
            && read::<bool>(tui, super::retired::modes().sync_mode)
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
        let h = super::retired::output_host();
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
        let h = super::retired::output_host();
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
pub(super) unsafe extern "C" fn reovim_tui_flush_buf(tui: Tui) {
    unsafe {
        let h = super::retired::output_host();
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
            super::retired::tui_write(tui, parts.as_ptr(), 3, c"flush_buf".as_ptr().cast());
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
pub(super) unsafe extern "C" fn reovim_tui_busy_start(tui: Tui) {
    unsafe {
        write(tui, super::retired::output_host().busy, true);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_busy_stop(tui: Tui) {
    unsafe {
        write(tui, super::retired::output_host().busy, false);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_bell(tui: Tui) {
    unsafe {
        super::out(tui, b"\x07");
    }
}
pub(super) unsafe extern "C" fn reovim_tui_visual_bell(tui: Tui) {
    unsafe {
        if read::<bool>(tui, super::retired::output_host().screen_or_tmux) {
            super::out(tui, b"\x1bg");
        } else {
            super::out(tui, b"\x1b[?5h");
            reovim_tui_flush_buf(tui);
            os::sleep_ms(100);
            super::out(tui, b"\x1b[?5l");
        }
        reovim_tui_flush_buf(tui);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_ui_send(tui: Tui, content: ApiString) {
    unsafe {
        super::retired::tui_write(tui, &content, 1, c"tui_ui_send".as_ptr().cast());
    }
}

pub(super) unsafe fn spaces(tui: Tui, mut left: usize) {
    unsafe {
        let h = super::retired::output_host();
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

#[cfg(test)]
mod tests {
    use super::colorterm_has_truecolor;

    #[test]
    fn colorterm_truecolor_detection() {
        assert!(colorterm_has_truecolor(Some(b"truecolor")));
        assert!(colorterm_has_truecolor(Some(b"24bit")));
        assert!(!colorterm_has_truecolor(None));
        assert!(!colorterm_has_truecolor(Some(b"")));
        assert!(!colorterm_has_truecolor(Some(b"256color")));
        assert!(!colorterm_has_truecolor(Some(b"TRUECOLOR")));
    }
}
