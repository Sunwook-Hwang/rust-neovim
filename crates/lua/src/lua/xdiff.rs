//! Lua diff option selection and hunk emission retain the external diff engine.
use super::*;
use crate::ffi::luajit::{
    lua_concat, lua_error, lua_isnumber, lua_pcall, luaL_argerror, luaL_error, luaL_where,
};
use crate::linematch::File;
use crate::lua::converter::executor::retired::api_free_luaref;
use core::ffi::{CStr, c_long};
use reovim_state::diff_engine::{Configuration, Emit, Parameters, xdl_diff};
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
/// Normalizes 0-based xdiff hunk coordinates to 1-based Neovim diff hunk coordinates.
#[inline]
const fn normalize_hunk_coords(
    mut a: c_long,
    ca: c_long,
    mut b: c_long,
    cb: c_long,
) -> [c_long; 4] {
    if ca > 0 {
        a = a.wrapping_add(1);
    }
    if cb > 0 {
        b = b.wrapping_add(1);
    }
    [a, ca, b, cb]
}

fn push_hunk(lua: LuaStack, a: c_long, ca: c_long, b: c_long, cb: c_long) {
    let coords = normalize_hunk_coords(a, ca, b, cb);
    lua.create_table(4, 0);
    for (i, value) in coords.into_iter().enumerate() {
        lua.push_integer(value as isize);
        lua.raw_seti(-2, i as i32 + 1);
    }
    let index = (lua.obj_len(-2) as i32).wrapping_add(1);
    lua.raw_seti(-2, index);
}
/// Classified `vim.diff` `result_type` option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffResultType {
    Unified,
    Indices,
}

impl DiffResultType {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b"unified" => Some(Self::Unified),
            b"indices" => Some(Self::Indices),
            _ => None,
        }
    }
}

/// Classified `vim.diff` `algorithm` option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffAlgorithm {
    Myers,
    Minimal,
    Patience,
    Histogram,
}

impl DiffAlgorithm {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b"myers" => Some(Self::Myers),
            b"minimal" => Some(Self::Minimal),
            b"patience" => Some(Self::Patience),
            b"histogram" => Some(Self::Histogram),
            _ => None,
        }
    }

    pub const fn xdiff_flag(self) -> u64 {
        match self {
            Self::Myers => 0,
            Self::Minimal => 1,
            Self::Patience => 1 << 14,
            Self::Histogram => 1 << 15,
        }
    }
}

/// Pure Safe Rust hunk range emitted by `vim.diff` / `linematch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HunkSpan {
    pub start_a: i32,
    pub count_a: i32,
    pub start_b: i32,
    pub count_b: i32,
}

/// Pure Safe Rust grouping of `linematch_nbuffers` decision bitmasks into contiguous hunk spans.
pub fn group_linematch_decisions(
    start_a: i32,
    count_a: i32,
    start_b: i32,
    count_b: i32,
    decisions: &[i32],
) -> Vec<HunkSpan> {
    if decisions.is_empty() {
        return if count_a > 0 || count_b > 0 {
            vec![HunkSpan {
                start_a,
                count_a,
                start_b,
                count_b,
            }]
        } else {
            Vec::new()
        };
    }
    let mut out = Vec::new();
    let (mut line_a, mut line_b) = (start_a, start_b);
    let (mut hunk_a, mut hunk_b) = (line_a, line_b);
    let (mut ca, mut cb) = (0i32, 0i32);
    for (i, &decision) in decisions.iter().enumerate() {
        if i > 0 && decisions[i - 1] != decision {
            out.push(HunkSpan {
                start_a: hunk_a,
                count_a: ca,
                start_b: hunk_b,
                count_b: cb,
            });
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
    out.push(HunkSpan {
        start_a: hunk_a,
        count_a: ca,
        start_b: hunk_b,
        count_b: cb,
    });
    out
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
    // SAFETY: Caller supplies valid `state`, `a`, and `b` handles for `linematch_nbuffers`.
    unsafe {
        let a0 = (*a).fastforward_buf_to_lnum(start_a.wrapping_add(1));
        let b0 = (*b).fastforward_buf_to_lnum(start_b.wrapping_add(1));
        let decisions = crate::linematch::linematch_nbuffers(&[a0, b0], &[count_a, count_b], white);
        let lua = LuaStack::from_raw(state);
        for hunk in group_linematch_decisions(start_a, count_a, start_b, count_b, &decisions) {
            push_hunk(
                lua,
                hunk.start_a as c_long,
                hunk.count_a as c_long,
                hunk.start_b as c_long,
                hunk.count_b as c_long,
            );
        }
    }
}
unsafe extern "C-unwind" fn write_callback(
    private: *mut c_void,
    segments: *mut File,
    count: i32,
) -> i32 {
    // SAFETY: `private` points to stack-owned `Write` with a live `luaL_Buffer`, and `segments` has `count` entries.
    unsafe {
        let w = &*private.cast::<Write>();
        let buffer = w.buffer;
        let chunk = w.chunk;
        for i in 0..count {
            let segment = &*segments.add(i as usize);
            let mut total = 0i32;
            while total < segment.size {
                let copy = ((segment.size - total) as usize).min(chunk);
                let output = crate::ffi::luajit::luaL_prepbuffer(buffer.cast());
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
        if p.linematch > 0 && ca >= 0 && cb >= 0 && i64::from(ca) + i64::from(cb) <= p.linematch {
            reovim_xdiff_linematch(p.state, p.a, p.b, a, ca, b, cb, p.ignore_white);
        } else {
            push_hunk(
                LuaStack::from_raw(p.state),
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
            crate::api::incoming::reovim_api_indirect_reovim_xdiff_hunk_error(
                p.error,
                lua_tolstring(state, -1, ptr::null_mut()),
            );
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
fn read_diff_string(lua: LuaStack, index: i32) -> File {
    if lua.type_at(index) != STRING {
        lua.arg_error(index, c"expected string");
    }
    let bytes = lua.bytes_at(index);
    if bytes.len() > i32::MAX as usize {
        lua.arg_error(index, c"string too long");
    }
    File {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len() as i32,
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
) -> i32 {
    unsafe {
        let mut options: Options = core::mem::zeroed();
        let mut option_error = ptr::null_mut();
        reovim_lua_pop_keydict(
            state,
            ptr::addr_of_mut!(options).cast(),
            KeyDict_xdl_diff_get_field,
            &mut option_error,
            ptr::null_mut(),
            error,
        );
        let has = |index: u32| options.set & (1u64 << index) != 0;
        let mut mode = 0;
        'select: {
            let mut indices = false;
            if has(5) {
                let bytes = if options.result.data.is_null() {
                    b""
                } else {
                    CStr::from_ptr(options.result.data.cast()).to_bytes()
                };
                match DiffResultType::parse(bytes) {
                    Some(DiffResultType::Unified) => {}
                    Some(DiffResultType::Indices) => indices = true,
                    None => {
                        crate::api::incoming::reovim_api_indirect_reovim_xdiff_error(
                            error,
                            1,
                            c"not a valid result_type".as_ptr().cast(),
                        );
                        break 'select;
                    }
                }
            }
            if has(3) {
                let bytes = if options.algorithm.data.is_null() {
                    b""
                } else {
                    CStr::from_ptr(options.algorithm.data.cast()).to_bytes()
                };
                let Some(algorithm) = DiffAlgorithm::parse(bytes) else {
                    crate::api::incoming::reovim_api_indirect_reovim_xdiff_error(
                        error,
                        1,
                        c"not a valid algorithm".as_ptr().cast(),
                    );
                    break 'select;
                };
                (*parameters).flags |= algorithm.xdiff_flag();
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
                        crate::api::incoming::reovim_api_indirect_reovim_xdiff_error(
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
                super::executor::retired::nlua_pushref(state, options.on_hunk);
                if lua_type(state, -1) != 6 {
                    crate::api::incoming::reovim_api_indirect_reovim_xdiff_error(
                        error,
                        1,
                        c"on_hunk is not a function".as_ptr().cast(),
                    );
                }
            } else if indices {
                mode = 2;
            }
        }
        crate::api::incoming::reovim_api_direct_api_free_string(options.result);
        crate::api::incoming::reovim_api_direct_api_free_string(options.algorithm);
        api_free_luaref(options.on_hunk);
        mode
    }
}
/// # Safety
/// Native allocates buffer storage; all Rust locals are POD across possible Lua errors.
pub unsafe extern "C-unwind" fn reovim_xdiff_diff(state: *mut State, buffer: *mut c_void) -> i32 {
    unsafe {
        if lua_gettop(state) < 2 {
            return luaL_error(state, c"Expected at least 2 arguments".as_ptr().cast());
        }
        let lua = LuaStack::from_raw(state);
        let mut a = read_diff_string(lua, 1);
        let mut b = read_diff_string(lua, 2);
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
                // Fast path for empty `{}` or `{ result_type = "indices" | "unified" }` without
                // `nlua_pop_keydict` or heap string allocation/free.
                let mut fast_done = false;
                let mut fast_mode = 0i32;
                let mut saw_any = false;
                let mut fast_ok = true;
                crate::ffi::luajit::lua_pushnil(state);
                while crate::ffi::luajit::lua_next(state, 3) != 0 {
                    if saw_any {
                        fast_ok = false;
                        break;
                    }
                    saw_any = true;
                    if lua_type(state, -2) == 4 && lua_type(state, -1) == 4 {
                        let mut klen = 0usize;
                        let kptr = lua_tolstring(state, -2, &mut klen);
                        let mut vlen = 0usize;
                        let vptr = lua_tolstring(state, -1, &mut vlen);
                        if core::slice::from_raw_parts(kptr, klen) == b"result_type" {
                            match core::slice::from_raw_parts(vptr, vlen) {
                                b"indices" => fast_mode = 2,
                                b"unified" => fast_mode = 0,
                                _ => {
                                    fast_ok = false;
                                    break;
                                }
                            }
                        } else {
                            fast_ok = false;
                            break;
                        }
                    } else {
                        fast_ok = false;
                        break;
                    }
                    lua_settop(state, -2);
                }
                lua_settop(state, 3);
                if fast_ok {
                    mode = fast_mode;
                    fast_done = true;
                }
                if !fast_done {
                    mode = reovim_xdiff_options(
                        state,
                        &mut configuration,
                        &mut parameters,
                        &mut linematch,
                        &mut error,
                    );
                    if error.kind != -1 {
                        break 'diff;
                    }
                }
            }
            let mut write = Write {
                buffer: buffer.cast(),
                chunk: LUAL_BUFFERSIZE,
            };
            let mut hunk = Hunk {
                state,
                error: &mut error,
                a: &mut a,
                b: &mut b,
                linematch,
                ignore_white: parameters.flags & 2 != 0,
            };
            match mode {
                0 => {
                    crate::ffi::luajit::luaL_buffinit(state.cast(), buffer.cast());
                    emit.private = ptr::addr_of_mut!(write).cast();
                    emit.out_line = Some(write_callback);
                }
                1 => {
                    configuration.hunk = Some(reovim_xdiff_on_hunk);
                    emit.private = ptr::addr_of_mut!(hunk).cast();
                }
                _ => {
                    configuration.hunk = Some(reovim_xdiff_locations);
                    emit.private = ptr::addr_of_mut!(hunk).cast();
                    lua_createtable(state, 0, 0);
                }
            }
            if xdl_diff(&mut a, &mut b, &parameters, &configuration, &mut emit) == -1
                && error.kind == -1
            {
                crate::api::incoming::reovim_api_indirect_reovim_xdiff_error(
                    &mut error,
                    0,
                    c"diff operation failed".as_ptr().cast(),
                );
            }
        }
        if error.kind != -1 {
            luaL_where(state, 1);
            lua_pushstring(state, error.message);
            crate::api::incoming::reovim_api_direct_api_clear_error(&mut error);
            lua_concat(state, 2);
            lua_error(state)
        } else if mode == 0 {
            crate::ffi::luajit::luaL_pushresult(buffer.cast());
            1
        } else if mode == 2 {
            1
        } else {
            0
        }
    }
}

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

#[allow(non_snake_case)]
unsafe extern "C-unwind" fn KeyDict_xdl_diff_get_field(
    str_: *const u8,
    len: usize,
) -> *mut KeyField {
    unsafe { crate::api::dispatch_retired::KeyDict_xdl_diff_get_field(str_, len).cast() }
}

/// # Safety
/// Retains Neovim's `nlua_xdl_diff` C entry point contract.
pub unsafe extern "C-unwind" fn entry_nlua_xdl_diff(state: *mut State) -> i32 {
    let mut buffer = core::mem::MaybeUninit::<LuaLBufferStorage>::uninit();
    // SAFETY: Caller supplies a live `lua_State*` and stack-owned `LuaLBufferStorage`.
    unsafe { reovim_xdiff_diff(state, buffer.as_mut_ptr().cast()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_hunk_coords_adjusts_nonempty_ranges_to_1_based() {
        assert_eq!(normalize_hunk_coords(0, 0, 0, 0), [0, 0, 0, 0]);
        assert_eq!(normalize_hunk_coords(0, 2, 0, 0), [1, 2, 0, 0]);
        assert_eq!(normalize_hunk_coords(3, 0, 5, 4), [3, 0, 6, 4]);
        assert_eq!(normalize_hunk_coords(10, 1, 20, 3), [11, 1, 21, 3]);
    }
}
