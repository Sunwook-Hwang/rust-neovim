//! Lua standard-library string, regular-expression and scoped-value control.
use super::*;
use crate::regex::{Match, Program};
use crate::script::api_own::OwnedError;
use crate::value::TypedPayload;
use crate::value::expression::evaluator::vars;
use crate::value::owned::OwnedDict;
use reovim_base::{conversion::Conversion, encoding};
#[path = "stdlib_retired.rs"]
pub(crate) mod retired;

#[inline(always)]
fn aborting() -> bool {
    retired::aborting()
}
#[inline(always)]
fn modifier_flags() -> [i32; 11] {
    retired::MODIFIER_FLAGS
}
#[inline(always)]
fn internal_functions() -> [(&'static core::ffi::CStr, crate::lua::stack::SafeLuaFn); 4] {
    crate::lua::stack::entries![
        (c"_getvar", retired::entry_nlua_getvar),
        (c"_setvar", retired::entry_nlua_setvar),
        (c"_foldupdate", retired::nlua_foldupdate),
        (c"_with_c", retired::nlua_with),
    ]
}
#[inline(always)]
fn public_functions() -> [(&'static core::ffi::CStr, crate::lua::stack::SafeLuaFn); 8] {
    crate::lua::stack::entries![
        (c"stricmp", retired::nlua_stricmp),
        (c"regex", retired::entry_nlua_regex),
        (c"iconv", retired::nlua_iconv),
        (c"_str_utfindex", reovim_lua_std_utfindex),
        (c"_str_byteindex", reovim_lua_std_byteindex),
        (c"str_utf_pos", reovim_lua_std_utfpos),
        (c"str_utf_start", reovim_lua_std_utfstart),
        (c"str_utf_end", reovim_lua_std_utfend),
    ]
}
#[inline(always)]
fn open_spell() -> crate::lua::stack::SafeLuaFn {
    retired::luaopen_spell
}
#[inline(always)]
fn open_base64() -> crate::lua::stack::SafeLuaFn {
    retired::luaopen_base64
}
#[inline(always)]
fn open_mpack() -> crate::lua::stack::SafeLuaFn {
    retired::luaopen_mpack
}
#[inline(always)]
fn diff() -> crate::lua::stack::SafeLuaFn {
    retired::nlua_xdl_diff
}

fn match_text(lua: LuaStack, program: &mut Option<Program>, text: &core::ffi::CStr) -> i32 {
    let mut matched = Match::new(None, false);
    let found = matched.is_match_with(program, text);
    let Some((start, end)) = matched.range(0).filter(|_| found) else {
        return 0;
    };
    lua.push_integer(start as isize);
    lua.push_integer(end as isize);
    2
}
/// Pushes the position of the caller, `prefix` and `text` as one string (`nlua_push_errstr`).
/// A missing text reads "(null)", as in a Lua format.
fn push_errstr(lua: LuaStack, prefix: &[u8], text: Option<&core::ffi::CStr>) {
    lua.push_where(1);
    lua.push_bytes(prefix);
    lua.push_bytes(text.unwrap_or(c"(null)").to_bytes());
    lua.concat(3);
}
fn scope(lua: LuaStack) -> Option<OwnedDict> {
    let key = lua.check_cstr(1).to_bytes();
    let handle = lua.check_integer(2) as i32;
    let kind = if key.len() == 1 { key[0] } else { 0 };
    let mut error = OwnedError::default();
    let Some(dict) = crate::api::incoming::lua_scope_dict(kind, handle, error.slot()) else {
        drop(error);
        lua.raise_error("invalid scope");
    };
    if error.has_error() {
        push_errstr(lua, b"scoped variable: ", error.message());
        drop(error);
        drop(dict);
        lua.rethrow_error();
        unreachable!();
    }
    dict
}
pub(crate) extern "C-unwind" fn reovim_lua_std_utfindex(lua: LuaStack) -> i32 {
    let text = lua.check_lstring(1);
    let len = text.len();
    let index = if lua.type_at(2) <= 0 {
        len
    } else {
        let idx = lua.check_integer(2);
        if idx < 0 || idx > len as isize {
            lua.push_nil();
            lua.push_nil();
            return 2;
        }
        idx as usize
    };
    let (points, units) = crate::text_unicode::utflen_prefix(text, index);
    lua.push_integer(points as isize);
    lua.push_integer(units as isize);
    2
}

pub(crate) extern "C-unwind" fn reovim_lua_std_utfpos(lua: LuaStack) -> i32 {
    let text = lua.check_lstring(1);
    let len = text.len();
    lua.create_table(0, 0);
    let (mut index, mut position) = (0usize, 1i32);
    while index < len && text[index] != 0 {
        let size = crate::utf8::byte_length_slice(&text[index..]);
        lua.push_integer(index as isize + 1);
        lua.raw_seti(-2, position);
        position += 1;
        index += size;
    }
    1
}
/// Pure Safe Rust UTF-8 codepoint boundary offsets `(begin_off, end_off)` for `bytes[offset]`,
/// matching `reovim_text_cp_bounds` semantics (invalid/ASCII byte -> `(0, 1)`).
pub(super) fn utf_cp_bounds_slice(bytes: &[u8], offset: usize) -> (i8, i8) {
    let invalid = (0i8, 1i8);
    if bytes[offset] < 128 {
        return invalid;
    }
    let size = bytes.len() - offset;
    let max_back = offset.min(5);
    let mut back = 0usize;
    while bytes[offset - back] & 0xc0 == 0x80 {
        if back == max_back {
            return invalid;
        }
        back += 1;
    }
    let end = crate::utf8::lead_length(bytes[offset - back]) as isize - back as isize;
    if end <= 0 || end > size as isize {
        return invalid;
    }
    if bytes[offset + 1..offset + end as usize]
        .iter()
        .any(|&b| b & 0xc0 != 0x80)
    {
        return invalid;
    }
    (back as i8, end as i8)
}

fn utf_bounds_safe(lua: LuaStack, end: bool) -> i32 {
    let text = lua.check_lstring(1);
    let offset = lua.check_integer(2);
    if offset <= 0 || offset > text.len() as isize {
        lua.raise_error("index out of range");
    }
    let (begin_off, end_off) = utf_cp_bounds_slice(text, (offset - 1) as usize);
    lua.push_integer(if end {
        isize::from(end_off) - 1
    } else {
        -isize::from(begin_off)
    });
    1
}
pub(crate) extern "C-unwind" fn reovim_lua_std_utfstart(lua: LuaStack) -> i32 {
    utf_bounds_safe(lua, false)
}
pub(crate) extern "C-unwind" fn reovim_lua_std_utfend(lua: LuaStack) -> i32 {
    utf_bounds_safe(lua, true)
}
pub(crate) extern "C-unwind" fn reovim_lua_std_byteindex(lua: LuaStack) -> i32 {
    let text = lua.check_lstring(1);
    let index = lua.check_integer(2);
    if index < 0 {
        lua.push_nil();
        return 1;
    }
    let utf16 = lua.get_top() >= 3 && lua.to_bool(3);
    match crate::text_unicode::utf_index_slice(text, index as usize, utf16) {
        None => lua.push_nil(),
        Some(byte_idx) => lua.push_integer(byte_idx as isize),
    }
    1
}
/// Step outcome after `strcasecmp` returns 0 on the current NUL-terminated segment of `vim.stricmp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StricmpNulStep {
    Done(i32),
    Advance { left_skip: usize, right_skip: usize },
}

/// Pure Safe Rust embedded-NUL tiebreak/advance logic for `vim.stricmp`.
pub fn stricmp_nul_step(nul_left: Option<usize>, nul_right: Option<usize>) -> StricmpNulStep {
    match (nul_left, nul_right) {
        (Some(a), Some(b)) => StricmpNulStep::Advance {
            left_skip: a + 1,
            right_skip: b + 1,
        },
        (Some(_), None) => StricmpNulStep::Done(1),
        (None, Some(_)) => StricmpNulStep::Done(-1),
        (None, None) => StricmpNulStep::Done(0),
    }
}

pub(crate) extern "C-unwind" fn reovim_lua_std_stricmp(lua: LuaStack) -> i32 {
    let left_slice = lua.check_lstring(1);
    let right_slice = lua.check_lstring(2);
    let (mut left_off, mut right_off) = (0usize, 0usize);
    let result = loop {
        let left_rem = &left_slice[left_off..];
        let right_rem = &right_slice[right_off..];
        let nul_left = left_rem.iter().position(|&b| b == 0);
        let nul_right = right_rem.iter().position(|&b| b == 0);
        // Must use locale-dependent libc tolower (Neovim STRICMP), not ASCII-only folding.
        let left_seg = nul_left.map_or(left_rem, |i| &left_rem[..i]);
        let right_seg = nul_right.map_or(right_rem, |i| &right_rem[..i]);
        let compared = reovim_base::text::case_compare::strcasecmp_bytes(left_seg, right_seg);
        if compared != 0 {
            break compared.signum();
        }
        match stricmp_nul_step(nul_left, nul_right) {
            StricmpNulStep::Done(res) => break res,
            StricmpNulStep::Advance {
                left_skip,
                right_skip,
            } => {
                left_off += left_skip;
                right_off += right_skip;
            }
        }
    };
    lua.pop(2);
    lua.push_number(f64::from(result));
    1
}
pub(crate) extern "C-unwind" fn reovim_lua_std_regex_str(lua: LuaStack) -> i32 {
    lua.check_udata(1, c"nvim_regex");
    let text = lua.check_cstr(2);
    let outcome = lua.with_boxed_mut::<Option<Program>, _>(1, c"nvim_regex", |program| {
        let result = match_text(lua, program, text);
        (result, program.is_some())
    });
    match outcome {
        Some((result, true)) => result,
        _ => lua.raise_error("regex: internal error"),
    }
}
/// Validated byte range `[start, end)` for `regex:match_line(buf, row, start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegexLineRange {
    pub start: usize,
    pub end: Option<usize>,
}

/// Range validation error for `regex:match_line`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexLineRangeError {
    InvalidStart,
    InvalidEnd,
}

/// Pure Safe Rust validator for `regex:match_line` `[start, end)` byte bounds.
pub fn validate_regex_line_range(
    len: i32,
    start: i32,
    end: Option<i32>,
) -> Result<RegexLineRange, RegexLineRangeError> {
    if start < 0 || start > len {
        return Err(RegexLineRangeError::InvalidStart);
    }
    let validated_end = match end {
        Some(e) => {
            if e < 0 || e > len || e < start {
                return Err(RegexLineRangeError::InvalidEnd);
            }
            Some(e as usize)
        }
        None => None,
    };
    Ok(RegexLineRange {
        start: start as usize,
        end: validated_end,
    })
}

pub(crate) extern "C-unwind" fn reovim_lua_std_regex_line(lua: LuaStack) -> i32 {
    lua.check_udata(1, c"nvim_regex");
    let argc = lua.get_top();
    if argc < 3 {
        lua.raise_error("not enough args");
    }
    let handle = lua.check_integer(2) as i32;
    let row = lua.check_integer(3) as i32;
    let start = if argc >= 4 {
        lua.check_integer(4) as i32
    } else {
        0
    };
    let end = if argc >= 5 {
        let end = lua.check_integer(5) as i32;
        if end < 0 {
            lua.raise_error("invalid end");
        }
        Some(end)
    } else {
        None
    };
    let live_buf = if handle == 0 {
        crate::value::window::host::curbuf_live()
    } else {
        reovim_base::buffer_store::by_handle(handle).map(|buf| buf.as_live())
    };
    let Some(live_buf) = live_buf else {
        lua.raise_error("invalid buffer");
    };
    if !live_buf.is_loaded() {
        lua.raise_error("invalid buffer");
    }
    if row >= live_buf.line_count() {
        lua.raise_error("invalid row");
    }
    // A position can be behind the text, in what `++bad=drop` left: it reads up to the next NUL.
    let matched = crate::storage::memline::with_stored_line_cstr(
        live_buf,
        row.wrapping_add(1),
        |raw_with_nul| {
            let raw_len = raw_with_nul.len() - 1;
            let range = validate_regex_line_range(raw_len as i32, start, end)?;
            let owned;
            let text = match range.end {
                Some(e) if e < raw_len => {
                    let slice = crate::storage::memline::line_text(&raw_with_nul[range.start..e]);
                    let mut buf = Vec::with_capacity(slice.len() + 1);
                    buf.extend_from_slice(slice);
                    buf.push(0);
                    owned = buf;
                    core::ffi::CStr::from_bytes_until_nul(&owned).unwrap_or(c"")
                }
                _ => core::ffi::CStr::from_bytes_until_nul(&raw_with_nul[range.start..])
                    .unwrap_or(c""),
            };
            Ok(
                lua.with_boxed_mut::<Option<Program>, _>(1, c"nvim_regex", |program| {
                    let mut m = Match::new(None, false);
                    let found = m.is_match_with(program, text);
                    (m.range(0).filter(|_| found), program.is_some())
                }),
            )
        },
    );
    match matched {
        Ok(Some((Some((s, e)), true))) => {
            lua.push_integer(s as isize);
            lua.push_integer(e as isize);
            2
        }
        Ok(Some((None, true))) => 0,
        Ok(_) => lua.raise_error("regex: internal error"),
        Err(RegexLineRangeError::InvalidStart) => lua.raise_error("invalid start"),
        Err(RegexLineRangeError::InvalidEnd) => lua.raise_error("invalid end"),
    }
}
pub(crate) extern "C-unwind" fn reovim_lua_std_regex_gc(lua: LuaStack) -> i32 {
    drop(lua.take_boxed::<Option<Program>>(1, c"nvim_regex"));
    0
}
pub(crate) extern "C-unwind" fn reovim_lua_std_regex_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<regex>");
    1
}
pub(crate) extern "C-unwind" fn reovim_lua_std_regex(lua: LuaStack) -> i32 {
    let mut error = OwnedError::default();
    let text = lua.check_cstr(1);
    let program = retired::reovim_lua_std_regcomp(text, error.slot());
    if error.has_error() {
        push_errstr(lua, b"couldn't parse regex: ", error.message());
        drop(error);
        drop(program);
        return lua.rethrow_error();
    }
    drop(error);
    if program.is_none() {
        push_errstr(lua, b"couldn't parse regex", Some(c""));
        return lua.rethrow_error();
    }
    lua.push_boxed(program, c"nvim_regex");
    1
}
pub(crate) extern "C-unwind" fn reovim_lua_std_getvar(lua: LuaStack) -> i32 {
    let dict = scope(lua);
    let name = value::name_found_by(lua.check_lstring(3));
    let find = || dict.as_deref().and_then(|dict| dict.find_value(name));
    let mut found = find();
    if found.is_none()
        && dict
            .as_deref()
            .is_some_and(|d| ptr::eq(d, vars::get_globvar_dict()))
    {
        if !crate::runtime::retired::c_script_autoload(name, false) || aborting() {
            return 0;
        }
        found = find();
    }
    let Some(value) = found else {
        return 0;
    };
    encode::push_value(lua, value, 0);
    1
}
pub(crate) extern "C-unwind" fn reovim_lua_std_setvar(lua: LuaStack) -> i32 {
    let mut dict = scope(lua);
    let key_slice = lua.check_lstring(3);
    let key_cstr = lua.check_cstr(3);
    let del = lua.get_top() < 4 || lua.type_at(4) == NIL;
    let mut error = OwnedError::default();
    let item_exists =
        retired::dict_check_writable(dict.as_deref_mut(), key_slice, del, error.slot()).is_some();
    if error.has_error() {
        push_errstr(lua, b"", error.message());
        drop(error);
        drop(dict);
        return lua.rethrow_error();
    }
    drop(error);
    let key_slice = value::name_found_by(key_slice);
    let Some(dict_ref) = dict.as_deref_mut() else {
        return 0;
    };
    let watched = dict_ref.is_watched();
    if del {
        if !item_exists {
            return 0;
        }
        if watched {
            let mut old = Value::new(TypedPayload::Unknown);
            if let Some(item) = dict_ref.find_item_mut(key_slice) {
                item.value.clone_into(&mut old);
            }
            value::expression::tell_watchers(dict_ref, key_cstr, None, Some(&old));
            old.clear();
        }
        if let Some(mut gone) = dict_ref.remove(key_slice) {
            gone.clear();
        }
    } else {
        let mut input = Value::new(TypedPayload::Unknown);
        lua.push_value(4);
        if !reovim_lua_pop_value(lua, &mut input) {
            input.clear();
            drop(dict);
            lua.raise_error("Couldn't convert lua value");
        }
        let mut old = Value::new(TypedPayload::Unknown);
        let is_vim_dict = ptr::eq(dict_ref, vars::reovim_vars_get_vim_dict());
        if !item_exists {
            // A name with a NUL is added as what stands before that, which can be taken: E685 was given.
            let name = value::dict_item::item_name(key_slice);
            if let Ok(item) = dict_ref.add_item(name, Value::unknown(), 0) {
                input.clone_into(&mut item.value);
            }
        } else if let Some(item) = dict_ref.find_item_mut(key_slice) {
            if watched {
                item.value.clone_into(&mut old);
            }
            let mut assigned_special = false;
            if is_vim_dict {
                match vars::store_vim_variable(item, key_slice, &mut input, true) {
                    vars::VimStore::Assignable => {}
                    outcome => {
                        assigned_special = true;
                        input.clear();
                        if outcome == vars::VimStore::WrongType {
                            old.clear();
                            let msg =
                                [b"Setting v:", key_slice, b" to value with wrong type"].concat();
                            drop(dict);
                            lua.raise_error(msg);
                        }
                    }
                }
            }
            if assigned_special {
                if watched {
                    let mut current = Value::new(TypedPayload::Unknown);
                    if let Some(item) = dict_ref.find_item_mut(key_slice) {
                        item.value.clone_into(&mut current);
                    }
                    value::expression::tell_watchers(
                        dict_ref,
                        key_cstr,
                        Some(&current),
                        Some(&old),
                    );
                    current.clear();
                    old.clear();
                }
                return 0;
            }
            item.value.clear();
            input.clone_into(&mut item.value);
        }
        if watched {
            value::expression::tell_watchers(dict_ref, key_cstr, Some(&input), Some(&old));
            old.clear();
        }
        input.clear();
    }
    drop(dict);
    0
}
pub(crate) extern "C-unwind" fn reovim_lua_std_fold(lua: LuaStack) -> i32 {
    let handle = lua.check_integer(1) as i32;
    let Some(window) = reovim_base::window_store::by_handle(handle) else {
        lua.raise_error("invalid window");
    };
    let top = (lua.check_integer(2) as i32).wrapping_add(1);
    if top < 1 {
        lua.raise_error("invalid top");
    }
    let bottom = lua.check_integer(3) as i32;
    if top > bottom {
        lua.raise_error("invalid bot");
    }
    crate::fold::retired::entry_foldUpdate(window.as_ptr(), top, bottom);
    0
}

pub(crate) extern "C-unwind" fn reovim_lua_std_with(lua: LuaStack) -> i32 {
    let mut flags = 0;
    let mut buffer = None;
    let mut window = None;
    let mut log_level = -1;
    if lua.type_at(1) != TABLE {
        lua.arg_error(1, c"table expected");
    }
    lua.push_nil();
    while lua.next(1) {
        if lua.type_at(-2) == STRING {
            let bytes = lua.bytes_at(-2);
            let enabled = lua.to_bool(-1);
            match bytes {
                b"buf" => {
                    buffer = reovim_base::buffer_store::by_handle(lua.check_integer(-1) as i32);
                }
                b"win" => {
                    window = reovim_base::window_store::by_handle(lua.check_integer(-1) as i32);
                }
                b"log_level" => log_level = lua.check_integer(-1) as i32,
                _ => {
                    if enabled {
                        let names: [&[u8]; 11] = [
                            b"sandbox",
                            b"silent",
                            b"emsg_silent",
                            b"unsilent",
                            b"noautocmd",
                            b"hide",
                            b"keepalt",
                            b"keepmarks",
                            b"keepjumps",
                            b"lockmarks",
                            b"keeppatterns",
                        ];
                        for (index, name) in names.into_iter().enumerate() {
                            if bytes == name {
                                flags |= modifier_flags()[index];
                            }
                        }
                    }
                }
            }
        }
        lua.pop(1);
    }
    if flags & modifier_flags()[2] != 0 {
        flags |= modifier_flags()[1];
    }
    let saved_log = reovim_base::editor_globals::g_min_log_level();
    if log_level >= 0 {
        reovim_base::editor_globals::set_g_min_log_level(log_level);
    }
    let mut error = OwnedError::default();
    let (status, results) = crate::command::dispatch::with_modifiers(flags, || {
        crate::api::helpers::with_errors_caught(error.slot(), || {
            let mut context = crate::value::abi_types::AutoCommandSave::default();
            let live_buffer = buffer.map(reovim_base::typed_refs::BufferRef::as_live);
            let mut status = 0;
            let mut results = 0;
            let mut window_context = crate::value::window::ExecuteContext::default();
            let live_window = window.map(reovim_base::typed_refs::WindowRef::as_live);
            let ready = if let Some(window) = live_window {
                let tab = crate::value::window::win_find_tabpage(window.raw());
                crate::value::window::win_execute_before(&mut window_context, window, tab)
            } else {
                if let Some(buffer) = live_buffer {
                    crate::autocmd::context::aucmd_prepbuf(&mut context, buffer);
                }
                true
            };
            if ready {
                let top = lua.get_top();
                lua.push_value(2);
                status = lua.pcall(0, -1, 0);
                results = lua.get_top() - top;
                if live_window.is_some() {
                    crate::value::window::win_execute_after(&mut window_context);
                } else if live_buffer.is_some() {
                    crate::autocmd::context::aucmd_restbuf(&mut context);
                }
            }
            (status, results)
        })
    });
    if log_level >= 0 {
        reovim_base::editor_globals::set_g_min_log_level(saved_log);
    }
    if status != 0 {
        drop(error);
        return lua.rethrow_error();
    }
    if error.has_error() {
        push_errstr(lua, b"", error.message());
        drop(error);
        return lua.rethrow_error();
    }
    results
}
fn add_internal_stack(lua: LuaStack) {
    for (name, func) in internal_functions() {
        lua.push_cclosure(func, 0);
        lua.set_field(-2, name);
    }
}
/// Adds the functions of the editor to `vim`, the table at the top.
pub(super) fn add_stdlib(lua: LuaStack, is_thread: bool) {
    if !is_thread {
        for (name, func) in public_functions() {
            lua.push_cclosure(func, 0);
            lua.set_field(-2, name);
        }
        lua.new_metatable(c"nvim_regex");
        lua.push_cclosure(retired::regex_gc, 0);
        lua.set_field(-2, c"__gc");
        lua.push_cclosure(reovim_lua_std_regex_tostring, 0);
        lua.set_field(-2, c"__tostring");
        lua.push_cclosure(crate::lua::stack::entry!(retired::regex_match_str), 0);
        lua.set_field(-2, c"match_str");
        lua.push_cclosure(crate::lua::stack::entry!(retired::regex_match_line), 0);
        lua.set_field(-2, c"match_line");
        lua.push_value(-1);
        lua.set_field(-2, c"__index");
        lua.pop(1);
        (open_spell())(lua);
        lua.set_field(-2, c"spell");
        (open_base64())(lua);
        lua.set_field(-2, c"base64");
        add_internal_stack(lua);
    }
    (open_mpack())(lua);
    lua.push_value(-1);
    lua.set_field(-3, c"mpack");
    lua.get_field(-10002, c"package");
    lua.get_field(-1, c"loaded");
    lua.push_value(-3);
    lua.set_field(-2, c"mpack");
    lua.pop(3);
    crate::lua::lpeg_match::open(lua);
    lua.push_value(-1);
    lua.set_field(-3, c"lpeg");
    lua.get_field(-10002, c"package");
    lua.get_field(-1, c"loaded");
    lua.push_value(-3);
    lua.set_field(-2, c"lpeg");
    lua.pop(3);
    lua.push_cclosure(diff(), 0);
    lua.set_field(-2, c"diff");
    super::json::lua_cjson_new_safe(lua);
    lua.set_field(-2, c"json");
}
pub(crate) extern "C-unwind" fn reovim_lua_std_iconv(lua: LuaStack) -> i32 {
    if lua.get_top() < 3 {
        lua.raise_error("Expected at least 3 arguments");
    }
    for index in 1..=3 {
        if lua.type_at(index) != STRING {
            lua.arg_error(index, c"expected string");
        }
    }
    let name = |index| encoding::canonize(encoding::without_kind(lua.bytes_at(index)));
    let conversion = Conversion::of_bytes(&name(2), &name(3)).unwrap_or_default();
    match conversion.convert(lua.bytes_at(1)) {
        Some(converted) => lua.push_bytes(&converted),
        None => lua.push_nil(),
    }
    1
}

#[cfg(test)]
mod stdlib_safe_tests {
    use super::{
        RegexLineRange, RegexLineRangeError, StricmpNulStep, stricmp_nul_step, utf_cp_bounds_slice,
        validate_regex_line_range,
    };

    #[test]
    fn utflen_prefix_handles_midchar_multibyte_and_embedded_nul() {
        use crate::text_unicode::utflen_prefix;
        let emoji = "🚀a".as_bytes();
        assert_eq!(utflen_prefix(emoji, 0), (0, 0));
        assert_eq!(utflen_prefix(emoji, 1), (1, 2));
        assert_eq!(utflen_prefix(emoji, 2), (1, 2));
        assert_eq!(utflen_prefix(emoji, 3), (1, 2));
        assert_eq!(utflen_prefix(emoji, 4), (1, 2));
        assert_eq!(utflen_prefix(emoji, 5), (2, 3));

        let hangul = "한a".as_bytes();
        assert_eq!(utflen_prefix(hangul, 1), (1, 1));
        assert_eq!(utflen_prefix(hangul, 2), (1, 1));
        assert_eq!(utflen_prefix(hangul, 3), (1, 1));
        assert_eq!(utflen_prefix(hangul, 4), (2, 2));

        let nul_emoji = b"a\0\xF0\x9F\x9A\x80b";
        assert_eq!(utflen_prefix(nul_emoji, 3), (3, 4));
        assert_eq!(utflen_prefix(nul_emoji, 6), (3, 4));
        assert_eq!(utflen_prefix(nul_emoji, 7), (4, 5));
    }

    #[test]
    fn utf_cp_bounds_slice_handles_ascii_multibyte_and_invalid_sequences() {
        assert_eq!(utf_cp_bounds_slice(b"abc", 1), (0, 1));
        // "é" = [0xC3, 0xA9]
        let s = "aé🚀".as_bytes();
        assert_eq!(utf_cp_bounds_slice(s, 0), (0, 1)); // 'a'
        assert_eq!(utf_cp_bounds_slice(s, 1), (0, 2)); // lead of 'é'
        assert_eq!(utf_cp_bounds_slice(s, 2), (1, 1)); // cont of 'é'
        assert_eq!(utf_cp_bounds_slice(s, 3), (0, 4)); // lead of '🚀'
        assert_eq!(utf_cp_bounds_slice(s, 4), (1, 3));
        assert_eq!(utf_cp_bounds_slice(s, 5), (2, 2));
        assert_eq!(utf_cp_bounds_slice(s, 6), (3, 1));
        // Truncated/invalid UTF-8 falls back to (0, 1)
        assert_eq!(utf_cp_bounds_slice(&[0xC3], 0), (0, 1));
        assert_eq!(utf_cp_bounds_slice(&[0x80, 0x80], 0), (0, 1));
    }

    #[test]
    fn stricmp_nul_step_and_regex_line_range() {
        assert_eq!(stricmp_nul_step(None, None), StricmpNulStep::Done(0));
        assert_eq!(stricmp_nul_step(Some(1), None), StricmpNulStep::Done(1));
        assert_eq!(stricmp_nul_step(None, Some(1)), StricmpNulStep::Done(-1));
        assert_eq!(
            stricmp_nul_step(Some(2), Some(3)),
            StricmpNulStep::Advance {
                left_skip: 3,
                right_skip: 4,
            }
        );

        assert_eq!(
            validate_regex_line_range(10, 2, Some(8)),
            Ok(RegexLineRange {
                start: 2,
                end: Some(8),
            })
        );
        assert_eq!(
            validate_regex_line_range(10, 0, None),
            Ok(RegexLineRange {
                start: 0,
                end: None,
            })
        );
        assert_eq!(
            validate_regex_line_range(10, -1, None),
            Err(RegexLineRangeError::InvalidStart)
        );
        assert_eq!(
            validate_regex_line_range(10, 5, Some(3)),
            Err(RegexLineRangeError::InvalidEnd)
        );
        assert_eq!(
            validate_regex_line_range(10, 0, Some(11)),
            Err(RegexLineRangeError::InvalidEnd)
        );
    }
}
