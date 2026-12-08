//! Script debugger state and backtrace control retain Native message ordering.
//!
//! Breakpoint and profiling tables are owned Safe Rust `Vec<BreakpointEntry>` collections with
//! RAII `Drop` guards for compiled regex programs, cached expression values, and C-allocated
//! strings. `unsafe` is isolated strictly to the outermost FFI boundary.
#![allow(dead_code)]
use super::*;
use core::ffi::CStr;
use retired::DebugMsg;
use std::ffi::CString;
use userfunc::ExCommand;
pub mod retired;

/// ABI layout sentinel for legacy `struct debuggy` (verified by `evaluator_final_layout.json`).
#[repr(C)]
pub struct Entry {
    number: i32,
    kind: i32,
    name: *mut u8,
    program: *mut u8,
    line: i32,
    force: i32,
    value: *mut Value,
    level: i32,
}

/// Breakpoint/profile target kind (replaces C magic integers `1`/`2`/`3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Func,
    File,
    Expr,
}

impl BreakKind {
    pub(super) const fn label_cstr(self) -> &'static CStr {
        match self {
            Self::Func => c"func",
            Self::File => c"file",
            Self::Expr => c"expr",
        }
    }
}

/// Which thread-local table an operation targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BreakTable {
    Breakpoints,
    Profiling,
}

/// RAII owner of a `vim_regcomp`-allocated regex program; frees via `vim_regfree` on drop.
pub(super) struct OwnedRegProg(*mut u8);

impl OwnedRegProg {
    pub(super) fn from_raw(ptr: *mut u8) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }

    fn as_ptr_mut(&mut self) -> *mut *mut u8 {
        &raw mut self.0
    }
}

impl Drop for OwnedRegProg {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `vim_regcomp` and is uniquely owned by `self`.
            unsafe { retired::vim_regfree(self.0.cast()) };
            self.0 = ptr::null_mut();
        }
    }
}

/// RAII owner of a heap-allocated Vimscript `Value`; frees via `reovim_tv_free` on drop.
pub(super) struct OwnedTv(*mut Value);

impl OwnedTv {
    fn from_raw(ptr: *mut Value) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }

    fn as_ptr(&self) -> *mut Value {
        self.0
    }
}

impl Drop for OwnedTv {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `reovim_eval_expr_ext` and is uniquely owned by `self`.
            unsafe { crate::value::reovim_tv_free(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

/// RAII owner of an `xmalloc`-allocated NUL-terminated C string; frees via `xfree` on drop.
pub(super) struct OwnedCStr(*mut u8);

impl OwnedCStr {
    pub(super) fn from_raw(ptr: *mut u8) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }

    pub(super) fn as_ptr(&self) -> *const u8 {
        self.0.cast_const()
    }

    pub(super) fn as_cstr(&self) -> &CStr {
        // SAFETY: `self.0` is a non-null, NUL-terminated C string owned by `self`.
        unsafe { CStr::from_ptr(self.0.cast()) }
    }

    pub(super) fn as_bytes(&self) -> &[u8] {
        self.as_cstr().to_bytes()
    }
}

impl Drop for OwnedCStr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `xmalloc` and is uniquely owned by `self`.
            unsafe { crate::allocation::xfree(self.0.cast()) };
            self.0 = ptr::null_mut();
        }
    }
}

/// Pure Safe Rust metadata identifying a breakpoint or profiling rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BreakKey {
    pub(super) number: i32,
    pub(super) kind: BreakKind,
    pub(super) name: CString,
    pub(super) line: i32,
}

/// Owned breakpoint or profiling rule stored in `BREAKPOINTS` / `PROFILING`.
pub(super) struct BreakpointEntry {
    pub(super) key: BreakKey,
    pub(super) program: Option<OwnedRegProg>,
    pub(super) force: bool,
    pub(super) value: Option<OwnedTv>,
}

// {K_SPECIAL, KS_EXTRA, KE_SNR}
const SNR: [u8; 3] = [128, 253, 82];
// {CMD_profile, CMD_profdel, CMD_breakdel}
const CMD_PROFILE: i32 = 332;
const CMD_PROFDEL: i32 = 333;
const CMD_BREAKDEL: i32 = 36;
// MODE_NORMAL, UPD_NOT_VALID, DOCMD_VERBOSE | DOCMD_EXCRESET
const MODE_NORMAL: i32 = 1;
const UPD_NOT_VALID: i32 = 40;
const DOCMD_FLAGS: i32 = 17;

/// Pure Safe Rust count of `".."` frame separators in a Vimscript stack name.
#[inline]
pub fn count_backtrace_frames(mut bytes: &[u8]) -> i32 {
    let mut count: i32 = 0;
    while let Some(pos) = bytes.windows(2).position(|w| w == b"..") {
        count = count.wrapping_add(1);
        bytes = &bytes[pos + 2..];
    }
    count
}

/// Pure Safe Rust splitter for a Vimscript stack name on `".."` frame separators.
pub fn split_backtrace_frames(mut bytes: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    loop {
        match bytes.windows(2).position(|w| w == b"..") {
            Some(pos) => {
                frames.push(&bytes[..pos]);
                bytes = &bytes[pos + 2..];
            }
            None => {
                frames.push(bytes);
                return frames;
            }
        }
    }
}

/// # Safety
/// Text is NULL or NUL-terminated.
pub unsafe extern "C" fn reovim_debug_max_backtrace(text: *mut u8) -> i32 {
    if text.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees `text` is a valid NUL-terminated C string.
    let bytes = unsafe { CStr::from_ptr(text.cast()) }.to_bytes();
    count_backtrace_frames(bytes)
}

fn check_backtrace_level() {
    if reovim_base::editor_globals::debug_backtrace_level() < 0 {
        reovim_base::editor_globals::set_debug_backtrace_level(0);
        retired::emit_message(DebugMsg::FrameIsZero);
        return;
    }
    let stack_name = retired::stack_name();
    let maximum = stack_name
        .as_ref()
        .map_or(0, |s| count_backtrace_frames(s.as_bytes()));
    if reovim_base::editor_globals::debug_backtrace_level() > maximum {
        reovim_base::editor_globals::set_debug_backtrace_level(maximum);
        retired::emit_message(DebugMsg::FrameAtHighest(maximum));
    }
}

/// Pure Safe Rust debugger backtrace level update (`+N` or negative adjusts relative to `current`).
#[inline]
pub fn next_backtrace_level(current: i32, arg: &[u8]) -> i32 {
    let level = super::features::parse_c_atoi_bytes(arg);
    if arg.first() == Some(&b'+') || level < 0 {
        current.wrapping_add(level)
    } else {
        level
    }
}

fn set_backtrace_level(arg: &[u8]) {
    reovim_base::editor_globals::set_debug_backtrace_level(next_backtrace_level(
        reovim_base::editor_globals::debug_backtrace_level(),
        arg,
    ));
    check_backtrace_level();
}

fn show_backtrace(command: &CStr) {
    if let Some(stack_name) = retired::stack_name() {
        let frames = split_backtrace_frames(stack_name.as_bytes());
        let maximum = (frames.len().saturating_sub(1)) as i32;
        let active_idx = maximum.wrapping_sub(reovim_base::editor_globals::debug_backtrace_level());
        for (idx, frame) in frames.into_iter().enumerate() {
            if retired::got_int_get() {
                break;
            }
            let Ok(cframe) = CString::new(frame) else {
                continue;
            };
            let index = idx as i32;
            let level = maximum.wrapping_sub(index);
            let msg = if index == active_idx {
                DebugMsg::ActiveFrame {
                    level,
                    text: &cframe,
                }
            } else {
                DebugMsg::InactiveFrame {
                    level,
                    text: &cframe,
                }
            };
            retired::emit_message(msg);
        }
    }
    emit_source_message(command);
}

fn emit_source_message(command: &CStr) {
    let line = retired::source_line();
    if line != 0 {
        retired::emit_message(DebugMsg::SourceLine { line, cmd: command });
    } else {
        retired::emit_message(DebugMsg::SourceCmd { cmd: command });
    }
}

/// # Safety
/// Ex command storage and execution retain the Native nesting state.
pub(crate) unsafe fn reovim_debug_command(command: *mut ExCommand) {
    let saved = reovim_base::editor_globals::debug_break_level();
    reovim_base::editor_globals::set_debug_break_level(9999);
    // SAFETY: `command` is a live `ExCommand` with a valid NUL-terminated `arg` pointer.
    unsafe { retired::do_cmdline_cmd((*command).arg.cast()) };
    reovim_base::editor_globals::set_debug_break_level(saved);
}

/// # Safety
/// Ex address fields match Native exarg_T.
pub(crate) unsafe fn reovim_debug_greedy(command: *const ExCommand) {
    // SAFETY: `command` is a live `ExCommand` pointer.
    let greedy = unsafe { (*command).address_count == 0 || (*command).lastline != 0 };
    retired::debug_greedy_set(greedy);
}

fn update_expr_breakpoint_flag() {
    let has_expr = retired::with_table(BreakTable::Breakpoints, |entries| {
        entries.iter().any(|e| e.key.kind == BreakKind::Expr)
    });
    retired::has_expr_breakpoint_set(has_expr);
}

fn eval_debug_expr(expr: &CStr) -> Option<OwnedTv> {
    reovim_base::editor_globals::add_emsg_off(1);
    // SAFETY: `expr` is a valid NUL-terminated Vimscript expression evaluated on the main thread.
    let raw = unsafe {
        parser::reovim_eval_expr_ext(expr.as_ptr().cast_mut().cast(), ptr::null_mut(), false)
    };
    reovim_base::editor_globals::add_emsg_off(-1);
    OwnedTv::from_raw(raw)
}

fn tv_to_owned_cstr(tv: Option<&OwnedTv>) -> Option<OwnedCStr> {
    let ptr = tv.map_or(ptr::null_mut(), OwnedTv::as_ptr);
    // SAFETY: `ptr` is null or a live `Value*`; `reovim_typval_tostring` returns an `xmalloc` string or null.
    OwnedCStr::from_raw(unsafe { parser::reovim_typval_tostring(ptr, true) })
}

/// # Safety
/// Breakpoint name remains borrowed until the Native command consumes it.
pub(crate) unsafe fn reovim_debug_breakpoint(name: *mut u8, line: i32) {
    retired::debug_breakpoint_name_set(name);
    retired::debug_breakpoint_lnum_set(line);
}

/// # Safety
/// Ex command fields and breakpoint state match Native storage, including reentrant debug entry.
pub(crate) unsafe fn reovim_debug_check_breakpoint(command: *mut ExCommand) {
    retired::debug_skipped_set(false);
    let name = retired::debug_breakpoint_name_get();
    // SAFETY: `command` is a live `ExCommand*`; `name` (if non-null) is a valid NUL-terminated C string.
    unsafe {
        if !name.is_null() {
            if (*command).skip == 0 {
                let cstr = CStr::from_ptr(name.cast());
                let (prefix, suffix) = if cstr.to_bytes().starts_with(&SNR) {
                    (c"<SNR>", CStr::from_ptr(name.add(3).cast()))
                } else {
                    (c"", cstr)
                };
                retired::emit_message(DebugMsg::BreakpointHit {
                    line: retired::debug_breakpoint_lnum_get(),
                    prefix,
                    name: suffix,
                });
                retired::debug_breakpoint_name_set(ptr::null_mut());
                reovim_debug_loop((*command).command);
            } else {
                retired::debug_skipped_set(true);
                retired::debug_skipped_name_set(name);
                retired::debug_breakpoint_name_set(ptr::null_mut());
            }
        } else if reovim_base::editor_globals::ex_nesting_level()
            <= reovim_base::editor_globals::debug_break_level()
        {
            if (*command).skip == 0 {
                reovim_debug_loop((*command).command);
            } else {
                retired::debug_skipped_set(true);
                retired::debug_skipped_name_set(ptr::null_mut());
            }
        }
    }
}

/// # Safety
/// The caller supplies a skipped Native command; interrupt state is restored in original order.
pub(crate) unsafe fn reovim_debug_check_skipped(command: *mut ExCommand) -> bool {
    if !retired::debug_skipped_get() {
        return false;
    }
    // SAFETY: `got_int` and `command` are live main-thread pointers.
    unsafe {
        let interrupted = *retired::got_int();
        *retired::got_int() = false;
        retired::debug_breakpoint_name_set(retired::debug_skipped_name_get());
        (*command).skip = 0;
        reovim_debug_check_breakpoint(command);
        (*command).skip = 1;
        *retired::got_int() |= interrupted;
    }
    true
}

/// Pure Safe Rust `<SNR>` expansion for function names starting with `[128, 253, 82]`.
pub fn format_snr_name(raw: &[u8]) -> Option<CString> {
    if !raw.starts_with(&SNR) {
        return None;
    }
    let mut expanded = Vec::with_capacity(5 + raw.len() - 3);
    expanded.extend_from_slice(b"<SNR>");
    expanded.extend_from_slice(&raw[3..]);
    CString::new(expanded).ok()
}

fn find_entry_mut(
    entries: &mut [BreakpointEntry],
    hint_idx: usize,
    number: i32,
) -> Option<&mut BreakpointEntry> {
    if entries
        .get(hint_idx)
        .is_some_and(|e| e.key.number == number)
    {
        return entries.get_mut(hint_idx);
    }
    entries.iter_mut().find(|e| e.key.number == number)
}

fn find_in_table(
    file: bool,
    filename: *mut u8,
    after: i32,
    table: BreakTable,
    force: *mut bool,
) -> i32 {
    if retired::with_table(table, <[BreakpointEntry]>::is_empty) {
        return 0;
    }
    let is_prof = table == BreakTable::Profiling;
    let expanded_snr = if !file && !filename.is_null() {
        // SAFETY: `filename` is a valid NUL-terminated C string from the caller.
        let bytes = unsafe { CStr::from_ptr(filename.cast()) }.to_bytes();
        format_snr_name(bytes)
    } else {
        None
    };
    let match_name_ptr: *mut u8 = expanded_snr
        .as_ref()
        .map_or(filename, |s| s.as_ptr().cast_mut().cast());

    let mut best_line = 0i32;
    let mut index = 0usize;
    loop {
        // Inspect entry metadata under a brief borrow; release before any reentrant eval.
        enum Step {
            Done,
            Skip,
            MatchRegex,
            EvalExpr { number: i32, expr: CString },
        }
        let step = retired::with_table(table, |entries| {
            let Some(entry) = entries.get(index) else {
                return Step::Done;
            };
            if entry.key.kind == BreakKind::Expr {
                Step::EvalExpr {
                    number: entry.key.number,
                    expr: entry.key.name.clone(),
                }
            } else if (entry.key.kind == BreakKind::File) == file
                && (is_prof
                    || (entry.key.line > after && (best_line == 0 || entry.key.line < best_line)))
            {
                Step::MatchRegex
            } else {
                Step::Skip
            }
        });

        match step {
            Step::Done => break,
            Step::Skip => {}
            Step::MatchRegex => {
                retired::with_table_mut(table, |entries| {
                    let Some(entry) = entries.get_mut(index) else {
                        return;
                    };
                    let Some(prog) = entry.program.as_mut() else {
                        return;
                    };
                    // SAFETY: `prog` is a live `vim_regcomp` program; `match_name_ptr` is NUL-terminated;
                    // `force` (if non-null) is a valid writable `bool*`.
                    unsafe {
                        let interrupted = *retired::got_int();
                        *retired::got_int() = false;
                        let matched = retired::vim_regexec_prog(
                            prog.as_ptr_mut().cast(),
                            false,
                            match_name_ptr,
                            0,
                        );
                        *retired::got_int() |= interrupted;
                        if matched {
                            best_line = entry.key.line;
                            if !force.is_null() {
                                *force = entry.force;
                            }
                        }
                    }
                });
            }
            Step::EvalExpr { number, expr } => {
                let current = eval_debug_expr(&expr);
                enum EvalOutcome {
                    Unchanged,
                    Changed,
                    NeedsReeval,
                }
                let outcome = retired::with_table_mut(table, |entries| {
                    let Some(entry) = find_entry_mut(entries, index, number) else {
                        return EvalOutcome::Unchanged;
                    };
                    match (current, entry.value.as_ref()) {
                        (Some(curr), None) => {
                            retired::set_debug_oldval(tv_to_owned_cstr(None));
                            retired::set_debug_newval(tv_to_owned_cstr(Some(&curr)));
                            entry.value = Some(curr);
                            EvalOutcome::Changed
                        }
                        (Some(curr), Some(prev)) => {
                            // SAFETY: Both `curr` and `prev` are live owned `Value*`s.
                            let differs = unsafe {
                                reovim_typval_compare(curr.as_ptr(), prev.as_ptr(), 9, false) == 1
                                    && (*curr.as_ptr()).data.number == 0
                            };
                            if differs {
                                retired::set_debug_oldval(tv_to_owned_cstr(Some(prev)));
                                EvalOutcome::NeedsReeval
                            } else {
                                EvalOutcome::Unchanged
                            }
                        }
                        (None, Some(prev)) => {
                            retired::set_debug_oldval(tv_to_owned_cstr(Some(prev)));
                            retired::set_debug_newval(tv_to_owned_cstr(None));
                            entry.value = None;
                            EvalOutcome::Changed
                        }
                        (None, None) => EvalOutcome::Unchanged,
                    }
                });

                let changed = match outcome {
                    EvalOutcome::Unchanged => false,
                    EvalOutcome::Changed => true,
                    EvalOutcome::NeedsReeval => {
                        // Comparison consumed `curr`'s payload; re-evaluate outside table borrow.
                        let replacement = eval_debug_expr(&expr);
                        retired::set_debug_newval(tv_to_owned_cstr(replacement.as_ref()));
                        retired::with_table_mut(table, |entries| {
                            if let Some(entry) = find_entry_mut(entries, index, number) {
                                entry.value = replacement;
                            }
                        });
                        true
                    }
                };
                if changed {
                    best_line = if after > 0 { after } else { 1 };
                    break;
                }
            }
        }
        index += 1;
    }
    best_line
}

/// # Safety
/// Function/file name is a valid NUL-terminated C string.
pub(crate) unsafe fn reovim_debug_find_breakpoint(
    file: bool,
    filename: *mut u8,
    after: i32,
) -> i32 {
    find_in_table(
        file,
        filename,
        after,
        BreakTable::Breakpoints,
        ptr::null_mut(),
    )
}

/// # Safety
/// Function/file name is a valid NUL-terminated C string and `force` is null or writable.
pub(crate) unsafe fn reovim_debug_has_profiling(
    file: bool,
    filename: *mut u8,
    force: *mut bool,
) -> bool {
    find_in_table(file, filename, 0, BreakTable::Profiling, force) != 0
}

#[inline]
fn skip_ascii_white(mut bytes: &[u8]) -> &[u8] {
    while let Some(&b) = bytes.first() {
        if b == b' ' || b == b'\t' {
            bytes = &bytes[1..];
        } else {
            break;
        }
    }
    bytes
}

/// Pure Safe Rust parsed breakpoint specification before host path/cursor resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedBreakSpec<'a> {
    Func { line: i32, name: &'a [u8] },
    File { line: i32, pattern: &'a [u8] },
    Here,
    Expr { expr: &'a [u8] },
}

/// Pure Safe Rust parser for `:breakadd` / `:breakdel` / `:profile` / `:profdel` arguments.
pub fn parse_break_spec(arg: &[u8], allow_here_expr: bool) -> Option<ParsedBreakSpec<'_>> {
    enum RawKind {
        Func,
        File,
        Here,
        Expr,
    }
    let kind = if arg.starts_with(b"func") {
        RawKind::Func
    } else if arg.starts_with(b"file") {
        RawKind::File
    } else if allow_here_expr && arg.starts_with(b"here") {
        RawKind::Here
    } else if allow_here_expr && arg.starts_with(b"expr") {
        RawKind::Expr
    } else {
        return None;
    };

    let mut rest = skip_ascii_white(&arg[4..]);
    if matches!(kind, RawKind::Here) {
        return rest.is_empty().then_some(ParsedBreakSpec::Here);
    }

    let line = if allow_here_expr && rest.first().is_some_and(u8::is_ascii_digit) {
        let mut digits_end = 0usize;
        while digits_end < rest.len() && rest[digits_end].is_ascii_digit() {
            digits_end += 1;
        }
        let parsed = super::features::parse_c_atoi_bytes(&rest[..digits_end]);
        rest = skip_ascii_white(&rest[digits_end..]);
        parsed
    } else {
        0
    };

    if rest.is_empty() {
        return None;
    }

    match kind {
        RawKind::Func => {
            if rest.windows(2).any(|w| w == b"()") {
                return None;
            }
            let name = rest.strip_prefix(b"g:").unwrap_or(rest);
            Some(ParsedBreakSpec::Func { line, name })
        }
        RawKind::File => Some(ParsedBreakSpec::File {
            line,
            pattern: rest,
        }),
        RawKind::Expr => Some(ParsedBreakSpec::Expr { expr: rest }),
        RawKind::Here => unreachable!(),
    }
}

struct ResolvedSpec {
    kind: BreakKind,
    name: CString,
    line: i32,
}

fn resolve_break_spec(arg: &CStr, table: BreakTable) -> Option<ResolvedSpec> {
    let bytes = arg.to_bytes();
    let allow_here_expr = table == BreakTable::Breakpoints;

    // Match C's `e_noname` ordering: `here` checks `curbuf->b_ffname` before trailing-arg validation.
    if allow_here_expr && bytes.starts_with(b"here") {
        let Some((name, line)) = retired::curbuf_fullname_and_line() else {
            retired::emit_message(DebugMsg::NoName);
            return None;
        };
        if !skip_ascii_white(&bytes[4..]).is_empty() {
            retired::emit_message(DebugMsg::InvalidArg(arg));
            return None;
        }
        return Some(ResolvedSpec {
            kind: BreakKind::File,
            name,
            line,
        });
    }

    let Some(parsed) = parse_break_spec(bytes, allow_here_expr) else {
        retired::emit_message(DebugMsg::InvalidArg(arg));
        return None;
    };

    match parsed {
        ParsedBreakSpec::Func { line, name } => CString::new(name).ok().map(|name| ResolvedSpec {
            kind: BreakKind::Func,
            name,
            line,
        }),
        ParsedBreakSpec::Expr { expr } => CString::new(expr).ok().map(|name| ResolvedSpec {
            kind: BreakKind::Expr,
            name,
            line: 0,
        }),
        ParsedBreakSpec::File { line, pattern } => {
            let pat_cstr = CString::new(pattern).ok()?;
            let final_name = retired::expand_file_pattern(&pat_cstr)?;
            Some(ResolvedSpec {
                kind: BreakKind::File,
                name: final_name,
                line,
            })
        }
        ParsedBreakSpec::Here => unreachable!(),
    }
}

/// # Safety
/// Ex command and Native debug tables retain ownership through registration callbacks.
pub(crate) unsafe fn reovim_debug_add(command: *mut ExCommand) {
    // SAFETY: `command` is a live `ExCommand*` with valid `index`, `arg`, and `force`.
    let (cmd_index, arg, force) = unsafe {
        (
            (*command).index,
            CStr::from_ptr((*command).arg.cast()),
            (*command).force != 0,
        )
    };
    let table = if cmd_index == CMD_PROFILE {
        BreakTable::Profiling
    } else {
        BreakTable::Breakpoints
    };
    let Some(spec) = resolve_break_spec(arg, table) else {
        return;
    };

    if spec.kind != BreakKind::Expr {
        let Some(program) = retired::compile_file_pattern(&spec.name) else {
            return;
        };
        let line = if spec.line == 0 { 1 } else { spec.line };
        let number = if cmd_index != CMD_PROFILE {
            reovim_base::editor_globals::inc_debug_tick();
            retired::next_breakp()
        } else {
            0
        };
        retired::with_table_mut(table, |entries| {
            entries.push(BreakpointEntry {
                key: BreakKey {
                    number,
                    kind: spec.kind,
                    name: spec.name,
                    line,
                },
                program: Some(program),
                force,
                value: None,
            });
        });
    } else {
        let initial_value = eval_debug_expr(&spec.name);
        let number = retired::next_breakp();
        reovim_base::editor_globals::inc_debug_tick();
        retired::with_table_mut(table, |entries| {
            entries.push(BreakpointEntry {
                key: BreakKey {
                    number,
                    kind: BreakKind::Expr,
                    name: spec.name,
                    line: spec.line,
                },
                program: None,
                force,
                value: initial_value,
            });
        });
        if table == BreakTable::Breakpoints {
            retired::has_expr_breakpoint_set(true);
        }
    }
}

/// Pure Safe Rust target selector for `:breakdel` / `:profdel`.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum DeleteTarget<'a> {
    Number(i32),
    Spec {
        kind: BreakKind,
        name: &'a CStr,
        line: i32,
    },
}

/// Pure Safe Rust index lookup for deleting a single breakpoint/profile entry.
pub(super) fn find_delete_index(keys: &[BreakKey], target: &DeleteTarget<'_>) -> Option<usize> {
    match *target {
        DeleteTarget::Number(number) => keys.iter().position(|e| e.number == number),
        DeleteTarget::Spec { kind, name, line } => {
            let mut found = None;
            let mut best = 0i32;
            for (idx, item) in keys.iter().enumerate() {
                if item.kind == kind
                    && item.name.as_c_str() == name
                    && (line == item.line || (line == 0 && (best == 0 || item.line < best)))
                {
                    found = Some(idx);
                    best = item.line;
                }
            }
            found
        }
    }
}

fn find_delete_index_in_entries(
    entries: &[BreakpointEntry],
    target: &DeleteTarget<'_>,
) -> Option<usize> {
    let keys: Vec<BreakKey> = entries.iter().map(|e| e.key.clone()).collect();
    find_delete_index(&keys, target)
}

/// # Safety
/// Native breakpoint allocations and regex programs are released once per removed entry.
pub(crate) unsafe fn reovim_debug_delete(command: *mut ExCommand) {
    // SAFETY: `command` is a live `ExCommand*` with valid `index` and NUL-terminated `arg`.
    let (cmd_index, arg) = unsafe { ((*command).index, CStr::from_ptr((*command).arg.cast())) };
    let arg_bytes = arg.to_bytes();
    let table = if cmd_index == CMD_PROFDEL {
        BreakTable::Profiling
    } else {
        BreakTable::Breakpoints
    };

    if arg_bytes.first() == Some(&b'*') {
        let removed_count = retired::with_table_mut(table, |entries| {
            let n = entries.len();
            entries.clear();
            n
        });
        if cmd_index == CMD_BREAKDEL {
            for _ in 0..removed_count {
                reovim_base::editor_globals::inc_debug_tick();
            }
        }
        if table == BreakTable::Breakpoints {
            update_expr_breakpoint_flag();
        }
        return;
    }

    let remove_idx = if arg_bytes.first().is_some_and(u8::is_ascii_digit) {
        let number = super::features::parse_c_atoi_bytes(arg_bytes);
        retired::with_table(table, |entries| {
            find_delete_index_in_entries(entries, &DeleteTarget::Number(number))
        })
    } else {
        let Some(spec) = resolve_break_spec(arg, table) else {
            return;
        };
        retired::with_table(table, |entries| {
            find_delete_index_in_entries(
                entries,
                &DeleteTarget::Spec {
                    kind: spec.kind,
                    name: spec.name.as_c_str(),
                    line: spec.line,
                },
            )
        })
    };

    let Some(idx) = remove_idx else {
        retired::emit_message(DebugMsg::NotFound(arg));
        return;
    };

    retired::with_table_mut(table, |entries| {
        if idx < entries.len() {
            entries.remove(idx);
        }
    });
    if cmd_index == CMD_BREAKDEL {
        reovim_base::editor_globals::inc_debug_tick();
    }
    if table == BreakTable::Breakpoints {
        update_expr_breakpoint_flag();
    }
}

/// # Safety
/// Breakpoint names and shared filename buffer remain valid through message callbacks.
pub(crate) unsafe fn reovim_debug_list() {
    let snapshot: Vec<BreakKey> = retired::with_table(BreakTable::Breakpoints, |entries| {
        entries.iter().map(|e| e.key.clone()).collect()
    });
    if snapshot.is_empty() {
        retired::emit_message(DebugMsg::NoBreakpoints);
        return;
    }
    for key in snapshot {
        retired::emit_list_entry(key.number, key.kind, &key.name, key.line);
    }
}

/// Pure Safe Rust debugger prompt command classification (replaces raw pointer loop in `reovim_debug_loop`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugPromptAction {
    Cont,
    Next,
    Step,
    Finish,
    Quit,
    Interrupt,
    Backtrace,
    Frame(Option<Vec<u8>>),
    Up,
    Down,
    ExecuteEx,
}

/// Parse a debugger prompt line, returning `(action, new_last_cmd)` with exact Vim abbreviation rules.
pub fn parse_debug_prompt_cmd(line: &[u8], prev_cmd: i32) -> (DebugPromptAction, i32) {
    let trimmed = skip_ascii_white(line);
    let mut last_cmd = prev_cmd;
    let mut frame_arg: Option<Vec<u8>> = None;

    if let Some(&first) = trimmed.first() {
        let (cmd, tail): (i32, &[u8]) = match first {
            b'c' => (1, b"ont"),
            b'n' => (2, b"ext"),
            b's' => (3, b"tep"),
            b'f' if trimmed.get(1) == Some(&b'r') => (8, b"rame"),
            b'f' => (4, b"inish"),
            b'q' => (5, b"uit"),
            b'i' => (6, b"nterrupt"),
            b'b' if trimmed.get(1) == Some(&b't') => (7, b"t"),
            b'b' => (7, b"acktrace"),
            b'w' => (7, b"here"),
            b'u' => (9, b"p"),
            b'd' => (10, b"own"),
            _ => (0, b""),
        };
        last_cmd = cmd;
        if cmd != 0 {
            let mut pos = 1usize;
            let mut ti = 0usize;
            while pos < trimmed.len() && ti < tail.len() && trimmed[pos] == tail[ti] {
                pos += 1;
                ti += 1;
            }
            let next_byte = trimmed.get(pos).copied().unwrap_or(0);
            if next_byte.is_ascii_alphabetic() && cmd != 8 {
                last_cmd = 0;
            } else if cmd == 8 {
                let arg = skip_ascii_white(&trimmed[pos..]);
                if !arg.is_empty() {
                    frame_arg = Some(arg.to_vec());
                }
            }
        }
    }

    let action = match last_cmd {
        1 => DebugPromptAction::Cont,
        2 => DebugPromptAction::Next,
        3 => DebugPromptAction::Step,
        4 => DebugPromptAction::Finish,
        5 => DebugPromptAction::Quit,
        6 => DebugPromptAction::Interrupt,
        7 => DebugPromptAction::Backtrace,
        8 => DebugPromptAction::Frame(frame_arg),
        9 => DebugPromptAction::Up,
        10 => DebugPromptAction::Down,
        _ => DebugPromptAction::ExecuteEx,
    };
    (action, last_cmd)
}

/// # Safety
/// State pointers, prompt ownership and typeahead storage obey the Native debugger loop.
pub(crate) unsafe fn reovim_debug_loop(command: *mut u8) {
    // SAFETY: Debugger loop runs on the main editor thread with live editor globals and `command`.
    unsafe {
        let cmd_cstr = CStr::from_ptr(command.cast());
        let saved_scroll = reovim_base::editor_globals::msg_scroll();
        let saved_state = *retired::State();
        let saved_error = *retired::did_emsg();
        let saved_silent_command = reovim_base::editor_globals::cmd_silent();
        let saved_silent_message = reovim_base::editor_globals::msg_silent();
        let saved_silent_error = *retired::emsg_silent();
        let saved_redirection = *retired::redir_off();
        let empty_ib = crate::value::abi_types::InputBuffer {
            first: crate::value::abi_types::InputBlock {
                next: ptr::null_mut(),
                length: 0,
                string: [0],
            },
            current: ptr::null_mut(),
            index: 0,
            space: 0,
            create_block: false,
        };
        let mut typeahead = crate::value::abi_types::SavedTypeahead {
            type_buffer: crate::value::abi_types::TypeBuffer {
                bytes: ptr::null_mut(),
                noremap: ptr::null_mut(),
                capacity: 0,
                offset: 0,
                length: 0,
                mapped: 0,
                silent: 0,
                no_abbreviation: 0,
                changed: 0,
            },
            valid: false,
            old_character: 0,
            old_modifiers: 0,
            read_one: empty_ib,
            read_two: empty_ib,
            input: reovim_base::options_consts::OptionString {
                data: ptr::null_mut(),
                size: 0,
            },
        };
        let mut typeahead_saved = false;
        let mut saved_ignore = false;
        (*retired::RedrawingDisabled()) = (*retired::RedrawingDisabled()).wrapping_add(1);
        (*retired::no_wait_return()) = (*retired::no_wait_return()).wrapping_add(1);
        (*retired::did_emsg()) = 0;
        reovim_base::editor_globals::set_cmd_silent(false);
        reovim_base::editor_globals::set_msg_silent(0);
        (*retired::emsg_silent()) = 0;
        (*retired::redir_off()) = true;
        (*retired::State()) = MODE_NORMAL;
        reovim_base::editor_globals::set_debug_mode(true);
        if reovim_base::editor_globals::debug_did_msg() == 0 {
            retired::emit_message(DebugMsg::EnteringDebug);
        }
        if let Some(oldval) = retired::take_debug_oldval() {
            retired::emit_message(DebugMsg::OldVal(oldval.as_cstr()));
        }
        if let Some(newval) = retired::take_debug_newval() {
            retired::emit_message(DebugMsg::NewVal(newval.as_cstr()));
        }
        if let Some(name) = retired::stack_name() {
            retired::emit_message(DebugMsg::Plain(name.as_cstr()));
        }
        emit_source_message(cmd_cstr);
        loop {
            reovim_base::editor_globals::set_msg_scroll(1);
            (*retired::need_wait_return()) = false;
            let busy = reovim_base::editor_globals::ex_normal_busy();
            reovim_base::editor_globals::set_ex_normal_busy(0);
            if !retired::debug_greedy_get() {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_typeahead(
                    (&raw mut typeahead).cast(),
                );
                typeahead_saved = true;
                saved_ignore = reovim_base::editor_globals::ignore_script();
                reovim_base::editor_globals::set_ignore_script(true);
            }
            let level = reovim_base::editor_globals::debug_break_level();
            reovim_base::editor_globals::set_debug_break_level(-1);
            let line = retired::prompt_line();
            reovim_base::editor_globals::set_debug_break_level(level);
            if typeahead_saved {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_typeahead(
                    (&raw mut typeahead).cast(),
                );
                reovim_base::editor_globals::set_ignore_script(saved_ignore);
            }
            reovim_base::editor_globals::set_ex_normal_busy(busy);
            (*retired::cmdline_row()) = *retired::msg_row();
            retired::msg_starthere();
            if let Some(ref line) = line {
                let (action, new_last_cmd) =
                    parse_debug_prompt_cmd(line.as_bytes(), retired::debug_last_command_get());
                retired::debug_last_command_set(new_last_cmd);
                match action {
                    DebugPromptAction::Cont => {
                        reovim_base::editor_globals::set_debug_break_level(-1);
                        reovim_base::editor_globals::set_debug_backtrace_level(0);
                        break;
                    }
                    DebugPromptAction::Next => {
                        reovim_base::editor_globals::set_debug_break_level(
                            reovim_base::editor_globals::ex_nesting_level(),
                        );
                        reovim_base::editor_globals::set_debug_backtrace_level(0);
                        break;
                    }
                    DebugPromptAction::Step => {
                        reovim_base::editor_globals::set_debug_break_level(9999);
                        reovim_base::editor_globals::set_debug_backtrace_level(0);
                        break;
                    }
                    DebugPromptAction::Finish => {
                        reovim_base::editor_globals::set_debug_break_level(
                            reovim_base::editor_globals::ex_nesting_level().wrapping_sub(1),
                        );
                        reovim_base::editor_globals::set_debug_backtrace_level(0);
                        break;
                    }
                    DebugPromptAction::Quit => {
                        (*retired::got_int()) = true;
                        reovim_base::editor_globals::set_debug_break_level(-1);
                        reovim_base::editor_globals::set_debug_backtrace_level(0);
                        break;
                    }
                    DebugPromptAction::Interrupt => {
                        (*retired::got_int()) = true;
                        reovim_base::editor_globals::set_debug_break_level(9999);
                        retired::debug_last_command_set(3);
                        reovim_base::editor_globals::set_debug_backtrace_level(0);
                        break;
                    }
                    DebugPromptAction::Backtrace => {
                        show_backtrace(cmd_cstr);
                        continue;
                    }
                    DebugPromptAction::Frame(arg) => {
                        match arg {
                            None => show_backtrace(cmd_cstr),
                            Some(bytes) => set_backtrace_level(&bytes),
                        }
                        continue;
                    }
                    DebugPromptAction::Up => {
                        reovim_base::editor_globals::set_debug_backtrace_level(
                            reovim_base::editor_globals::debug_backtrace_level().wrapping_add(1),
                        );
                        check_backtrace_level();
                        continue;
                    }
                    DebugPromptAction::Down => {
                        reovim_base::editor_globals::set_debug_backtrace_level(
                            reovim_base::editor_globals::debug_backtrace_level().wrapping_sub(1),
                        );
                        check_backtrace_level();
                        continue;
                    }
                    DebugPromptAction::ExecuteEx => {
                        let level = reovim_base::editor_globals::debug_break_level();
                        reovim_base::editor_globals::set_debug_break_level(-1);
                        retired::execute_line(line.as_cstr(), DOCMD_FLAGS);
                        reovim_base::editor_globals::set_debug_break_level(level);
                    }
                }
            }
            reovim_base::editor_globals::set_lines_left((*retired::Rows()).wrapping_sub(1));
        }
        (*retired::RedrawingDisabled()) = (*retired::RedrawingDisabled()).wrapping_sub(1);
        (*retired::no_wait_return()) = (*retired::no_wait_return()).wrapping_sub(1);
        retired::reovim_debugger_native_redraw(UPD_NOT_VALID);
        (*retired::need_wait_return()) = false;
        reovim_base::editor_globals::set_msg_scroll(saved_scroll);
        reovim_base::editor_globals::set_lines_left((*retired::Rows()).wrapping_sub(1));
        (*retired::State()) = saved_state;
        reovim_base::editor_globals::set_debug_mode(false);
        (*retired::did_emsg()) = saved_error;
        reovim_base::editor_globals::set_cmd_silent(saved_silent_command);
        reovim_base::editor_globals::set_msg_silent(saved_silent_message);
        (*retired::emsg_silent()) = saved_silent_error;
        (*retired::redir_off()) = saved_redirection;
        reovim_base::editor_globals::set_debug_did_msg(1);
    }
}

crate::foundations::layout!(
    reovim_final_layout_56,
    Entry {
        number,
        kind,
        name,
        program,
        line,
        force,
        value,
        level
    }
);

#[cfg(test)]
mod debugger_safe_tests {
    use super::{
        BreakKey, BreakKind, DebugPromptAction, DeleteTarget, ParsedBreakSpec,
        count_backtrace_frames, find_delete_index, format_snr_name, next_backtrace_level,
        parse_break_spec, parse_debug_prompt_cmd, split_backtrace_frames,
    };
    use std::ffi::CString;

    #[test]
    fn backtrace_frame_counting_and_splitting_handles_double_dots() {
        assert_eq!(count_backtrace_frames(b""), 0);
        assert_eq!(count_backtrace_frames(b"script.vim"), 0);
        assert_eq!(count_backtrace_frames(b"script.vim..Foo..Bar"), 2);
        assert_eq!(count_backtrace_frames(b"a...b"), 1);
        assert_eq!(
            split_backtrace_frames(b"script.vim..Foo..Bar"),
            vec![&b"script.vim"[..], &b"Foo"[..], &b"Bar"[..]]
        );
        assert_eq!(next_backtrace_level(3, b"+2"), 5);
        assert_eq!(next_backtrace_level(3, b"-1"), 2);
        assert_eq!(next_backtrace_level(3, b"1"), 1);
    }

    #[test]
    fn parse_break_spec_handles_func_file_here_expr_and_rejects_invalid() {
        assert_eq!(
            parse_break_spec(b"func 42 g:MyFunc", true),
            Some(ParsedBreakSpec::Func {
                line: 42,
                name: b"MyFunc",
            })
        );
        assert_eq!(parse_break_spec(b"func MyFunc()", true), None);
        assert_eq!(
            parse_break_spec(b"file 10 *.vim", true),
            Some(ParsedBreakSpec::File {
                line: 10,
                pattern: b"*.vim",
            })
        );
        assert_eq!(parse_break_spec(b"here", true), Some(ParsedBreakSpec::Here));
        assert_eq!(parse_break_spec(b"here extra", true), None);
        assert_eq!(parse_break_spec(b"here", false), None);
        assert_eq!(
            parse_break_spec(b"expr g:foo + 1", true),
            Some(ParsedBreakSpec::Expr { expr: b"g:foo + 1" })
        );
        assert_eq!(parse_break_spec(b"expr g:foo", false), None);
        assert_eq!(
            parse_break_spec(b"file 123foo.vim", false),
            Some(ParsedBreakSpec::File {
                line: 0,
                pattern: b"123foo.vim",
            })
        );
        assert_eq!(parse_break_spec(b"bogus foo", true), None);
    }

    #[test]
    fn format_snr_name_expands_snr_prefix_only() {
        assert_eq!(format_snr_name(b"NormalFunc"), None);
        assert_eq!(
            format_snr_name(&[128, 253, 82, b'1', b'2', b'_', b'f']),
            Some(CString::new("<SNR>12_f").unwrap())
        );
    }

    #[test]
    fn parse_debug_prompt_cmd_matches_abbreviations_and_fallback() {
        assert_eq!(
            parse_debug_prompt_cmd(b"c", 0),
            (DebugPromptAction::Cont, 1)
        );
        assert_eq!(
            parse_debug_prompt_cmd(b"  next", 0),
            (DebugPromptAction::Next, 2)
        );
        assert_eq!(
            parse_debug_prompt_cmd(b"fr +2", 0),
            (DebugPromptAction::Frame(Some(b"+2".to_vec())), 8)
        );
        assert_eq!(
            parse_debug_prompt_cmd(b"frame", 0),
            (DebugPromptAction::Frame(None), 8)
        );
        assert_eq!(
            parse_debug_prompt_cmd(b"bt", 0),
            (DebugPromptAction::Backtrace, 7)
        );
        assert_eq!(
            parse_debug_prompt_cmd(b"call Foo()", 3),
            (DebugPromptAction::ExecuteEx, 0)
        );
        assert_eq!(
            parse_debug_prompt_cmd(b"   ", 3),
            (DebugPromptAction::Step, 3)
        );
    }

    #[test]
    fn find_delete_index_matches_number_exact_line_and_lowest_line() {
        let mk = |number, kind, name: &str, line| BreakKey {
            number,
            kind,
            name: CString::new(name).unwrap(),
            line,
        };
        let entries = vec![
            mk(1, BreakKind::Func, "Foo", 20),
            mk(2, BreakKind::Func, "Foo", 5),
            mk(3, BreakKind::File, "bar.vim", 10),
        ];
        assert_eq!(
            find_delete_index(&entries, &DeleteTarget::Number(2)),
            Some(1)
        );
        assert_eq!(find_delete_index(&entries, &DeleteTarget::Number(99)), None);
        let foo = CString::new("Foo").unwrap();
        assert_eq!(
            find_delete_index(
                &entries,
                &DeleteTarget::Spec {
                    kind: BreakKind::Func,
                    name: foo.as_c_str(),
                    line: 0,
                }
            ),
            Some(1)
        );
        assert_eq!(
            find_delete_index(
                &entries,
                &DeleteTarget::Spec {
                    kind: BreakKind::Func,
                    name: foo.as_c_str(),
                    line: 20,
                }
            ),
            Some(0)
        );
    }
}
