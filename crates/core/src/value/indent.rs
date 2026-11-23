//! Indentation scans and wrapped-line indentation share the editor's options and cache.
use super::*;
use crate::value::mbyte::Position;
#[repr(C)]
pub struct BreakCache {
    indent: i32,
    ts: i64,
    vts: *mut i32,
    number: i32,
    line: *mut u8,
    tick: i64,
    list: i32,
    listopt: i32,
    no_ts: bool,
    uhex: u32,
    flp: *mut u8,
}
#[repr(C)]
pub struct IndentEditHost {
    pub values: *const ValueHost,
    pub text: *const super::expression::text::TextHost,
    pub cursor: *const crate::cursor::CursorHost,
    pub current_buf: *mut *mut c_void,
    pub current_win: *mut *mut c_void,
    pub state: *mut i32,
    pub display: *const u32,
    pub cache: *mut BreakCache,
    pub paste: *const i32,
    pub did_ai: *mut bool,
    pub lispwords: *const *mut u8,
    pub win_cursor: usize,
    pub win_buffer: usize,
    pub win_view_width: usize,
    pub win_list: usize,
    pub win_lcs_tab: usize,
    pub win_briopt: usize,
    pub win_bri_shift: usize,
    pub win_bri_min: usize,
    pub win_bri_sbr: usize,
    pub win_bri_list: usize,
    pub win_bri_vcol: usize,
    pub buf_lines: usize,
    pub buf_number: usize,
    pub buf_ts: usize,
    pub buf_vts: usize,
    pub buf_flp: usize,
    pub buf_lisp: usize,
    pub buf_ai: usize,
    pub buf_lispwords: usize,
    pub byte_cells: unsafe extern "C" fn(i32) -> i32,
    pub line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    pub line_len: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub flp: unsafe extern "C" fn(*mut c_void) -> *mut u8,
    pub changedtick: unsafe extern "C" fn(*mut c_void) -> i64,

    pub showbreak: unsafe extern "C" fn(*mut c_void) -> *mut u8,
    pub strsize: unsafe extern "C" fn(*const u8) -> i32,

    pub compile: unsafe extern "C" fn(*const u8, i32) -> *mut crate::regex::Prog,
    pub execute: unsafe extern "C" fn(*mut crate::regex::Match, *const u8, i32) -> bool,
    pub free_regex: unsafe extern "C" fn(*mut crate::regex::Prog),
    pub format_coms: unsafe extern "C" fn() -> bool,
    pub leader: unsafe extern "C" fn(*mut u8) -> i32,

    pub lnum: unsafe extern "C" fn(*mut Value) -> i32,
    pub indent_line: unsafe extern "C" fn(i32) -> i32,
    pub lisp_indent: unsafe extern "C" fn() -> i32,
    pub change_indent: unsafe extern "C" fn(i32, i32, i32, bool),
    pub linewhite: unsafe extern "C" fn(i32) -> bool,
    pub use_expr_lisp: unsafe extern "C" fn() -> bool,
    pub cindent: unsafe extern "C" fn() -> bool,
    pub expr_indent: unsafe extern "C" fn(),
    pub option_part: unsafe extern "C" fn(*mut *mut u8, *mut u8, usize, *const u8) -> usize,
    pub script_context: *mut super::expression::evaluator::parser::ScriptContext,
    pub sandbox: *mut i32,
    pub textlock: *mut i32,
    pub trylevel: *mut i32,
    pub old_indent: *mut i32,
    pub ai_col: *mut i32,
    pub did_throw: *mut bool,
    pub did_si: *mut bool,
    pub can_si: *mut bool,
    pub can_si_back: *mut bool,
    pub debug: *const *mut u8,
    pub win_curswant: usize,
    pub win_set_curswant: usize,
    pub buf_indentexpr: usize,
    pub buf_expandtab: usize,
    pub buf_indent_context: usize,
    pub insecure: unsafe extern "C" fn() -> bool,
    pub set_lnum: unsafe extern "C" fn(i64),
    pub evaluate: unsafe extern "C" fn(*mut u8, bool) -> i64,
    pub handle_throw: unsafe extern "C" fn(),
    pub findmatch: unsafe extern "C" fn(i32) -> *mut Position,
    pub shift_line: unsafe extern "C" fn(bool, bool, i32, bool),
    pub buf_preserveindent: usize,
    pub saved_cursor: *mut Position,
    pub undo_sub: unsafe extern "C" fn(i32) -> i32,
    pub splice: unsafe extern "C" fn(i32, i32, i32, i32),
    pub changed_bytes: unsafe extern "C" fn(i32, i32),
    pub got_int: *const bool,
    pub report: *const i64,
    pub cmd_flags: *const i32,
    pub op_lines: usize,
    pub op_visual: usize,
    pub op_start: usize,
    pub op_end: usize,
    pub buf_op_start: usize,
    pub buf_op_end: usize,
    pub modifiable: unsafe extern "C" fn() -> bool,
    pub undo_lines: unsafe extern "C" fn(i32, i32) -> i32,
    pub progress: unsafe extern "C" fn(i32, bool),
    pub beginline: unsafe extern "C" fn(i32),
    pub changed_lines: unsafe extern "C" fn(i32, i32),
    pub redraw_inverted: unsafe extern "C" fn(),
    pub insstart: *mut Position,
    pub splice_pending: *mut i32,
    pub win_virtcol: usize,

    pub insert_string: unsafe extern "C" fn(*mut u8, usize),

    pub replace_join: unsafe extern "C" fn(i32),
    pub replace_push_nul: unsafe extern "C" fn(),
    pub backspace_col: unsafe extern "C" fn(i32),
    pub insert_bytes: unsafe extern "C" fn(*mut u8),
    pub tabstops: *const crate::regex::IndentHost,
    pub ex_arg: usize,
    pub ex_force: usize,
    pub ex_first: usize,
    pub ex_last: usize,
    pub buf_ml_line: usize,
    pub undo_save: unsafe extern "C" fn(i32, i32) -> i32,
    pub too_long: unsafe extern "C" fn(),
    pub interrupted: unsafe extern "C" fn(),
    pub breakcheck: unsafe extern "C" fn(),
    pub redraw_invalid: unsafe extern "C" fn(),
    pub set_vartabs: unsafe extern "C" fn(*mut u8),
    pub undo_clear: unsafe extern "C" fn(*mut c_void),
}
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const IndentEditHost) -> $ret {
            unsafe { $kernel(&*host,$($arg),*) }
        }
    };
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(field(p, offset)) }
}
unsafe fn cursor(h: &IndentEditHost) -> *mut Position {
    unsafe { field(*h.current_win, h.win_cursor) }
}
unsafe fn equal(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        loop {
            if *a != *b {
                return false;
            }
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}
unsafe fn prefix(p: *const u8, word: &[u8]) -> bool {
    unsafe { word.iter().enumerate().all(|(i, c)| *p.add(i) == *c) }
}
unsafe fn indent_size_no_ts(h: &IndentEditHost, mut s: *const u8) -> i32 {
    unsafe {
        let tab = (h.byte_cells)(9);
        let mut col = 0;
        loop {
            match *s {
                b' ' => col += 1,
                b'\t' => col += tab,
                _ => return col,
            };
            s = s.add(1);
        }
    }
}
export!(reovim_indent_size_no_ts,indent_size_no_ts,(s:*const u8) -> i32);
unsafe fn indent_size_ts(_h: &IndentEditHost, mut s: *const u8, ts: i64, vts: *mut i32) -> i32 {
    unsafe {
        let mut col = 0;
        let width;
        let mut next;
        if vts.is_null() || *vts < 1 {
            width = if ts == 0 { 8 } else { ts as i32 };
            next = width;
        } else {
            let mut item = vts.add(1);
            let last = vts.add(*vts as usize);
            while item != last {
                let mut current = col;
                col += *item;
                item = item.add(1);
                loop {
                    let c = *s;
                    s = s.add(1);
                    match c {
                        b' ' => current += 1,
                        b'\t' => break,
                        _ => return current,
                    }
                    if current == col {
                        break;
                    }
                }
            }
            width = *last;
            next = col + width;
        }
        loop {
            let c = *s;
            s = s.add(1);
            match c {
                b' ' => {
                    col += 1;
                    if col == next {
                        next += width;
                    }
                }
                b'\t' => {
                    col = next;
                    next += width;
                }
                _ => return col,
            }
        }
    }
}
export!(reovim_indent_size_ts,indent_size_ts,(s:*const u8,ts:i64,vts:*mut i32) -> i32);
unsafe fn get_number_indent(h: &IndentEditHost, line: i32) -> i32 {
    unsafe {
        if line > load::<i32>(*h.current_buf, h.buf_lines) {
            return -1;
        }
        let mut pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let lead = if *h.state & 0x10 != 0 || (h.format_coms)() {
            (h.leader)((h.line)(*h.current_buf, line))
        } else {
            0
        };
        let pat = load::<*mut u8>(*h.current_buf, h.buf_flp);
        let prog = (h.compile)(pat, 1);
        if !prog.is_null() {
            let mut reg: crate::regex::Match = core::mem::zeroed();
            reg.prog = prog;
            reg.ic = false;
            if (h.execute)(
                &mut reg,
                (h.line)(*h.current_buf, line).add(lead as usize),
                0,
            ) {
                pos.line = line;
                pos.col = reg.end[0].offset_from((h.line)(*h.current_buf, line)) as i32;
            }
            (h.free_regex)(reg.prog);
        }
        if pos.line == 0 || *(h.line)(*h.current_buf, pos.line).add(pos.col as usize) == 0 {
            -1
        } else {
            h.vcol(&mut pos)
        }
    }
}
export!(reovim_get_number_indent,get_number_indent,(line:i32) -> i32);
unsafe fn briopt_check(h: &IndentEditHost, briopt: *mut u8, w: *mut c_void) -> bool {
    unsafe {
        let (mut shift, mut min, mut list, mut vcol) = (0, 20, 0, 0);
        let mut sbr = false;
        let mut p = if !briopt.is_null() {
            briopt
        } else if !w.is_null() {
            load(w, h.win_briopt)
        } else {
            (*h.values).empty.cast_mut()
        };
        while *p != 0 {
            if prefix(p, b"shift:")
                && (*p.add(6) == b'-' && (*p.add(7)).is_ascii_digit()
                    || (*p.add(6)).is_ascii_digit())
            {
                p = p.add(6);
                shift = super::expression::text::reovim_getdigits_int(h.text, &mut p, true, 0);
            } else if prefix(p, b"min:") && (*p.add(4)).is_ascii_digit() {
                p = p.add(4);
                min = super::expression::text::reovim_getdigits_int(h.text, &mut p, true, 0);
            } else if prefix(p, b"sbr") {
                p = p.add(3);
                sbr = true;
            } else if prefix(p, b"list:") {
                p = p.add(5);
                list = super::expression::text::reovim_getdigits(h.text, &mut p, false, 0) as i32;
            } else if prefix(p, b"column:") {
                p = p.add(7);
                vcol = super::expression::text::reovim_getdigits(h.text, &mut p, false, 0) as i32;
            }
            if *p != b',' && *p != 0 {
                return false;
            }
            if *p == b',' {
                p = p.add(1);
            }
        }
        if !w.is_null() {
            *field::<i32>(w, h.win_bri_shift) = shift;
            *field::<i32>(w, h.win_bri_min) = min;
            *field::<bool>(w, h.win_bri_sbr) = sbr;
            *field::<i32>(w, h.win_bri_list) = list;
            *field::<i32>(w, h.win_bri_vcol) = vcol;
        }
        true
    }
}
export!(reovim_briopt_check,briopt_check,(briopt:*mut u8,w:*mut c_void) -> bool);
unsafe fn get_breakindent_win(h: &IndentEditHost, w: *mut c_void, line: *mut u8) -> i32 {
    unsafe {
        let cache = h.cache;
        let b = load::<*mut c_void>(w, h.win_buffer);
        let effective = load::<i32>(w, h.win_view_width) - h.col_off(w) + h.col_off2(w);
        let no_ts = load::<i32>(w, h.win_list) != 0 && load::<u32>(w, h.win_lcs_tab) == 0;
        if (*cache).number != load::<i32>(b, h.buf_number)
            || (*cache).ts != load::<i64>(b, h.buf_ts)
            || (*cache).vts != load::<*mut i32>(b, h.buf_vts)
            || (*cache).tick != (h.changedtick)(b)
            || (*cache).listopt != load::<i32>(w, h.win_bri_list)
            || (*cache).no_ts != no_ts
            || (*cache).uhex != *h.display & 4
            || (*cache).flp.is_null()
            || !equal((*cache).flp, (h.flp)(b))
            || (*cache).line.is_null()
            || !equal((*cache).line, line)
        {
            (*cache).number = load(b, h.buf_number);
            ((*h.values).free)((*cache).line.cast());
            (*cache).line = duplicate(&*h.values, line, garray::string_len(line));
            (*cache).ts = load(b, h.buf_ts);
            (*cache).vts = load(b, h.buf_vts);
            if load::<i32>(w, h.win_bri_vcol) == 0 {
                (*cache).indent = if no_ts {
                    indent_size_no_ts(h, line)
                } else {
                    indent_size_ts(h, line, load(b, h.buf_ts), load(b, h.buf_vts))
                };
            }
            (*cache).tick = (h.changedtick)(b);
            (*cache).listopt = load(w, h.win_bri_list);
            (*cache).list = 0;
            (*cache).no_ts = no_ts;
            (*cache).uhex = *h.display & 4;
            ((*h.values).free)((*cache).flp.cast());
            let flp = (h.flp)(b);
            (*cache).flp = duplicate(&*h.values, flp, garray::string_len(flp));
            if load::<i32>(w, h.win_bri_list) != 0 && load::<i32>(w, h.win_bri_vcol) == 0 {
                let prog = (h.compile)((*cache).flp, 15);
                if !prog.is_null() {
                    let mut reg: crate::regex::Match = core::mem::zeroed();
                    reg.prog = prog;
                    reg.ic = false;
                    if (h.execute)(&mut reg, line, 0) {
                        if load::<i32>(w, h.win_bri_list) > 0 {
                            (*cache).list += load::<i32>(w, h.win_bri_list);
                        } else {
                            let mut p = reg.start[0];
                            let mut width = 0;
                            while p < reg.end[0] {
                                width += h.chartabsize(w, p, width);
                                p = p.add(crate::grapheme::reovim_utfc_ptr2len(
                                    p,
                                    (*(*h.cursor).mbyte).compose,
                                ) as usize);
                            }
                            (*cache).indent = width;
                        }
                    }
                    (h.free_regex)(reg.prog);
                }
            }
        }
        let mut bri = if load::<i32>(w, h.win_bri_vcol) != 0 {
            (*cache).list = 0;
            load(w, h.win_bri_vcol)
        } else {
            (*cache).indent + load::<i32>(w, h.win_bri_shift)
        };
        bri += h.col_off2(w);
        if load::<i32>(w, h.win_bri_list) > 0 {
            bri += (*cache).list;
        }
        if load::<bool>(w, h.win_bri_sbr) {
            bri -= (h.strsize)((h.showbreak)(w));
        }
        if bri < 0 {
            0
        } else if bri > effective - load::<i32>(w, h.win_bri_min) {
            (effective - load::<i32>(w, h.win_bri_min)).max(0)
        } else {
            bri
        }
    }
}
export!(reovim_get_breakindent_win,get_breakindent_win,(w:*mut c_void,line:*mut u8) -> i32);
unsafe fn inindent(h: &IndentEditHost, extra: i32) -> bool {
    unsafe {
        let p = cursor(h);
        let mut s = (h.line)(*h.current_buf, (*p).line);
        let mut col = 0;
        while matches!(*s, b' ' | b'\t') {
            s = s.add(1);
            col += 1;
        }
        col >= (*p).col.wrapping_add(extra)
    }
}
export!(reovim_inindent,inindent,(extra:i32) -> bool);
unsafe fn lisp_match(h: &IndentEditHost, p: *mut u8) -> i32 {
    unsafe {
        let local = load::<*mut u8>(*h.current_buf, h.buf_lispwords);
        let mut word = if *local != 0 { local } else { *h.lispwords };
        let mut buf = [0u8; 512];
        while *word != 0 {
            let len = (h.option_part)(&mut word, buf.as_mut_ptr(), buf.len(), c",".as_ptr().cast());
            let mut matches = true;
            for (i, c) in buf.iter().enumerate().take(len) {
                if *c != *p.add(i) {
                    matches = false;
                    break;
                }
                if *c == 0 {
                    break;
                }
            }
            if matches && matches!(*p.add(len), 0 | b' ' | b'\t') {
                return 1;
            }
        }
        0
    }
}
export!(reovim_lisp_match,lisp_match,(p:*mut u8) -> i32);
unsafe fn fixthisline(h: &IndentEditHost, get: unsafe extern "C" fn() -> i32) {
    unsafe {
        let amount = get();
        if amount < 0 {
            return;
        }
        (h.change_indent)(1, amount, 0, true);
        if (h.linewhite)((*cursor(h)).line) {
            *h.did_ai = true;
        }
    }
}
export!(reovim_fixthisline,fixthisline,(get:unsafe extern "C" fn() -> i32) -> ());
unsafe fn fix_indent(h: &IndentEditHost) {
    unsafe {
        if *h.paste != 0 {
            return;
        }
        if load::<i32>(*h.current_buf, h.buf_lisp) != 0
            && load::<i32>(*h.current_buf, h.buf_ai) != 0
        {
            if (h.use_expr_lisp)() {
                (h.expr_indent)();
            } else {
                fixthisline(h, h.lisp_indent);
            }
        } else if (h.cindent)() {
            (h.expr_indent)();
        }
    }
}
export!(reovim_fix_indent,fix_indent,() -> ());
unsafe fn f_indent(h: &IndentEditHost, args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let n = (h.lnum)(args);
        (*ret).data.number = if n >= 1 && n <= load::<i32>(*h.current_buf, h.buf_lines) {
            i64::from((h.indent_line)(n))
        } else {
            -1
        };
    }
}
export!(reovim_f_indent,f_indent,(args:*mut Value,ret:*mut Value,data:*mut c_void) -> ());
unsafe fn f_lispindent(h: &IndentEditHost, args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let pos = *cursor(h);
        let n = (h.lnum)(args);
        if n >= 1 && n <= load::<i32>(*h.current_buf, h.buf_lines) {
            (*cursor(h)).line = n;
            (*ret).data.number = i64::from((h.lisp_indent)());
            *cursor(h) = pos;
        } else {
            (*ret).data.number = -1;
        }
    }
}
export!(reovim_f_lispindent,f_lispindent,(args:*mut Value,ret:*mut Value,data:*mut c_void) -> ());

/// # Safety
/// Output is writable for capacity usize values, or null for a size query.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_indent_edit_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<BreakCache>(),
        core::mem::align_of::<BreakCache>(),
        core::mem::offset_of!(BreakCache, indent),
        core::mem::offset_of!(BreakCache, ts),
        core::mem::offset_of!(BreakCache, vts),
        core::mem::offset_of!(BreakCache, number),
        core::mem::offset_of!(BreakCache, line),
        core::mem::offset_of!(BreakCache, tick),
        core::mem::offset_of!(BreakCache, list),
        core::mem::offset_of!(BreakCache, listopt),
        core::mem::offset_of!(BreakCache, no_ts),
        core::mem::offset_of!(BreakCache, uhex),
        core::mem::offset_of!(BreakCache, flp),
        core::mem::size_of::<IndentEditHost>(),
        core::mem::align_of::<IndentEditHost>(),
        core::mem::offset_of!(IndentEditHost, values),
        core::mem::offset_of!(IndentEditHost, text),
        core::mem::offset_of!(IndentEditHost, cursor),
        core::mem::offset_of!(IndentEditHost, current_buf),
        core::mem::offset_of!(IndentEditHost, current_win),
        core::mem::offset_of!(IndentEditHost, state),
        core::mem::offset_of!(IndentEditHost, display),
        core::mem::offset_of!(IndentEditHost, cache),
        core::mem::offset_of!(IndentEditHost, paste),
        core::mem::offset_of!(IndentEditHost, did_ai),
        core::mem::offset_of!(IndentEditHost, lispwords),
        core::mem::offset_of!(IndentEditHost, win_cursor),
        core::mem::offset_of!(IndentEditHost, win_buffer),
        core::mem::offset_of!(IndentEditHost, win_view_width),
        core::mem::offset_of!(IndentEditHost, win_list),
        core::mem::offset_of!(IndentEditHost, win_lcs_tab),
        core::mem::offset_of!(IndentEditHost, win_briopt),
        core::mem::offset_of!(IndentEditHost, win_bri_shift),
        core::mem::offset_of!(IndentEditHost, win_bri_min),
        core::mem::offset_of!(IndentEditHost, win_bri_sbr),
        core::mem::offset_of!(IndentEditHost, win_bri_list),
        core::mem::offset_of!(IndentEditHost, win_bri_vcol),
        core::mem::offset_of!(IndentEditHost, buf_lines),
        core::mem::offset_of!(IndentEditHost, buf_number),
        core::mem::offset_of!(IndentEditHost, buf_ts),
        core::mem::offset_of!(IndentEditHost, buf_vts),
        core::mem::offset_of!(IndentEditHost, buf_flp),
        core::mem::offset_of!(IndentEditHost, buf_lisp),
        core::mem::offset_of!(IndentEditHost, buf_ai),
        core::mem::offset_of!(IndentEditHost, buf_lispwords),
        core::mem::offset_of!(IndentEditHost, byte_cells),
        core::mem::offset_of!(IndentEditHost, line),
        core::mem::offset_of!(IndentEditHost, line_len),
        core::mem::offset_of!(IndentEditHost, flp),
        core::mem::offset_of!(IndentEditHost, changedtick),
        core::mem::offset_of!(IndentEditHost, showbreak),
        core::mem::offset_of!(IndentEditHost, strsize),
        core::mem::offset_of!(IndentEditHost, compile),
        core::mem::offset_of!(IndentEditHost, execute),
        core::mem::offset_of!(IndentEditHost, free_regex),
        core::mem::offset_of!(IndentEditHost, format_coms),
        core::mem::offset_of!(IndentEditHost, leader),
        core::mem::offset_of!(IndentEditHost, lnum),
        core::mem::offset_of!(IndentEditHost, indent_line),
        core::mem::offset_of!(IndentEditHost, lisp_indent),
        core::mem::offset_of!(IndentEditHost, change_indent),
        core::mem::offset_of!(IndentEditHost, linewhite),
        core::mem::offset_of!(IndentEditHost, use_expr_lisp),
        core::mem::offset_of!(IndentEditHost, cindent),
        core::mem::offset_of!(IndentEditHost, expr_indent),
        core::mem::offset_of!(IndentEditHost, option_part),
        core::mem::offset_of!(IndentEditHost, script_context),
        core::mem::offset_of!(IndentEditHost, sandbox),
        core::mem::offset_of!(IndentEditHost, textlock),
        core::mem::offset_of!(IndentEditHost, trylevel),
        core::mem::offset_of!(IndentEditHost, old_indent),
        core::mem::offset_of!(IndentEditHost, ai_col),
        core::mem::offset_of!(IndentEditHost, did_throw),
        core::mem::offset_of!(IndentEditHost, did_si),
        core::mem::offset_of!(IndentEditHost, can_si),
        core::mem::offset_of!(IndentEditHost, can_si_back),
        core::mem::offset_of!(IndentEditHost, debug),
        core::mem::offset_of!(IndentEditHost, win_curswant),
        core::mem::offset_of!(IndentEditHost, win_set_curswant),
        core::mem::offset_of!(IndentEditHost, buf_indentexpr),
        core::mem::offset_of!(IndentEditHost, buf_expandtab),
        core::mem::offset_of!(IndentEditHost, buf_indent_context),
        core::mem::offset_of!(IndentEditHost, insecure),
        core::mem::offset_of!(IndentEditHost, set_lnum),
        core::mem::offset_of!(IndentEditHost, evaluate),
        core::mem::offset_of!(IndentEditHost, handle_throw),
        core::mem::offset_of!(IndentEditHost, findmatch),
        core::mem::offset_of!(IndentEditHost, shift_line),
        core::mem::offset_of!(IndentEditHost, buf_preserveindent),
        core::mem::offset_of!(IndentEditHost, saved_cursor),
        core::mem::offset_of!(IndentEditHost, undo_sub),
        core::mem::offset_of!(IndentEditHost, splice),
        core::mem::offset_of!(IndentEditHost, changed_bytes),
        core::mem::offset_of!(IndentEditHost, got_int),
        core::mem::offset_of!(IndentEditHost, report),
        core::mem::offset_of!(IndentEditHost, cmd_flags),
        core::mem::offset_of!(IndentEditHost, op_lines),
        core::mem::offset_of!(IndentEditHost, op_visual),
        core::mem::offset_of!(IndentEditHost, op_start),
        core::mem::offset_of!(IndentEditHost, op_end),
        core::mem::offset_of!(IndentEditHost, buf_op_start),
        core::mem::offset_of!(IndentEditHost, buf_op_end),
        core::mem::offset_of!(IndentEditHost, modifiable),
        core::mem::offset_of!(IndentEditHost, undo_lines),
        core::mem::offset_of!(IndentEditHost, progress),
        core::mem::offset_of!(IndentEditHost, beginline),
        core::mem::offset_of!(IndentEditHost, changed_lines),
        core::mem::offset_of!(IndentEditHost, redraw_inverted),
        core::mem::offset_of!(IndentEditHost, insstart),
        core::mem::offset_of!(IndentEditHost, splice_pending),
        core::mem::offset_of!(IndentEditHost, win_virtcol),
        core::mem::offset_of!(IndentEditHost, insert_string),
        core::mem::offset_of!(IndentEditHost, replace_join),
        core::mem::offset_of!(IndentEditHost, replace_push_nul),
        core::mem::offset_of!(IndentEditHost, backspace_col),
        core::mem::offset_of!(IndentEditHost, insert_bytes),
        core::mem::offset_of!(IndentEditHost, tabstops),
        core::mem::offset_of!(IndentEditHost, ex_arg),
        core::mem::offset_of!(IndentEditHost, ex_force),
        core::mem::offset_of!(IndentEditHost, ex_first),
        core::mem::offset_of!(IndentEditHost, ex_last),
        core::mem::offset_of!(IndentEditHost, buf_ml_line),
        core::mem::offset_of!(IndentEditHost, undo_save),
        core::mem::offset_of!(IndentEditHost, too_long),
        core::mem::offset_of!(IndentEditHost, interrupted),
        core::mem::offset_of!(IndentEditHost, breakcheck),
        core::mem::offset_of!(IndentEditHost, redraw_invalid),
        core::mem::offset_of!(IndentEditHost, set_vartabs),
        core::mem::offset_of!(IndentEditHost, undo_clear),
    ];
    if !out.is_null() && capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}
unsafe fn get_expr_indent(h: &IndentEditHost) -> i32 {
    unsafe {
        let sandbox = (h.insecure)();
        let saved = ptr::read(h.script_context);
        let pos = *cursor(h);
        let want = load::<i32>(*h.current_win, h.win_curswant);
        let setwant = load::<i32>(*h.current_win, h.win_set_curswant) != 0;
        (h.set_lnum)(i64::from((*cursor(h)).line));
        if sandbox {
            *h.sandbox += 1;
        }
        *h.textlock += 1;
        *h.script_context = load(*h.current_buf, h.buf_indent_context);
        let expr = load::<*mut u8>(*h.current_buf, h.buf_indentexpr);
        let copy = duplicate(&*h.values, expr, garray::string_len(expr));
        let mut indent = (h.evaluate)(copy, true) as i32;
        ((*h.values).free)(copy.cast());
        if sandbox {
            *h.sandbox -= 1;
        }
        *h.textlock -= 1;
        *h.script_context = saved;
        let state = *h.state;
        *h.state = 0x10;
        *cursor(h) = pos;
        *field::<i32>(*h.current_win, h.win_curswant) = want;
        *field::<i32>(*h.current_win, h.win_set_curswant) = i32::from(setwant);
        crate::cursor::reovim_check_cursor_lnum(*h.current_win, h.cursor);
        crate::cursor::reovim_check_cursor_col(*h.current_win, h.cursor);
        *h.state = state;
        if *h.did_throw {
            let mut p = *h.debug;
            let mut has_t = false;
            while *p != 0 {
                if *p == b't' {
                    has_t = true;
                    break;
                }
                p = p.add(1);
            }
            if !has_t || *h.trylevel == 0 {
                (h.handle_throw)();
                *h.did_throw = false;
            }
        }
        if indent < 0 {
            indent = (h.indent_line)((*cursor(h)).line);
        }
        indent
    }
}
export!(reovim_get_expr_indent,get_expr_indent,() -> i32);
unsafe fn copy_indent(h: &IndentEditHost, size: i32, src: *mut u8) -> bool {
    unsafe {
        let mut output: *mut u8 = ptr::null_mut();
        let mut line: *mut u8 = ptr::null_mut();
        let mut line_len = 0;
        let mut indent_len = 0;
        for _ in 0..2 {
            let mut todo = size;
            indent_len = 0;
            let mut done = 0;
            let mut col = 0;
            let mut s = src;
            while todo > 0 && matches!(*s, b' ' | b'\t') {
                if *s == b'\t' {
                    let pad = crate::render::reovim_tabstop_padding(
                        done,
                        load(*h.current_buf, h.buf_ts),
                        load(*h.current_buf, h.buf_vts),
                    );
                    if todo < pad {
                        break;
                    }
                    todo -= pad;
                    done += pad;
                    col += pad;
                } else {
                    todo -= 1;
                    done += 1;
                    col += 1;
                }
                indent_len += 1;
                if !output.is_null() {
                    *output = *s;
                    output = output.add(1);
                }
                s = s.add(1);
            }
            let pad = crate::render::reovim_tabstop_padding(
                done,
                load(*h.current_buf, h.buf_ts),
                load(*h.current_buf, h.buf_vts),
            );
            if todo >= pad && load::<i32>(*h.current_buf, h.buf_expandtab) == 0 {
                todo -= pad;
                indent_len += 1;
                col += pad;
                if !output.is_null() {
                    *output = 9;
                    output = output.add(1);
                }
            }
            if load::<i32>(*h.current_buf, h.buf_expandtab) == 0 {
                loop {
                    let pad = crate::render::reovim_tabstop_padding(
                        col,
                        load(*h.current_buf, h.buf_ts),
                        load(*h.current_buf, h.buf_vts),
                    );
                    if todo < pad {
                        break;
                    }
                    todo -= pad;
                    indent_len += 1;
                    col += pad;
                    if !output.is_null() {
                        *output = 9;
                        output = output.add(1);
                    }
                }
            }
            while todo > 0 {
                todo -= 1;
                indent_len += 1;
                if !output.is_null() {
                    *output = 32;
                    output = output.add(1);
                }
            }
            if output.is_null() {
                line_len = (h.line_len)(*h.current_buf, (*cursor(h)).line) + 1;
                line = ((*h.values).malloc)(indent_len as usize + line_len as usize).cast();
                output = line;
            }
        }
        ptr::copy(
            (h.line)(*h.current_buf, (*cursor(h)).line),
            output,
            line_len as usize,
        );
        ((*h.cursor).replace)((*cursor(h)).line, line, false);
        (*cursor(h)).col = indent_len;
        true
    }
}
export!(reovim_copy_indent,copy_indent,(size:i32,src:*mut u8) -> bool);
unsafe fn ins_try_si(h: &IndentEditHost, c: i32) {
    unsafe {
        if ((*h.did_si || *h.can_si_back) && c == 123) || (*h.can_si && c == 125 && inindent(h, 0))
        {
            let matched = if c == 125 {
                (h.findmatch)(123)
            } else {
                ptr::null_mut()
            };
            if !matched.is_null() {
                let old = *cursor(h);
                let text = (h.line)(*h.current_buf, (*matched).line);
                let mut i = (*matched).col;
                if i > 0 {
                    loop {
                        i -= 1;
                        if i <= 0 || !matches!(*text.add(i as usize), b' ' | b'\t') {
                            break;
                        }
                    }
                }
                (*cursor(h)).line = (*matched).line;
                (*cursor(h)).col = i;
                if *text.add(i as usize) == b')' {
                    let pos = (h.findmatch)(40);
                    if !pos.is_null() {
                        *cursor(h) = *pos;
                    }
                }
                i = (h.indent_line)((*cursor(h)).line);
                *cursor(h) = old;
                if *h.state & 0x200 != 0 {
                    (h.change_indent)(1, i, 0, true);
                } else {
                    set_indent(h, i, 1);
                }
            } else if (*cursor(h)).col > 0 {
                let mut change = true;
                if c == 123 && *h.can_si_back && (*cursor(h)).line > 1 {
                    let old = *cursor(h);
                    let indent = (h.indent_line)((*cursor(h)).line);
                    while (*cursor(h)).line > 1 {
                        (*cursor(h)).line -= 1;
                        let mut p = (h.line)(*h.current_buf, (*cursor(h)).line);
                        while matches!(*p, b' ' | b'\t') {
                            p = p.add(1);
                        }
                        if *p != b'#' && *p != 0 {
                            break;
                        }
                    }
                    if (h.indent_line)((*cursor(h)).line) >= indent {
                        change = false;
                    }
                    *cursor(h) = old;
                }
                if change {
                    (h.shift_line)(true, false, 1, true);
                }
            }
        }
        if (*cursor(h)).col > 0 && *h.can_si && c == 35 && inindent(h, 0) {
            *h.old_indent = (h.indent_line)((*cursor(h)).line);
            set_indent(h, 0, 1);
        }
        *h.ai_col = (*h.ai_col).min((*cursor(h)).col);
    }
}
export!(reovim_ins_try_si,ins_try_si,(c:i32) -> ());
unsafe fn set_indent(h: &IndentEditHost, size: i32, flags: i32) -> bool {
    unsafe {
        let b = *h.current_buf;
        let et = load::<i32>(b, h.buf_expandtab) != 0;
        let preserve = flags & 2 == 0 && load::<i32>(b, h.buf_preserveindent) != 0;
        let ts = load(b, h.buf_ts);
        let vts = load(b, h.buf_vts);
        let padding = |col| crate::render::reovim_tabstop_padding(col, ts, vts);
        let oldline = (h.line)(b, (*cursor(h)).line);
        let mut p = oldline;
        let mut line_len = (h.line_len)(b, (*cursor(h)).line) + 1;
        let mut todo = size;
        let mut indent_len = 0;
        let mut done = 0;
        let mut original = -1;
        let mut changed = false;
        if !et || preserve {
            let mut col = 0;
            if preserve {
                while todo > 0 && matches!(*p, b' ' | b'\t') {
                    let width = if *p == 9 { padding(done) } else { 1 };
                    if todo < width {
                        break;
                    }
                    todo -= width;
                    indent_len += 1;
                    done += width;
                    p = p.add(1);
                }
                col = done;
                if et {
                    original = indent_len;
                }
                let width = padding(done);
                if todo >= width && original == -1 {
                    changed = true;
                    todo -= width;
                    indent_len += 1;
                    col += width;
                }
            }
            loop {
                let width = padding(col);
                if todo < width {
                    break;
                }
                if *p != 9 {
                    changed = true;
                } else {
                    p = p.add(1);
                }
                todo -= width;
                indent_len += 1;
                col += width;
            }
        }
        while todo > 0 {
            if *p != 32 {
                changed = true;
            } else {
                p = p.add(1);
            }
            todo -= 1;
            indent_len += 1;
        }
        if !changed && !matches!(*p, b' ' | b'\t') && flags & 2 == 0 {
            return false;
        }
        if flags & 2 != 0 {
            p = oldline;
        } else {
            while matches!(*p, b' ' | b'\t') {
                p = p.add(1);
            }
            line_len -= p.offset_from(oldline) as i32;
        }
        let newline;
        let mut output;
        let mut skipcols = 0;
        if original != -1 {
            let capacity =
                i64::from(original) + i64::from(size) - i64::from(done) + i64::from(line_len);
            assert!(capacity >= 0 && capacity <= i64::from(i32::MAX));
            newline = ((*h.values).malloc)(capacity as usize).cast::<u8>();
            todo = size - done;
            indent_len = original + todo;
            p = oldline;
            output = newline;
            skipcols = original;
            ptr::copy_nonoverlapping(p, output, original as usize);
            p = p.add(original as usize);
            output = output.add(original as usize);
            while matches!(*p, b' ' | b'\t') {
                p = p.add(1);
            }
        } else {
            todo = size;
            let capacity = i64::from(indent_len) + i64::from(line_len);
            assert!(capacity >= 0);
            newline = ((*h.values).malloc)(capacity as usize).cast::<u8>();
            output = newline;
        }
        if !et {
            if preserve {
                p = oldline;
                done = 0;
                while todo > 0 && matches!(*p, b' ' | b'\t') {
                    let width = if *p == 9 { padding(done) } else { 1 };
                    if todo < width {
                        break;
                    }
                    todo -= width;
                    done += width;
                    *output = *p;
                    output = output.add(1);
                    p = p.add(1);
                    skipcols += 1;
                }
                let width = padding(done);
                if todo >= width {
                    *output = 9;
                    output = output.add(1);
                    todo -= width;
                    done += width;
                }
                while matches!(*p, b' ' | b'\t') {
                    p = p.add(1);
                }
            }
            loop {
                let width = padding(done);
                if todo < width {
                    break;
                }
                *output = 9;
                output = output.add(1);
                todo -= width;
                done += width;
            }
        }
        if todo > 0 {
            ptr::write_bytes(output, b' ', todo as usize);
            output = output.add(todo as usize);
        }
        ptr::copy_nonoverlapping(p, output, line_len as usize);
        let result = if flags & 4 == 0 || (h.undo_sub)((*cursor(h)).line) == 1 {
            let old_offset = p.offset_from(oldline) as i32;
            let new_offset = output.offset_from(newline) as i32;
            ((*h.cursor).replace)((*cursor(h)).line, newline, false);
            if flags & 8 == 0 {
                (h.splice)(
                    (*cursor(h)).line - 1,
                    skipcols,
                    old_offset - skipcols,
                    new_offset - skipcols,
                );
            }
            if flags & 1 != 0 {
                (h.changed_bytes)((*cursor(h)).line, 0);
            }
            if (*h.saved_cursor).line == (*cursor(h)).line {
                if (*h.saved_cursor).col >= old_offset {
                    (*h.saved_cursor).col += indent_len - old_offset;
                } else if (*h.saved_cursor).col >= new_offset {
                    (*h.saved_cursor).col = new_offset;
                }
            }
            true
        } else {
            ((*h.values).free)(newline.cast());
            false
        };
        (*cursor(h)).col = indent_len;
        result
    }
}
export!(reovim_set_indent,set_indent,(size:i32,flags:i32) -> bool);
unsafe fn next_lisp_char(
    h: &IndentEditHost,
    ci: crate::render::StrCharInfo,
) -> crate::render::StrCharInfo {
    unsafe {
        let next = ci.ptr.add(ci.chr.len as usize);
        if *next < 0x80 {
            crate::render::char_info(next)
        } else {
            let host = &*h.cursor;
            crate::render::reovim_utfc_next_direct(
                ci,
                host.breaks,
                *(*host.mbyte).arabic != 0 && *(*host.mbyte).bidi == 0,
            )
        }
    }
}
unsafe fn get_lisp_indent(h: &IndentEditHost, context: *mut c_void) -> i32 {
    unsafe {
        let realpos = *cursor(h);
        (*cursor(h)).col = 0;
        let paren = (h.findmatch)(40);
        let pos = if paren.is_null() {
            let bracket = (h.findmatch)(91);
            if bracket.is_null() {
                None
            } else {
                Some(*bracket)
            }
        } else {
            let paren = *paren;
            let bracket = (h.findmatch)(91);
            if bracket.is_null() || ((*bracket).line, (*bracket).col) < (paren.line, paren.col) {
                Some(paren)
            } else {
                Some(*bracket)
            }
        };
        let Some(pos) = pos else {
            *cursor(h) = realpos;
            return 0;
        };
        let mut amount = -1;
        let mut parencount = 0;
        loop {
            (*cursor(h)).line -= 1;
            if (*cursor(h)).line < pos.line {
                break;
            }
            if (h.linewhite)((*cursor(h)).line) {
                continue;
            }
            let mut that = (h.line)(*h.current_buf, (*cursor(h)).line);
            while *that != 0 {
                if *that == b';' {
                    while *that.add(1) != 0 {
                        that = that.add(1);
                    }
                } else if *that == b'\\' {
                    if *that.add(1) != 0 {
                        that = that.add(1);
                    }
                } else {
                    if *that == b'"' && *that.add(1) != 0 {
                        loop {
                            that = that.add(1);
                            if *that == 0 || *that == b'"' {
                                break;
                            }
                            if *that == b'\\' {
                                that = that.add(1);
                                if *that == 0 {
                                    break;
                                }
                                if *that.add(1) == 0 {
                                    that = that.add(1);
                                    break;
                                }
                            }
                        }
                        if *that == 0 {
                            break;
                        }
                    }
                    if matches!(*that, b'(' | b'[') {
                        parencount += 1;
                    } else if matches!(*that, b')' | b']') {
                        parencount -= 1;
                    }
                }
                that = that.add(1);
            }
            if parencount == 0 {
                amount = (h.indent_line)((*cursor(h)).line);
                break;
            }
        }
        if amount == -1 {
            (*cursor(h)).line = pos.line;
            (*cursor(h)).col = pos.col;
            let line = (h.line)(*h.current_buf, pos.line);
            let ch = &*h.cursor;
            let typ = ch.init_size(context, *h.current_win, pos.line, line);
            let mut sci = crate::render::char_info(line);
            let mut col = pos.col;
            amount = 0;
            while *sci.ptr != 0 && col > 0 {
                amount += ch
                    .char_size(typ, amount, sci.ptr, sci.chr.value, context)
                    .width;
                sci = next_lisp_char(h, sci);
                col -= 1;
            }
            let mut that = sci.ptr;
            if matches!(*that, b'(' | b'[') && lisp_match(h, that.add(1)) != 0 {
                amount += 2;
            } else {
                if *that != 0 {
                    that = that.add(1);
                    amount += 1;
                }
                let mut firsttry = amount;
                while matches!(*that, b' ' | b'\t') {
                    amount += ch
                        .char_size(typ, amount, that, i32::from(*that), context)
                        .width;
                    that = that.add(1);
                }
                if *that != 0 && *that != b';' {
                    if !matches!(*that, b'(' | b'[') {
                        firsttry += 1;
                    }
                    parencount = 0;
                    let mut ci = crate::render::char_info(that);
                    if !matches!(ci.chr.value, 34 | 39 | 35 | 48..=57) {
                        let mut quote = false;
                        while *ci.ptr != 0
                            && (!matches!(ci.chr.value, 32 | 9) || quote || parencount != 0)
                        {
                            if ci.chr.value == 34 {
                                quote = !quote;
                            }
                            if matches!(ci.chr.value, 40 | 91) && !quote {
                                parencount += 1;
                            }
                            if matches!(ci.chr.value, 41 | 93) && !quote {
                                parencount -= 1;
                            }
                            if ci.chr.value == 92 && *ci.ptr.add(1) != 0 {
                                amount += ch
                                    .char_size(typ, amount, ci.ptr, ci.chr.value, context)
                                    .width;
                                ci = next_lisp_char(h, ci);
                            }
                            amount += ch
                                .char_size(typ, amount, ci.ptr, ci.chr.value, context)
                                .width;
                            ci = next_lisp_char(h, ci);
                        }
                    }
                    that = ci.ptr;
                    while matches!(*that, b' ' | b'\t') {
                        amount += ch
                            .char_size(typ, amount, that, i32::from(*that), context)
                            .width;
                        that = that.add(1);
                    }
                    if *that == 0 || *that == b';' {
                        amount = firsttry;
                    }
                }
            }
        }
        *cursor(h) = realpos;
        amount
    }
}
export!(reovim_get_lisp_indent,get_lisp_indent,(context:*mut c_void) -> i32);
unsafe fn op_reindent(
    h: &IndentEditHost,
    op: *mut c_void,
    how: unsafe extern "C" fn() -> i32,
    context: *mut c_void,
) {
    unsafe {
        let mut i = 0;
        let mut first_changed = 0;
        let mut last_changed = 0;
        let start = (*cursor(h)).line;
        if !(h.modifiable)() {
            return;
        }
        let count = load::<i32>(op, h.op_lines);
        let lisp = core::ptr::fn_addr_eq(how, h.lisp_indent);
        if (h.undo_lines)(start - 1, start + count) == 1 {
            i = count - 1;
            while i >= 0 && !ptr::read_volatile(h.got_int) {
                if i > 1 && (i % 50 == 0 || i == count - 1) && i64::from(count) > *h.report {
                    let line = (*cursor(h)).line;
                    (*cursor(h)).line = start;
                    (h.progress)(i, false);
                    (*cursor(h)).line = line;
                }
                if i != count - 1 || count == 1 || !lisp {
                    let mut p = (h.line)(*h.current_buf, (*cursor(h)).line);
                    while matches!(*p, b' ' | b'\t') {
                        p = p.add(1);
                    }
                    let amount = if *p == 0 {
                        0
                    } else if lisp {
                        get_lisp_indent(h, context)
                    } else {
                        how()
                    };
                    if amount >= 0 && set_indent(h, amount, 0) {
                        if first_changed == 0 {
                            first_changed = (*cursor(h)).line;
                        }
                        last_changed = (*cursor(h)).line;
                    }
                }
                (*cursor(h)).line += 1;
                (*cursor(h)).col = 0;
                i -= 1;
            }
        }
        (*cursor(h)).line = start;
        (h.beginline)(6);
        let visual = load::<bool>(op, h.op_visual);
        if last_changed != 0 {
            (h.changed_lines)(
                first_changed,
                if visual {
                    start + count
                } else {
                    last_changed + 1
                },
            );
        } else if visual {
            (h.redraw_inverted)();
        }
        if i64::from(count) > *h.report {
            (h.progress)(count - (i + 1), true);
        }
        if *h.cmd_flags & 0x800 == 0 {
            *field::<Position>(*h.current_buf, h.buf_op_start) = load(op, h.op_start);
            *field::<Position>(*h.current_buf, h.buf_op_end) = load(op, h.op_end);
        }
    }
}
export!(reovim_op_reindent,op_reindent,(op:*mut c_void,how:unsafe extern "C" fn()->i32,context:*mut c_void) -> ());
unsafe fn change_indent(
    h: &IndentEditHost,
    typ: i32,
    amount: i32,
    round: i32,
    changed: bool,
    context: *mut c_void,
) {
    unsafe {
        let mut original: *mut u8 = ptr::null_mut();
        let mut original_col = 0;
        if *h.state & 0x200 != 0 {
            original = duplicate(
                &*h.values,
                (h.line)(*h.current_buf, (*cursor(h)).line),
                (h.line_len)(*h.current_buf, (*cursor(h)).line) as usize,
            );
            original_col = (*cursor(h)).col;
        }
        let list = load::<i32>(*h.current_win, h.win_list);
        *field::<i32>(*h.current_win, h.win_list) = 0;
        let mut vcol = h.vcol_nolist(cursor(h));
        let mut start_col = (*cursor(h)).col;
        let mut new_col = start_col;
        (h.beginline)(1);
        new_col -= (*cursor(h)).col;
        let mut less = (*cursor(h)).col;
        if new_col < 0 {
            vcol = (h.indent_line)((*cursor(h)).line) - vcol;
        }
        if new_col > 0 {
            start_col = -1;
        }
        if typ == 1 {
            set_indent(h, amount, i32::from(changed));
        } else {
            let state = *h.state;
            if state & 0x200 != 0 {
                *h.state = 0x10;
            }
            (h.shift_line)(typ == 3, round != 0, 1, changed);
            *h.state = state;
        }
        less -= (*cursor(h)).col;
        if new_col >= 0 {
            if new_col == 0 {
                less = i32::MAX;
            }
            new_col += (*cursor(h)).col;
        } else if *h.state & 0x10 == 0 {
            new_col = (*cursor(h)).col;
        } else {
            vcol = (h.indent_line)((*cursor(h)).line) - vcol;
            let end = vcol.max(0);
            *field::<i32>(*h.current_win, h.win_virtcol) = end;
            new_col = 0;
            let line = (h.line)(*h.current_buf, (*cursor(h)).line);
            vcol = 0;
            if *line != 0 {
                let ch = &*h.cursor;
                let kind = ch.init_size(context, *h.current_win, 0, line);
                let mut ci = crate::render::char_info(line);
                loop {
                    let next = vcol
                        + ch.char_size(kind, vcol, ci.ptr, ci.chr.value, context)
                            .width;
                    if next > end {
                        break;
                    }
                    vcol = next;
                    ci = next_lisp_char(h, ci);
                    if *ci.ptr == 0 {
                        break;
                    }
                }
                new_col = ci.ptr.offset_from(line) as i32;
            }
            let virtcol = load::<i32>(*h.current_win, h.win_virtcol);
            if vcol != virtcol {
                (*cursor(h)).col = new_col;
                let len = (virtcol - vcol) as usize;
                let spaces = ((*h.values).malloc)(len + 1).cast::<u8>();
                ptr::write_bytes(spaces, b' ', len);
                *spaces.add(len) = 0;
                new_col += len as i32;
                (h.insert_string)(spaces, len);
                ((*h.values).free)(spaces.cast());
            }
            less = i32::MAX;
        }
        *field::<i32>(*h.current_win, h.win_list) = list;
        (*cursor(h)).col = new_col.max(0);
        *field::<i32>(*h.current_win, h.win_set_curswant) = 1;
        h.changed_cline(*h.current_win);
        if *h.state & 0x10 != 0 {
            if (*cursor(h)).line == (*h.insstart).line && (*h.insstart).col != 0 {
                (*h.insstart).col = if (*h.insstart).col <= less {
                    0
                } else {
                    (*h.insstart).col - less
                };
            }
            *h.ai_col = if *h.ai_col <= less {
                0
            } else {
                *h.ai_col - less
            };
        }
        if *h.state & 0x100 != 0 && *h.state & 0x200 == 0 && start_col >= 0 {
            while start_col > (*cursor(h)).col {
                (h.replace_join)(0);
                start_col -= 1;
            }
            while start_col < (*cursor(h)).col {
                (h.replace_push_nul)();
                start_col += 1;
            }
        }
        if *h.state & 0x200 != 0 {
            let new_line = duplicate(
                &*h.values,
                (h.line)(*h.current_buf, (*cursor(h)).line),
                (h.line_len)(*h.current_buf, (*cursor(h)).line) as usize,
            );
            *new_line.add((*cursor(h)).col as usize) = 0;
            let new_col = (*cursor(h)).col;
            ((*h.cursor).replace)((*cursor(h)).line, original, false);
            (*cursor(h)).col = original_col;
            *h.splice_pending += 1;
            (h.backspace_col)(0);
            (h.insert_bytes)(new_line);
            ((*h.values).free)(new_line.cast());
            *h.splice_pending -= 1;
            let delta = original_col - new_col;
            (h.splice)(
                (*cursor(h)).line - 1,
                new_col,
                (-delta).max(0),
                delta.max(0),
            );
        }
    }
}
export!(reovim_change_indent,change_indent,(typ:i32,amount:i32,round:i32,changed:bool,context:*mut c_void) -> ());
unsafe fn ex_retab(h: &IndentEditHost, ex: *mut c_void, context: *mut c_void) {
    unsafe {
        let mut got_tab = false;
        let mut spaces = 0;
        let mut start_col = 0;
        let mut start_vcol = 0i64;
        let mut new_line = ptr::without_provenance_mut::<u8>(1);
        let mut new_vts = ptr::null_mut();
        let mut first = 0;
        let mut last = 0;
        let mut indent_only = false;
        let list = load::<i32>(*h.current_win, h.win_list);
        *field::<i32>(*h.current_win, h.win_list) = 0;
        let mut p = load::<*mut u8>(ex, h.ex_arg);
        if prefix(p, b"-indentonly") && matches!(*p.add(11), 0 | 32 | 9) {
            indent_only = true;
            p = p.add(11);
            while matches!(*p, b' ' | b'\t') {
                p = p.add(1);
            }
        }
        let mut ts_string = p;
        if !crate::regex::reovim_tabstop_set(p, &mut new_vts, h.tabstops) {
            return;
        }
        while (*p).is_ascii_digit() || *p == b',' {
            p = p.add(1);
        }
        if new_vts.is_null() {
            new_vts = load(*h.current_buf, h.buf_vts);
            ts_string = ptr::null_mut();
        } else {
            ts_string = duplicate(&*h.values, ts_string, p.offset_from(ts_string) as usize);
        }
        let mut line = load::<i32>(ex, h.ex_first);
        while !ptr::read_volatile(h.got_int) && line <= load::<i32>(ex, h.ex_last) {
            p = (h.line)(*h.current_buf, line);
            let mut old_len = (h.line_len)(*h.current_buf, line);
            let mut col = 0;
            let mut vcol = 0i64;
            let mut undo = false;
            loop {
                if matches!(*p.add(col as usize), b' ' | b'\t') {
                    if !got_tab && spaces == 0 {
                        start_vcol = vcol;
                        start_col = col;
                    }
                    if *p.add(col as usize) == 32 {
                        spaces += 1;
                    } else {
                        got_tab = true;
                    }
                } else {
                    if got_tab || load::<i32>(ex, h.ex_force) != 0 && spaces > 1 {
                        let virtual_len = (vcol - start_vcol) as i32;
                        spaces = virtual_len;
                        let mut tabs = 0;
                        let et = load::<i32>(*h.current_buf, h.buf_expandtab) != 0;
                        if !et {
                            crate::regex::reovim_tabstop_fromto(
                                start_vcol as i32,
                                vcol as i32,
                                load::<i64>(*h.current_buf, h.buf_ts) as i32,
                                new_vts,
                                &mut tabs,
                                &mut spaces,
                                h.tabstops,
                            );
                        }
                        if et || got_tab || spaces + tabs < virtual_len {
                            if !undo {
                                undo = true;
                                if (h.undo_save)(line - 1, line + 1) == 0 {
                                    new_line = ptr::null_mut();
                                    break;
                                }
                            }
                            let len = spaces + tabs;
                            let new_len = old_len
                                .wrapping_sub(col)
                                .wrapping_add(start_col)
                                .wrapping_add(len)
                                .wrapping_add(1);
                            if new_len <= 0 || new_len == i32::MAX {
                                (h.too_long)();
                                break;
                            }
                            new_line = ((*h.values).malloc)(new_len as usize).cast();
                            if start_col > 0 {
                                ptr::copy_nonoverlapping(p, new_line, start_col as usize);
                            }
                            ptr::copy_nonoverlapping(
                                p.add(col as usize),
                                new_line.add((start_col + len) as usize),
                                (old_len - col + 1) as usize,
                            );
                            p = new_line.add(start_col as usize);
                            ptr::write_bytes(p, b'\t', tabs as usize);
                            ptr::write_bytes(p.add(tabs as usize), b' ', spaces as usize);
                            if ((*h.cursor).replace)(line, new_line, false) == 1 {
                                new_line = load(*h.current_buf, h.buf_ml_line);
                                (h.splice)(line - 1, 0, old_len, new_len - 1);
                            }
                            if first == 0 {
                                first = line;
                            }
                            last = line;
                            p = new_line;
                            old_len = new_len - 1;
                            col = start_col + len;
                        }
                    }
                    got_tab = false;
                    spaces = 0;
                    if indent_only {
                        break;
                    }
                }
                let at = p.add(col as usize);
                if *at == 0 {
                    break;
                }
                vcol += i64::from(h.chartabsize(*h.current_win, at, vcol as i32));
                if vcol >= i64::from(i32::MAX) {
                    (h.too_long)();
                    break;
                }
                let ci = crate::render::char_info(at);
                col += next_lisp_char(h, ci).ptr.offset_from(at) as i32;
            }
            if new_line.is_null() {
                break;
            }
            (h.breakcheck)();
            line += 1;
        }
        if ptr::read_volatile(h.got_int) {
            (h.interrupted)();
        }
        let old_vts: *mut i32 = load(*h.current_buf, h.buf_vts);
        let old_count = crate::regex::reovim_tabstop_count(old_vts, h.tabstops);
        let new_count = crate::regex::reovim_tabstop_count(new_vts, h.tabstops);
        if !(old_count == 0
            && new_count == 1
            && load::<i64>(*h.current_buf, h.buf_ts)
                == i64::from(crate::regex::reovim_tabstop_first(new_vts, h.tabstops))
            || old_count > 0 && crate::regex::reovim_tabstop_eq(old_vts, new_vts, h.tabstops))
        {
            (h.redraw_invalid)();
        }
        if first != 0 {
            (h.changed_lines)(first, last + 1);
        }
        *field::<i32>(*h.current_win, h.win_list) = list;
        if !ts_string.is_null() {
            let old_vts: *mut i32 = load(*h.current_buf, h.buf_vts);
            if crate::regex::reovim_tabstop_count(old_vts, h.tabstops) > 0 || new_count > 1 {
                (h.set_vartabs)(ts_string);
                *field::<*mut i32>(*h.current_buf, h.buf_vts) = new_vts;
                ((*h.values).free)(old_vts.cast());
            } else {
                *field::<i64>(*h.current_buf, h.buf_ts) =
                    i64::from(crate::regex::reovim_tabstop_first(new_vts, h.tabstops));
                ((*h.values).free)(new_vts.cast());
            }
            ((*h.values).free)(ts_string.cast());
        }
        crate::cursor::reovim_coladvance(
            *h.current_win,
            load(*h.current_win, h.win_curswant),
            context,
            h.cursor,
        );
        (h.undo_clear)(*h.current_buf);
    }
}
export!(reovim_ex_retab,ex_retab,(ex:*mut c_void,context:*mut c_void) -> ());

impl IndentEditHost {
    #[inline]
    pub(crate) unsafe fn vcol_nolist(&self, a0: *mut Position) -> i32 {
        unsafe {
            let v = (*self.cursor).plines;
            crate::cursor::plines::reovim_getvcol_nolist(a0, v)
        }
    }
}

impl IndentEditHost {
    #[inline]
    pub(crate) unsafe fn col_off(&self, a0: *mut c_void) -> i32 {
        unsafe {
            let v = (*(*(*(*self.cursor).plines).windows).mouse).viewport;
            crate::cursor::viewport::reovim_win_col_off(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn col_off2(&self, a0: *mut c_void) -> i32 {
        unsafe {
            let v = (*(*(*(*self.cursor).plines).windows).mouse).viewport;
            crate::cursor::viewport::reovim_win_col_off2(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn chartabsize(&self, a0: *mut c_void, a1: *mut u8, a2: i32) -> i32 {
        unsafe {
            let v = (*(*(*(*self.cursor).plines).windows).mouse).viewport;
            crate::cursor::plines::reovim_win_chartabsize(a0, a1, a2, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn vcol(&self, a0: *mut Position) -> i32 {
        unsafe {
            let mut col = 0;
            crate::cursor::plines::reovim_getvcol(
                *self.current_win,
                a0,
                &mut col,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                (*self.cursor).plines,
            );
            col
        }
    }
    #[inline]
    pub(crate) unsafe fn changed_cline(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*(*(*self.cursor).plines).windows).mouse).viewport;
            crate::cursor::viewport::reovim_changed_cline_bef_curs(a0, v)
        }
    }
}
