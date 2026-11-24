//! Navigation owns temporary decoration state and preserves live line/regex boundaries.
use super::{
    characters,
    lookup::{self, OFF_B_CAP_PROG},
    retired::{
        HLF_COUNT, HLF_SPB, HLF_SPR, OPT_SPO_FLAG_NOPLAINBUFFER, curwin_ptr,
        entry_spell_suggest_list, got_int_ptr, memline_host, option_host, p_ws_ptr,
        reovim_allocation_host, reovim_mbyte_host, reovim_os_input_host,
        reovim_regex_boundary_host, reovim_spell_navigation_warning, reovim_syntax_host,
        reovim_text_host, spell_expand_need_cap,
    },
};
use crate::{
    allocation, decoration, decoration_lifecycle,
    decoration_retired::reovim_decoration_host,
    garray::GArray,
    input::os,
    options,
    regex::{self, boundaries},
    storage::memline,
    syntax, text,
    value::{
        expression::text as value_text,
        mbyte::{self, Position},
    },
};
use core::{ffi::c_void, mem, ptr};

const OFF_W_BUFFER: usize = 8;
const OFF_W_CURSOR: usize = 136;
const OFF_B_ML_LINE_COUNT: usize = 8;
const OFF_B_P_SPO_FLAGS: usize = 1120;

#[repr(transparent)]
pub struct NavigationHost(pub(super) u8);
unsafe fn field<T>(p: *mut c_void, off: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(off).cast() }
}
unsafe fn buffer(w: *mut c_void) -> *mut c_void {
    unsafe { *field(w, OFF_W_BUFFER) }
}
unsafe fn cursor(w: *mut c_void) -> *mut Position {
    unsafe { field(w, OFF_W_CURSOR) }
}
unsafe fn lines(w: *mut c_void) -> i32 {
    unsafe { *field(buffer(w), OFF_B_ML_LINE_COUNT) }
}
unsafe fn line(w: *mut c_void, n: i32) -> *mut u8 {
    unsafe { memline::reovim_ml_get_buf(buffer(w), n, memline_host() as *const _) }
}
unsafe fn back(base: *const u8, p: *mut u8) -> *mut u8 {
    unsafe {
        p.sub(mbyte::reovim_utf_head_off(base, p.sub(1), &raw const reovim_mbyte_host) as usize + 1)
    }
}
unsafe fn can_syntax(w: *mut c_void, n: i32, col: i32) -> bool {
    unsafe {
        let mut can = false;
        syntax::reovim_syn_get_id(w, n, col, 0, &mut can, 0, &raw const reovim_syntax_host);
        can
    }
}
unsafe fn decor_column(w: *mut c_void, n: i32, previous: *mut i32, col: i32) -> i32 {
    unsafe {
        let dh = &raw const reovim_decoration_host;
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<decoration::DecorState>();
        if *previous != n {
            decoration::reovim_decor_redraw_reset(w, state, dh);
            decoration::reovim_decor_providers_invoke_spell(
                w,
                n - 1,
                col,
                n - 1,
                -1,
                (*dh).provider_host(),
            );
            decoration::reovim_decor_redraw_line(w, n - 1, state, dh);
            *previous = n;
        }
        if col > (*state).col_last {
            decoration::reovim_decor_redraw_col_impl(w, col, 0, false, state, i32::MAX, dh);
        }
        (*state).spell
    }
}
unsafe fn needs_cap(w: *mut c_void, n: i32, col: i32) -> bool {
    unsafe {
        if (*field::<*mut regex::Prog>(characters::syntax(w), OFF_B_CAP_PROG)).is_null() {
            return false;
        }
        let mut result = false;
        let mut input = if col != 0 {
            line(w, n)
        } else {
            ptr::null_mut()
        };
        let mut copy = ptr::null_mut();
        let mut end = 0;
        if col == 0 || text::reovim_text_white_columns(input) >= col as isize {
            if n == 1 {
                result = true;
            } else {
                input = line(w, n - 1);
                if *text::reovim_text_skipwhite(input) == 0 {
                    result = true;
                } else {
                    copy = value_text::reovim_concat_str(
                        &raw const reovim_text_host,
                        input,
                        c" ".as_ptr().cast(),
                    );
                    input = copy;
                    end = text::length(input) as i32;
                }
            }
        } else {
            end = col;
        }
        if end > 0 {
            let mut matched: regex::Match = mem::zeroed();
            matched.prog = *field(characters::syntax(w), OFF_B_CAP_PROG);
            let endpoint = input.add(end as usize);
            let mut p = endpoint;
            loop {
                p = back(input, p);
                if p == input || characters::reovim_spell_isword_nmw(p, w) {
                    break;
                }
                if boundaries::reovim_regex_exec(
                    &mut matched,
                    p,
                    0,
                    &raw const reovim_regex_boundary_host,
                ) && matched.end[0] == endpoint
                {
                    result = true;
                    break;
                }
            }
            *field(characters::syntax(w), OFF_B_CAP_PROG) = matched.prog;
        }
        allocation::reovim_xfree(copy.cast(), &raw const reovim_allocation_host);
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
        let mut found: Position = mem::zeroed();
        let mut found_len = 0;
        let mut attr = HLF_COUNT;
        let has_syntax = syntax::reovim_syntax_present(w, &raw const reovim_syntax_host);
        let mut data: *mut u8 = ptr::null_mut();
        let mut capacity = 0;
        let mut skip = 0;
        let mut capcol: i32 = -1;
        let mut found_one = false;
        let mut wrapped = false;
        let mut n = (*cursor(w)).line;
        let mut decor_line = -1;
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<decoration::DecorState>();
        let saved = ptr::read(state);
        ptr::write(state, mem::zeroed());
        let result = 'search: {
            loop {
                if *got_int_ptr() {
                    break;
                }
                let mut input = line(w, n);
                let mut length =
                    memline::reovim_ml_get_length(buffer(w), n, memline_host() as *const _)
                        as usize;
                if capacity < length + 256 {
                    allocation::reovim_xfree(data.cast(), &raw const reovim_allocation_host);
                    capacity = length + 256;
                    data = allocation::reovim_xmalloc(capacity, &raw const reovim_allocation_host)
                        .cast();
                }
                if n == 1 {
                    capcol = 0;
                }
                if capcol == 0 {
                    capcol = text::reovim_text_white_columns(input) as i32;
                } else if current_line && w == *curwin_ptr() {
                    let column = text::reovim_text_white_columns(input) as i32;
                    if needs_cap(*curwin_ptr(), n, column) {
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
                    } else if *p_ws_ptr() == 0 {
                        break;
                    } else {
                        n = lines(w);
                        wrapped = true;
                        if !options::reovim_shortmess(b's'.into(), option_host() as *const _) {
                            reovim_spell_navigation_warning(true);
                        }
                    }
                    capcol = -1;
                } else {
                    if n < lines(w) {
                        n += 1;
                    } else if *p_ws_ptr() == 0 {
                        break;
                    } else {
                        n = 1;
                        wrapped = true;
                        if !options::reovim_shortmess(b's'.into(), option_host() as *const _) {
                            reovim_spell_navigation_warning(false);
                        }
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
                os::reovim_line_breakcheck(&raw const reovim_os_input_host);
            }
            0
        };
        decoration_lifecycle::reovim_decor_state_free(state);
        ptr::write(state, saved);
        allocation::reovim_xfree(data.cast(), &raw const reovim_allocation_host);
        result
    }
}
unsafe fn word_start(start: i32) -> i32 {
    unsafe {
        let w = *curwin_ptr();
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
unsafe fn expand_cap(col: i32) {
    unsafe {
        let w = *curwin_ptr();
        spell_expand_need_cap = needs_cap(w, (*cursor(w)).line, col);
    }
}
unsafe fn expand(_n: i32, pattern: *mut u8, matches: *mut *mut *mut u8) -> i32 {
    unsafe {
        let mut array: GArray = mem::zeroed();
        entry_spell_suggest_list(&mut array, pattern, 100, spell_expand_need_cap, true);
        *matches = array.data.cast();
        array.len
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies live editor state and preserves original callback and buffer contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t,)*_host:*const NavigationHost)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_spell_navigation_decor,decor_column,(w:*mut c_void,n:i32,d:*mut i32,c:i32)->i32);
export!(reovim_spell_navigation_syntax,can_syntax,(w:*mut c_void,n:i32,c:i32)->bool);
export!(reovim_spell_navigation_move,move_to,(w:*mut c_void,d:i32,b:i32,c:bool,a:*mut i32)->usize);
export!(reovim_spell_navigation_cap,needs_cap,(w:*mut c_void,n:i32,c:i32)->bool);
export!(reovim_spell_navigation_word_start,word_start,(c:i32)->i32);
export!(reovim_spell_navigation_expand_cap,expand_cap,(c:i32)->());
export!(reovim_spell_navigation_expand,expand,(n:i32,p:*mut u8,m:*mut *mut *mut u8)->i32);
