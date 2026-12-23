//! Navigation owns temporary decoration state and preserves live line/regex boundaries.
use crate::{
    spell_characters as characters, spell_lookup as lookup, spell_suggest_drive,
    spell_window::SpellBlock,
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
use core::sync::atomic::{AtomicBool, Ordering};
use core::{ffi::c_void, ptr};
use reovim_base::Position;
use reovim_base::hlf::HLF_COUNT;
use reovim_base::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, win};
use reovim_base::{garray::GArray, text};

const HLF_SPB: i32 = 37;
const HLF_SPR: i32 = 39;
const OPT_SPO_FLAG_NOPLAINBUFFER: u32 = 2;

#[allow(non_upper_case_globals)]
static spell_expand_need_cap: AtomicBool = AtomicBool::new(false);

fn buffer(window: LiveWindow<'_>) -> LiveBuffer<'_> {
    window.buffer().expect("a window shows a buffer")
}
fn line(w: LiveWindow<'_>, n: i32) -> *mut u8 {
    // SAFETY: `buffer(w)` is a live buffer and `n` is a valid 1-based line number.
    unsafe { ml_get_buf(buffer(w).as_ptr(), n) }
}
pub(crate) fn back(base: *const u8, p: *mut u8) -> *mut u8 {
    // SAFETY: `p > base` points within the NUL-terminated UTF-8 line starting at `base`.
    unsafe { p.sub(utf_head_off(base, p.sub(1)) as usize + 1) }
}
/// Where the character in front of `at` starts, its composing characters included.
pub(crate) fn char_before(line: &core::ffi::CStr, at: usize) -> usize {
    let Some(last) = at.min(line.count_bytes()).checked_sub(1) else {
        return 0;
    };
    let base = line.as_ptr().cast::<u8>();
    // SAFETY: `last` is inside the NUL-terminated line.
    let offset = unsafe { utf_head_off(base, base.add(last)) };
    last - offset as usize
}
use decor_spell_col as decor_column;
use syn_can_spell as can_syntax;
pub(crate) fn needs_cap(w: LiveWindow<'_>, n: i32, col: i32) -> bool {
    // SAFETY: `w` is a live window pointer and `n` is a valid 1-based line number.
    unsafe {
        let mut block = SpellBlock::of_window(w);
        if block.cap_program().is_null() {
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
            let mut prog = block.cap_program();
            let endpoint = input.add(end as usize);
            let mut p = endpoint;
            loop {
                p = back(input, p);
                if p == input || characters::reovim_spell_isword_nmw(p, w.as_ptr()) {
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
            block.replace_cap_program(prog);
        }
        result
    }
}
pub(crate) fn move_to(
    mut window: LiveWindowMut<'_>,
    dir: i32,
    behavior: i32,
    current_line: bool,
    attribute: *mut i32,
) -> usize {
    let w = window.as_ref();
    if characters::no_check(w) {
        return 0;
    }
    let cursor = w.read(win::CURSOR);
    let mut found = Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    // SAFETY: `attribute` is null or writable, and all column pointers stay in `data_buf`, which has
    // room for the line and what `reovim_spell_cat_line` appends.
    let moved = unsafe {
        let mut found_len = 0;
        let mut attr = HLF_COUNT;
        let has_syntax = syntax_present(w.as_ptr());
        let mut data_buf: Vec<u8> = Vec::new();
        let mut skip = 0;
        let mut capcol: i32 = -1;
        let mut found_one = false;
        let mut wrapped = false;
        let mut n = cursor.line;
        let mut decor_line = -1;
        let saved = decor_state_push();
        let result = 'search: {
            loop {
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                let mut input = line(w, n);
                let mut length = ml_get_length(buffer(w).as_ptr(), n) as usize;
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
                    && w.as_ptr() == reovim_base::live_state::current_window_ptr()
                {
                    let column = text::reovim_text_white_columns(input) as i32;
                    if needs_cap(w, n, column) {
                        capcol = column;
                    }
                    input = line(w, n);
                }
                let empty = *text::reovim_text_skipwhite(input) == 0;
                ptr::copy_nonoverlapping(input, data, text::length(input) + 1);
                if n < buffer(w).line_count() {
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
                        && n == cursor.line
                        && !wrapped
                        && p.offset_from(data) as i32 >= cursor.col
                    {
                        break;
                    }
                    attr = HLF_COUNT;
                    length = lookup::reovim_spell_lookup_check(
                        w.as_ptr(),
                        p,
                        &mut attr,
                        &mut capcol,
                        false,
                    );
                    if attr != HLF_COUNT
                        && (behavior == 0
                            || (behavior == 1 && attr == HLF_SPB)
                            || (behavior == 2 && attr == HLF_SPR))
                    {
                        if dir == -1
                            || n != cursor.line
                            || wrapped
                            || (p.offset_from(data)
                                + if current_line { length as isize } else { 0 })
                                as i32
                                > cursor.col
                        {
                            let col = p.offset_from(data) as i32;
                            let no_plain = SpellBlock::of_window(w).options()
                                & OPT_SPO_FLAG_NOPLAINBUFFER
                                != 0;
                            let mut allowed = !no_plain;
                            match decor_column(w.as_ptr(), n, &mut decor_line, col) {
                                1 => allowed = true,
                                0 => allowed = false,
                                _ => {
                                    if has_syntax {
                                        allowed = can_syntax(w.as_ptr(), n, col);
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
                    break 'search found_len;
                }
                if current_line || n == cursor.line && wrapped {
                    break;
                }
                if dir == -1 {
                    if n > 1 {
                        n -= 1;
                    } else if !reovim_base::live_state::wrapscan() {
                        break;
                    } else {
                        n = buffer(w).line_count();
                        wrapped = true;
                        nav_wrap_warn(true);
                    }
                    capcol = -1;
                } else {
                    if n < buffer(w).line_count() {
                        n += 1;
                    } else if !reovim_base::live_state::wrapscan() {
                        break;
                    } else {
                        n = 1;
                        wrapped = true;
                        nav_wrap_warn(false);
                    }
                    if n == cursor.line && !found_one {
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
    };
    if moved != 0 {
        window.write(win::CURSOR, found);
    }
    moved
}
fn word_start(start: i32) -> i32 {
    // SAFETY: Reads current window/cursor/line on the main editor thread.
    unsafe {
        let window = reovim_base::live_state::current_window().expect("curwin is set");
        if characters::no_check(window) {
            return start;
        }
        let w = window.as_ptr();
        let input = line(window, window.read(win::CURSOR).line);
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
    let window = reovim_base::live_state::current_window().expect("curwin is set");
    let need_cap = needs_cap(window, window.read(win::CURSOR).line, col);
    spell_expand_need_cap.store(need_cap, Ordering::Relaxed);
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
            spell_expand_need_cap.load(Ordering::Relaxed),
            true,
        );
    }
    *matches = array.data.cast();
    array.len
}
/// # Safety
/// `w` is null or a live window, `attribute` null or writable; main thread only.
pub unsafe extern "C-unwind" fn reovim_spell_navigation_move(
    w: *mut c_void,
    dir: i32,
    behavior: i32,
    current_line: bool,
    attribute: *mut i32,
) -> usize {
    // SAFETY: the caller guarantees it.
    unsafe { LiveWindowMut::from_raw(w) }
        .map_or(0, |w| move_to(w, dir, behavior, current_line, attribute))
}
/// # Safety
/// `w` is null or a live window with a line `n`; main thread only.
pub unsafe extern "C-unwind" fn reovim_spell_navigation_cap(
    w: *mut c_void,
    n: i32,
    c: i32,
) -> bool {
    // SAFETY: the caller guarantees it.
    unsafe { LiveWindow::from_raw(w) }.is_some_and(|w| needs_cap(w, n, c))
}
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
