//! Native Rust replacement for `upstream/neovim/runtime/plugin/matchparen.vim` (RS-154).
//!
//! Eliminates two interpreted Vimscript calls (`CursorMovedI` + `TextChangedI`) per
//! insert keystroke: deduplicates `(win, buf, changedtick, line, col, insert_mode)`,
//! caches parsed `'matchpairs'` with an ASCII bitmask, and reads memline directly
//! so non-pair characters return with zero allocations.

use std::cell::RefCell;
use std::ffi::{CStr, c_void};

use crate::api::autocmd::{AutocmdOptions, create_augroup, create_autocmd};
use crate::api::native_call as api;
use crate::script::native::{NativeEvent, NativeResult, register};
use crate::script::{Object, ScriptFn};

const B_CHANGEDTICK: usize = 224;
const B_P_MPS: usize = 10568;
const MODE_INSERT: i32 = 0x10;
const MAX_PAIRS: usize = 16;
const MAX_MPS_RAW: usize = 96;
const MAX_WIN_MATCHES: usize = 32;

const TS_SKIP_EXPR: &str = "match(v:lua.vim.treesitter.get_captures_at_cursor(), 'string\\|character\\|singlequote\\|escape\\|symbol\\|comment') != -1";
const SYN_SKIP_EXPR: &str = "synstack(\".\", col(\".\"))->indexof({_, id -> synIDattr(id, \"name\") =~? \"string\\\\|character\\\\|singlequote\\\\|escape\\\\|symbol\\\\|comment\"}) >= 0";
const SH_CASE_EXPR: &str = "synstack(\".\", col(\".\"))->indexof({_, id -> synIDattr(id, \"name\") =~? \"shSnglCase\"}) >= 0";

struct CachedMatchPairs {
    raw: [u8; MAX_MPS_RAW],
    raw_len: usize,
    ascii_mask: u128,
    has_non_ascii: bool,
    pairs: [(char, char); MAX_PAIRS],
    pairs_len: usize,
}

impl CachedMatchPairs {
    const fn new() -> Self {
        Self {
            raw: [0; MAX_MPS_RAW],
            raw_len: 0,
            ascii_mask: 0,
            has_non_ascii: false,
            pairs: [('\0', '\0'); MAX_PAIRS],
            pairs_len: 0,
        }
    }

    #[inline(never)]
    fn update(&mut self, mps: &[u8]) {
        if mps.len() <= MAX_MPS_RAW && self.raw_len == mps.len() && &self.raw[..self.raw_len] == mps
        {
            return;
        }
        if mps.len() <= MAX_MPS_RAW {
            self.raw[..mps.len()].copy_from_slice(mps);
            self.raw_len = mps.len();
        } else {
            self.raw_len = usize::MAX;
        }
        self.ascii_mask = 0;
        self.has_non_ascii = false;
        self.pairs_len = 0;
        let Ok(s) = core::str::from_utf8(mps) else {
            return;
        };
        let mut chars = s.chars();
        while let (Some(open), Some(sep), Some(close)) = (chars.next(), chars.next(), chars.next())
        {
            if sep != ':' {
                continue;
            }
            if self.pairs_len < MAX_PAIRS {
                self.pairs[self.pairs_len] = (open, close);
                self.pairs_len += 1;
            }
            for ch in [open, close] {
                if ch.is_ascii() {
                    self.ascii_mask |= 1u128 << (ch as u8);
                } else {
                    self.has_non_ascii = true;
                }
            }
            let _ = chars.next();
        }
    }

    #[inline]
    fn may_match_byte(&self, byte: u8) -> bool {
        if byte < 128 {
            (self.ascii_mask & (1u128 << byte)) != 0
        } else {
            self.has_non_ascii
        }
    }

    fn find_char(&self, ch: char) -> Option<(char, char, bool)> {
        if ch.is_ascii() && (self.ascii_mask & (1u128 << (ch as u8))) == 0 {
            return None;
        }
        for &(o, c) in &self.pairs[..self.pairs_len] {
            if ch == o {
                return Some((o, c, false));
            }
            if ch == c {
                return Some((o, c, true));
            }
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CursorKey {
    win: i32,
    buf: i32,
    tick: i64,
    line: i32,
    col: i32,
    insert_mode: bool,
}

struct MatchParenState {
    window_matches: [(i32, i64); MAX_WIN_MATCHES],
    window_matches_len: usize,
    last_key: Option<CursorKey>,
    mps: CachedMatchPairs,
    group_id: Option<i64>,
    commands_registered: bool,
}

thread_local! {
    static STATE: RefCell<MatchParenState> = const { RefCell::new(MatchParenState {
        window_matches: [(0, 0); MAX_WIN_MATCHES],
        window_matches_len: 0,
        last_key: None,
        mps: CachedMatchPairs::new(),
        group_id: None,
        commands_registered: false,
    }) };
}

struct PairHit {
    open: char,
    close: char,
    is_close: bool,
    before_bytes: usize,
}

#[inline(never)]
fn obj_s(s: &str) -> Object {
    Object::Str(s.to_owned())
}

#[inline(never)]
fn call_fn(name: &str, args: &[Object]) -> Option<Object> {
    api::call_function(name, args.to_vec()).ok()
}

#[inline(never)]
fn call_api(name: &str, args: &[Object]) -> Option<Object> {
    api::call(name, args).ok()
}

fn get_global_int(name: &str, default: i64) -> i64 {
    match call_api("nvim_get_var", &[obj_s(name)]) {
        Some(Object::Int(n)) => n,
        Some(Object::Bool(b)) => i64::from(b),
        _ => default,
    }
}

fn var_exists_global(name: &str) -> bool {
    call_api("nvim_get_var", &[obj_s(name)]).is_some()
}

fn eval_int(expr: &str) -> Option<i64> {
    call_api("nvim_eval", &[obj_s(expr)]).map(|v| api::int(&v))
}

fn find_pair_at_cursor(
    mps: &CachedMatchPairs,
    line: &[u8],
    col: usize,
    insert_mode: bool,
) -> Option<PairHit> {
    if let Some(&b) = line.get(col)
        && mps.may_match_byte(b)
        && let Some(ch) = if b < 0x80 {
            Some(b as char)
        } else {
            core::str::from_utf8(&line[col..]).ok()?.chars().next()
        }
        && let Some((open, close, is_close)) = mps.find_char(ch)
    {
        return Some(PairHit {
            open,
            close,
            is_close,
            before_bytes: 0,
        });
    }
    if insert_mode && col > 0 && col <= line.len() && mps.may_match_byte(line[col - 1]) {
        let (ch, before_bytes) = if line[col - 1] < 0x80 {
            (line[col - 1] as char, 1)
        } else {
            let ch = core::str::from_utf8(&line[..col])
                .ok()?
                .chars()
                .next_back()?;
            (ch, ch.len_utf8())
        };
        if let Some((open, close, is_close)) = mps.find_char(ch) {
            return Some(PairHit {
                open,
                close,
                is_close,
                before_bytes,
            });
        }
    }
    None
}

#[inline(never)]
fn remove_matches_for_win(win: i32) {
    let mut to_del = [0i64; MAX_WIN_MATCHES];
    let mut del_len = 0usize;
    STATE.with(|c| {
        let st = &mut *c.borrow_mut();
        let mut i = 0;
        while i < st.window_matches_len {
            let (w, id) = st.window_matches[i];
            if w == win {
                to_del[del_len] = id;
                del_len += 1;
                st.window_matches_len -= 1;
                st.window_matches[i] = st.window_matches[st.window_matches_len];
            } else {
                i += 1;
            }
        }
    });
    for &id in &to_del[..del_len] {
        let _ = call_fn("matchdelete", &[Object::Int(id)]);
    }
}

fn remove_matches_current_win() {
    // SAFETY: Main editor thread; `curwin` is valid while autocmds/commands execute.
    let win = unsafe {
        let p = *(&raw const crate::startup::globals_retired::curwin).cast::<*mut c_void>();
        if p.is_null() { 0 } else { *p.cast::<i32>() }
    };
    if win != 0 {
        remove_matches_for_win(win);
    }
    STATE.with(|c| c.borrow_mut().last_key = None);
}

fn resolve_skip_expr(buf: i32) -> Option<&'static str> {
    if !var_exists_global("syntax_on") {
        return Some("0");
    }
    let syntax_on =
        matches!(api::buf_option(i64::from(buf), "syntax"), Ok(Object::Str(s)) if s == "on");
    let has_ts = call_api(
        "nvim_buf_get_var",
        &[Object::Int(i64::from(buf)), obj_s("ts_highlight")],
    )
    .is_some();
    if has_ts && !syntax_on {
        return Some(TS_SKIP_EXPR);
    }
    if matches!(api::buf_option(i64::from(buf), "filetype"), Ok(Object::Str(s)) if s == "sh")
        && eval_int(SH_CASE_EXPR).is_some_and(|n| n != 0)
    {
        return None;
    }
    match eval_int(SYN_SKIP_EXPR) {
        Some(n) if n != 0 => Some("0"),
        Some(_) => Some(SYN_SKIP_EXPR),
        None => None,
    }
}

fn esc_pair_char(ch: char) -> Object {
    match ch {
        '[' => obj_s("\\["),
        ']' => obj_s("\\]"),
        _ => Object::Str(ch.to_string()),
    }
}

#[inline(never)]
fn highlight_pair_hit(
    win: i32,
    buf: i32,
    line_1based: i32,
    col_0based: i32,
    insert_mode: bool,
    hit: PairHit,
) {
    let saved_pos = if hit.before_bytes > 0 {
        let saved = call_fn("getcurpos", &[]);
        let _ = call_fn(
            "cursor",
            &[
                Object::Int(i64::from(line_1based)),
                Object::Int(i64::from(col_0based + 1 - hit.before_bytes as i32)),
            ],
        );
        saved
    } else {
        None
    };

    let mut found: Option<(i64, i64, i64, i64)> = None;
    if let Some(s_skip) = resolve_skip_expr(buf) {
        let top = call_fn("line", &[obj_s("w0")])
            .map(|v| api::int(&v))
            .unwrap_or(1);
        let bot = call_fn("line", &[obj_s("w$")])
            .map(|v| api::int(&v))
            .unwrap_or(i64::from(line_1based));
        let (s_flags, stopline) = if hit.is_close {
            ("nbW", top)
        } else {
            ("nW", bot)
        };
        let (tvar, tdef) = if insert_mode {
            ("matchparen_insert_timeout", 60)
        } else {
            ("matchparen_timeout", 300)
        };
        let timeout = match call_api(
            "nvim_buf_get_var",
            &[Object::Int(i64::from(buf)), obj_s(tvar)],
        ) {
            Some(Object::Int(n)) => n,
            _ => get_global_int(tvar, tdef),
        };
        if let Some(Object::Array(items)) = call_fn(
            "searchpairpos",
            &[
                esc_pair_char(hit.open),
                obj_s(""),
                esc_pair_char(hit.close),
                obj_s(s_flags),
                obj_s(s_skip),
                Object::Int(stopline),
                Object::Int(timeout),
            ],
        ) && items.len() >= 2
        {
            found = Some((api::int(&items[0]), api::int(&items[1]), top, bot));
        }
    }

    if let Some(saved) = saved_pos {
        let _ = call_fn("setpos", &[obj_s("."), saved]);
    }

    let Some((m_lnum, m_col, top, bot)) = found else {
        return;
    };
    if m_lnum > 0 && m_lnum >= top && m_lnum <= bot {
        let mut positions = Vec::with_capacity(2);
        if get_global_int("matchparen_disable_cursor_hl", 0) == 0 {
            positions.push(Object::Array(vec![
                Object::Int(i64::from(line_1based)),
                Object::Int(i64::from(col_0based + 1) - hit.before_bytes as i64),
            ]));
        }
        positions.push(Object::Array(vec![Object::Int(m_lnum), Object::Int(m_col)]));
        if let Some(id_obj) = call_fn(
            "matchaddpos",
            &[
                obj_s("MatchParen"),
                Object::Array(positions),
                Object::Int(10),
            ],
        ) {
            let id = api::int(&id_obj);
            if id > 0 {
                STATE.with(|c| {
                    let st = &mut *c.borrow_mut();
                    if st.window_matches_len < MAX_WIN_MATCHES {
                        st.window_matches[st.window_matches_len] = (win, id);
                        st.window_matches_len += 1;
                    }
                });
            }
        }
    }
}

#[inline(never)]
fn highlight_matching_pair() {
    // SAFETY: Called on the main editor thread from autocmds / user commands.
    let (win, buf, line_1based, col_0based, insert_mode, hit) = unsafe {
        if crate::popupmenu::reovim_pum_visible() {
            remove_matches_current_win();
            return;
        }
        let curwin = *(&raw const crate::startup::globals_retired::curwin).cast::<*mut c_void>();
        let curbuf = *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>();
        if curwin.is_null() || curbuf.is_null() {
            return;
        }
        let win = *curwin.cast::<i32>();
        let buf = *curbuf.cast::<i32>();
        let tick = *curbuf.cast::<u8>().add(B_CHANGEDTICK).cast::<i64>();
        let pos = *curwin
            .cast::<u8>()
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast::<crate::value::mbyte::Position>();
        let insert_mode =
            (*(&raw const crate::startup::globals_retired::State).cast::<i32>() & MODE_INSERT) != 0;
        let key = CursorKey {
            win,
            buf,
            tick,
            line: pos.line,
            col: pos.col,
            insert_mode,
        };
        let mps_ptr = *curbuf.cast::<u8>().add(B_P_MPS).cast::<*const u8>();
        let mps = if mps_ptr.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(mps_ptr.cast()).to_bytes()
        };
        let ml = crate::host_tables::memline();
        let line_ptr = crate::storage::memline::reovim_ml_get(pos.line, ml);
        let line_len = crate::storage::memline::reovim_ml_length(pos.line, ml).max(0) as usize;
        let line_slice = if line_ptr.is_null() || line_len == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(line_ptr, line_len)
        };
        let Some(hit) = STATE.with(|c| {
            let mut st = c.borrow_mut();
            if st.last_key == Some(key) {
                return None;
            }
            st.mps.update(mps);
            st.last_key = Some(key);
            Some(find_pair_at_cursor(
                &st.mps,
                line_slice,
                pos.col.max(0) as usize,
                insert_mode,
            ))
        }) else {
            return;
        };
        (win, buf, pos.line, pos.col, insert_mode, hit)
    };

    remove_matches_for_win(win);
    if let Some(hit) = hit {
        highlight_pair_hit(win, buf, line_1based, col_0based, insert_mode, hit);
    }
}

fn for_each_win(action: fn(i32)) {
    if let Some(Object::Array(wins)) = call_api("nvim_list_wins", &[]) {
        for w in wins {
            let win = api::int(&w) as i32;
            let _ = api::win_call(win, || {
                action(win);
                Ok(())
            });
        }
    }
}

fn do_win_highlight(_win: i32) {
    STATE.with(|c| c.borrow_mut().last_key = None);
    highlight_matching_pair();
}

fn no_matchparen() {
    for_each_win(remove_matches_for_win);
    STATE.with(|c| {
        let mut st = c.borrow_mut();
        st.window_matches_len = 0;
        st.last_key = None;
    });
    let _ = call_api("nvim_del_var", &[obj_s("loaded_matchparen")]);
    let _ = create_augroup("matchparen", true);
}

fn do_matchparen() {
    load_native();
    for_each_win(do_win_highlight);
}

type NativeCb = fn(&NativeEvent<'_>) -> NativeResult;

#[inline(never)]
fn add_au(events: &[&str], group: Option<i64>, once: bool, cb: NativeCb) {
    let _ = create_autocmd(
        events,
        AutocmdOptions {
            group: group.map(Object::Int),
            once,
            ..Default::default()
        },
        ScriptFn::native(register(cb)),
    );
}

fn cb_highlight(_: &NativeEvent<'_>) -> NativeResult {
    highlight_matching_pair();
    NativeResult::Keep
}
fn cb_remove(_: &NativeEvent<'_>) -> NativeResult {
    remove_matches_current_win();
    NativeResult::Keep
}
fn cb_buf_win_enter(_: &NativeEvent<'_>) -> NativeResult {
    add_au(
        &["SafeState"],
        STATE.with(|c| c.borrow().group_id),
        true,
        cb_highlight,
    );
    NativeResult::Keep
}

#[cfg(feature = "steel")]
fn steel_do_mp(_: &[steel::SteelVal]) -> steel::rvals::Result<steel::SteelVal> {
    do_matchparen();
    Ok(steel::SteelVal::Void)
}
#[cfg(feature = "steel")]
fn steel_no_mp(_: &[steel::SteelVal]) -> steel::rvals::Result<steel::SteelVal> {
    no_matchparen();
    Ok(steel::SteelVal::Void)
}

#[cfg(feature = "steel")]
fn register_user_commands() {
    type SteelFn = fn(&[steel::SteelVal]) -> steel::rvals::Result<steel::SteelVal>;
    for (name, f) in [
        ("DoMatchParen", steel_do_mp as SteelFn),
        ("NoMatchParen", steel_no_mp as SteelFn),
    ] {
        if let Ok(id) = crate::steel::register_ref(steel::SteelVal::FuncV(f)) {
            let _ = call_api(
                "nvim_create_user_command",
                &[
                    obj_s(name),
                    Object::Fn(ScriptFn::from_steel_ref(id)),
                    Object::Dict(vec![("force".into(), Object::Bool(true))]),
                ],
            );
        }
    }
}
#[cfg(not(feature = "steel"))]
fn register_user_commands() {}

/// Native Steel-mode entry point replacing `plugin/matchparen.vim`.
#[inline(never)]
pub(crate) fn load_native() {
    if var_exists_global("loaded_matchparen")
        || api::global_option("compatible").is_ok_and(|v| v.is_truthy())
    {
        return;
    }
    let _ = call_api(
        "nvim_set_var",
        &[obj_s("loaded_matchparen"), Object::Int(1)],
    );
    for (name, val) in [
        ("matchparen_timeout", 300),
        ("matchparen_insert_timeout", 60),
        ("matchparen_disable_cursor_hl", 0),
    ] {
        if !var_exists_global(name) {
            let _ = call_api("nvim_set_var", &[obj_s(name), Object::Int(val)]);
        }
    }

    let group_id = create_augroup("matchparen", true).ok();
    add_au(
        &[
            "CursorMoved",
            "CursorMovedI",
            "WinEnter",
            "WinScrolled",
            "TextChanged",
            "TextChangedI",
        ],
        group_id,
        false,
        cb_highlight,
    );
    add_au(&["BufWinEnter"], group_id, false, cb_buf_win_enter);
    add_au(
        &["WinLeave", "BufLeave", "TextChangedP"],
        group_id,
        false,
        cb_remove,
    );

    let need_cmds = STATE.with(|c| {
        let mut st = c.borrow_mut();
        st.group_id = group_id;
        st.last_key = None;
        let need = !st.commands_registered;
        st.commands_registered = true;
        need
    });
    if need_cmds {
        register_user_commands();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_find_pairs() {
        let mut mps = CachedMatchPairs::new();
        mps.update(b"(:),{:},[:],<:>,\xe3\x80\x8c:\xe3\x80\x8d");
        assert!(mps.has_non_ascii && mps.may_match_byte(b'(') && !mps.may_match_byte(b'a'));
        assert_eq!(mps.find_char('('), Some(('(', ')', false)));
        assert_eq!(mps.find_char('」'), Some(('「', '」', true)));
        assert_eq!(mps.find_char('x'), None);
        assert!(find_pair_at_cursor(&mps, b"foo(bar)", 4, false).is_none());
        let h1 = find_pair_at_cursor(&mps, b"foo(bar)", 4, true).unwrap();
        assert_eq!(
            (h1.open, h1.close, h1.is_close, h1.before_bytes),
            ('(', ')', false, 1)
        );
        let h2 = find_pair_at_cursor(&mps, b"foo(bar)", 7, false).unwrap();
        assert_eq!(
            (h2.open, h2.close, h2.is_close, h2.before_bytes),
            ('(', ')', true, 0)
        );
    }
}
