//! Effective 'shiftwidth'/'softtabstop', indent queries and smart-indent gates.
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_void};

#[repr(C)]
pub struct IndentOptionHost {
    pub current_buf: *mut *mut c_void,
    pub current_win: *mut *mut c_void,
    pub paste: *const i32,
    pub trylevel: *const i32,
    pub got_int: *mut bool,
    pub win_cursor: usize,
    pub buf_sw: usize,
    pub buf_sts: usize,
    pub buf_ts: usize,
    pub buf_vts: usize,
    pub buf_si: usize,
    pub buf_cin: usize,
    pub buf_inde: usize,
    pub buf_lisp: usize,
    pub buf_lop: usize,
    pub buf_hash_comment: usize,
    pub tabstop_at: unsafe extern "C" fn(i32, i64, *const i32, bool) -> i32,
    pub indent_size_ts: unsafe extern "C" fn(*const u8, i64, *mut i32) -> i32,
    pub nolist_virtcol: unsafe extern "C" fn() -> i32,
    pub whitecols_curline: unsafe extern "C" fn() -> isize,
    pub cursor_line: unsafe extern "C-unwind" fn() -> *mut u8,
    pub line: unsafe extern "C-unwind" fn(i32) -> *mut u8,
    pub buf_line: unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8,
    pub in_cinkeys: unsafe extern "C" fn(i32, i32, bool) -> bool,
    pub too_long_message: unsafe extern "C-unwind" fn(),
}
const _: () = assert!(core::mem::size_of::<IndentOptionHost>() == 25 * 8);

macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty,)*host:*const IndentOptionHost) -> $ret {
            unsafe { $kernel(&*host,$($arg),*) }
        }
    };
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { core::ptr::read(p.cast::<u8>().add(offset).cast()) }
}
/// Effective shiftwidth at a column: 'shiftwidth', or the tabstop there when it is zero.
unsafe fn get_sw_value_col(h: &IndentOptionHost, b: *mut c_void, col: i32, left: bool) -> i32 {
    unsafe {
        let sw = load::<i64>(b, h.buf_sw);
        if sw != 0 {
            sw as i32
        } else {
            (h.tabstop_at)(col, load(b, h.buf_ts), load(b, h.buf_vts), left)
        }
    }
}
export!(reovim_get_sw_value_col,get_sw_value_col,(b:*mut c_void,col:i32,left:bool) -> i32);
unsafe fn get_sw_value(h: &IndentOptionHost, b: *mut c_void) -> i32 {
    unsafe { get_sw_value_col(h, b, 0, false) }
}
export!(reovim_get_sw_value,get_sw_value,(b:*mut c_void) -> i32);
unsafe fn get_sw_value_pos(
    h: &IndentOptionHost,
    b: *mut c_void,
    pos: *mut Position,
    left: bool,
) -> i32 {
    unsafe {
        let cursor = (*h.current_win)
            .cast::<u8>()
            .add(h.win_cursor)
            .cast::<Position>();
        let saved = *cursor;
        *cursor = *pos;
        let sw = get_sw_value_col(h, b, (h.nolist_virtcol)(), left);
        // The window is still current: the callback only measures the line.
        let cursor = (*h.current_win)
            .cast::<u8>()
            .add(h.win_cursor)
            .cast::<Position>();
        *cursor = saved;
        sw
    }
}
export!(reovim_get_sw_value_pos,get_sw_value_pos,(b:*mut c_void,pos:*mut Position,left:bool) -> i32);
unsafe fn get_sw_value_indent(h: &IndentOptionHost, b: *mut c_void, left: bool) -> i32 {
    unsafe {
        let mut pos = load::<Position>(*h.current_win, h.win_cursor);
        pos.col = (h.whitecols_curline)() as i32;
        get_sw_value_pos(h, b, &raw mut pos, left)
    }
}
export!(reovim_get_sw_value_indent,get_sw_value_indent,(b:*mut c_void,left:bool) -> i32);
unsafe fn get_sts_value(h: &IndentOptionHost) -> i32 {
    unsafe {
        let sts = load::<i64>(*h.current_buf, h.buf_sts);
        if sts < 0 {
            get_sw_value(h, *h.current_buf)
        } else {
            sts as i32
        }
    }
}
export!(reovim_get_sts_value,get_sts_value,() -> i32);
unsafe fn buffer_indent(h: &IndentOptionHost, b: *mut c_void, line: *mut u8) -> i32 {
    unsafe { (h.indent_size_ts)(line, load(b, h.buf_ts), load(b, h.buf_vts)) }
}
unsafe fn get_indent(h: &IndentOptionHost) -> i32 {
    unsafe { buffer_indent(h, *h.current_buf, (h.cursor_line)()) }
}
export!(reovim_get_indent,get_indent,() -> i32);
unsafe fn get_indent_lnum(h: &IndentOptionHost, line: i32) -> i32 {
    unsafe { buffer_indent(h, *h.current_buf, (h.line)(line)) }
}
export!(reovim_get_indent_lnum,get_indent_lnum,(line:i32) -> i32);
unsafe fn get_indent_buf(h: &IndentOptionHost, b: *mut c_void, line: i32) -> i32 {
    unsafe { buffer_indent(h, b, (h.buf_line)(b, line)) }
}
export!(reovim_get_indent_buf,get_indent_buf,(b:*mut c_void,line:i32) -> i32);
/// Whether a '#' line start keeps preprocessor lines at the left margin.
unsafe fn preprocs_left(h: &IndentOptionHost) -> bool {
    unsafe {
        let b = *h.current_buf;
        let si = load::<i32>(b, h.buf_si) != 0;
        let cin = load::<i32>(b, h.buf_cin) != 0;
        (si && !cin)
            || (cin
                && (h.in_cinkeys)(i32::from(b'#'), i32::from(b' '), true)
                && load::<i32>(b, h.buf_hash_comment) == 0)
    }
}
export!(reovim_preprocs_left,preprocs_left,() -> bool);
unsafe fn may_do_si(h: &IndentOptionHost) -> bool {
    unsafe {
        let b = *h.current_buf;
        load::<i32>(b, h.buf_si) != 0
            && load::<i32>(b, h.buf_cin) == 0
            && *load::<*const u8>(b, h.buf_inde) == 0
            && *h.paste == 0
    }
}
export!(reovim_may_do_si,may_do_si,() -> bool);
unsafe fn emsg_text_too_long(h: &IndentOptionHost) {
    unsafe {
        (h.too_long_message)();
        // When not inside a try/catch set got_int to break out of any loop.
        if *h.trylevel == 0 {
            *h.got_int = true;
        }
    }
}
export!(reovim_emsg_text_too_long,emsg_text_too_long,() -> ());
unsafe fn use_indentexpr_for_lisp(h: &IndentOptionHost) -> bool {
    unsafe {
        let b = *h.current_buf;
        load::<i32>(b, h.buf_lisp) != 0
            && *load::<*const u8>(b, h.buf_inde) != 0
            && CStr::from_ptr(load::<*const core::ffi::c_char>(b, h.buf_lop)) == c"expr:1"
    }
}
export!(reovim_use_indentexpr_for_lisp,use_indentexpr_for_lisp,() -> bool);
