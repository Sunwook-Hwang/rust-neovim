//! Buffer terminal output and flush complete control sequences with cursor visibility updates.
use super::Tui;
use crate::{
    runtime_rs::uv::os,
    terminfo::{
        Param,
        entries::{Cap, TermCaps},
        terminfo_fmt,
    },
};
use std::io::Write;

pub(super) const OUTBUF_SIZE: usize = 0xffff;
const SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
const SYNC_END: &[u8] = b"\x1b[?2026l";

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

fn cursor_cap(ti: &TermCaps, kind: CursorCapKind, dst: &mut [u8]) -> usize {
    let cap = match kind {
        CursorCapKind::Hide => Cap::CursorInvisible,
        CursorCapKind::Normal => Cap::CursorNormal,
    };
    ti.get(cap).map_or(0, |text| {
        terminfo_fmt(dst, text, &mut [Param::default(); 9])
    })
}

impl Tui {
    pub(super) fn term_has_truecolor(&self, colorterm: Option<&[u8]>) -> bool {
        has_truecolor(
            colorterm,
            self.ti.has_rgb(),
            self.ti.has(Cap::SetRgbForeground),
            self.ti.has(Cap::SetRgbBackground),
        )
    }

    pub(super) fn terminfo_print(&mut self, what: Cap, params: &mut [Param<'_>; 9]) {
        let Some(text) = self.ti.get(what).filter(|text| !text.is_empty()) else {
            return;
        };
        if OUTBUF_SIZE - self.bufpos > 128 {
            // Expansion may mutate the parameter set before running out of space.
            let mut copy = *params;
            let n = terminfo_fmt(&mut self.buf[self.bufpos..], text, &mut copy);
            if n != 0 {
                self.bufpos += n;
                return;
            }
        }
        self.flush_buf();
        if let Some(text) = self.ti.get(what) {
            self.bufpos += terminfo_fmt(&mut self.buf[self.bufpos..], text, params);
        }
    }
    pub(super) fn terminfo_print_num(&mut self, what: Cap, n1: i32, n2: i32, n3: i32) {
        let mut params = [Param::default(); 9];
        for (param, n) in params.iter_mut().zip([n1, n2, n3]) {
            *param = Param::number(n.into());
        }
        self.terminfo_print(what, &mut params);
    }

    pub(super) fn out(&mut self, data: &[u8]) {
        if data.len() > OUTBUF_SIZE - self.bufpos {
            self.flush_buf();
            if data.len() > OUTBUF_SIZE {
                self.flush_with(Some(data));
                return;
            }
        }
        self.buf[self.bufpos..self.bufpos + data.len()].copy_from_slice(data);
        self.bufpos += data.len();
    }
    pub(super) fn out_fmt(&mut self, args: core::fmt::Arguments<'_>) {
        let mut buf = StackOut::<128>::new();
        let _ = core::fmt::Write::write_fmt(&mut buf, args);
        self.out(buf.as_slice());
    }
    pub(super) fn spaces(&mut self, mut left: usize) {
        loop {
            let n = left.min(OUTBUF_SIZE - self.bufpos);
            self.buf[self.bufpos..self.bufpos + n].fill(b' ');
            self.bufpos += n;
            left -= n;
            if left == 0 {
                return;
            }
            self.flush_buf();
        }
    }

    pub(super) fn flush_buf(&mut self) {
        self.flush_with(None);
    }
    /// Write out `direct`, or the buffer without it, between the sequences that hide the cursor.
    fn flush_with(&mut self, direct: Option<&[u8]>) {
        let body = direct.unwrap_or(&self.buf[..self.bufpos]);
        let mut visibility = CursorVisibility {
            invisible: self.is_invisible,
            busy: self.busy,
            want_invisible: self.want_invisible,
            sync_enabled: self.sync_output && self.has_sync_mode,
        };
        if !visibility.needs_flush(body.len()) {
            return;
        }
        let mut pre = [0; 32];
        let mut post = [0; 32];
        let pre_len = visibility
            .plan_start()
            .write_into(&mut pre, |kind, dst| cursor_cap(&self.ti, kind, dst));
        let post_len = visibility
            .plan_end()
            .write_into(&mut post, |kind, dst| cursor_cap(&self.ti, kind, dst));
        self.is_invisible = visibility.invisible;
        let parts = [&pre[..pre_len], body, &post[..post_len]];
        match &mut self.screenshot {
            None => self.tty.write(&parts, c"flush_buf"),
            Some(file) => {
                for part in parts {
                    let _ = file.write_all(part);
                }
            }
        }
        self.bufpos = 0;
    }

    pub(crate) fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }
    pub(crate) fn ui_send(&mut self, content: &[u8]) {
        self.tty.write(&[content], c"tui_ui_send");
        // The truecolor probe sets a colour, for one.
        self.forget_attrs();
    }

    pub(super) fn terminfo_out(&mut self, what: Cap) {
        self.terminfo_print(what, &mut [Param::default(); 9]);
    }

    pub(crate) fn bell(&mut self) {
        self.out(b"\x07");
    }

    pub(crate) fn visual_bell(&mut self) {
        if self.screen_or_tmux {
            self.out(b"\x1bg");
        } else {
            self.out(b"\x1b[?5h");
            self.flush_buf();
            os::sleep_ms(100);
            self.out(b"\x1b[?5l");
        }
        self.flush_buf();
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
