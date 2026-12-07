//! Version messages, column-major argument lists, and the startup introduction.
use crate::{
    allocation::{xfree, xmalloc},
    message::{
        msg_putchar, reovim_msg_ext_set_kind as msg_ext_set_kind, reovim_msg_puts as msg_puts,
    },
    os_shell::utfc_ptr2len,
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
    utf8::reovim_utf_ptr2char as utf_ptr2char,
};
use core::ffi::{CStr, c_char, c_void};
use core::ptr;

use crate::ffi::libc_ext::snprintf;
use crate::startup::globals_retired;

const fn rows_ptr() -> *const i32 {
    globals_retired::Rows.get().cast_const().cast::<i32>()
}

const fn columns_ptr() -> *const i32 {
    globals_retired::Columns.get().cast_const().cast::<i32>()
}

const fn got_int_ptr() -> *const bool {
    globals_retired::got_int.get().cast_const().cast::<bool>()
}

const fn p_verbose_ptr() -> *const i64 {
    globals_retired::p_verbose.get().cast_const().cast::<i64>()
}

const fn starting_ptr() -> *const i32 {
    globals_retired::starting.get().cast_const().cast::<i32>()
}

use super::retired::{intro_message, list_lua_version, list_version};

fn text(s: &CStr) -> *const u8 {
    s.as_ptr().cast()
}

/// # Safety
/// `s` points to an editor string that lives across message output.
pub unsafe extern "C-unwind" fn reovim_version_msg_wrap(s: *const u8, wrap: bool) {
    // SAFETY: Caller guarantees `s` is a valid NUL-terminated string and editor globals are live.
    unsafe {
        let width = vim_strsize(s) + if wrap { 2 } else { 0 };
        let columns = *columns_ptr();
        if !*got_int_ptr()
            && width < columns
            && reovim_base::editor_globals::msg_col() + width >= columns
            && *s != b'\n'
        {
            msg_putchar(10);
        }
        if !*got_int_ptr() {
            if wrap {
                msg_puts(text(c"["));
            }
            msg_puts(s);
            if wrap {
                msg_puts(text(c"]"));
            }
        }
    }
}

/// # Safety
/// The array has `size` live strings or a null sentinel for negative sizes.
pub unsafe extern "C-unwind" fn reovim_list_in_columns(
    items: *const *const u8,
    size: i32,
    current: i32,
) {
    // SAFETY: Caller guarantees `items` holds `size` strings or a null sentinel and globals are live.
    unsafe {
        let mut count = 0;
        let mut width = 0;
        while if size >= 0 {
            count < size
        } else {
            !(*items.add(count as usize)).is_null()
        } {
            let item = *items.add(count as usize);
            width = width.max(vim_strsize(item) + if count == current { 2 } else { 0 });
            count += 1;
        }
        width += 1;
        let columns = *columns_ptr();
        if columns < width {
            for i in 0..count {
                reovim_version_msg_wrap(*items.add(i as usize), i == current);
                if reovim_base::editor_globals::msg_col() > 0 && i + 1 < count {
                    msg_putchar(10);
                }
            }
            return;
        }
        let cols = (columns + 1) / width;
        let rows = count / cols + i32::from(count % cols != 0);
        let mut cur_row = 1;
        for i in 0..rows * cols {
            if *got_int_ptr() {
                break;
            }
            let idx = i / cols + i % cols * rows;
            if idx >= count {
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
            msg_puts(*items.add(idx as usize));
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

/// # Safety
/// `args` is the NUL-terminated Ex argument and the extension is kUIMessages.
pub unsafe extern "C-unwind" fn reovim_ex_version(args: *const u8, messages: i32) {
    unsafe {
        if *args == 0 {
            if !ui_has(messages) {
                msg_putchar(10);
            }
            list_version();
        }
    }
}

#[repr(C)]
pub struct VersionInfo {
    pub(super) long: *const u8,
    pub(super) build_type: *const u8,
    pub(super) versions: *const *const u8,
    pub(super) count: usize,
    pub(super) cflags: *const u8,
    pub(super) sys_vimrc: *const u8,
    pub(super) vim_dir: *const u8,
    pub(super) runtime_dir: *const u8,
    pub(super) translate: unsafe extern "C" fn(*const u8) -> *mut u8,
}

/// # Safety
/// All version strings have static storage, `versions` holds `count` items.
pub unsafe extern "C-unwind" fn reovim_list_version(info: &VersionInfo) {
    // SAFETY: Caller guarantees `info` pointers are valid static strings and globals are live.
    unsafe {
        msg_ext_set_kind(text(c"list_cmd"));
        msg_puts(info.long);
        msg_putchar(10);
        msg_puts(info.build_type);
        msg_putchar(10);
        list_lua_version();
        if *p_verbose_ptr() > 0 {
            msg_putchar(10);
            msg_puts(text(c"Vim versions: "));
            for i in 0..info.count {
                if i != 0 {
                    msg_puts(text(c", "));
                }
                msg_puts(*info.versions.add(i));
            }
            if !info.cflags.is_null() {
                msg_putchar(10);
                msg_puts(info.cflags);
            }
            reovim_version_msg_wrap(text(c"\n\n"), false);
            for (label, path, unconditional) in [
                (c"   system vimrc file: \"", info.sys_vimrc, true),
                (c"  fall-back for $VIM: \"", info.vim_dir, false),
                (c" f-b for $VIMRUNTIME: \"", info.runtime_dir, false),
            ] {
                if !path.is_null() && (unconditional || *path != 0) {
                    reovim_version_msg_wrap((info.translate)(text(label)).cast_const(), false);
                    reovim_version_msg_wrap(path, false);
                    reovim_version_msg_wrap(text(c"\"\n"), false);
                }
            }
        }
        let hint = if *p_verbose_ptr() > 0 {
            c"\nRun :checkhealth for more info"
        } else if *starting_ptr() != 0 {
            c"\nRun \"nvim -V1 -v\" for more info"
        } else {
            c"\nRun \":verbose version\" for more info"
        };
        reovim_version_msg_wrap(text(hint), false);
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

#[repr(C)]
pub struct IntroInfo {
    pub(super) lines: *const *const u8,
    pub(super) count: usize,
    pub(super) laststatus: i64,
    pub(super) frame_height: i32,
    pub(super) major: *const u8,
    pub(super) minor: *const u8,
    pub(super) translate: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub(super) line: unsafe extern "C" fn(i32, *const u8, bool, bool),
}

/// # Safety
/// The native message array and build strings stay live during grid rendering.
pub unsafe extern "C" fn reovim_intro_message(colon: bool, info: &IntroInfo) {
    // SAFETY: Caller guarantees `info` arrays/strings and screen dimensions are valid.
    unsafe {
        let available = if info.laststatus > 1 {
            info.frame_height
        } else {
            *rows_ptr()
        };
        let first_row = (available - (info.count as i32 - 1)).max(0) / 2;
        if !colon && (first_row < 2 || *columns_ptr() < 50) {
            return;
        }
        for i in 0..info.count {
            let row = first_row + i as i32;
            let line = *info.lines.add(i);
            let mut msg = line;
            let mut owned = ptr::null_mut();
            if *line != 0 {
                msg = (info.translate)(line).cast_const();
                if CStr::from_ptr(line.cast())
                    .to_bytes()
                    .windows(4)
                    .any(|w| w == b"news")
                {
                    let n = snprintf(ptr::null_mut(), 0, msg, info.major, info.minor);
                    assert!(n > 0);
                    let size = n as usize + 1;
                    owned = xmalloc(size).cast();
                    snprintf(owned, size, msg, info.major, info.minor);
                    msg = owned;
                }
            }
            if *msg != 0 && row < *rows_ptr() - 1 {
                (info.line)(row, msg, colon, i < 3);
            }
            if !owned.is_null() {
                xfree(owned.cast());
            }
        }
    }
}

/// # Safety
/// A live screen grid and NUL-terminated translated message are supplied.
/// Native UTF routines define character lengths, including combining marks.
pub unsafe extern "C" fn reovim_do_intro_line(
    row: i32,
    msg: *const u8,
    colon: bool,
    logo: bool,
    multigrid: i32,
    start: unsafe extern "C" fn(bool, i32),
    special_key: unsafe extern "C" fn() -> i32,
) {
    // SAFETY: Caller guarantees live screen grid, NUL-terminated `msg`, and valid callbacks.
    unsafe {
        let mut col = ((*columns_ptr() - vim_strsize(msg)) / 2).max(0);
        start(!colon && ui_has(multigrid), row);
        let attr = |s: &CStr| syn_id2attr(syn_name2id(text(s)));
        let identifier = attr(c"Identifier");
        let nontext = attr(c"NonText");
        let special = attr(c"Special");
        let string = attr(c"String");
        let mut p = msg;
        let separated = utfc_ptr2len(p) == 3 && utf_ptr2char(p) == 0x2500;
        let version = CStr::from_ptr(p.cast()).to_bytes().starts_with(b"rvim ");
        let mut seen_diagonal = false;
        while *p != 0 {
            let len;
            if logo {
                len = utfc_ptr2len(p);
                let mut color = 0;
                if *p >= 0x80 {
                    seen_diagonal |= len == 3 && utf_ptr2char(p) == 0x2572;
                    color = if seen_diagonal { string } else { special };
                }
                col += grid_line_puts(col, p, len, color);
            } else if separated || version {
                len = if separated { 3 } else { 1 };
                col += grid_line_puts(col, p, len, if separated { nontext } else { string });
            } else {
                let mut end = p;
                while *end != 0 && (end == p || (*end != b'<' && *end.sub(1) != b'>')) {
                    end = end.add(utfc_ptr2len(end) as usize);
                }
                len = end.offset_from(p) as i32;
                let span = core::slice::from_raw_parts(p, len as usize);
                if *p == b'<' {
                    col += grid_line_puts(col, p, len, special_key());
                } else if let Some(prefix) = span
                    .iter()
                    .position(|&b| b == b':')
                    .filter(|_| *end == b'<')
                {
                    col += grid_line_puts(col, p, prefix as i32, 0);
                    col += grid_line_puts(col, p.add(prefix), 1, special_key());
                    col +=
                        grid_line_puts(col, p.add(prefix + 1), len - prefix as i32 - 1, identifier);
                } else {
                    col += grid_line_puts(col, p, len, 0);
                }
            }
            p = p.add(len as usize);
        }
        grid_line_flush();
    }
}

#[cfg(test)]
mod intro_tests {
    use super::should_show_intro;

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
}
