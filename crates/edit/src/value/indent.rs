//! Indentation scans and wrapped-line indentation share the editor's options.
use super::*;
use crate::value::mbyte::Position;
mod host {
    use super::*;
    #[inline(always)]
    pub(super) fn current_buf() -> *mut *mut c_void {
        crate::startup::globals_retired::curbuf.get().cast()
    }
    #[inline(always)]
    pub(super) fn current_win() -> *mut *mut c_void {
        crate::startup::globals_retired::curwin.get().cast()
    }
    #[inline(always)]
    pub(super) fn state() -> *mut i32 {
        crate::startup::globals_retired::State.get().cast()
    }
    #[inline(always)]
    pub(super) fn paste() -> *const i32 {
        crate::startup::globals_retired::p_paste
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(super) fn lispwords() -> *const *mut u8 {
        crate::startup::globals_retired::p_lispwords
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(super) fn script_context() -> *mut super::expression::evaluator::parser::ScriptContext {
        crate::startup::globals_retired::current_sctx.get().cast()
    }
    #[inline(always)]
    pub(super) fn sandbox() -> *mut i32 {
        crate::startup::globals_retired::sandbox.get().cast()
    }
    #[inline(always)]
    pub(super) fn textlock() -> *mut i32 {
        crate::startup::globals_retired::textlock.get().cast()
    }
    #[inline(always)]
    pub(super) fn trylevel() -> *mut i32 {
        crate::startup::globals_retired::trylevel.get().cast()
    }
    #[inline(always)]
    pub(super) fn did_throw() -> *mut bool {
        crate::startup::globals_retired::did_throw.get().cast()
    }
    #[inline(always)]
    pub(super) fn debug() -> *const *mut u8 {
        crate::startup::globals_retired::p_debug
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(super) fn saved_cursor() -> *mut Position {
        crate::startup::globals_retired::saved_cursor.get().cast()
    }
    #[inline(always)]
    pub(super) fn got_int() -> *const bool {
        crate::startup::globals_retired::got_int
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(super) fn report() -> *const i64 {
        crate::startup::globals_retired::p_report
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(super) fn cmd_flags() -> *const i32 {
        crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(super) fn insstart() -> *mut Position {
        crate::startup::globals_retired::Insstart.get().cast()
    }
    pub(super) use crate::cursor::plines::reovim_getvcol_nolist as vcol_nolist;
    pub(super) use crate::cursor::plines::reovim_win_chartabsize as chartabsize;
    pub(super) use crate::cursor::viewport::reovim_win_col_off as col_off;
    pub(super) use crate::cursor::viewport::reovim_win_col_off2 as col_off2;
    #[inline]
    pub(super) fn vcol(a0: &mut Position) -> i32 {
        let mut col = 0;
        let win = {
            // SAFETY: Single-threaded editor runtime; `curwin` is a live `win_T`.
            unsafe { reovim_state::typed_refs::WindowRef::from_raw_unchecked(*current_win()) }
        };
        crate::cursor::plines::vcol(win, a0, Some(&mut col), None, None);
        col
    }
    pub(super) use crate::cursor::viewport::reovim_changed_cline_bef_curs as changed_cline;
}
macro_rules! export {
    (safe $symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        pub fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@unsafe $symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller passes valid editor pointers per the indent contract.
            unsafe { $body }
        }
    };
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $kernel($($arg),*));
    };
    ($symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty => $body:expr) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $body);
    };
}
use crate::cursor::field;
use crate::cursor::load;
use crate::value::cindent::cursor;
use crate::value::operators::XmallocLineBuf;

fn parse_retab_indentonly(arg: &[u8]) -> Option<usize> {
    let rest = arg.strip_prefix(b"-indentonly")?;
    if !matches!(rest.first(), None | Some(b' ' | b'\t')) {
        return None;
    }
    let ws = rest
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count();
    Some(b"-indentonly".len() + ws)
}

/// Returns the byte length of the leading tabstop specification (`[0-9,]*`) in `:retab`.
fn parse_retab_ts_len(arg: &[u8]) -> usize {
    arg.iter()
        .take_while(|&&b| b.is_ascii_digit() || b == b',')
        .count()
}

/// Returns an owned NUL-terminated copy of `bytes[..len.min(bytes.len())]`.
fn build_nul_prefix(bytes: &[u8], len: usize) -> Vec<u8> {
    let take = len.min(bytes.len());
    let mut out = Vec::with_capacity(take + 1);
    out.extend_from_slice(&bytes[..take]);
    out.push(0);
    out
}

/// Pure Safe Rust check for whether `line` contains only ASCII spaces/tabs.
fn is_blank_line(line: &[u8]) -> bool {
    line.iter().all(|&b| matches!(b, b' ' | b'\t'))
}

/// Pure Safe Rust check for smartindent backward scan: true when the first non-blank byte
/// exists and is not `#` (preprocessor directive).
fn is_si_code_line(line: &[u8]) -> bool {
    line.iter()
        .find(|&&b| !matches!(b, b' ' | b'\t'))
        .is_some_and(|&b| b != b'#')
}

/// Pure Safe Rust backward whitespace skip from `col` for smartindent `}` matching.
/// Returns `(new_col, is_closing_paren)`.
fn si_prev_nonwhite_col(line: &[u8], col: i32) -> (i32, bool) {
    let mut i = col;
    if i > 0 {
        loop {
            i -= 1;
            if i <= 0 || !matches!(line.get(i as usize), Some(b' ' | b'\t')) {
                break;
            }
        }
    }
    let is_rparen = line.get(i as usize) == Some(&b')');
    (i, is_rparen)
}

/// Pure Safe Rust comma-separated `'lispwords'` matcher using `copy_option_part_bytes`.
fn lisp_words_match(line: &[u8], lispwords: &[u8]) -> bool {
    let mut stack_buf = [0u8; 128];
    let mut heap_buf = Vec::new();
    let out: &mut [u8] = if lispwords.len() < stack_buf.len() {
        &mut stack_buf[..=lispwords.len()]
    } else {
        heap_buf.resize(lispwords.len() + 1, 0);
        &mut heap_buf
    };
    let mut rest = lispwords;
    while !rest.is_empty() {
        let (len, consumed) = reovim_base::text::copy_option_part_bytes(rest, b",", out);
        if lisp_word_matches(line, &out[..len]) {
            return true;
        }
        let skip = reovim_base::text::skip_to_option_part_offset(&rest[consumed..]);
        let advance = consumed + skip;
        if advance == 0 {
            break;
        }
        rest = &rest[advance..];
    }
    false
}

/// Pure Safe Rust Lisp indent calculation from the matching opening `(` or `[` line.
fn compute_lisp_indent_after_open(
    line: &[u8],
    open_col: i32,
    is_lisp_word: impl Fn(&[u8]) -> bool,
    mut next_char: impl FnMut(usize) -> (i32, usize),
    mut char_width: impl FnMut(i32, usize, i32) -> i32,
) -> i32 {
    let mut idx = 0usize;
    let mut col = open_col;
    let mut amount = 0i32;
    while idx < line.len() && col > 0 {
        let (ch, next_idx) = next_char(idx);
        amount += char_width(amount, idx, ch);
        idx = next_idx;
        col -= 1;
    }
    if idx < line.len() && matches!(line[idx], b'(' | b'[') && is_lisp_word(&line[idx + 1..]) {
        return amount + 2;
    }
    if idx < line.len() {
        idx += 1;
        amount += 1;
    }
    let mut firsttry = amount;
    while idx < line.len() && matches!(line[idx], b' ' | b'\t') {
        amount += char_width(amount, idx, i32::from(line[idx]));
        idx += 1;
    }
    if idx < line.len() && line[idx] != b';' {
        if !matches!(line[idx], b'(' | b'[') {
            firsttry += 1;
        }
        let mut parencount = 0i32;
        let (mut ch, mut next_idx) = next_char(idx);
        if !matches!(ch, 34 | 39 | 35 | 48..=57) {
            let mut quote = false;
            while idx < line.len() && (!matches!(ch, 32 | 9) || quote || parencount != 0) {
                if ch == 34 {
                    quote = !quote;
                }
                if matches!(ch, 40 | 91) && !quote {
                    parencount += 1;
                }
                if matches!(ch, 41 | 93) && !quote {
                    parencount -= 1;
                }
                if ch == 92 && idx + 1 < line.len() {
                    amount += char_width(amount, idx, ch);
                    idx = next_idx;
                    (ch, next_idx) = next_char(idx);
                }
                amount += char_width(amount, idx, ch);
                idx = next_idx;
                if idx < line.len() {
                    (ch, next_idx) = next_char(idx);
                }
            }
        }
        while idx < line.len() && matches!(line[idx], b' ' | b'\t') {
            amount += char_width(amount, idx, i32::from(line[idx]));
            idx += 1;
        }
        if idx >= line.len() || line[idx] == b';' {
            amount = firsttry;
        }
    }
    amount
}
fn inindent_bytes(line: &[u8], col: i32, extra: i32) -> bool {
    let indent_bytes = line
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count() as i32;
    indent_bytes >= col.wrapping_add(extra)
}
fn lisp_word_matches(line: &[u8], word: &[u8]) -> bool {
    let word = match word.iter().position(|&b| b == 0) {
        Some(end) => &word[..end],
        None => word,
    };
    line.starts_with(word) && matches!(line.get(word.len()), None | Some(b' ' | b'\t'))
}
fn indent_size_no_ts_bytes(bytes: &[u8], tab: i32) -> i32 {
    let mut col = 0;
    for &b in bytes {
        match b {
            b' ' => col += 1,
            b'\t' => col += tab,
            _ => return col,
        }
    }
    col
}
fn indent_size_no_ts(bytes: &[u8]) -> i32 {
    // SAFETY: Main-thread editor runtime; byte2cells table is live.
    let tab_cells = unsafe { retired::byte2cells(9) };
    indent_size_no_ts_bytes(bytes, tab_cells)
}
export!(reovim_indent_size_no_ts,(s:*const u8) -> i32 => indent_size_no_ts(core::ffi::CStr::from_ptr(s.cast()).to_bytes()));
fn indent_size_ts_bytes(bytes: &[u8], ts: i64, vts: &[i32]) -> i32 {
    let mut col = 0;
    let width;
    let mut next;
    let mut iter = bytes.iter().copied();
    if let Some((&last_width, head)) = vts.split_last() {
        for &stop in head {
            let mut current = col;
            col += stop;
            loop {
                match iter.next() {
                    Some(b' ') => current += 1,
                    Some(b'\t') => break,
                    _ => return current,
                }
                if current == col {
                    break;
                }
            }
        }
        width = last_width;
        next = col + width;
    } else {
        width = if ts == 0 { 8 } else { ts as i32 };
        next = width;
    }
    for c in iter {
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
    col
}
export!(reovim_indent_size_ts,(s:*const u8,ts:i64,vts:*mut i32) -> i32 => {
    let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
    let vts_slice = if vts.is_null() || *vts < 1 {
        &[]
    } else {
        core::slice::from_raw_parts(vts.add(1), *vts as usize)
    };
    indent_size_ts_bytes(bytes, ts, vts_slice)
});
fn get_number_indent(line: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` line and options are live.
    unsafe {
        if line
            > reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                .read(reovim_state::typed_refs::buf::LINES)
        {
            return -1;
        }
        let mut pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let lead = if *host::state() & 0x10 != 0 || retired::native_edit_format() {
            retired::native_edit_leader(retired::native_edit_line(*host::current_buf(), line))
        } else {
            0
        };
        let pat = reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
            .read(reovim_state::typed_refs::buf::FORMATLIST);
        let prog = retired::vim_regcomp(pat, 1);
        if !prog.is_null() {
            let mut reg = crate::input::empty_regex_match(prog);
            if retired::vim_regexec(
                &mut reg,
                retired::native_edit_line(*host::current_buf(), line).add(lead as usize),
                0,
            ) {
                pos.line = line;
                pos.col = reg.end[0]
                    .offset_from(retired::native_edit_line(*host::current_buf(), line))
                    as i32;
            }
            retired::vim_regfree(reg.prog);
        }
        if pos.line == 0
            || *retired::native_edit_line(*host::current_buf(), pos.line).add(pos.col as usize) == 0
        {
            -1
        } else {
            host::vcol(&mut pos)
        }
    }
}
export!(safe reovim_get_number_indent,get_number_indent,(line:i32) -> i32);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BreakindentOptions {
    shift: i32,
    min: i32,
    sbr: bool,
    list: i32,
    vcol: i32,
}

fn parse_briopt_decimal(bytes: &[u8], strict: bool) -> (i64, usize) {
    let mut i = 0;
    while bytes
        .get(i)
        .is_some_and(|b| b.is_ascii_whitespace() || *b == 0x0b)
    {
        i += 1;
    }
    let mut neg = false;
    if let Some(&sign) = bytes.get(i) {
        if sign == b'-' {
            neg = true;
            i += 1;
        } else if sign == b'+' {
            i += 1;
        }
    }
    let digit_start = i;
    let cutoff = if neg {
        (i64::MAX as u64) + 1
    } else {
        i64::MAX as u64
    };
    let mut acc: u64 = 0;
    let mut overflow = false;
    while let Some(&b) = bytes.get(i) {
        if !b.is_ascii_digit() {
            break;
        }
        let d = u64::from(b - b'0');
        if acc > cutoff / 10 || (acc == cutoff / 10 && d > cutoff % 10) {
            overflow = true;
        } else {
            acc = acc * 10 + d;
        }
        i += 1;
    }
    if i == digit_start {
        if strict {
            std::process::abort();
        }
        return (0, 0);
    }
    if overflow {
        if strict {
            std::process::abort();
        }
        return (0, i);
    }
    let val = if neg {
        (acc as i64).wrapping_neg()
    } else {
        acc as i64
    };
    (val, i)
}

fn parse_briopt_bytes(mut bytes: &[u8]) -> Option<BreakindentOptions> {
    let mut opts = BreakindentOptions {
        shift: 0,
        min: 20,
        sbr: false,
        list: 0,
        vcol: 0,
    };
    while !bytes.is_empty() {
        if let Some(rest) = bytes.strip_prefix(b"shift:")
            && (rest.first() == Some(&b'-') && rest.get(1).is_some_and(u8::is_ascii_digit)
                || rest.first().is_some_and(u8::is_ascii_digit))
        {
            let (val, consumed) = parse_briopt_decimal(rest, true);
            debug_assert!(i32::try_from(val).is_ok());
            opts.shift = val as i32;
            bytes = &rest[consumed..];
        } else if let Some(rest) = bytes.strip_prefix(b"min:")
            && rest.first().is_some_and(u8::is_ascii_digit)
        {
            let (val, consumed) = parse_briopt_decimal(rest, true);
            debug_assert!(i32::try_from(val).is_ok());
            opts.min = val as i32;
            bytes = &rest[consumed..];
        } else if let Some(rest) = bytes.strip_prefix(b"sbr") {
            opts.sbr = true;
            bytes = rest;
        } else if let Some(rest) = bytes.strip_prefix(b"list:") {
            let (val, consumed) = parse_briopt_decimal(rest, false);
            opts.list = val as i32;
            bytes = &rest[consumed..];
        } else if let Some(rest) = bytes.strip_prefix(b"column:") {
            let (val, consumed) = parse_briopt_decimal(rest, false);
            opts.vcol = val as i32;
            bytes = &rest[consumed..];
        }
        match bytes.first() {
            None => break,
            Some(&b',') => bytes = &bytes[1..],
            Some(_) => return None,
        }
    }
    Some(opts)
}

fn briopt_check(briopt: Option<&[u8]>, win: Option<reovim_state::typed_refs::WindowRef>) -> bool {
    // SAFETY: `win` (when present) is a live `WindowRef` whose `W_P_BRIOPT` is NUL-terminated.
    unsafe {
        let bytes = if let Some(b) = briopt {
            b
        } else if let Some(w) = win {
            let p: *mut u8 = load(w.as_ptr(), retired::W_P_BRIOPT);
            core::ffi::CStr::from_ptr(p.cast()).to_bytes()
        } else {
            &[]
        };
        let Some(opts) = parse_briopt_bytes(bytes) else {
            return false;
        };
        if let Some(w) = win {
            *w.field(reovim_state::typed_refs::win::BRIOPT_SHIFT) = opts.shift;
            *w.field(reovim_state::typed_refs::win::BRIOPT_MIN) = opts.min;
            *w.field(reovim_state::typed_refs::win::BRIOPT_SBR) = opts.sbr;
            *w.field(reovim_state::typed_refs::win::BRIOPT_LIST) = opts.list;
            *w.field(reovim_state::typed_refs::win::BRIOPT_VCOL) = opts.vcol;
        }
        true
    }
}
export!(reovim_briopt_check,(briopt:*mut u8,w:*mut c_void) -> bool => briopt_check(
    if briopt.is_null() { None } else { Some(core::ffi::CStr::from_ptr(briopt.cast()).to_bytes()) },
    if w.is_null() { None } else { Some(reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)) },
));
static BRI_FLP_COMPILES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump the breakindent 'formatlistpattern' compile count if `RVI_BRI_STATS_PATH` is set.
pub fn dump_breakindent_stats() {
    if let Ok(path) = std::env::var("RVI_BRI_STATS_PATH")
        && !path.is_empty()
    {
        let count = BRI_FLP_COMPILES.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"flp_compiles\":{count}}}\n"));
    }
}

struct BreakindentPattern {
    bytes: Vec<u8>,
    options: (i32, bool),
    substitution_revision: Option<u64>,
    prog: *mut crate::regex::Prog,
}

thread_local! {
    static BRI_FLP_PROG: std::cell::RefCell<BreakindentPattern> = const {
        std::cell::RefCell::new(BreakindentPattern {
            bytes: Vec::new(),
            options: (0, false),
            substitution_revision: None,
            prog: core::ptr::null_mut(),
        })
    };
}

fn breakindent_flp_prog(flp: &core::ffi::CStr) -> *mut crate::regex::Prog {
    let key = flp.to_bytes();
    // SAFETY: redraw runs on the editor thread with initialized options; `flp` is NUL-terminated,
    // and the cached program is owned here.
    unsafe {
        let options = crate::regex::compile_options_key();
        BRI_FLP_PROG.with(|c| {
            let mut c = c.borrow_mut();
            if c.prog.is_null()
                || c.bytes != key
                || c.options != options
                || c.substitution_revision.is_some_and(|revision| {
                    revision != crate::regex::previous_substitution_revision()
                })
            {
                if !c.prog.is_null() {
                    retired::vim_regfree(c.prog);
                }
                c.substitution_revision = key
                    .contains(&b'~')
                    .then(crate::regex::previous_substitution_revision);
                c.prog = retired::vim_regcomp(flp.as_ptr().cast_mut().cast(), 15);
                BRI_FLP_COMPILES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                c.bytes.clear();
                c.bytes.extend_from_slice(key);
                c.options = options;
            }
            c.prog
        })
    }
}

#[cfg(test)]
fn vartabstop_slice_snapshot(vts: Option<&[i32]>) -> Box<[i32]> {
    let Some(slice) = vts else {
        return Box::default();
    };
    let Some(&count) = slice.first() else {
        return Box::default();
    };
    if count < 1 {
        return Box::default();
    }
    let end = (count as usize).saturating_add(1).min(slice.len());
    slice[1..end].into()
}

#[derive(Debug, PartialEq, Eq)]
struct BreakindentKey {
    buffer_number: i32,
    changedtick: i64,
    tabstop: i64,
    vartabstop: Box<[i32]>,
    listopt: i32,
    no_tabstop: bool,
    display_width: crate::unicode::DisplayWidthKey,
}

#[derive(Default)]
struct BreakindentCache {
    key: Option<BreakindentKey>,
    line: Vec<u8>,
    pattern: Vec<u8>,
    indent: i32,
    list: i32,
}

impl BreakindentCache {
    fn matches(&self, key: &BreakindentKey, line_with_nul: &[u8], pattern_with_nul: &[u8]) -> bool {
        self.key.as_ref() == Some(key)
            && self.line.as_slice() == line_with_nul
            && self.pattern.as_slice() == pattern_with_nul
    }

    fn update(&mut self, key: BreakindentKey, line_with_nul: &[u8], pattern_with_nul: &[u8]) {
        self.key = Some(key);
        self.line.clear();
        self.line.extend_from_slice(line_with_nul);
        self.pattern.clear();
        self.pattern.extend_from_slice(pattern_with_nul);
        self.list = 0;
    }
}

thread_local! {
    static BRI_CACHE: std::cell::RefCell<BreakindentCache> =
        std::cell::RefCell::new(BreakindentCache::default());
}

fn get_breakindent_win(
    win: reovim_state::typed_refs::WindowRef,
    line_cstr: &core::ffi::CStr,
) -> i32 {
    let w = win.as_ptr();
    let line = line_cstr.as_ptr().cast_mut().cast::<u8>();
    // SAFETY: `WindowRef` guarantees `w` and its buffer are live; `line_cstr` is NUL-terminated.
    unsafe {
        let b = win.read(reovim_state::typed_refs::win::BUFFER);
        let effective = win.read(reovim_state::typed_refs::win::VIEW_WIDTH) - host::col_off(w)
            + host::col_off2(w);
        let column = win.read(reovim_state::typed_refs::win::BRIOPT_VCOL);
        let listopt = win.read(reovim_state::typed_refs::win::BRIOPT_LIST);
        let flp = retired::native_edit_flp(b);
        let wopts = crate::value::mbyte::retired::reovim_width_options();
        let uhex = (*crate::startup::globals_retired::dy_flags
            .get()
            .cast_const()
            .cast::<u32>()
            & crate::unicode::DY_FLAG_UHEX)
            != 0;
        let display_width = crate::unicode::DisplayWidthKey::from_options(
            &wopts,
            crate::value::mbyte::arabic_shaping(),
            uhex,
        );
        let vts: *mut i32 = load(b, retired::B_P_VTS_ARRAY);
        let vartabstop: Box<[i32]> = if vts.is_null() || *vts < 1 {
            Box::default()
        } else {
            core::slice::from_raw_parts(vts.add(1), *vts as usize).into()
        };
        let key = BreakindentKey {
            buffer_number: reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::NUMBER),
            changedtick: retired::native_edit_tick(b),
            tabstop: reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::TABSTOP_VALUE),
            vartabstop,
            listopt,
            no_tabstop: win.read(reovim_state::typed_refs::win::LIST) != 0
                && load::<u32>(w, retired::W_LCS_TAB) == 0,
            display_width,
        };
        let line_bytes = line_cstr.to_bytes_with_nul();
        let flp_cstr = core::ffi::CStr::from_ptr(flp.cast());
        let flp_bytes = flp_cstr.to_bytes_with_nul();
        let (indent, list) = BRI_CACHE.with(|slot| {
            let mut cache = slot.borrow_mut();
            // Match the upstream line cache. Regex options only affect compilation
            // when the cached indent is recomputed, not when it is read.
            if !cache.matches(&key, line_bytes, flp_bytes) {
                if column == 0 {
                    cache.indent = if key.no_tabstop {
                        indent_size_no_ts(line_cstr.to_bytes())
                    } else {
                        reovim_indent_size_ts(line, key.tabstop, vts)
                    };
                }
                cache.update(key, line_bytes, flp_bytes);

                if listopt != 0 && column == 0 {
                    drop(cache);
                    let prog = breakindent_flp_prog(flp_cstr);
                    if !prog.is_null() {
                        let mut reg = crate::input::empty_regex_match(prog);
                        if retired::vim_regexec(&mut reg, line, 0) {
                            if listopt > 0 {
                                slot.borrow_mut().list = listopt;
                            } else {
                                let mut p = reg.start[0];
                                let mut width = 0;
                                while p < reg.end[0] {
                                    width += host::chartabsize(w, p, width);
                                    p = p.add(crate::grapheme::reovim_utfc_ptr2len(
                                        p,
                                        crate::value::mbyte::retired::utf_composinglike,
                                    ) as usize);
                                }
                                slot.borrow_mut().indent = width;
                            }
                        }
                        // The engine may replace the compiled program.
                        BRI_FLP_PROG.with(|c| c.borrow_mut().prog = reg.prog);
                    }
                    cache = slot.borrow_mut();
                }
            }
            let indent = if column != 0 {
                cache.list = 0;
                column
            } else {
                cache.indent
                    + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BRIOPT_SHIFT)
            };
            (indent, cache.list)
        });
        let mut bri = indent + host::col_off2(w);
        if listopt > 0 {
            bri += list;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::BRIOPT_SBR)
        {
            bri -= retired::vim_strsize(retired::native_edit_showbreak(w));
        }
        if bri < 0 {
            0
        } else if bri
            > effective
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BRIOPT_MIN)
        {
            (effective
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BRIOPT_MIN))
            .max(0)
        } else {
            bri
        }
    }
}
export!(reovim_get_breakindent_win,(w:*mut c_void,line:*mut u8) -> i32 => get_breakindent_win(reovim_state::typed_refs::WindowRef::from_raw_unchecked(w), core::ffi::CStr::from_ptr(line.cast())));
fn inindent(extra: i32) -> bool {
    // SAFETY: Caller upholds the enclosing unsafe fn and `curwin`/`curbuf` are initialized.
    unsafe {
        let p = cursor();
        let s = retired::native_edit_line(*host::current_buf(), (*p).line);
        let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        inindent_bytes(bytes, (*p).col, extra)
    }
}
export!(safe reovim_inindent,inindent,(extra:i32) -> bool);
fn lisp_match(line_bytes: &[u8]) -> i32 {
    // SAFETY: Main-thread editor runtime; `curbuf` and `'lispwords'` options are initialized.
    unsafe {
        let local = load::<*mut u8>(*host::current_buf(), retired::B_P_LW);
        let word = if *local != 0 {
            local
        } else {
            *host::lispwords()
        };
        let words_bytes = core::ffi::CStr::from_ptr(word.cast()).to_bytes();
        i32::from(lisp_words_match(line_bytes, words_bytes))
    }
}
export!(reovim_lisp_match,(p:*mut u8) -> i32 => lisp_match(core::ffi::CStr::from_ptr(p.cast()).to_bytes()));
fn fixthisline(get: impl FnOnce() -> i32) {
    let amount = get();
    if amount < 0 {
        return;
    }
    // SAFETY: Single-threaded editor runtime; `curbuf` line and indent state are live.
    unsafe {
        retired::entry_change_indent(1, amount, 0, true);
        if retired::linewhite((*cursor()).line) {
            reovim_base::editor_globals::set_did_ai(true);
        }
    }
}
export!(reovim_fixthisline,(get:unsafe extern "C" fn() -> i32) -> () => fixthisline(|| get()));
fn fix_indent() {
    // SAFETY: Single-threaded editor runtime; `curbuf` indent options are live.
    unsafe {
        if *host::paste() != 0 {
            return;
        }
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
            .read(reovim_state::typed_refs::buf::LISP)
            != 0
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                .read(reovim_state::typed_refs::buf::AUTOINDENT)
                != 0
        {
            if retired::entry_use_indentexpr_for_lisp() {
                retired::do_c_expr_indent();
            } else {
                fixthisline(|| retired::entry_get_lisp_indent());
            }
        } else if retired::cindent_on() {
            retired::do_c_expr_indent();
        }
    }
}
export!(safe reovim_fix_indent,fix_indent,() -> ());
fn f_indent(args: &mut Value, ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid mutable `Value` refs; `curbuf` is live.
    unsafe {
        let n = retired::native_edit_lnum(args);
        ret.data.number = if n >= 1
            && n <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                .read(reovim_state::typed_refs::buf::LINES)
        {
            i64::from(retired::entry_get_indent_lnum(n))
        } else {
            -1
        };
    }
}
export!(reovim_f_indent,(args:*mut Value,ret:*mut Value,_data:*mut c_void) -> () => f_indent(&mut *args, &mut *ret));
fn f_lispindent(args: &mut Value, ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid mutable `Value` refs; `curbuf` and cursor are live.
    unsafe {
        let pos = *cursor();
        let n = retired::native_edit_lnum(args);
        if n >= 1
            && n <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                .read(reovim_state::typed_refs::buf::LINES)
        {
            (*cursor()).line = n;
            ret.data.number = i64::from(retired::entry_get_lisp_indent());
            *cursor() = pos;
        } else {
            ret.data.number = -1;
        }
    }
}
export!(reovim_f_lispindent,(args:*mut Value,ret:*mut Value,_data:*mut c_void) -> () => f_lispindent(&mut *args, &mut *ret));

fn get_expr_indent() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `indentexpr` eval state are live.
    unsafe {
        let sandbox = retired::native_edit_insecure();
        let saved = ptr::read(host::script_context());
        let pos = *cursor();
        let want = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .read(reovim_state::typed_refs::win::CURSWANT);
        let setwant = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .read(reovim_state::typed_refs::win::SET_CURSWANT)
            != 0;
        retired::native_edit_set_lnum(i64::from((*cursor()).line));
        if sandbox {
            *host::sandbox() += 1;
        }
        *host::textlock() += 1;
        *host::script_context() = load(*host::current_buf(), retired::B_P_SCRIPT_CTX_INDENTEXPR);
        let expr = reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
            .read(reovim_state::typed_refs::buf::INDENTEXPR);
        let expr_bytes = if expr.is_null() {
            &[][..]
        } else {
            core::ffi::CStr::from_ptr(expr.cast()).to_bytes()
        };
        let copy = build_nul_prefix(expr_bytes, expr_bytes.len());
        let mut indent = retired::eval_to_number(
            core::ffi::CStr::from_bytes_until_nul(&copy).unwrap_or(c""),
            true,
        ) as i32;
        if sandbox {
            *host::sandbox() -= 1;
        }
        *host::textlock() -= 1;
        *host::script_context() = saved;
        let state = *host::state();
        *host::state() = 0x10;
        *cursor() = pos;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::CURSWANT) = want;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::SET_CURSWANT) = i32::from(setwant);
        crate::cursor::reovim_check_cursor_lnum(*host::current_win());
        crate::cursor::reovim_check_cursor_col(*host::current_win());
        *host::state() = state;
        if *host::did_throw() {
            let has_t = core::ffi::CStr::from_ptr((*host::debug()).cast())
                .to_bytes()
                .contains(&b't');
            if !has_t || *host::trylevel() == 0 {
                retired::handle_did_throw();
                *host::did_throw() = false;
            }
        }
        if indent < 0 {
            indent = retired::entry_get_indent_lnum((*cursor()).line);
        }
        indent
    }
}
export!(safe reovim_get_expr_indent,get_expr_indent,() -> i32);
/// Builds the leading indent bytes for `copy_indent` in a single Safe Rust pass.
fn build_copied_indent(
    size: i32,
    src: &[u8],
    expandtab: bool,
    padding: impl Fn(i32) -> i32,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut todo = size;
    let mut done = 0i32;
    let mut col = 0i32;
    for &b in src {
        if todo <= 0 || !matches!(b, b' ' | b'\t') {
            break;
        }
        if b == b'\t' {
            let pad = padding(done);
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
        out.push(b);
    }
    let pad = padding(done);
    if todo >= pad && !expandtab {
        todo -= pad;
        col += pad;
        out.push(b'\t');
    }
    if !expandtab {
        loop {
            let pad = padding(col);
            if todo < pad {
                break;
            }
            todo -= pad;
            col += pad;
            out.push(b'\t');
        }
    }
    if todo > 0 {
        out.resize(out.len() + todo as usize, b' ');
    }
    out
}

struct IndentBuildResult {
    line: Vec<u8>,
    indent_len: i32,
    skipcols: i32,
    old_offset: i32,
    new_offset: i32,
}

/// Plans and constructs the NUL-terminated re-indented line for `set_indent` in pure Safe Rust.
/// Returns `None` if the line already has the requested indent and `keep_existing` is false.
fn plan_and_build_indent(
    size: i32,
    oldline: &[u8],
    et: bool,
    preserve: bool,
    keep_existing: bool,
    padding: impl Fn(i32) -> i32,
) -> Option<IndentBuildResult> {
    let mut idx = 0usize;
    let mut todo = size;
    let mut done = 0i32;
    let mut original = -1i32;
    let mut changed = false;
    if !et || preserve {
        let mut col = 0i32;
        if preserve {
            while todo > 0 && idx < oldline.len() && matches!(oldline[idx], b' ' | b'\t') {
                let width = if oldline[idx] == b'\t' {
                    padding(done)
                } else {
                    1
                };
                if todo < width {
                    break;
                }
                todo -= width;
                done += width;
                idx += 1;
            }
            col = done;
            if et {
                original = idx as i32;
            }
            let width = padding(done);
            if todo >= width && original == -1 {
                changed = true;
                todo -= width;
                col += width;
            }
        }
        loop {
            let width = padding(col);
            if todo < width {
                break;
            }
            if oldline.get(idx).copied() != Some(b'\t') {
                changed = true;
            } else {
                idx += 1;
            }
            todo -= width;
            col += width;
        }
    }
    while todo > 0 {
        if oldline.get(idx).copied() != Some(b' ') {
            changed = true;
        } else {
            idx += 1;
        }
        todo -= 1;
    }
    if !changed && !oldline.get(idx).is_some_and(|&b| matches!(b, b' ' | b'\t')) && !keep_existing {
        return None;
    }
    let mut tail_start = if keep_existing {
        0
    } else {
        while oldline.get(idx).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
            idx += 1;
        }
        idx
    };

    let mut out = Vec::new();
    let mut skipcols = 0i32;
    if original != -1 {
        let orig = original as usize;
        todo = size - done;
        skipcols = original;
        out.extend_from_slice(&oldline[..orig]);
        tail_start = orig;
        while oldline
            .get(tail_start)
            .is_some_and(|&b| matches!(b, b' ' | b'\t'))
        {
            tail_start += 1;
        }
    } else {
        todo = size;
        if !et {
            done = 0;
            if preserve {
                let mut pidx = 0usize;
                while todo > 0 && pidx < oldline.len() && matches!(oldline[pidx], b' ' | b'\t') {
                    let width = if oldline[pidx] == b'\t' {
                        padding(done)
                    } else {
                        1
                    };
                    if todo < width {
                        break;
                    }
                    todo -= width;
                    done += width;
                    out.push(oldline[pidx]);
                    pidx += 1;
                    skipcols += 1;
                }
                let width = padding(done);
                if todo >= width {
                    out.push(b'\t');
                    todo -= width;
                    done += width;
                }
                while oldline
                    .get(pidx)
                    .is_some_and(|&b| matches!(b, b' ' | b'\t'))
                {
                    pidx += 1;
                }
                tail_start = pidx;
            }
            loop {
                let width = padding(done);
                if todo < width {
                    break;
                }
                out.push(b'\t');
                todo -= width;
                done += width;
            }
        }
    }
    if todo > 0 {
        out.resize(out.len() + todo as usize, b' ');
    }
    let new_offset = out.len() as i32;
    let old_offset = tail_start as i32;
    out.extend_from_slice(&oldline[tail_start..]);
    Some(IndentBuildResult {
        line: out,
        indent_len: new_offset,
        skipcols,
        old_offset,
        new_offset,
    })
}

/// Builds a retabbed line replacing `old_line[start_col..col]` with
/// `tabs` tab bytes followed by `spaces` space bytes.
fn build_retab_line(
    old_line: &[u8],
    start_col: usize,
    col: usize,
    tabs: usize,
    spaces: usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(start_col + tabs + spaces + (old_line.len() - col));
    out.extend_from_slice(&old_line[..start_col]);
    out.resize(out.len() + tabs, b'\t');
    out.resize(out.len() + spaces, b' ');
    out.extend_from_slice(&old_line[col..]);
    out
}

/// Pure Safe Rust builder combining a copied indent prefix with an existing line.
fn build_copied_indent_line(indent: &[u8], line: &[u8]) -> XmallocLineBuf {
    let mut out = XmallocLineBuf::with_capacity(indent.len() + line.len());
    out.push_slice(indent);
    out.push_slice(line);
    out
}

fn copy_indent(size: i32, src_bytes: &[u8]) -> bool {
    // SAFETY: Current buffer and cursor obey the editor indent contract on the main thread.
    unsafe {
        let b = *host::current_buf();
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b);
        let ts = buf_ref.read(reovim_state::typed_refs::buf::TABSTOP_VALUE);
        let et = buf_ref.read(reovim_state::typed_refs::buf::EXPANDTAB) != 0;
        let vts = load(b, retired::B_P_VTS_ARRAY);
        let indent = build_copied_indent(size, src_bytes, et, |col| {
            crate::render::reovim_tabstop_padding(col, ts, vts)
        });
        let cur_line_ptr = retired::native_edit_line(b, (*cursor()).line);
        let cur_line_len = retired::native_edit_len(b, (*cursor()).line).max(0) as usize;
        let cur_line = core::slice::from_raw_parts(cur_line_ptr, cur_line_len);
        let line = build_copied_indent_line(&indent, cur_line).into_xmalloc_cstr();
        crate::storage::memline::native::ml_replace((*cursor()).line, line, false);
        (*cursor()).col = indent.len() as i32;
        true
    }
}
export!(reovim_copy_indent,(size:i32,src:*mut u8) -> bool => copy_indent(size, core::ffi::CStr::from_ptr(src.cast()).to_bytes()));
fn ins_try_si(c: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` smartindent state is live.
    unsafe {
        if ((reovim_base::editor_globals::did_si() || reovim_base::editor_globals::can_si_back())
            && c == 123)
            || (reovim_base::editor_globals::can_si() && c == 125 && inindent(0))
        {
            let matched = if c == 125 {
                retired::native_edit_findmatch(123)
            } else {
                ptr::null_mut()
            };
            if !matched.is_null() {
                let old = *cursor();
                let text = retired::native_edit_line(*host::current_buf(), (*matched).line);
                let text_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                let (mut i, is_rparen) = si_prev_nonwhite_col(text_bytes, (*matched).col);
                (*cursor()).line = (*matched).line;
                (*cursor()).col = i;
                if is_rparen {
                    let pos = retired::native_edit_findmatch(40);
                    if !pos.is_null() {
                        *cursor() = *pos;
                    }
                }
                i = retired::entry_get_indent_lnum((*cursor()).line);
                *cursor() = old;
                if *host::state() & 0x200 != 0 {
                    retired::entry_change_indent(1, i, 0, true);
                } else {
                    set_indent(i, 1);
                }
            } else if (*cursor()).col > 0 {
                let mut change = true;
                if c == 123 && reovim_base::editor_globals::can_si_back() && (*cursor()).line > 1 {
                    let old = *cursor();
                    let indent = retired::entry_get_indent_lnum((*cursor()).line);
                    while (*cursor()).line > 1 {
                        (*cursor()).line -= 1;
                        let p = retired::native_edit_line(*host::current_buf(), (*cursor()).line);
                        let line_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                        if is_si_code_line(line_bytes) {
                            break;
                        }
                    }
                    if retired::entry_get_indent_lnum((*cursor()).line) >= indent {
                        change = false;
                    }
                    *cursor() = old;
                }
                if change {
                    retired::native_edit_shift(true, false, 1, true);
                }
            }
        }
        if (*cursor()).col > 0 && reovim_base::editor_globals::can_si() && c == 35 && inindent(0) {
            reovim_base::editor_globals::set_old_indent(retired::entry_get_indent_lnum(
                (*cursor()).line,
            ));
            set_indent(0, 1);
        }
        reovim_base::editor_globals::set_ai_col(
            reovim_base::editor_globals::ai_col().min((*cursor()).col),
        );
    }
}
export!(safe reovim_ins_try_si,ins_try_si,(c:i32) -> ());
fn set_indent(size: i32, flags: i32) -> bool {
    // SAFETY: Current buffer, cursor, and memline pointers obey the editor indent contract.
    unsafe {
        let b = *host::current_buf();
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b);
        let et = buf_ref.read(reovim_state::typed_refs::buf::EXPANDTAB) != 0;
        let keep_existing = flags & 2 != 0;
        let preserve =
            !keep_existing && buf_ref.read(reovim_state::typed_refs::buf::PRESERVEINDENT) != 0;
        let ts = buf_ref.read(reovim_state::typed_refs::buf::TABSTOP_VALUE);
        let vts = load(b, retired::B_P_VTS_ARRAY);
        let old_ptr = retired::native_edit_line(b, (*cursor()).line);
        let old_len = retired::native_edit_len(b, (*cursor()).line).max(0) as usize;
        let old_slice = core::slice::from_raw_parts(old_ptr, old_len);
        let Some(built) =
            plan_and_build_indent(size, old_slice, et, preserve, keep_existing, |c| {
                crate::render::reovim_tabstop_padding(c, ts, vts)
            })
        else {
            return false;
        };
        assert!(built.line.len() < i32::MAX as usize);
        let result = if flags & 4 == 0 || retired::u_savesub((*cursor()).line) == 1 {
            let newline = XmallocLineBuf::from_vec(built.line).into_xmalloc_cstr();
            crate::storage::memline::native::ml_replace((*cursor()).line, newline, false);
            if flags & 8 == 0 {
                retired::native_edit_splice(
                    (*cursor()).line - 1,
                    built.skipcols,
                    built.old_offset - built.skipcols,
                    built.new_offset - built.skipcols,
                );
            }
            if flags & 1 != 0 {
                retired::changed_bytes((*cursor()).line, 0);
            }
            if (*host::saved_cursor()).line == (*cursor()).line {
                if (*host::saved_cursor()).col >= built.old_offset {
                    (*host::saved_cursor()).col += built.indent_len - built.old_offset;
                } else if (*host::saved_cursor()).col >= built.new_offset {
                    (*host::saved_cursor()).col = built.new_offset;
                }
            }
            true
        } else {
            false
        };
        (*cursor()).col = built.indent_len;
        result
    }
}
export!(safe reovim_set_indent,set_indent,(size:i32,flags:i32) -> bool);
fn next_lisp_char(ci: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    // SAFETY: `ci` holds a live grapheme cursor within a NUL-terminated buffer line.
    unsafe {
        let next = ci.ptr.add(ci.chr.len as usize);
        if *next < 0x80 {
            crate::render::char_info(next)
        } else {
            crate::render::reovim_utfc_next_direct(
                ci,
                crate::grapheme::utf8proc_grapheme_break_stateful,
                crate::value::mbyte::arabic_shaping(),
            )
        }
    }
}
fn get_lisp_indent(context: &mut crate::input::edit::text::CharacterSizeContext) -> i32 {
    let context = core::ptr::from_mut(context).cast::<c_void>();
    // SAFETY: `context` is a valid mutable `Context`; `curwin`/`curbuf`/cursor are live.
    unsafe {
        let realpos = *cursor();
        (*cursor()).col = 0;
        let paren = retired::native_edit_findmatch(40);
        let pos = if paren.is_null() {
            let bracket = retired::native_edit_findmatch(91);
            if bracket.is_null() {
                None
            } else {
                Some(*bracket)
            }
        } else {
            let paren = *paren;
            let bracket = retired::native_edit_findmatch(91);
            if bracket.is_null() || ((*bracket).line, (*bracket).col) < (paren.line, paren.col) {
                Some(paren)
            } else {
                Some(*bracket)
            }
        };
        let Some(pos) = pos else {
            *cursor() = realpos;
            return 0;
        };
        let mut amount = -1;
        let mut parencount = 0;
        loop {
            (*cursor()).line -= 1;
            if (*cursor()).line < pos.line {
                break;
            }
            if retired::linewhite((*cursor()).line) {
                continue;
            }
            let that = retired::native_edit_line(*host::current_buf(), (*cursor()).line);
            parencount += lisp_paren_delta(core::ffi::CStr::from_ptr(that.cast()).to_bytes());
            if parencount == 0 {
                amount = retired::entry_get_indent_lnum((*cursor()).line);
                break;
            }
        }
        if amount == -1 {
            (*cursor()).line = pos.line;
            (*cursor()).col = pos.col;
            let line = retired::native_edit_line(*host::current_buf(), pos.line);
            let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
            let typ = crate::cursor::init_size(context, *host::current_win(), pos.line, line);
            let local = load::<*mut u8>(*host::current_buf(), retired::B_P_LW);
            let lw_ptr = if *local != 0 {
                local
            } else {
                *host::lispwords()
            };
            let lw_bytes = core::ffi::CStr::from_ptr(lw_ptr.cast()).to_bytes();
            amount = compute_lisp_indent_after_open(
                line_bytes,
                pos.col,
                |tail| lisp_words_match(tail, lw_bytes),
                |idx| {
                    let ci = crate::render::char_info(line.add(idx));
                    let next = next_lisp_char(ci);
                    (ci.chr.value, next.ptr.offset_from(line) as usize)
                },
                |cur_amount, idx, ch| {
                    crate::cursor::char_size(typ, cur_amount, line.add(idx), ch, context).width
                },
            );
        }
        *cursor() = realpos;
        amount
    }
}
export!(reovim_get_lisp_indent,(context:*mut c_void) -> i32 => get_lisp_indent(&mut *context.cast::<crate::input::edit::text::CharacterSizeContext>()));
fn op_reindent(
    op: &mut crate::input::buffer::OperatorArguments,
    how: unsafe extern "C" fn() -> i32,
    context: &mut crate::input::edit::text::CharacterSizeContext,
) {
    let op = core::ptr::from_mut(op).cast::<c_void>();
    // SAFETY: `op` and `context` are valid mutable refs; `curbuf`/cursor are live.
    unsafe {
        let mut i = 0;
        let mut first_changed = 0;
        let mut last_changed = 0;
        let start = (*cursor()).line;
        if !retired::native_edit_modifiable() {
            return;
        }
        let count = load::<i32>(op, retired::OP_LINE_COUNT);
        let lisp = core::ptr::fn_addr_eq(
            how,
            retired::entry_get_lisp_indent as unsafe extern "C" fn() -> i32,
        );
        if retired::native_edit_undo_lines(start - 1, start + count) == 1 {
            i = count - 1;
            while i >= 0 && !ptr::read_volatile(host::got_int()) {
                if i > 1 && (i % 50 == 0 || i == count - 1) && i64::from(count) > *host::report() {
                    let line = (*cursor()).line;
                    (*cursor()).line = start;
                    retired::native_edit_progress(i, false);
                    (*cursor()).line = line;
                }
                if i != count - 1 || count == 1 || !lisp {
                    let p = retired::native_edit_line(*host::current_buf(), (*cursor()).line);
                    let line_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                    let amount = if is_blank_line(line_bytes) {
                        0
                    } else if lisp {
                        get_lisp_indent(context)
                    } else {
                        how()
                    };
                    if amount >= 0 && set_indent(amount, 0) {
                        if first_changed == 0 {
                            first_changed = (*cursor()).line;
                        }
                        last_changed = (*cursor()).line;
                    }
                }
                (*cursor()).line += 1;
                (*cursor()).col = 0;
                i -= 1;
            }
        }
        (*cursor()).line = start;
        retired::beginline(6);
        let visual = load::<bool>(op, retired::OP_IS_VISUAL);
        if last_changed != 0 {
            retired::native_edit_changed_lines(
                first_changed,
                if visual {
                    start + count
                } else {
                    last_changed + 1
                },
            );
        } else if visual {
            retired::native_edit_redraw_inverted();
        }
        if i64::from(count) > *host::report() {
            retired::native_edit_progress(count - (i + 1), true);
        }
        if *host::cmd_flags() & 0x800 == 0 {
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                .field(reovim_state::typed_refs::buf::OPERATION_START)
                .cast::<Position>() = load(op, retired::OP_START);
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                .field(reovim_state::typed_refs::buf::OPERATION_END)
                .cast::<Position>() = load(op, retired::OP_END);
        }
    }
}
export!(reovim_op_reindent,(op:*mut c_void,how:unsafe extern "C" fn()->i32,context:*mut c_void) -> () => op_reindent(&mut *op.cast::<crate::input::buffer::OperatorArguments>(), how, &mut *context.cast::<crate::input::edit::text::CharacterSizeContext>()));
fn change_indent(
    typ: i32,
    amount: i32,
    round: i32,
    changed: bool,
    context: &mut crate::input::edit::text::CharacterSizeContext,
) {
    let context = core::ptr::from_mut(context).cast::<c_void>();
    // SAFETY: `context` is a valid mutable `Context`; `curwin`/`curbuf`/cursor are live.
    unsafe {
        let mut original: *mut u8 = ptr::null_mut();
        let mut original_col = 0;
        if *host::state() & 0x200 != 0 {
            let cur_ptr = retired::native_edit_line(*host::current_buf(), (*cursor()).line);
            let cur_len =
                retired::native_edit_len(*host::current_buf(), (*cursor()).line).max(0) as usize;
            original = XmallocLineBuf::from_slice(core::slice::from_raw_parts(cur_ptr, cur_len))
                .into_xmalloc_cstr();
            original_col = (*cursor()).col;
        }
        let list = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .read(reovim_state::typed_refs::win::LIST);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::LIST) = 0;
        let mut vcol = host::vcol_nolist(cursor());
        let mut start_col = (*cursor()).col;
        let mut new_col = start_col;
        retired::beginline(1);
        new_col -= (*cursor()).col;
        let mut less = (*cursor()).col;
        if new_col < 0 {
            vcol = retired::entry_get_indent_lnum((*cursor()).line) - vcol;
        }
        if new_col > 0 {
            start_col = -1;
        }
        if typ == 1 {
            set_indent(amount, i32::from(changed));
        } else {
            let state = *host::state();
            if state & 0x200 != 0 {
                *host::state() = 0x10;
            }
            retired::native_edit_shift(typ == 3, round != 0, 1, changed);
            *host::state() = state;
        }
        less -= (*cursor()).col;
        if new_col >= 0 {
            if new_col == 0 {
                less = i32::MAX;
            }
            new_col += (*cursor()).col;
        } else if *host::state() & 0x10 == 0 {
            new_col = (*cursor()).col;
        } else {
            vcol = retired::entry_get_indent_lnum((*cursor()).line) - vcol;
            let end = vcol.max(0);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
                .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN) = end;
            new_col = 0;
            let line = retired::native_edit_line(*host::current_buf(), (*cursor()).line);
            vcol = 0;
            if *line != 0 {
                let kind = crate::cursor::init_size(context, *host::current_win(), 0, line);
                let mut ci = crate::render::char_info(line);
                loop {
                    let next = vcol
                        + crate::cursor::char_size(kind, vcol, ci.ptr, ci.chr.value, context).width;
                    if next > end {
                        break;
                    }
                    vcol = next;
                    ci = next_lisp_char(ci);
                    if *ci.ptr == 0 {
                        break;
                    }
                }
                new_col = ci.ptr.offset_from(line) as i32;
            }
            let virtcol =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
                    .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
            if vcol != virtcol {
                (*cursor()).col = new_col;
                let len = (virtcol - vcol) as usize;
                let mut spaces = vec![b' '; len];
                spaces.push(0);
                new_col += len as i32;
                retired::ins_str(spaces.as_mut_ptr(), len);
            }
            less = i32::MAX;
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::LIST) = list;
        (*cursor()).col = new_col.max(0);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
        host::changed_cline(*host::current_win());
        if *host::state() & 0x10 != 0 {
            if (*cursor()).line == (*host::insstart()).line && (*host::insstart()).col != 0 {
                (*host::insstart()).col = if (*host::insstart()).col <= less {
                    0
                } else {
                    (*host::insstart()).col - less
                };
            }
            reovim_base::editor_globals::set_ai_col(
                if reovim_base::editor_globals::ai_col() <= less {
                    0
                } else {
                    reovim_base::editor_globals::ai_col() - less
                },
            );
        }
        if *host::state() & 0x100 != 0 && *host::state() & 0x200 == 0 && start_col >= 0 {
            while start_col > (*cursor()).col {
                retired::replace_join(0);
                start_col -= 1;
            }
            while start_col < (*cursor()).col {
                retired::replace_push_nul();
                start_col += 1;
            }
        }
        if *host::state() & 0x200 != 0 {
            let cur_ptr = retired::native_edit_line(*host::current_buf(), (*cursor()).line);
            let cur_len =
                retired::native_edit_len(*host::current_buf(), (*cursor()).line).max(0) as usize;
            let cur_slice = core::slice::from_raw_parts(cur_ptr, cur_len);
            let new_col = (*cursor()).col;
            let mut new_line = build_nul_prefix(cur_slice, new_col.max(0) as usize);
            crate::storage::memline::native::ml_replace((*cursor()).line, original, false);
            (*cursor()).col = original_col;
            reovim_base::editor_globals::set_curbuf_splice_pending(
                reovim_base::editor_globals::curbuf_splice_pending() + 1,
            );
            retired::backspace_until_column(0);
            retired::ins_bytes(new_line.as_mut_ptr());
            reovim_base::editor_globals::set_curbuf_splice_pending(
                reovim_base::editor_globals::curbuf_splice_pending() - 1,
            );
            let delta = original_col - new_col;
            retired::native_edit_splice(
                (*cursor()).line - 1,
                new_col,
                (-delta).max(0),
                delta.max(0),
            );
        }
    }
}
export!(reovim_change_indent,(typ:i32,amount:i32,round:i32,changed:bool,context:*mut c_void) -> () => change_indent(typ, amount, round, changed, &mut *context.cast::<crate::input::edit::text::CharacterSizeContext>()));
fn ex_retab(ex: &mut crate::value::abi_types::Exarg) {
    let ex = core::ptr::from_mut(ex).cast::<c_void>();
    // SAFETY: `ex` is a valid mutable `Exarg`; `curwin`/`curbuf` are live.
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
        let list = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .read(reovim_state::typed_refs::win::LIST);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::LIST) = 0;
        let mut p = load::<*mut u8>(ex, retired::EX_ARG);
        let arg_bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        let after_indentonly = if let Some(advance) = parse_retab_indentonly(arg_bytes) {
            indent_only = true;
            p = p.add(advance);
            &arg_bytes[advance..]
        } else {
            arg_bytes
        };
        if !retired::entry_tabstop_set(p, &mut new_vts) {
            return;
        }
        let ts_len = parse_retab_ts_len(after_indentonly);
        let mut ts_string: Option<Vec<u8>> = if new_vts.is_null() {
            new_vts = load(*host::current_buf(), retired::B_P_VTS_ARRAY);
            None
        } else {
            Some(build_nul_prefix(after_indentonly, ts_len))
        };
        let mut line = load::<i32>(ex, retired::EX_LINE1);
        while !ptr::read_volatile(host::got_int()) && line <= load::<i32>(ex, retired::EX_LINE2) {
            p = retired::native_edit_line(*host::current_buf(), line);
            let mut old_len = retired::native_edit_len(*host::current_buf(), line);
            let mut col = 0;
            let mut vcol = 0i64;
            let mut undo = false;
            loop {
                let cur_slice = core::slice::from_raw_parts(p, old_len.max(0) as usize);
                if let Some(&ch @ (b' ' | b'\t')) = cur_slice.get(col as usize) {
                    if !got_tab && spaces == 0 {
                        start_vcol = vcol;
                        start_col = col;
                    }
                    if ch == b' ' {
                        spaces += 1;
                    } else {
                        got_tab = true;
                    }
                } else {
                    if got_tab || load::<i32>(ex, retired::EX_FORCEIT) != 0 && spaces > 1 {
                        let virtual_len = (vcol - start_vcol) as i32;
                        spaces = virtual_len;
                        let mut tabs = 0;
                        let et = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *host::current_buf(),
                        )
                        .read(reovim_state::typed_refs::buf::EXPANDTAB)
                            != 0;
                        if !et {
                            retired::entry_tabstop_fromto(
                                start_vcol as i32,
                                vcol as i32,
                                reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                    *host::current_buf(),
                                )
                                .read(reovim_state::typed_refs::buf::TABSTOP_VALUE)
                                    as i32,
                                new_vts,
                                &mut tabs,
                                &mut spaces,
                            );
                        }
                        if et || got_tab || spaces + tabs < virtual_len {
                            if !undo {
                                undo = true;
                                if retired::u_save(line - 1, line + 1) == 0 {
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
                                retired::native_text_too_long();
                                break;
                            }
                            let built = build_retab_line(
                                cur_slice,
                                start_col as usize,
                                col as usize,
                                tabs as usize,
                                spaces as usize,
                            );
                            new_line = XmallocLineBuf::from_vec(built).into_xmalloc_cstr();
                            if crate::storage::memline::native::ml_replace(line, new_line, false)
                                == 1
                            {
                                new_line = load(*host::current_buf(), retired::B_ML_LINE_PTR);
                                retired::native_edit_splice(line - 1, 0, old_len, new_len - 1);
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
                vcol += i64::from(host::chartabsize(*host::current_win(), at, vcol as i32));
                if vcol >= i64::from(i32::MAX) {
                    retired::native_text_too_long();
                    break;
                }
                let ci = crate::render::char_info(at);
                col += next_lisp_char(ci).ptr.offset_from(at) as i32;
            }
            if new_line.is_null() {
                break;
            }
            retired::line_breakcheck();
            line += 1;
        }
        if ptr::read_volatile(host::got_int()) {
            retired::native_edit_interrupted();
        }
        let old_vts: *mut i32 = load(*host::current_buf(), retired::B_P_VTS_ARRAY);
        let old_count = retired::entry_tabstop_count(old_vts);
        let new_count = retired::entry_tabstop_count(new_vts);
        if !(old_count == 0
            && new_count == 1
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                .read(reovim_state::typed_refs::buf::TABSTOP_VALUE)
                == i64::from(retired::entry_tabstop_first(new_vts))
            || old_count > 0 && retired::tabstop_eq(old_vts, new_vts))
        {
            retired::native_edit_redraw_invalid();
        }
        if first != 0 {
            retired::native_edit_changed_lines(first, last + 1);
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::LIST) = list;
        if let Some(ref mut ts_buf) = ts_string {
            let old_vts: *mut i32 = load(*host::current_buf(), retired::B_P_VTS_ARRAY);
            if retired::entry_tabstop_count(old_vts) > 0 || new_count > 1 {
                retired::native_edit_vartabs(ts_buf.as_mut_ptr());
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                    .field(reovim_state::typed_refs::buf::TABSTOPS) = new_vts;
                crate::allocation::xfree(old_vts.cast());
            } else {
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buf())
                    .field(reovim_state::typed_refs::buf::TABSTOP_VALUE) =
                    i64::from(retired::entry_tabstop_first(new_vts));
                crate::allocation::xfree(new_vts.cast());
            }
        }
        let curwin = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win());
        crate::cursor::reovim_coladvance(
            curwin,
            curwin.read(reovim_state::typed_refs::win::CURSWANT),
        );
        retired::native_edit_undo_clear(*host::current_buf());
    }
}
export!(reovim_ex_retab,(ex:*mut c_void,_context:*mut c_void) -> () => ex_retab(&mut *ex.cast::<crate::value::abi_types::Exarg>()));

pub mod retired;

/// Pure Safe Rust Lisp parenthesis/bracket balance delta for a single line.
/// Ignores `;` line comments, `\`-escaped characters, and `"..."` string literals.
pub(crate) fn lisp_paren_delta(line: &[u8]) -> i32 {
    let mut delta = 0i32;
    let mut i = 0usize;
    while i < line.len() {
        match line[i] {
            b';' => break,
            b'\\' => {
                i += if i + 1 < line.len() { 2 } else { 1 };
            }
            b'"' if i + 1 < line.len() => {
                i += 1;
                while i < line.len() && line[i] != b'"' {
                    if line[i] == b'\\' {
                        i += 1;
                        if i >= line.len() {
                            break;
                        }
                    }
                    i += 1;
                }
                if i < line.len() {
                    i += 1;
                }
            }
            b'(' | b'[' => {
                delta += 1;
                i += 1;
            }
            b')' | b']' => {
                delta -= 1;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    delta
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_display_width_key() -> crate::unicode::DisplayWidthKey {
        crate::unicode::DisplayWidthKey {
            emoji: false,
            ambiguous: false,
            arabic_shaping: false,
            uhex: false,
            chartab_gen: 0,
            cellwidths_gen: 0,
        }
    }

    fn make_key(vts: Option<&[i32]>) -> BreakindentKey {
        let vartabstop = vartabstop_slice_snapshot(vts);
        BreakindentKey {
            buffer_number: 1,
            changedtick: 7,
            tabstop: 8,
            vartabstop,
            listopt: 0,
            no_tabstop: false,
            display_width: dummy_display_width_key(),
        }
    }

    #[test]
    fn bri_cache_key_misses_on_vartabstop_same_address_aba_reuse() {
        // Simulate a heap buffer reused at the exact same address with different `vts` values
        // (`vts="4,8"` -> freed -> reallocated at same address as `vts="2,2"`).
        let mut vts_buf = [2i32, 4, 8];
        let saved_addr = vts_buf.as_ptr() as usize;

        let key1 = make_key(Some(&vts_buf));
        assert_eq!(&*key1.vartabstop, &[4, 8]);

        let cache = BreakindentCache {
            key: Some(key1),
            indent: 12,
            ..BreakindentCache::default()
        };

        // Same buffer address, same contents -> cache hit.
        let key_same = make_key(Some(&vts_buf));
        assert_eq!(cache.key.as_ref(), Some(&key_same));

        // Mutate the same buffer in place at the exact same address (ABA reuse).
        vts_buf[1] = 2;
        vts_buf[2] = 2;
        assert_eq!(vts_buf.as_ptr() as usize, saved_addr);

        let key2 = make_key(Some(&vts_buf));
        assert_eq!(&*key2.vartabstop, &[2, 2]);
        assert_ne!(
            cache.key.as_ref(),
            Some(&key2),
            "reusing the same vts address with different tabstops must miss BRI_CACHE"
        );
    }

    #[test]
    fn bri_cache_vartabstop_snapshot_handles_null_empty_and_count_change() {
        let key_null = make_key(None);
        assert!(key_null.vartabstop.is_empty());

        let mut vts_buf = [0i32, 4, 8];
        let saved_addr = vts_buf.as_ptr() as usize;
        let key_zero = make_key(Some(&vts_buf));
        assert!(key_zero.vartabstop.is_empty());
        assert_eq!(key_null, key_zero);

        // Changing count in place at the same address (`[1, 4]` -> `[2, 4, 8]`) must miss.
        vts_buf[0] = 1;
        assert_eq!(vts_buf.as_ptr() as usize, saved_addr);
        let key_one = make_key(Some(&vts_buf));
        assert_eq!(&*key_one.vartabstop, &[4]);
        assert_ne!(key_zero, key_one);

        vts_buf[0] = 2;
        assert_eq!(vts_buf.as_ptr() as usize, saved_addr);
        let key_two = make_key(Some(&vts_buf));
        assert_eq!(&*key_two.vartabstop, &[4, 8]);
        assert_ne!(key_one, key_two);
    }

    #[test]
    fn indent_size_ts_bytes_handles_fixed_and_variable_tabstops() {
        assert_eq!(indent_size_ts_bytes(b"", 4, &[]), 0);
        assert_eq!(indent_size_ts_bytes(b"   x", 4, &[]), 3);
        assert_eq!(indent_size_ts_bytes(b"\tx", 4, &[]), 4);
        assert_eq!(indent_size_ts_bytes(b"  \tx", 4, &[]), 4);
        assert_eq!(indent_size_ts_bytes(b"\t  \tx", 0, &[]), 16);
        assert_eq!(indent_size_ts_bytes(b"\t\t\tx", 8, &[2, 4, 8]), 14);
        assert_eq!(indent_size_ts_bytes(b" \t  \tx", 8, &[3, 5]), 8);
        assert_eq!(indent_size_ts_bytes(b"  x", 8, &[4, 8]), 2);
    }

    #[test]
    fn parse_briopt_bytes_parses_valid_and_rejects_malformed_options() {
        assert_eq!(
            parse_briopt_bytes(b""),
            Some(BreakindentOptions {
                shift: 0,
                min: 20,
                sbr: false,
                list: 0,
                vcol: 0,
            })
        );
        assert_eq!(
            parse_briopt_bytes(b"shift:-4,min:12,sbr,list:-1,column:30"),
            Some(BreakindentOptions {
                shift: -4,
                min: 12,
                sbr: true,
                list: -1,
                vcol: 30,
            })
        );
        assert_eq!(
            parse_briopt_bytes(b"sbr,"),
            Some(BreakindentOptions {
                shift: 0,
                min: 20,
                sbr: true,
                list: 0,
                vcol: 0,
            })
        );
        assert_eq!(parse_briopt_bytes(b"shift:"), None);
        assert_eq!(parse_briopt_bytes(b"min:-3"), None);
        assert_eq!(parse_briopt_bytes(b"unknown:1"), None);
        assert_eq!(parse_briopt_bytes(b"sbr:1"), None);
    }

    #[test]
    fn indent_size_no_ts_inindent_lisp_match_and_retab_arg() {
        assert_eq!(super::indent_size_no_ts_bytes(b"", 4), 0);
        assert_eq!(super::indent_size_no_ts_bytes(b"  \t x", 4), 7);
        assert_eq!(super::indent_size_no_ts_bytes(b"\t\t", 2), 4);

        assert!(super::inindent_bytes(b"  \tfoo", 3, 0));
        assert!(super::inindent_bytes(b"  \tfoo", 2, 1));
        assert!(!super::inindent_bytes(b"  \tfoo", 4, 0));

        assert!(super::lisp_word_matches(b"defun foo", b"defun"));
        assert!(super::lisp_word_matches(b"defun", b"defun"));
        assert!(!super::lisp_word_matches(b"defunx foo", b"defun"));
        assert!(super::lisp_word_matches(b"let\t(x)", b"let\0ignored"));

        assert_eq!(super::parse_retab_indentonly(b"-indentonly"), Some(11));
        assert_eq!(super::parse_retab_indentonly(b"-indentonly  \t4"), Some(14));
        assert_eq!(super::parse_retab_indentonly(b"-indentonlyx"), None);
        assert_eq!(super::parse_retab_indentonly(b"4"), None);

        assert_eq!(super::lisp_paren_delta(b"(defun foo (x) (+ x 1))"), 0);
        assert_eq!(super::lisp_paren_delta(b"(let ([a 1] ; ) ignored"), 2);
        assert_eq!(super::lisp_paren_delta(b"(str \"(\\\"(\")"), 0);
        assert_eq!(super::lisp_paren_delta(b"(str \"(\\\"(\") )"), -1);
        assert_eq!(super::lisp_paren_delta(b"\\( )"), -1);
    }

    #[test]
    fn breakindent_cache_matches_and_updates_without_strcmp() {
        let make_key = |changedtick| super::BreakindentKey {
            buffer_number: 1,
            changedtick,
            tabstop: 4,
            vartabstop: Box::new([]),
            listopt: 0,
            no_tabstop: false,
            display_width: crate::unicode::DisplayWidthKey {
                ambiguous: false,
                emoji: false,
                arabic_shaping: false,
                uhex: false,
                chartab_gen: 0,
                cellwidths_gen: 0,
            },
        };
        let key1 = make_key(10);
        let key2 = make_key(11);
        let mut cache = super::BreakindentCache::default();
        assert!(!cache.matches(&key1, b"  foo\0", b"^\\s*\\d+\\.\0"));
        cache.list = 7;
        cache.update(key1, b"  foo\0", b"^\\s*\\d+\\.\0");
        assert_eq!(cache.list, 0);
        assert!(cache.matches(cache.key.as_ref().unwrap(), b"  foo\0", b"^\\s*\\d+\\.\0"));
        assert!(!cache.matches(cache.key.as_ref().unwrap(), b"  bar\0", b"^\\s*\\d+\\.\0"));
        assert!(!cache.matches(cache.key.as_ref().unwrap(), b"  foo\0", b"other\0"));
        assert!(!cache.matches(&key2, b"  foo\0", b"^\\s*\\d+\\.\0"));
    }

    #[test]
    fn build_copied_indent_copies_prefix_and_pads_with_tabs_or_spaces() {
        let fixed_ts = |col: i32| 4 - (col % 4);
        assert_eq!(
            super::build_copied_indent(6, b"  \tfoo", false, fixed_ts),
            b"  \t  "
        );
        assert_eq!(
            super::build_copied_indent(10, b"  foo", false, fixed_ts),
            b"  \t\t  "
        );
        assert_eq!(
            super::build_copied_indent(6, b"  foo", true, fixed_ts),
            b"      "
        );
        assert_eq!(
            super::build_copied_indent(2, b"\tfoo", false, fixed_ts),
            b"  "
        );
    }

    #[test]
    fn plan_and_build_indent_handles_et_preserve_keep_and_noop() {
        let fixed_ts = |col: i32| 4 - (col % 4);
        // No-op when indent already matches exactly.
        assert!(super::plan_and_build_indent(4, b"\tfoo", false, false, false, fixed_ts).is_none());
        assert!(
            super::plan_and_build_indent(4, b"    foo", true, false, false, fixed_ts).is_none()
        );

        // Replace spaces with tabs when et=false.
        let r = super::plan_and_build_indent(6, b"  foo", false, false, false, fixed_ts).unwrap();
        assert_eq!(r.line, b"\t  foo");
        assert_eq!(r.indent_len, 3);
        assert_eq!(r.old_offset, 2);
        assert_eq!(r.new_offset, 3);
        assert_eq!(r.skipcols, 0);

        // Preserve existing tab prefix with et=true.
        let r2 = super::plan_and_build_indent(6, b"\tfoo", true, true, false, fixed_ts).unwrap();
        assert_eq!(r2.line, b"\t  foo");
        assert_eq!(r2.indent_len, 3);
        assert_eq!(r2.skipcols, 1);
        assert_eq!(r2.old_offset, 1);

        // keep_existing (flags & 2 != 0) prepends indent without stripping original whitespace.
        let r3 = super::plan_and_build_indent(4, b"  foo", true, false, true, fixed_ts).unwrap();
        assert_eq!(r3.line, b"      foo");
        assert_eq!(r3.indent_len, 4);
        assert_eq!(r3.old_offset, 0);
    }

    #[test]
    fn build_retab_line_replaces_whitespace_span_with_tabs_and_spaces() {
        assert_eq!(
            super::build_retab_line(b"foo    bar", 3, 7, 1, 1),
            b"foo\t bar"
        );
        assert_eq!(
            super::build_retab_line(b"    hello", 0, 4, 1, 0),
            b"\thello"
        );
    }

    #[test]
    fn si_blank_retab_and_lisp_words_helpers_are_bounds_safe() {
        assert_eq!(super::parse_retab_ts_len(b"4,8,12 trailing"), 6);
        assert_eq!(super::parse_retab_ts_len(b"abc"), 0);
        assert_eq!(super::build_nul_prefix(b"hello", 3), b"hel\0");
        assert_eq!(super::build_nul_prefix(b"hi", 10), b"hi\0");

        assert!(super::is_blank_line(b""));
        assert!(super::is_blank_line(b"  \t  "));
        assert!(!super::is_blank_line(b"  x"));

        assert!(super::is_si_code_line(b"  if (x)"));
        assert!(!super::is_si_code_line(b"  #ifdef FOO"));
        assert!(!super::is_si_code_line(b"   \t"));

        assert_eq!(super::si_prev_nonwhite_col(b"if (a) {", 7), (5, true));
        assert_eq!(super::si_prev_nonwhite_col(b"foo {", 4), (2, false));
        assert_eq!(super::si_prev_nonwhite_col(b"   {", 3), (0, false));
        assert_eq!(super::si_prev_nonwhite_col(b"{", 0), (0, false));

        assert!(super::lisp_words_match(b"defun foo", b"let,defun,lambda"));
        assert!(super::lisp_words_match(b"lambda", b"let,defun,lambda"));
        assert!(!super::lisp_words_match(b"defunx foo", b"let,defun,lambda"));
        assert!(!super::lisp_words_match(b"foo", b""));
    }

    #[test]
    fn compute_lisp_indent_after_open_handles_lispwords_tokens_quotes_and_comments() {
        fn ascii_next(line: &[u8]) -> impl Fn(usize) -> (i32, usize) + '_ {
            move |idx: usize| (i32::from(line[idx]), idx + 1)
        }
        let ascii_width = |_amount: i32, _idx: usize, ch: i32| if ch == 9 { 4 } else { 1 };

        // Lispword `(defun foo` -> open_col + 2
        let line1 = b"  (defun foo (x)";
        assert_eq!(
            super::compute_lisp_indent_after_open(
                line1,
                2,
                |tail| super::lisp_words_match(tail, b"defun,let"),
                ascii_next(line1),
                ascii_width,
            ),
            4
        );

        // Non-lispword with argument `(foo bar` -> aligns to `bar` (col 5)
        let line2 = b"(foo bar";
        assert_eq!(
            super::compute_lisp_indent_after_open(
                line2,
                0,
                |_| false,
                ascii_next(line2),
                ascii_width,
            ),
            5
        );

        // Non-lispword followed only by comment `(foo ; comment` -> firsttry (open_col + 2)
        let line3 = b"(foo ; comment";
        assert_eq!(
            super::compute_lisp_indent_after_open(
                line3,
                0,
                |_| false,
                ascii_next(line3),
                ascii_width,
            ),
            2
        );

        // Nested list immediately after `(`: `((a b) c` -> aligns to `c` (col 7)
        let line4 = b"((a b) c";
        assert_eq!(
            super::compute_lisp_indent_after_open(
                line4,
                0,
                |_| false,
                ascii_next(line4),
                ascii_width,
            ),
            7
        );

        // Literal / quoted form `(123 456` -> aligns to `123` (col 1)
        let line5 = b"(123 456";
        assert_eq!(
            super::compute_lisp_indent_after_open(
                line5,
                0,
                |_| false,
                ascii_next(line5),
                ascii_width,
            ),
            1
        );
    }
}
