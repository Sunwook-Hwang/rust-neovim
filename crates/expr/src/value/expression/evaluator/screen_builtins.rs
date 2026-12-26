//! Screen builtin bounds and UTF-8 traversal are local Rust control.
use super::*;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalRef;

fn coordinates(args: &[Value]) -> (i32, i32) {
    (
        (TypvalRef::from_ref(&args[0]).get_number_or_minus_one() as i32).wrapping_sub(1),
        (TypvalRef::from_ref(&args[1]).get_number_or_minus_one() as i32).wrapping_sub(1),
    )
}

/// Pure Safe Rust UTF-8 first-codepoint decoder for `screenchar()`, matching Neovim's
/// `utf_ptr2char` (`0` for empty, first Unicode scalar, or raw lead byte for invalid UTF-8).
fn first_cell_codepoint(bytes: &[u8]) -> i64 {
    match bytes.utf8_chunks().next() {
        None => 0,
        Some(chunk) => chunk.valid().chars().next().map_or_else(
            || i64::from(chunk.invalid()[0]),
            |ch| i64::from(u32::from(ch)),
        ),
    }
}

/// Pure Safe Rust UTF-8 codepoint decoder for `screenchars()`, matching Neovim's
/// `utf_ptr2char`/`utf_ptr2len` loop (including `[0]` for an empty cell).
fn decode_cell_codepoints(bytes: &[u8]) -> Vec<i64> {
    if bytes.is_empty() {
        return vec![0];
    }
    let mut out = Vec::new();
    for chunk in bytes.utf8_chunks() {
        for ch in chunk.valid().chars() {
            out.push(i64::from(u32::from(ch)));
        }
        for &raw in chunk.invalid() {
            out.push(i64::from(raw));
        }
    }
    out
}

/// The character and the attribute that the screen shows at a place, none outside the screen.
fn screen_cell(args: &[Value]) -> Option<(u32, i32)> {
    let (row, col) = coordinates(args);
    funcs_retired::native::msg_scroll_flush();
    let grid = crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_get_grid_at_coord(row, col);
    grid.cell(
        row.checked_sub(grid.comp_row.get())?,
        col.checked_sub(grid.comp_col.get())?,
    )
}

/// The text of a screen character.
fn cell_text(character: u32, buf: &mut [u8; 33]) -> &[u8] {
    // SAFETY: a screen character with its NUL takes at most 32 bytes.
    unsafe { funcs_retired::native::schar_get(buf.as_mut_ptr(), character) };
    CStr::from_bytes_until_nul(buf).unwrap_or(c"").to_bytes()
}

pub fn reovim_f_screenattr(args: &mut [Value], ret: &mut Value) {
    let attr = screen_cell(args).map_or(-1, |(_, attr)| attr);
    safe_tv::set_number(ret, i64::from(attr));
}

pub fn reovim_f_screenchar(args: &mut [Value], ret: &mut Value) {
    let ch = screen_cell(args).map_or(-1, |(ch, _)| {
        first_cell_codepoint(cell_text(ch, &mut [0; 33]))
    });
    safe_tv::set_number(ret, ch);
}

pub fn reovim_f_screenchars(args: &mut [Value], ret: &mut Value) {
    let cell = screen_cell(args);
    let mut out = safe_tv::ListOut::alloc_ret(ret, -3);
    let Some((ch, _)) = cell else {
        return;
    };
    for cp in decode_cell_codepoints(cell_text(ch, &mut [0; 33])) {
        out.push_number(cp);
    }
}

pub fn reovim_f_screenstring(args: &mut [Value], ret: &mut Value) {
    match screen_cell(args) {
        Some((ch, _)) => safe_tv::set_string_bytes(ret, cell_text(ch, &mut [0; 33])),
        None => {
            ValueMut::from_value(ret).set_empty_string();
        }
    }
}

pub fn reovim_f_screencol(ret: &mut Value) {
    let col = funcs_retired::native::ui_current_col();
    safe_tv::set_number(ret, i64::from(col) + 1);
}

pub fn reovim_f_screenrow(ret: &mut Value) {
    let row = funcs_retired::native::ui_current_row();
    safe_tv::set_number(ret, i64::from(row) + 1);
}

#[path = "screen_builtins_funcs_retired.rs"]
pub(crate) mod screen_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{decode_cell_codepoints, first_cell_codepoint};

    #[test]
    fn decode_cell_codepoints_handles_empty_ascii_and_combining() {
        assert_eq!(first_cell_codepoint(b""), 0);
        assert_eq!(first_cell_codepoint(b"A"), 65);
        assert_eq!(first_cell_codepoint("e\u{0301}".as_bytes()), 0x65);
        assert_eq!(first_cell_codepoint(&[0xff]), 0xff);
        assert_eq!(decode_cell_codepoints(b""), vec![0]);
        assert_eq!(decode_cell_codepoints(b"A"), vec![65]);
        assert_eq!(
            decode_cell_codepoints("e\u{0301}".as_bytes()),
            vec![0x65, 0x0301]
        );
    }
}
