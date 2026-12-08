//! Version messages, column-major argument lists, and the startup introduction.
use crate::{
    message::{
        msg_putchar, reovim_msg_ext_set_kind as msg_ext_set_kind, reovim_msg_puts as msg_puts,
    },
    text::vim_strsize,
    upcalls_l4_display::{
        reovim_upcall_l4d_hg_syn_id2attr as syn_id2attr,
        reovim_upcall_l4d_hg_syn_name2id as syn_name2id,
    },
    upcalls_l6_grid::{
        reovim_upcall_l6g_grid_line_flush as grid_line_flush,
        reovim_upcall_l6g_grid_line_puts as grid_line_puts,
    },
    upcalls_l6_ui::reovim_upcall_l6u_has as ui_has,
};
use core::ffi::CStr;
use std::ffi::CString;

use crate::startup::globals_retired;

const fn got_int_ptr() -> *const bool {
    globals_retired::got_int.get().cast_const().cast::<bool>()
}

const fn p_verbose_ptr() -> *const i64 {
    globals_retired::p_verbose.get().cast_const().cast::<i64>()
}

use super::retired::{list_lua_version, list_version};

fn text(s: &CStr) -> *const u8 {
    s.as_ptr().cast()
}

fn should_wrap_message(
    got_int: bool,
    width: i32,
    columns: i32,
    msg_col: i32,
    first_byte: Option<u8>,
) -> bool {
    !got_int && width < columns && msg_col + width >= columns && first_byte != Some(b'\n')
}

fn version_msg_wrap(s: &CStr, wrap: bool) {
    let columns = crate::value::window::host::columns_val();
    let first_byte = s.to_bytes().first().copied();
    // SAFETY: `s` is a valid NUL-terminated `&CStr` and editor message/interrupt globals are live.
    unsafe {
        let width = vim_strsize(text(s)) + if wrap { 2 } else { 0 };
        let got_int = *got_int_ptr();
        if should_wrap_message(
            got_int,
            width,
            columns,
            reovim_base::editor_globals::msg_col(),
            first_byte,
        ) {
            msg_putchar(10);
        }
        if !*got_int_ptr() {
            if wrap {
                msg_puts(text(c"["));
            }
            msg_puts(text(s));
            if wrap {
                msg_puts(text(c"]"));
            }
        }
    }
}

fn compute_column_grid(widths: &[i32], current: i32, columns: i32) -> Option<(i32, i32, i32)> {
    let max_width = widths
        .iter()
        .enumerate()
        .map(|(i, &w)| w + if i as i32 == current { 2 } else { 0 })
        .max()
        .unwrap_or(0);
    let width = max_width + 1;
    if columns < width {
        return None;
    }
    let cols = (columns + 1) / width;
    let count = widths.len() as i32;
    let rows = count / cols + i32::from(count % cols != 0);
    Some((width, cols, rows))
}

/// # Safety
/// The array has `size` live strings or a null sentinel for negative sizes.
pub unsafe extern "C-unwind" fn reovim_list_in_columns(
    items: *const *const u8,
    size: i32,
    current: i32,
) {
    if items.is_null() || size == 0 {
        return;
    }
    let columns = crate::value::window::host::columns_val();
    // SAFETY: Caller guarantees `items` holds `size` strings or a null sentinel and globals are live.
    unsafe {
        let mut count = 0usize;
        while if size >= 0 {
            count < size as usize
        } else {
            !(*items.add(count)).is_null()
        } {
            count += 1;
        }
        if count == 0 {
            return;
        }
        let raw_items = core::slice::from_raw_parts(items, count);
        let mut cstrs = Vec::with_capacity(count);
        let mut widths = Vec::with_capacity(count);
        for &ptr in raw_items {
            cstrs.push(CStr::from_ptr(ptr.cast()));
            widths.push(vim_strsize(ptr));
        }
        let Some((width, cols, rows)) = compute_column_grid(&widths, current, columns) else {
            for (i, &s) in cstrs.iter().enumerate() {
                version_msg_wrap(s, i as i32 == current);
                if reovim_base::editor_globals::msg_col() > 0 && i + 1 < cstrs.len() {
                    msg_putchar(10);
                }
            }
            return;
        };
        let mut cur_row = 1;
        for i in 0..rows * cols {
            if *got_int_ptr() {
                break;
            }
            let idx = i / cols + i % cols * rows;
            if idx >= count as i32 {
                if reovim_base::editor_globals::msg_col() > 0 {
                    if cur_row < rows {
                        msg_putchar(10);
                    }
                    cur_row += 1;
                }
                continue;
            }
            if idx == current {
                msg_putchar(91);
            }
            msg_puts(text(cstrs[idx as usize]));
            if idx == current {
                msg_putchar(93);
            }
            if (i + 1) % cols == 0 {
                if reovim_base::editor_globals::msg_col() > 0 && cur_row < rows {
                    msg_putchar(10);
                }
                cur_row += 1;
            } else {
                while reovim_base::editor_globals::msg_col() % width != 0 {
                    msg_putchar(32);
                }
            }
        }
    }
}

pub(super) fn reovim_ex_version(empty_args: bool, messages: i32) {
    if empty_args {
        // SAFETY: `messages` is `kUIMessages` and message/version output runs on the main thread.
        unsafe {
            if !ui_has(messages) {
                msg_putchar(10);
            }
            list_version();
        }
    }
}

pub(super) struct VersionInfo<'a> {
    pub(super) long: &'a CStr,
    pub(super) build_type: &'a CStr,
    pub(super) versions: [&'a CStr; 5],
    pub(super) cflags: Option<&'a CStr>,
    pub(super) sys_vimrc: Option<&'a CStr>,
    pub(super) vim_dir: Option<&'a CStr>,
    pub(super) runtime_dir: Option<&'a CStr>,
}

pub(super) fn reovim_list_version(info: &VersionInfo<'_>) {
    // SAFETY: `info` strings are valid NUL-terminated `&CStr`s and message/option globals are live.
    unsafe {
        msg_ext_set_kind(text(c"list_cmd"));
        msg_puts(text(info.long));
        msg_putchar(10);
        msg_puts(text(info.build_type));
        msg_putchar(10);
        list_lua_version();
        let verbose = *p_verbose_ptr() > 0;
        if verbose {
            msg_putchar(10);
            msg_puts(text(c"Vim versions: "));
            for (i, ver) in info.versions.iter().enumerate() {
                if i != 0 {
                    msg_puts(text(c", "));
                }
                msg_puts(text(ver));
            }
            if let Some(cflags) = info.cflags {
                msg_putchar(10);
                msg_puts(text(cflags));
            }
            version_msg_wrap(c"\n\n", false);
            for (label, path, unconditional) in [
                (c"   system vimrc file: \"", info.sys_vimrc, true),
                (c"  fall-back for $VIM: \"", info.vim_dir, false),
                (c" f-b for $VIMRUNTIME: \"", info.runtime_dir, false),
            ] {
                if let Some(path) = path
                    && (unconditional || !path.to_bytes().is_empty())
                {
                    version_msg_wrap(label, false);
                    version_msg_wrap(path, false);
                    version_msg_wrap(c"\"\n", false);
                }
            }
        }
        let hint = if verbose {
            c"\nRun :checkhealth for more info"
        } else if crate::value::window::host::starting_val() != 0 {
            c"\nRun \"nvim -V1 -v\" for more info"
        } else {
            c"\nRun \":verbose version\" for more info"
        };
        version_msg_wrap(hint, false);
    }
}

/// Pure Safe Rust predicate for whether the startup intro screen should be shown.
pub fn should_show_intro(
    buf_empty: bool,
    named: bool,
    buf_number: i32,
    first_win_id: bool,
    single_window: bool,
    shortmess: &[u8],
    intro_flag: u8,
) -> bool {
    buf_empty
        && !named
        && buf_number == 1
        && first_win_id
        && single_window
        && !shortmess.contains(&intro_flag)
}

pub(super) struct IntroInfo<'a> {
    pub(super) lines: &'a [&'a CStr],
    pub(super) laststatus: i64,
    pub(super) frame_height: i32,
    pub(super) major: &'a [u8],
    pub(super) minor: &'a [u8],
    pub(super) line: fn(i32, &CStr, bool, bool),
}

fn format_intro_news(template: &[u8], major: &[u8], minor: &[u8]) -> Option<CString> {
    if !template.windows(4).any(|w| w == b"news") {
        return None;
    }
    let mut out = Vec::with_capacity(template.len() + major.len() + minor.len());
    let mut rest = template;
    for arg in [major, minor] {
        if let Some(pos) = rest.windows(2).position(|w| w == b"%s") {
            out.extend_from_slice(&rest[..pos]);
            out.extend_from_slice(arg);
            rest = &rest[pos + 2..];
        }
    }
    out.extend_from_slice(rest);
    CString::new(out).ok()
}

pub(super) fn reovim_intro_message(colon: bool, info: &IntroInfo<'_>) {
    let available = if info.laststatus > 1 {
        info.frame_height
    } else {
        crate::value::window::host::rows_val()
    };
    let first_row = (available - (info.lines.len() as i32 - 1)).max(0) / 2;
    if !colon && (first_row < 2 || crate::value::window::host::columns_val() < 50) {
        return;
    }
    for (i, &line) in info.lines.iter().enumerate() {
        let row = first_row + i as i32;
        let bytes = line.to_bytes();
        if bytes.is_empty() {
            continue;
        }
        let formatted = format_intro_news(bytes, info.major, info.minor);
        let msg = formatted.as_deref().unwrap_or(line);
        if !msg.to_bytes().is_empty() && row < crate::value::window::host::rows_val() - 1 {
            (info.line)(row, msg, colon, i < 3);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntroSpanColor {
    Default,
    Identifier,
    NonText,
    Special,
    SpecialKey,
    String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IntroSpan<'a> {
    bytes: &'a [u8],
    color: IntroSpanColor,
}

fn cluster_len(bytes: &[u8], arabic_shaping: bool) -> usize {
    if bytes.is_empty() {
        return 0;
    }
    crate::grapheme::cluster_len_slice::<false>(bytes, arabic_shaping, |c1, c2, state| {
        crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state))
    })
}

fn plan_intro_spans(bytes: &[u8], logo: bool, arabic_shaping: bool) -> Vec<IntroSpan<'_>> {
    let mut spans = Vec::new();
    if bytes.is_empty() {
        return spans;
    }
    let separated = cluster_len(bytes, arabic_shaping) == 3
        && crate::utf8::decode_with_length_slice(bytes).1 == 0x2500;
    let version = bytes.starts_with(b"rvim ");
    let mut seen_diagonal = false;
    let mut pos = 0;
    while pos < bytes.len() {
        let rest = &bytes[pos..];
        let step = if logo {
            let len = cluster_len(rest, arabic_shaping);
            let color = if rest[0] >= 0x80 {
                seen_diagonal |=
                    len == 3 && crate::utf8::decode_with_length_slice(rest).1 == 0x2572;
                if seen_diagonal {
                    IntroSpanColor::String
                } else {
                    IntroSpanColor::Special
                }
            } else {
                IntroSpanColor::Default
            };
            spans.push(IntroSpan {
                bytes: &rest[..len],
                color,
            });
            len
        } else if separated || version {
            let len = if separated { 3.min(rest.len()) } else { 1 };
            spans.push(IntroSpan {
                bytes: &rest[..len],
                color: if separated {
                    IntroSpanColor::NonText
                } else {
                    IntroSpanColor::String
                },
            });
            len
        } else {
            let mut end = pos;
            while end < bytes.len()
                && (end == pos || (bytes[end] != b'<' && bytes[end - 1] != b'>'))
            {
                end += cluster_len(&bytes[end..], arabic_shaping);
            }
            let span = &bytes[pos..end];
            if span[0] == b'<' {
                spans.push(IntroSpan {
                    bytes: span,
                    color: IntroSpanColor::SpecialKey,
                });
            } else if let Some(prefix) = span
                .iter()
                .position(|&b| b == b':')
                .filter(|_| bytes.get(end) == Some(&b'<'))
            {
                spans.push(IntroSpan {
                    bytes: &span[..prefix],
                    color: IntroSpanColor::Default,
                });
                spans.push(IntroSpan {
                    bytes: &span[prefix..prefix + 1],
                    color: IntroSpanColor::SpecialKey,
                });
                spans.push(IntroSpan {
                    bytes: &span[prefix + 1..],
                    color: IntroSpanColor::Identifier,
                });
            } else {
                spans.push(IntroSpan {
                    bytes: span,
                    color: IntroSpanColor::Default,
                });
            }
            end - pos
        };
        if step == 0 {
            break;
        }
        pos += step;
    }
    spans
}

pub(super) fn reovim_do_intro_line(
    row: i32,
    msg: &CStr,
    colon: bool,
    logo: bool,
    multigrid: i32,
    start: unsafe extern "C" fn(bool, i32),
    special_key: unsafe extern "C" fn() -> i32,
) {
    let columns = crate::value::window::host::columns_val();
    let spans = plan_intro_spans(
        msg.to_bytes(),
        logo,
        crate::value::mbyte::arabic_shaping(),
    );
    // SAFETY: Caller supplies a live screen grid and valid `start`/`special_key` callbacks; `msg` is a `&CStr`.
    unsafe {
        let mut col = ((columns - vim_strsize(text(msg))) / 2).max(0);
        start(!colon && ui_has(multigrid), row);
        let identifier = syn_id2attr(syn_name2id(text(c"Identifier")));
        let nontext = syn_id2attr(syn_name2id(text(c"NonText")));
        let special = syn_id2attr(syn_name2id(text(c"Special")));
        let string = syn_id2attr(syn_name2id(text(c"String")));
        for span in spans {
            let color = match span.color {
                IntroSpanColor::Default => 0,
                IntroSpanColor::Identifier => identifier,
                IntroSpanColor::NonText => nontext,
                IntroSpanColor::Special => special,
                IntroSpanColor::SpecialKey => special_key(),
                IntroSpanColor::String => string,
            };
            col += grid_line_puts(col, span.bytes.as_ptr(), span.bytes.len() as i32, color);
        }
        grid_line_flush();
    }
}

#[cfg(test)]
mod intro_tests {
    use super::{
        IntroSpan, IntroSpanColor, compute_column_grid, format_intro_news, plan_intro_spans,
        should_show_intro, should_wrap_message,
    };

    #[test]
    fn should_show_intro_checks_all_conditions() {
        assert!(should_show_intro(
            true,
            false,
            1,
            true,
            true,
            b"filnxtToOF",
            b'I'
        ));
        assert!(!should_show_intro(
            true,
            false,
            1,
            true,
            true,
            b"filnxtToOFI",
            b'I'
        ));
        assert!(!should_show_intro(false, false, 1, true, true, b"", b'I'));
        assert!(!should_show_intro(true, true, 1, true, true, b"", b'I'));
        assert!(!should_show_intro(true, false, 2, true, true, b"", b'I'));
        assert!(!should_show_intro(true, false, 1, false, true, b"", b'I'));
        assert!(!should_show_intro(true, false, 1, true, false, b"", b'I'));
    }

    #[test]
    fn should_wrap_message_checks_bounds_interrupt_and_leading_newline() {
        assert!(should_wrap_message(false, 10, 80, 70, Some(b'a')));
        assert!(!should_wrap_message(true, 10, 80, 70, Some(b'a')));
        assert!(!should_wrap_message(false, 80, 80, 70, Some(b'a')));
        assert!(!should_wrap_message(false, 10, 80, 69, Some(b'a')));
        assert!(!should_wrap_message(false, 10, 80, 70, Some(b'\n')));
        assert!(should_wrap_message(false, 10, 80, 70, None));
    }

    #[test]
    fn compute_column_grid_handles_empty_narrow_and_multi_column() {
        assert_eq!(compute_column_grid(&[], 0, 80), Some((1, 81, 0)));
        assert_eq!(compute_column_grid(&[10, 5], 0, 12), None);
        assert_eq!(compute_column_grid(&[4, 4, 4, 4], 1, 20), Some((7, 3, 2)));
    }

    #[test]
    fn format_intro_news_replaces_placeholders_only_for_news_lines() {
        assert_eq!(
            format_intro_news(b"Config: init.lua", b"0", b"12"),
            None
        );
        assert_eq!(
            format_intro_news(
                b"type  :help news<Enter>     for v%s.%s notes ",
                b"0",
                b"12"
            )
            .as_deref(),
            Some(c"type  :help news<Enter>     for v0.12 notes ")
        );
    }

    #[test]
    fn plan_intro_spans_handles_separator_version_keys_and_logo() {
        let sep = "──".as_bytes();
        assert_eq!(
            plan_intro_spans(sep, false, false),
            vec![
                IntroSpan {
                    bytes: &sep[..3],
                    color: IntroSpanColor::NonText,
                },
                IntroSpan {
                    bytes: &sep[3..6],
                    color: IntroSpanColor::NonText,
                },
            ]
        );
        assert_eq!(
            plan_intro_spans(b"rvim 1", false, false),
            vec![
                IntroSpan {
                    bytes: b"r",
                    color: IntroSpanColor::String
                },
                IntroSpan {
                    bytes: b"v",
                    color: IntroSpanColor::String
                },
                IntroSpan {
                    bytes: b"i",
                    color: IntroSpanColor::String
                },
                IntroSpan {
                    bytes: b"m",
                    color: IntroSpanColor::String
                },
                IntroSpan {
                    bytes: b" ",
                    color: IntroSpanColor::String
                },
                IntroSpan {
                    bytes: b"1",
                    color: IntroSpanColor::String
                },
            ]
        );
        assert_eq!(
            plan_intro_spans(b"type  :help rvim<Enter>  end", false, false),
            vec![
                IntroSpan {
                    bytes: b"type  ",
                    color: IntroSpanColor::Default,
                },
                IntroSpan {
                    bytes: b":",
                    color: IntroSpanColor::SpecialKey,
                },
                IntroSpan {
                    bytes: b"help rvim",
                    color: IntroSpanColor::Identifier,
                },
                IntroSpan {
                    bytes: b"<Enter>",
                    color: IntroSpanColor::SpecialKey,
                },
                IntroSpan {
                    bytes: b"  end",
                    color: IntroSpanColor::Default,
                },
            ]
        );
        let logo = "─╲─".as_bytes();
        assert_eq!(
            plan_intro_spans(logo, true, false),
            vec![
                IntroSpan {
                    bytes: &logo[..3],
                    color: IntroSpanColor::Special,
                },
                IntroSpan {
                    bytes: &logo[3..6],
                    color: IntroSpanColor::String,
                },
                IntroSpan {
                    bytes: &logo[6..9],
                    color: IntroSpanColor::String,
                },
            ]
        );
    }
}
