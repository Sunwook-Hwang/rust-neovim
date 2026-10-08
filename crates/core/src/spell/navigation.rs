//! Navigation owns temporary decoration state and preserves live line/regex boundaries.
use super::{
    characters,
    lookup::{self, LookupHost},
};
use crate::{
    allocation, decoration, decoration_lifecycle,
    garray::GArray,
    input::os::{self, OsHost},
    options,
    regex::{self, boundaries},
    storage::memline::{self, Host as MemlineHost},
    syntax::{self, SyntaxHost},
    text,
    value::{
        expression::text as value_text,
        mbyte::{self, Position},
    },
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct NavigationHost {
    pub lookup: *const LookupHost,
    pub lines: *const MemlineHost,
    pub syntax: *const SyntaxHost,
    pub decorations: *const decoration_lifecycle::Host,
    pub input: *const OsHost,
    pub offsets: [usize; 4],
    pub no_plain: u32,
    pub attribute_count: i32,
    pub interrupted: *const bool,
    pub wrapscan: *const i32,
    pub need_cap: *mut bool,
    pub suggest: unsafe extern "C-unwind" fn(*mut GArray, *mut u8, i32, bool, bool),
    pub warning: unsafe extern "C-unwind" fn(bool),
}
unsafe fn field<T>(p: *mut c_void, off: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(off).cast() }
}
unsafe fn chars(h: &NavigationHost) -> &characters::CharacterHost {
    unsafe { &*(*(*h.lookup).dictionary).characters }
}
unsafe fn buffer(h: &NavigationHost, w: *mut c_void) -> *mut c_void {
    unsafe { *field(w, h.offsets[0]) }
}
unsafe fn cursor(h: &NavigationHost, w: *mut c_void) -> *mut Position {
    unsafe { field(w, h.offsets[1]) }
}
unsafe fn lines(h: &NavigationHost, w: *mut c_void) -> i32 {
    unsafe { *field(buffer(h, w), h.offsets[2]) }
}
unsafe fn line(h: &NavigationHost, w: *mut c_void, n: i32) -> *mut u8 {
    unsafe { memline::reovim_ml_get_buf(buffer(h, w), n, h.lines) }
}
unsafe fn back(h: &NavigationHost, base: *const u8, p: *mut u8) -> *mut u8 {
    unsafe { p.sub(mbyte::reovim_utf_head_off(base, p.sub(1), chars(h).mbyte) as usize + 1) }
}
unsafe fn can_syntax(h: &NavigationHost, w: *mut c_void, n: i32, col: i32) -> bool {
    unsafe {
        let mut can = false;
        syntax::reovim_syn_get_id(w, n, col, 0, &mut can, 0, h.syntax);
        can
    }
}
unsafe fn decor_column(
    h: &NavigationHost,
    w: *mut c_void,
    n: i32,
    previous: *mut i32,
    col: i32,
) -> i32 {
    unsafe {
        let life = &*h.decorations;
        let dh = life.decoration;
        let state = life.state;
        if *previous != n {
            decoration::reovim_decor_redraw_reset(w, state, dh);
            decoration::reovim_decor_providers_invoke_spell(
                w,
                n - 1,
                col,
                n - 1,
                -1,
                (*dh).provider_host,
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
unsafe fn needs_cap(h: &NavigationHost, w: *mut c_void, n: i32, col: i32) -> bool {
    unsafe {
        let d = &*(*h.lookup).dictionary;
        let c = chars(h);
        if (*field::<*mut regex::Prog>(characters::syntax(c, w), (*h.lookup).offsets[1])).is_null()
        {
            return false;
        }
        let mut result = false;
        let mut input = if col != 0 {
            line(h, w, n)
        } else {
            ptr::null_mut()
        };
        let mut copy = ptr::null_mut();
        let mut end = 0;
        if col == 0 || text::reovim_text_white_columns(input) >= col as isize {
            if n == 1 {
                result = true;
            } else {
                input = line(h, w, n - 1);
                if *text::reovim_text_skipwhite(input) == 0 {
                    result = true;
                } else {
                    copy = value_text::reovim_concat_str(c.text, input, c" ".as_ptr().cast());
                    input = copy;
                    end = text::length(input) as i32;
                }
            }
        } else {
            end = col;
        }
        if end > 0 {
            let mut matched: regex::Match = mem::zeroed();
            matched.prog = *field(characters::syntax(c, w), (*h.lookup).offsets[1]);
            let endpoint = input.add(end as usize);
            let mut p = endpoint;
            loop {
                p = back(h, input, p);
                if p == input || characters::reovim_spell_isword_nmw(p, w, c) {
                    break;
                }
                if boundaries::reovim_regex_exec(&mut matched, p, 0, d.regex)
                    && matched.end[0] == endpoint
                {
                    result = true;
                    break;
                }
            }
            *field(characters::syntax(c, w), (*h.lookup).offsets[1]) = matched.prog;
        }
        allocation::reovim_xfree(copy.cast(), d.allocation);
        result
    }
}
unsafe fn move_to(
    h: &NavigationHost,
    w: *mut c_void,
    dir: i32,
    behavior: i32,
    current_line: bool,
    attribute: *mut i32,
) -> usize {
    unsafe {
        let c = chars(h);
        if characters::reovim_spell_no_check(w, c) {
            return 0;
        }
        let mut found: Position = mem::zeroed();
        let mut found_len = 0;
        let mut attr = h.attribute_count;
        let has_syntax = syntax::reovim_syntax_present(w, h.syntax);
        let mut data: *mut u8 = ptr::null_mut();
        let mut capacity = 0;
        let mut skip = 0;
        let mut capcol: i32 = -1;
        let mut found_one = false;
        let mut wrapped = false;
        let mut n = (*cursor(h, w)).line;
        let mut decor_line = -1;
        let state = (*h.decorations).state;
        let saved = ptr::read(state);
        ptr::write(state, mem::zeroed());
        let d = &*(*h.lookup).dictionary;
        let result = 'search: {
            loop {
                if *h.interrupted {
                    break;
                }
                let mut input = line(h, w, n);
                let mut length = memline::reovim_ml_get_length(buffer(h, w), n, h.lines) as usize;
                if capacity < length + 256 {
                    allocation::reovim_xfree(data.cast(), d.allocation);
                    capacity = length + 256;
                    data = allocation::reovim_xmalloc(capacity, d.allocation).cast();
                }
                if n == 1 {
                    capcol = 0;
                }
                if capcol == 0 {
                    capcol = text::reovim_text_white_columns(input) as i32;
                } else if current_line && w == *c.window {
                    let column = text::reovim_text_white_columns(input) as i32;
                    if needs_cap(h, *c.window, n, column) {
                        capcol = column;
                    }
                    input = line(h, w, n);
                }
                let empty = *text::reovim_text_skipwhite(input) == 0;
                ptr::copy_nonoverlapping(input, data, text::length(input) + 1);
                if n < lines(h, w) {
                    characters::reovim_spell_cat_line(
                        data.add(text::length(data)),
                        line(h, w, n + 1),
                        254,
                        c,
                    );
                }
                let mut p = data.add(skip as usize);
                let end = data.add(length);
                while p < end {
                    if dir == -1
                        && n == (*cursor(h, w)).line
                        && !wrapped
                        && p.offset_from(data) as i32 >= (*cursor(h, w)).col
                    {
                        break;
                    }
                    attr = h.attribute_count;
                    length = lookup::reovim_spell_lookup_check(
                        w,
                        p,
                        &mut attr,
                        &mut capcol,
                        false,
                        h.lookup,
                    );
                    if attr != h.attribute_count
                        && (behavior == 0
                            || (behavior == 1 && attr == (*h.lookup).attributes[0])
                            || (behavior == 2 && attr == (*h.lookup).attributes[2]))
                    {
                        if dir == -1
                            || n != (*cursor(h, w)).line
                            || wrapped
                            || (p.offset_from(data)
                                + if current_line { length as isize } else { 0 })
                                as i32
                                > (*cursor(h, w)).col
                        {
                            let col = p.offset_from(data) as i32;
                            let no_plain = *field::<u32>(characters::syntax(c, w), h.offsets[3])
                                & h.no_plain
                                != 0;
                            let mut allowed = !no_plain;
                            match decor_column(h, w, n, &mut decor_line, col) {
                                1 => allowed = true,
                                0 => allowed = false,
                                _ => {
                                    if has_syntax {
                                        allowed = can_syntax(h, w, n, col);
                                    }
                                }
                            }
                            if !allowed {
                                attr = h.attribute_count;
                            }
                            if allowed {
                                found_one = true;
                                found = Position {
                                    line: n,
                                    col,
                                    extra: 0,
                                };
                                if dir == 1 {
                                    *cursor(h, w) = found;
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
                    *cursor(h, w) = found;
                    break 'search found_len;
                }
                if current_line || n == (*cursor(h, w)).line && wrapped {
                    break;
                }
                if dir == -1 {
                    if n > 1 {
                        n -= 1;
                    } else if *h.wrapscan == 0 {
                        break;
                    } else {
                        n = lines(h, w);
                        wrapped = true;
                        if !options::reovim_shortmess(b's'.into(), c.options) {
                            (h.warning)(true);
                        }
                    }
                    capcol = -1;
                } else {
                    if n < lines(h, w) {
                        n += 1;
                    } else if *h.wrapscan == 0 {
                        break;
                    } else {
                        n = 1;
                        wrapped = true;
                        if !options::reovim_shortmess(b's'.into(), c.options) {
                            (h.warning)(false);
                        }
                    }
                    if n == (*cursor(h, w)).line && !found_one {
                        break;
                    }
                    skip = if attr == h.attribute_count {
                        p.offset_from(end) as i32
                    } else {
                        0
                    };
                    capcol -= 1;
                    if empty {
                        capcol = 0;
                    }
                }
                os::reovim_line_breakcheck(h.input);
            }
            0
        };
        decoration_lifecycle::reovim_decor_state_free(state, h.decorations);
        ptr::write(state, saved);
        allocation::reovim_xfree(data.cast(), d.allocation);
        result
    }
}
unsafe fn word_start(h: &NavigationHost, start: i32) -> i32 {
    unsafe {
        let c = chars(h);
        let w = *c.window;
        if characters::reovim_spell_no_check(w, c) {
            return start;
        }
        let input = line(h, w, (*cursor(h, w)).line);
        let mut p = input.add(start as usize);
        while p > input {
            p = back(h, input, p);
            if characters::reovim_spell_isword_nmw(p, w, c) {
                break;
            }
        }
        let mut col = 0;
        while p > input {
            col = p.offset_from(input) as i32;
            p = back(h, input, p);
            if !characters::reovim_spell_isword(p, w, c) {
                break;
            }
            col = 0;
        }
        col
    }
}
unsafe fn expand_cap(h: &NavigationHost, col: i32) {
    unsafe {
        let w = *chars(h).window;
        *h.need_cap = needs_cap(h, w, (*cursor(h, w)).line, col);
    }
}
unsafe fn expand(h: &NavigationHost, _n: i32, pattern: *mut u8, matches: *mut *mut *mut u8) -> i32 {
    unsafe {
        let mut array: GArray = mem::zeroed();
        (h.suggest)(&mut array, pattern, 100, *h.need_cap, true);
        *matches = array.data.cast();
        array.len
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies live editor state and preserves original callback and buffer contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const NavigationHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_spell_navigation_decor,decor_column,(w:*mut c_void,n:i32,d:*mut i32,c:i32)->i32);
export!(reovim_spell_navigation_syntax,can_syntax,(w:*mut c_void,n:i32,c:i32)->bool);
export!(reovim_spell_navigation_move,move_to,(w:*mut c_void,d:i32,b:i32,c:bool,a:*mut i32)->usize);
export!(reovim_spell_navigation_cap,needs_cap,(w:*mut c_void,n:i32,c:i32)->bool);
export!(reovim_spell_navigation_word_start,word_start,(c:i32)->i32);
export!(reovim_spell_navigation_expand_cap,expand_cap,(c:i32)->());
export!(reovim_spell_navigation_expand,expand,(n:i32,p:*mut u8,m:*mut *mut *mut u8)->i32);
crate::foundations::layout!(
    reovim_spell_navigation_layout,
    NavigationHost {
        lookup,
        lines,
        syntax,
        decorations,
        input,
        offsets,
        no_plain,
        attribute_count,
        interrupted,
        wrapscan,
        need_cap,
        suggest,
        warning
    },
    decoration::DecorState {
        iterator,
        slots,
        indices,
        current_end,
        future_begin,
        free_slot,
        new_ordering,
        window,
        top_row,
        row,
        col_last,
        current,
        eol_col,
        conceal,
        conceal_char,
        conceal_attr,
        spell,
        running_provider,
        iterator_valid
    },
    Position { line, col, extra }
);
