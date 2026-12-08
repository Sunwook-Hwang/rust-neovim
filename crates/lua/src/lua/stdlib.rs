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
fn internal_functions() -> [(
    &'static core::ffi::CStr,
    unsafe extern "C-unwind" fn(*mut State) -> i32,
); 4] {
    [
        (c"_getvar", retired::entry_nlua_getvar),
        (c"_setvar", retired::entry_nlua_setvar),
        (c"_foldupdate", retired::nlua_foldupdate),
        (c"_with_c", retired::nlua_with),
    ]
}
#[inline(always)]
fn raw_public_functions() -> [(
    &'static core::ffi::CStr,
    unsafe extern "C-unwind" fn(*mut State) -> i32,
); 3] {
    [
        (c"stricmp", retired::nlua_stricmp),
        (c"regex", retired::entry_nlua_regex),
        (c"iconv", retired::nlua_iconv),
    ]
}
#[inline(always)]
fn safe_public_functions() -> [(&'static core::ffi::CStr, crate::lua::stack::SafeLuaFn); 5] {
    [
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
use crate::ffi::luajit::lua_concat;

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
unsafe fn match_text(lua: LuaStack, program: *mut *mut c_void, text: *mut u8) -> i32 {
    // SAFETY: `program` points to a live `nvim_regex` userdata slot and `text` is a NUL-terminated string.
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
            lua.push_integer(result.starts[0].offset_from(text));
            lua.push_integer(result.ends[0].offset_from(text));
            2
        } else {
            0
        }
    }
}
unsafe fn scope(lua: LuaStack) -> *mut Dict {
    let key = lua.check_lstring(1);
    let handle = lua.check_integer(2) as i32;
    let kind = if key.len() == 1 { key[0] } else { 0 };
    // SAFETY: Main-thread editor global/buffer/window/tabpage variable dictionaries are live.
    unsafe {
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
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
            _ => lua.raise_error("invalid scope"),
        };
        if error.kind != super::ERROR_NONE {
            retired::entry_nlua_push_errstr(
                lua.as_ptr(),
                c"scoped variable: %s".as_ptr().cast(),
                error.message,
            );
            (clear_error())(&mut error);
            lua.rethrow_error();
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

#[unsafe(export_name = "nlua_str_utfindex")]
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
    let (points, units) = utflen_prefix_slice(text, index);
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
#[unsafe(export_name = "nlua_str_byteindex")]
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

stdlib!(reovim_lua_std_stricmp,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let left_slice = lua.check_lstring(1);
    let right_slice = lua.check_lstring(2);
    let (mut left, mut left_len) = (left_slice.as_ptr(), left_slice.len());
    let (mut right, mut right_len) = (right_slice.as_ptr(), right_slice.len());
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
    lua.pop(2);
    lua.push_number(f64::from(result));
    1
});
stdlib!(reovim_lua_std_regex_str,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let program = regex(lua);
    let text = lua.check_lstring(2).as_ptr();
    let result = match_text(lua, program, text.cast_mut());
    if (*program).is_null() {
        lua.raise_error("regex: internal error");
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
    let lua = LuaStack::from_raw(state);
    let program = regex(lua);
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
    let buffer = if handle == 0 {
        *current_buffer()
    } else {
        retired::pmap_get_int(retired::buffer_handles.get().cast(), handle)
    };
    if buffer.is_null() || (*buffer.byte_add(BUFFER_FILE).cast::<*mut c_void>()).is_null() {
        lua.raise_error("invalid buffer");
    }
    if row >= *buffer.byte_add(BUFFER_LINES).cast::<i32>() {
        lua.raise_error("invalid row");
    }
    let line = crate::storage::memline::native::ml_get_buf(buffer, row.wrapping_add(1));
    let len = crate::storage::memline::native::ml_get_buf_len(buffer, row.wrapping_add(1));
    let range = match validate_regex_line_range(len, start, end) {
        Ok(range) => range,
        Err(RegexLineRangeError::InvalidStart) => lua.raise_error("invalid start"),
        Err(RegexLineRangeError::InvalidEnd) => lua.raise_error("invalid end"),
    };
    let mut saved = 0;
    if let Some(end_idx) = range.end {
        saved = *line.add(end_idx);
        *line.add(end_idx) = 0;
    }
    let result = match_text(lua, program, line.add(range.start));
    if let Some(end_idx) = range.end {
        *line.add(end_idx) = saved;
    }
    if (*program).is_null() {
        lua.raise_error("regex: internal error");
    }
    result
});
stdlib!(reovim_lua_std_regex_gc,(state:*mut State)->i32,{
    let program = regex(LuaStack::from_raw(state));
    crate::regex::entry_vim_regfree((*program).cast());
    0
});
pub(crate) extern "C-unwind" fn reovim_lua_std_regex_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<regex>");
    1
}
stdlib!(reovim_lua_std_regex,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let text = lua.check_lstring(1).as_ptr();
    let program = (regcomp())(text, &mut error);
    if error.kind != super::ERROR_NONE {
        retired::entry_nlua_push_errstr(
            state,
            c"couldn't parse regex: %s".as_ptr().cast(),
            error.message,
        );
        (clear_error())(&mut error);
        lua.rethrow_error();
    }
    if program.is_null() {
        retired::entry_nlua_push_errstr(
            state,
            c"couldn't parse regex".as_ptr().cast(),
            ptr::null::<u8>(),
        );
        lua.rethrow_error();
    }
    lua.push_copy_userdata(program);
    lua.get_field(-10000, c"nvim_regex");
    lua.set_metatable(-2);
    1
});
stdlib!(reovim_lua_std_getvar,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let dict = scope(lua);
    let name_slice = lua.check_lstring(3);
    let (name, len) = (name_slice.as_ptr(), name_slice.len());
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
    encode::push_value(lua, ptr::addr_of_mut!((*item).value), 0);
    1
});
stdlib!(reovim_lua_std_setvar,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let dict = scope(lua);
    let key_slice = lua.check_lstring(3);
    let (key, len) = (key_slice.as_ptr(), key_slice.len());
    let del = lua.get_top() < 4 || lua.type_at(4) == NIL;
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
        lua.rethrow_error();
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
        lua.push_value(4);
        if !reovim_lua_pop_value(state, &mut input) {
            lua.raise_error("Couldn't convert lua value");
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
                    let key_name = String::from_utf8_lossy(key_slice);
                    lua.raise_error(&format!("Setting v:{key_name} to value with wrong type"));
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
    let lua = LuaStack::from_raw(state);
    let handle = lua.check_integer(1) as i32;
    let window = retired::pmap_get_int(retired::window_handles.get().cast(), handle);
    if window.is_null() {
        lua.raise_error("invalid window");
    }
    let top = (lua.check_integer(2) as i32).wrapping_add(1);
    if top < 1 {
        lua.raise_error("invalid top");
    }
    let bottom = lua.check_integer(3) as i32;
    if top > bottom {
        lua.raise_error("invalid bot");
    }
    crate::fold::retired::entry_foldUpdate(window, top, bottom);
    0
});

#[repr(C, align(16))]
struct ScopeStorage([core::mem::MaybeUninit<u8>; 512]);
#[repr(C, align(16))]
struct WindowStorage([core::mem::MaybeUninit<u8>; 4608]);
stdlib!(reovim_lua_std_with,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let mut flags = 0;
    let mut buffer = ptr::null_mut();
    let mut window = ptr::null_mut();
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
                    buffer = retired::pmap_get_int(
                        retired::buffer_handles.get().cast(),
                        lua.check_integer(-1) as i32,
                    )
                }
                b"win" => {
                    window = retired::pmap_get_int(
                        retired::window_handles.get().cast(),
                        lua.check_integer(-1) as i32,
                    )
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
        let top = lua.get_top();
        lua.push_value(2);
        status = lua.pcall(0, -1, 0);
        results = lua.get_top() - top;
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
        lua.rethrow_error();
    }
    if error.kind != super::ERROR_NONE {
        retired::entry_nlua_push_errstr(state, c"%s".as_ptr().cast(), error.message);
        (clear_error())(&mut error);
        lua.rethrow_error();
    }
    results
});
fn add_internal_stack(lua: LuaStack) {
    for (name, func) in internal_functions() {
        lua.register_raw_fn(-2, name, func);
    }
}
stdlib!(reovim_lua_std_add_stdlib,(state:*mut State,is_thread:bool)->(),{
    let lua = LuaStack::from_raw(state);
    if !is_thread {
        for (name, func) in raw_public_functions() {
            lua.register_raw_fn(-2, name, func);
        }
        for (name, func) in safe_public_functions() {
            lua.push_cclosure(func, 0);
            lua.set_field(-2, name);
        }
        lua.new_metatable(c"nvim_regex");
        lua.register_raw_fn(-2, c"__gc", retired::regex_gc);
        lua.push_cclosure(reovim_lua_std_regex_tostring, 0);
        lua.set_field(-2, c"__tostring");
        lua.register_raw_fn(-2, c"match_str", retired::regex_match_str);
        lua.register_raw_fn(-2, c"match_line", retired::regex_match_line);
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
    (open_lpeg())(state);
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
    if vendor_bit() {
        let top = lua.get_top();
        (open_bit().unwrap_unchecked())(state);
        lua.set_top(top);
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
    let lua = LuaStack::from_raw(state);
    if lua.get_top() < 3 {
        lua.raise_error("Expected at least 3 arguments");
    }
    for index in 1..=3 {
        if lua.type_at(index) != STRING {
            lua.arg_error(index, c"expected string");
        }
    }
    let text_slice = lua.bytes_at(1);
    let mut length = text_slice.len();
    let text = text_slice.as_ptr();
    let from = crate::value::mbyte::reovim_enc_canonize(
        crate::text_unicode::reovim_text_encoding_skip(lua.bytes_at(2).as_ptr().cast_mut()),
    );
    let to = crate::value::mbyte::reovim_enc_canonize(
        crate::text_unicode::reovim_text_encoding_skip(lua.bytes_at(3).as_ptr().cast_mut()),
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
        lua.push_nil();
    } else {
        lua.push_bytes(core::slice::from_raw_parts(output, length));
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
