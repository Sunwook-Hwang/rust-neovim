//! Buffer terminal output and flush complete control sequences with cursor visibility updates.
use super::{Tui, read, write};
use crate::{
    decoration::ApiString,
    ffi::libc_ext::fwrite,
    runtime_rs::uv::os,
    terminfo::{Param, terminfo_fmt},
};
use core::{ffi::CStr, ptr};

const SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
const SYNC_END: &[u8] = b"\x1b[?2026l";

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CursorCapKind {
    Hide,
    Normal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CursorVisibility {
    invisible: bool,
    busy: bool,
    want_invisible: bool,
    sync_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FlushAffixPlan {
    sync_seq: &'static [u8],
    cursor_cap: Option<CursorCapKind>,
}

impl CursorVisibility {
    #[inline]
    const fn should_invisible(self) -> bool {
        self.busy || self.want_invisible
    }

    #[inline]
    const fn needs_flush(self, buffered_len: usize) -> bool {
        buffered_len != 0 || self.invisible != self.should_invisible()
    }

    fn plan_start(&mut self) -> FlushAffixPlan {
        if self.sync_enabled {
            return FlushAffixPlan {
                sync_seq: SYNC_BEGIN,
                cursor_cap: None,
            };
        }
        if self.invisible {
            return FlushAffixPlan {
                sync_seq: &[],
                cursor_cap: None,
            };
        }
        self.invisible = true;
        FlushAffixPlan {
            sync_seq: &[],
            cursor_cap: Some(CursorCapKind::Hide),
        }
    }

    fn plan_end(&mut self) -> FlushAffixPlan {
        let sync_seq = if self.sync_enabled { SYNC_END } else { &[] };
        let hide = self.should_invisible();
        let cursor_cap = if self.invisible != hide {
            self.invisible = hide;
            Some(if hide {
                CursorCapKind::Hide
            } else {
                CursorCapKind::Normal
            })
        } else {
            None
        };
        FlushAffixPlan {
            sync_seq,
            cursor_cap,
        }
    }
}

impl FlushAffixPlan {
    fn write_into(
        self,
        buf: &mut [u8; 32],
        format_cap: impl FnOnce(CursorCapKind, &mut [u8]) -> usize,
    ) -> usize {
        let mut offset = 0;
        if !self.sync_seq.is_empty() {
            buf[..self.sync_seq.len()].copy_from_slice(self.sync_seq);
            offset = self.sync_seq.len();
        }
        if let Some(kind) = self.cursor_cap {
            offset += format_cap(kind, &mut buf[offset..]);
        }
        offset
    }
}

pub(super) unsafe fn cap(tui: Tui, what: i32) -> *mut *const u8 {
    // SAFETY: Caller passes a live `Tui` instance and valid capability index `what`.
    unsafe {
        tui.byte_add(super::retired::output_host().defs)
            .cast::<*const u8>()
            .add(what as usize)
    }
}
pub(super) unsafe extern "C" fn reovim_tui_terminfo_set_str(tui: Tui, what: i32, val: *const u8) {
    // SAFETY: Caller passes a live `Tui` instance, valid capability index `what`, and live `val`.
    unsafe {
        *cap(tui, what) = val;
    }
}
pub(super) unsafe extern "C" fn reovim_tui_terminfo_set_if_empty(
    tui: Tui,
    what: i32,
    val: *const u8,
) {
    // SAFETY: Caller passes a live `Tui` instance, valid capability index `what`, and live `val`.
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
fn has_truecolor(
    colorterm: Option<&[u8]>,
    has_rgb_cap: bool,
    has_fg_cap: bool,
    has_bg_cap: bool,
) -> bool {
    colorterm_has_truecolor(colorterm) || has_rgb_cap || (has_fg_cap && has_bg_cap)
}
pub(super) unsafe extern "C" fn reovim_tui_term_has_truecolor(
    tui: Tui,
    colorterm: *const u8,
) -> bool {
    // SAFETY: `colorterm` is either null or a live NUL-terminated env string; `tui` is a live TUI instance.
    let (colorterm_bytes, has_rgb, has_fg, has_bg) = unsafe {
        let colorterm_bytes = if colorterm.is_null() {
            None
        } else {
            Some(CStr::from_ptr(colorterm.cast()).to_bytes())
        };
        let h = super::retired::output_host();
        (
            colorterm_bytes,
            read::<bool>(tui, h.rgb),
            !(*cap(tui, h.fg)).is_null(),
            !(*cap(tui, h.bg)).is_null(),
        )
    };
    has_truecolor(colorterm_bytes, has_rgb, has_fg, has_bg)
}

pub(super) unsafe extern "C" fn reovim_tui_terminfo_print(
    tui: Tui,
    what: i32,
    params: *mut [Param; 9],
) {
    // SAFETY: Caller passes a live `Tui`, valid capability index `what`, and valid `params`.
    unsafe {
        let h = super::retired::output_host();
        if what as u32 >= h.caps as u32 {
            std::process::abort();
        }
        let text = *cap(tui, what);
        if text.is_null() || *text == 0 {
            return;
        }
        let pos = read::<usize>(tui, h.pos);
        if h.capacity.saturating_sub(pos) > 128 {
            // Expansion may mutate the parameter set before running out of space.
            let mut copy = *params;
            let dst =
                core::slice::from_raw_parts_mut(tui.byte_add(h.buf).cast::<u8>(), h.capacity);
            let range = dst[pos..].as_mut_ptr_range();
            let n = terminfo_fmt(range.start, range.end, text, &mut copy);
            if n != 0 {
                write(tui, h.pos, pos + n);
                return;
            }
        }
        reovim_tui_flush_buf(tui);
        let pos = read::<usize>(tui, h.pos);
        let dst = core::slice::from_raw_parts_mut(tui.byte_add(h.buf).cast::<u8>(), h.capacity);
        let range = dst[pos..].as_mut_ptr_range();
        let n = terminfo_fmt(range.start, range.end, text, params);
        write(tui, h.pos, pos + n);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_terminfo_out(tui: Tui, what: i32) {
    let mut params = [Param::default(); 9];
    // SAFETY: Caller passes a live `Tui` handle and valid capability index `what`.
    unsafe {
        reovim_tui_terminfo_print(tui, what, &mut params);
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
    // SAFETY: Caller passes a live `Tui` handle and valid capability index `what`.
    unsafe {
        reovim_tui_terminfo_print(tui, what, &mut params);
    }
}

pub(super) unsafe extern "C" fn reovim_tui_out(tui: Tui, data: *const u8, len: usize) {
    // SAFETY: Caller passes a live `Tui` and `data` valid for `len` bytes when `len > 0`.
    unsafe {
        let h = super::retired::output_host();
        if len > h.capacity.saturating_sub(read::<usize>(tui, h.pos)) {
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
            let src = core::slice::from_raw_parts(data, len);
            let buf =
                core::slice::from_raw_parts_mut(tui.byte_add(h.buf).cast::<u8>(), h.capacity);
            buf[pos..pos + len].copy_from_slice(src);
        }
        write(tui, h.pos, pos + len);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_out_len(tui: Tui, data: *const u8) {
    if !data.is_null() {
        // SAFETY: Caller passes a live `Tui` and a non-null NUL-terminated C string `data`.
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
    // SAFETY: Caller passes a live `Tui` handle; `bytes` is a valid initialized slice.
    unsafe {
        reovim_tui_out(tui, bytes.as_ptr(), bytes.len());
    }
}

unsafe fn cursor_cap(tui: Tui, what: i32, buf: &mut [u8]) -> usize {
    // SAFETY: Caller guarantees `tui` is a live `Tui` and `what` is a valid capability index.
    unsafe {
        let text = *cap(tui, what);
        if text.is_null() {
            return 0;
        }
        let range = buf.as_mut_ptr_range();
        terminfo_fmt(range.start, range.end, text, &mut [Param::default(); 9])
    }
}

pub(super) unsafe extern "C" fn reovim_tui_flush_buf(tui: Tui) {
    // SAFETY: Caller passes a live `Tui` instance on the UI thread.
    unsafe {
        let h = super::retired::output_host();
        let len = read::<usize>(tui, h.pos);
        let mut visibility = CursorVisibility {
            invisible: read::<bool>(tui, h.invisible),
            busy: read::<bool>(tui, h.busy),
            want_invisible: read::<bool>(tui, h.want_invisible),
            sync_enabled: read::<bool>(tui, h.sync_output)
                && read::<bool>(tui, super::retired::modes().sync_mode),
        };
        if !visibility.needs_flush(len) {
            return;
        }
        let mut pre = [0; 32];
        let mut post = [0; 32];
        let mut data = read::<*mut u8>(tui, h.alternate);
        if data.is_null() {
            data = tui.byte_add(h.buf).cast();
        }
        let cap_id = |kind| match kind {
            CursorCapKind::Hide => h.hide,
            CursorCapKind::Normal => h.normal,
        };
        let pre_len = visibility
            .plan_start()
            .write_into(&mut pre, |kind, dst| cursor_cap(tui, cap_id(kind), dst));
        let post_len = visibility
            .plan_end()
            .write_into(&mut post, |kind, dst| cursor_cap(tui, cap_id(kind), dst));
        write(tui, h.invisible, visibility.invisible);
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
pub unsafe extern "C" fn reovim_tui_busy_start(tui: Tui) {
    // SAFETY: Caller passes a live `Tui` instance on the UI thread.
    unsafe {
        write(tui, super::retired::output_host().busy, true);
    }
}
pub unsafe extern "C" fn reovim_tui_busy_stop(tui: Tui) {
    // SAFETY: Caller passes a live `Tui` instance on the UI thread.
    unsafe {
        write(tui, super::retired::output_host().busy, false);
    }
}
pub unsafe extern "C" fn reovim_tui_bell(tui: Tui) {
    // SAFETY: Caller passes a live `Tui` instance on the UI thread.
    unsafe {
        super::out(tui, b"\x07");
    }
}
pub unsafe extern "C" fn reovim_tui_visual_bell(tui: Tui) {
    // SAFETY: Caller passes a live `Tui` instance on the UI thread.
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
pub unsafe extern "C" fn reovim_tui_ui_send(tui: Tui, content: ApiString) {
    // SAFETY: Caller passes a live `Tui` instance and valid `ApiString` slice.
    unsafe {
        super::retired::tui_write(tui, &content, 1, c"tui_ui_send".as_ptr().cast());
    }
}

pub(super) unsafe fn spaces(tui: Tui, mut left: usize) {
    // SAFETY: Caller passes a live `Tui` instance on the UI thread.
    unsafe {
        let h = super::retired::output_host();
        loop {
            let pos = read::<usize>(tui, h.pos);
            let copied = left.min(h.capacity.saturating_sub(pos));
            let buf =
                core::slice::from_raw_parts_mut(tui.byte_add(h.buf).cast::<u8>(), h.capacity);
            buf[pos..pos + copied].fill(b' ');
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
    use super::{
        CursorCapKind, CursorVisibility, SYNC_BEGIN, SYNC_END, StackOut, colorterm_has_truecolor,
        has_truecolor,
    };
    use core::fmt::Write as _;

    fn encode_cap(kind: CursorCapKind, dst: &mut [u8]) -> usize {
        let seq: &[u8] = match kind {
            CursorCapKind::Hide => b"[HIDE]",
            CursorCapKind::Normal => b"[NORM]",
        };
        dst[..seq.len()].copy_from_slice(seq);
        seq.len()
    }

    #[test]
    fn colorterm_truecolor_detection() {
        assert!(colorterm_has_truecolor(Some(b"truecolor")));
        assert!(colorterm_has_truecolor(Some(b"24bit")));
        assert!(!colorterm_has_truecolor(None));
        assert!(!colorterm_has_truecolor(Some(b"")));
        assert!(!colorterm_has_truecolor(Some(b"256color")));
        assert!(!colorterm_has_truecolor(Some(b"TRUECOLOR")));
    }

    #[test]
    fn truecolor_falls_back_to_rgb_or_fg_bg_caps() {
        assert!(has_truecolor(None, true, false, false));
        assert!(has_truecolor(None, false, true, true));
        assert!(!has_truecolor(None, false, true, false));
        assert!(!has_truecolor(None, false, false, true));
        assert!(has_truecolor(Some(b"truecolor"), false, false, false));
    }

    #[test]
    fn stack_out_handles_inline_and_overflow_writes() {
        let mut out = StackOut::<8>::new();
        write!(out, "abcd").unwrap();
        assert_eq!(out.as_slice(), b"abcd");
        write!(out, "efgh").unwrap();
        assert_eq!(out.as_slice(), b"abcdefgh");
        write!(out, "ijkl").unwrap();
        assert_eq!(out.as_slice(), b"abcdefghijkl");
        write!(out, "!").unwrap();
        assert_eq!(out.as_slice(), b"abcdefghijkl!");
    }

    #[test]
    fn cursor_visibility_non_sync_flush_cycle() {
        let mut vis = CursorVisibility {
            invisible: false,
            busy: false,
            want_invisible: false,
            sync_enabled: false,
        };
        assert!(!vis.needs_flush(0));
        assert!(vis.needs_flush(4));

        let mut pre = [0u8; 32];
        let mut post = [0u8; 32];
        let pre_len = vis.plan_start().write_into(&mut pre, encode_cap);
        assert!(vis.invisible);
        assert_eq!(&pre[..pre_len], b"[HIDE]");

        let post_len = vis.plan_end().write_into(&mut post, encode_cap);
        assert!(!vis.invisible);
        assert_eq!(&post[..post_len], b"[NORM]");
    }

    #[test]
    fn cursor_visibility_sync_flush_keeps_busy_invisible() {
        let mut vis = CursorVisibility {
            invisible: false,
            busy: true,
            want_invisible: false,
            sync_enabled: true,
        };
        assert!(vis.needs_flush(0));

        let mut pre = [0u8; 32];
        let mut post = [0u8; 32];
        let pre_len = vis.plan_start().write_into(&mut pre, encode_cap);
        assert!(!vis.invisible);
        assert_eq!(&pre[..pre_len], SYNC_BEGIN);

        let post_len = vis.plan_end().write_into(&mut post, encode_cap);
        assert!(vis.invisible);
        let mut expected = Vec::from(SYNC_END);
        expected.extend_from_slice(b"[HIDE]");
        assert_eq!(&post[..post_len], expected.as_slice());
    }
}
