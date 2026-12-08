//! Lua diff option selection and hunk emission retain the external diff engine.
use super::*;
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
    // SAFETY: `private` points to stack-owned `Vec<u8>`, and `segments` has `count` entries.
    unsafe {
        let out = &mut *private.cast::<Vec<u8>>();
        for i in 0..count {
            let segment = &*segments.add(i as usize);
            if segment.size > 0 && !segment.data.is_null() {
                let bytes = core::slice::from_raw_parts(segment.data, segment.size as usize);
                if out.try_reserve(bytes.len()).is_err() {
                    return -1;
                }
                out.extend_from_slice(bytes);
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
    if ca > 0 {
        a = a.wrapping_add(1);
    }
    if cb > 0 {
        b = b.wrapping_add(1);
    }
    // SAFETY: `private` points to stack-owned `Hunk` with a live Lua state and `ApiError`.
    unsafe {
        let p = &*private.cast::<Hunk>();
        let lua = LuaStack::from_raw(p.state);
        let top = lua.get_top();
        lua.push_value(top);
        for n in [a, ca, b, cb] {
            lua.push_integer(n as isize);
        }
        if lua.pcall(4, 1, 0) != 0 {
            let err_ptr = if lua.is_string(-1) {
                lua.bytes_at(-1).as_ptr()
            } else {
                ptr::null()
            };
            crate::api::incoming::reovim_api_indirect_reovim_xdiff_hunk_error(p.error, err_ptr);
            return -1;
        }
        let result = if lua.is_number(-1) {
            lua.to_number(-1) as i32
        } else {
            0
        };
        lua.pop(1);
        lua.set_top(top);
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
/// Fast path for empty `{}` or `{ result_type = "indices" | "unified" }` without
/// `nlua_pop_keydict` or heap string allocation/free.
fn try_fast_diff_mode(lua: LuaStack) -> Option<i32> {
    let mut fast_mode = 0i32;
    let mut saw_any = false;
    let mut fast_ok = true;
    lua.push_nil();
    while lua.next(3) {
        if saw_any {
            fast_ok = false;
            break;
        }
        saw_any = true;
        if lua.type_at(-2) == STRING && lua.type_at(-1) == STRING {
            if lua.bytes_at(-2) == b"result_type" {
                match DiffResultType::parse(lua.bytes_at(-1)) {
                    Some(DiffResultType::Indices) => fast_mode = 2,
                    Some(DiffResultType::Unified) => fast_mode = 0,
                    None => {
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
        lua.pop(1);
    }
    lua.set_top(3);
    fast_ok.then_some(fast_mode)
}

/// Safe Lua entry point for `vim.diff(a, b, opts?)`, replacing `nlua_xdl_diff`.
pub extern "C-unwind" fn entry_nlua_xdl_diff(lua: LuaStack) -> i32 {
    if lua.get_top() < 2 {
        lua.raise_error("Expected at least 2 arguments");
    }
    let mut a = read_diff_string(lua, 1);
    let mut b = read_diff_string(lua, 2);
    let fast_mode = if lua.get_top() == 3 {
        if lua.type_at(3) != TABLE {
            return lua.arg_error(3, c"expected table");
        }
        try_fast_diff_mode(lua)
    } else {
        Some(0)
    };

    let mut error = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    let mut mode = fast_mode.unwrap_or(0);

    let err_pushed = {
        let mut out: Vec<u8> = Vec::new();
        // SAFETY: `a`, `b`, `error`, and `out` stay live for the entire synchronous `xdl_diff` call;
        // `out` is dropped before any `lua_error` longjmp below.
        let failed = unsafe {
            let state = lua.as_ptr();
            let mut configuration: Configuration = core::mem::zeroed();
            let mut parameters: Parameters = core::mem::zeroed();
            let mut emit: Emit = core::mem::zeroed();
            let mut linematch = 0;
            'diff: {
                if fast_mode.is_none() {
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
                        emit.private = ptr::addr_of_mut!(out).cast();
                        emit.out_line = Some(write_callback);
                    }
                    1 => {
                        configuration.hunk = Some(reovim_xdiff_on_hunk);
                        emit.private = ptr::addr_of_mut!(hunk).cast();
                    }
                    _ => {
                        configuration.hunk = Some(reovim_xdiff_locations);
                        emit.private = ptr::addr_of_mut!(hunk).cast();
                        lua.create_table(0, 0);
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
                let msg = if error.message.is_null() {
                    String::new()
                } else {
                    core::ffi::CStr::from_ptr(error.message.cast())
                        .to_string_lossy()
                        .into_owned()
                };
                crate::api::incoming::reovim_api_direct_api_clear_error(&mut error);
                Some(msg)
            } else {
                None
            }
        };
        if failed.is_none() && mode == 0 {
            lua.push_bytes(&out);
        }
        failed
    };

    if let Some(msg) = err_pushed {
        // `out` has already been dropped; safe to raise Lua error via longjmp.
        lua.raise_error(&msg);
    }
    match mode {
        0 | 2 => 1,
        _ => 0,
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

#[allow(non_snake_case)]
unsafe extern "C-unwind" fn KeyDict_xdl_diff_get_field(
    str_: *const u8,
    len: usize,
) -> *mut KeyField {
    // SAFETY: Forwarded to generated `KeyDict_xdl_diff_get_field` with ABI-identical `KeyField` layout.
    unsafe { crate::api::dispatch_retired::KeyDict_xdl_diff_get_field(str_, len).cast() }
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
