//! Navigation owns temporary decoration state and preserves live line/regex boundaries.
use crate::{
    regex_types::Prog,
    spell_characters as characters,
    spell_lookup::{self as lookup, OFF_B_CAP_PROG},
    spell_suggest_drive,
    upcalls::{
        reovim_upcall_l2s_ml_get_buf as ml_get_buf,
        reovim_upcall_l2s_ml_get_buf_len as ml_get_length,
        reovim_upcall_l3_decor_spell_col as decor_spell_col,
        reovim_upcall_l3_decor_state_pop as decor_state_pop,
        reovim_upcall_l3_decor_state_push as decor_state_push,
        reovim_upcall_l3_nav_wrap_warn as nav_wrap_warn,
        reovim_upcall_l3_syn_can_spell as syn_can_spell,
        reovim_upcall_l3_utf_head_off as utf_head_off,
        reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
        reovim_upcall_l6u_syn_present as syntax_present,
    },
};
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;
use reovim_base::{garray::GArray, text};

const HLF_SPB: i32 = 37;
const HLF_SPR: i32 = 39;
const HLF_COUNT: i32 = 76;
const OPT_SPO_FLAG_NOPLAINBUFFER: u32 = 2;

const OFF_W_BUFFER: usize = 8;
const OFF_W_CURSOR: usize = 136;
const OFF_B_ML_LINE_COUNT: usize = 8;
const OFF_B_P_SPO_FLAGS: usize = 1120;

#[allow(non_upper_case_globals)]
static spell_expand_need_cap: SyncCell<bool> = SyncCell::new(false);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Position {
    line: i32,
    col: i32,
    extra: i32,
}

use crate::spell_dictionary::field;
unsafe fn buffer(w: *mut c_void) -> *mut c_void {
    // SAFETY: `w` is a live window pointer with `OFF_W_BUFFER` holding `*mut buf_T`.
    unsafe { *field(w, OFF_W_BUFFER) }
}
unsafe fn cursor(w: *mut c_void) -> *mut Position {
    // SAFETY: `w` is a live window pointer with `OFF_W_CURSOR` holding `pos_T`.
    unsafe { field(w, OFF_W_CURSOR) }
}
unsafe fn lines(w: *mut c_void) -> i32 {
    // SAFETY: `buffer(w)` is a live buffer with `OFF_B_ML_LINE_COUNT`.
    unsafe { *field(buffer(w), OFF_B_ML_LINE_COUNT) }
}
unsafe fn line(w: *mut c_void, n: i32) -> *mut u8 {
    // SAFETY: `buffer(w)` is a live buffer and `n` is a valid 1-based line number.
    unsafe { ml_get_buf(buffer(w), n) }
}
pub(crate) unsafe fn back(base: *const u8, p: *mut u8) -> *mut u8 {
    // SAFETY: `p > base` points within the NUL-terminated UTF-8 line starting at `base`.
    unsafe { p.sub(utf_head_off(base, p.sub(1)) as usize + 1) }
}
use decor_spell_col as decor_column;
use syn_can_spell as can_syntax;
unsafe fn needs_cap(w: *mut c_void, n: i32, col: i32) -> bool {
    // SAFETY: `w` is a live window pointer and `n` is a valid 1-based line number.
    unsafe {
        if (*field::<*mut Prog>(characters::syntax(w), OFF_B_CAP_PROG)).is_null() {
            return false;
        }
        let mut result = false;
        let mut input = if col != 0 {
            line(w, n)
        } else {
            ptr::null_mut()
        };
        let mut copy_buf: Vec<u8> = Vec::new();
        let mut end = 0;
        if col == 0 || text::reovim_text_white_columns(input) >= col as isize {
            if n == 1 {
                result = true;
            } else {
                input = line(w, n - 1);
                if *text::reovim_text_skipwhite(input) == 0 {
                    result = true;
                } else {
                    let prev_bytes = core::ffi::CStr::from_ptr(input.cast()).to_bytes();
                    copy_buf.reserve(prev_bytes.len() + 2);
                    copy_buf.extend_from_slice(prev_bytes);
                    copy_buf.push(b' ');
                    copy_buf.push(0);
                    input = copy_buf.as_mut_ptr();
                    end = (prev_bytes.len() + 1) as i32;
                }
            }
        } else {
            end = col;
        }
        if end > 0 {
            let cap_slot = field::<*mut Prog>(characters::syntax(w), OFF_B_CAP_PROG);
            let mut prog = *cap_slot;
            let endpoint = input.add(end as usize);
            let mut p = endpoint;
            loop {
                p = back(input, p);
                if p == input || characters::reovim_spell_isword_nmw(p, w) {
                    break;
                }
                let mut matched = crate::regex_types::Match::for_prog(prog, false);
                let hit = crate::regex_engine::boundaries::reovim_regex_exec(&mut matched, p, 0)
                    && matched.end[0] == endpoint;
                prog = matched.prog;
                if hit {
                    result = true;
                    break;
                }
            }
            *cap_slot = prog;
        }
        result
    }
}
unsafe fn move_to(
    w: *mut c_void,
    dir: i32,
    behavior: i32,
    current_line: bool,
    attribute: *mut i32,
) -> usize {
    unsafe {
        if characters::reovim_spell_no_check(w) {
            return 0;
        }
        let mut found = Position::default();
        let mut found_len = 0;
        let mut attr = HLF_COUNT;
        let has_syntax = syntax_present(w);
        let mut data_buf: Vec<u8> = Vec::new();
        let mut skip = 0;
        let mut capcol: i32 = -1;
        let mut found_one = false;
        let mut wrapped = false;
        let mut n = (*cursor(w)).line;
        let mut decor_line = -1;
        let saved = decor_state_push();
        let result = 'search: {
            loop {
                if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                    break;
                }
                let mut input = line(w, n);
                let mut length = ml_get_length(buffer(w), n) as usize;
                if data_buf.len() < length + 256 {
                    data_buf.resize(length + 256, 0);
                }
                let data = data_buf.as_mut_ptr();
                if n == 1 {
                    capcol = 0;
                }
                if capcol == 0 {
                    capcol = text::reovim_text_white_columns(input) as i32;
                } else if current_line
                    && w == *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>()
                {
                    let column = text::reovim_text_white_columns(input) as i32;
                    if needs_cap(
                        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                            .cast::<*mut core::ffi::c_void>(),
                        n,
                        column,
                    ) {
                        capcol = column;
                    }
                    input = line(w, n);
                }
                let empty = *text::reovim_text_skipwhite(input) == 0;
                ptr::copy_nonoverlapping(input, data, text::length(input) + 1);
                if n < lines(w) {
                    characters::reovim_spell_cat_line(
                        data.add(text::length(data)),
                        line(w, n + 1),
                        254,
                    );
                }
                let mut p = data.add(skip as usize);
                let end = data.add(length);
                while p < end {
                    if dir == -1
                        && n == (*cursor(w)).line
                        && !wrapped
                        && p.offset_from(data) as i32 >= (*cursor(w)).col
                    {
                        break;
                    }
                    attr = HLF_COUNT;
                    length = lookup::reovim_spell_lookup_check(w, p, &mut attr, &mut capcol, false);
                    if attr != HLF_COUNT
                        && (behavior == 0
                            || (behavior == 1 && attr == HLF_SPB)
                            || (behavior == 2 && attr == HLF_SPR))
                    {
                        if dir == -1
                            || n != (*cursor(w)).line
                            || wrapped
                            || (p.offset_from(data)
                                + if current_line { length as isize } else { 0 })
                                as i32
                                > (*cursor(w)).col
                        {
                            let col = p.offset_from(data) as i32;
                            let no_plain = *field::<u32>(characters::syntax(w), OFF_B_P_SPO_FLAGS)
                                & OPT_SPO_FLAG_NOPLAINBUFFER
                                != 0;
                            let mut allowed = !no_plain;
                            match decor_column(w, n, &mut decor_line, col) {
                                1 => allowed = true,
                                0 => allowed = false,
                                _ => {
                                    if has_syntax {
                                        allowed = can_syntax(w, n, col);
                                    }
                                }
                            }
                            if !allowed {
                                attr = HLF_COUNT;
                            }
                            if allowed {
                                found_one = true;
                                found = Position {
                                    line: n,
                                    col,
                                    extra: 0,
                                };
                                if dir == 1 {
                                    *cursor(w) = found;
                                    if !attribute.is_null() {
                                        *attribute = attr;
                                    }
                                    break 'search length;
                                }
                                if current_line {
                                    found.col += length as i32;
                                }
                                found_len = length;
                            }
                        } else {
                            found_one = true;
                        }
                    }
                    p = p.add(length);
                    capcol -= length as i32;
                }
                if dir == -1 && found.line != 0 {
                    *cursor(w) = found;
                    break 'search found_len;
                }
                if current_line || n == (*cursor(w)).line && wrapped {
                    break;
                }
                if dir == -1 {
                    if n > 1 {
                        n -= 1;
                    } else if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(30).cast::<i32>()
                        == 0
                    {
                        break;
                    } else {
                        n = lines(w);
                        wrapped = true;
                        nav_wrap_warn(true);
                    }
                    capcol = -1;
                } else {
                    if n < lines(w) {
                        n += 1;
                    } else if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(30).cast::<i32>()
                        == 0
                    {
                        break;
                    } else {
                        n = 1;
                        wrapped = true;
                        nav_wrap_warn(false);
                    }
                    if n == (*cursor(w)).line && !found_one {
                        break;
                    }
                    skip = if attr == HLF_COUNT {
                        p.offset_from(end) as i32
                    } else {
                        0
                    };
                    capcol -= 1;
                    if empty {
                        capcol = 0;
                    }
                }
                line_breakcheck();
            }
            0
        };
        decor_state_pop(saved);
        result
    }
}
fn word_start(start: i32) -> i32 {
    // SAFETY: Reads current window/cursor/line on the main editor thread.
    unsafe {
        let w =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>();
        if characters::reovim_spell_no_check(w) {
            return start;
        }
        let input = line(w, (*cursor(w)).line);
        let mut p = input.add(start as usize);
        while p > input {
            p = back(input, p);
            if characters::reovim_spell_isword_nmw(p, w) {
                break;
            }
        }
        let mut col = 0;
        while p > input {
            col = p.offset_from(input) as i32;
            p = back(input, p);
            if !characters::reovim_spell_isword(p, w) {
                break;
            }
            col = 0;
        }
        col
    }
}
fn expand_cap(col: i32) {
    // SAFETY: Reads current window/cursor and updates `spell_expand_need_cap` on the main editor thread.
    unsafe {
        let w =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>();
        *spell_expand_need_cap.get() = needs_cap(w, (*cursor(w)).line, col);
    }
}
fn expand(pattern: &core::ffi::CStr, matches: &mut *mut *mut u8) -> i32 {
    let mut array = GArray {
        len: 0,
        maxlen: 0,
        itemsize: 0,
        growsize: 0,
        data: ptr::null_mut(),
    };
    // SAFETY: `pattern` is NUL-terminated and `reovim_spell_sugdrive_list` initializes `array`.
    unsafe {
        spell_suggest_drive::reovim_spell_sugdrive_list(
            &mut array,
            pattern.as_ptr().cast_mut().cast(),
            100,
            *spell_expand_need_cap.get(),
            true,
        );
    }
    *matches = array.data.cast();
    array.len
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies live editor state and preserves original callback and buffer contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{
    // SAFETY: Caller satisfies the exported spell navigation ABI contract.
    unsafe{$inner($($a),*)}
}
};}
export!(reovim_spell_navigation_move,move_to,(w:*mut c_void,d:i32,b:i32,c:bool,a:*mut i32)->usize);
export!(reovim_spell_navigation_cap,needs_cap,(w:*mut c_void,n:i32,c:i32)->bool);
/// # Safety
/// Called on the main editor thread during spell completion word-start lookup.
pub unsafe extern "C-unwind" fn reovim_spell_navigation_word_start(c: i32) -> i32 {
    word_start(c)
}
/// # Safety
/// Called on the main editor thread during spell completion capitalization check.
pub unsafe extern "C-unwind" fn reovim_spell_navigation_expand_cap(c: i32) {
    expand_cap(c);
}
/// # Safety
/// Native supplies NUL-terminated `p` and writable `m`.
pub unsafe extern "C-unwind" fn reovim_spell_navigation_expand(
    _n: i32,
    p: *mut u8,
    m: *mut *mut *mut u8,
) -> i32 {
    // SAFETY: Caller satisfies the exported spell navigation ABI contract.
    unsafe { expand(core::ffi::CStr::from_ptr(p.cast()), &mut *m) }
}
