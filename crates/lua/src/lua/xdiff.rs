//! Pure Safe Rust `vim.diff` option parsing and hunk/unified diff emission via `xdiff`.
use super::*;
use crate::linematch::File;
use core::ffi::c_long;
use reovim_state::diff_engine::{Configuration, Emit, Parameters};

#[allow(dead_code)]
#[repr(C)]
pub struct Hunk {
    state: *mut State,
    error: *mut ApiError,
    a: *mut File,
    b: *mut File,
    linematch: i64,
    ignore_white: bool,
}

#[allow(dead_code)]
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

/// Pure Safe Rust mapping from `vim.diff` boolean option key to xdiff parameter bitmask.
pub fn parse_diff_flag_key(key: &[u8]) -> Option<u64> {
    match key {
        b"ignore_whitespace" => Some(1 << 1),
        b"ignore_whitespace_change" => Some(1 << 2),
        b"ignore_whitespace_change_at_eol" => Some(1 << 3),
        b"ignore_cr_at_eol" => Some(1 << 4),
        b"ignore_blank_lines" => Some(1 << 7),
        b"indent_heuristic" => Some(1 << 23),
        _ => None,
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

/// Output mode selected by `vim.diff` options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiffMode {
    Unified,
    OnHunk,
    Indices,
}

#[derive(Debug, Clone, Copy)]
struct ParsedDiffOptions {
    mode: DiffMode,
    flags: u64,
    ctxlen: isize,
    interhunkctxlen: isize,
    linematch: i64,
}

impl Default for ParsedDiffOptions {
    fn default() -> Self {
        Self {
            mode: DiffMode::Unified,
            flags: 0,
            ctxlen: 0,
            interhunkctxlen: 0,
            linematch: 0,
        }
    }
}

fn read_diff_bytes(lua: &LuaStack, index: i32) -> &[u8] {
    if lua.type_at(index) != STRING {
        lua.arg_error(index, c"expected string");
    }
    let bytes = lua.bytes_at(index);
    if bytes.len() > i32::MAX as usize {
        lua.arg_error(index, c"string too long");
    }
    bytes
}

fn conv_err_bytes(err: ConvError) -> Vec<u8> {
    err.as_validation_cstr()
        .map_or(&b"invalid option"[..], |(_, msg)| msg.to_bytes())
        .to_vec()
}

/// The text of the string at the top of the stack up to its first NUL, or `None` for another type.
fn option_name(lua: &LuaStack) -> Option<&[u8]> {
    if lua.type_at(-1) != STRING {
        return None;
    }
    lua.bytes_at(-1).split(|byte| *byte == 0).next()
}

/// Pure Safe Rust parser for the `vim.diff(a, b, opts)` options table at `opts_idx`.
///
/// Reading stops at the first value of a wrong type, in table order. The options read by then are
/// checked in a fixed order, and what that finds is reported before the type error.
fn parse_diff_options(lua: LuaStack, opts_idx: i32) -> Result<ParsedDiffOptions, Vec<u8>> {
    let mut opts = ParsedDiffOptions::default();
    // The outer `None` stands for an option that is not given, the inner one for a wrong value.
    let mut result_type: Option<Option<DiffResultType>> = None;
    let mut algorithm: Option<Option<DiffAlgorithm>> = None;
    let mut linematch: Option<Option<i64>> = None;
    let mut on_hunk_is_function: Option<bool> = None;

    lua.push_nil();
    let read: Result<(), Vec<u8>> = (|| {
        while lua.next(opts_idx) {
            if lua.type_at(-2) != STRING {
                return Err([b"invalid key: ", lua.bytes_at(-2)].concat());
            }
            let key = lua.bytes_at(-2);
            match key {
                b"result_type" => {
                    let name = option_name(&lua);
                    result_type = Some(name.and_then(DiffResultType::parse));
                    name.ok_or(ConvError::ExpectedString)
                        .map_err(conv_err_bytes)?;
                }
                b"algorithm" => {
                    let name = option_name(&lua);
                    algorithm = Some(name.and_then(DiffAlgorithm::parse));
                    name.ok_or(ConvError::ExpectedString)
                        .map_err(conv_err_bytes)?;
                }
                b"ctxlen" => {
                    opts.ctxlen = read_integer_at(lua, -1).map_err(conv_err_bytes)? as isize;
                }
                b"interhunkctxlen" => {
                    opts.interhunkctxlen =
                        read_integer_at(lua, -1).map_err(conv_err_bytes)? as isize;
                }
                b"linematch" => {
                    linematch = Some(match lua.type_at(-1) {
                        BOOLEAN if lua.to_bool(-1) => Some(i64::MAX),
                        BOOLEAN => Some(0),
                        NUMBER => lua_number_to_i64(lua.to_number(-1)),
                        _ => None,
                    });
                }
                b"on_hunk" => on_hunk_is_function = Some(lua.type_at(-1) == FUNCTION),
                other => {
                    let Some(flag) = parse_diff_flag_key(other) else {
                        return Err([b"invalid key: ", other].concat());
                    };
                    if read_boolean_at(lua, -1).map_err(conv_err_bytes)? {
                        opts.flags |= flag;
                    }
                }
            }
            lua.pop(1);
        }
        Ok(())
    })();
    lua.set_top(opts_idx);

    match result_type {
        Some(None) => return Err(b"not a valid result_type".to_vec()),
        Some(Some(DiffResultType::Indices)) => opts.mode = DiffMode::Indices,
        Some(Some(DiffResultType::Unified)) | None => {}
    }
    match algorithm {
        Some(None) => return Err(b"not a valid algorithm".to_vec()),
        Some(Some(algorithm)) => opts.flags |= algorithm.xdiff_flag(),
        None => {}
    }
    match linematch {
        Some(None) => return Err(b"linematch must be a boolean or integer".to_vec()),
        Some(Some(size)) => opts.linematch = size,
        None => {}
    }
    match on_hunk_is_function {
        Some(false) => return Err(b"on_hunk is not a function".to_vec()),
        Some(true) => opts.mode = DiffMode::OnHunk,
        None => {}
    }
    read?;
    Ok(opts)
}

fn push_linematch_hunks(
    lua: LuaStack,
    a_bytes: &[u8],
    b_bytes: &[u8],
    span: HunkSpan,
    ignore_white: bool,
) {
    let a_file = File {
        data: a_bytes.as_ptr().cast_mut(),
        size: a_bytes.len() as i32,
    };
    let b_file = File {
        data: b_bytes.as_ptr().cast_mut(),
        size: b_bytes.len() as i32,
    };
    // SAFETY: `a_file` and `b_file` borrow valid live byte slices for the synchronous linematch call.
    let decisions = unsafe {
        let a0 = a_file.fastforward_buf_to_lnum(span.start_a.wrapping_add(1));
        let b0 = b_file.fastforward_buf_to_lnum(span.start_b.wrapping_add(1));
        crate::linematch::linematch_nbuffers(&[a0, b0], &[span.count_a, span.count_b], ignore_white)
    };
    for hunk in group_linematch_decisions(
        span.start_a,
        span.count_a,
        span.start_b,
        span.count_b,
        &decisions,
    ) {
        push_hunk(
            lua,
            hunk.start_a as c_long,
            hunk.count_a as c_long,
            hunk.start_b as c_long,
            hunk.count_b as c_long,
        );
    }
}

/// Safe Lua entry point for `vim.diff(a, b, opts?)`, replacing `nlua_xdl_diff`.
pub extern "C-unwind" fn entry_nlua_xdl_diff(lua: LuaStack) -> i32 {
    if lua.get_top() < 2 {
        lua.raise_error("Expected at least 2 arguments");
    }
    let lua_a = lua;
    let lua_b = lua;
    let a_bytes = read_diff_bytes(&lua_a, 1);
    let b_bytes = read_diff_bytes(&lua_b, 2);

    let opts = if lua.get_top() == 3 {
        if lua.type_at(3) != TABLE {
            return lua.arg_error(3, c"expected table");
        }
        match parse_diff_options(lua, 3) {
            Ok(opts) => opts,
            Err(msg) => lua.raise_error(&msg),
        }
    } else {
        ParsedDiffOptions::default()
    };

    let params = ::xdiff::Params {
        flags: opts.flags,
        anchors: &[],
    };
    let cfg = ::xdiff::EmitConfig {
        ctxlen: opts.ctxlen,
        interhunkctxlen: opts.interhunkctxlen,
        flags: 0,
    };

    let err_msg: Option<Vec<u8>> = match opts.mode {
        DiffMode::Unified => {
            let mut out: Vec<u8> = Vec::new();
            let diff_res = ::xdiff::diff_unified(a_bytes, b_bytes, &params, &cfg, |segs| {
                for seg in segs {
                    if reovim_base::allocation::fallible(|| out.try_reserve(seg.len())).is_err() {
                        return -1;
                    }
                    out.extend_from_slice(seg);
                }
                0
            });
            match diff_res {
                Ok(()) => {
                    lua.push_bytes(&out);
                    None
                }
                Err(_) => Some(b"diff operation failed".to_vec()),
            }
        }
        DiffMode::OnHunk => {
            lua.get_field(3, c"on_hunk");
            let cb_slot = lua.get_top();
            let mut cb_err: Option<Vec<u8>> = None;
            let diff_res = ::xdiff::diff_hunks(a_bytes, b_bytes, &params, &cfg, |a, ca, b, cb| {
                let coords =
                    normalize_hunk_coords(a as c_long, ca as c_long, b as c_long, cb as c_long);
                lua.push_value(cb_slot);
                for n in coords {
                    lua.push_integer(n as isize);
                }
                if lua.pcall(4, 1, 0) != 0 {
                    let text = if lua.is_string(-1) {
                        lua.bytes_at(-1)
                    } else {
                        &[]
                    };
                    cb_err = Some([b"on_hunk: ", text].concat());
                    lua.set_top(cb_slot);
                    return -1;
                }
                let result = if lua.is_number(-1) {
                    lua.to_number(-1) as i32
                } else {
                    0
                };
                lua.set_top(cb_slot);
                result
            });
            lua.pop(1);
            if cb_err.is_some() {
                cb_err
            } else if diff_res.is_err() {
                Some(b"diff operation failed".to_vec())
            } else {
                None
            }
        }
        DiffMode::Indices => {
            lua.create_table(0, 0);
            let ignore_white = (opts.flags & (1 << 1)) != 0;
            let diff_res = ::xdiff::diff_hunks(a_bytes, b_bytes, &params, &cfg, |a, ca, b, cb| {
                if opts.linematch > 0
                    && ca >= 0
                    && cb >= 0
                    && i64::from(ca) + i64::from(cb) <= opts.linematch
                {
                    push_linematch_hunks(
                        lua,
                        a_bytes,
                        b_bytes,
                        HunkSpan {
                            start_a: a,
                            count_a: ca,
                            start_b: b,
                            count_b: cb,
                        },
                        ignore_white,
                    );
                } else {
                    push_hunk(lua, a as c_long, ca as c_long, b as c_long, cb as c_long);
                }
                0
            });
            if diff_res.is_err() {
                Some(b"diff operation failed".to_vec())
            } else {
                None
            }
        }
    };

    if let Some(msg) = err_msg {
        lua.raise_error(&msg);
    }
    match opts.mode {
        DiffMode::Unified | DiffMode::Indices => 1,
        DiffMode::OnHunk => 0,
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

    #[test]
    fn parse_diff_options_helpers_map_all_modes_algorithms_and_flags() {
        assert_eq!(
            DiffResultType::parse(b"unified"),
            Some(DiffResultType::Unified)
        );
        assert_eq!(
            DiffResultType::parse(b"indices"),
            Some(DiffResultType::Indices)
        );
        assert_eq!(DiffResultType::parse(b"bogus"), None);

        assert_eq!(
            DiffAlgorithm::parse(b"myers").map(DiffAlgorithm::xdiff_flag),
            Some(0)
        );
        assert_eq!(
            DiffAlgorithm::parse(b"minimal").map(DiffAlgorithm::xdiff_flag),
            Some(1)
        );
        assert_eq!(
            DiffAlgorithm::parse(b"patience").map(DiffAlgorithm::xdiff_flag),
            Some(1 << 14)
        );
        assert_eq!(
            DiffAlgorithm::parse(b"histogram").map(DiffAlgorithm::xdiff_flag),
            Some(1 << 15)
        );
        assert_eq!(DiffAlgorithm::parse(b"unknown"), None);

        assert_eq!(parse_diff_flag_key(b"ignore_whitespace"), Some(1 << 1));
        assert_eq!(
            parse_diff_flag_key(b"ignore_whitespace_change"),
            Some(1 << 2)
        );
        assert_eq!(
            parse_diff_flag_key(b"ignore_whitespace_change_at_eol"),
            Some(1 << 3)
        );
        assert_eq!(parse_diff_flag_key(b"ignore_cr_at_eol"), Some(1 << 4));
        assert_eq!(parse_diff_flag_key(b"ignore_blank_lines"), Some(1 << 7));
        assert_eq!(parse_diff_flag_key(b"indent_heuristic"), Some(1 << 23));
        assert_eq!(parse_diff_flag_key(b"bogus"), None);
    }

    #[test]
    fn safe_xdiff_unified_and_hunks_round_trip() {
        let params = ::xdiff::Params {
            flags: DiffAlgorithm::Histogram.xdiff_flag(),
            anchors: &[],
        };
        let cfg = ::xdiff::EmitConfig {
            ctxlen: 0,
            interhunkctxlen: 0,
            flags: 0,
        };
        let mut unified = Vec::new();
        ::xdiff::diff_unified(b"a\nb\n", b"a\nc\n", &params, &cfg, |segs| {
            for seg in segs {
                unified.extend_from_slice(seg);
            }
            0
        })
        .expect("unified diff succeeds");
        assert!(String::from_utf8_lossy(&unified).contains("-b\n+c\n"));

        let mut hunks = Vec::new();
        ::xdiff::diff_hunks(b"a\nb\n", b"a\nc\n", &params, &cfg, |a, ca, b, cb| {
            hunks.push(normalize_hunk_coords(
                a as c_long,
                ca as c_long,
                b as c_long,
                cb as c_long,
            ));
            0
        })
        .expect("hunk diff succeeds");
        assert_eq!(hunks, vec![[2, 1, 2, 1]]);
    }
}
