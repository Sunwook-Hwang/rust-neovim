//! Vim position conversion shares Rust list and Unicode traversal.
use super::*;
#[repr(C)]
pub struct PositionHost {
    evaluator: *const EvaluatorHost,
    result: *mut Position,
    current_window: *const *mut u8,
    visual_active: *const bool,
    visual: *const Position,
    pub(super) offsets: [usize; 5],
    mark_number: usize,
    pub(super) line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    pub(super) line_length: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    mark: unsafe extern "C" fn(*mut c_void, *mut c_void, i32) -> *const u8,
}
unsafe fn characters(h: &PositionHost, buffer: *mut u8, line: i32) -> i32 {
    unsafe {
        let e = &*(*h.evaluator).expression;
        crate::text_unicode::reovim_text_clusters(
            (h.line)(buffer.cast(), line),
            0,
            false,
            e.breaks,
            *e.arabic != 0 && *e.termbidi == 0,
        )
    }
}
/// # Safety
/// Native window/mark layouts and persistent position storage obey var2fpos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_var2fpos(
    host: *const PositionHost,
    tv: *const Value,
    dollar: bool,
    number: *mut i32,
    charcol: bool,
    window: *mut u8,
) -> *mut Position {
    unsafe {
        let h = &*host;
        let v = &*(*(*h.evaluator).expression).value;
        let pos = h.result;
        let buffer = *window.add(h.offsets[0]).cast::<*mut u8>();
        if (*tv).kind == LIST {
            let list = (*tv).data.list;
            if list.is_null() {
                return ptr::null_mut();
            }
            let mut error = false;
            (*pos).line = crate::value::reovim_tv_list_find_nr(v, list, 0, &mut error) as i32;
            if error || (*pos).line <= 0 || (*pos).line > *buffer.add(h.offsets[4]).cast::<i32>() {
                return ptr::null_mut();
            }
            (*pos).column = crate::value::reovim_tv_list_find_nr(v, list, 1, &mut error) as i32;
            if error {
                return ptr::null_mut();
            }
            let length = if charcol {
                characters(h, buffer, (*pos).line)
            } else {
                (h.line_length)(buffer.cast(), (*pos).line)
            };
            let item = crate::value::reovim_tv_list_find(v, list, 1);
            if !item.is_null()
                && (*item).value.kind == STRING
                && !(*item).value.data.string.is_null()
                && std::ffi::CStr::from_ptr((*item).value.data.string.cast()).to_bytes() == b"$"
            {
                (*pos).column = length + 1;
            }
            if (*pos).column == 0 || (*pos).column > length + 1 {
                return ptr::null_mut();
            }
            (*pos).column -= 1;
            (*pos).added = crate::value::reovim_tv_list_find_nr(v, list, 2, &mut error) as i32;
            if error {
                (*pos).added = 0;
            }
            return pos;
        }
        let mut buf = [0u8; 65];
        let name = crate::value::reovim_tv_get_string_buf_chk(v, tv, buf.as_mut_ptr());
        if name.is_null() {
            return ptr::null_mut();
        }
        (*pos).line = 0;
        let cursor = window.add(h.offsets[1]).cast::<Position>();
        if *name == b'.' {
            ptr::copy(cursor, pos, 1);
        } else if *name == b'v' && *name.add(1) == 0 {
            ptr::copy(
                if *h.visual_active && window == *h.current_window {
                    h.visual
                } else {
                    cursor
                },
                pos,
                1,
            );
        } else if *name == b'\'' {
            let markname = i32::from(*name.add(1));
            let mark = (h.mark)(buffer.cast(), window.cast(), markname);
            if mark.is_null() || (*mark.cast::<Position>()).line <= 0 {
                return ptr::null_mut();
            }
            ptr::copy(mark.cast::<Position>(), pos, 1);
            if (markname as u8).is_ascii_uppercase() || (markname as u8).is_ascii_digit() {
                *number = *mark.add(h.mark_number).cast::<i32>();
            }
        }
        if (*pos).line != 0 {
            if charcol {
                (*pos).column = parser::reovim_buf_byteidx_to_charidx(
                    h.evaluator,
                    buffer.cast(),
                    (*pos).line,
                    (*pos).column,
                );
            }
            return pos;
        }
        (*pos).added = 0;
        if *name == b'w' && dollar {
            h.check_cursor(window.cast());
            (*pos).column = 0;
            if *name.add(1) == b'0' {
                h.update_top(window.cast());
                (*pos).line = (*window.add(h.offsets[2]).cast::<i32>()).max(1);
                return pos;
            } else if *name.add(1) == b'$' {
                h.validate_bottom(window.cast());
                let bottom = *window.add(h.offsets[3]).cast::<i32>();
                (*pos).line = if bottom > 0 { bottom - 1 } else { 0 };
                return pos;
            }
        } else if *name == b'$' {
            if dollar {
                (*pos).line = *buffer.add(h.offsets[4]).cast::<i32>();
                (*pos).column = 0;
            } else {
                (*pos).line = (*cursor).line;
                (*pos).column = if charcol {
                    characters(h, buffer, (*cursor).line)
                } else {
                    (h.line_length)(buffer.cast(), (*cursor).line)
                };
            }
            return pos;
        }
        ptr::null_mut()
    }
}
crate::foundations::layout!(
    reovim_position_layout,
    PositionHost {
        evaluator,
        result,
        current_window,
        visual_active,
        visual,
        offsets,
        mark_number,
        line,
        line_length,
        mark
    }
);

impl PositionHost {
    #[inline]
    pub(crate) unsafe fn check_cursor(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::reovim_check_cursor_moved(
                a0,
                (*(*(*self.evaluator).window_owner).mouse).viewport,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn update_top(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::scroll::reovim_update_topline(
                a0,
                (*(*(*(*self.evaluator).window_owner).mouse).viewport).scroll,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_bottom(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::reovim_validate_botline_win(
                a0,
                (*(*(*self.evaluator).window_owner).mouse).viewport,
            )
        }
    }
}
