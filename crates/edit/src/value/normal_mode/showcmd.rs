//! Normal-mode command display, including Visual selection sizes.
use super::*;
use crate::garray::string_len;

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

impl ShowbreakGuard {
    fn clear_for_block_measure() -> Self {
        // SAFETY: Single-threaded editor runtime; `curwin` and `'showbreak'` option pointers are live.
        let (saved_global, saved_local) = unsafe {
            let empty = crate::value::normal_mode::host::empty_option();
            let saved_global = crate::value::normal_mode::host::showbreak().replace(empty);
            let saved_local = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_win(),
            )
            .field(reovim_state::typed_refs::FieldOffset::<
                reovim_state::typed_refs::WindowTag,
                *mut u8,
            >::new(1064))
            .replace(empty);
            (saved_global, saved_local)
        };
        Self {
            saved_global,
            saved_local,
        }
    }
}

impl Drop for ShowbreakGuard {
    fn drop(&mut self) {
        // SAFETY: Paired with `clear_for_block_measure`; `curwin` and `'showbreak'` remain live.
        unsafe {
            *crate::value::normal_mode::host::showbreak() = self.saved_global;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_win(),
            )
            .field(reovim_state::typed_refs::FieldOffset::<
                reovim_state::typed_refs::WindowTag,
                *mut u8,
            >::new(1064)) = self.saved_local;
        }
    }
}

fn enabled() -> bool {
    // SAFETY: Single-threaded editor runtime; `p_sc` is a live `i32` option global.
    unsafe {
        *crate::startup::globals_retired::p_sc
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
    }
}

use crate::input::prompt::external_messages as external;

fn limit() -> usize {
    if external() { CAPACITY - 1 } else { COLS }
}

pub fn reovim_display_showcmd() {
    // SAFETY: Single-threaded editor runtime; showcmd buffer, `'showcmdloc'`, `curwin`, and UI
    // grid/message globals are initialized.
    unsafe {
        let clear = *crate::value::normal_mode::host::showcmd() == 0;
        with_showcmd_state(|s| s.is_clear = clear);
        match **crate::startup::globals_retired::p_sloc
            .get()
            .cast_const()
            .cast::<*mut u8>()
        {
            b's' => {
                if clear {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::normal_mode::host::current_win(),
                    )
                    .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_stl_win_redr_status(
                        *crate::value::normal_mode::host::current_win(),
                    );
                    crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
                }
            }
            b't' => {
                if clear {
                    reovim_base::editor_globals::set_redraw_tabline(true);
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_stl_draw_tabline();
                    crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
                }
            }
            _ if external() => crate::value::normal_mode::retired::callbacks::showcmd_message(
                core::ffi::CStr::from_ptr(crate::value::normal_mode::host::showcmd().cast()),
            ),
            _ if *crate::message::host::command_height() != 0 => {
                crate::message::reovim_msg_grid_validate();
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(
                    crate::message::host::view(),
                    *crate::message::host::rows() - 1,
                );
                let width = if clear {
                    0
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                        reovim_base::editor_globals::sc_col(),
                        crate::value::normal_mode::host::showcmd(),
                        -1,
                        crate::upcalls_l6_screen::reovim_upcall_l6s_screen_message_highlight(),
                    )
                };
                let spaces = c"          ".as_ptr().cast::<u8>();
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                    reovim_base::editor_globals::sc_col() + width,
                    spaces.add((width as usize).min(COLS)),
                    -1,
                    crate::upcalls_l6_screen::reovim_upcall_l6s_screen_message_highlight(),
                );
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
            }
            _ => {}
        }
    }
}
use reovim_display_showcmd as display_showcmd;

fn selection_size() {
    // SAFETY: Single-threaded editor runtime; `curwin`, `VIsual`, fold state, buffer lines, and
    // the fixed-size `CAPACITY`-byte `showcmd_buf` global are initialized.
    unsafe {
        let cur = *cursor();
        let anchor = *crate::value::normal_mode::host::visual();
        let cursor_last = (anchor.line, anchor.col, anchor.extra) < (cur.line, cur.col, cur.extra);
        let (mut top, mut bottom) = if cursor_last {
            (anchor.line, cur.line)
        } else {
            (cur.line, anchor.line)
        };
        crate::fold::reovim_fold_has(
            *crate::value::normal_mode::host::current_win(),
            top,
            &mut top,
            ptr::null_mut(),
        );
        crate::fold::reovim_fold_has(
            *crate::value::normal_mode::host::current_win(),
            bottom,
            ptr::null_mut(),
            &mut bottom,
        );
        let lines = bottom - top + 1;
        let out =
            core::slice::from_raw_parts_mut(crate::value::normal_mode::host::showcmd(), CAPACITY);
        let spec = if reovim_base::editor_globals::visual_mode() == CTRL_V {
            let _guard = ShowbreakGuard::clear_for_block_measure();
            let (mut left, mut right) = (0, 0);
            crate::value::normal_mode::retired::callbacks::vcols(
                &mut *cursor(),
                &mut *crate::value::normal_mode::host::visual(),
                &mut left,
                &mut right,
            );
            VisualShowcmd::Block {
                lines,
                cols: i64::from(right) - i64::from(left) + 1,
            }
        } else if reovim_base::editor_globals::visual_mode() == i32::from(b'V')
            || (*crate::value::normal_mode::host::visual()).line != (*cursor()).line
        {
            VisualShowcmd::Lines(lines)
        } else {
            let (first, last) = if cursor_last {
                (crate::value::normal_mode::host::visual(), cursor())
            } else {
                (cursor(), crate::value::normal_mode::host::visual())
            };
            let mut p = crate::value::normal_mode::retired::ml_get_pos(first);
            let end = crate::value::normal_mode::retired::ml_get_pos(last);
            let (mut chars, mut bytes) = (0i32, 0i32);
            while p < end || (p == end && **crate::value::normal_mode::host::selection() != b'e') {
                chars += 1;
                let len = crate::value::normal_mode::retired::callbacks::char_len(
                    core::ffi::CStr::from_ptr(p.cast()),
                );
                if len == 0 {
                    bytes += 1;
                    break;
                }
                bytes += len;
                p = p.add(len as usize);
            }
            VisualShowcmd::Chars { chars, bytes }
        };
        let _ = format_visual_showcmd_into(out, spec);
        *crate::value::normal_mode::host::showcmd().add(limit()) = 0;
    }
}

pub fn reovim_clear_showcmd() {
    if !enabled() {
        return;
    }
    // SAFETY: Single-threaded editor runtime; `VIsual_active` and input buffer globals are initialized.
    let show_visual = unsafe {
        *crate::value::normal_mode::host::visual_active()
            && !crate::input::buffer::reovim_char_avail()
    };
    if show_visual {
        selection_size();
        with_showcmd_state(|s| s.visual = true);
    } else {
        // SAFETY: Single-threaded editor runtime; `showcmd_buf` is a live static buffer.
        unsafe { *crate::value::normal_mode::host::showcmd() = 0 };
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

pub fn reovim_add_to_showcmd(c: i32) -> bool {
    if !enabled()
        || reovim_base::editor_globals::msg_silent() != 0
        || reovim_base::editor_globals::ex_normal_busy() != 0
    {
        return false;
    }
    // SAFETY: Single-threaded editor runtime; `showcmd_buf`, `showcmd_ignored`, `chartab`, and
    // `transchar` static buffer are live and properly NUL-terminated.
    let should_display = unsafe {
        if with_showcmd_state(|s| core::mem::replace(&mut s.visual, false)) {
            *crate::value::normal_mode::host::showcmd() = 0;
        }
        if c < 0 {
            let mut p = crate::value::normal_mode::host::showcmd_ignored();
            while *p != 0 {
                if *p == c {
                    return false;
                }
                p = p.add(1);
            }
        }
        let mut encoded = [0u8; 7];
        let text = if c <= 0x7f
            || !crate::unicode::reovim_isprint(c, crate::value::expression::text::chartab())
        {
            let translated = crate::value::normal_mode::retired::transchar(c);
            if *translated == b' ' {
                ptr::copy_nonoverlapping(c"<20>".as_ptr().cast(), translated, 5);
            }
            translated
        } else {
            crate::unicode::reovim_utf_char2bytes(c, encoded.as_mut_ptr());
            encoded.as_mut_ptr()
        };
        let showcmd_ptr = crate::value::normal_mode::host::showcmd();
        let len = string_len(showcmd_ptr);
        let extra = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let limit = limit();
        let buf_cap = len.max(limit) + 1;
        let showcmd_buf = core::slice::from_raw_parts_mut(showcmd_ptr, buf_cap);
        let _ = append_showcmd_tail(showcmd_buf, len, extra, limit);
        !crate::input::buffer::reovim_char_avail()
    };
    if !should_display {
        return false;
    }
    display_showcmd();
    true
}
pub(super) use reovim_add_to_showcmd as add_to_showcmd;

pub fn reovim_add_to_showcmd_c(c: i32) {
    reovim_add_to_showcmd(c);
    // SAFETY: Single-threaded editor runtime; screen cursor state is initialized.
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor() };
}

pub fn reovim_del_from_showcmd(count: i32) {
    if !enabled() {
        return;
    }
    // SAFETY: Single-threaded editor runtime; `showcmd_buf` is a valid NUL-terminated buffer.
    let should_display = unsafe {
        let len = string_len(crate::value::normal_mode::host::showcmd());
        *crate::value::normal_mode::host::showcmd().add(len.saturating_sub(count as usize)) = 0;
        !crate::input::buffer::reovim_char_avail()
    };
    if should_display {
        display_showcmd();
    }
}
pub(super) use reovim_del_from_showcmd as del_from_showcmd;

pub fn reovim_push_showcmd() {
    if enabled() {
        // SAFETY: Single-threaded editor runtime; `showcmd_buf` is a live NUL-terminated C string.
        let src = unsafe {
            core::ffi::CStr::from_ptr(crate::value::normal_mode::host::showcmd().cast()).to_bytes()
        };
        with_showcmd_state(|s| s.push_from_cstr(src));
    }
}

pub fn reovim_pop_showcmd() {
    if enabled() {
        // SAFETY: Single-threaded editor runtime; `showcmd_buf` has capacity `CAPACITY` bytes.
        let dst = unsafe {
            core::slice::from_raw_parts_mut(crate::value::normal_mode::host::showcmd(), CAPACITY)
        };
        with_showcmd_state(|s| {
            let _ = s.pop_into_slice(dst);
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
