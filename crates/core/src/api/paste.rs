//! Native port of upstream `vim.paste` (`runtime/lua/vim/_core/editor.lua`).
//!
//! `nvim_paste` uses it in Steel startup mode while `vim.paste` is still the stock Lua
//! function. Lua mode, and any session where Lua code replaced `vim.paste`, keep calling Lua.

use super::{
    buffer::{entry_nvim_buf_get_lines, entry_nvim_buf_set_lines},
    helpers,
    vim::{nvim_feedkeys, nvim_get_mode, nvim_put},
    vimscript::{nvim_call_function, nvim_command},
    window::entry_nvim_win_get_cursor,
};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiError as Error, ApiObject as Object, ApiString as String,
    },
};
use core::{ffi::CStr, ptr};

const LUA_INTERNAL_CALL: u64 = u64::MAX - 1;
const KIND_INTEGER: i32 = 2;
const KIND_STRING: i32 = 4;
const KIND_ARRAY: i32 = 5;
const NO_ERROR: i32 = -1;

/// The upvalues `vim.paste` keeps between calls.
struct PasteSession {
    startpos: Option<[i64; 4]>,
    tdots: u64,
    tick: u64,
    got_line1: bool,
    undo_started: bool,
    trailing_nl: bool,
}

static mut SESSION: PasteSession = PasteSession {
    startpos: None,
    tdots: 0,
    tick: 0,
    got_line1: false,
    undo_started: false,
    trailing_nl: false,
};

#[cfg(feature = "steel")]
mod stock {
    use crate::ffi::luajit::{
        lua_gettop, lua_pushstring, lua_rawequal, lua_rawget, lua_rawgeti, lua_settop, lua_type,
        luaL_ref,
    };
    use crate::lua::converter::State;
    use core::sync::atomic::{AtomicI32, Ordering};

    const REGISTRY: i32 = -10000;
    const GLOBALS: i32 = -10002;
    const LUA_TTABLE: i32 = 5;
    const LUA_TFUNCTION: i32 = 6;
    static STOCK_REF: AtomicI32 = AtomicI32::new(-1);

    /// Pushes `vim.paste` with raw reads only, so no metamethod runs.
    unsafe fn push_vim_paste(state: *mut State) -> bool {
        unsafe {
            lua_pushstring(state, c"vim".as_ptr().cast());
            lua_rawget(state, GLOBALS);
            if lua_type(state, -1) != LUA_TTABLE {
                return false;
            }
            lua_pushstring(state, c"paste".as_ptr().cast());
            lua_rawget(state, -2);
            lua_type(state, -1) == LUA_TFUNCTION
        }
    }

    pub(crate) unsafe fn remember(state: *mut State) {
        unsafe {
            let top = lua_gettop(state);
            if push_vim_paste(state) {
                STOCK_REF.store(luaL_ref(state, REGISTRY), Ordering::Relaxed);
            }
            lua_settop(state, top);
        }
    }

    pub(super) unsafe fn is_stock() -> bool {
        unsafe {
            let state = crate::lua::converter::executor::retired::global_lstate;
            if state.is_null() {
                // LuaJIT has not booted yet, so `vim.paste` cannot have been overridden.
                return true;
            }
            let reference = STOCK_REF.load(Ordering::Relaxed);
            if reference < 0 {
                return false;
            }
            let top = lua_gettop(state);
            let stock = push_vim_paste(state) && {
                lua_rawgeti(state, REGISTRY, reference);
                lua_rawequal(state, -1, -2) != 0
            };
            lua_settop(state, top);
            stock
        }
    }
}

/// Records the stock `vim.paste` once the main Lua state has loaded `vim._core.editor`.
///
/// # Safety
/// `state` is the initialized main Lua state.
pub(crate) unsafe fn remember_stock_lua_paste(state: *mut crate::lua::converter::State) {
    #[cfg(feature = "steel")]
    unsafe {
        stock::remember(state)
    };
    #[cfg(not(feature = "steel"))]
    let _ = state;
}

/// Whether `nvim_paste` should run the native handler instead of Lua `vim.paste`.
pub(super) fn use_native() -> bool {
    #[cfg(feature = "steel")]
    {
        // SAFETY: `nvim_paste` runs on the main thread, which owns the Lua state.
        crate::runtime::steel_loader::is_steel_startup_mode() && unsafe { stock::is_stock() }
    }
    #[cfg(not(feature = "steel"))]
    false
}

fn session() -> *mut PasteSession {
    &raw mut SESSION
}

fn literal(s: &'static CStr) -> String {
    String {
        data: s.as_ptr().cast_mut().cast(),
        size: s.count_bytes(),
    }
}

unsafe fn bytes<'a>(s: String) -> &'a [u8] {
    if s.data.is_null() || s.size == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(s.data, s.size) }
    }
}

unsafe fn arena_string(arena: *mut Arena, b: &[u8]) -> Object {
    let s = String {
        data: b.as_ptr().cast_mut(),
        size: b.len(),
    };
    Object {
        kind: KIND_STRING,
        data: ApiData {
            string: unsafe { helpers::arena_string(&helpers::reovim_api_helpers_host, arena, s) },
        },
    }
}

fn array(items: &mut [Object]) -> Array {
    Array {
        size: items.len(),
        capacity: items.len(),
        items: items.as_mut_ptr(),
    }
}

unsafe fn failed(err: *mut Error) -> bool {
    unsafe { (*err).kind != NO_ERROR }
}

unsafe fn command(cmd: &'static CStr, err: *mut Error) -> bool {
    unsafe {
        nvim_command(literal(cmd), err);
        !failed(err)
    }
}

unsafe fn call(
    name: &'static CStr,
    args: &mut [Object],
    arena: *mut Arena,
    err: *mut Error,
) -> Option<Object> {
    unsafe {
        let out = nvim_call_function(literal(name), array(args), arena, err);
        (!failed(err)).then_some(out)
    }
}

unsafe fn getpos(mark: &'static CStr, arena: *mut Arena, err: *mut Error) -> Option<Object> {
    unsafe {
        let mut args = [Object {
            kind: KIND_STRING,
            data: ApiData {
                string: literal(mark),
            },
        }];
        call(c"getpos", &mut args, arena, err)
    }
}

unsafe fn setpos(mark: &'static CStr, pos: Object, arena: *mut Arena, err: *mut Error) -> bool {
    unsafe {
        let mut args = [
            Object {
                kind: KIND_STRING,
                data: ApiData {
                    string: literal(mark),
                },
            },
            pos,
        ];
        call(c"setpos", &mut args, arena, err).is_some()
    }
}

unsafe fn position(o: Object) -> [i64; 4] {
    let mut out = [0; 4];
    unsafe {
        if o.kind == KIND_ARRAY {
            let a = o.data.array;
            for (i, slot) in out.iter_mut().enumerate().take(a.size) {
                let item = *a.items.add(i);
                if item.kind == KIND_INTEGER {
                    *slot = item.data.integer;
                }
            }
        }
    }
    out
}

unsafe fn put(
    lines: Array,
    kind: &'static CStr,
    after: bool,
    follow: bool,
    arena: *mut Arena,
    err: *mut Error,
) -> bool {
    unsafe {
        nvim_put(lines, literal(kind), after, follow, arena, err);
        !failed(err)
    }
}

unsafe fn current_mode(arena: *mut Arena) -> &'static [u8] {
    unsafe {
        let d = nvim_get_mode(arena);
        for i in 0..d.size {
            let pair = *d.items.add(i);
            if bytes(pair.key) == b"mode" && pair.value.kind == KIND_STRING {
                return bytes(pair.value.data.string);
            }
        }
        &[]
    }
}

/// `lines[1]` with every control character prefixed by CTRL-V, as `gsub('(%c)', '\022%1')`.
fn escape_controls(line: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(line.len());
    for &b in line {
        if b < 0x20 || b == 0x7f {
            out.push(0x16);
        }
        out.push(b);
    }
    out
}

/// Replace mode: splice the pasted lines over the text after the cursor, as upstream does.
fn replace_lines(lines: &[&[u8]], bufline: &[u8], col: usize) -> Vec<Vec<u8>> {
    let nchars: usize = lines.iter().map(|l| l.len()).sum();
    let mut out: Vec<Vec<u8>> = lines.iter().map(|l| l.to_vec()).collect();
    let head = &bufline[..col.min(bufline.len())];
    out[0].splice(0..0, head.iter().copied());
    let tail_start = col.saturating_add(nchars).min(bufline.len());
    let last = out.len() - 1;
    out[last].extend_from_slice(&bufline[tail_start..]);
    out
}

unsafe fn replace_mode(lines: &[&[u8]], arena: *mut Arena, err: *mut Error) -> bool {
    unsafe {
        let cursor = entry_nvim_win_get_cursor(0, arena, err);
        if failed(err) || cursor.size < 2 {
            return false;
        }
        let row = (*cursor.items).data.integer;
        let col = (*cursor.items.add(1)).data.integer.max(0) as usize;
        let current = entry_nvim_buf_get_lines(
            LUA_INTERNAL_CALL,
            0,
            row - 1,
            row,
            true,
            arena,
            ptr::null_mut(),
            err,
        );
        if failed(err) || current.size == 0 {
            return false;
        }
        let bufline = bytes((*current.items).data.string);
        let spliced = replace_lines(lines, bufline, col);
        let mut items: Vec<Object> = spliced.iter().map(|l| arena_string(arena, l)).collect();
        entry_nvim_buf_set_lines(
            LUA_INTERNAL_CALL,
            0,
            row - 1,
            row,
            false,
            array(&mut items),
            arena,
            err,
        );
        !failed(err)
    }
}

unsafe fn visual_mode(mode: &[u8], lines: Array, arena: *mut Arena, err: *mut Error) -> bool {
    unsafe {
        if !command(c"exe \"silent normal! \\<Del>\"", err) {
            return false;
        }
        let Some(del_start) = getpos(c"'[", arena, err) else {
            return false;
        };
        let Some(cursor) = getpos(c".", arena, err) else {
            return false;
        };
        let (del_start, cursor) = (position(del_start), position(cursor));
        if matches!(mode.first(), Some(b'V' | b'S')) {
            if cursor[1] < del_start[1] {
                let mut empty = [arena_string(arena, b"")];
                if !put(array(&mut empty), c"l", true, true, arena, err) {
                    return false;
                }
            }
            put(lines, c"c", false, false, arena, err)
        } else {
            put(lines, c"c", cursor[2] < del_start[2], false, arena, err)
        }
    }
}

/// `vim.paste(lines, phase)`; `false` asks the client to cancel the paste.
///
/// # Safety
/// Main thread; `lines` is a string array valid for `arena`, and `err` is a cleared error.
pub(super) unsafe fn native_paste(
    lines: Array,
    phase: i64,
    arena: *mut Arena,
    err: *mut Error,
) -> bool {
    unsafe {
        let s = session();
        let now = crate::runtime_rs::uv::os::now_ms();
        let is_first_chunk = phase < 2;
        let is_last_chunk = phase == -1 || phase == 3;
        if is_first_chunk {
            (*s).tdots = now;
            (*s).tick = 0;
            (*s).got_line1 = false;
            (*s).undo_started = false;
            (*s).trailing_nl = false;
        }
        let mut empty = [arena_string(arena, b"")];
        let lines = if lines.size == 0 {
            array(&mut empty)
        } else {
            lines
        };
        // `string_to_array` leaves an empty line with null data. The Lua path's table round
        // trip turned it into "", and `nvim_put` reads the data as a C string.
        for i in 0..lines.size {
            let item = lines.items.add(i);
            if (*item).data.string.data.is_null() {
                *item = arena_string(arena, b"");
            }
        }
        let text: Vec<&[u8]> = (0..lines.size)
            .map(|i| bytes((*lines.items.add(i)).data.string))
            .collect();
        if text.len() == 1 && text[0].is_empty() && !is_last_chunk {
            return true;
        }
        let cmdtype = call(c"getcmdtype", &mut [], arena, err);
        let Some(cmdtype) = cmdtype else {
            return false;
        };
        if cmdtype.kind == KIND_STRING && cmdtype.data.string.size != 0 {
            if !(*s).got_line1 {
                (*s).got_line1 = text.len() > 1;
                // `nvim_feedkeys` escapes `keys.data` as a C string, so keep a NUL after it.
                let mut line1 = escape_controls(text[0]);
                let size = line1.len();
                line1.push(0);
                let keys = String {
                    data: line1.as_mut_ptr(),
                    size,
                };
                nvim_feedkeys(keys, literal(c"nt"), true);
            }
            return true;
        }
        let mode = current_mode(arena);
        if (*s).undo_started && !command(c"undojoin", err) {
            return false;
        }
        let first = mode.first().copied();
        if first == Some(b'i') || first == Some(b't') || mode.starts_with(b"nt") {
            if !put(lines, c"c", false, true, arena, err) {
                return false;
            }
        } else if phase < 2 && first == Some(b'R') && !mode.starts_with(b"Rv") {
            if !replace_mode(&text, arena, err) {
                return false;
            }
        } else if matches!(first, Some(b'n' | b'v' | b'V' | 0x16 | b's' | b'S' | 0x13)) {
            let ok = if first == Some(b'n') {
                put(lines, c"c", !(*s).trailing_nl, false, arena, err)
            } else {
                visual_mode(mode, lines, arena, err)
            };
            if !ok {
                return false;
            }
            let Some(end) = getpos(c"']", arena, err) else {
                return false;
            };
            if !setpos(c".", end, arena, err) {
                return false;
            }
            (*s).trailing_nl = text.last().is_some_and(|l| l.is_empty());
        } else {
            return false;
        }
        (*s).undo_started = true;
        if !is_last_chunk && now.saturating_sub((*s).tdots) >= 100 {
            let dots = match (*s).tick % 4 {
                0 => c"echo \"\"",
                1 => c"echo \".\"",
                2 => c"echo \"..\"",
                _ => c"echo \"...\"",
            };
            (*s).tdots = now;
            (*s).tick += 1;
            if !command(dots, err) {
                return false;
            }
        }
        match (*s).startpos {
            None => {
                let Some(start) = getpos(c"'[", arena, err) else {
                    return false;
                };
                (*s).startpos = Some(position(start));
            }
            Some(start) => {
                let mut items = start.map(|n| Object {
                    kind: KIND_INTEGER,
                    data: ApiData { integer: n },
                });
                let pos = Object {
                    kind: KIND_ARRAY,
                    data: ApiData {
                        array: array(&mut items),
                    },
                };
                if !setpos(c"'[", pos, arena, err) {
                    return false;
                }
            }
        }
        if is_last_chunk {
            (*s).startpos = None;
            let redraw = if (*s).tick > 1 {
                c"redraw|echo \"\""
            } else {
                c"redraw"
            };
            if !command(redraw, err) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{escape_controls, replace_lines};

    #[test]
    fn escape_controls_prefixes_ctrl_v() {
        assert_eq!(
            escape_controls(b"a\tb\x1bc\x7f"),
            b"a\x16\tb\x16\x1bc\x16\x7f"
        );
        assert_eq!(escape_controls("héllo".as_bytes()), "héllo".as_bytes());
    }

    #[test]
    fn replace_lines_matches_upstream_splice() {
        let out = replace_lines(&[b"XY"], b"abcdef", 2);
        assert_eq!(out, vec![b"abXYef".to_vec()]);
        let out = replace_lines(&[b"X", b"YZ"], b"abcdef", 1);
        assert_eq!(out, vec![b"aX".to_vec(), b"YZef".to_vec()]);
        let out = replace_lines(&[b"XYZW"], b"ab", 1);
        assert_eq!(out, vec![b"aXYZW".to_vec()]);
        let out = replace_lines(&[b"X"], b"ab", 5);
        assert_eq!(out, vec![b"abX".to_vec()]);
    }
}
