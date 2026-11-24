//! Lua standard-library string, regular-expression and scoped-value control.
use super::*;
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

#[repr(transparent)]
pub struct StdlibHost(pub(super) u8);
impl StdlibHost {
    #[inline(always)]
    pub(crate) fn window_owner(&self) -> *const crate::value::window::WindowHost {
        &raw const retired::reovim_window_host
    }
    #[inline(always)]
    pub(crate) fn converter(&self) -> *const ConverterHost {
        &raw const super::converter_retired::reovim_lua_converter_host
    }
    #[inline(always)]
    pub(crate) fn expression(&self) -> *const crate::value::expression::ExpressionHost {
        &raw const retired::reovim_expression_host
    }
    #[inline(always)]
    pub(crate) fn global_dict(&self) -> unsafe extern "C-unwind" fn() -> *mut Dict {
        retired::get_globvar_dict
    }
    #[inline(always)]
    pub(crate) fn vim_dict(&self) -> unsafe extern "C-unwind" fn() -> *mut Dict {
        retired::get_vimvar_dict
    }
    #[inline(always)]
    pub(crate) fn find_scope(
        &self,
    ) -> unsafe extern "C-unwind" fn(i32, i32, *mut ApiError) -> *mut c_void {
        retired::reovim_api_indirect_reovim_lua_find_scope
    }
    #[inline(always)]
    pub(crate) fn push_error(
        &self,
    ) -> unsafe extern "C-unwind" fn(*mut State, *const u8, *const u8) {
        retired::reovim_lua_std_push_error
    }
    #[inline(always)]
    pub(crate) fn clear_error(&self) -> unsafe extern "C-unwind" fn(*mut ApiError) {
        retired::reovim_api_direct_api_clear_error
    }
    #[inline(always)]
    pub(crate) fn writable(
        &self,
    ) -> unsafe extern "C-unwind" fn(*mut Dict, ApiString, bool, *mut ApiError) -> *mut DictItem
    {
        retired::reovim_api_direct_dict_check_writable
    }
    #[inline(always)]
    pub(crate) fn before_vvar(
        &self,
    ) -> unsafe extern "C-unwind" fn(
        *const u8,
        *mut DictItem,
        *mut Value,
        bool,
        bool,
        *mut bool,
    ) -> bool {
        retired::before_set_vvar
    }
    #[inline(always)]
    pub(crate) fn autoload(&self) -> unsafe extern "C-unwind" fn(*const u8, usize, bool) -> bool {
        retired::script_autoload
    }
    #[inline(always)]
    pub(crate) fn aborting(&self) -> unsafe extern "C-unwind" fn() -> bool {
        retired::aborting
    }
    #[inline(always)]
    pub(crate) fn string_compare(
        &self,
    ) -> unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 {
        retired::strcasecmp
    }
    #[inline(always)]
    pub(crate) fn regexec(&self) -> unsafe extern "C-unwind" fn(*mut Match, *mut u8, i32) -> bool {
        retired::vim_regexec
    }
    #[inline(always)]
    pub(crate) fn regfree(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        retired::vim_regfree
    }
    #[inline(always)]
    pub(crate) fn regcomp(
        &self,
    ) -> unsafe extern "C-unwind" fn(*const u8, *mut ApiError) -> *mut c_void {
        retired::reovim_lua_std_regcomp
    }
    #[inline(always)]
    pub(crate) fn buffer(&self) -> unsafe extern "C-unwind" fn(i32) -> *mut c_void {
        retired::reovim_lua_std_buffer
    }
    #[inline(always)]
    pub(crate) fn current_buffer(&self) -> *mut *mut c_void {
        &raw mut retired::curbuf
    }
    #[inline(always)]
    pub(crate) fn line(&self) -> unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8 {
        retired::ml_get_buf
    }
    #[inline(always)]
    pub(crate) fn line_length(&self) -> unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 {
        retired::ml_get_buf_len
    }
    #[inline(always)]
    pub(crate) fn window(&self) -> unsafe extern "C-unwind" fn(i32) -> *mut c_void {
        retired::reovim_lua_std_window
    }
    #[inline(always)]
    pub(crate) fn fold(&self) -> unsafe extern "C-unwind" fn(*mut c_void, i32, i32) {
        retired::foldUpdate
    }
    #[inline(always)]
    pub(crate) fn mbyte(&self) -> *const crate::value::mbyte::MbyteHost {
        &raw const retired::reovim_mbyte_host
    }
    #[inline(always)]
    pub(crate) fn command_modifiers(&self) -> *mut c_void {
        (&raw mut retired::cmdmod).cast()
    }
    #[inline(always)]
    pub(crate) fn minimum_log_level(&self) -> *mut i32 {
        &raw mut retired::g_min_log_level
    }
    #[inline(always)]
    pub(crate) fn modifier_flags(&self) -> [i32; 11] {
        retired::MODIFIER_FLAGS
    }
    #[inline(always)]
    pub(crate) fn apply_modifiers(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        retired::apply_cmdmod
    }
    #[inline(always)]
    pub(crate) fn undo_modifiers(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        retired::undo_cmdmod
    }
    #[inline(always)]
    pub(crate) fn try_enter(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        retired::reovim_api_indirect_reovim_std_try_enter
    }
    #[inline(always)]
    pub(crate) fn try_leave(&self) -> unsafe extern "C-unwind" fn(*mut c_void, *mut ApiError) {
        retired::reovim_api_indirect_reovim_std_try_leave
    }
    #[inline(always)]
    pub(crate) fn window_before(
        &self,
    ) -> unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, *mut c_void) -> bool {
        retired::win_execute_before
    }
    #[inline(always)]
    pub(crate) fn window_after(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        retired::win_execute_after
    }
    #[inline(always)]
    pub(crate) fn buffer_before(&self) -> unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) {
        retired::aucmd_prepbuf
    }
    #[inline(always)]
    pub(crate) fn buffer_after(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        retired::aucmd_restbuf
    }
    #[inline(always)]
    pub(crate) fn internal_functions(&self) -> [unsafe extern "C-unwind" fn(*mut State) -> i32; 4] {
        [
            retired::entry_nlua_getvar,
            retired::entry_nlua_setvar,
            retired::nlua_foldupdate,
            retired::nlua_with,
        ]
    }
    #[inline(always)]
    pub(crate) fn public_functions(&self) -> [unsafe extern "C-unwind" fn(*mut State) -> i32; 8] {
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
    pub(crate) fn regex_meta(&self) -> *const c_void {
        (&raw const retired::reovim_lua_stdlib_regex_meta).cast()
    }
    #[inline(always)]
    pub(crate) fn open_spell(&self) -> unsafe extern "C-unwind" fn(*mut State) -> i32 {
        retired::luaopen_spell
    }
    #[inline(always)]
    pub(crate) fn open_base64(&self) -> unsafe extern "C-unwind" fn(*mut State) -> i32 {
        retired::luaopen_base64
    }
    #[inline(always)]
    pub(crate) fn open_mpack(&self) -> unsafe extern "C-unwind" fn(*mut State) -> i32 {
        retired::luaopen_mpack
    }
    #[inline(always)]
    pub(crate) fn open_lpeg(&self) -> unsafe extern "C-unwind" fn(*mut State) -> i32 {
        retired::luaopen_lpeg
    }
    #[inline(always)]
    pub(crate) fn diff(&self) -> unsafe extern "C-unwind" fn(*mut State) -> i32 {
        retired::nlua_xdl_diff
    }
    #[inline(always)]
    pub(crate) fn new_json(&self) -> unsafe extern "C-unwind" fn(*mut State) -> i32 {
        retired::lua_cjson_new
    }
    #[inline(always)]
    pub(crate) fn open_bit(&self) -> Option<unsafe extern "C-unwind" fn(*mut State) -> i32> {
        None
    }
    #[inline(always)]
    pub(crate) fn vendor_bit(&self) -> bool {
        false
    }
    #[inline(always)]
    pub(crate) fn push_vformat(
        &self,
    ) -> unsafe extern "C-unwind" fn(*mut State, *const u8, *mut c_void) {
        retired::reovim_lua_std_push_vformat
    }
}
unsafe extern "C-unwind" {
    fn luaL_checklstring(state: *mut State, index: i32, length: *mut usize) -> *const u8;
    fn luaL_checkinteger(state: *mut State, index: i32) -> isize;
    fn luaL_checkudata(state: *mut State, index: i32, name: *const u8) -> *mut c_void;
    fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    fn lua_error(state: *mut State) -> i32;
    fn luaL_argerror(state: *mut State, index: i32, message: *const u8) -> i32;
    fn lua_newuserdata(state: *mut State, size: usize) -> *mut c_void;
    fn luaL_where(state: *mut State, level: i32);
    fn lua_concat(state: *mut State, count: i32);
    fn lua_getfield(state: *mut State, index: i32, key: *const u8);
    fn lua_setfield(state: *mut State, index: i32, key: *const u8);
    fn lua_pushcclosure(
        state: *mut State,
        function: unsafe extern "C-unwind" fn(*mut State) -> i32,
        upvalues: i32,
    );
    fn lua_pcall(state: *mut State, args: i32, results: i32, handler: i32) -> i32;
    fn luaL_newmetatable(state: *mut State, key: *const u8) -> i32;
    fn luaL_register(state: *mut State, name: *const u8, functions: *const c_void);

}
macro_rules! stdlib {
 ($name:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Lua state, native layouts, handles and callbacks must remain live.
 #[unsafe(no_mangle)]
 pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const StdlibHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
unsafe fn regex(state: *mut State) -> *mut *mut c_void {
    unsafe { luaL_checkudata(state, 1, c"nvim_regex".as_ptr().cast()).cast() }
}
unsafe fn match_text(
    state: *mut State,
    program: *mut *mut c_void,
    text: *mut u8,
    h: &StdlibHost,
) -> i32 {
    unsafe {
        let mut result = Match {
            program: *program,
            starts: [ptr::null_mut(); 10],
            ends: [ptr::null_mut(); 10],
            column: 0,
            ignore_case: false,
        };
        let matched = (h.regexec())(&mut result, text, 0);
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
unsafe fn scope(state: *mut State, h: &StdlibHost) -> *mut Dict {
    unsafe {
        let key = luaL_checklstring(state, 1, ptr::null_mut());
        let handle = luaL_checkinteger(state, 2) as i32;
        let c = &*h.converter();
        let mut error = ApiError {
            kind: c.no_error,
            message: ptr::null_mut(),
        };
        let kind = if *key != 0 && *key.add(1) == 0 {
            *key
        } else {
            0
        };
        let dict = match kind {
            b'g' => (h.global_dict())(),
            b'v' => (h.vim_dict())(),
            b'b' | b'w' | b't' => {
                let index = match kind {
                    b'b' => 0,
                    b'w' => 1,
                    _ => 2,
                };
                let object = (h.find_scope())(index, handle, &mut error);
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
        if error.kind != c.no_error {
            (h.push_error())(state, c"scoped variable: %s".as_ptr().cast(), error.message);
            (h.clear_error())(&mut error);
            lua_error(state);
            return ptr::null_mut();
        }
        dict
    }
}
stdlib!(reovim_lua_std_utfindex,(h,state:*mut State)->i32,{
    let _ = h;
    let mut len = 0;
    let text = luaL_checklstring(state, 1, &mut len);
    let kind = lua_type(state, 2);
    let index = if kind <= 0 {
        len as isize
    } else {
        let index = luaL_checkinteger(state, 2);
        if index < 0 || index > len as isize {
            lua_pushnil(state);
            lua_pushnil(state);
            return 2;
        }
        index
    };
    let (mut points, mut units) = (0, 0);
    crate::text_unicode::reovim_text_utflen(text, index as usize, &mut points, &mut units);
    lua_pushinteger(state, points as isize);
    lua_pushinteger(state, units as isize);
    2
});
stdlib!(reovim_lua_std_utfpos,(h,state:*mut State)->i32,{
    let _ = h;
    let mut len = 0;
    let text = luaL_checklstring(state, 1, &mut len);
    lua_createtable(state, 0, 0);
    let (mut index, mut position) = (0, 1);
    while index < len && *text.add(index) != 0 {
        let size = crate::utf8::reovim_utf_ptr2len_len(text.add(index), (len - index) as i32);
        lua_pushinteger(state, index as isize + 1);
        lua_rawseti(state, -2, position);
        position += 1;
        index += size as usize;
    }
    1
});
unsafe fn bounds(state: *mut State, end: bool) -> i32 {
    unsafe {
        let mut len = 0;
        let text = luaL_checklstring(state, 1, &mut len);
        let offset = luaL_checkinteger(state, 2);
        if offset <= 0 || offset > len as isize {
            return luaL_error(state, c"index out of range".as_ptr().cast());
        }
        let index = (offset - 1) as usize;
        let b =
            crate::text_unicode::reovim_text_cp_bounds(text, text.add(index), (len - index) as i32);
        lua_pushinteger(
            state,
            if end {
                isize::from(b.end_off) - 1
            } else {
                -isize::from(b.begin_off)
            },
        );
        1
    }
}
stdlib!(reovim_lua_std_utfstart,(h,state:*mut State)->i32,{
    let _ = h;
    bounds(state, false)
});
stdlib!(reovim_lua_std_utfend,(h,state:*mut State)->i32,{
    let _ = h;
    bounds(state, true)
});
stdlib!(reovim_lua_std_byteindex,(h,state:*mut State)->i32,{
    let _ = h;
    let mut len = 0;
    let text = luaL_checklstring(state, 1, &mut len);
    let index = luaL_checkinteger(state, 2);
    if index < 0 {
        lua_pushnil(state);
        return 1;
    }
    let utf16 = lua_gettop(state) >= 3 && lua_toboolean(state, 3) != 0;
    let index = crate::text_unicode::reovim_text_utf_index(text, len, index as usize, utf16);
    if index == -1 {
        lua_pushnil(state);
    } else {
        lua_pushinteger(state, index);
    }
    1
});
stdlib!(reovim_lua_std_stricmp,(h,state:*mut State)->i32,{
    let (mut left_len, mut right_len) = (0, 0);
    let mut left = luaL_checklstring(state, 1, &mut left_len);
    let mut right = luaL_checklstring(state, 2, &mut right_len);
    let result;
    loop {
        let nul_left = core::slice::from_raw_parts(left, left_len)
            .iter()
            .position(|&b| b == 0);
        let nul_right = core::slice::from_raw_parts(right, right_len)
            .iter()
            .position(|&b| b == 0);
        let compared = (h.string_compare())(left, right);
        if compared != 0 {
            result = compared;
            break;
        }
        if nul_left.is_some() != nul_right.is_some() {
            result = i32::from(nul_left.is_some()) - i32::from(nul_right.is_some());
            break;
        }
        if let (Some(a), Some(b)) = (nul_left, nul_right) {
            left_len -= a + 1;
            right_len -= b + 1;
            left = left.add(a + 1);
            right = right.add(b + 1);
        } else {
            result = 0;
            break;
        }
    }
    pop(state, 2);
    lua_pushnumber(state, f64::from(result.signum()));
    1
});
stdlib!(reovim_lua_std_regex_check,(h,state:*mut State)->*mut *mut c_void,{
    let _ = h;
    regex(state)
});
stdlib!(reovim_lua_std_regex_match,(h,state:*mut State,program:*mut *mut c_void,text:*mut u8)->i32,{
    match_text(state, program, text, h)
});
stdlib!(reovim_lua_std_regex_str,(h,state:*mut State)->i32,{
    let program = regex(state);
    let text = luaL_checklstring(state, 2, ptr::null_mut());
    let result = match_text(state, program, text.cast_mut(), h);
    if (*program).is_null() {
        return luaL_error(state, c"regex: internal error".as_ptr().cast());
    }
    result
});
stdlib!(reovim_lua_std_regex_line,(h,state:*mut State)->i32,{
    let program = regex(state);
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
        end
    } else {
        -1
    };
    let buffer = if handle == 0 {
        *h.current_buffer()
    } else {
        (h.buffer())(handle)
    };
    if buffer.is_null() || (*buffer.byte_add(BUFFER_FILE).cast::<*mut c_void>()).is_null() {
        return luaL_error(state, c"invalid buffer".as_ptr().cast());
    }
    if row >= *buffer.byte_add(BUFFER_LINES).cast::<i32>() {
        return luaL_error(state, c"invalid row".as_ptr().cast());
    }
    let line = (h.line())(buffer, row.wrapping_add(1));
    let len = (h.line_length())(buffer, row.wrapping_add(1));
    if start < 0 || start > len {
        return luaL_error(state, c"invalid start".as_ptr().cast());
    }
    let mut saved = 0;
    if end >= 0 {
        if end > len || end < start {
            return luaL_error(state, c"invalid end".as_ptr().cast());
        }
        saved = *line.add(end as usize);
        *line.add(end as usize) = 0;
    }
    let result = match_text(state, program, line.add(start as usize), h);
    if end >= 0 {
        *line.add(end as usize) = saved;
    }
    if (*program).is_null() {
        return luaL_error(state, c"regex: internal error".as_ptr().cast());
    }
    result
});
stdlib!(reovim_lua_std_regex_gc,(h,state:*mut State)->i32,{
    let program = regex(state);
    (h.regfree())(*program);
    0
});
stdlib!(reovim_lua_std_regex_tostring,(h,state:*mut State)->i32,{
    let _ = h;
    lua_pushstring(state, c"<regex>".as_ptr().cast());
    1
});
stdlib!(reovim_lua_std_regex,(h,state:*mut State)->i32,{
    let c = &*h.converter();
    let mut error = ApiError {
        kind: c.no_error,
        message: ptr::null_mut(),
    };
    let text = luaL_checklstring(state, 1, ptr::null_mut());
    let program = (h.regcomp())(text, &mut error);
    if error.kind != c.no_error {
        (h.push_error())(
            state,
            c"couldn't parse regex: %s".as_ptr().cast(),
            error.message,
        );
        (h.clear_error())(&mut error);
        return lua_error(state);
    }
    if program.is_null() {
        (h.push_error())(state, c"couldn't parse regex".as_ptr().cast(), ptr::null());
        return lua_error(state);
    }
    let storage = lua_newuserdata(state, core::mem::size_of::<*mut c_void>()).cast::<*mut c_void>();
    *storage = program;
    lua_getfield(state, -10000, c"nvim_regex".as_ptr().cast());
    lua_setmetatable(state, -2);
    1
});
stdlib!(reovim_lua_std_scope,(h,state:*mut State)->*mut Dict,{
    scope(state, h)
});
stdlib!(reovim_lua_std_getvar,(h,state:*mut State)->i32,{
    let dict = scope(state, h);
    let mut len = 0;
    let name = luaL_checklstring(state, 3, &mut len);
    let v = crate::value::decode::value_host();
    let mut item = value::reovim_tv_dict_find(v, dict, name, len as isize);
    if item.is_null() && dict == (h.global_dict())() {
        if !(h.autoload())(name, len, false) || (h.aborting())() {
            return 0;
        }
        item = value::reovim_tv_dict_find(v, dict, name, len as isize);
    }
    if item.is_null() {
        return 0;
    }
    encode::reovim_lua_push_value(state, ptr::addr_of_mut!((*item).value), 0, h.converter());
    1
});
stdlib!(reovim_lua_std_setvar,(h,state:*mut State)->i32,{
    let dict = scope(state, h);
    let mut len = 0;
    let key = luaL_checklstring(state, 3, &mut len);
    let del = lua_gettop(state) < 4 || lua_type(state, 4) == NIL;
    let c = &*h.converter();
    let v = crate::value::decode::value_host();
    let mut error = ApiError {
        kind: c.no_error,
        message: ptr::null_mut(),
    };
    let mut item = (h.writable())(
        dict,
        ApiString {
            data: key.cast_mut(),
            size: len,
        },
        del,
        &mut error,
    );
    if error.kind != c.no_error {
        (h.push_error())(state, c"%s".as_ptr().cast(), error.message);
        (h.clear_error())(&mut error);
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
                h.expression(),
                dict,
                key,
                ptr::null_mut(),
                ptr::addr_of_mut!((*item).value),
            );
        }
        value::reovim_tv_dict_item_remove(v, dict, item);
    } else {
        let mut input = Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        };
        lua_pushvalue(state, 4);
        if !reovim_lua_pop_value(state, &mut input, c) {
            return luaL_error(state, c"Couldn't convert lua value".as_ptr().cast());
        }
        let mut old = Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        };
        if item.is_null() {
            item = value::reovim_tv_dict_item_alloc_len(v, key, len);
            value::reovim_tv_dict_add(v, dict, item);
        } else {
            let mut type_error = false;
            if dict == (h.vim_dict())()
                && !(h.before_vvar())(key, item, &mut input, true, watched, &mut type_error)
            {
                (v.clear)(&mut input);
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
                value::reovim_tv_copy(v, ptr::addr_of!((*item).value), &mut old);
            }
            (v.clear)(ptr::addr_of_mut!((*item).value));
        }
        value::reovim_tv_copy(v, &input, ptr::addr_of_mut!((*item).value));
        if watched {
            value::expression::reovim_tv_dict_watcher_notify(
                h.expression(),
                dict,
                key,
                &mut input,
                &mut old,
            );
            (v.clear)(&mut old);
        }
        (v.clear)(&mut input);
    }
    0
});
stdlib!(reovim_lua_std_fold,(h,state:*mut State)->i32,{
    let handle = luaL_checkinteger(state, 1) as i32;
    let window = (h.window())(handle);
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
    (h.fold())(window, top, bottom);
    0
});

#[repr(C, align(16))]
struct ScopeStorage([core::mem::MaybeUninit<u8>; 512]);
#[repr(C, align(16))]
struct WindowStorage([core::mem::MaybeUninit<u8>; 4608]);
stdlib!(reovim_lua_std_with,(h,state:*mut State)->i32,{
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
                b"buf" => buffer = (h.buffer())(luaL_checkinteger(state, -1) as i32),
                b"win" => window = (h.window())(luaL_checkinteger(state, -1) as i32),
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
                                flags |= h.modifier_flags()[index];
                            }
                        }
                    }
                }
            }
        }
        pop(state, 1);
    }
    if flags & h.modifier_flags()[2] != 0 {
        flags |= h.modifier_flags()[1];
    }
    let saved_log = *h.minimum_log_level();
    if log_level >= 0 {
        *h.minimum_log_level() = log_level;
    }
    let mut saved = ScopeStorage([core::mem::MaybeUninit::uninit(); 512]);
    ptr::copy_nonoverlapping(
        h.command_modifiers().cast::<u8>(),
        saved.0.as_mut_ptr().cast(),
        COMMAND_SIZE,
    );
    ptr::write_bytes(h.command_modifiers().cast::<u8>(), 0, COMMAND_SIZE);
    *h.command_modifiers().byte_add(FLAGS_OFFSET).cast::<i32>() = flags;
    (h.apply_modifiers())(h.command_modifiers());
    let mut error = ApiError {
        kind: (*h.converter()).no_error,
        message: ptr::null_mut(),
    };
    let mut tried = ScopeStorage([core::mem::MaybeUninit::uninit(); 512]);
    (h.try_enter())(tried.0.as_mut_ptr().cast());
    let mut context = WindowStorage([core::mem::MaybeUninit::uninit(); 4608]);
    let mut status = 0;
    let mut results = 0;
    let ready = if !window.is_null() {
        let tab = h.window_tab(window);
        (h.window_before())(context.0.as_mut_ptr().cast(), window, tab)
    } else {
        if !buffer.is_null() {
            (h.buffer_before())(context.0.as_mut_ptr().cast(), buffer);
        }
        true
    };
    if ready {
        let top = lua_gettop(state);
        lua_pushvalue(state, 2);
        status = lua_pcall(state, 0, -1, 0);
        results = lua_gettop(state) - top;
        if !window.is_null() {
            (h.window_after())(context.0.as_mut_ptr().cast());
        } else if !buffer.is_null() {
            (h.buffer_after())(context.0.as_mut_ptr().cast());
        }
    }
    (h.try_leave())(tried.0.as_mut_ptr().cast(), &mut error);
    (h.undo_modifiers())(h.command_modifiers());
    ptr::copy_nonoverlapping(
        saved.0.as_ptr().cast::<u8>(),
        h.command_modifiers().cast(),
        COMMAND_SIZE,
    );
    if log_level >= 0 {
        *h.minimum_log_level() = saved_log;
    }
    if status != 0 {
        return lua_error(state);
    }
    if error.kind != (*h.converter()).no_error {
        (h.push_error())(state, c"%s".as_ptr().cast(), error.message);
        (h.clear_error())(&mut error);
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
stdlib!(reovim_lua_std_add_internal,(h,state:*mut State)->(),{
    let names = [c"_getvar", c"_setvar", c"_foldupdate", c"_with_c"];
    for (index, name) in names.into_iter().enumerate() {
        register(state, name.as_ptr().cast(), h.internal_functions()[index]);
    }
});
stdlib!(reovim_lua_std_add_stdlib,(h,state:*mut State,is_thread:bool)->(),{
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
            register(state, name.as_ptr().cast(), h.public_functions()[index]);
        }
        luaL_newmetatable(state, c"nvim_regex".as_ptr().cast());
        luaL_register(state, ptr::null(), h.regex_meta());
        lua_pushvalue(state, -1);
        lua_setfield(state, -2, c"__index".as_ptr().cast());
        pop(state, 1);
        (h.open_spell())(state);
        lua_setfield(state, -2, c"spell".as_ptr().cast());
        register(state, c"iconv".as_ptr().cast(), h.public_functions()[7]);
        (h.open_base64())(state);
        lua_setfield(state, -2, c"base64".as_ptr().cast());
        reovim_lua_std_add_internal(state, h);
    }
    (h.open_mpack())(state);
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"mpack".as_ptr().cast());
    lua_getfield(state, -10002, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_pushvalue(state, -3);
    lua_setfield(state, -2, c"mpack".as_ptr().cast());
    pop(state, 3);
    (h.open_lpeg())(state);
    lua_pushvalue(state, -1);
    lua_setfield(state, -4, c"lpeg".as_ptr().cast());
    lua_getfield(state, -10002, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_pushvalue(state, -3);
    lua_setfield(state, -2, c"lpeg".as_ptr().cast());
    pop(state, 4);
    register(state, c"diff".as_ptr().cast(), h.diff());
    (h.new_json())(state);
    lua_setfield(state, -2, c"json".as_ptr().cast());
    if h.vendor_bit() {
        let top = lua_gettop(state);
        (h.open_bit().unwrap_unchecked())(state);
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
stdlib!(reovim_lua_std_iconv,(h,state:*mut State)->i32,{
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
        h.mbyte(),
    );
    let to = crate::value::mbyte::reovim_enc_canonize(
        crate::text_unicode::reovim_text_encoding_skip(
            lua_tolstring(state, 3, ptr::null_mut()).cast_mut(),
        ),
        h.mbyte(),
    );
    let mut conversion = core::mem::MaybeUninit::<crate::value::mbyte::Conversion>::uninit();
    *conversion.as_mut_ptr().cast::<i32>() = 0;
    crate::value::mbyte::reovim_convert_setup_ext(
        conversion.as_mut_ptr(),
        from,
        false,
        to,
        false,
        h.mbyte(),
    );
    let output = crate::value::mbyte::reovim_string_convert_ext(
        conversion.as_ptr(),
        text.cast_mut(),
        &mut length,
        ptr::null_mut(),
        h.mbyte(),
    );
    crate::value::mbyte::reovim_convert_setup_ext(
        conversion.as_mut_ptr(),
        ptr::null_mut(),
        true,
        ptr::null_mut(),
        true,
        h.mbyte(),
    );
    let allocator = (*h.converter()).allocator;
    ((*allocator).free)(from.cast());
    ((*allocator).free)(to.cast());
    if output.is_null() {
        lua_pushnil(state);
    } else {
        lua_pushlstring(state, output, length);
        ((*allocator).free)(output.cast());
    }
    1
});

stdlib!(reovim_lua_std_push_error_va,(h,state:*mut State,format:*const u8,args:*mut c_void)->(),{
    luaL_where(state, 1);
    (h.push_vformat())(state, format, args);
    lua_concat(state, 2);
});

impl StdlibHost {
    #[inline]
    pub(crate) unsafe fn window_tab(&self, a0: *mut c_void) -> *mut c_void {
        unsafe { crate::value::window::reovim_win_find_tabpage(a0, self.window_owner()) }
    }
}
