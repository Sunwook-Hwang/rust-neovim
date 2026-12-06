//! Effective 'shiftwidth'/'softtabstop', indent queries and smart-indent gates.
use super::indent::retired;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_void};

unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { core::ptr::read(p.cast::<u8>().add(offset).cast()) }
}

/// Effective shiftwidth at a column: 'shiftwidth', or the tabstop there when it is zero.
pub(crate) unsafe fn get_sw_value_col(b: *mut c_void, col: i32, left: bool) -> i32 {
    unsafe {
        let sw = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::SHIFTWIDTH);
        if sw != 0 {
            sw as i32
        } else {
            retired::option_tabstop_at(
                col,
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::TABSTOP_VALUE),
                load(b, retired::B_P_VTS_ARRAY),
                left,
            )
        }
    }
}

pub(crate) unsafe fn get_sw_value(b: *mut c_void) -> i32 {
    unsafe { get_sw_value_col(b, 0, false) }
}

unsafe fn get_sw_value_pos(b: *mut c_void, pos: *mut Position, left: bool) -> i32 {
    unsafe {
        let cursor = retired::current_win()
            .cast::<u8>()
            .add(retired::W_CURSOR)
            .cast::<Position>();
        let saved = *cursor;
        *cursor = *pos;
        let sw = get_sw_value_col(b, retired::nolist_virtcol(), left);
        // The window is still current: the callback only measures the line.
        let cursor = retired::current_win()
            .cast::<u8>()
            .add(retired::W_CURSOR)
            .cast::<Position>();
        *cursor = saved;
        sw
    }
}

pub(crate) unsafe fn get_sw_value_indent(b: *mut c_void, left: bool) -> i32 {
    unsafe {
        let mut pos =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(retired::current_win())
                .read(reovim_state::typed_refs::win::CURSOR);
        pos.col = retired::whitecols_curline() as i32;
        get_sw_value_pos(b, &raw mut pos, left)
    }
}

pub(crate) unsafe fn get_sts_value() -> i32 {
    unsafe {
        let sts = reovim_state::typed_refs::BufferRef::from_raw_unchecked(retired::current_buf())
            .read(reovim_state::typed_refs::buf::SOFT_TABSTOP);
        if sts < 0 {
            get_sw_value(retired::current_buf())
        } else {
            sts as i32
        }
    }
}

unsafe fn buffer_indent(b: *mut c_void, line: *mut u8) -> i32 {
    unsafe {
        retired::option_size(
            line,
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::TABSTOP_VALUE),
            load(b, retired::B_P_VTS_ARRAY),
        )
    }
}

pub(crate) unsafe fn get_indent() -> i32 {
    unsafe { buffer_indent(retired::current_buf(), retired::cursor_line()) }
}

pub(crate) unsafe fn get_indent_lnum(line: i32) -> i32 {
    unsafe { buffer_indent(retired::current_buf(), retired::option_line(line)) }
}

pub(crate) unsafe fn get_indent_buf(b: *mut c_void, line: i32) -> i32 {
    unsafe { buffer_indent(b, retired::option_buf_line(b, line)) }
}

/// Whether a '#' line start keeps preprocessor lines at the left margin.
pub(crate) unsafe fn preprocs_left() -> bool {
    unsafe {
        let b = retired::current_buf();
        let si = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::SMARTINDENT)
            != 0;
        let cin = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::CINDENT)
            != 0;
        (si && !cin)
            || (cin
                && retired::option_in_cinkeys(i32::from(b'#'), i32::from(b' '), true)
                && reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::IND_HASH_COMMENT)
                    == 0)
    }
}

pub(crate) unsafe fn may_do_si() -> bool {
    unsafe {
        let b = retired::current_buf();
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::SMARTINDENT)
            != 0
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::CINDENT)
                == 0
            && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::INDENTEXPR)
                .cast_const()
                == 0
            && retired::paste_flag() == 0
    }
}

pub(crate) unsafe fn emsg_text_too_long() {
    unsafe {
        retired::option_too_long();
        // When not inside a try/catch set got_int to break out of any loop.
        retired::set_got_int_if_not_try();
    }
}

pub(crate) unsafe fn use_indentexpr_for_lisp() -> bool {
    unsafe {
        let b = retired::current_buf();
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::LISP)
            != 0
            && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::INDENTEXPR)
                .cast_const()
                != 0
            && CStr::from_ptr(load::<*const core::ffi::c_char>(b, retired::B_P_LOP)) == c"expr:1"
    }
}
