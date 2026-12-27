//! Lua standard-library string, regular-expression and scoped-value control.
use super::*;
use crate::regex::{Match, Program};
use crate::value::TypedPayload;
use crate::value::expression::evaluator::vars;
use crate::value::{Dict, DictItem};
use core::ffi::c_void;
#[path = "stdlib_retired.rs"]
pub(crate) mod retired;
/// `sizeof(cmdmod)`, `offsetof(cmdmod_T, cmod_flags)`.
const COMMAND_SIZE: usize = reovim_base::globals_retired::CMDMOD_SIZE;
const FLAGS_OFFSET: usize = 0;

#[inline(always)]
fn clear_error() -> extern "C-unwind" fn(&mut ApiError) {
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
/// The program of a `vim.regex()` object. It is `None` when the object was collected, and when the
/// other engine could not compile its pattern.
fn regex(lua: LuaStack) -> *mut Option<Program> {
    lua.check_udata(1, c"nvim_regex").cast()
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
fn scope(lua: LuaStack) -> *mut Dict {
    let key = lua.check_lstring(1);
    let handle = lua.check_integer(2) as i32;
    let kind = if key.len() == 1 { key[0] } else { 0 };
    // SAFETY: Main-thread editor global/buffer/window/tabpage variable dictionaries are live.
    unsafe {
        let mut error = ApiError {
            kind: super::ERROR_NONE,
            message: ptr::null_mut(),
        };
        let Some(dict) = crate::api::incoming::lua_scope_dict(kind, handle, &mut error) else {
            lua.raise_error("invalid scope")
        };
        if error.kind != super::ERROR_NONE {
            let text =
                (!error.message.is_null()).then(|| core::ffi::CStr::from_ptr(error.message.cast()));
            push_errstr(lua, b"scoped variable: ", text);
            (clear_error())(&mut error);
            lua.rethrow_error();
        }
        dict
    }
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
    let text = core::ffi::CStr::from_ptr(lua.check_lstring(2).as_ptr().cast());
    let result = match_text(lua, &mut *program, text);
    if (*program).is_none() {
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
    let buffer = live_buf.as_ptr();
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
    // A line has no NUL in it, and one stands behind the part that is searched.
    let length = range.end.unwrap_or(len as usize) - range.start;
    let text = core::slice::from_raw_parts(line.add(range.start), length + 1);
    let text = core::ffi::CStr::from_bytes_with_nul_unchecked(text);
    let result = match_text(lua, &mut *program, text);
    if let Some(end_idx) = range.end {
        *line.add(end_idx) = saved;
    }
    if (*program).is_none() {
        lua.raise_error("regex: internal error");
    }
    result
});
stdlib!(reovim_lua_std_regex_gc,(state:*mut State)->i32,{
    let program = regex(LuaStack::from_raw(state));
    *program = None;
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
    let text = core::ffi::CStr::from_ptr(lua.check_lstring(1).as_ptr().cast());
    let program = retired::reovim_lua_std_regcomp(text, &mut error);
    if error.kind != super::ERROR_NONE {
        let text = (!error.message.is_null())
            .then(|| core::ffi::CStr::from_ptr(error.message.cast()));
        push_errstr(lua, b"couldn't parse regex: ", text);
        (clear_error())(&mut error);
        lua.rethrow_error();
    }
    if program.is_none() {
        push_errstr(lua, b"couldn't parse regex", Some(c""));
        lua.rethrow_error();
    }
    // The new object holds no program (null) until this one moves in.
    let slot = lua.push_copy_userdata(0usize).cast::<Option<Program>>();
    slot.write(program);
    lua.get_field(-10000, c"nvim_regex");
    lua.set_metatable(-2);
    1
});
stdlib!(reovim_lua_std_getvar,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
    let dict = scope(lua);
    let name = lua.check_lstring(3);
    let find = || dict.as_ref().and_then(|dict| dict.find_value(name));
    let mut found = find();
    if found.is_none() && dict == crate::value::expression::evaluator::vars::get_globvar_dict() {
        if !crate::runtime::retired::c_script_autoload(name, false) || (aborting())() {
            return 0;
        }
        found = find();
    }
    let Some(value) = found else {
        return 0;
    };
    encode::push_value(lua, value, 0);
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
        let text = (!error.message.is_null())
            .then(|| core::ffi::CStr::from_ptr(error.message.cast()));
        push_errstr(lua, b"", text);
        (clear_error())(&mut error);
        lua.rethrow_error();
    }
    let watched = (*dict).is_watched();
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
        if let Some(mut gone) = (*dict).remove(key_slice) {
            gone.clear();
        }
    } else {
        let mut input = Value::new(TypedPayload::Unknown);
        lua.push_value(4);
        if !reovim_lua_pop_value(lua, &mut input) {
            lua.raise_error("Couldn't convert lua value");
        }
        let mut old = Value::new(TypedPayload::Unknown);
        if item.is_null() {
            let name = value::dict_item::item_name(key_slice);
            let added = (*dict).add_item(name, Value::unknown(), 0);
            item = added.map_or(ptr::null_mut(), ptr::from_mut);
        } else {
            if watched {
                (*item).value.clone_into(&mut old);
            }
            if dict == vars::reovim_vars_get_vim_dict() {
                match vars::store_vim_variable(&mut *item, key_slice, &mut input, true) {
                    vars::VimStore::Assignable => {}
                    outcome => {
                        input.clear();
                        if outcome == vars::VimStore::WrongType {
                            old.clear();
                            lua.raise_error(
                                [b"Setting v:", key_slice, b" to value with wrong type"].concat(),
                            );
                        }
                        if watched {
                            value::expression::reovim_tv_dict_watcher_notify(
                                dict,
                                key,
                                ptr::addr_of_mut!((*item).value),
                                &mut old,
                            );
                            old.clear();
                        }
                        return 0;
                    }
                }
            }
            (*item).value.clear();
        }
        // A name with a NUL is added as what stands before that, which can be taken: E685 was given.
        if !item.is_null() {
            input.clone_into(&mut (*item).value);
        }
        if watched {
            value::expression::reovim_tv_dict_watcher_notify(
                dict,
                key,
                &mut input,
                &mut old,
            );
            old.clear();
        }
        input.clear();
    }
    0
});
stdlib!(reovim_lua_std_fold,(state:*mut State)->i32,{
    let lua = LuaStack::from_raw(state);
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
});

#[repr(C, align(16))]
struct ScopeStorage([u8; 512]);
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
                    buffer = reovim_base::buffer_store::by_handle(lua.check_integer(-1) as i32)
                        .map_or(ptr::null_mut(), |found| found.as_ptr())
                }
                b"win" => {
                    window = reovim_base::window_store::by_handle(lua.check_integer(-1) as i32)
                        .map_or(ptr::null_mut(), |found| found.as_ptr())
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
    let mut saved = ScopeStorage([0u8; 512]);
    ptr::copy_nonoverlapping(
        command_modifiers().cast::<u8>(),
        saved.0.as_mut_ptr().cast(),
        COMMAND_SIZE,
    );
    ptr::write_bytes(command_modifiers().cast::<u8>(), 0, COMMAND_SIZE);
    *command_modifiers().byte_add(FLAGS_OFFSET).cast::<i32>() = flags;
    crate::command::ex_docmd_retired::apply_cmdmod(&mut *command_modifiers().cast());
    let mut error = ApiError {
        kind: super::ERROR_NONE,
        message: ptr::null_mut(),
    };
    let mut tried = ScopeStorage([0u8; 512]);
    (try_enter())(tried.0.as_mut_ptr().cast());
    let mut context = crate::value::abi_types::AutoCommandSave::default();
    let live_buffer = reovim_base::typed_refs::LiveBuffer::from_raw(buffer);
    let mut status = 0;
    let mut results = 0;
    let mut window_context = crate::value::window::ExecuteContext::default();
    let live_window = reovim_base::typed_refs::LiveWindow::from_raw(window);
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
    (try_leave())(tried.0.as_mut_ptr().cast(), &mut error);
    crate::command::ex_docmd_retired::undo_cmdmod(&mut *command_modifiers().cast());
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
        let text = (!error.message.is_null())
            .then(|| core::ffi::CStr::from_ptr(error.message.cast()));
        push_errstr(lua, b"", text);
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
/// Adds the functions of the editor to `vim`, the table at the top.
pub(super) fn add_stdlib(lua: LuaStack, is_thread: bool) {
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
    // SAFETY: The opener of the C module gets a live state.
    unsafe { (open_lpeg())(lua.as_ptr()) };
    crate::lua::lpeg_match::install(lua);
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
    if let Some(open) = open_bit().filter(|_| vendor_bit()) {
        let top = lua.get_top();
        // SAFETY: The opener of the C module gets a live state.
        unsafe { open(lua.as_ptr()) };
        lua.set_top(top);
    }
}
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
    let mut from = crate::lua::OwnedCAlloc::from_xmalloc(crate::value::mbyte::reovim_enc_canonize(
        crate::text_unicode::reovim_text_encoding_skip(lua.bytes_at(2).as_ptr().cast_mut()),
    ));
    let mut to = crate::lua::OwnedCAlloc::from_xmalloc(crate::value::mbyte::reovim_enc_canonize(
        crate::text_unicode::reovim_text_encoding_skip(lua.bytes_at(3).as_ptr().cast_mut()),
    ));
    let mut conversion = core::mem::MaybeUninit::<crate::value::mbyte::Conversion>::uninit();
    *conversion.as_mut_ptr().cast::<i32>() = 0;
    crate::value::mbyte::reovim_convert_setup_ext(
        conversion.as_mut_ptr(),
        from.as_mut_ptr(),
        false,
        to.as_mut_ptr(),
        false,
    );
    let output = crate::lua::OwnedCAlloc::from_xmalloc(
        crate::value::mbyte::reovim_string_convert_ext(
            conversion.as_ptr(),
            text.cast_mut(),
            &mut length,
            ptr::null_mut(),
        ),
    );
    crate::value::mbyte::reovim_convert_setup_ext(
        conversion.as_mut_ptr(),
        ptr::null_mut(),
        true,
        ptr::null_mut(),
        true,
    );
    drop(from);
    drop(to);
    if output.is_null() {
        lua.push_nil();
    } else {
        lua.push_bytes(core::slice::from_raw_parts(output.as_ptr(), length));
    }
    1
});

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
