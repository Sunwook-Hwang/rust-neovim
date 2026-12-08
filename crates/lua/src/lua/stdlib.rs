//! Lua standard-library string, regular-expression and scoped-value control.
use super::*;
use crate::ffi::luajit::luaL_where;
use crate::value::{Dict, DictItem};
use core::ffi::c_void;
#[path = "stdlib_retired.rs"]
pub(crate) mod retired;
#[repr(C)]
pub struct Match {
    program: *mut c_void,
    starts: [*mut u8; 10],
    ends: [*mut u8; 10],
    column: i32,
    ignore_case: bool,
}
/// `offsetof(buf_T, b_vars)`, `offsetof(win_T, w_vars)`, `offsetof(tabpage_T, tp_vars)`.
const BUFFER_VARS: usize = 11160;
const WINDOW_VARS: usize = 4152;
const TAB_VARS: usize = 216;
/// `offsetof(buf_T, b_ml.ml_mfp)`, `offsetof(buf_T, b_ml.ml_line_count)`.
const BUFFER_FILE: usize = 16;
const BUFFER_LINES: usize = 8;
/// `sizeof(cmdmod)`, `offsetof(cmdmod_T, cmod_flags)`.
const COMMAND_SIZE: usize = 248;
const FLAGS_OFFSET: usize = 0;

#[inline(always)]
fn find_scope() -> unsafe extern "C-unwind" fn(i32, i32, *mut ApiError) -> *mut c_void {
    retired::reovim_api_indirect_reovim_lua_find_scope
}
#[inline(always)]
fn clear_error() -> unsafe extern "C-unwind" fn(*mut ApiError) {
    retired::reovim_api_direct_api_clear_error
}
#[inline(always)]
fn writable()
-> unsafe extern "C-unwind" fn(*mut Dict, ApiString, bool, *mut ApiError) -> *mut DictItem {
    retired::reovim_api_direct_dict_check_writable
}
#[inline(always)]
fn aborting() -> unsafe extern "C-unwind" fn() -> bool {
    retired::aborting
}
#[inline(always)]
fn regcomp() -> unsafe extern "C-unwind" fn(*const u8, *mut ApiError) -> *mut c_void {
    retired::reovim_lua_std_regcomp
}
#[inline(always)]
fn current_buffer() -> *mut *mut c_void {
    retired::curbuf.get().cast()
}
#[inline(always)]
fn command_modifiers() -> *mut c_void {
    retired::cmdmod.get().cast()
}
#[inline(always)]
fn modifier_flags() -> [i32; 11] {
    retired::MODIFIER_FLAGS
}
#[inline(always)]
fn try_enter() -> unsafe extern "C-unwind" fn(*mut c_void) {
    retired::reovim_api_indirect_reovim_std_try_enter
}
#[inline(always)]
fn try_leave() -> unsafe extern "C-unwind" fn(*mut c_void, *mut ApiError) {
    retired::reovim_api_indirect_reovim_std_try_leave
}
#[inline(always)]
fn internal_functions() -> [unsafe extern "C-unwind" fn(*mut State) -> i32; 4] {
    [
        retired::entry_nlua_getvar,
        retired::entry_nlua_setvar,
        retired::nlua_foldupdate,
        retired::nlua_with,
    ]
}
#[inline(always)]
fn public_functions() -> [unsafe extern "C-unwind" fn(*mut State) -> i32; 8] {
    [
        retired::nlua_stricmp,
        retired::entry_nlua_str_utfindex,
        retired::entry_nlua_str_byteindex,
        retired::nlua_str_utf_pos,
        retired::nlua_str_utf_start,
        retired::nlua_str_utf_end,
        retired::entry_nlua_regex,
        retired::nlua_iconv,
    ]
}
#[inline(always)]
fn regex_meta() -> *const c_void {
    (&raw const retired::reovim_lua_stdlib_regex_meta).cast()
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
fn open_lpeg() -> unsafe extern "C-unwind" fn(*mut State) -> i32 {
    reovim_lpeg::open
}
#[inline(always)]
fn diff() -> crate::lua::stack::SafeLuaFn {
    retired::nlua_xdl_diff
}
#[inline(always)]
fn open_bit() -> Option<unsafe extern "C-unwind" fn(*mut State) -> i32> {
    None
}
#[inline(always)]
fn vendor_bit() -> bool {
    false
}
use crate::ffi::luajit::{
    lua_concat, lua_error, lua_getfield, lua_newuserdata, lua_pcall, lua_pushcclosure,
    lua_setfield, luaL_argerror, luaL_checkinteger, luaL_checklstring, luaL_error,
    luaL_newmetatable, luaL_register,
};

macro_rules! stdlib {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
        /// # Safety
        /// Lua state, native layouts, handles and callbacks must remain live.
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret {
            // SAFETY: Caller guarantees Lua state, native layouts, handles and callbacks are live.
            unsafe { $body }
        }
    };
}
fn regex(lua: LuaStack) -> *mut *mut c_void {
    lua.check_udata(1, c"nvim_regex").cast()
}
unsafe fn match_text(state: *mut State, program: *mut *mut c_void, text: *mut u8) -> i32 {
    unsafe {
        let mut result = Match {
            program: *program,
            starts: [ptr::null_mut(); 10],
            ends: [ptr::null_mut(); 10],
            column: 0,
            ignore_case: false,
        };
        let matched =
            crate::regex::entry_vim_regexec((&raw mut result).cast(), text.cast_const(), 0);
        *program = result.program;
        if matched {
            lua_pushinteger(state, result.starts[0].offset_from(text));
            lua_pushinteger(state, result.ends[0].offset_from(text));
            2
        } else {
            0
        }
    }
}
unsafe fn scope(state: *mut State) -> *mut Dict {
    unsafe {
        let key = luaL_checklstring(state, 1, ptr::null_mut());
        let handle = luaL_checkinteger(state, 2) as i32;
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let kind = if *key != 0 && *key.add(1) == 0 {
            *key
        } else {
            0
        };
        let dict = match kind {
            b'g' => crate::value::expression::evaluator::vars::get_globvar_dict(),
            b'v' => crate::value::expression::evaluator::vars::retired::entry_get_vimvar_dict(),
            b'b' | b'w' | b't' => {
                let index = match kind {
                    b'b' => 0,
                    b'w' => 1,
                    _ => 2,
                };
                let object = (find_scope())(index, handle, &mut error);
                if object.is_null() {
                    ptr::null_mut()
                } else {
                    let offset = match index {
                        0 => BUFFER_VARS,
                        1 => WINDOW_VARS,
                        _ => TAB_VARS,
                    };
                    *object.byte_add(offset).cast::<*mut Dict>()
                }
            }
            _ => {
                luaL_error(state, c"invalid scope".as_ptr().cast());
                return ptr::null_mut();
            }
        };
        if error.kind != super::ERROR_NONE {
            retired::entry_nlua_push_errstr(
                state,
                c"scoped variable: %s".as_ptr().cast(),
                error.message,
            );
            (clear_error())(&mut error);
            lua_error(state);
            return ptr::null_mut();
        }
        dict
    }
}
/// Pure Safe Rust UTF-32 / UTF-16 index counter up to byte offset `limit` in `text`.
/// Decodes against the full `text` slice (NOT `&text[..limit]`) so a `limit` falling
/// mid-character on a multi-byte UTF-8 sequence decodes the complete character instead of
/// truncating it, matching Neovim's `utf_ptr2len_len` / `utflen` semantics.
pub(super) fn utflen_prefix_slice(text: &[u8], limit: usize) -> (usize, usize) {
    let limit = limit.min(text.len());
    let mut i = 0usize;
    let mut count = 0usize;
    let mut extra = 0usize;
    while i < limit {
        if text[i] < 128 {
            i += 1;
            count += 1;
        } else {
            let (n, code) = crate::utf8::decode_bounded_slice(&text[i..]).unwrap_or_else(|| {
                (
                    crate::utf8::byte_length_slice(&text[i..]),
                    i32::from(text[i]),
                )
            });
            i += n;
            count += 1;
            extra += usize::from(code > 0xffff);
        }
    }
    (count, count + extra)
}

pub(super) fn utfindex_safe(lua: LuaStack) -> i32 {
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
    let (points, units) = utflen_prefix_slice(text, index);
    lua.push_integer(points as isize);
    lua.push_integer(units as isize);
    2
}

stdlib!(reovim_lua_std_utfindex,(state:*mut State)->i32,{
    utfindex_safe(LuaStack::from_raw(state))
});

pub(super) fn utfpos_safe(lua: LuaStack) -> i32 {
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

stdlib!(reovim_lua_std_utfpos,(state:*mut State)->i32,{
    utfpos_safe(LuaStack::from_raw(state))
});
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
stdlib!(reovim_lua_std_utfstart,(state:*mut State)->i32,{
    utf_bounds_safe(LuaStack::from_raw(state), false)
});
stdlib!(reovim_lua_std_utfend,(state:*mut State)->i32,{
    utf_bounds_safe(LuaStack::from_raw(state), true)
});
pub(super) fn byteindex_safe(lua: LuaStack) -> i32 {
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

stdlib!(reovim_lua_std_byteindex,(state:*mut State)->i32,{
    byteindex_safe(LuaStack::from_raw(state))
});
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

stdlib!(reovim_lua_std_stricmp,(state:*mut State)->i32,{
    let (mut left_len, mut right_len) = (0, 0);
    let mut left = luaL_checklstring(state, 1, &mut left_len);
    let mut right = luaL_checklstring(state, 2, &mut right_len);
    let result = loop {
        let nul_left = core::slice::from_raw_parts(left, left_len)
            .iter()
            .position(|&b| b == 0);
        let nul_right = core::slice::from_raw_parts(right, right_len)
            .iter()
            .position(|&b| b == 0);
        // Must use locale-dependent libc strcasecmp (Neovim STRICMP), not ASCII-only folding.
        let compared = crate::ffi::libc_ext::strcasecmp(left, right);
        if compared != 0 {
            break compared.signum();
        }
        match stricmp_nul_step(nul_left, nul_right) {
            StricmpNulStep::Done(res) => break res,
            StricmpNulStep::Advance {
                left_skip,
                right_skip,
            } => {
                left_len -= left_skip;
                right_len -= right_skip;
                left = left.add(left_skip);
                right = right.add(right_skip);
            }
        }
    };
    LuaStack::from_raw(state).pop(2);
    lua_pushnumber(state, f64::from(result));
    1
});
stdlib!(reovim_lua_std_regex_check,(state:*mut State)->*mut *mut c_void,{
    regex(LuaStack::from_raw(state))
});
stdlib!(reovim_lua_std_regex_match,(state:*mut State,program:*mut *mut c_void,text:*mut u8)->i32,{
    match_text(state, program, text)
});
stdlib!(reovim_lua_std_regex_str,(state:*mut State)->i32,{
    let program = regex(LuaStack::from_raw(state));
    let text = luaL_checklstring(state, 2, ptr::null_mut());
    let result = match_text(state, program, text.cast_mut());
    if (*program).is_null() {
        return luaL_error(state, c"regex: internal error".as_ptr().cast());
    }
    result
});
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

stdlib!(reovim_lua_std_regex_line,(state:*mut State)->i32,{
    let program = regex(LuaStack::from_raw(state));
    let argc = lua_gettop(state);
    if argc < 3 {
        return luaL_error(state, c"not enough args".as_ptr().cast());
    }
    let handle = luaL_checkinteger(state, 2) as i32;
    let row = luaL_checkinteger(state, 3) as i32;
    let start = if argc >= 4 {
        luaL_checkinteger(state, 4) as i32
    } else {
        0
    };
    let end = if argc >= 5 {
        let end = luaL_checkinteger(state, 5) as i32;
        if end < 0 {
            return luaL_error(state, c"invalid end".as_ptr().cast());
        }
        Some(end)
    } else {
        None
    };
    let buffer = if handle == 0 {
        *current_buffer()
    } else {
        retired::pmap_get_int(retired::buffer_handles.get().cast(), handle)
    };
    if buffer.is_null() || (*buffer.byte_add(BUFFER_FILE).cast::<*mut c_void>()).is_null() {
        return luaL_error(state, c"invalid buffer".as_ptr().cast());
    }
    if row >= *buffer.byte_add(BUFFER_LINES).cast::<i32>() {
        return luaL_error(state, c"invalid row".as_ptr().cast());
    }
    let line = crate::storage::memline::native::ml_get_buf(buffer, row.wrapping_add(1));
    let len = crate::storage::memline::native::ml_get_buf_len(buffer, row.wrapping_add(1));
    let range = match validate_regex_line_range(len, start, end) {
        Ok(range) => range,
        Err(RegexLineRangeError::InvalidStart) => {
            return luaL_error(state, c"invalid start".as_ptr().cast());
        }
        Err(RegexLineRangeError::InvalidEnd) => {
            return luaL_error(state, c"invalid end".as_ptr().cast());
        }
    };
    let mut saved = 0;
    if let Some(end_idx) = range.end {
        saved = *line.add(end_idx);
        *line.add(end_idx) = 0;
    }
    let result = match_text(state, program, line.add(range.start));
    if let Some(end_idx) = range.end {
        *line.add(end_idx) = saved;
    }
    if (*program).is_null() {
        return luaL_error(state, c"regex: internal error".as_ptr().cast());
    }
    result
});
stdlib!(reovim_lua_std_regex_gc,(state:*mut State)->i32,{
    let program = regex(LuaStack::from_raw(state));
    crate::regex::entry_vim_regfree((*program).cast());
    0
});
stdlib!(reovim_lua_std_regex_tostring,(state:*mut State)->i32,{
    lua_pushstring(state, c"<regex>".as_ptr().cast());
    1
});
stdlib!(reovim_lua_std_regex,(state:*mut State)->i32,{
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let text = luaL_checklstring(state, 1, ptr::null_mut());
    let program = (regcomp())(text, &mut error);
    if error.kind != super::ERROR_NONE {
        retired::entry_nlua_push_errstr(
            state,
            c"couldn't parse regex: %s".as_ptr().cast(),
            error.message,
        );
        (clear_error())(&mut error);
        return lua_error(state);
    }
    if program.is_null() {
        retired::entry_nlua_push_errstr(
            state,
            c"couldn't parse regex".as_ptr().cast(),
            ptr::null::<u8>(),
        );
        return lua_error(state);
    }
    let storage = lua_newuserdata(state, core::mem::size_of::<*mut c_void>()).cast::<*mut c_void>();
    *storage = program;
    lua_getfield(state, -10000, c"nvim_regex".as_ptr().cast());
    lua_setmetatable(state, -2);
    1
});
stdlib!(reovim_lua_std_scope,(state:*mut State)->*mut Dict,{
    scope(state)
});
stdlib!(reovim_lua_std_getvar,(state:*mut State)->i32,{
    let dict = scope(state);
    let mut len = 0;
    let name = luaL_checklstring(state, 3, &mut len);
    let mut item = value::reovim_tv_dict_find(dict, name, len as isize);
    if item.is_null() && dict == crate::value::expression::evaluator::vars::get_globvar_dict() {
        if !crate::runtime::retired::c_script_autoload(name, len, false) || (aborting())() {
            return 0;
        }
        item = value::reovim_tv_dict_find(dict, name, len as isize);
    }
    if item.is_null() {
        return 0;
    }
    encode::reovim_lua_push_value(state, ptr::addr_of_mut!((*item).value), 0);
    1
});
stdlib!(reovim_lua_std_setvar,(state:*mut State)->i32,{
    let dict = scope(state);
    let mut len = 0;
    let key = luaL_checklstring(state, 3, &mut len);
    let del = lua_gettop(state) < 4 || lua_type(state, 4) == NIL;
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut item = (writable())(
        dict,
        ApiString {
            data: key.cast_mut(),
            size: len,
        },
        del,
        &mut error,
    );
    if error.kind != super::ERROR_NONE {
        retired::entry_nlua_push_errstr(state, c"%s".as_ptr().cast(), error.message);
        (clear_error())(&mut error);
        lua_error(state);
        return 0;
    }
    let head = ptr::addr_of_mut!((*dict).watchers);
    let watched = (*head).next != head;
    if del {
        if item.is_null() {
            return 0;
        }
        if watched {
            value::expression::reovim_tv_dict_watcher_notify(
                dict,
                key,
                ptr::null_mut(),
                ptr::addr_of_mut!((*item).value),
            );
        }
        value::reovim_tv_dict_item_remove(dict, item);
    } else {
        let mut input = Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        };
        lua_pushvalue(state, 4);
        if !reovim_lua_pop_value(state, &mut input) {
            return luaL_error(state, c"Couldn't convert lua value".as_ptr().cast());
        }
        let mut old = Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        };
        if item.is_null() {
            item = value::reovim_tv_dict_item_alloc_len(key, len);
            value::reovim_tv_dict_add(dict, item);
        } else {
            let mut type_error = false;
            if dict
                == crate::value::expression::evaluator::vars::retired::entry_get_vimvar_dict()
                && !crate::value::expression::evaluator::vars::retired::entry_before_set_vvar(
                    key,
                    item,
                    &mut input,
                    true,
                    watched,
                    &mut type_error,
                )
            {
                crate::value::typval_retired::entry_tv_clear(&mut input);
                if type_error {
                    return luaL_error(
                        state,
                        c"Setting v:%s to value with wrong type".as_ptr().cast(),
                        key,
                    );
                }
                return 0;
            }
            if watched {
                value::reovim_tv_copy(ptr::addr_of!((*item).value), &mut old);
            }
            crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).value));
        }
        value::reovim_tv_copy(&input, ptr::addr_of_mut!((*item).value));
        if watched {
            value::expression::reovim_tv_dict_watcher_notify(
                dict,
                key,
                &mut input,
                &mut old,
            );
            crate::value::typval_retired::entry_tv_clear(&mut old);
        }
        crate::value::typval_retired::entry_tv_clear(&mut input);
    }
    0
});
stdlib!(reovim_lua_std_fold,(state:*mut State)->i32,{
    let handle = luaL_checkinteger(state, 1) as i32;
    let window = retired::pmap_get_int(retired::window_handles.get().cast(), handle);
    if window.is_null() {
        return luaL_error(state, c"invalid window".as_ptr().cast());
    }
    let top = (luaL_checkinteger(state, 2) as i32).wrapping_add(1);
    if top < 1 {
        return luaL_error(state, c"invalid top".as_ptr().cast());
    }
    let bottom = luaL_checkinteger(state, 3) as i32;
    if top > bottom {
        return luaL_error(state, c"invalid bot".as_ptr().cast());
    }
    crate::fold::retired::entry_foldUpdate(window, top, bottom);
    0
});

#[repr(C, align(16))]
struct ScopeStorage([core::mem::MaybeUninit<u8>; 512]);
#[repr(C, align(16))]
struct WindowStorage([core::mem::MaybeUninit<u8>; 4608]);
stdlib!(reovim_lua_std_with,(state:*mut State)->i32,{
    let mut flags = 0;
    let mut buffer = ptr::null_mut();
    let mut window = ptr::null_mut();
    let mut log_level = -1;
    if lua_type(state, 1) != TABLE {
        return luaL_argerror(state, 1, c"table expected".as_ptr().cast());
    }
    lua_pushnil(state);
    while lua_next(state, 1) != 0 {
        if lua_type(state, -2) == STRING {
            let key = lua_tolstring(state, -2, ptr::null_mut());
            let enabled = lua_toboolean(state, -1) != 0;
            let bytes = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
            match bytes {
                b"buf" => {
                    buffer = retired::pmap_get_int(
                        retired::buffer_handles.get().cast(),
                        luaL_checkinteger(state, -1) as i32,
                    )
                }
                b"win" => {
                    window = retired::pmap_get_int(
                        retired::window_handles.get().cast(),
                        luaL_checkinteger(state, -1) as i32,
                    )
                }
                b"log_level" => log_level = luaL_checkinteger(state, -1) as i32,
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
        LuaStack::from_raw(state).pop(1);
    }
    if flags & modifier_flags()[2] != 0 {
        flags |= modifier_flags()[1];
    }
    let saved_log = reovim_base::editor_globals::g_min_log_level();
    if log_level >= 0 {
        reovim_base::editor_globals::set_g_min_log_level(log_level);
    }
    let mut saved = ScopeStorage([core::mem::MaybeUninit::uninit(); 512]);
    ptr::copy_nonoverlapping(
        command_modifiers().cast::<u8>(),
        saved.0.as_mut_ptr().cast(),
        COMMAND_SIZE,
    );
    ptr::write_bytes(command_modifiers().cast::<u8>(), 0, COMMAND_SIZE);
    *command_modifiers().byte_add(FLAGS_OFFSET).cast::<i32>() = flags;
    crate::command::ex_docmd_retired::apply_cmdmod(command_modifiers().cast());
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut tried = ScopeStorage([core::mem::MaybeUninit::uninit(); 512]);
    (try_enter())(tried.0.as_mut_ptr().cast());
    let mut context = WindowStorage([core::mem::MaybeUninit::uninit(); 4608]);
    let mut status = 0;
    let mut results = 0;
    let ready = if !window.is_null() {
        let tab = crate::value::window::reovim_win_find_tabpage(window);
        crate::value::window::eval_retired::win_execute_before(
            context.0.as_mut_ptr().cast(),
            window,
            tab,
        )
    } else {
        if !buffer.is_null() {
            crate::autocmd::context::aucmd_prepbuf(context.0.as_mut_ptr().cast(), buffer);
        }
        true
    };
    if ready {
        let top = lua_gettop(state);
        lua_pushvalue(state, 2);
        status = lua_pcall(state, 0, -1, 0);
        results = lua_gettop(state) - top;
        if !window.is_null() {
            crate::value::window::eval_retired::win_execute_after(context.0.as_mut_ptr().cast());
        } else if !buffer.is_null() {
            crate::autocmd::context::aucmd_restbuf(context.0.as_mut_ptr().cast());
        }
    }
    (try_leave())(tried.0.as_mut_ptr().cast(), &mut error);
    crate::command::ex_docmd_retired::undo_cmdmod(command_modifiers().cast());
    ptr::copy_nonoverlapping(
        saved.0.as_ptr().cast::<u8>(),
        command_modifiers().cast(),
        COMMAND_SIZE,
    );
    if log_level >= 0 {
        reovim_base::editor_globals::set_g_min_log_level(saved_log);
    }
    if status != 0 {
        return lua_error(state);
    }
    if error.kind != super::ERROR_NONE {
        retired::entry_nlua_push_errstr(state, c"%s".as_ptr().cast(), error.message);
        (clear_error())(&mut error);
        return lua_error(state);
    }
    results
});
unsafe fn register(
    state: *mut State,
    name: *const u8,
    function: unsafe extern "C-unwind" fn(*mut State) -> i32,
) {
    unsafe {
        lua_pushcclosure(state, function, 0);
        lua_setfield(state, -2, name);
    }
}
stdlib!(reovim_lua_std_add_internal,(state:*mut State)->(),{
    let names = [c"_getvar", c"_setvar", c"_foldupdate", c"_with_c"];
    for (index, name) in names.into_iter().enumerate() {
        register(state, name.as_ptr().cast(), internal_functions()[index]);
    }
});
stdlib!(reovim_lua_std_add_stdlib,(state:*mut State,is_thread:bool)->(),{
    if !is_thread {
        let names = [
            c"stricmp",
            c"_str_utfindex",
            c"_str_byteindex",
            c"str_utf_pos",
            c"str_utf_start",
            c"str_utf_end",
            c"regex",
        ];
        for (index, name) in names.into_iter().enumerate() {
            register(state, name.as_ptr().cast(), public_functions()[index]);
        }
        luaL_newmetatable(state, c"nvim_regex".as_ptr().cast());
        luaL_register(state, ptr::null(), regex_meta());
        lua_pushvalue(state, -1);
        lua_setfield(state, -2, c"__index".as_ptr().cast());
        let lua = LuaStack::from_raw(state);
        lua.pop(1);
        (open_spell())(lua);
        lua_setfield(state, -2, c"spell".as_ptr().cast());
        register(state, c"iconv".as_ptr().cast(), public_functions()[7]);
        (open_base64())(lua);
        lua_setfield(state, -2, c"base64".as_ptr().cast());
        reovim_lua_std_add_internal(state);
    }
    (open_mpack())(LuaStack::from_raw(state));
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"mpack".as_ptr().cast());
    lua_getfield(state, -10002, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_pushvalue(state, -3);
    lua_setfield(state, -2, c"mpack".as_ptr().cast());
    LuaStack::from_raw(state).pop(3);
    (open_lpeg())(state);
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"lpeg".as_ptr().cast());
    lua_getfield(state, -10002, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_pushvalue(state, -3);
    lua_setfield(state, -2, c"lpeg".as_ptr().cast());
    let lua_top = LuaStack::from_raw(state);
    lua_top.pop(3);
    lua_top.push_cclosure(diff(), 0);
    lua_top.set_field(-2, c"diff");
    super::json::lua_cjson_new_safe(LuaStack::from_raw(state));
    lua_setfield(state, -2, c"json".as_ptr().cast());
    if vendor_bit() {
        let top = lua_gettop(state);
        (open_bit().unwrap_unchecked())(state);
        lua_settop(state, top);
    }
});
crate::foundations::layout!(
    reovim_lua_stdlib_layout,
    Match {
        program,
        starts,
        ends,
        column,
        ignore_case
    }
);
stdlib!(reovim_lua_std_iconv,(state:*mut State)->i32,{
    if lua_gettop(state) < 3 {
        return luaL_error(state, c"Expected at least 3 arguments".as_ptr().cast());
    }
    for index in 1..=3 {
        if lua_type(state, index) != STRING {
            return luaL_argerror(state, index, c"expected string".as_ptr().cast());
        }
    }
    let mut length = 0;
    let text = lua_tolstring(state, 1, &mut length);
    let from = crate::value::mbyte::reovim_enc_canonize(
        crate::text_unicode::reovim_text_encoding_skip(
            lua_tolstring(state, 2, ptr::null_mut()).cast_mut(),
        ),
    );
    let to = crate::value::mbyte::reovim_enc_canonize(
        crate::text_unicode::reovim_text_encoding_skip(
            lua_tolstring(state, 3, ptr::null_mut()).cast_mut(),
        ),
    );
    let mut conversion = core::mem::MaybeUninit::<crate::value::mbyte::Conversion>::uninit();
    *conversion.as_mut_ptr().cast::<i32>() = 0;
    crate::value::mbyte::reovim_convert_setup_ext(conversion.as_mut_ptr(), from, false, to, false);
    let output = crate::value::mbyte::reovim_string_convert_ext(
        conversion.as_ptr(),
        text.cast_mut(),
        &mut length,
        ptr::null_mut(),
    );
    crate::value::mbyte::reovim_convert_setup_ext(
        conversion.as_mut_ptr(),
        ptr::null_mut(),
        true,
        ptr::null_mut(),
        true,
    );
    reovim_base::allocation::ops::free(from.cast());
    reovim_base::allocation::ops::free(to.cast());
    if output.is_null() {
        lua_pushnil(state);
    } else {
        lua_pushlstring(state, output, length);
        reovim_base::allocation::ops::free(output.cast());
    }
    1
});

stdlib!(reovim_lua_std_push_error_va,(state:*mut State,format:*const u8,args:*mut c_void)->(),{
    luaL_where(state, 1);
    retired::lua_pushvfstring(state, format, args.cast::<retired::VaList<'_>>().read());
    lua_concat(state, 2);
});

#[cfg(test)]
mod stdlib_safe_tests {
    use super::{
        RegexLineRange, RegexLineRangeError, StricmpNulStep, stricmp_nul_step, utf_cp_bounds_slice,
        utflen_prefix_slice, validate_regex_line_range,
    };

    #[test]
    fn utflen_prefix_slice_handles_midchar_multibyte_and_embedded_nul() {
        let emoji = "🚀a".as_bytes();
        assert_eq!(utflen_prefix_slice(emoji, 0), (0, 0));
        assert_eq!(utflen_prefix_slice(emoji, 1), (1, 2));
        assert_eq!(utflen_prefix_slice(emoji, 2), (1, 2));
        assert_eq!(utflen_prefix_slice(emoji, 3), (1, 2));
        assert_eq!(utflen_prefix_slice(emoji, 4), (1, 2));
        assert_eq!(utflen_prefix_slice(emoji, 5), (2, 3));

        let hangul = "한a".as_bytes();
        assert_eq!(utflen_prefix_slice(hangul, 1), (1, 1));
        assert_eq!(utflen_prefix_slice(hangul, 2), (1, 1));
        assert_eq!(utflen_prefix_slice(hangul, 3), (1, 1));
        assert_eq!(utflen_prefix_slice(hangul, 4), (2, 2));

        let nul_emoji = b"a\0\xF0\x9F\x9A\x80b";
        assert_eq!(utflen_prefix_slice(nul_emoji, 3), (3, 4));
        assert_eq!(utflen_prefix_slice(nul_emoji, 6), (3, 4));
        assert_eq!(utflen_prefix_slice(nul_emoji, 7), (4, 5));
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
