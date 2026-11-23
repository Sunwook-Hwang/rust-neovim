//! Lua diff option selection and hunk emission retain the external diff engine.
use super::*;
use crate::diff::engine::{Configuration, Emit, Parameters, xdl_diff};
use crate::linematch::File;
use core::ffi::{CStr, c_long};
#[repr(C)]
pub struct Hunk {
    state: *mut State,
    error: *mut ApiError,
    a: *mut File,
    b: *mut File,
    linematch: i64,
    ignore_white: bool,
}
#[repr(C)]
struct Options {
    set: u64,
    on_hunk: i32,
    result: ApiString,
    algorithm: ApiString,
    context: i64,
    interhunk: i64,
    linematch: ApiObject,
    white: bool,
    white_change: bool,
    white_eol: bool,
    cr_eol: bool,
    blank: bool,
    indent: bool,
}
#[repr(C)]
pub struct Host {
    converter: *const ConverterHost,
    lookup: FieldLookup,
    free_string: unsafe extern "C-unwind" fn(ApiString),
    free_ref: unsafe extern "C-unwind" fn(i32),
    error: unsafe extern "C-unwind" fn(*mut ApiError, i32, *const u8),
    hunk_error: unsafe extern "C-unwind" fn(*mut ApiError, *const u8),
    clear_error: unsafe extern "C-unwind" fn(*mut ApiError),
    buffer_size: usize,
}
#[repr(C)]
struct Buffer {
    position: *mut u8,
    level: i32,
    state: *mut State,
}
#[repr(C)]
struct Write {
    buffer: *mut Buffer,
    chunk: usize,
}
unsafe extern "C-unwind" {
    fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    fn luaL_argerror(state: *mut State, index: i32, message: *const u8) -> i32;
    fn lua_objlen(state: *mut State, index: i32) -> usize;
    fn lua_isnumber(state: *mut State, index: i32) -> i32;
    fn lua_pcall(state: *mut State, arguments: i32, results: i32, error: i32) -> i32;
    fn luaL_where(state: *mut State, level: i32);
    fn lua_concat(state: *mut State, count: i32);
    fn lua_error(state: *mut State) -> i32;
    fn luaL_buffinit(state: *mut State, buffer: *mut Buffer);
    fn luaL_prepbuffer(buffer: *mut Buffer) -> *mut u8;
    fn luaL_pushresult(buffer: *mut Buffer);

}
/// # Safety
/// Lua stack contains the output array; coordinates follow the Native diff contract.
pub unsafe extern "C-unwind" fn reovim_xdiff_push_hunk(
    state: *mut State,
    mut a: c_long,
    ca: c_long,
    mut b: c_long,
    cb: c_long,
) {
    unsafe {
        if ca > 0 {
            a = a.wrapping_add(1);
        }
        if cb > 0 {
            b = b.wrapping_add(1);
        }
        lua_createtable(state, 0, 0);
        for (i, value) in [a, ca, b, cb].into_iter().enumerate() {
            lua_pushinteger(state, value as isize);
            lua_rawseti(state, -2, i as i32 + 1);
        }
        let index = (lua_objlen(state, -2) as i32).wrapping_add(1);
        lua_rawseti(state, -2, index);
    }
}
/// # Safety
/// Native file ranges and linematch decisions are valid and use the Native allocator.
pub unsafe extern "C-unwind" fn reovim_xdiff_linematch(
    state: *mut State,
    a: *mut File,
    b: *mut File,
    start_a: i32,
    count_a: i32,
    start_b: i32,
    count_b: i32,
    white: bool,
) {
    unsafe {
        let a0 = (*a).fastforward_buf_to_lnum(start_a.wrapping_add(1));
        let b0 = (*b).fastforward_buf_to_lnum(start_b.wrapping_add(1));
        let decisions = crate::linematch::linematch_nbuffers(&[a0, b0], &[count_a, count_b], white);
        let (mut line_a, mut line_b) = (start_a, start_b);
        let (mut hunk_a, mut hunk_b) = (line_a, line_b);
        let (mut ca, mut cb) = (0i32, 0i32);
        for (i, &decision) in decisions.iter().enumerate() {
            if i > 0 && decisions[i - 1] != decision {
                reovim_xdiff_push_hunk(
                    state,
                    hunk_a as c_long,
                    ca as c_long,
                    hunk_b as c_long,
                    cb as c_long,
                );
                hunk_a = line_a;
                hunk_b = line_b;
                ca = 0;
                cb = 0;
            }
            if decision & 1 != 0 {
                line_a = line_a.wrapping_add(1);
                ca = ca.wrapping_add(1);
            }
            if decision & 2 != 0 {
                line_b = line_b.wrapping_add(1);
                cb = cb.wrapping_add(1);
            }
        }
        reovim_xdiff_push_hunk(
            state,
            hunk_a as c_long,
            ca as c_long,
            hunk_b as c_long,
            cb as c_long,
        );
    }
}
/// # Safety
/// Buffer is a Native luaL_Buffer and chunk equals its actual inline buffer capacity.
pub unsafe extern "C-unwind" fn reovim_xdiff_write(
    buffer: *mut c_void,
    segments: *mut File,
    count: i32,
    chunk: usize,
) -> i32 {
    unsafe {
        let buffer = buffer.cast::<Buffer>();
        for i in 0..count {
            let segment = &*segments.add(i as usize);
            let mut total = 0i32;
            while total < segment.size {
                let copy = ((segment.size - total) as usize).min(chunk);
                let output = luaL_prepbuffer(buffer);
                if output.is_null() {
                    return -1;
                }
                ptr::copy_nonoverlapping(segment.data.add(total as usize), output, copy);
                (*buffer).position = (*buffer).position.add(copy);
                total = total.wrapping_add(chunk as i32);
            }
        }
        0
    }
}
unsafe extern "C-unwind" fn write_callback(
    private: *mut c_void,
    segments: *mut File,
    count: i32,
) -> i32 {
    unsafe {
        let w = &*private.cast::<Write>();
        reovim_xdiff_write(w.buffer.cast(), segments, count, w.chunk)
    }
}
/// # Safety
/// Callback private storage retains the Lua state and input strings during xdl_diff.
pub unsafe extern "C-unwind" fn reovim_xdiff_locations(
    a: i32,
    ca: i32,
    b: i32,
    cb: i32,
    private: *mut c_void,
) -> i32 {
    unsafe {
        let p = &*private.cast::<Hunk>();
        if p.linematch > 0 && i64::from(ca.wrapping_add(cb)) <= p.linematch {
            reovim_xdiff_linematch(p.state, p.a, p.b, a, ca, b, cb, p.ignore_white);
        } else {
            reovim_xdiff_push_hunk(
                p.state,
                a as c_long,
                ca as c_long,
                b as c_long,
                cb as c_long,
            );
        }
        0
    }
}
/// # Safety
/// Lua function atop the stack is protected with the original lua_pcall semantics.
pub unsafe extern "C-unwind" fn reovim_xdiff_on_hunk(
    mut a: i32,
    ca: i32,
    mut b: i32,
    cb: i32,
    private: *mut c_void,
    host: *const Host,
) -> i32 {
    unsafe {
        if ca > 0 {
            a = a.wrapping_add(1);
        }
        if cb > 0 {
            b = b.wrapping_add(1);
        }
        let p = &*private.cast::<Hunk>();
        let state = p.state;
        let top = lua_gettop(state);
        lua_pushvalue(state, top);
        for n in [a, ca, b, cb] {
            lua_pushinteger(state, n as isize);
        }
        if lua_pcall(state, 4, 1, 0) != 0 {
            ((*host).hunk_error)(p.error, lua_tolstring(state, -1, ptr::null_mut()));
            return -1;
        }
        let result = if lua_isnumber(state, -1) != 0 {
            lua_tonumber(state, -1) as i32
        } else {
            0
        };
        pop(state, 1);
        lua_settop(state, top);
        result
    }
}
#[repr(C)]
struct Callback {
    hunk: Hunk,
    host: *const Host,
}
unsafe extern "C-unwind" fn on_hunk_callback(
    a: i32,
    ca: i32,
    b: i32,
    cb: i32,
    private: *mut c_void,
) -> i32 {
    unsafe {
        let p = private.cast::<Callback>();
        reovim_xdiff_on_hunk(a, ca, b, cb, ptr::addr_of_mut!((*p).hunk).cast(), (*p).host)
    }
}
/// # Safety
/// String pointer remains borrowed from the Lua argument stack and fits Native int size.
pub unsafe extern "C-unwind" fn reovim_xdiff_string(state: *mut State, index: i32) -> File {
    unsafe {
        if lua_type(state, index) != STRING {
            luaL_argerror(state, index, c"expected string".as_ptr().cast());
        }
        let mut length = 0;
        let data = lua_tolstring(state, index, &mut length);
        if length > i32::MAX as usize {
            luaL_argerror(state, index, c"string too long".as_ptr().cast());
        }
        File {
            data: data.cast_mut(),
            size: length as i32,
        }
    }
}
/// # Safety
/// Options table is consumed through the existing typed key dictionary converter.
pub unsafe extern "C-unwind" fn reovim_xdiff_options(
    state: *mut State,
    configuration: *mut Configuration,
    parameters: *mut Parameters,
    linematch: *mut i64,
    error: *mut ApiError,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let c = &*h.converter;
        let mut options: Options = core::mem::zeroed();
        let mut option_error = ptr::null_mut();
        reovim_lua_pop_keydict(
            state,
            ptr::addr_of_mut!(options).cast(),
            h.lookup,
            &mut option_error,
            ptr::null_mut(),
            error,
            c,
        );
        let has = |index: u32| options.set & (1u64 << index) != 0;
        let mut mode = 0;
        'select: {
            let mut indices = false;
            if has(5) {
                match CStr::from_ptr(options.result.data.cast()).to_bytes() {
                    b"unified" => {}
                    b"indices" => indices = true,
                    _ => {
                        (h.error)(error, 1, c"not a valid result_type".as_ptr().cast());
                        break 'select;
                    }
                }
            }
            if has(3) {
                let flag = match CStr::from_ptr(options.algorithm.data.cast()).to_bytes() {
                    b"myers" => 0,
                    b"minimal" => 1,
                    b"patience" => 1 << 14,
                    b"histogram" => 1 << 15,
                    _ => {
                        (h.error)(error, 1, c"not a valid algorithm".as_ptr().cast());
                        break 'select;
                    }
                };
                (*parameters).flags |= flag;
            }
            if has(1) {
                (*configuration).context = options.context as c_long;
            }
            if has(6) {
                (*configuration).interhunk = options.interhunk as c_long;
            }
            if has(4) {
                *linematch = match options.linematch.kind {
                    1 => {
                        if options.linematch.data.boolean {
                            i64::MAX
                        } else {
                            0
                        }
                    }
                    2 => options.linematch.data.integer,
                    _ => {
                        (h.error)(
                            error,
                            1,
                            c"linematch must be a boolean or integer".as_ptr().cast(),
                        );
                        break 'select;
                    }
                };
            }
            for (enabled, flag) in [
                (options.white, 1 << 1),
                (options.white_change, 1 << 2),
                (options.white_eol, 1 << 3),
                (options.cr_eol, 1 << 4),
                (options.blank, 1 << 7),
                (options.indent, 1 << 23),
            ] {
                if enabled {
                    (*parameters).flags |= flag;
                }
            }
            if has(2) {
                mode = 1;
                (c.push_ref)(state, options.on_hunk);
                if lua_type(state, -1) != 6 {
                    (h.error)(error, 1, c"on_hunk is not a function".as_ptr().cast());
                }
            } else if indices {
                mode = 2;
            }
        }
        (h.free_string)(options.result);
        (h.free_string)(options.algorithm);
        (h.free_ref)(options.on_hunk);
        mode
    }
}
/// # Safety
/// Native allocates buffer storage; all Rust locals are POD across possible Lua errors.
pub unsafe extern "C-unwind" fn reovim_xdiff_diff(
    state: *mut State,
    buffer: *mut c_void,
    host: *const Host,
) -> i32 {
    unsafe {
        if lua_gettop(state) < 2 {
            return luaL_error(state, c"Expected at least 2 arguments".as_ptr().cast());
        }
        let h = &*host;
        let mut a = reovim_xdiff_string(state, 1);
        let mut b = reovim_xdiff_string(state, 2);
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let mut configuration: Configuration = core::mem::zeroed();
        let mut parameters: Parameters = core::mem::zeroed();
        let mut emit: Emit = core::mem::zeroed();
        let mut linematch = 0;
        let mut mode = 0;
        'diff: {
            if lua_gettop(state) == 3 {
                if lua_type(state, 3) != TABLE {
                    return luaL_argerror(state, 3, c"expected table".as_ptr().cast());
                }
                mode = reovim_xdiff_options(
                    state,
                    &mut configuration,
                    &mut parameters,
                    &mut linematch,
                    &mut error,
                    h,
                );
                if error.kind != -1 {
                    break 'diff;
                }
            }
            let mut write = Write {
                buffer: buffer.cast(),
                chunk: h.buffer_size,
            };
            let mut callback = Callback {
                hunk: Hunk {
                    state,
                    error: &mut error,
                    a: &mut a,
                    b: &mut b,
                    linematch,
                    ignore_white: parameters.flags & 2 != 0,
                },
                host: h,
            };
            match mode {
                0 => {
                    luaL_buffinit(state, buffer.cast());
                    emit.private = ptr::addr_of_mut!(write).cast();
                    emit.out_line = Some(write_callback);
                }
                1 => {
                    configuration.hunk = Some(on_hunk_callback);
                    emit.private = ptr::addr_of_mut!(callback).cast();
                }
                _ => {
                    configuration.hunk = Some(reovim_xdiff_locations);
                    emit.private = ptr::addr_of_mut!(callback.hunk).cast();
                    lua_createtable(state, 0, 0);
                }
            }
            if xdl_diff(&mut a, &mut b, &parameters, &configuration, &mut emit) == -1
                && error.kind == -1
            {
                (h.error)(&mut error, 0, c"diff operation failed".as_ptr().cast());
            }
        }
        if error.kind != -1 {
            luaL_where(state, 1);
            lua_pushstring(state, error.message);
            (h.clear_error)(&mut error);
            lua_concat(state, 2);
            lua_error(state)
        } else if mode == 0 {
            luaL_pushresult(buffer.cast());
            1
        } else if mode == 2 {
            1
        } else {
            0
        }
    }
}

crate::foundations::layout!(
    reovim_final_layout_6,
    Host {
        converter,
        lookup,
        free_string,
        free_ref,
        error,
        hunk_error,
        clear_error,
        buffer_size
    }
);

crate::foundations::layout!(reovim_final_layout_41, File { data, size });

crate::foundations::layout!(
    reovim_final_layout_42,
    Parameters {
        flags,
        anchors,
        anchor_count
    }
);

crate::foundations::layout!(
    reovim_final_layout_43,
    Configuration {
        context,
        interhunk,
        flags,
        find,
        find_private,
        hunk
    }
);

crate::foundations::layout!(
    reovim_final_layout_44,
    Emit {
        private,
        out_hunk,
        out_line
    }
);

crate::foundations::layout!(
    reovim_final_layout_45,
    Hunk {
        state,
        error,
        a,
        b,
        linematch,
        ignore_white
    }
);

crate::foundations::layout!(
    reovim_final_layout_46,
    Options {
        set,
        on_hunk,
        result,
        algorithm,
        context,
        interhunk,
        linematch,
        white,
        white_change,
        white_eol,
        cr_eol,
        blank,
        indent
    }
);

#[cfg(all(target_os = "linux", target_env = "gnu"))]
const LUAL_BUFFERSIZE: usize = 8192;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    all(target_os = "linux", not(target_env = "gnu")),
))]
const LUAL_BUFFERSIZE: usize = 1024;
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
const LUAL_BUFFERSIZE: usize = 512;

#[repr(C)]
struct LuaLBufferStorage {
    position: *mut u8,
    level: i32,
    state: *mut State,
    buffer: [u8; 8192],
}

unsafe extern "C-unwind" {
    static reovim_lua_converter_host: ConverterHost;
    fn KeyDict_xdl_diff_get_field(str_: *const u8, len: usize) -> *mut KeyField;
    fn api_free_luaref(reference: i32);
}

/// # Safety
/// Retains Neovim's `nlua_xdl_diff` C entry point contract.
#[unsafe(export_name = "nlua_xdl_diff")]
pub unsafe extern "C-unwind" fn entry_nlua_xdl_diff(state: *mut State) -> i32 {
    let host = Host {
        converter: &raw const reovim_lua_converter_host,
        lookup: KeyDict_xdl_diff_get_field,
        free_string: crate::api::incoming::reovim_api_direct_api_free_string,
        free_ref: api_free_luaref,
        error: crate::api::incoming::reovim_api_indirect_reovim_xdiff_error,
        hunk_error: crate::api::incoming::reovim_api_indirect_reovim_xdiff_hunk_error,
        clear_error: crate::api::incoming::reovim_api_direct_api_clear_error,
        buffer_size: LUAL_BUFFERSIZE,
    };
    let mut buffer = core::mem::MaybeUninit::<LuaLBufferStorage>::uninit();
    unsafe { reovim_xdiff_diff(state, buffer.as_mut_ptr().cast(), &host) }
}
