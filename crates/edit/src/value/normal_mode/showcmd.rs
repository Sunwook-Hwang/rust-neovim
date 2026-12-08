//! Normal-mode command display, including Visual selection sizes.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisualShowcmd {
    Block { lines: i32, cols: i64 },
    Lines(i32),
    Chars { chars: i32, bytes: i32 },
}

fn format_visual_showcmd_into(out: &mut [u8], spec: VisualShowcmd) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut tmp = [0u8; CAPACITY];
    let n = match spec {
        VisualShowcmd::Block { lines, cols } => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{lines}x{cols}"))
        }
        VisualShowcmd::Lines(lines) => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{lines}"))
        }
        VisualShowcmd::Chars { chars, bytes } if chars == bytes => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{chars}"))
        }
        VisualShowcmd::Chars { chars, bytes } => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{chars}-{bytes}"))
        }
    };
    let take = n.min(out.len() - 1);
    out[..take].copy_from_slice(&tmp[..take]);
    out[take] = 0;
    take
}

const COLS: usize = 10;
const CAPACITY: usize = 41;

/// Safe Rust runtime state for `'showcmd'` push/pop buffer and display flags,
/// replacing `OLD_SHOWCMD_BUF`, `SHOWCMD_IS_CLEAR`, and `SHOWCMD_VISUAL` `SyncCell`s.
struct ShowcmdState {
    saved: [u8; CAPACITY],
    is_clear: bool,
    visual: bool,
}

impl ShowcmdState {
    const fn new() -> Self {
        Self {
            saved: [0; CAPACITY],
            is_clear: true,
            visual: false,
        }
    }

    fn push_from_cstr(&mut self, src: &[u8]) {
        let len = src.len().min(CAPACITY - 1);
        self.saved[..len].copy_from_slice(&src[..len]);
        self.saved[len] = 0;
    }

    fn pop_into_slice(&self, dst: &mut [u8]) -> usize {
        if dst.is_empty() {
            return 0;
        }
        let saved_len = self
            .saved
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(CAPACITY - 1);
        let len = saved_len.min(dst.len() - 1);
        dst[..len].copy_from_slice(&self.saved[..len]);
        dst[len] = 0;
        len
    }
}

std::thread_local! {
    static SHOWCMD_STATE: core::cell::RefCell<ShowcmdState> =
        const { core::cell::RefCell::new(ShowcmdState::new()) };
}

#[inline]
fn with_showcmd_state<R>(f: impl FnOnce(&mut ShowcmdState) -> R) -> R {
    SHOWCMD_STATE.with(|cell| f(&mut cell.borrow_mut()))
}

/// Unwind-safe RAII guard that temporarily clears global `'showbreak'` and window-local
/// `w_p_sbr` while measuring Visual-block virtual columns, restoring both on drop.
struct ShowbreakGuard {
    saved_global: *mut u8,
    saved_local: *mut u8,
}

fn swap_showbreak(global: *mut u8, local: *mut u8) -> (*mut u8, *mut u8) {
    let prev_local = crate::value::normal_mode::retired::callbacks::with_curwin_mut(|w| {
        let prev = w.read(reovim_state::typed_refs::win::SHOWBREAK);
        w.write(reovim_state::typed_refs::win::SHOWBREAK, local);
        prev
    });
    // SAFETY: Single-threaded editor runtime; `host::showbreak()` is a live `*mut *mut u8`.
    let prev_global = unsafe { crate::value::normal_mode::host::showbreak().replace(global) };
    (prev_global, prev_local)
}

impl ShowbreakGuard {
    fn clear_for_block_measure() -> Self {
        let empty = crate::value::normal_mode::host::empty_option();
        let (saved_global, saved_local) = swap_showbreak(empty, empty);
        Self {
            saved_global,
            saved_local,
        }
    }
}

impl Drop for ShowbreakGuard {
    fn drop(&mut self) {
        let _ = swap_showbreak(self.saved_global, self.saved_local);
    }
}

fn with_showcmd_buf_mut<R>(f: impl FnOnce(&mut [u8]) -> R) -> R {
    // SAFETY: Single-threaded editor runtime; `host::showcmd()` points to `CAPACITY`-byte `showcmd_buf`.
    let buf = unsafe {
        core::slice::from_raw_parts_mut(crate::value::normal_mode::host::showcmd(), CAPACITY)
    };
    f(buf)
}

fn showcmd_cstr_len(buf: &[u8]) -> usize {
    buf.iter()
        .position(|&b| b == 0)
        .unwrap_or(buf.len().saturating_sub(1))
}

fn enabled() -> bool {
    crate::value::normal_mode::retired::callbacks::read_global::<i32, _>(
        &crate::startup::globals_retired::p_sc,
    ) != 0
}

fn showcmd_location() -> u8 {
    crate::value::normal_mode::retired::callbacks::with_option_bytes(
        &crate::startup::globals_retired::p_sloc,
        |bytes| bytes.first().copied().unwrap_or(0),
    )
}

use crate::input::prompt::external_messages as external;

fn limit() -> usize {
    if external() { CAPACITY - 1 } else { COLS }
}

fn display_showcmd_statusline(clear: bool) {
    if clear {
        crate::value::normal_mode::retired::callbacks::with_curwin_mut(|w| {
            w.write(reovim_state::typed_refs::win::REDR_STATUS, true);
        });
        return;
    }
    crate::value::normal_mode::retired::callbacks::with_curwin_mut(|w| {
        // SAFETY: Single-threaded editor runtime; `w` is the live current window.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_stl_win_redr_status(w.as_ptr());
        }
    });
    crate::value::normal_mode::retired::callbacks::set_cursor();
}

fn display_showcmd_tabline(clear: bool) {
    if clear {
        reovim_base::editor_globals::set_redraw_tabline(true);
        return;
    }
    // SAFETY: Single-threaded editor runtime; tabline grid state is initialized.
    unsafe {
        crate::upcalls_l6_grid::reovim_upcall_l6g_stl_draw_tabline();
    }
    crate::value::normal_mode::retired::callbacks::set_cursor();
}

fn display_showcmd_grid(clear: bool, text: &core::ffi::CStr) {
    // SAFETY: Single-threaded editor runtime; `command_height` is a live `i32` global.
    if unsafe { *crate::message::host::command_height() } == 0 {
        return;
    }
    // SAFETY: Single-threaded editor runtime; message grid state is live.
    unsafe {
        crate::message::reovim_msg_grid_validate();
    }
    let pad_bytes = b"          \0";
    let sc_col = reovim_base::editor_globals::sc_col();
    // SAFETY: Single-threaded editor runtime; message grid view, rows, and highlight are live.
    unsafe {
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(
            crate::message::host::view(),
            *crate::message::host::rows() - 1,
        );
        let hl = crate::upcalls_l6_screen::reovim_upcall_l6s_screen_message_highlight();
        let width = if clear {
            0
        } else {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                sc_col,
                text.as_ptr().cast(),
                -1,
                hl,
            )
        };
        let pad = &pad_bytes[(width.max(0) as usize).min(COLS)..];
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
            sc_col + width,
            pad.as_ptr(),
            -1,
            hl,
        );
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
    }
}

pub fn reovim_display_showcmd() {
    let mut copy = [0u8; CAPACITY];
    let clear = with_showcmd_buf_mut(|buf| {
        copy.copy_from_slice(buf);
        buf[0] == 0
    });
    with_showcmd_state(|s| s.is_clear = clear);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&copy).unwrap_or(c"");
    match showcmd_location() {
        b's' => display_showcmd_statusline(clear),
        b't' => display_showcmd_tabline(clear),
        _ if external() => crate::value::normal_mode::retired::callbacks::showcmd_message(cstr),
        _ => display_showcmd_grid(clear, cstr),
    }
}
use reovim_display_showcmd as display_showcmd;

fn count_visual_chars(
    line_cstr: &core::ffi::CStr,
    end_offset: usize,
    inclusive_end: bool,
) -> (i32, i32) {
    let bytes = line_cstr.to_bytes_with_nul();
    let mut offset = 0usize;
    let mut chars = 0i32;
    let mut byte_count = 0i32;
    while offset < end_offset || (offset == end_offset && inclusive_end) {
        chars += 1;
        let tail = core::ffi::CStr::from_bytes_with_nul(&bytes[offset..]).unwrap_or(c"");
        let len = crate::value::normal_mode::retired::callbacks::char_len(tail);
        if len == 0 {
            byte_count += 1;
            break;
        }
        byte_count += len;
        offset = offset.saturating_add(len as usize);
        if offset >= bytes.len() {
            break;
        }
    }
    (chars, byte_count)
}

fn selection_is_exclusive() -> bool {
    crate::value::normal_mode::retired::callbacks::with_option_bytes(
        &crate::startup::globals_retired::p_sel,
        |bytes| bytes.first().copied() == Some(b'e'),
    )
}

fn measure_visual_chars(first: &Pos, last: &Pos, inclusive_end: bool) -> (i32, i32) {
    // SAFETY: Single-threaded editor runtime; `first` and `last` lie on the same live buffer line.
    let (line_cstr, end_offset) = unsafe {
        let p = crate::value::normal_mode::retired::ml_get_pos(first);
        let end = crate::value::normal_mode::retired::ml_get_pos(last);
        if p > end {
            return (0, 0);
        }
        let cstr = core::ffi::CStr::from_ptr(p.cast());
        (cstr, (end as usize) - (p as usize))
    };
    count_visual_chars(line_cstr, end_offset, inclusive_end)
}

fn selection_size() {
    let cur = crate::value::normal_mode::retired::callbacks::cursor_pos();
    let anchor = crate::value::normal_mode::retired::callbacks::visual_pos();
    let cursor_last = (anchor.line, anchor.col, anchor.extra) < (cur.line, cur.col, cur.extra);
    let (top_line, bottom_line) = if cursor_last {
        (anchor.line, cur.line)
    } else {
        (cur.line, anchor.line)
    };
    let (top, _) = crate::value::normal_mode::retired::callbacks::fold_range(top_line);
    let (_, bottom) = crate::value::normal_mode::retired::callbacks::fold_range(bottom_line);
    let lines = bottom - top + 1;
    let spec = if reovim_base::editor_globals::visual_mode() == CTRL_V {
        let _guard = ShowbreakGuard::clear_for_block_measure();
        let (mut left, mut right) = (0, 0);
        let (mut cur_copy, mut anchor_copy) = (cur, anchor);
        crate::value::normal_mode::retired::callbacks::vcols(
            &mut cur_copy,
            &mut anchor_copy,
            &mut left,
            &mut right,
        );
        VisualShowcmd::Block {
            lines,
            cols: i64::from(right) - i64::from(left) + 1,
        }
    } else if reovim_base::editor_globals::visual_mode() == i32::from(b'V')
        || anchor.line != cur.line
    {
        VisualShowcmd::Lines(lines)
    } else {
        let (first, last) = if cursor_last {
            (&anchor, &cur)
        } else {
            (&cur, &anchor)
        };
        let (chars, bytes) = measure_visual_chars(first, last, !selection_is_exclusive());
        VisualShowcmd::Chars { chars, bytes }
    };
    let cap = limit().min(CAPACITY - 1);
    with_showcmd_buf_mut(|out| {
        let _ = format_visual_showcmd_into(out, spec);
        out[cap] = 0;
    });
}

pub fn reovim_clear_showcmd() {
    if !enabled() {
        return;
    }
    let show_visual = crate::value::normal_mode::retired::callbacks::visual_active()
        && !crate::input::buffer::reovim_char_avail();
    if show_visual {
        selection_size();
        with_showcmd_state(|s| s.visual = true);
    } else {
        with_showcmd_buf_mut(|buf| buf[0] = 0);
        let already_clear = with_showcmd_state(|s| {
            s.visual = false;
            s.is_clear
        });
        if already_clear {
            return;
        }
    }
    display_showcmd();
}
pub(super) use reovim_clear_showcmd as clear_showcmd;

/// Pure Safe Rust sliding-window append for `'showcmd'`.
/// Keeps the trailing bytes of `buf[..current_len]` + `extra` that fit within `limit`
/// (and `buf.len() - 1`), NUL-terminates `buf`, and returns the new byte length.
pub(crate) fn append_showcmd_tail(
    buf: &mut [u8],
    current_len: usize,
    extra: &[u8],
    limit: usize,
) -> usize {
    if buf.is_empty() {
        return 0;
    }
    let cap = limit.min(buf.len() - 1);
    let cur = current_len.min(buf.len() - 1);
    let appended = extra.len().min(cap);
    let keep = (cap - appended).min(cur);
    buf.copy_within((cur - keep)..cur, 0);
    buf[keep..keep + appended].copy_from_slice(&extra[extra.len() - appended..]);
    buf[keep + appended] = 0;
    keep + appended
}

fn is_ignored_showcmd_key(c: i32) -> bool {
    if c >= 0 {
        return false;
    }
    // SAFETY: Single-threaded editor runtime; `showcmd_ignored` is a static 0-terminated array.
    unsafe {
        let mut p = crate::value::normal_mode::host::showcmd_ignored();
        while *p != 0 {
            if *p == c {
                return true;
            }
            p = p.add(1);
        }
    }
    false
}

fn chartab_bytes() -> &'static [u8; 256] {
    // SAFETY: Single-threaded editor runtime; `chartab()` points to the static 256-byte `g_chartab`.
    unsafe { &*crate::value::expression::text::chartab().cast::<[u8; 256]>() }
}

fn with_transchar_bytes<R>(c: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    // SAFETY: Single-threaded editor runtime; `transchar(c)` returns a NUL-terminated buffer.
    let bytes = unsafe {
        let translated = crate::value::normal_mode::retired::transchar(c);
        core::ffi::CStr::from_ptr(translated.cast()).to_bytes()
    };
    let normalized = if bytes == b" " { b"<20>" } else { bytes };
    f(normalized)
}

pub fn reovim_add_to_showcmd(c: i32) -> bool {
    if !enabled()
        || reovim_base::editor_globals::msg_silent() != 0
        || reovim_base::editor_globals::ex_normal_busy() != 0
    {
        return false;
    }
    if with_showcmd_state(|s| core::mem::replace(&mut s.visual, false)) {
        with_showcmd_buf_mut(|buf| buf[0] = 0);
    }
    if is_ignored_showcmd_key(c) {
        return false;
    }
    let lim = limit();
    if c > 0x7f && crate::unicode::isprint_with_chartab(c, chartab_bytes()) {
        let mut encoded = [0u8; 7];
        let n = crate::unicode::char2bytes_slice(c, &mut encoded);
        with_showcmd_buf_mut(|buf| {
            let len = showcmd_cstr_len(buf);
            let _ = append_showcmd_tail(buf, len, &encoded[..n], lim);
        });
    } else {
        with_transchar_bytes(c, |extra| {
            with_showcmd_buf_mut(|buf| {
                let len = showcmd_cstr_len(buf);
                let _ = append_showcmd_tail(buf, len, extra, lim);
            });
        });
    }
    if crate::input::buffer::reovim_char_avail() {
        return false;
    }
    display_showcmd();
    true
}
pub(super) use reovim_add_to_showcmd as add_to_showcmd;

pub fn reovim_add_to_showcmd_c(c: i32) {
    reovim_add_to_showcmd(c);
    crate::value::normal_mode::retired::callbacks::set_cursor();
}

pub fn reovim_del_from_showcmd(count: i32) {
    if !enabled() {
        return;
    }
    with_showcmd_buf_mut(|buf| {
        let len = showcmd_cstr_len(buf);
        buf[len.saturating_sub(count as usize)] = 0;
    });
    if !crate::input::buffer::reovim_char_avail() {
        display_showcmd();
    }
}
pub(super) use reovim_del_from_showcmd as del_from_showcmd;

pub fn reovim_push_showcmd() {
    if enabled() {
        with_showcmd_buf_mut(|buf| {
            let cstr = core::ffi::CStr::from_bytes_until_nul(buf).unwrap_or(c"");
            with_showcmd_state(|s| s.push_from_cstr(cstr.to_bytes()));
        });
    }
}

pub fn reovim_pop_showcmd() {
    if enabled() {
        with_showcmd_buf_mut(|dst| {
            with_showcmd_state(|s| {
                let _ = s.pop_into_slice(dst);
            });
        });
        display_showcmd();
    }
}

#[cfg(test)]
mod showcmd_safe_tests {
    use super::{VisualShowcmd, format_visual_showcmd_into};

    #[test]
    fn formats_block_line_and_char_visual_showcmd() {
        let mut buf = [0xAAu8; 41];
        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Block { lines: 3, cols: 12 });
        assert_eq!(&buf[..n], b"3x12");
        assert_eq!(buf[n], 0);

        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Lines(42));
        assert_eq!(&buf[..n], b"42");
        assert_eq!(buf[n], 0);

        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Chars { chars: 5, bytes: 5 });
        assert_eq!(&buf[..n], b"5");
        assert_eq!(buf[n], 0);

        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Chars { chars: 3, bytes: 9 });
        assert_eq!(&buf[..n], b"3-9");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 4];
        let n = format_visual_showcmd_into(
            &mut tiny,
            VisualShowcmd::Block {
                lines: 12,
                cols: 34,
            },
        );
        assert_eq!(n, 3);
        assert_eq!(&tiny[..4], b"12x\0");
    }

    #[test]
    fn append_showcmd_tail_slides_window_and_nul_terminates() {
        let mut buf = [0u8; 16];
        buf[..3].copy_from_slice(b"abc");
        let n = super::append_showcmd_tail(&mut buf, 3, b"de", 10);
        assert_eq!(n, 5);
        assert_eq!(&buf[..6], b"abcde\0");

        let n = super::append_showcmd_tail(&mut buf, n, b"1234567", 10);
        assert_eq!(n, 10);
        assert_eq!(&buf[..11], b"cde1234567\0");

        let n = super::append_showcmd_tail(&mut buf, n, b"ABCDEFGHIJKLM", 10);
        assert_eq!(n, 10);
        assert_eq!(&buf[..11], b"DEFGHIJKLM\0");
    }

    #[test]
    fn count_visual_chars_handles_ascii_utf8_and_inclusive_eol() {
        assert_eq!(super::count_visual_chars(c"abcdef", 3, false), (3, 3));
        assert_eq!(super::count_visual_chars(c"abcdef", 3, true), (4, 4));
        assert_eq!(super::count_visual_chars(c"aé", 1, true), (2, 3));
        assert_eq!(super::count_visual_chars(c"", 0, true), (1, 1));
        assert_eq!(super::count_visual_chars(c"", 0, false), (0, 0));
    }

    #[test]
    fn showcmd_state_push_pop_and_current_oap_guard_unwind() {
        let mut st = super::ShowcmdState::new();
        assert!(st.is_clear);
        assert!(!st.visual);

        st.push_from_cstr(b"3dw");
        let mut out = [0xAAu8; super::CAPACITY];
        let len = st.pop_into_slice(&mut out);
        assert_eq!(len, 3);
        assert_eq!(&out[..4], b"3dw\0");

        // Truncates safely to dst.len() - 1.
        let mut tiny = [0xAAu8; 3];
        let len2 = st.pop_into_slice(&mut tiny);
        assert_eq!(len2, 2);
        assert_eq!(&tiny[..3], b"3d\0");

        // CurrentOapGuard restores previous pointer even across unwind.
        let sentinel = core::ptr::without_provenance_mut::<core::ffi::c_void>(0x1234);
        assert!(super::super::with_normal_runtime(|r| r
            .current_oap
            .is_null()));
        let _ = std::panic::catch_unwind(|| {
            let _guard = super::super::CurrentOapGuard::push(sentinel);
            assert_eq!(
                super::super::with_normal_runtime(|r| r.current_oap),
                sentinel
            );
            panic!("simulated normal_enter panic");
        });
        assert!(super::super::with_normal_runtime(|r| r
            .current_oap
            .is_null()));
    }
}
