//! User-function objects and closure frames share typed native storage.
//! Mutation remains on the main thread; no reference survives a host callback.
use super::lvalue::{LValue, LvalueError, OwnedValue, Target};
use super::*;
pub use crate::value::expr_types::SavedCall;
pub use crate::value::expr_types::{Call, FC_NATIVE_REF, FixedItem, Function};
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use core::mem::{offset_of, size_of};
use reovim_features::safe_facade::TypvalMut;
#[path = "userfunc_vm.rs"]
mod vm;
pub(super) use vm::empty_ex_command;

// The upstream flag layout ends at FC_LUAREF (0x800). Preserve Function's ABI
// by reusing its registry handle field and tagging the two other engines here.
const FC_ABORT: i32 = 0x001;
const FC_RANGE: i32 = 0x002;
const FC_DICT: i32 = 0x004;
const FC_CLOSURE: i32 = 0x008;
const FC_DELETED: i32 = 0x010;
const FC_REMOVED: i32 = 0x020;
const FC_SANDBOX: i32 = 0x040;
const FC_NOARGS: i32 = 0x200;
const FC_LUAREF: i32 = 0x800;

/// Typed error codes for user-function argument and header validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FuncArgError {
    IllegalArg,
    DuplicateArg,
    NonDefaultAfterDefault,
    WhitespaceBeforeComma,
    InvalidArg,
    DeferOutsideFunc,
    FuncNameRequired,
    FuncrefRequired,
    SidOutsideScript,
    InvalidFuncNameStart,
    ColonInFuncName,
    InvalidExpr,
    DeferPartialWithDict,
}

/// Typed status/error codes for user-function dispatch and arity checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum FuncCallError {
    Unknown = 0,
    TooManyArgs = 1,
    TooFewArgs = 2,
    SidOutsideScript = 3,
    DictWithoutDict = 4,
    Ok = 5,
    Deleted = 7,
    CannotUseAsMethod = 8,
}

impl FuncCallError {
    #[inline]
    pub const fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Unknown),
            1 => Some(Self::TooManyArgs),
            2 => Some(Self::TooFewArgs),
            3 => Some(Self::SidOutsideScript),
            4 => Some(Self::DictWithoutDict),
            5 => Some(Self::Ok),
            7 => Some(Self::Deleted),
            8 => Some(Self::CannotUseAsMethod),
            _ => None,
        }
    }

    #[inline]
    pub const fn as_code(self) -> i32 {
        self as i32
    }
}

/// Safe `const` empty `GArray` (replaces `mem::zeroed::<GArray>()`).
#[inline]
pub(super) const fn empty_garray() -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: 0,
        growsize: 0,
        data: ptr::null_mut(),
    }
}

/// Safe `const` unknown `Value` (replaces `MaybeUninit::<Value>::uninit()`).
#[inline]
pub(super) const fn empty_value() -> Value {
    Value::from_scalar(crate::value::ScalarSnapshot::Unknown, 0)
}

/// Safe `const` numeric `Value`.
#[inline]
const fn number_value(number: i64) -> Value {
    Value::from_scalar(crate::value::ScalarSnapshot::Number(number), 0)
}

/// Returns the prefix of `bytes` preceding the first NUL byte (`0`), if any.
#[inline]
fn cstr_prefix_before_nul(bytes: &[u8]) -> &[u8] {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..len]
}

/// RAII wrapper for an `xmalloc`-allocated NUL-terminated C string.
pub(super) struct OwnedXString(*mut u8);

impl OwnedXString {
    #[inline]
    pub(super) const fn null() -> Self {
        Self(ptr::null_mut())
    }

    #[inline]
    pub(super) const fn from_raw(ptr: *mut u8) -> Self {
        Self(ptr)
    }

    #[inline]
    pub(super) fn from_bytes(bytes: &[u8]) -> Self {
        Self(crate::value::duplicate_bytes(cstr_prefix_before_nul(bytes)))
    }

    #[inline]
    pub(super) fn from_parts(prefix: &[u8], suffix: &[u8]) -> Self {
        let mut combined = Vec::with_capacity(prefix.len() + suffix.len());
        combined.extend_from_slice(prefix);
        combined.extend_from_slice(suffix);
        Self::from_bytes(&combined)
    }

    #[inline]
    pub(super) fn is_null(&self) -> bool {
        self.0.is_null()
    }

    #[inline]
    pub(super) fn as_ptr(&self) -> *const u8 {
        self.0
    }

    #[inline]
    pub(super) fn as_cstr(&self) -> Option<&CStr> {
        // SAFETY: a non-null `OwnedXString` owns a NUL-terminated allocation.
        (!self.0.is_null()).then(|| unsafe { CStr::from_ptr(self.0.cast()) })
    }

    #[inline]
    pub(super) fn as_mut_ptr(&mut self) -> *mut u8 {
        self.0
    }

    #[inline]
    pub(super) fn slot_mut(&mut self) -> &mut *mut u8 {
        &mut self.0
    }

    #[inline]
    pub(super) fn clear(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `xmalloc` / `xstrnsave`.
            unsafe { crate::allocation::xfree(self.0.cast()) };
            self.0 = ptr::null_mut();
        }
    }

    #[inline]
    pub(super) fn into_raw(mut self) -> *mut u8 {
        let ptr = self.0;
        self.0 = ptr::null_mut();
        ptr
    }
}

impl Drop for OwnedXString {
    fn drop(&mut self) {
        self.clear();
    }
}

/// RAII wrapper for a `GArray` of `xmalloc`-allocated NUL-terminated strings.
struct OwnedStringGArray(GArray);

impl OwnedStringGArray {
    #[inline]
    const fn empty() -> Self {
        Self(empty_garray())
    }

    #[inline]
    fn as_mut_ptr(&mut self) -> *mut GArray {
        &mut self.0
    }

    #[inline]
    fn len(&self) -> i32 {
        self.0.len
    }

    #[inline]
    fn into_raw(mut self) -> GArray {
        core::mem::replace(&mut self.0, empty_garray())
    }
}

impl Drop for OwnedStringGArray {
    fn drop(&mut self) {
        if !self.0.data.is_null() {
            // SAFETY: `self.0` owns a `GArray` of `xmalloc`-allocated strings.
            unsafe { garray::reovim_ga_clear_strings(&mut self.0) };
        }
    }
}

/// RAII guard that restores `fn_host::current_call()` on drop.
struct ScopedCallGuard(*mut Call);

impl ScopedCallGuard {
    #[inline]
    const fn new(saved: *mut Call) -> Self {
        Self(saved)
    }
}

impl Drop for ScopedCallGuard {
    fn drop(&mut self) {
        fn_host::set_current_call(self.0);
    }
}

/// RAII guard that restores `*fn_host::local_usage()` on drop.
struct LocalUsageGuard(*mut bool);

impl LocalUsageGuard {
    #[inline]
    const fn new(saved: *mut bool) -> Self {
        Self(saved)
    }
}

impl Drop for LocalUsageGuard {
    fn drop(&mut self) {
        // SAFETY: Restores the saved `*fn_host::local_usage()` pointer.
        unsafe { *fn_host::local_usage() = self.0 };
    }
}

/// RAII guard for `emsg_skip` balanced increment/decrement.
struct EmsgSkipGuard;

impl EmsgSkipGuard {
    #[inline]
    fn enter() -> Self {
        reovim_base::editor_globals::add_emsg_skip(1);
        Self
    }
}

impl Drop for EmsgSkipGuard {
    fn drop(&mut self) {
        reovim_base::editor_globals::add_emsg_skip(-1);
    }
}

/// Typed read-only slice view over a `GArray` of `*mut T` elements.
#[inline]
pub(super) unsafe fn ga_ptrs<T>(ga: &GArray) -> &[*mut T] {
    if ga.len <= 0 || ga.data.is_null() {
        &[]
    } else {
        // SAFETY: `ga.data` holds `ga.len` initialized `*mut T` elements.
        unsafe { core::slice::from_raw_parts(ga.data.cast::<*mut T>(), ga.len as usize) }
    }
}

/// Identifies one of `Function`'s NUL-terminated string `GArray` fields.
#[derive(Clone, Copy)]
pub(super) enum FuncArray {
    Args,
    Defaults,
    Lines,
}

/// Safe read-only byte-slice view over `Function::{args, defaults, lines}`.
pub(super) fn func_str_array(fp: &Function, which: FuncArray) -> Vec<&[u8]> {
    let ga = match which {
        FuncArray::Args => &fp.args,
        FuncArray::Defaults => &fp.defaults,
        FuncArray::Lines => &fp.lines,
    };
    // SAFETY: `Function::{args, lines}` hold `ga.len` NUL-terminated C-string pointers (or null entries).
    unsafe {
        ga_ptrs::<u8>(ga)
            .iter()
            .map(|&p| {
                if p.is_null() {
                    &[][..]
                } else {
                    CStr::from_ptr(p.cast()).to_bytes()
                }
            })
            .collect()
    }
}

#[inline]
pub(super) fn host_ignorecase() -> bool {
    reovim_base::option_values::IGNORECASE.get()
}

#[inline]
pub(super) fn host_verbose() -> i64 {
    reovim_base::option_values::VERBOSE.get()
}

#[inline]
pub(super) fn func_aborted(fp: &Function) -> bool {
    fp.flags & FC_ABORT != 0
        && reovim_base::editor_globals::did_emsg() != 0
        && !reovim_features::reovim_upcall_feat_ex_aborted_in_try()
}

/// Duplicates non-scalar payloads in-place and clears `lock` (equivalent to `tv_copy(v, v)`).
#[inline]
fn clone_value_in_place(value: &mut Value) {
    let mut copied = empty_value();
    value.clone_into(&mut copied);
    *value = copied;
}

#[inline]
pub(super) fn tv_copy(src: &Value, dst: &mut Value) {
    safe_tv::copy_temporary(src, dst);
}

#[inline]
pub(super) fn tv_compare(lhs: &mut Value, rhs: &mut Value, kind: i32, ic: bool) -> bool {
    // SAFETY: `lhs` and `rhs` are valid `Value` references on the editor main thread.
    unsafe { reovim_typval_compare(lhs, rhs, kind, ic) != 0 }
}

pub(super) fn emit_funcname_error(message: &CStr, key: &CStr) {
    let owned = format_snr_error_name(key.to_bytes());
    let display = owned
        .as_deref()
        .and_then(|b| CStr::from_bytes_with_nul(b).ok())
        .unwrap_or(key);
    safe_tv::emit_string_error(message, display);
}

/// Appends one `*mut T` element to a `GArray`, growing it as needed.
#[inline]
unsafe fn ga_push_ptr<T>(ga: &mut GArray, value: *mut T) {
    // SAFETY: `ga` is an initialized `GArray` with `itemsize == size_of::<*mut T>()`.
    unsafe {
        garray::reovim_ga_grow(ga, 1);
        *ga.data.cast::<*mut T>().add(ga.len as usize) = value;
        ga.len += 1;
    }
}

/// Pure Safe Rust validator for a single Vim function parameter name.
/// Returns `Some(len)` for a valid identifier, or `None` if empty, starts with a digit,
/// or matches reserved names `firstline` / `lastline`.
#[inline]
pub(crate) fn validate_func_arg_name(input: &[u8]) -> Option<usize> {
    let len = input
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_')
        .count();
    let ident = &input[..len];
    if ident.is_empty()
        || ident[0].is_ascii_digit()
        || ident == b"firstline"
        || ident == b"lastline"
    {
        None
    } else {
        Some(len)
    }
}

/// Pure Safe Rust check for fast-path plain ASCII function names (`[A-Za-z0-9_]+`).
#[inline]
pub(crate) fn is_plain_ascii_ident(bytes: &[u8], max_len: usize) -> bool {
    !bytes.is_empty()
        && bytes.len() < max_len
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Pure Safe Rust formatter for `<lambda>{counter}\0` into a fixed buffer.
/// Returns the byte length excluding the trailing NUL.
pub(crate) fn format_lambda_name_into(counter: i32, out: &mut [u8]) -> usize {
    let formatted = format!("<lambda>{counter}");
    let bytes = formatted.as_bytes();
    let cap = out.len().saturating_sub(1);
    let n = bytes.len().min(cap);
    out[..n].copy_from_slice(&bytes[..n]);
    if !out.is_empty() {
        out[n] = 0;
    }
    n
}

/// Pure Safe Rust formatter for `:return {encoded}` with `"..."` truncation when `>= max_len`.
pub(crate) fn format_return_cmd_bytes(encoded: Option<&[u8]>, max_len: usize) -> Vec<u8> {
    const PREFIX: &[u8] = b":return ";
    let body = encoded.unwrap_or(&[]);
    let total = PREFIX.len() + body.len();
    if total >= max_len && max_len >= 4 {
        let mut out = Vec::with_capacity(max_len - 1);
        let prefix_len = PREFIX.len().min(max_len - 4);
        out.extend_from_slice(&PREFIX[..prefix_len]);
        let body_len = (max_len - 4).saturating_sub(prefix_len).min(body.len());
        out.extend_from_slice(&body[..body_len]);
        out.extend_from_slice(b"...");
        out
    } else {
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(PREFIX);
        out.extend_from_slice(body);
        out
    }
}

/// Pure Safe Rust formatter expanding leading `K_SPECIAL` (0x80 + 2 non-zero bytes)
/// to `"<SNR>..."` (NUL-terminated) for error messages, returning `None` if no expansion needed.
pub(crate) fn format_snr_error_name(key: &[u8]) -> Option<Vec<u8>> {
    if key.len() >= 3 && key[0] == 128 && key[1] != 0 && key[2] != 0 {
        let suffix = &key[3..];
        let mut out = Vec::with_capacity(5 + suffix.len() + 1);
        out.extend_from_slice(b"<SNR>");
        out.extend_from_slice(suffix);
        out.push(0);
        Some(out)
    } else {
        None
    }
}

/// Pure Safe Rust formatter for `get_user_func_name` completion output (`name`, `name(`, `name()`).
/// Returns the written byte length excluding the trailing NUL.
pub(crate) fn format_completion_name_into(
    raw_name: &[u8],
    include_parens: bool,
    empty_args: bool,
    out: &mut [u8],
) -> usize {
    let mut len = format_func_name_into(raw_name, out).max(0) as usize;
    if include_parens && len + 1 < out.len() {
        out[len] = b'(';
        len += 1;
        if empty_args && len + 1 < out.len() {
            out[len] = b')';
            len += 1;
        }
        out[len] = 0;
    }
    len
}

/// Pure Safe Rust formatter for `<SNR>` raw prefix `[128, 253, 82, ...digits, '_']`.
pub(crate) fn format_sid_prefix(script_id: Option<u32>) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(&[128, 253, 82]);
    if let Some(id) = script_id {
        out.extend_from_slice(id.to_string().as_bytes());
        out.push(b'_');
    }
    out
}

/// Pure Safe Rust check for whether a function name contains a colon (`:`).
#[inline]
pub(crate) fn has_disallowed_colon(bytes: &[u8]) -> bool {
    bytes.contains(&b':')
}

fn argument_error(error: FuncArgError, arg: Option<&CStr>) {
    let arg_cstr = arg.unwrap_or(c"");
    match error {
        FuncArgError::IllegalArg => {
            safe_tv::emit_string_error(c"E125: Illegal argument: %s", arg_cstr);
        }
        FuncArgError::DuplicateArg => {
            safe_tv::emit_string_error(c"E853: Duplicate argument name: %s", arg_cstr);
        }
        FuncArgError::NonDefaultAfterDefault => {
            safe_tv::emit_error(c"E989: Non-default argument follows default argument");
        }
        FuncArgError::WhitespaceBeforeComma => {
            safe_tv::emit_string_error(c"E1068: No white space allowed before ',': %s", arg_cstr);
        }
        FuncArgError::InvalidArg => {
            safe_tv::emit_string_error(c"E475: Invalid argument: %s", arg_cstr);
        }
        FuncArgError::DeferOutsideFunc => {
            safe_tv::emit_string_error(c"E193: %s not inside a function", c"defer");
        }
        FuncArgError::FuncNameRequired => {
            safe_tv::emit_error(c"E129: Function name required");
        }
        FuncArgError::FuncrefRequired => {
            safe_tv::emit_error(c"E718: Funcref required");
        }
        FuncArgError::SidOutsideScript => {
            safe_tv::emit_error(c"E81: Using <SID> not in a script context");
        }
        FuncArgError::InvalidFuncNameStart => {
            safe_tv::emit_string_error(
                c"E128: Function name must start with a capital or \"s:\": %s",
                arg_cstr,
            );
        }
        FuncArgError::ColonInFuncName => {
            safe_tv::emit_string_error(c"E884: Function name cannot contain a colon: %s", arg_cstr);
        }
        FuncArgError::InvalidExpr => {
            safe_tv::emit_string_error(c"E15: Invalid expression: \"%s\"", arg_cstr);
        }
        FuncArgError::DeferPartialWithDict => {
            safe_tv::emit_error(c"E1300: Cannot use a partial with dictionary for :defer");
        }
    }
}
fn end_warning(arg: Option<&core::ffi::CStr>) {
    // SAFETY: Formats a translated warning with a valid C string into the global message IO buffer.
    unsafe {
        let format = crate::value::typval_retired::reovim_value_translate(
            c"W22: Text found after :endfunction: %s".as_ptr().cast(),
        );
        let mut values = [
            Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: arg.unwrap_or(c"[NULL]").as_ptr().cast_mut().cast(),
                },
            },
            Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            },
        ];
        crate::format::output::vsnprintf_values(
            crate::message::host::io_buffer(),
            crate::message::host::io_capacity(),
            format,
            values.as_mut_ptr(),
            crate::format::output::UnusedArgs::Ignore,
        );
        crate::message::reovim_swmsg(true);
    }
}
#[path = "userfunc_retired.rs"]
pub mod retired;
pub(crate) use retired::def_host_fns as def_host;
pub(crate) use retired::user_host as fn_host;

macro_rules! function {
    (safe $name:ident, $symbol:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:block) => {
        pub fn $symbol($($arg:$ty),*) -> $ret { $body }
        use $symbol as $name;
    };
    (extern $name:ident, $symbol:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native objects and host services obey the pinned user-function contract.
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty),*) -> $ret { $body }
        use $symbol as $name;
    };
    ($name:ident, $symbol:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native objects and host services obey the pinned user-function contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret { $body }
        use $symbol as $name;
    };
}
#[inline]
fn find_item(key: &core::ffi::CStr) -> *mut HashItem {
    // SAFETY: Global user-function hash table is live on the main thread and `key` is a valid C string.
    unsafe {
        crate::hashtab::reovim_hash_find(
            (*fn_host::table()).array,
            (*fn_host::table()).mask,
            key.as_ptr().cast(),
            crate::hashtab::removed(),
        )
    }
}
#[inline]
fn name(fp: *const Function) -> *mut u8 {
    fp.wrapping_byte_add(core::mem::offset_of!(Function, name))
        .cast::<u8>()
        .cast_mut()
}
#[inline]
fn referenced(fc: &Call) -> bool {
    fc.varargs.refs != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        || fc.locals.refs != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        || fc.args.refs != crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        || fc.refs > 0
}
function!(safe func_init,reovim_user_func_init,()->(),{
    // SAFETY: Initializes the main-thread user-function hash table.
    unsafe {crate::hashtab::reovim_hash_init(fn_host::table())}
});
function!(safe func_tbl_get,reovim_user_func_tbl_get,()->*mut HashTable,{fn_host::table()});
function!(find_func,reovim_user_find_func,(key:*const u8)->*mut Function,{
    // SAFETY: `key` is a valid NUL-terminated function name on the main thread.
    unsafe {
        let item = &*find_item(core::ffi::CStr::from_ptr(key.cast()));
        if !item.is_live(crate::hashtab::removed()) {
            ptr::null_mut()
        } else {
            item.key.byte_sub(offset_of!(Function, name)).cast_mut().cast()
        }
    }
});
/// Pure Safe Rust check for whether a function name is refcounted (anonymous digit or `<lambda>...`).
#[inline]
pub fn is_refcounted_func_name_bytes(key: &[u8]) -> bool {
    match key {
        [b, ..] if b.is_ascii_digit() => true,
        [b'<', b'l', ..] => true,
        _ => false,
    }
}

/// Pure Safe Rust arity check for user functions: returns `2` (too few), `1` (too many), or `0` (ok).
#[inline]
pub fn check_func_argcount(arg_len: i32, default_len: i32, has_varargs: bool, count: i32) -> i32 {
    if count < arg_len - default_len {
        2
    } else if !has_varargs && count > arg_len {
        1
    } else {
        0
    }
}

fn func_remove(fp: &Function) -> bool {
    // SAFETY: `fp` has a NUL-terminated inline `name` stored in `fn_host::table()`.
    unsafe {
        let item = find_item(CStr::from_ptr(name(fp).cast()));
        if !(*item).is_live(crate::hashtab::removed()) {
            return false;
        }
        crate::hashtab::reovim_hash_remove_full(fn_host::table(), item);
        true
    }
}
fn func_clear_items(fp: &mut Function) {
    vm::invalidate(fp);
    // SAFETY: `fp` is an exclusively borrowed `Function`; its arrays and profiling pointers are owned.
    unsafe {
        for array in [&raw mut fp.args, &raw mut fp.defaults, &raw mut fp.lines] {
            garray::reovim_ga_clear_strings(array);
        }
        if fp.flags & FC_LUAREF != 0 {
            retired::api_free_luaref(fp.lua_ref);
            fp.lua_ref = retired::LUA_NOREF;
        }
        crate::allocation::xfree(fp.line_count.cast());
        fp.line_count = ptr::null_mut();
        crate::allocation::xfree(fp.line_total.cast());
        fp.line_total = ptr::null_mut();
        crate::allocation::xfree(fp.line_self.cast());
        fp.line_self = ptr::null_mut();
    }
    if let Some((engine, id)) = fp.script_ref() {
        crate::script::free_ref(engine, id);
        fp.flags &= !FC_NATIVE_REF;
    }
}
fn func_clear(fp: &mut Function, force: bool) {
    if fp.cleared {
        return;
    }
    fp.cleared = true;
    func_clear_items(fp);
    // SAFETY: `fp.scoped` is null or a live `Call` frame on the main thread.
    if let Some(scoped) = unsafe { fp.scoped.as_mut() } {
        funccal_unref(scoped, fp, force);
    }
}
unsafe fn func_free(fp: *mut Function) {
    // SAFETY: `fp` is an unreferenced `Function` allocated by `alloc_ufunc`.
    unsafe {
        if (*fp).flags & (FC_DELETED | FC_REMOVED) == 0 {
            func_remove(&*fp);
        }
        OwnedXString::from_raw((*fp).expanded_name).clear();
        (*fp).expanded_name = ptr::null_mut();
        crate::allocation::xfree(fp.cast());
    }
}
unsafe fn func_clear_free(fp: *mut Function, force: bool) {
    // SAFETY: `fp` is a valid heap-allocated `Function` ready to tear down.
    unsafe {
        func_clear(&mut *fp, force);
        func_free(fp);
    }
}
function!(func_ptr_unref,reovim_user_func_ptr_unref,(fp:*mut Function)->(),{
    // SAFETY: `fp` is null or a valid `Function` on the main thread.
    unsafe {
        if !fp.is_null() {(*fp).refs-=1;if (*fp).refs<=0 && (*fp).calls==0 {func_clear_free(fp,false);}}
    }
});
function!(func_ptr_ref,reovim_user_func_ptr_ref,(fp:*mut Function)->(),{
    // SAFETY: `fp` is null or a live `Function` on the editor main thread.
    unsafe {if !fp.is_null() {(*fp).refs+=1;}}
});
function!(func_ref,reovim_user_func_ref,(key:*mut u8)->(),{
    // SAFETY: `key` is null or a valid NUL-terminated function name on the main thread.
    unsafe {
        if key.is_null() {
            return;
        }
        let bytes = CStr::from_ptr(key.cast()).to_bytes();
        if !is_refcounted_func_name_bytes(bytes) {
            return;
        }
        let fp = find_func(key);
        if !fp.is_null() {
            (*fp).refs += 1;
        } else if bytes.first().is_some_and(u8::is_ascii_digit) {
            safe_tv::emit_internal_error(c"func_ref()");
        }
    }
});
function!(func_unref,reovim_user_func_unref,(key:*mut u8)->(),{
    // SAFETY: `key` is null or a valid NUL-terminated function name on the main thread.
    unsafe {
        if key.is_null() {
            return;
        }
        let bytes = CStr::from_ptr(key.cast()).to_bytes();
        if !is_refcounted_func_name_bytes(bytes) {
            return;
        }
        let fp = find_func(key);
        if fp.is_null() && bytes.first().is_some_and(u8::is_ascii_digit) {
            safe_tv::emit_internal_error(c"func_unref()");
            std::process::abort();
        }
        func_ptr_unref(fp);
    }
});
unsafe fn free_funccal(fc: *mut Call) {
    // SAFETY: `fc` is a valid heap-allocated `Call` frame being torn down on the main thread.
    unsafe {
        for &fp in ga_ptrs::<Function>(&(*fc).functions) {
            if !fp.is_null() && (*fp).scoped == fc {
                (*fp).scoped = ptr::null_mut();
            }
        }
        garray::reovim_ga_clear(ptr::addr_of_mut!((*fc).functions));
        func_ptr_unref((*fc).function);
        crate::allocation::xfree(fc.cast());
    }
}
unsafe fn free_funccal_contents(fc: *mut Call) {
    // SAFETY: `fc` is a valid `Call` frame whose `locals`, `args`, and `varargs` are owned.
    unsafe {
        vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).locals.table));
        vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).args.table));
        let mut item = (*fc).varargs.first;
        while let Some(node) = item.as_mut() {
            TypvalMut::from_mut(&mut node.value).clear();
            item = node.next;
        }
        free_funccal(fc);
    }
}
/// Updates GC copy tracking when a `Call` frame is retained on `previous_funccal`.
fn record_retained_funccal_copy() {
    if reovim_base::editor_globals::want_garbage_collect() {
        fn_host::set_made_copy_val(0);
    } else {
        let copies = fn_host::made_copy_val() + 1;
        if copies >= (4096 * 1024 / size_of::<Call>()) as i32 {
            fn_host::set_made_copy_val(0);
            reovim_base::editor_globals::set_want_garbage_collect(true);
        } else {
            fn_host::set_made_copy_val(copies);
        }
    }
}

unsafe fn cleanup_function_call(fc: *mut Call) {
    // SAFETY: `fc` is the active `Call` frame finishing on the main editor thread.
    unsafe {
        let may_free = (*fc).refs <= 0;
        let mut free = true;
        fn_host::set_current_call((*fc).caller);
        if may_free
            && (*fc).locals.refs
                == crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        {
            vars::reovim_vars_clear(ptr::addr_of_mut!((*fc).locals.table));
        } else {
            free = false;
        }
        if may_free
            && (*fc).args.refs
                == crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        {
            reovim_vars_clear_ext(ptr::addr_of_mut!((*fc).args.table), false);
        } else {
            free = false;
            let remaining = (*fc).args.table.used;
            if remaining > 0 && !(*fc).args.table.array.is_null() {
                let slots = core::slice::from_raw_parts_mut(
                    (*fc).args.table.array,
                    (*fc).args.table.mask + 1,
                );
                let removed = crate::hashtab::removed();
                for slot in slots
                    .iter_mut()
                    .filter(|item| item.is_live(removed))
                    .take(remaining)
                {
                    let value = &mut *slot
                        .key
                        .byte_sub(offset_of!(DictItem, key))
                        .cast_mut()
                        .cast::<Value>();
                    clone_value_in_place(value);
                }
            }
        }
        if may_free
            && (*fc).varargs.refs
                == crate::value::expression::evaluator::userfunc::retired::DO_NOT_FREE_CNT
        {
            (*fc).varargs.first = ptr::null_mut();
        } else {
            free = false;
            let mut item = (*fc).varargs.first;
            while let Some(node) = item.as_mut() {
                clone_value_in_place(&mut node.value);
                item = node.next;
            }
        }
        if free {
            free_funccal(fc);
        } else {
            (*fc).caller = fn_host::previous_call();
            fn_host::set_previous_call(fc);
            record_retained_funccal_copy();
        }
    }
}
fn unlink_previous_calls(mut pred: impl FnMut(&Call) -> bool) -> bool {
    let mut freed = false;
    // SAFETY: Unlinks matching `Call` frames from the main-thread `previous_funccal` list.
    unsafe {
        let mut link = fn_host::previous();
        while !(*link).is_null() {
            let fc = *link;
            if pred(&*fc) {
                *link = (*fc).caller;
                free_funccal_contents(fc);
                freed = true;
            } else {
                link = ptr::addr_of_mut!((*fc).caller);
            }
        }
    }
    freed
}

fn detach_closure(fc: &mut Call, fp: &Function) {
    if fc.functions.len <= 0 || fc.functions.data.is_null() {
        return;
    }
    // SAFETY: `fc.functions` holds `fc.functions.len` `*mut Function` slots for closures on `fc`.
    let slots = unsafe {
        core::slice::from_raw_parts_mut(
            fc.functions.data.cast::<*mut Function>(),
            fc.functions.len as usize,
        )
    };
    for slot in slots {
        if core::ptr::eq(*slot, fp) {
            *slot = ptr::null_mut();
        }
    }
}

fn funccal_unref(fc: &mut Call, fp: &Function, force: bool) {
    fc.refs -= 1;
    let should_unlink = if force { fc.refs <= 0 } else { !referenced(fc) };
    if should_unlink && unlink_previous_calls(|cur| core::ptr::eq(cur, fc)) {
        return;
    }
    detach_closure(fc, fp);
}
function!(create_funccal,reovim_user_create_funccal,(fp:*mut Function,result:*mut Value)->*mut Call,{
    // SAFETY: `fp` and `result` are valid on the main editor thread.
    unsafe {
        let fc = crate::allocation::xcalloc(1, size_of::<Call>()).cast::<Call>();
        (*fc).caller = fn_host::current_call();
        fn_host::set_current_call(fc);
        (*fc).function = fp;
        func_ptr_ref(fp);
        (*fc).result = result;
        fc
    }
});
function!(safe remove_funccal,reovim_user_remove_funccal,()->(),{
    // SAFETY: Pops and frees the active `Call` frame on the editor main thread.
    unsafe {
        let fc = fn_host::current_call();
        fn_host::set_current_call((*fc).caller);
        free_funccal(fc);
    }
});
fn register_closure(fp: &mut Function) {
    // SAFETY: `fp.scoped` and `fn_host::current_call()` are null or live `Call` frames on the main thread.
    unsafe {
        let cur = fn_host::current_call();
        if fp.scoped == cur {
            return;
        }
        if let Some(old_scoped) = fp.scoped.as_mut() {
            funccal_unref(old_scoped, fp, false);
        }
        fp.scoped = cur;
        (*cur).refs += 1;
        ga_push_ptr(&mut (*cur).functions, core::ptr::from_mut(fp));
    }
}
fn can_free_funccal(fc: &Call, id: i32) -> bool {
    fc.varargs.copy_id != id && fc.locals.copy_id != id && fc.args.copy_id != id && fc.copy_id != id
}
function!(safe free_unref_funccal,reovim_user_free_unref_funccal,(id:i32,testing:i32)->bool,{
    let freed = unlink_previous_calls(|fc| can_free_funccal(fc, id));
    if freed {
        gc::collect(testing != 0);
    }
    freed
});
function!(save_funccal,reovim_user_save_funccal,(entry:*mut SavedCall)->(),{
    // SAFETY: `entry` is a valid writable `SavedCall` pointer on the main editor thread.
    unsafe {
        (*entry).top = fn_host::current_call();
        (*entry).next = fn_host::stack_ptr();
        fn_host::set_stack_ptr(entry);
        fn_host::set_current_call(ptr::null_mut());
    }
});
function!(safe restore_funccal,reovim_user_restore_funccal,()->(),{
    // SAFETY: Restores the saved `funccal` stack head on the editor main thread.
    unsafe {
        let stack = fn_host::stack_ptr();
        if stack.is_null() {
            safe_tv::emit_internal_error(c"INTERNAL: restore_funccal()");
        } else {
            fn_host::set_current_call((*stack).top);
            fn_host::set_stack_ptr((*stack).next);
        }
    }
});
function!(safe get_current_funccal,reovim_user_get_current_funccal,()->*mut Call,{
    fn_host::current_call()
});
function!(set_current_funccal,reovim_user_set_current_funccal,(fc:*mut Call)->(),{
    fn_host::set_current_call(fc);
});
function!(safe get_funccal,reovim_user_get_funccal,()->*mut Call,{
    // SAFETY: Walks the main-thread `current_funccal` stack up to `debug_backtrace_level`.
    unsafe {
        let mut fc = fn_host::current_call();
        if reovim_base::editor_globals::debug_backtrace_level()>0 {
            let mut i=0;
            while i<reovim_base::editor_globals::debug_backtrace_level() {
                let next=(*fc).caller;
                if !next.is_null() {fc=next;}else {reovim_base::editor_globals::set_debug_backtrace_level(i);}i+=1;
            }
        }
        fc
    }
});
function!(func_has_ended,reovim_user_func_has_ended,(cookie:*mut core::ffi::c_void)->i32,{
    // SAFETY: `cookie` is a live `Call*` passed by `do_cmdline`.
    unsafe {
        let fc = &*cookie.cast::<Call>();
        i32::from(func_aborted(&*fc.function) || fc.returned != 0)
    }
});
function!(func_has_abort,reovim_user_func_has_abort,(cookie:*mut core::ffi::c_void)->i32,{
    // SAFETY: `cookie` is a live `Call*` with a valid `function` pointer on the main thread.
    unsafe {(*(*cookie.cast::<Call>()).function).flags&1}
});
function!(func_name,reovim_user_func_name,(cookie:*mut core::ffi::c_void)->*mut u8,{
    // SAFETY: `cookie` is a live `Call*` with a valid `function` pointer on the main thread.
    unsafe {name((*cookie.cast::<Call>()).function)}
});
function!(func_breakpoint,reovim_user_func_breakpoint,(cookie:*mut core::ffi::c_void)->*mut i32,{
    // SAFETY: `cookie` is a live `Call*` passed by `do_cmdline` on the main thread.
    unsafe {ptr::addr_of_mut!((*cookie.cast::<Call>()).breakpoint)}
});
function!(func_dbg_tick,reovim_user_func_dbg_tick,(cookie:*mut core::ffi::c_void)->*mut i32,{
    // SAFETY: `cookie` is a live `Call*` passed by `do_cmdline` on the main thread.
    unsafe {ptr::addr_of_mut!((*cookie.cast::<Call>()).debug_tick)}
});
function!(func_level,reovim_user_func_level,(cookie:*mut core::ffi::c_void)->i32,{
    // SAFETY: `cookie` is a live `Call*` passed by `do_cmdline` on the main thread.
    unsafe {(*cookie.cast::<Call>()).level}
});
#[derive(Clone, Copy)]
enum CallSlot {
    Current,
    Backtrace,
}

fn with_call_slot<R>(slot: CallSlot, f: impl FnOnce(&mut Call) -> R) -> Option<R> {
    let fc = match slot {
        CallSlot::Current => fn_host::current_call(),
        CallSlot::Backtrace => get_funccal(),
    };
    // SAFETY: Non-null `current_call` / `get_funccal` frame is live on the main thread for this non-reentrant borrow.
    (!fc.is_null()).then(|| unsafe { f(&mut *fc) })
}

fn with_current_call<R>(f: impl FnOnce(&mut Call) -> R) -> Option<R> {
    with_call_slot(CallSlot::Current, f)
}

function!(safe current_func_returned,reovim_user_current_func_returned,()->i32,{
    with_current_call(|fc| fc.returned).unwrap_or(0)
});

/// Pure Safe Rust formatter for `cat_func_name` (expands leading `K_SPECIAL`/`<SNR>` byte into `"<SNR>"`).
/// Returns the written length (`(capacity - 1)` when truncated, or `total`).
pub(crate) fn format_func_name_into(raw_name: &[u8], out: &mut [u8]) -> i32 {
    let script = raw_name.first() == Some(&128) && raw_name.len() > 3;
    let source = if script { &raw_name[3..] } else { raw_name };
    let prefix = if script {
        b"<SNR>".as_slice()
    } else {
        b"".as_slice()
    };
    let total = source.len() + prefix.len();
    if let Some(cap) = out.len().checked_sub(1) {
        let used = prefix.len().min(cap);
        out[..used].copy_from_slice(&prefix[..used]);
        let copied = source.len().min(cap - used);
        out[used..used + copied].copy_from_slice(&source[..copied]);
        out[used + copied] = 0;
    }
    if total as i32 >= out.len() as i32 {
        (out.len() as i32).wrapping_sub(1)
    } else {
        total as i32
    }
}

/// Extracts the post-`K_SPECIAL` suffix of a `<SNR>`-encoded function name if `key` starts with `128`.
#[inline]
fn expand_snr_name_suffix(key: &[u8]) -> Option<&[u8]> {
    if key.first() != Some(&128) {
        return None;
    }
    let suffix = key.get(3..).unwrap_or(&[]);
    let end = suffix.iter().position(|&b| b == 0).unwrap_or(suffix.len());
    Some(&suffix[..end])
}

/// Trims trailing ASCII spaces and tabs from a byte slice.
#[inline]
fn trim_trailing_ascii_ws(mut bytes: &[u8]) -> &[u8] {
    while let Some((&last, rest)) = bytes.split_last() {
        if matches!(last, b' ' | b'\t') {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn alloc_ufunc(key: &[u8]) -> &'static mut Function {
    let length = key.len();
    let expanded = expand_snr_name_suffix(key).map(|suffix| {
        let cap = length.saturating_sub(1).saturating_sub(2);
        let bounded = &suffix[..suffix.len().min(cap)];
        OwnedXString::from_parts(b"<SNR>", bounded).into_raw()
    });
    // SAFETY: Allocates a `Function` with `length + 1` trailing name bytes and initializes `name`/`name_len`.
    unsafe {
        let fp = crate::allocation::xcalloc(1, offset_of!(Function, name) + length + 1)
            .cast::<Function>();
        let name_slice = core::slice::from_raw_parts_mut(name(fp), length + 1);
        name_slice[..length].copy_from_slice(key);
        name_slice[length] = 0;
        let fp_ref = &mut *fp;
        fp_ref.name_len = length;
        if let Some(exp) = expanded {
            fp_ref.expanded_name = exp;
        }
        fp_ref
    }
}

/// Safe Rust collector for parsed function parameter names, default expressions, and `...` varargs.
#[derive(Debug, Default, PartialEq, Eq)]
struct ParsedFuncArgs {
    args: Vec<Vec<u8>>,
    defaults: Vec<Vec<u8>>,
    varargs: bool,
}

impl ParsedFuncArgs {
    /// Inserts `name` if not already present; returns `false` on duplicate.
    fn push_unique_arg(&mut self, name: &[u8]) -> bool {
        if self.args.iter().any(|old| old.as_slice() == name) {
            return false;
        }
        self.args.push(name.to_vec());
        true
    }

    fn push_default(&mut self, expr: &[u8]) {
        self.defaults.push(expr.to_vec());
    }
}

fn one_function_arg(arg: &CStr, parsed: Option<&mut ParsedFuncArgs>, skip: bool) -> usize {
    let arg_bytes = arg.to_bytes();
    let Some(length) = validate_func_arg_name(arg_bytes) else {
        if !skip {
            argument_error(FuncArgError::IllegalArg, Some(arg));
        }
        return 0;
    };
    if let Some(state) = parsed {
        let owned_bytes = &arg_bytes[..length];
        if !state.push_unique_arg(owned_bytes) {
            if let Ok(dup_cstr) = std::ffi::CString::new(owned_bytes) {
                argument_error(FuncArgError::DuplicateArg, Some(&dup_cstr));
            }
            return 0;
        }
    }
    length
}

/// Reads a parameter list up to and including `end`. On failure the cursor stays in place and
/// the reason has been reported unless `skip`.
fn get_function_args(
    cursor: &mut Cursor<'_>,
    end: u8,
    newargs: Option<&mut GArray>,
    varargs: Option<&mut i32>,
    defaults: Option<&mut GArray>,
    skip: bool,
) -> bool {
    let start = *cursor;
    let mut parsed = ParsedFuncArgs::default();
    let mut must_end = false;
    let mut any_default = false;
    let mut p = start;
    let complete = 'list: {
        while p.peek() != end {
            if p.bytes().starts_with(b"...") {
                parsed.varargs = true;
                p.advance(3);
                must_end = true;
            } else {
                let names = newargs.is_some().then_some(&mut parsed);
                let consumed = one_function_arg(p.rest(), names, skip);
                if consumed == 0 {
                    break;
                }
                p.advance(consumed);
                if defaults.is_some() && p.peek_after_white() == b'=' {
                    any_default = true;
                    p.skip_white();
                    p.advance_white(1);
                    let expression = p;
                    let frame = super::EvaluatorFrame::new();
                    if super::eval1(&frame, &mut p, &mut empty_value(), None) {
                        let text = trim_trailing_ascii_ws(p.since(expression));
                        parsed.push_default(text);
                        p = expression;
                        p.advance(text.len());
                    } else {
                        must_end = true;
                    }
                } else if any_default {
                    argument_error(FuncArgError::NonDefaultAfterDefault, None);
                    must_end = true;
                }
                if matches!(p.peek(), b' ' | b'\t') && p.peek_after_white() == b',' {
                    if !skip {
                        argument_error(FuncArgError::WhitespaceBeforeComma, Some(p.rest()));
                        break 'list false;
                    }
                    p.skip_white();
                }
                if p.peek() == b',' {
                    p.advance(1);
                } else {
                    must_end = true;
                }
            }
            p.skip_white();
            if must_end && p.peek() != end {
                if !skip {
                    argument_error(FuncArgError::InvalidArg, Some(start.rest()));
                }
                break;
            }
        }
        p.peek() == end
    };
    for (target, strings) in [(newargs, &parsed.args), (defaults, &parsed.defaults)] {
        let Some(target) = target else {
            continue;
        };
        // SAFETY: `target` is an initialized array of owned strings.
        unsafe {
            if complete {
                garray::reovim_ga_init(target, size_of::<*mut u8>() as i32, 3);
                for string in strings {
                    ga_push_ptr(target, OwnedXString::from_bytes(string).into_raw());
                }
            } else {
                garray::reovim_ga_clear_strings(target);
            }
        }
    }
    if let Some(varargs) = varargs {
        *varargs = i32::from(complete && parsed.varargs);
    }
    if complete {
        p.advance(1);
        *cursor = p;
    }
    complete
}
fn with_active_funccal<R>(f: impl FnOnce(&mut Call) -> R) -> Option<R> {
    let has_locals = with_current_call(|cur| cur.locals.refs != 0).unwrap_or(false);
    if !has_locals {
        return None;
    }
    with_call_slot(CallSlot::Backtrace, f)
}

function!(safe get_funccal_local_dict,reovim_user_get_funccal_local_dict,()->*mut Dict,{
    with_active_funccal(|fc| &raw mut fc.locals).unwrap_or(ptr::null_mut())
});
function!(safe get_funccal_args_dict,reovim_user_get_funccal_args_dict,()->*mut Dict,{
    with_active_funccal(|fc| &raw mut fc.args).unwrap_or(ptr::null_mut())
});
function!(safe get_funccal_local_ht,reovim_user_get_funccal_local_ht,()->*mut HashTable,{
    with_active_funccal(|fc| &raw mut fc.locals.table).unwrap_or(ptr::null_mut())
});
function!(safe get_funccal_args_ht,reovim_user_get_funccal_args_ht,()->*mut HashTable,{
    with_active_funccal(|fc| &raw mut fc.args.table).unwrap_or(ptr::null_mut())
});
function!(safe get_funccal_local_var,reovim_user_get_funccal_local_var,()->*mut DictItem,{
    with_active_funccal(|fc| (&raw mut fc.local_scope).cast()).unwrap_or(ptr::null_mut())
});
function!(safe get_funccal_args_var,reovim_user_get_funccal_args_var,()->*mut DictItem,{
    with_active_funccal(|fc| (&raw mut fc.arg_scope).cast()).unwrap_or(ptr::null_mut())
});
function!(get_current_funccal_dict,reovim_user_get_current_funccal_dict,(table:*mut HashTable)->*mut Dict,{
    with_current_call(|fc| {
        if core::ptr::eq(&raw mut fc.locals.table, table) {
            &raw mut fc.locals
        } else {
            ptr::null_mut()
        }
    })
    .unwrap_or(ptr::null_mut())
});

/// Copies up to `dst.len()` values from `src` into `dst` via `tv_copy`, returning the count copied.
fn copy_values_into(src: &[Value], dst: &mut [Value]) -> usize {
    let count = src.len().min(dst.len());
    for (s, d) in src[..count].iter().zip(dst[..count].iter_mut()) {
        tv_copy(s, d);
    }
    count
}

function!(make_partial,reovim_user_make_partial,(selfdict:*mut Dict,result:*mut Value)->(),{
    // SAFETY: `selfdict` and `result` are valid pointers on the main thread.
    unsafe {
        let mut fp=ptr::null_mut();
        let result_ref = reovim_features::safe_facade::TypvalRef::from_ref(&*result);
        if let Some(bound) = result_ref
            .as_partial_ptr()
            .and_then(|p| p.cast::<Partial>().as_ref())
            .filter(|p| !p.func.is_null())
        {
            fp = bound.func.cast::<Function>();
        }else {
            let key = if let Some(s) = result_ref.as_str_ptr() {
                s.cast_mut()
            } else if (*result).kind == FUNC {
                (*result).data.string
            } else if let Some(bound) = result_ref
                .as_partial_ptr()
                .and_then(|p| p.cast::<Partial>().as_ref())
            {
                bound.name
            } else {
                ptr::null_mut()
            };
            if key.is_null(){(*result).kind=FUNC;(*result).data.string=ptr::null_mut();}
            else {
                let mut buffer=[0u8;41];let mut owned=OwnedXString::null();let mut error=0;
                let key=parser::reovim_fname_trans_sid(key,buffer.as_mut_ptr(),owned.slot_mut(),&mut error);
                fp=find_func(key);
            }
        }
        if !fp.is_null() && (*fp).flags & FC_DICT != 0 {
            let partial=crate::allocation::xcalloc(1,size_of::<Partial>()).cast::<Partial>();
            (*partial).refs=1;(*partial).dict=selfdict;(*selfdict).refs+=1;(*partial).auto=true;
            if matches!((*result).kind,FUNC|STRING) {(*partial).name=(*result).data.string;}
            else {
                let previous=(*result).data.pointer.cast::<Partial>();
                if !(*previous).name.is_null() {
                    let prev_name = CStr::from_ptr((*previous).name.cast()).to_bytes();
                    (*partial).name = OwnedXString::from_bytes(prev_name).into_raw();
                    func_ref((*partial).name);
                } else {
                    (*partial).func = (*previous).func;
                    func_ptr_ref((*partial).func.cast());
                }
                if (*previous).argc > 0 {
                    let argc = (*previous).argc as usize;
                    (*partial).argv =
                        crate::allocation::xmalloc(size_of::<Value>() * argc).cast();
                    (*partial).argc = (*previous).argc;
                    let src_argv = core::slice::from_raw_parts((*previous).argv, argc);
                    let dst_argv = core::slice::from_raw_parts_mut((*partial).argv, argc);
                    let _ = copy_values_into(src_argv, dst_argv);
                }
                (crate::value::typval_retired::reovim_value_partial_unref)(previous.cast());
            }
            (*result).kind=PARTIAL;(*result).data.pointer=partial.cast();
        }
    }
});

fn walk_scoped_tables<R>(
    key: &[u8],
    mut visit: impl FnMut(*mut HashTable, &[u8]) -> Option<R>,
) -> Option<R> {
    // SAFETY: `key` is a valid byte slice and closure frames in `current_call` are live on the main thread;
    // `ScopedCallGuard` restores `current_call`.
    unsafe {
        let saved = fn_host::current_call();
        if saved.is_null() || (*(*saved).function).scoped.is_null() {
            return None;
        }
        let _guard = ScopedCallGuard::new(saved);
        fn_host::set_current_call((*(*saved).function).scoped);
        while !fn_host::current_call().is_null() {
            let mut suffix = ptr::null();
            let mut dict = ptr::null_mut();
            let table = reovim_find_var_ht_dict(key.as_ptr(), key.len(), &mut suffix, &mut dict);
            if !table.is_null() && *suffix != 0 {
                let prefix_len = (suffix as usize).saturating_sub(key.as_ptr() as usize);
                let suffix_len = key.len().saturating_sub(prefix_len);
                let suffix_bytes = core::slice::from_raw_parts(suffix, suffix_len);
                if let Some(found) = visit(table, suffix_bytes) {
                    return Some(found);
                }
            }
            let cur = fn_host::current_call();
            let parent = (*(*cur).function).scoped;
            if cur == parent {
                break;
            }
            fn_host::set_current_call(parent);
        }
        None
    }
}

function!(find_hi_in_scoped_ht,reovim_user_find_hi_in_scoped_ht,(key:*const u8,out:*mut *mut HashTable)->*mut HashItem,{
    // SAFETY: `key` is a valid NUL-terminated string; `out` is valid when a match is found.
    unsafe {
        let key_bytes = CStr::from_ptr(key.cast()).to_bytes();
        let mut last = ptr::null_mut();
        walk_scoped_tables(key_bytes, |table, suffix| {
            let hash = reovim_base::hash::hash_bytes(suffix);
            let item = crate::hashtab::reovim_hash_lookup_host(
                (*table).array,
                (*table).mask,
                suffix.as_ptr(),
                suffix.len(),
                hash,
            );
            last = item;
            if (*item).is_live(crate::hashtab::removed()) {
                *out = table;
                Some(item)
            } else {
                None
            }
        })
        .unwrap_or(last)
    }
});
function!(find_var_in_scoped_ht,reovim_user_find_var_in_scoped_ht,(key:*const u8,length:usize,no_autoload:i32)->*mut DictItem,{
    // SAFETY: `key` has at least `length` readable bytes on the main thread.
    unsafe {
        let key_bytes = core::slice::from_raw_parts(key, length);
        let first = key_bytes.first().copied().map_or(0, i32::from);
        walk_scoped_tables(key_bytes, |table, suffix| {
            let item = reovim_find_var_in_ht(table, first, suffix.as_ptr(), suffix.len(), no_autoload);
            (!item.is_null()).then_some(item)
        })
        .unwrap_or(ptr::null_mut())
    }
});
fn mark_frame_gc_containers(fc: &mut Call, mark: i32) -> bool {
    // SAFETY: `fc` is an exclusively borrowed `Call` frame on the main editor thread.
    unsafe {
        gc::reovim_gc_hash(&raw mut fc.locals.table, mark, ptr::null_mut())
            || gc::reovim_gc_hash(&raw mut fc.args.table, mark, ptr::null_mut())
            || gc::reovim_gc_list(&raw mut fc.varargs, mark, ptr::null_mut())
    }
}

#[derive(Clone, Copy)]
enum CallChain {
    ActiveAndSaved,
    Previous,
}

fn walk_call_chain(chain: CallChain, mut visit: impl FnMut(&mut Call) -> bool) -> bool {
    // SAFETY: Walks live `current_call`, saved `funccal`, or `previous_call` chains on the main thread.
    unsafe {
        let mut walk_list = |mut fc: *mut Call| -> bool {
            while !fc.is_null() {
                if visit(&mut *fc) {
                    return true;
                }
                fc = (*fc).caller;
            }
            false
        };
        match chain {
            CallChain::ActiveAndSaved => {
                if walk_list(fn_host::current_call()) {
                    return true;
                }
                let mut entry = fn_host::stack_ptr();
                while !entry.is_null() {
                    if walk_list((*entry).top) {
                        return true;
                    }
                    entry = (*entry).next;
                }
                false
            }
            CallChain::Previous => walk_list(fn_host::previous_call()),
        }
    }
}

function!(safe set_ref_in_previous_funccal,reovim_user_set_ref_in_previous_funccal,(id:i32)->bool,{
    let mark = id + 1;
    walk_call_chain(CallChain::Previous, |fc| {
        fc.copy_id = mark;
        mark_frame_gc_containers(fc, mark)
    })
});
fn walk_call_stacks(visit: impl FnMut(&mut Call) -> bool) -> bool {
    walk_call_chain(CallChain::ActiveAndSaved, visit)
}

fn for_each_user_func(
    mut visit: impl FnMut(&Function, &CStr) -> core::ops::ControlFlow<bool>,
) -> bool {
    // SAFETY: Walks the main-thread user-function hash table while entries remain live.
    unsafe {
        let mut remaining = (*fn_host::table()).used;
        let mut item = (*fn_host::table()).array;
        while remaining > 0 {
            if (*item).is_live(crate::hashtab::removed()) {
                remaining -= 1;
                let fp = &*(*item)
                    .key
                    .byte_sub(offset_of!(Function, name))
                    .cast::<Function>();
                let key_cstr = CStr::from_ptr(name(fp).cast());
                if let core::ops::ControlFlow::Break(result) = visit(fp, key_cstr) {
                    return result;
                }
            }
            item = item.add(1);
        }
        false
    }
}

fn set_ref_in_func_scoped(fp: &Function, id: i32) -> bool {
    let mut abort = false;
    // SAFETY: `fp.scoped` chains live closure `Call` frames on the main editor thread.
    unsafe {
        let mut fc = fp.scoped;
        while !fc.is_null() {
            abort = abort || set_ref_in_funccal(&mut *fc, id);
            fc = (*(*fc).function).scoped;
        }
    }
    abort
}

fn set_ref_in_funccal(fc: &mut Call, id: i32) -> bool {
    if fc.copy_id == id {
        return false;
    }
    fc.copy_id = id;
    if mark_frame_gc_containers(fc, id) || vm::set_ref_in_slots(fc, id) {
        return true;
    }
    // SAFETY: `fc.function` is null or a live `Function` on the main thread.
    unsafe { fc.function.as_ref() }.is_some_and(|fp| set_ref_in_func_scoped(fp, id))
}
function!(safe set_ref_in_call_stack,reovim_user_set_ref_in_call_stack,(id:i32)->bool,{
    walk_call_stacks(|fc| set_ref_in_funccal(fc, id))
});
function!(safe set_ref_in_functions,reovim_user_set_ref_in_functions,(id:i32)->bool,{
    for_each_user_func(|fp, key_cstr| {
        if reovim_base::editor_globals::got_int() {
            core::ops::ControlFlow::Break(false)
        } else if !is_refcounted_func_name_bytes(key_cstr.to_bytes())
            && set_ref_in_func_scoped(fp, id)
        {
            core::ops::ControlFlow::Break(true)
        } else {
            core::ops::ControlFlow::Continue(())
        }
    })
});
function!(safe set_ref_in_func_args,reovim_user_set_ref_in_func_args,(id:i32)->bool,{
    // SAFETY: `fn_host::funcargs()` holds live `*mut Value` pointers during GC marking.
    unsafe {
        for &value in ga_ptrs::<Value>(&*fn_host::funcargs()) {
            if gc::reovim_gc_item(&*value, id, None, None) {
                return true;
            }
        }
        false
    }
});
function!(set_ref_in_func,reovim_user_set_ref_in_func,(key:*mut u8,fp:*mut Function,id:i32)->bool,{
    // SAFETY: `key` or `fp` is valid per the GC contract; `owned` is freed on drop.
    unsafe {
        if key.is_null() && fp.is_null() {
            return false;
        }
        let mut fp = fp;
        let mut owned = OwnedXString::null();
        let mut buffer = [0u8; 41];
        let mut error = FuncCallError::Ok.as_code();
        if fp.is_null() {
            let key = parser::reovim_fname_trans_sid(
                key,
                buffer.as_mut_ptr(),
                owned.slot_mut(),
                &mut error,
            );
            fp = find_func(key);
        }
        fp.as_ref()
            .is_some_and(|func| set_ref_in_func_scoped(func, id))
    }
});

#[repr(C)]
pub struct Deferred {
    name: *mut u8,
    args: [Value; 21],
    count: i32,
}
#[repr(C)]
pub struct ExceptionState {
    exception: *mut core::ffi::c_void,
    thrown: bool,
    rethrow: bool,
    try_level: i32,
    did_emsg: i32,
}
impl Default for ExceptionState {
    fn default() -> Self {
        Self {
            exception: ptr::null_mut(),
            thrown: false,
            rethrow: false,
            try_level: 0,
            did_emsg: 0,
        }
    }
}
/// Clears `Value` slots in reverse order (matching Vimscript frame teardown order).
fn clear_values_rev(values: &mut [Value]) {
    for slot in values.iter_mut().rev() {
        TypvalMut::from_mut(slot).clear();
    }
}

function!(safe can_add_defer,reovim_user_can_add_defer,()->bool,{
    if with_current_call(|_| ()).is_none() {
        argument_error(FuncArgError::DeferOutsideFunc, None);
        false
    } else {
        true
    }
});
function!(add_defer,reovim_user_add_defer,(key:*mut u8,count:i32,args:*mut Value)->(),{
    // SAFETY: `key` is a valid NUL-terminated string and `args` has `count` initialized `Value`s.
    unsafe {
        let key_bytes = CStr::from_ptr(key.cast()).to_bytes();
        let saved = OwnedXString::from_bytes(key_bytes).into_raw();
        let array = ptr::addr_of_mut!((*fn_host::current_call()).defer);
        if (*array).itemsize == 0 {
            garray::reovim_ga_init(array, size_of::<Deferred>() as i32, 10);
        }
        garray::reovim_ga_grow(array, 1);
        let item = &mut *(*array).data.cast::<Deferred>().add((*array).len as usize);
        (*array).len += 1;
        item.name = saved;
        item.count = count;
        let n = count.max(0) as usize;
        if n > 0 {
            let src_args = core::slice::from_raw_parts(args, n);
            item.args[..n].copy_from_slice(src_args);
        }
    }
});
fn handle_defer_one(fc: &mut Call) {
    // SAFETY: `fc` is a valid `Call` frame whose `defer` array holds `Deferred` records.
    unsafe {
        if fc.defer.len > 0 && !fc.defer.data.is_null() {
            let items = core::slice::from_raw_parts_mut(
                fc.defer.data.cast::<Deferred>(),
                fc.defer.len as usize,
            );
            for item in items.iter_mut().rev() {
                if !item.name.is_null() {
                    let mut execution = FuncExec::evaluated();
                    let mut result = empty_value();
                    let mut key = OwnedXString::from_raw(item.name);
                    item.name = ptr::null_mut();
                    let mut state = ExceptionState::default();
                    reovim_features::reovim_upcall_feat_ex_exception_state_save(
                        ptr::addr_of_mut!(state).cast(),
                    );
                    reovim_features::reovim_upcall_feat_ex_exception_state_clear();
                    call_func(
                        key.as_ptr(),
                        -1,
                        &mut result,
                        item.count,
                        item.args.as_mut_ptr(),
                        &mut execution,
                    );
                    reovim_features::reovim_upcall_feat_ex_exception_state_restore(
                        ptr::addr_of_mut!(state).cast(),
                    );
                    TypvalMut::from_mut(&mut result).clear();
                    key.clear();
                    let count = (item.count.max(0) as usize).min(item.args.len());
                    clear_values_rev(&mut item.args[..count]);
                }
            }
        }
        garray::reovim_ga_clear(&raw mut fc.defer);
    }
}
function!(safe invoke_all_defer,reovim_user_invoke_all_defer,()->(),{
    walk_call_stacks(|fc| {
        handle_defer_one(fc);
        false
    });
});

pub use reovim_user_invoke_all_defer as invoke_all_defer_native;
/// Pure Safe Rust validation and dispatch preparation for user-function calls.
/// Sets `*doesrange = true` when `FC_RANGE` is set, validates arity, and returns
/// `Ok(pass_selfdict)` or `Err(FuncCallError)`.
fn prepare_user_func_call(
    flags: i32,
    arg_len: i32,
    default_len: i32,
    has_varargs: bool,
    count: i32,
    has_selfdict: bool,
    doesrange: Option<&mut bool>,
) -> Result<bool, FuncCallError> {
    if flags & FC_RANGE != 0
        && let Some(slot) = doesrange
    {
        *slot = true;
    }
    let error = check_func_argcount(arg_len, default_len, has_varargs, count);
    if error != 0 {
        return Err(FuncCallError::from_code(error).unwrap_or(FuncCallError::Unknown));
    }
    let is_dict = flags & FC_DICT != 0;
    if is_dict && !has_selfdict {
        return Err(FuncCallError::DictWithoutDict);
    }
    Ok(is_dict)
}

unsafe fn call_user_func_check(
    fp: *mut Function,
    count: i32,
    args: *mut Value,
    result: &mut Value,
    execution: &mut FuncExec,
    selfdict: *mut Dict,
) -> i32 {
    // SAFETY: `fp` and `args` satisfy the user-function ABI contract on the main editor thread.
    unsafe {
        if (*fp).flags & FC_LUAREF != 0 {
            return retired::typval_exec_lua_callable((*fp).lua_ref, count, args, result);
        }
        if let Some((engine, id)) = (*fp).script_ref() {
            crate::upcalls_l6_api::reovim_upcall_l6a_call_script_ref(
                engine, id, count, args, result,
            );
            return FuncCallError::Ok.as_code();
        }
        match prepare_user_func_call(
            (*fp).flags,
            (*fp).args.len,
            (*fp).defaults.len,
            (*fp).varargs != 0,
            count,
            !selfdict.is_null(),
            execution.doesrange.as_mut(),
        ) {
            Err(err) => err.as_code(),
            Ok(pass_selfdict) => {
                call_user_func(
                    fp,
                    count,
                    args,
                    result,
                    execution.firstline,
                    execution.lastline,
                    if pass_selfdict {
                        selfdict
                    } else {
                        ptr::null_mut()
                    },
                );
                FuncCallError::Ok.as_code()
            }
        }
    }
}

/// Strips an explicit `g:` scope prefix from a function name slice when present.
#[inline]
fn strip_global_scope_prefix(name: &[u8]) -> &[u8] {
    name.strip_prefix(b"g:").unwrap_or(name)
}

/// Extracts the `/...` suffix of an `autoload/...` script path when present.
#[inline]
fn autoload_suffix_bytes(script_bytes: &[u8]) -> Option<&[u8]> {
    find_byte_offset(script_bytes, b'/').map(|off| &script_bytes[off..])
}

/// Pure Safe Rust combinator for partial-bound arguments and call-site arguments into `storage`.
/// Returns `Ok((copied_partial_count, total_count))` or `Err(FuncCallError::TooManyArgs)`.
fn combine_partial_and_call_args(
    partial_argc: i32,
    partial_argv: &[Value],
    input_count: i32,
    input: &[Value],
    storage: &mut [Value; 21],
) -> Result<(i32, i32), FuncCallError> {
    if partial_argc + input_count > 20 {
        return Err(FuncCallError::TooManyArgs);
    }
    let copied = copy_values_into(partial_argv, storage);
    let copy_len = input.len().min(storage.len().saturating_sub(copied));
    storage[copied..copied + copy_len].copy_from_slice(&input[..copy_len]);
    Ok((copied as i32, partial_argc + input_count))
}

fn prepend_base_into(
    base: &Value,
    external_src: Option<&[Value]>,
    in_place_len: usize,
    storage: &mut [Value; 21],
) -> (*mut Value, i32, i32) {
    let n = external_src.map_or(in_place_len, |s| s.len()).min(20);
    match external_src {
        Some(src) => storage[1..1 + n].copy_from_slice(&src[..n]),
        None => storage.copy_within(0..n, 1),
    }
    storage[0] = *base;
    (storage.as_mut_ptr(), (n + 1) as i32, 1)
}
function!(call_func,reovim_user_call_func,(key:*const u8,length:i32,result:*mut Value,input_count:i32,input:*mut Value,execution:*mut FuncExec)->i32,{
    // SAFETY: `key`, `result`, `input`, and `execution` satisfy the `call_func` ABI contract.
    unsafe {
        let result = &mut *result;
        let execution = &mut *execution;
        result.kind = UNKNOWN;
        let length = if length <= 0 {
            garray::string_len(key)
        } else {
            length as usize
        };
        let partial = execution.partial;
        let mut fp = if partial.is_null() {
            ptr::null_mut()
        } else {
            (*partial).func.cast::<Function>()
        };
        let mut owned = OwnedXString::null();
        let mut translated = OwnedXString::null();
        let mut buffer = [0u8; 41];
        let mut error = FuncCallError::Ok.as_code();
        let mut fname = ptr::null_mut();
        let mut diagnostic = key;
        if fp.is_null() {
            let key_slice = core::slice::from_raw_parts(key, length);
            if is_plain_ascii_ident(key_slice, buffer.len()) {
                buffer[..length].copy_from_slice(key_slice);
                buffer[length] = 0;
                fname = buffer.as_mut_ptr();
            } else {
                owned = OwnedXString::from_bytes(key_slice);
                fname = parser::reovim_fname_trans_sid(
                    owned.as_ptr(),
                    buffer.as_mut_ptr(),
                    translated.slot_mut(),
                    &mut error,
                );
            }
        }
        if let Some(doesrange) = execution.doesrange.as_mut() {
            *doesrange = false;
        }
        let mut count = input_count;
        let mut args = input;
        let mut selfdict = execution.selfdict;
        let mut storage = [empty_value(); 21];
        let argv = storage.as_mut_ptr();
        let mut copied = 0;
        let mut base_count = 0;
        let mut ret = 0;
        'dispatch: {
            if let Some(p) = partial.as_ref() {
                if !p.dict.is_null() && (selfdict.is_null() || !p.auto) {
                    selfdict = p.dict;
                }
                if error == FuncCallError::Ok.as_code() && p.argc > 0 {
                    let partial_argv = if p.argv.is_null() {
                        &[]
                    } else {
                        core::slice::from_raw_parts(p.argv, p.argc as usize)
                    };
                    let in_len = input_count.max(0) as usize;
                    let in_slice = if in_len > 0 && !input.is_null() {
                        core::slice::from_raw_parts(input, in_len)
                    } else {
                        &[]
                    };
                    match combine_partial_and_call_args(
                        p.argc,
                        partial_argv,
                        input_count,
                        in_slice,
                        &mut storage,
                    ) {
                        Ok((copied_now, total_count)) => {
                            copied += copied_now;
                            args = argv;
                            count = total_count;
                        }
                        Err(err) => {
                            error = err.as_code();
                            break 'dispatch;
                        }
                    }
                }
            }
            let prepend_base =
                |base: &Value, cur_args: *mut Value, cur_count: i32, buf: &mut [Value; 21]| {
                    let n = cur_count.max(0) as usize;
                    let ext = (!core::ptr::eq(cur_args, buf.as_ptr())
                        && n > 0
                        && !cur_args.is_null())
                    .then(|| core::slice::from_raw_parts(cur_args, n));
                    prepend_base_into(base, ext, n, buf)
                };
            if error == FuncCallError::Ok.as_code() && execution.evaluate {
                let resolved = if fp.is_null() {
                    let fname_bytes = CStr::from_ptr(fname.cast()).to_bytes();
                    strip_global_scope_prefix(fname_bytes).as_ptr()
                } else {
                    fname
                };
                *result = number_value(0);
                error = FuncCallError::Unknown.as_code();
                if partial == super::vars::lua_partial() {
                    if length > 0 {
                        error = FuncCallError::Ok.as_code();
                        if let Some(base) = execution.basetv.as_ref() {
                            (args, count, base_count) = prepend_base(base, args, count, &mut storage);
                        }
                        retired::nlua_typval_call(key, length, args, count, result);
                    } else {
                        owned.clear();
                        diagnostic = c"v:lua".as_ptr().cast();
                    }
                } else if !fp.is_null()
                    || !parser::is_builtin_function_bytes(CStr::from_ptr(resolved.cast()).to_bytes())
                {
                    if fp.is_null() {
                        fp = find_func(resolved);
                    }
                    if fp.is_null()
                        && crate::autocmd::retired::apply_autocmds(
                            retired::EVENT_FUNCUNDEFINED,
                            resolved.cast_mut(),
                            resolved.cast_mut(),
                            true,
                            ptr::null_mut(),
                        )
                        && !safe_tv::is_aborting()
                    {
                        fp = find_func(resolved);
                    }
                    if fp.is_null()
                        && crate::runtime::retired::c_script_autoload(
                            resolved,
                            garray::string_len(resolved),
                            true,
                        )
                        && !safe_tv::is_aborting()
                    {
                        fp = find_func(resolved);
                    }
                    if !fp.is_null() {
                        if (*fp).flags & FC_DELETED != 0 {
                            error = FuncCallError::Deleted.as_code();
                        } else {
                            if let Some(fill) = execution.argv_func {
                                count = fill(count, args, copied, fp.cast());
                            }
                            if let Some(base) = execution.basetv.as_ref() {
                                (args, count, base_count) =
                                    prepend_base(base, args, count, &mut storage);
                            }
                            error =
                                call_user_func_check(fp, count, args, result, execution, selfdict);
                        }
                    }
                } else if !execution.basetv.is_null() {
                    error = reovim_call_internal_method(
                        fname,
                        count,
                        args,
                        result,
                        execution.basetv,
                    );
                } else {
                    error = reovim_call_internal_func(fname, count, args, result);
                }
                safe_tv::update_force_abort();
            }
            if error == FuncCallError::Ok.as_code() {
                ret = 1;
            }
        }
        if !safe_tv::is_aborting() {
            let diag_ptr = if owned.is_null() {
                diagnostic
            } else {
                owned.as_ptr()
            };
            let diag_cstr = CStr::from_ptr(diag_ptr.cast());
            user_func_error(error, diag_cstr, execution.found_var);
        }
        let start = base_count as usize;
        let end = (base_count + copied) as usize;
        clear_values_rev(&mut storage[start..end]);
        ret
    }
});

function!(call_simple_luafunc,reovim_user_call_simple_luafunc,(key:*const u8,length:usize,result:*mut Value)->i32,{
    // SAFETY: `key` has `length` readable bytes and `result` is a valid `Value*`.
    unsafe {
        *result = number_value(0);
        let mut arg = empty_value();
        retired::nlua_typval_call(key,length,&mut arg,0,result);
        1
    }
});
function!(call_simple_func,reovim_user_call_simple_func,(key:*const u8,length:usize,result:*mut Value)->i32,{
    // SAFETY: `key` has `length` readable bytes and `result` is a valid `Value*`.
    unsafe {
        *result = number_value(0);
        let raw = core::slice::from_raw_parts(key, length);
        let owned = OwnedXString::from_bytes(cstr_prefix_before_nul(raw));
        let mut error=FuncCallError::Ok.as_code();let mut translated=OwnedXString::null();let mut buffer=[0u8;41];
        let fname = parser::reovim_fname_trans_sid(owned.as_ptr(), buffer.as_mut_ptr(), translated.slot_mut(), &mut error);
        let resolved = strip_global_scope_prefix(CStr::from_ptr(fname.cast()).to_bytes()).as_ptr();
        let fp=find_func(resolved);let mut ret=0;
        if fp.is_null(){ret=2;}else if (*fp).flags & FC_DELETED != 0{error=FuncCallError::Deleted.as_code();}else{
            let mut arg = empty_value();
            let mut execution = FuncExec::evaluated();
            error = call_user_func_check(fp, 0, &mut arg, &mut *result, &mut execution, ptr::null_mut());
            if error==FuncCallError::Ok.as_code(){ret=1;}
        }
        let owned_cstr = CStr::from_ptr(owned.as_ptr().cast());
        user_func_error(error, owned_cstr, false);
        ret
    }
});
function!(printable_func_name,reovim_user_printable_func_name,(fp:*mut Function)->*mut u8,{
    // SAFETY: `fp` is a valid `Function*`.
    unsafe {if (*fp).expanded_name.is_null(){name(fp)}else{(*fp).expanded_name}}
});
function!(translated_function_exists,reovim_user_translated_function_exists,(key:*const u8)->bool,{
    // SAFETY: `key` is a valid NUL-terminated function name.
    unsafe {
        if parser::is_builtin_function_bytes(CStr::from_ptr(key.cast()).to_bytes()) {
            !crate::value::expression::evaluator::vars::retired::builtin_lookup(key).is_null()
        } else {
            !find_func(key).is_null()
        }
    }
});

/// Whether `name`, which can be followed by a `(`, is a function or a variable that holds one.
pub(super) fn function_exists(name: &CStr) -> bool {
    let mut cursor = name.as_ptr().cast::<u8>().cast_mut();
    // SAFETY: `name` is NUL-terminated and only read; the cursor stays inside it.
    unsafe {
        let owned = OwnedXString::from_raw(trans_function_name(
            &mut cursor,
            false,
            7,
            ptr::null_mut(),
            ptr::null_mut(),
            None,
        ));
        cursor = crate::text::reovim_text_skipwhite(cursor);
        !owned.is_null()
            && matches!(*cursor, 0 | b'(')
            && translated_function_exists(owned.as_ptr())
    }
}
function!(safe get_lambda_name,reovim_user_get_lambda_name,()->NativeString,{
    let counter = fn_host::next_lambda_counter();
    // SAFETY: `fn_host::lambda_buffer()` has at least 30 writable bytes on the main thread.
    unsafe {
        let out = core::slice::from_raw_parts_mut(fn_host::lambda_buffer(), 30);
        let length = format_lambda_name_into(counter, out);
        NativeString{data:fn_host::lambda_buffer(),len:length}
    }
});
function!(register_luafunc,reovim_user_register_luafunc,(lua:i32)->*mut u8,{
    register_script_ref(crate::script::ScriptEngine::Lua, lua)
});

/// Allocates a new `Function` with the next `<lambda>{N}` name.
fn alloc_next_lambda_ufunc() -> &'static mut Function {
    let mut name_buf = [0u8; 32];
    let name_len = format_lambda_name_into(fn_host::next_lambda_counter(), &mut name_buf);
    alloc_ufunc(&name_buf[..name_len])
}

/// Registers a script-engine function reference in the main-thread user-function table,
/// taking ownership of `id`.
pub fn register_script_ref(engine: crate::script::ScriptEngine, id: i32) -> *mut u8 {
    let fp = alloc_next_lambda_ufunc();
    fp.refs = 1;
    fp.varargs = 1;
    fp.flags = match engine {
        crate::script::ScriptEngine::Native => FC_NATIVE_REF,
        crate::script::ScriptEngine::Lua => 0x800,
    };
    fp.calls = 0;
    fp.lua_ref = id;
    let fp_name = name(fp);
    // SAFETY: `fp` was just allocated by `alloc_ufunc` and is inserted into the live function table.
    unsafe {
        fp.script = *fn_host::script_context();
        crate::hashtab::reovim_hash_add(fn_host::table(), fp_name);
    }
    fp_name
}

function!(safe function_list_modified,reovim_user_function_list_modified,(previous:i32)->i32,{
    // SAFETY: Compares `fn_host::table().changed` on the editor main thread.
    let changed = unsafe { (*fn_host::table()).changed };
    if previous != changed {
        safe_tv::emit_error(c"E454: Function list was modified");
        1
    } else {
        0
    }
});

static FUNC_LINE_COPIES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Writes `{"line_copies":N,"slot_calls":S,"dict_calls":D}` to `RVI_USERFUNC_STATS_PATH`:
/// body lines copied for `do_cmdline`, and compiled calls with slot or `l:` dict locals.
pub fn dump_userfunc_stats() {
    if let Ok(path) = std::env::var("RVI_USERFUNC_STATS_PATH")
        && !path.is_empty()
    {
        let n = FUNC_LINE_COPIES.load(core::sync::atomic::Ordering::Relaxed);
        let (slots, dicts) = vm::call_stats();
        let json =
            format!("{{\"line_copies\":{n},\"slot_calls\":{slots},\"dict_calls\":{dicts}}}\n");
        let _ = std::fs::write(path, json);
    }
}

function!(extern get_func_line,reovim_user_get_func_line,(c:i32,cookie:*mut core::ffi::c_void,indent:i32,do_concat:bool)->*mut u8,{
    // SAFETY: `cookie` is a live `Call*` passed by `do_cmdline` on the editor main thread.
    unsafe {
        let _=(c,indent,do_concat);let fc=cookie.cast::<Call>();let fp=(*fc).function;
        if (*fc).debug_tick!=reovim_base::editor_globals::debug_tick() {
            (*fc).breakpoint=crate::value::expression::evaluator::debugger::retired::entry_dbg_find_breakpoint(false, name(fp), *retired::reovim_userfunc_source_line());(*fc).debug_tick= reovim_base::editor_globals::debug_tick();
        }
        if reovim_base::editor_globals::do_profiling()==1{crate::profile::reovim_profile_function_line_end(cookie);}
        let mut line=ptr::null_mut();
        if !func_aborted(&*fp) && (*fc).returned == 0 {
            while (*fc).line<(*fp).lines.len && (*(*fp).lines.data.cast::<*mut u8>().add((*fc).line as usize)).is_null(){(*fc).line+=1;}
            if (*fc).line<(*fp).lines.len {
                let source=*(*fp).lines.data.cast::<*mut u8>().add((*fc).line as usize);
                line = OwnedXString::from_bytes(CStr::from_ptr(source.cast()).to_bytes()).into_raw();
                FUNC_LINE_COPIES.fetch_add(1,core::sync::atomic::Ordering::Relaxed);(*fc).line+=1;*retired::reovim_userfunc_source_line()=(*fc).line;
                if reovim_base::editor_globals::do_profiling()==1{crate::profile::reovim_profile_function_line_start(cookie);}
            }
        }
        if (*fc).breakpoint!=0 && (*fc).breakpoint<=*retired::reovim_userfunc_source_line() {
            retired::reovim_userfunc_breakpoint(name(fp),*retired::reovim_userfunc_source_line());
            (*fc).breakpoint=crate::value::expression::evaluator::debugger::retired::entry_dbg_find_breakpoint(false, name(fp), *retired::reovim_userfunc_source_line());(*fc).debug_tick= reovim_base::editor_globals::debug_tick();
        }
        line
    }
});

/// Where a function named by an lvalue is: `dict` is null when that is not in a Dictionary, `item`
/// when the Dictionary does not have the key yet.
pub struct FunctionDict {
    dict: *mut Dict,
    new_key: *mut u8,
    item: *mut DictItem,
    /// Counted references that keep `dict` and the Partial there alive.
    owners: [OwnedValue; 2],
}
impl Default for FunctionDict {
    fn default() -> Self {
        Self {
            dict: ptr::null_mut(),
            new_key: ptr::null_mut(),
            item: ptr::null_mut(),
            owners: [OwnedValue::empty(), OwnedValue::empty()],
        }
    }
}
/// Encodes a leading `"<SNR>"` prefix into Vim's internal `[128, 253, 82]` byte sequence.
fn encode_snr_prefix_bytes(name: &[u8]) -> Vec<u8> {
    if let Some(rest) = name.strip_prefix(b"<SNR>") {
        let mut out = Vec::with_capacity(3 + rest.len());
        out.extend_from_slice(&[128, 253, 82]);
        out.extend_from_slice(rest);
        out
    } else {
        name.to_vec()
    }
}

#[inline]
fn is_script_sid_bytes(key: &[u8]) -> bool {
    key.first() == Some(&b's') || key.get(2).is_some_and(|b| b.eq_ignore_ascii_case(&b'I'))
}
function!(trans_function_name,reovim_user_trans_function_name,(cursor:*mut *mut u8,skip:bool,flags:i32,dict:*mut FunctionDict,partial:*mut *mut Partial,command:Option<&ExCommand>)->*mut u8,{
    // SAFETY: `cursor` points to a live command string cursor; `dict` and `partial` are null or valid.
    unsafe {
        if let Some(d) = dict.as_mut() {
            *d = FunctionDict::default();
        }
        let mut start = *cursor;
        let text_at = |at: *const u8| {
            command_text(command, at).unwrap_or_else(|| CStr::from_ptr(at.cast()))
        };
        let start_bytes = text_at(start).to_bytes();
        if start_bytes.starts_with(&[128, 253, 82]) {
            let (id_len, next_off) = crate::value::expression::scan_id_len_bytes(&start_bytes[3..]);
            *cursor = (*cursor).add(3 + next_off);
            return OwnedXString::from_bytes(&start_bytes[..3 + id_len]).into_raw();
        }
        let mut lead = parser::eval_fname_script_bytes(start_bytes);
        if lead > 2 {
            start = start.add(lead as usize);
        }
        let name_flags = if lead > 2 { 0 } else { 2 };
        let text = text_at(start);
        let mut source = Cursor::new(text);
        let resolved = if skip {
            lvalue::skip_lval(&mut source, name_flags);
            // A skipped name has an end but no length.
            let name = Name::Source { text, len: 0 };
            Ok(LValue {
                name,
                target: Target::Whole,
                ran_script: false,
            })
        } else {
            lvalue::get_lval(&mut source, lvalue::Purpose::Find, flags | 16, name_flags)
        };
        let end = start.add(source.pos());
        let mut output = ptr::null_mut();
        'translate: {
            if end == start && !matches!(resolved, Err(LvalueError::Invalid)) {
                if !skip {
                    argument_error(FuncArgError::FuncNameRequired, None);
                }
                break 'translate;
            }
            let lv = match resolved {
                Ok(lv) if !(lv.is_place() && (lead > 2 || lv.is_range())) => lv,
                Err(LvalueError::NameExpansion) => {
                    *cursor = end;
                    break 'translate;
                }
                other => {
                    if safe_tv::is_aborting() {
                        *cursor = reovim_find_name_end(start, ptr::null_mut(), ptr::null_mut(), 1)
                            .cast_mut();
                    } else if other.is_ok() {
                        argument_error(FuncArgError::InvalidArg, Some(text));
                    }
                    break 'translate;
                }
            };
            if lv.is_place() {
                // The value there, and the dictionary it is in.
                let (value, in_dict) = match &lv.target {
                    Target::Item { dict, item } => (Some(&(**item).value), Some((dict, *item))),
                    Target::NewKey { dict, .. } => (None, Some((dict, ptr::null_mut()))),
                    Target::ListItem { item, .. } => (Some(&(**item).value), None),
                    Target::Lua(value) => (Some(&**value), None),
                    _ => (None, None),
                };
                if let (Some(out), Some(value)) = (dict.as_mut(), value)
                    && value.kind == PARTIAL
                {
                    out.owners[1] = OwnedValue::copy_of(value);
                }
                if let (Some(out), Some((owner, item))) = (dict.as_mut(), in_dict) {
                    out.owners[0] = OwnedValue::copy_of(owner.as_ref());
                    out.dict = owner.dict_ptr().unwrap_or(ptr::null_mut());
                    out.item = item;
                    if let Target::NewKey { key, .. } = &lv.target {
                        out.new_key = OwnedXString::from_bytes(key.to_bytes()).into_raw();
                    }
                }
                let function = value.map(reovim_features::safe_facade::TypvalRef::from_ref);
                if let Some(value) = value
                    && value.kind == FUNC
                    && !value.data.string.is_null()
                {
                    let name = CStr::from_ptr(value.data.string.cast());
                    output = OwnedXString::from_bytes(name.to_bytes()).into_raw();
                    *cursor = end;
                } else if let Some(bound) = function
                    .and_then(|function| function.as_partial_ptr())
                    .map(|p| p.cast::<Partial>())
                {
                    if bound == super::vars::lua_partial() && *end == b'.' {
                        let rest = CStr::from_ptr(end.add(1).cast()).to_bytes();
                        let len = parser::check_luafunc_name_bytes(rest, true);
                        if len == 0 {
                            argument_error(FuncArgError::InvalidExpr, Some(c"v:lua"));
                            break 'translate;
                        }
                        output = OwnedXString::from_bytes(&rest[..len as usize]).into_raw();
                        *cursor = end.add(1 + len as usize);
                    } else {
                        let key_bytes = CStr::from_ptr(reovim_partial_name(bound).cast()).to_bytes();
                        output = OwnedXString::from_bytes(key_bytes).into_raw();
                        *cursor = end;
                    }
                    if let Some(p_out) = partial.as_mut() {
                        *p_out = bound;
                    }
                } else if !skip
                    && flags & 2 == 0
                    && (dict.is_null() || !matches!(lv.target, Target::NewKey { .. }))
                {
                    argument_error(FuncArgError::FuncrefRequired, None);
                } else {
                    *cursor = end;
                }
                break 'translate;
            }
            let mut name = lv.name.as_cstr().as_ptr().cast::<u8>().cast_mut();
            let mut name_len = lv.name.len();
            let expanded = lv.name.is_expanded().then(|| lv.name.as_cstr());
            let mut length;
            let mut resolved = ptr::null_mut();
            if expanded.is_some() {
                length = name_len as i32;
                resolved = parser::reovim_deref_func_name(
                    name,
                    &mut length,
                    partial,
                    flags & 4 != 0,
                    ptr::null_mut(),
                );
                if resolved == name {
                    resolved = ptr::null_mut();
                }
            } else if flags & 8 == 0 {
                length = end.offset_from(*cursor) as i32;
                resolved = parser::reovim_deref_func_name(
                    *cursor,
                    &mut length,
                    partial,
                    flags & 4 != 0,
                    ptr::null_mut(),
                );
                if resolved == *cursor {
                    resolved = ptr::null_mut();
                }
            }
            if !resolved.is_null() {
                let encoded =
                    encode_snr_prefix_bytes(CStr::from_ptr(resolved.cast()).to_bytes());
                output = OwnedXString::from_bytes(&encoded).into_raw();
                *cursor = end;
                break 'translate;
            }
            if let Some(expanded) = expanded {
                length = expanded.to_bytes().len() as i32;
                if lead <= 2 && expanded.to_bytes().starts_with(b"s:") {
                    name = name.add(2);
                    name_len -= 2;
                    length -= 2;
                    lead = 2;
                }
            } else {
                let lp_bytes = text_at(name).to_bytes();
                if lead == 2 || lp_bytes.starts_with(b"g:") {
                    name = name.add(2);
                    // Skipped names have an end pointer but get_lval leaves their length at zero.
                    if !skip {
                        name_len -= 2;
                    }
                }
                length = end.offset_from(name) as i32;
            }
            let prefix = if skip {
                Vec::new()
            } else if lead > 0 {
                let needs_sid = expanded
                    .is_some_and(|expanded| is_script_sid_bytes(expanded.to_bytes()))
                    || is_script_sid_bytes(text_at(*cursor).to_bytes());
                if needs_sid {
                    if *fn_host::script_id() <= 0 {
                        argument_error(FuncArgError::SidOutsideScript, None);
                        break 'translate;
                    }
                    format_sid_prefix(Some(*fn_host::script_id() as u32))
                } else {
                    format_sid_prefix(None)
                }
            } else {
                let name_slice = core::slice::from_raw_parts(name, name_len);
                // `g:a:b` ends the name at "a"; the colon after it still makes it a scope.
                let scoped = text_at(name).to_bytes().get(1) == Some(&b':');
                if flags & 1 == 0 && !scoped && parser::is_builtin_function_bytes(name_slice) {
                    argument_error(
                        FuncArgError::InvalidFuncNameStart,
                        Some(CStr::from_ptr(start.cast())),
                    );
                    break 'translate;
                }
                Vec::new()
            };
            if !skip && flags & 2 == 0 && flags & 8 == 0 {
                let check_len = name_len.min(end.offset_from(name).max(0) as usize);
                let name_slice = core::slice::from_raw_parts(name, check_len);
                if has_disallowed_colon(name_slice) {
                    argument_error(
                        FuncArgError::ColonInFuncName,
                        Some(CStr::from_ptr(start.cast())),
                    );
                    break 'translate;
                }
            }
            let name_slice = core::slice::from_raw_parts(name, length as usize);
            output = OwnedXString::from_parts(&prefix, name_slice).into_raw();
            *cursor = end;
        }
        output
    }
});

#[repr(C)]
pub struct ConditionalStack {
    flags: [i32; 50],
    pending: [u8; 50],
    values: [*mut core::ffi::c_void; 50],
    for_info: [*mut core::ffi::c_void; 50],
    line: [i32; 50],
    index: i32,
    loop_level: i32,
    try_level: i32,
    silent_list: *mut core::ffi::c_void,
    loop_flags: i32,
}
impl ConditionalStack {
    #[inline]
    pub(crate) const fn empty(try_level: i32) -> Self {
        Self {
            flags: [0; 50],
            pending: [0; 50],
            values: [ptr::null_mut(); 50],
            for_info: [ptr::null_mut(); 50],
            line: [0; 50],
            index: -1,
            loop_level: 0,
            try_level,
            silent_list: ptr::null_mut(),
            loop_flags: 0,
        }
    }
}
function!(do_return,reovim_user_do_return,(command:*mut core::ffi::c_void,reanimate:bool,is_cmd:bool,value:*mut core::ffi::c_void)->bool,{
    // SAFETY: `command` is a valid `ExCommand`; `stack` may be NULL for synthetic commands.
    unsafe {
        let stack = (*command.cast::<ExCommand>()).stack.cast::<ConditionalStack>();
        let mut value = value.cast::<Value>();
        let cur = fn_host::current_call();
        if reanimate {
            (*cur).returned = 0;
        }
        let index = if stack.is_null() {
            -1
        } else {
            crate::upcalls_features::reovim_upcall_feat_ex_cleanup_conditionals(stack.cast(), 0, 1)
        };
        if index >= 0 {
            let i = index as usize;
            (*stack).pending[i] = 24;
            if !is_cmd && !reanimate {
                (*stack).values[i] = value.cast();
            } else {
                if reanimate {
                    value = (*cur).result;
                }
                if let Some(src_val) = value.as_ref() {
                    let saved = crate::allocation::xcalloc(1, size_of::<Value>()).cast::<Value>();
                    *saved = *src_val;
                    (*stack).values[i] = saved.cast();
                } else {
                    (*stack).values[i] = ptr::null_mut();
                }
                if reanimate {
                    *(*cur).result = number_value(0);
                }
            }
            reovim_features::reovim_upcall_feat_ex_report_make_pending(24, value.cast());
        } else {
            (*cur).returned = 1;
            if !reanimate && let Some(src_val) = value.as_ref() {
                let result = &mut *(*cur).result;
                TypvalMut::from_mut(result).clear();
                *result = *src_val;
                if !is_cmd {
                    crate::allocation::xfree(value.cast());
                }
            }
        }
        index < 0
    }
});
function!(get_return_cmd,reovim_user_get_return_cmd,(value:*mut core::ffi::c_void)->*mut u8,{
    // SAFETY: `value` is null or a valid `Value*`; returned string is `xmalloc`-allocated.
    unsafe {
        let encoded = OwnedXString::from_raw(if value.is_null() {
            ptr::null_mut()
        } else {
            parser::reovim_encode_tv2echo(value.cast(), ptr::null_mut())
        });
        let encoded_bytes = if encoded.is_null() {
            None
        } else {
            Some(CStr::from_ptr(encoded.as_ptr().cast()).to_bytes())
        };
        let formatted = format_return_cmd_bytes(
            encoded_bytes,
            crate::value::expression::evaluator::userfunc::retired::IOSIZE,
        );
        OwnedXString::from_bytes(&formatted).into_raw()
    }
});
function!(callback_call_retnr,reovim_user_callback_call_retnr,(callback:*mut Callback,count:i32,args:*mut Value)->i64,{
    let mut result = empty_value();
    // SAFETY: `callback` and `args` satisfy the callback ABI contract.
    if unsafe { !reovim_callback_call(callback, count, args, &mut result) } {
        return -2;
    }
    let number = safe_tv::number_or_minus_one(&result);
    TypvalMut::from_mut(&mut result).clear();
    number
});

/// Pure Safe Rust arity check for `:defer` user functions.
#[inline]
fn check_user_func_defer_arity(fp: &Function, total: i32, key: &CStr) -> bool {
    let error = check_func_argcount(fp.args.len, fp.defaults.len, fp.varargs != 0, total);
    if error != 0 {
        user_func_error(error, key, false);
        false
    } else {
        true
    }
}

unsafe fn ex_defer_inner(
    key: *mut u8,
    cursor: &mut *mut u8,
    partial: Option<&Partial>,
    context: &mut EvalArg,
) -> bool {
    // SAFETY: `key` is a valid NUL-terminated string and `cursor` points into the command line.
    unsafe {
        if !can_add_defer() {
            return false;
        }
        let mut storage = [empty_value(); 21];
        let mut bound = 0usize;
        if let Some(p) = partial {
            if !p.dict.is_null() {
                argument_error(FuncArgError::DeferPartialWithDict, None);
                return false;
            }
            if p.argc > 0 && !p.argv.is_null() {
                let src_argv =
                    core::slice::from_raw_parts(p.argv, (p.argc as usize).min(storage.len()));
                bound = copy_values_into(src_argv, &mut storage);
            }
        }
        let (count, parsed) = with_cursor(cursor, None, |cursor| {
            let slots = &mut storage[bound.min(20)..20];
            parser::get_func_arguments(&super::EvaluatorFrame::new(), cursor, Some(context), slots)
        });
        let mut success = i32::from(parsed);
        let total = (count + bound) as i32;
        if success == 1 {
            let key_cstr = CStr::from_ptr(key.cast());
            if parser::is_builtin_function_bytes(key_cstr.to_bytes()) {
                let function =
                    crate::value::expression::evaluator::vars::retired::builtin_lookup(key);
                if function.is_null() {
                    user_func_error(FuncCallError::Unknown.as_code(), key_cstr, false);
                    success = 0;
                } else if reovim_check_internal_func(function, total) == -1 {
                    success = 0;
                }
            } else {
                let fp = find_func(key);
                if let Some(func) = fp.as_ref()
                    && !check_user_func_defer_arity(func, total, key_cstr)
                {
                    success = 0;
                }
            }
        }
        if success == 0 {
            let n = (total.max(0) as usize).min(storage.len());
            clear_values_rev(&mut storage[..n]);
            return false;
        }
        add_defer(key, total, storage.as_mut_ptr());
        true
    }
}

function!(safe free_all_functions,reovim_user_free_all_functions,()->(),{
    // SAFETY: Tears down all active `funccal`s and user functions during EXITFREE.
    unsafe {
        loop {
            let cur = fn_host::current_call();
            if cur.is_null() {
                break;
            }
            TypvalMut::from_mut(&mut *(*cur).result).clear();
            cleanup_function_call(cur);
            if fn_host::current_call().is_null() && !fn_host::stack_ptr().is_null() {
                restore_funccal();
            }
        }
        let mut remaining=1;
        while remaining>0{
            remaining=(*fn_host::table()).used;let mut item=(*fn_host::table()).array;
            while remaining>0{
                if (*item).is_live(crate::hashtab::removed()) {
                    let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                    if !is_refcounted_func_name_bytes(CStr::from_ptr(name(fp).cast()).to_bytes()){
                        let changed=(*fn_host::table()).changed;func_clear(&mut *fp,true);
                        if changed!=(*fn_host::table()).changed{break;}
                    }
                    remaining-=1;
                }
                item=item.add(1);
            }
        }
        let mut skipped=0;
        while (*fn_host::table()).used>skipped{
            let mut remaining=(*fn_host::table()).used;let mut item=(*fn_host::table()).array;
            while remaining>0{
                if (*item).is_live(crate::hashtab::removed()) {
                    remaining-=1;let fp=(*item).key.byte_sub(offset_of!(Function,name)).cast_mut().cast::<Function>();
                    if is_refcounted_func_name_bytes(CStr::from_ptr(name(fp).cast()).to_bytes()){skipped+=1;}
                    else{func_free(fp);skipped=0;break;}
                }
                item=item.add(1);
            }
        }
        if skipped==0{crate::hashtab::reovim_hash_clear(fn_host::table());}
    }
});

function!(emsg_funcname,reovim_user_emsg_funcname,(message:*const u8,key:*const u8)->(),{
    // SAFETY: `message` and `key` are valid NUL-terminated C strings.
    let (msg_cstr, key_cstr) = unsafe { (CStr::from_ptr(message.cast()), CStr::from_ptr(key.cast())) };
    emit_funcname_error(msg_cstr, key_cstr);
});
fn user_func_error(error: i32, key: &CStr, found_var: bool) {
    let Some(kind) = FuncCallError::from_code(error) else {
        return;
    };
    if kind == FuncCallError::Unknown && found_var {
        safe_tv::emit_string_error(c"E1085: Not a callable type: %s", key);
        return;
    }
    let message = match kind {
        FuncCallError::Unknown => c"E117: Unknown function: %s",
        FuncCallError::TooManyArgs => c"E118: Too many arguments for function: %s",
        FuncCallError::TooFewArgs => c"E119: Not enough arguments for function: %s",
        FuncCallError::SidOutsideScript => c"E120: Using <SID> not in a script context: %s",
        FuncCallError::DictWithoutDict => c"E725: Calling dict function without Dictionary: %s",
        FuncCallError::Deleted => c"E933: Function was deleted: %s",
        FuncCallError::CannotUseAsMethod => c"E276: Cannot use function as a method: %s",
        FuncCallError::Ok => return,
    };
    emit_funcname_error(message, key);
}

pub use crate::value::abi_types::ExCommand;
function!(ex_return,reovim_user_ex_return,(command:*mut ExCommand)->(),{
    // SAFETY: `command` is a valid `ExCommand*` on the main editor thread.
    unsafe {
        let arg=(*command).arg;let mut returning=false;
        if get_current_funccal().is_null() {
            safe_tv::emit_error(c"E133: :return not inside a function");
            return;
        }
        let mut context=EvalArg::parsing();context.flags=if (*command).skip!=0{0}else{1};
        let _skip_guard = ((*command).skip != 0).then(EmsgSkipGuard::enter);
        (*command).next=ptr::null_mut();let mut result = empty_value();
        if !matches!(*arg,0|b'|'|b'\n') && reovim_eval0(arg,&mut result,command.cast(),&mut context)!=0{
            if (*command).skip==0{returning=do_return(command.cast(),false,true,ptr::addr_of_mut!(result).cast());}
            else{TypvalMut::from_mut(&mut result).clear();}
        }else if (*command).skip==0{
            safe_tv::update_force_abort();if !safe_tv::is_aborting(){returning=do_return(command.cast(),false,true,ptr::null_mut());}
        }
        if returning{(*command).next=ptr::null_mut();}else if (*command).next.is_null(){(*command).next=super::eval_host::next_command(arg);}
        drop(_skip_guard);
        reovim_clear_evalarg(&mut context,command.cast());
    }
});
function!(ex_delfunction,reovim_user_ex_delfunction,(command:*mut ExCommand)->(),{
    // SAFETY: `command` is a valid `ExCommand*` on the main editor thread.
    unsafe {
        let mut cursor=(*command).arg;
        let mut dict = FunctionDict::default();
        let owned = OwnedXString::from_raw(trans_function_name(&mut cursor,(*command).skip!=0,0,&mut dict,ptr::null_mut(),command.as_ref()));
        let _new_key = OwnedXString::from_raw(dict.new_key);
        if owned.is_null(){if !dict.dict.is_null() && (*command).skip==0{argument_error(FuncArgError::FuncrefRequired,None);}return;}
        if !super::eval_host::ends_command(i32::from(*crate::text::reovim_text_skipwhite(cursor))){safe_tv::emit_string_error(c"E488: Trailing characters: %s", CStr::from_ptr(cursor.cast()));return;}
        (*command).next=super::eval_host::next_command(cursor);if !(*command).next.is_null(){*cursor=0;(*command).line_end=ptr::null_mut();}
        if (*owned.as_ptr()).is_ascii_digit() && dict.dict.is_null(){if (*command).skip==0{argument_error(FuncArgError::InvalidArg,Some(CStr::from_ptr((*command).arg.cast())));}return;}
        let fp=if (*command).skip==0{find_func(owned.as_ptr())}else{ptr::null_mut()};
        drop(owned);
        if (*command).skip!=0{return;}
        let cmd_arg = command_text(command.as_ref(), (*command).arg)
            .unwrap_or_else(|| CStr::from_ptr((*command).arg.cast()));
        if fp.is_null(){if (*command).force==0{safe_tv::emit_string_error(c"E130: Unknown function: %s", cmd_arg);}return;}
        if (*fp).calls>0{safe_tv::emit_string_error(c"E131: Cannot delete function %s: It is in use", cmd_arg);return;}
        if (*fp).refs>2{safe_tv::emit_string_error(c"Cannot delete function %s: It is being used internally", cmd_arg);return;}
        if !dict.dict.is_null(){crate::value::reovim_tv_dict_item_remove(dict.dict,dict.item);}
        else if (*fp).refs>if is_refcounted_func_name_bytes(CStr::from_ptr(name(fp).cast()).to_bytes()){0}else{1}{if func_remove(&*fp){(*fp).refs-=1;}(*fp).flags |= FC_DELETED;}
        else{func_clear_free(fp,false);}
    }
});

#[inline]
const fn copy_func_exec(src: &FuncExec) -> FuncExec {
    FuncExec {
        argv_func: src.argv_func,
        firstline: src.firstline,
        lastline: src.lastline,
        doesrange: src.doesrange,
        evaluate: src.evaluate,
        partial: src.partial,
        selfdict: src.selfdict,
        basetv: src.basetv,
        found_var: src.found_var,
    }
}

unsafe fn ex_call_inner(
    command: &ExCommand,
    key: *mut u8,
    cursor: &mut *mut u8,
    start: *mut u8,
    initial: &FuncExec,
    context: &mut EvalArg,
) -> bool {
    // SAFETY: `key`, `cursor`, `start`, and `initial` fields satisfy the `:call` ABI contract.
    unsafe {
        let mut line = command.firstline;
        let mut failed = false;
        while line <= command.lastline {
            if command.address_count > 0 {
                let line_count = crate::value::window::host::curbuf_live().map_or(0, |buf_ref| {
                    buf_ref.read(reovim_state::typed_refs::buf::LINES)
                });
                if line > line_count {
                    safe_tv::emit_error(c"E16: Invalid range");
                    break;
                }
                if let Some(mut win_ref) = crate::value::window::host::curwin_live_mut() {
                    win_ref.write(
                        reovim_state::typed_refs::win::CURSOR,
                        reovim_base::Position {
                            line,
                            col: 0,
                            extra: 0,
                        },
                    );
                }
            }
            let text =
                command_text(Some(command), start).unwrap_or_else(|| CStr::from_ptr(start.cast()));
            let mut at = Cursor::new(text);
            let mut range = false;
            let mut execution = copy_func_exec(initial);
            execution.doesrange = &mut range;
            let mut result = empty_value();
            let frame = super::EvaluatorFrame::new();
            let name = (CStr::from_ptr(key.cast()), -1);
            let called = {
                let context = Some(&mut *context);
                parser::get_func_tv(&frame, name, &mut result, &mut at, context, &mut execution)
            };
            let mut evaluate = EvalArg::parsing();
            evaluate.flags = 1;
            failed = !called
                || !parser::handle_subscript(
                    &frame,
                    &mut at,
                    &mut result,
                    Some(&mut evaluate),
                    true,
                );
            *cursor = start.add(at.pos());
            if failed {
                break;
            }
            TypvalMut::from_mut(&mut result).clear();
            if range || safe_tv::is_aborting() {
                break;
            }
            line += 1;
        }
        failed
    }
}
function!(ex_call,reovim_user_ex_call,(command:*mut ExCommand)->(),{
    // SAFETY: `command` is a valid `ExCommand*` on the main editor thread.
    unsafe {
        let cmd = &mut *command;
        let mut cursor = cmd.arg;
        let mut context = EvalArg::parsing();
        reovim_fill_evalarg_from_eap(&mut context, command.cast(), cmd.skip != 0);
        if cmd.skip != 0 {
            let mut result = empty_value();
            {
                let _skip_guard = EmsgSkipGuard::enter();
                if reovim_eval0(cmd.arg, &mut result, command.cast(), &mut context) != 0 {
                    TypvalMut::from_mut(&mut result).clear();
                }
            }
            reovim_clear_evalarg(&mut context, command.cast());
            return;
        }
        let mut dict = FunctionDict::default();
        let mut partial = ptr::null_mut();
        let owned = OwnedXString::from_raw(trans_function_name(
            &mut cursor,
            false,
            1,
            &mut dict,
            &mut partial,
            command.as_ref(),
        ));
        if !dict.new_key.is_null() {
            let new_key = OwnedXString::from_raw(dict.new_key);
            safe_tv::emit_string_error(
                c"E716: Key not present in Dictionary: \"%s\"",
                CStr::from_ptr(new_key.as_ptr().cast()),
            );
        }
        if owned.is_null() {
            return;
        }
        if let Some(d) = dict.dict.as_mut() {
            d.refs += 1;
        }
        let mut len = garray::string_len(owned.as_ptr()) as i32;
        let mut found = false;
        let key = parser::reovim_deref_func_name(
            owned.as_ptr().cast_mut(),
            &mut len,
            if partial.is_null() {
                &mut partial
            } else {
                ptr::null_mut()
            },
            false,
            &mut found,
        );
        let start = crate::text::reovim_text_skipwhite(cursor);
        'execute: {
            if *start != b'(' {
                safe_tv::emit_string_error(
                    c"E107: Missing parentheses: %s",
                    CStr::from_ptr(cmd.arg.cast()),
                );
                break 'execute;
            }

            let failed = if cmd.index
                == crate::value::expression::evaluator::userfunc::retired::CMD_DEFER
            {
                cursor = start;
                !ex_defer_inner(key, &mut cursor, partial.as_ref(), &mut context)
            } else {
                let mut execution = FuncExec::evaluated();
                execution.partial = partial;
                execution.selfdict = dict.dict;
                execution.firstline = cmd.firstline;
                execution.lastline = cmd.lastline;
                execution.found_var = found;
                ex_call_inner(cmd, key, &mut cursor, start, &execution, &mut context)
            };
            let in_try = !cmd.stack.is_null()
                && (*cmd.stack.cast::<ConditionalStack>()).try_level > 0;
            if (!safe_tv::is_aborting() || reovim_base::editor_globals::did_throw()) && (!failed || in_try) {
                if !super::eval_host::ends_command(i32::from(*cursor)) {
                    if !failed && !safe_tv::is_aborting() {
                        reovim_base::editor_globals::set_emsg_severe(1);
                        safe_tv::emit_string_error(
                            c"E488: Trailing characters: %s",
                            CStr::from_ptr(cursor.cast()),
                        );
                    }
                } else {
                    cmd.next = super::eval_host::next_command(cursor);
                }
            }
            reovim_clear_evalarg(&mut context, command.cast());
        }
        crate::value::reovim_tv_dict_unref(dict.dict);
    }
});

use crate::text::reovim_text_skipwhite as body_white;
/// Matches `input` against an Ex command name prefix of at least `min` bytes,
/// ensuring the match is not followed by an ASCII letter. On match, returns
/// the byte offset after skipping trailing ASCII spaces and tabs.
#[inline]
fn match_ex_cmd_bytes(input: &[u8], cmd: &[u8], min: usize) -> Option<usize> {
    let matched = input
        .iter()
        .zip(cmd.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let next = input.get(matched).copied().unwrap_or(0);
    if matched >= min && !next.is_ascii_alphabetic() {
        Some(matched + skip_ascii_ws(&input[matched..]))
    } else {
        None
    }
}

/// Matches `:append`, `:change`, or `:insert` (min 1 char) followed by a command delimiter.
#[inline]
fn match_body_text_cmd_bytes(input: &[u8]) -> Option<usize> {
    [b"append".as_slice(), b"change", b"insert"]
        .into_iter()
        .find_map(|cmd| {
            let off = match_ex_cmd_bytes(input, cmd, 1)?;
            matches!(
                input.get(off).copied().unwrap_or(0),
                0 | b' ' | b'\t' | b'\n' | b'!' | b'|'
            )
            .then_some(off)
        })
}

/// Safe Rust heredoc language command matcher (`py`/`py3`/`pyx`, `pe`, `tc`, `lua`, `rub`, `mz`).
#[inline]
fn heredoc_language_bytes(line: &[u8]) -> bool {
    let b2 = line.get(2).copied().unwrap_or(0);
    let b3 = line.get(3).copied().unwrap_or(0);
    (line.starts_with(b"py")
        && (!b2.is_ascii_alphanumeric()
            || b2 == b't'
            || (matches!(b2, b'3' | b'x') && !b3.is_ascii_alphabetic())))
        || (line.starts_with(b"pe") && (!b2.is_ascii_alphabetic() || b2 == b'r'))
        || (line.starts_with(b"tc") && (!b2.is_ascii_alphabetic() || b2 == b'l'))
        || (line.starts_with(b"lua") && !b3.is_ascii_alphabetic())
        || (line.starts_with(b"rub") && (!b3.is_ascii_alphabetic() || b3 == b'y'))
        || (line.starts_with(b"mz") && (!b2.is_ascii_alphabetic() || b2 == b's'))
}

#[inline]
fn starts_with_keyword_delim(slice: &[u8], word: &[u8]) -> bool {
    slice.starts_with(word)
        && matches!(
            slice.get(word.len()).copied().unwrap_or(0),
            0 | b' ' | b'\t'
        )
}

#[inline]
fn matches_heredoc_marker(
    line_bytes: &[u8],
    marker: &[u8],
    trimmed: Option<&[u8]>,
    heredoc: bool,
) -> bool {
    let candidate = match trimmed {
        None => Some(line_bytes),
        // C: `is_heredoc && skipwhite(theline) == theline` — a `:let =<< trim` marker may sit
        // unindented at column 0.
        Some(_) if heredoc && !matches!(line_bytes.first(), Some(b' ' | b'\t')) => Some(line_bytes),
        Some(prefix_bytes) => line_bytes.strip_prefix(prefix_bytes),
    };
    candidate == Some(marker)
}

/// Counts leading `' '`, `'\t'`, and `':'` bytes before a `:function` body command.
#[inline]
fn skip_cmd_prefix_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t' | b':'))
        .count()
}

/// Counts leading ASCII spaces and tabs.
#[inline]
fn skip_ascii_ws(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count()
}

/// Counts leading non-whitespace bytes (stopping before `' '`, `'\t'`, or NUL).
#[inline]
fn skip_non_ascii_ws(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|&&b| !matches!(b, b' ' | b'\t' | 0))
        .count()
}

/// Returns the leading indentation slice of a line.
#[inline]
fn leading_indent(line_bytes: &[u8]) -> &[u8] {
    &line_bytes[..skip_ascii_ws(line_bytes)]
}

/// Returns the leading non-whitespace token of `bytes`.
#[inline]
fn take_non_ws(bytes: &[u8]) -> &[u8] {
    &bytes[..skip_non_ascii_ws(bytes)]
}

/// Classifies the tail after `:endfunction` as `(after_bang_offset, is_pipe, has_extra_text)`.
#[inline]
fn parse_endfunction_tail(bytes: &[u8]) -> (usize, bool, bool) {
    let after_bang = usize::from(bytes.first() == Some(&b'!'));
    let rest = &bytes[after_bang..];
    let is_pipe = rest.first() == Some(&b'|');
    let has_extra = !is_pipe && !matches!(rest.first().copied().unwrap_or(0), 0 | b'"');
    (after_bang, is_pipe, has_extra)
}

/// Parsed heredoc end-marker and optional `trim` prefix for a `:function` body line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HeredocSpec {
    marker: Vec<u8>,
    trimmed: Option<Vec<u8>>,
}

/// Pure Safe Rust parser for embedded-language heredocs (`py3 << [trim] [MARKER]`, etc.).
fn parse_lang_heredoc_bytes(cmd_bytes: &[u8], line_bytes: &[u8]) -> Option<HeredocSpec> {
    let after_cmd = &cmd_bytes[skip_non_ascii_ws(cmd_bytes)..];
    let arg_bytes = &after_cmd[skip_ascii_ws(after_cmd)..];
    if !arg_bytes.starts_with(b"<<") || !heredoc_language_bytes(cmd_bytes) {
        return None;
    }
    let after_op = &arg_bytes[2..];
    let mut rest = &after_op[skip_ascii_ws(after_op)..];
    let mut trimmed = None;
    if starts_with_keyword_delim(rest, b"trim") {
        let after_trim = &rest[4..];
        rest = &after_trim[skip_ascii_ws(after_trim)..];
        trimmed = Some(leading_indent(line_bytes).to_vec());
    }
    let marker = if rest.is_empty() {
        b".".to_vec()
    } else {
        take_non_ws(rest).to_vec()
    };
    Some(HeredocSpec { marker, trimmed })
}

/// Pure Safe Rust parser for `let`/`const` `=<< [trim] [eval] [MARKER]` heredocs.
fn parse_assign_heredoc_bytes(after_op: &[u8], line_bytes: &[u8]) -> HeredocSpec {
    let (consumed, has_trim) = parse_heredoc_modifiers(after_op);
    let trimmed = has_trim.then(|| leading_indent(line_bytes).to_vec());
    let marker = take_non_ws(&after_op[consumed..]).to_vec();
    HeredocSpec { marker, trimmed }
}

/// Pure Safe Rust parser for `=<< [trim] [eval]` heredoc modifiers.
/// Returns `(consumed_bytes, has_trim)`.
fn parse_heredoc_modifiers(bytes: &[u8]) -> (usize, bool) {
    let mut pos = 0usize;
    let mut has_trim = false;
    loop {
        pos += skip_ascii_ws(&bytes[pos..]);
        let rest = &bytes[pos..];
        if starts_with_keyword_delim(rest, b"trim") {
            pos += 4;
            has_trim = true;
        } else if starts_with_keyword_delim(rest, b"eval") {
            pos += 4;
        } else {
            break;
        }
    }
    pos += skip_ascii_ws(&bytes[pos..]);
    (pos, has_trim)
}

#[inline]
fn adjust_body_indent(indent: i32, p_bytes: &[u8]) -> i32 {
    if indent > 2 && p_bytes.starts_with(b"end") {
        indent - 2
    } else if p_bytes.starts_with(b"if")
        || p_bytes.starts_with(b"wh")
        || p_bytes.starts_with(b"for")
        || p_bytes.starts_with(b"try")
    {
        indent + 2
    } else {
        indent
    }
}

unsafe fn get_function_body(
    command: &mut ExCommand,
    lines: &mut GArray,
    mut input: *mut u8,
    to_free: &mut *mut u8,
    show: bool,
) -> bool {
    // SAFETY: `command.getline`, `input`, and `to_free` satisfy the `:function` body reader ABI contract.
    unsafe {
        let mut wait = reovim_base::editor_globals::need_wait_return();
        let mut indent = 2;
        let mut nesting = 0;
        let mut marker: Option<Vec<u8>> = None;
        let mut trimmed: Option<Vec<u8>> = None;
        let mut heredoc = false;
        let mut concatenate = true;
        let mut result = false;
        'body: loop {
            if reovim_base::editor_globals::key_typed() {
                reovim_base::editor_globals::set_msg_scroll(1);
                wait = false;
            }
            reovim_base::editor_globals::set_need_wait_return(false);
            let line;
            if !input.is_null() {
                line = input;
                let input_bytes = CStr::from_ptr(input.cast()).to_bytes();
                if let Some(nl_off) = find_byte_offset(input_bytes, b'\n') {
                    let end = input.add(nl_off);
                    *end = 0;
                    input = end.add(1);
                } else {
                    input = input.add(input_bytes.len());
                }
            } else {
                crate::allocation::xfree((*to_free).cast());
                line = if let Some(get) = command.getline {
                    get(i32::from(b':'), command.cookie, indent, concatenate)
                } else {
                    retired::getcmdline(i32::from(b':'), 0, indent, concatenate)
                };
                *to_free = line;
            }
            if reovim_base::editor_globals::key_typed() {
                reovim_base::editor_globals::set_lines_left(*fn_host::rows() - 1);
            }
            if line.is_null() {
                if let Some(ref m) = marker {
                    if let Ok(c_marker) = std::ffi::CString::new(m.as_slice()) {
                        safe_tv::emit_string_error(
                            c"E1145: Missing heredoc end marker: %s",
                            &c_marker,
                        );
                    }
                } else {
                    safe_tv::emit_error(c"E126: Missing :endfunction");
                }
                break 'body;
            }
            if show {
                retired::ui_ext_cmdline_block_append(indent as usize, line);
            }
            let sourced = retired::get_sourced_lnum(command.getline, command.cookie);
            let current = *retired::reovim_userfunc_source_line();
            let offset = if current < sourced {
                sourced - current
            } else {
                0
            };
            let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
            if let Some(ref m) = marker {
                if matches_heredoc_marker(line_bytes, m, trimmed.as_deref(), heredoc) {
                    marker = None;
                    trimmed = None;
                    concatenate = true;
                    heredoc = false;
                }
            } else {
                let mut p = line.add(skip_cmd_prefix_len(line_bytes));
                let p_initial_bytes = CStr::from_ptr(p.cast()).to_bytes();
                if let Some(off) = match_ex_cmd_bytes(p_initial_bytes, b"endfunction", 4) {
                    p = p.add(off);
                    let outer = nesting == 0;
                    nesting -= 1;
                    if outer {
                        let (after_bang, is_pipe, has_extra) =
                            parse_endfunction_tail(CStr::from_ptr(p.cast()).to_bytes());
                        p = p.add(after_bang);
                        let next = if is_pipe {
                            p.add(1)
                        } else if !input.is_null() && *body_white(input) != 0 {
                            input
                        } else {
                            ptr::null_mut()
                        };
                        if next.is_null() && has_extra && host_verbose() > 0 {
                            end_warning((!p.is_null()).then(|| CStr::from_ptr(p.cast())));
                        }
                        if !next.is_null() {
                            command.next = next;
                            if !(*to_free).is_null() {
                                crate::allocation::xfree((*command.command_line).cast());
                                *command.command_line = *to_free;
                                *to_free = ptr::null_mut();
                            }
                        }
                        if reovim_base::editor_globals::did_emsg() == 0 {
                            result = true;
                        }
                        break 'body;
                    }
                }
                let p_bytes = CStr::from_ptr(p.cast()).to_bytes();
                indent = adjust_body_indent(indent, p_bytes);
                if let Some(off) = match_ex_cmd_bytes(p_bytes, b"function", 2) {
                    p = p.add(off);
                    if *p == b'!' {
                        p = body_white(p.add(1));
                    }
                    p = p.add(
                        parser::eval_fname_script_bytes(CStr::from_ptr(p.cast()).to_bytes())
                            as usize,
                    );
                    let _ignored = OwnedXString::from_raw(trans_function_name(
                        &mut p,
                        true,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        None,
                    ));
                    if *body_white(p) == b'(' {
                        if nesting == 49 {
                            safe_tv::emit_error(c"E1058: Function nesting too deep");
                        } else {
                            nesting += 1;
                            indent += 2;
                        }
                    }
                }
                p = p.add(
                    reovim_base::ex_scan::skip_ex_range(CStr::from_ptr(p.cast()).to_bytes()).0,
                );
                if let Some(off) = match_body_text_cmd_bytes(CStr::from_ptr(p.cast()).to_bytes()) {
                    p = p.add(off);
                    marker = Some(b".".to_vec());
                }
                let p_cmd_bytes = CStr::from_ptr(p.cast()).to_bytes();
                if let Some(spec) = parse_lang_heredoc_bytes(p_cmd_bytes, line_bytes) {
                    marker = Some(spec.marker);
                    trimmed = spec.trimmed;
                    concatenate = false;
                    heredoc = true;
                }
                if !heredoc {
                    let mut arg = p;
                    let matched_let_or_const =
                        if let Some(off) = match_ex_cmd_bytes(p_cmd_bytes, b"let", 2) {
                            arg = arg.add(off);
                            true
                        } else if let Some(off) = match_ex_cmd_bytes(p_cmd_bytes, b"const", 5) {
                            p = p.add(off);
                            true
                        } else {
                            false
                        };
                    if matched_let_or_const {
                        let mut count = 0;
                        let mut semicolon = 0;
                        arg = skip_var_list_text(
                            CStr::from_ptr(arg.cast()),
                            &mut count,
                            &mut semicolon,
                            true,
                        )
                        .map_or(ptr::null(), |end| arg.add(end).cast_const())
                        .cast_mut();
                        if !arg.is_null() {
                            arg = body_white(arg);
                        }
                        if !arg.is_null()
                            && CStr::from_ptr(arg.cast()).to_bytes().starts_with(b"=<<")
                        {
                            let spec = parse_assign_heredoc_bytes(
                                CStr::from_ptr(arg.add(3).cast()).to_bytes(),
                                line_bytes,
                            );
                            marker = Some(spec.marker);
                            trimmed = spec.trimmed;
                            concatenate = false;
                            heredoc = true;
                        }
                    }
                }
            }
            let copy = OwnedXString::from_bytes(line_bytes).into_raw();
            ga_push_ptr(lines, copy);
            for _ in 0..offset {
                ga_push_ptr(lines, ptr::null_mut::<u8>());
            }
            if !input.is_null() && *input == 0 {
                input = ptr::null_mut();
            }
        }
        reovim_base::editor_globals::set_need_wait_return(
            reovim_base::editor_globals::need_wait_return() | wait,
        );
        result
    }
}

/// Pure Safe Rust formatter for `:function` header output (`function[!] name(args) [flags]\0`).
fn format_func_head_bytes(
    display_name: &[u8],
    args: &[&[u8]],
    defaults: &[&[u8]],
    varargs: bool,
    flags: i32,
    indent: bool,
    force: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    if indent {
        out.extend_from_slice(b"   ");
    }
    out.extend_from_slice(if force { b"function! " } else { b"function " });
    out.extend_from_slice(display_name);
    out.push(b'(');
    let first_default = args.len().saturating_sub(defaults.len());
    for (index, arg_name) in args.iter().enumerate() {
        if index != 0 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(arg_name);
        if index >= first_default {
            out.extend_from_slice(b" = ");
            out.extend_from_slice(defaults[index - first_default]);
        }
    }
    if varargs {
        if !args.is_empty() {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(b"...");
    }
    out.push(b')');
    for (flag, word) in [
        (FC_ABORT, b" abort".as_slice()),
        (FC_RANGE, b" range"),
        (FC_DICT, b" dict"),
        (FC_CLOSURE, b" closure"),
    ] {
        if flags & flag != 0 {
            out.extend_from_slice(word);
        }
    }
    out.push(0);
    out
}

fn list_func_head(fp: &Function, indent: bool, force: bool) -> i32 {
    let args = func_str_array(fp, FuncArray::Args);
    let defaults = func_str_array(fp, FuncArray::Defaults);
    // SAFETY: `fn_host::table()`, `fp.expanded_name`/`name(fp)`, and message output routines are live on the main thread.
    unsafe {
        let changed = (*fn_host::table()).changed;
        crate::message::reovim_msg_start();
        if function_list_modified(changed) != 0 {
            return 0;
        }
        let display_ptr = if fp.expanded_name.is_null() {
            name(fp)
        } else {
            fp.expanded_name
        };
        let display_name = CStr::from_ptr(display_ptr.cast()).to_bytes();
        let header = format_func_head_bytes(
            display_name,
            &args,
            &defaults,
            fp.varargs != 0,
            fp.flags,
            indent,
            force,
        );
        crate::message::reovim_msg_puts(header.as_ptr());
        crate::message::reovim_msg_clr_eos();
        if host_verbose() > 0 {
            retired::last_set_msg(fp.script);
        }
        1
    }
}
fn list_functions(mut regexp: Option<&mut RegMatch>) {
    // SAFETY: `regexp` is `None` or a valid `RegMatch`; reads `fn_host::table().changed` on the main thread.
    unsafe {
        let changed = (*fn_host::table()).changed;
        crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        for_each_user_func(|fp, key_cstr| {
            if reovim_base::editor_globals::got_int() {
                return core::ops::ControlFlow::Break(false);
            }
            let key_bytes = key_cstr.to_bytes();
            let key_ptr = key_cstr.as_ptr().cast::<u8>();
            let show = match regexp.as_deref_mut() {
                None => {
                    !crate::message::reovim_message_filtered(key_ptr)
                        && !is_refcounted_func_name_bytes(key_bytes)
                }
                Some(re) => {
                    !key_bytes.first().is_some_and(u8::is_ascii_digit)
                        && crate::regex::boundaries::reovim_regex_exec(
                            core::ptr::from_mut(re).cast(),
                            key_ptr,
                            0,
                        )
                }
            };
            if show
                && (list_func_head(fp, false, false) == 0 || function_list_modified(changed) != 0)
            {
                core::ops::ControlFlow::Break(false)
            } else {
                core::ops::ControlFlow::Continue(())
            }
        });
    }
}
/// Pure Safe Rust padding-space count for `:function` line numbers (`< 10` => 2, `< 100` => 1).
#[inline]
const fn line_number_pad_spaces(index: usize) -> usize {
    if index < 9 {
        2
    } else if index < 99 {
        1
    } else {
        0
    }
}

unsafe fn list_one_function(
    command: &mut ExCommand,
    key: *mut u8,
    cursor: *mut u8,
) -> *mut Function {
    // SAFETY: `key` and `cursor` satisfy the `:function` listing ABI contract on the main thread.
    unsafe {
        if !super::eval_host::ends_command(i32::from(*body_white(cursor))) {
            safe_tv::emit_string_error(
                c"E488: Trailing characters: %s",
                CStr::from_ptr(cursor.cast()),
            );
            return ptr::null_mut();
        }
        command.next = super::eval_host::next_command(cursor);
        if command.skip != 0 || reovim_base::editor_globals::got_int() {
            return ptr::null_mut();
        }
        let fp = find_func(key);
        if fp.is_null() {
            emit_funcname_error(c"E123: Undefined function: %s", CStr::from_ptr(key.cast()));
            return ptr::null_mut();
        }
        let changed = (*fn_host::table()).changed;
        crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        if list_func_head(&*fp, command.force == 0, command.force != 0) == 0 {
            return fp;
        }
        for (idx, &line_ptr) in ga_ptrs::<u8>(&(*fp).lines).iter().enumerate() {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            if !line_ptr.is_null() {
                let index = idx as i32;
                crate::message::reovim_msg_putchar(i32::from(b'\n'));
                if command.force == 0 {
                    crate::message::reovim_msg_outnum(index + 1);
                    for _ in 0..line_number_pad_spaces(idx) {
                        crate::message::reovim_msg_putchar(i32::from(b' '));
                    }
                    if function_list_modified(changed) != 0 {
                        break;
                    }
                }
                crate::message::reovim_msg_prt_line(line_ptr, false);
                crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
            }
        }
        if !reovim_base::editor_globals::got_int() {
            crate::message::reovim_msg_putchar(i32::from(b'\n'));
            if function_list_modified(changed) == 0 {
                crate::message::reovim_msg_puts(if command.force != 0 {
                    c"endfunction".as_ptr().cast()
                } else {
                    c"   endfunction".as_ptr().cast()
                });
            }
        }
        fp
    }
}
/// Pure Safe Rust formatter turning `s:name` or `<SID>name` into `<SNR>{id}_name`.
fn format_scriptlocal_funcname_bytes(key: &[u8], script_id: u32) -> Option<Vec<u8>> {
    let suffix = key
        .strip_prefix(b"s:")
        .or_else(|| key.strip_prefix(b"<SID>"))?;
    let prefix = format!("<SNR>{script_id}_");
    let mut out = Vec::with_capacity(prefix.len() + suffix.len());
    out.extend_from_slice(prefix.as_bytes());
    out.extend_from_slice(suffix);
    Some(out)
}

function!(get_scriptlocal_funcname,reovim_user_get_scriptlocal_funcname,(key:*mut u8)->*mut u8,{
    // SAFETY: `key` is NULL or a valid NUL-terminated C string; returned buffer is `xmalloc`-allocated.
    unsafe {
        if key.is_null() {
            return ptr::null_mut();
        }
        let key_bytes = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
        if !key_bytes.starts_with(b"s:") && !key_bytes.starts_with(b"<SID>") {
            return ptr::null_mut();
        }
        let id = *fn_host::script_id();
        if id <= 0 || id > *fn_host::script_count() {
            argument_error(FuncArgError::SidOutsideScript, None);
            return ptr::null_mut();
        }
        let formatted = format_scriptlocal_funcname_bytes(key_bytes, id as u32).unwrap();
        OwnedXString::from_bytes(&formatted).into_raw()
    }
});

/// The function behind `{args -> body}`, as a new partial. `uses_locals` says that the body names
/// variables of the function being defined in.
fn new_lambda(args: OwnedStringGArray, body: &[u8], uses_locals: bool) -> *mut Partial {
    let mut flags = if body.windows(2).any(|v| v == b"a:") {
        0
    } else {
        FC_NOARGS
    };
    let line = OwnedXString::from_parts(b"return ", body).into_raw();
    // SAFETY: the function and the partial are new and owned here; the function table, script
    // context and source line are main-thread statics.
    unsafe {
        let fp = alloc_next_lambda_ufunc();
        let fp_ptr = core::ptr::from_mut(fp);
        let mut lines = OwnedStringGArray::empty();
        garray::reovim_ga_init(lines.as_mut_ptr(), size_of::<*mut u8>() as i32, 1);
        ga_push_ptr(&mut *lines.as_mut_ptr(), line);
        fp.refs = 1;
        crate::hashtab::reovim_hash_add(fn_host::table(), name(fp));
        fp.args = args.into_raw();
        garray::reovim_ga_init(&raw mut fp.defaults, size_of::<*mut u8>() as i32, 1);
        let line_count = lines.len();
        fp.lines = lines.into_raw();
        if fn_host::has_current_call() && uses_locals {
            flags |= FC_CLOSURE;
            register_closure(fp);
        } else {
            fp.scoped = ptr::null_mut();
        }
        if retired::prof_def_func() {
            crate::profile::reovim_profile_function_init(fp_ptr.cast());
        }
        if reovim_base::editor_globals::sandbox() != 0 {
            flags |= FC_SANDBOX;
        }
        fp.varargs = 1;
        fp.flags = flags;
        fp.calls = 0;
        ptr::copy_nonoverlapping(fn_host::script_context(), &raw mut fp.script, 1);
        fp.script.line += *retired::reovim_userfunc_source_line() - line_count;
        let partial = crate::allocation::xcalloc(1, size_of::<Partial>()).cast::<Partial>();
        (*partial).func = fp_ptr.cast();
        (*partial).refs = 1;
        partial
    }
}

/// `{args -> body}`. `None` when the text at the cursor is no lambda; the cursor then stays there.
pub(super) fn get_lambda_tv(
    cursor: &mut Cursor<'_>,
    result: &mut Value,
    evaluate: bool,
) -> Option<bool> {
    let mut probe = *cursor;
    probe.advance_white(1);
    if !get_function_args(&mut probe, b'-', None, None, None, true) || probe.peek() != b'>' {
        return None;
    }
    let mut args = OwnedStringGArray::empty();
    let uses_locals = core::cell::Cell::new(false);
    // SAFETY: the slot is a main-thread static; the guard restores it before `uses_locals` ends.
    let _local_guard = LocalUsageGuard::new(unsafe { *fn_host::local_usage() });
    cursor.advance_white(1);
    // SAFETY: `args` is initialized and not borrowed otherwise.
    let names = evaluate.then(|| unsafe { &mut *args.as_mut_ptr() });
    if !get_function_args(cursor, b'-', names, None, None, false) || cursor.peek() != b'>' {
        return Some(false);
    }
    if evaluate {
        // SAFETY: as above.
        unsafe { *fn_host::local_usage() = uses_locals.as_ptr() };
    }
    cursor.advance_white(1);
    let start = *cursor;
    if !super::skip_expression(&super::EvaluatorFrame::new(), cursor) {
        return Some(false);
    }
    let body = cursor.since(start);
    cursor.skip_white();
    if cursor.peek() != b'}' {
        safe_tv::emit_string_error(c"E451: Expected }: %s", cursor.rest());
        return Some(false);
    }
    cursor.advance(1);
    if evaluate {
        result.data.pointer = new_lambda(args, body, uses_locals.get()).cast();
        result.kind = PARTIAL;
    }
    Some(true)
}

function!(save_function_name,reovim_user_save_function_name,(cursor:*mut *mut u8,skip:bool,flags:i32,dict:*mut FunctionDict)->*mut u8,{
    // SAFETY: `cursor` points to a live command string cursor; `dict` is null or valid.
    unsafe {
        let mut p = *cursor;
        let saved;
        if CStr::from_ptr(p.cast()).to_bytes().starts_with(b"<lambda>") {
            p = p.add(8);
            crate::value::expression::text::reovim_getdigits(&mut p, false, 0);
            let len = p.offset_from(*cursor).max(0) as usize;
            saved = OwnedXString::from_bytes(core::slice::from_raw_parts(*cursor, len)).into_raw();
            if let Some(d) = dict.as_mut() {
                *d = FunctionDict::default();
            }
        } else {
            saved = trans_function_name(&mut p, skip, flags, dict, ptr::null_mut(), None);
        }
        *cursor = p;
        saved
    }
});
unsafe fn list_functions_matching_pat(command: &ExCommand) -> *mut u8 {
    // SAFETY: `command.arg` is a valid NUL-terminated string starting with `/`.
    unsafe {
        let start = command.arg.add(1);
        let mut cursor = crate::regex::boundaries::reovim_regex_skip(start, i32::from(b'/'), 1);
        if command.skip == 0 {
            let len = cursor.offset_from(start) as usize;
            let pattern = &CStr::from_ptr(start.cast()).to_bytes()[..len];
            let program = super::lvalue::with_terminated(pattern, |pattern| {
                crate::regex::reovim_vim_regcomp(pattern.as_ptr().cast(), 1)
            })
            .cast::<core::ffi::c_void>();
            if !program.is_null() {
                let mut regexp = RegMatch::new(program, host_ignorecase());
                list_functions(Some(&mut regexp));
                crate::regex::boundaries::reovim_regex_free_program(regexp.program.cast());
            }
        }
        if *cursor == b'/' {
            cursor = cursor.add(1);
        }
        cursor
    }
}
fn insert_nr_arg(
    fixed_slots: &mut [FixedItem<21>; 12],
    fixed: &mut usize,
    table: &mut HashTable,
    key: &[u8],
    number: i64,
) {
    let item = argument_slot(fixed_slots, fixed, key);
    // SAFETY: `table` is an initialized argument `HashTable` and `item` is a live `DictItem`.
    unsafe {
        crate::hashtab::reovim_hash_add(table, ptr::addr_of_mut!((*item).key).cast());
        (*item).value = number_value(number);
        (*item).value.lock = 2;
    }
}

#[repr(C)]
pub struct BufferBlock {
    next: *mut BufferBlock,
    length: usize,
    bytes: [u8; 1],
}
impl Default for BufferBlock {
    fn default() -> Self {
        Self {
            next: ptr::null_mut(),
            length: 0,
            bytes: [0],
        }
    }
}
#[repr(C)]
pub struct BufferHeader {
    first: BufferBlock,
    current: *mut BufferBlock,
    index: usize,
    space: usize,
    new_block: bool,
}
impl Default for BufferHeader {
    fn default() -> Self {
        Self {
            first: BufferBlock::default(),
            current: ptr::null_mut(),
            index: 0,
            space: 0,
            new_block: false,
        }
    }
}
#[repr(C)]
#[derive(Default)]
pub struct SavedRedo {
    current: BufferHeader,
    previous: BufferHeader,
}
fn verbose_value(value: &mut Value, returning: bool) {
    // SAFETY: `value` is a valid mutable Value on the main editor thread.
    unsafe {
        reovim_base::editor_globals::add_emsg_off(1);
        let owned = OwnedXString::from_raw(parser::reovim_encode_tv2string(value, ptr::null_mut()));
        reovim_base::editor_globals::add_emsg_off(-1);
        if !owned.is_null() {
            let mut buffer = [0u8; 480];
            let mut display = owned.as_ptr();
            if retired::vim_strsize(owned.as_ptr()) > 80 {
                retired::trunc_string(owned.as_ptr(), buffer.as_mut_ptr(), 80, buffer.len() as i32);
                display = buffer.as_ptr();
            }
            if returning {
                retired::print_message(3, Some(CStr::from_ptr(display.cast())), 0);
            } else {
                crate::message::reovim_msg_puts(display);
            }
        }
    }
}
fn argument_slot(
    fixed_slots: &mut [FixedItem<21>; 12],
    index: &mut usize,
    key: &[u8],
) -> *mut DictItem {
    if let Some(slot) = fixed_slots.get_mut(*index).filter(|_| key.len() <= 20) {
        *index += 1;
        slot.flags = 5;
        slot.key[..key.len()].copy_from_slice(key);
        slot.key[key.len()] = 0;
        core::ptr::from_mut(slot).cast::<DictItem>()
    } else {
        // SAFETY: `key` is a valid byte slice of `key.len()` bytes on the main thread.
        unsafe {
            let item = crate::value::reovim_tv_dict_item_alloc_len(key.as_ptr(), key.len());
            (*item).flags |= 5;
            item
        }
    }
}
enum ProfileCaller<'a> {
    None,
    SameAsCallee,
    Distinct(&'a mut Function),
}

/// Pure Safe Rust profiling accumulator for user-function call completion.
fn record_profile_call_timing(
    fp: &mut Function,
    caller: ProfileCaller<'_>,
    elapsed: u64,
    start_profile: bool,
) {
    fp.time_total = fp.time_total.wrapping_add(elapsed);
    if elapsed > fp.time_children {
        fp.time_self = fp
            .time_self
            .wrapping_add(elapsed)
            .wrapping_sub(fp.time_children);
    }
    match caller {
        ProfileCaller::SameAsCallee if fp.profiling != 0 => {
            fp.time_children = fp.time_children.wrapping_add(elapsed);
            fp.line_children = fp.line_children.wrapping_add(elapsed);
        }
        ProfileCaller::Distinct(caller_fp) if caller_fp.profiling != 0 => {
            caller_fp.time_children = caller_fp.time_children.wrapping_add(elapsed);
            caller_fp.line_children = caller_fp.line_children.wrapping_add(elapsed);
        }
        ProfileCaller::None | ProfileCaller::SameAsCallee | ProfileCaller::Distinct(_) => {}
    }
    if start_profile {
        fp.profiling = 0;
    }
}

function!(call_user_func,reovim_user_call_user_func,(fp:*mut Function,count:i32,args:*mut Value,result:*mut Value,firstline:i32,lastline:i32,selfdict:*mut Dict)->(),{
    // SAFETY: `fp`, `args`, `result`, and `selfdict` satisfy the user-function invocation ABI contract.
    unsafe {
        let depth = fn_host::depth();
        if i64::from(depth)>=reovim_base::option_values::MAXFUNCDEPTH.get()||reovim_base::main_stack::is_exhausted(){safe_tv::emit_error(c"E132: Function call depth is higher than 'maxfuncdepth'");*result = number_value(-1);return;}
        fn_host::set_depth(depth + 1);crate::search::patterns::retired::entry_save_search_patterns();let mut redo = SavedRedo::default();let saved_redo=!retired::ins_compl_active();
        if saved_redo{retired::saveRedobuff(ptr::addr_of_mut!(redo).cast());}
        (*fp).calls+=1;crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();let fc=create_funccal(fp,result);
        (*fc).level= reovim_base::editor_globals::ex_nesting_level();(*fc).breakpoint=crate::value::expression::evaluator::debugger::retired::entry_dbg_find_breakpoint(false, name(fp), 0);(*fc).debug_tick= reovim_base::editor_globals::debug_tick();
        garray::reovim_ga_init(ptr::addr_of_mut!((*fc).functions),size_of::<*mut Function>() as i32,1);
        let lambda=CStr::from_ptr(name(fp).cast()).to_bytes().starts_with(b"<lambda>");let mut fixed=0;
        reovim_init_var_dict(ptr::addr_of_mut!((*fc).locals),ptr::addr_of_mut!((*fc).local_scope).cast(),2);
        if !selfdict.is_null(){
            let item=argument_slot(&mut (*fc).fixed,&mut fixed,b"self");
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).locals.table),ptr::addr_of_mut!((*item).key).cast());
            (*item).value.kind=DICT;(*item).value.lock=0;(*item).value.data.dict=selfdict;(*selfdict).refs+=1;
        }
        reovim_init_var_dict(ptr::addr_of_mut!((*fc).args),ptr::addr_of_mut!((*fc).arg_scope).cast(),1);
        if (*fp).flags & FC_NOARGS == 0 {
            insert_nr_arg(&mut (*fc).fixed, &mut fixed, &mut (*fc).args.table, b"0", i64::from((count - (*fp).args.len).max(0)));
        }
        (*fc).args.lock=2;
        if (*fp).flags & FC_NOARGS == 0{
            let item=argument_slot(&mut (*fc).fixed,&mut fixed,b"000");
            crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).args.table),ptr::addr_of_mut!((*item).key).cast());
            (*item).value.kind=LIST;(*item).value.lock=2;(*item).value.data.list=ptr::addr_of_mut!((*fc).varargs);
        }
        (*fc).varargs.init_static();(*fc).varargs.lock=2;
        if (*fp).flags & FC_NOARGS == 0 {
            for (key, value) in [(b"firstline".as_slice(), firstline), (b"lastline".as_slice(), lastline)] {
                insert_nr_arg(&mut (*fc).fixed, &mut fixed, &mut (*fc).args.table, key, i64::from(value));
            }
        }
        let mut defaults=[ptr::null_mut::<Value>();20];let mut defaults_len=0;let mut failed_default=false;let mut index=0;
        let fp_args = ga_ptrs::<u8>(&(*fp).args);
        let fp_defaults = ga_ptrs::<u8>(&(*fp).defaults);
        while index<count || index<(*fp).args.len{
            let argument=index-(*fp).args.len;let mut default = number_value(-1);let mut is_default=false;let local;
            let formatted;
            let key_slice: &[u8] = if argument<0{
                let key = fp_args[index as usize];
                local=lambda;
                is_default=argument+(*fp).defaults.len>=0 && index>=count;
                if is_default{
                    let mut expression = fp_defaults[(argument + (*fp).defaults.len) as usize];let mut context=EvalArg::parsing();context.flags=1;
                    if reovim_eval1(&mut expression,&mut default,&mut context)==0{failed_default=true;break;}
                }
                CStr::from_ptr(key.cast()).to_bytes()
            }else{
                if (*fp).flags & FC_NOARGS != 0{break;}
                local=false;
                formatted = format!("{}", (argument + 1) as u32);
                formatted.as_bytes()
            };
            let item=argument_slot(&mut (*fc).fixed,&mut fixed,key_slice);let tv=ptr::addr_of_mut!((*item).value);
            *tv = if is_default { default } else { *args.add(index as usize) };
            (*tv).lock = 2;
            if is_default{defaults[defaults_len]=tv;defaults_len+=1;}
            if local{clone_value_in_place(&mut *tv);crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).locals.table),ptr::addr_of_mut!((*item).key).cast());}
            else{crate::hashtab::reovim_hash_add(ptr::addr_of_mut!((*fc).args.table),ptr::addr_of_mut!((*item).key).cast());}
            if let Some(arg_item) = (argument >= 0)
                .then(|| (*fc).arg_items.get_mut(argument as usize))
                .flatten()
            {
                arg_item.value = *args.add(index as usize);
                arg_item.value.lock = 2;
                (*fc).varargs.append_item(arg_item);
            }
            index+=1;
        }
        reovim_base::editor_globals::adjust_redrawing_disabled(1);let sandbox=(*fp).flags & FC_SANDBOX != 0;if sandbox{reovim_base::editor_globals::adjust_sandbox(1);}
        retired::estack_push_ufunc(fp.cast(),1);
        if host_verbose()>=12{
            reovim_base::editor_globals::adjust_no_wait_return(1);retired::verbose_enter_scroll();retired::print_message(0,None,0);
            if host_verbose() >= 14 {
                let arg_slice = if count <= 0 || args.is_null() {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(args, count as usize)
                };
                crate::message::reovim_msg_puts(c"(".as_ptr().cast());
                for (i, value) in arg_slice.iter_mut().enumerate() {
                    if i > 0 {
                        crate::message::reovim_msg_puts(c", ".as_ptr().cast());
                    }
                    if let Some(crate::value::ScalarSnapshot::Number(n)) = value.scalar_snapshot() {
                        crate::message::reovim_msg_outnum(n as i32);
                    } else {
                        verbose_value(value, false);
                    }
                }
                crate::message::reovim_msg_puts(c")".as_ptr().cast());
            }
            crate::message::reovim_msg_puts(c"\n".as_ptr().cast());retired::verbose_leave_scroll();reovim_base::editor_globals::adjust_no_wait_return(-1);
        }
        let profiling=reovim_base::editor_globals::do_profiling()==1;let start_profile=profiling && (*fp).profiling==0 && crate::value::expression::evaluator::debugger::retired::entry_has_profiling(false, name(fp), ptr::null_mut());
        if start_profile{crate::profile::reovim_profile_function_init(fp.cast());}
        let profile_call=profiling && ((*fp).profiling!=0 || (!(*fc).caller.is_null() && (*(*(*fc).caller).function).profiling!=0));
        let mut call_start=0;if profile_call{(*fp).time_count+=1;call_start=retired::profile_start();(*fp).time_children=0;}
        let mut wait_start: u64 = 0;if profiling{retired::script_prof_save(&mut wait_start);}
        let context = *fn_host::script_context();
        *fn_host::script_context().cast_mut() = (*fp).script;
        let saved_error = reovim_base::editor_globals::take_did_emsg();
        if failed_default && ((*fp).flags & FC_ABORT != 0 || reovim_base::editor_globals::trylevel()>0){reovim_base::editor_globals::set_did_emsg(1);}
        else if lambda{if let Some(&line_ptr) = ga_ptrs::<u8>(&(*fp).lines).first() {let mut expression=line_ptr.add(7);reovim_base::editor_globals::add_ex_nesting_level(1);let mut eval=EvalArg::parsing();eval.flags=1;reovim_eval1(&mut expression,result,&mut eval);reovim_base::editor_globals::add_ex_nesting_level(-1);}}
        else if !vm::try_run(&mut *fc, &*fp, if count <= 0 || args.is_null() { &[] } else { core::slice::from_raw_parts(args, count as usize) }){crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline(ptr::null_mut(), Some(reovim_user_get_func_line), fc.cast(), retired::DOCMD_FUNC_FLAGS);}
        if let Some(cur) = fn_host::current_call().as_mut() {
            handle_defer_one(cur);
        }
        reovim_base::editor_globals::adjust_redrawing_disabled(-1);
        if (reovim_base::editor_globals::did_emsg()!=0 && (*fp).flags & FC_ABORT != 0) || (*result).kind==UNKNOWN{TypvalMut::from_mut(&mut *result).clear();*result = number_value(-1);}
        if profile_call{
            let elapsed=retired::profile_sub_wait(wait_start,retired::profile_end(call_start));
            let caller = if (*fc).caller.is_null() {
                ProfileCaller::None
            } else {
                let caller_fp = (*(*fc).caller).function;
                if core::ptr::eq(caller_fp, fp) {
                    ProfileCaller::SameAsCallee
                } else {
                    ProfileCaller::Distinct(&mut *caller_fp)
                }
            };
            record_profile_call_timing(&mut *fp, caller, elapsed, start_profile);
        }
        if host_verbose()>=12{
            reovim_base::editor_globals::adjust_no_wait_return(1);retired::verbose_enter_scroll();
            if safe_tv::is_aborting(){retired::print_message(1,None,0);}else if let Some(crate::value::ScalarSnapshot::Number(n)) = (*(*fc).result).scalar_snapshot(){retired::print_message(2,None,n);}else{verbose_value(&mut *(*fc).result,true);}
            crate::message::reovim_msg_puts(c"\n".as_ptr().cast());retired::verbose_leave_scroll();reovim_base::editor_globals::adjust_no_wait_return(-1);
        }
        retired::estack_pop();
        *fn_host::script_context().cast_mut() = context;
        if profiling{retired::script_prof_restore(&wait_start);}
        if sandbox{reovim_base::editor_globals::adjust_sandbox(-1);}
        if host_verbose()>=12 && !retired::reovim_userfunc_source_name().is_null(){reovim_base::editor_globals::adjust_no_wait_return(1);retired::verbose_enter_scroll();retired::print_message(4,None,0);crate::message::reovim_msg_puts(c"\n".as_ptr().cast());retired::verbose_leave_scroll();reovim_base::editor_globals::adjust_no_wait_return(-1);}
        reovim_base::editor_globals::set_did_emsg(reovim_base::editor_globals::did_emsg() | saved_error);fn_host::set_depth(fn_host::depth() - 1);for value in &defaults[..defaults_len]{TypvalMut::from_mut(&mut **value).clear();}cleanup_function_call(fc);
        (*fp).calls-=1;if (*fp).calls<=0 && (*fp).refs<=0{func_clear_free(fp,false);}
        if saved_redo{retired::restoreRedobuff(ptr::addr_of_mut!(redo).cast());}crate::search::patterns::retired::entry_restore_search_patterns();
    }
});

#[inline]
fn find_byte_offset(bytes: &[u8], byte: u8) -> Option<usize> {
    bytes.iter().position(|&b| b == byte)
}

/// An empty name passes, as in nvim: `:function g:()` defines one.
fn is_valid_funcname_suffix(arg_bytes: &[u8]) -> bool {
    let base_off = if arg_bytes.first() == Some(&128) {
        find_byte_offset(arg_bytes, b'_').map_or(3, |off| off + 1)
    } else {
        0
    };
    let base = &arg_bytes[base_off..];
    base.first().is_none_or(|&b| {
        crate::value::expression::is_name_start_char(i32::from(b as i8))
            && base[1..]
                .iter()
                .all(|&c| crate::value::expression::is_name_char(i32::from(c as i8)))
    })
}

/// Pure Safe Rust helper extracting the suffix of `source_bytes` matching `autoload_suffix_bytes(script_bytes)`.
#[inline]
fn autoload_tail_candidate<'a, 'b>(
    source_bytes: &'a [u8],
    script_bytes: &'b [u8],
) -> Option<(&'b [u8], &'a [u8])> {
    let suffix = autoload_suffix_bytes(script_bytes)?;
    let tail_start = source_bytes.len().checked_sub(suffix.len())?;
    (tail_start > 0).then(|| (suffix, &source_bytes[tail_start..]))
}

function!(ex_function,reovim_user_ex_function,(command:*mut ExCommand)->(),{
    // SAFETY: `command` is a valid `ExCommand*` on the main editor thread.
    unsafe {
        let cmd = &mut *command;
        if super::eval_host::ends_command(i32::from(*cmd.arg)) {
            if cmd.skip == 0 {
                list_functions(None);
            }
            cmd.next = super::eval_host::next_command(cmd.arg);
            return;
        }
        if *cmd.arg == b'/' {
            let cursor = list_functions_matching_pat(cmd);
            cmd.next = super::eval_host::next_command(cursor);
            return;
        }
        let mut cursor = cmd.arg;
        let mut dictionary = FunctionDict::default();
        let mut key = OwnedXString::from_raw(save_function_name(
            &mut cursor,
            cmd.skip != 0,
            4,
            &mut dictionary,
        ));
        let _new_key = OwnedXString::from_raw(dictionary.new_key);
        let entry_key;
        let paren = find_byte_offset(CStr::from_ptr(cursor.cast()).to_bytes(), b'(').is_some();
        if key.is_null() && (dictionary.dict.is_null() || !paren) && cmd.skip == 0 {
            if !safe_tv::is_aborting() {
                if !dictionary.new_key.is_null() {
                    safe_tv::emit_string_error(
                        c"E716: Key not present in Dictionary: \"%s\"",
                        CStr::from_ptr(dictionary.new_key.cast()),
                    );
                }
                return;
            }
            cmd.skip = 1;
        }
        let saved_error = reovim_base::editor_globals::take_did_emsg();
        let mut fp = ptr::null_mut();
        let mut overwrite = false;
        let mut show = false;
        let mut line_free = OwnedXString::null();
        let mut args = OwnedStringGArray::empty();
        let mut defaults = OwnedStringGArray::empty();
        let mut lines = OwnedStringGArray::empty();
        'define: {
            if !paren {
                list_one_function(cmd, key.as_mut_ptr(), cursor);
                break 'define;
            }
            cursor = body_white(cursor);
            if *cursor != b'(' {
                if cmd.skip == 0 {
                    safe_tv::emit_string_error(
                        c"E124: Missing '(': %s",
                        CStr::from_ptr(cmd.arg.cast()),
                    );
                    break 'define;
                }
                if let Some(off) = find_byte_offset(CStr::from_ptr(cursor.cast()).to_bytes(), b'(') {
                    cursor = cursor.add(off);
                }
            }
            cursor = body_white(cursor.add(1));
            garray::reovim_ga_init(args.as_mut_ptr(), size_of::<*mut u8>() as i32, 3);
            garray::reovim_ga_init(lines.as_mut_ptr(), size_of::<*mut u8>() as i32, 3);
            if cmd.skip == 0 {
                let arg = if !key.is_null() {
                    key.as_ptr()
                } else {
                    dictionary.new_key
                };
                if !arg.is_null()
                    && dictionary
                        .item
                        .as_ref()
                        .is_none_or(|di| {
                            !matches!(
                                reovim_features::safe_facade::TypvalRef::from_ref(&di.value).kind(),
                                reovim_features::safe_facade::TypvalKind::Func
                                    | reovim_features::safe_facade::TypvalKind::Partial
                            )
                        })
                    && arg != dictionary.new_key
                {
                    let arg_cstr = CStr::from_ptr(arg.cast());
                    if !is_valid_funcname_suffix(arg_cstr.to_bytes()) {
                        emit_funcname_error(c"E475: Invalid argument: %s", arg_cstr);
                        break 'define;
                    }
                }
                if !dictionary.dict.is_null() && (*dictionary.dict).scope == 2 {
                    safe_tv::emit_error(c"E862: Cannot use g: here");
                    break 'define;
                }
            }
            let mut varargs = 0;
            if !with_cursor(&mut cursor, None, |cursor| {
                get_function_args(
                    cursor,
                    b')',
                    Some(&mut *args.as_mut_ptr()),
                    Some(&mut varargs),
                    Some(&mut *defaults.as_mut_ptr()),
                    cmd.skip != 0,
                )
            }) {
                break 'define;
            }
            if reovim_base::editor_globals::key_typed() && retired::reovim_userfunc_command_ui() {
                show = true;
                retired::ui_ext_cmdline_block_append(0, cmd.command);
            }
            let cursor_bytes = CStr::from_ptr(cursor.cast()).to_bytes();
            let (mut flags, consumed, closure_err) =
                parse_func_flags_bytes(cursor_bytes, fn_host::has_current_call());
            cursor = cursor.add(consumed);
            if closure_err {
                emit_funcname_error(
                    c"E932: Closure function should not be at top level: %s",
                    if key.is_null() {
                        c""
                    } else {
                        CStr::from_ptr(key.as_ptr().cast())
                    },
                );
                break 'define;
            }
            let input = if *cursor == b'\n' {
                cursor.add(1)
            } else {
                ptr::null_mut()
            };
            if input.is_null()
                && !matches!(*cursor, 0 | b'"')
                && cmd.skip == 0
                && reovim_base::editor_globals::did_emsg() == 0
            {
                safe_tv::emit_string_error(
                    c"E488: Trailing characters: %s",
                    CStr::from_ptr(cursor.cast()),
                );
            }
            if reovim_base::editor_globals::key_typed() {
                if cmd.skip == 0 && cmd.force == 0 {
                    if !dictionary.dict.is_null() && dictionary.new_key.is_null() {
                        safe_tv::emit_error(c"E717: Dictionary entry already exists");
                    } else if !key.is_null() && !find_func(key.as_ptr()).is_null() {
                        emit_funcname_error(
                            c"E122: Function %s already exists, add ! to replace it",
                            CStr::from_ptr(key.as_ptr().cast()),
                        );
                    }
                }
                if cmd.skip == 0 && reovim_base::editor_globals::did_emsg() != 0 {
                    break 'define;
                }
                if !retired::reovim_userfunc_command_ui() {
                    crate::message::reovim_msg_putchar(i32::from(b'\n'));
                }
                reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
            }
            let top = *retired::reovim_userfunc_source_line();
            let entry = dictionary.item.as_ref().map_or(dictionary.new_key.cast_const(), |item| {
                item.key.as_ptr().cast()
            });
            let entry = (!entry.is_null()).then(|| CStr::from_ptr(entry.cast()).to_owned());
            if !get_function_body(
                cmd,
                &mut *lines.as_mut_ptr(),
                input,
                line_free.slot_mut(),
                show,
            ) || cmd.skip != 0
            {
                break 'define;
            }
            // While the body is typed scripts can run, which may have removed or added the item.
            if let Some(entry) = entry
                && let Some(dict) = dictionary.owners[0].as_ref().as_dict()
            {
                if let Some(item) = dict.find_item(entry.to_bytes()) {
                    dictionary.item = ptr::from_ref(item).cast_mut();
                    dictionary.new_key = ptr::null_mut();
                } else {
                    dictionary.item = ptr::null_mut();
                    entry_key = OwnedXString::from_bytes(entry.to_bytes());
                    dictionary.new_key = entry_key.as_ptr().cast_mut();
                }
            }
            if dictionary.dict.is_null() {
                let mut table = ptr::null_mut();
                let value =
                    reovim_find_var(key.as_ptr(), garray::string_len(key.as_ptr()), &mut table, 0);
                if value.as_ref().is_some_and(|di| {
                    reovim_features::safe_facade::TypvalRef::from_ref(&di.value).kind()
                        == reovim_features::safe_facade::TypvalKind::Func
                }) {
                    emit_funcname_error(
                        c"E707: Function name conflicts with variable: %s",
                        CStr::from_ptr(key.as_ptr().cast()),
                    );
                    break 'define;
                }
                fp = find_func(key.as_ptr());
                if !fp.is_null() {
                    let key_cstr = CStr::from_ptr(key.as_ptr().cast());
                    if cmd.force == 0
                        && ((*fp).script.id != (*fn_host::script_context()).id
                            || (*fp).script.sequence == (*fn_host::script_context()).sequence)
                    {
                        emit_funcname_error(
                            c"E122: Function %s already exists, add ! to replace it",
                            key_cstr,
                        );
                        break 'define;
                    }
                    if (*fp).calls > 0 {
                        emit_funcname_error(
                            c"E127: Cannot redefine function %s: It is in use",
                            key_cstr,
                        );
                        break 'define;
                    }
                    if (*fp).refs > 1 {
                        (*fp).refs -= 1;
                        (*fp).flags |= FC_REMOVED;
                        fp = ptr::null_mut();
                        overwrite = true;
                    } else {
                        let expanded = (*fp).expanded_name;
                        key.clear();
                        (*fp).expanded_name = ptr::null_mut();
                        func_clear_items(&mut *fp);
                        (*fp).expanded_name = expanded;
                        (*fp).profiling = 0;
                        (*fp).profile_initialized = 0;
                    }
                }
            } else {
                if dictionary.new_key.is_null() && cmd.force == 0 {
                    safe_tv::emit_error(c"E717: Dictionary entry already exists");
                    break 'define;
                }
                let lock = if dictionary.item.is_null() {
                    (*dictionary.dict).lock
                } else {
                    (*dictionary.item).value.lock
                };
                if (crate::value::typval_retired::reovim_value_lock)(
                    lock,
                    cmd.arg,
                    crate::value::TV_CSTRING,
                ) {
                    break 'define;
                }
                let num_str = def_host::next_number().to_string();
                key = OwnedXString::from_bytes(num_str.as_bytes());
            }
            if fp.is_null() {
                let key_cstr = CStr::from_ptr(key.as_ptr().cast());
                let key_bytes = key_cstr.to_bytes();
                if dictionary.dict.is_null() && find_byte_offset(key_bytes, b'#').is_some() {
                    let source = retired::reovim_userfunc_source_name();
                    let mut matches = false;
                    if !source.is_null() {
                        let script = OwnedXString::from_raw(crate::runtime::reovim_autoload_name(
                            key.as_ptr(),
                            key_bytes.len(),
                        ));
                        let script_bytes = CStr::from_ptr(script.as_ptr().cast()).to_bytes();
                        let source_bytes = CStr::from_ptr(source.cast()).to_bytes();
                        if let Some((suffix, tail)) =
                            autoload_tail_candidate(source_bytes, script_bytes)
                            && crate::paths::retired::entry_path_fnamecmp(
                                suffix.as_ptr(),
                                tail.as_ptr(),
                            ) == 0
                        {
                            matches = true;
                        }
                    }
                    if !matches {
                        safe_tv::emit_string_error(
                            c"E746: Function name does not match script file name: %s",
                            key_cstr,
                        );
                        break 'define;
                    }
                }
                let new_fp = alloc_ufunc(key_bytes);
                let new_fp_ptr: *mut Function = new_fp;
                if !dictionary.dict.is_null() {
                    if dictionary.item.is_null() {
                        dictionary.item = crate::value::reovim_tv_dict_item_alloc_len(
                            dictionary.new_key,
                            garray::string_len(dictionary.new_key),
                        );
                        if crate::value::reovim_tv_dict_add(dictionary.dict, dictionary.item) == 0 {
                            crate::allocation::xfree(dictionary.item.cast());
                            OwnedXString::from_raw(new_fp.expanded_name).clear();
                            crate::allocation::xfree(new_fp_ptr.cast());
                            break 'define;
                        }
                    } else {
                        TypvalMut::from_mut(&mut (*dictionary.item).value).clear();
                    }
                    (*dictionary.item).value.kind = FUNC;
                    (*dictionary.item).value.data.string =
                        OwnedXString::from_bytes(key_bytes).into_raw();
                    flags |= FC_DICT;
                }
                if overwrite {
                    let item = find_item(key_cstr);
                    (*item).key = name(new_fp_ptr);
                } else if crate::hashtab::reovim_hash_add(fn_host::table(), name(new_fp_ptr)) == 0 {
                    OwnedXString::from_raw(new_fp.expanded_name).clear();
                    crate::allocation::xfree(new_fp_ptr.cast());
                    break 'define;
                }
                new_fp.refs = 1;
                fp = new_fp_ptr;
            }
            (*fp).args = args.into_raw();
            (*fp).defaults = defaults.into_raw();
            (*fp).lines = lines.into_raw();
            if flags & FC_CLOSURE != 0 {
                register_closure(&mut *fp);
            } else {
                (*fp).scoped = ptr::null_mut();
            }
            if retired::prof_def_func() {
                crate::profile::reovim_profile_function_init(fp.cast());
            }
            (*fp).varargs = varargs;
            if reovim_base::editor_globals::sandbox() != 0 {
                flags |= FC_SANDBOX;
            }
            (*fp).flags = flags;
            (*fp).calls = 0;
            (*fp).script = *fn_host::script_context();
            (*fp).script.line += top;
            retired::reovim_userfunc_lua_context(ptr::addr_of_mut!((*fp).script));
        }
        reovim_base::editor_globals::set_did_emsg(reovim_base::editor_globals::did_emsg() | saved_error);
        if show {
            crate::completion::ex_getln_retired::c_ui_ext_cmdline_block_leave();
        }
    }
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CompletionCursor {
    done: usize,
    changed: i32,
    item: *mut HashItem,
}
function!(get_user_func_name,reovim_user_get_user_func_name,(context:*mut core::ffi::c_void,index:i32)->*mut u8,{
    // SAFETY: `context` is valid per the cmdline completion ABI; `io_buffer()` has `IOSIZE` writable bytes.
    unsafe {
        let mut cursor = fn_host::completion_get();
        if index == 0 {
            cursor.done = 0;
            cursor.item = (*fn_host::table()).array;
            cursor.changed = (*fn_host::table()).changed;
        }
        if cursor.changed != (*fn_host::table()).changed || cursor.done >= (*fn_host::table()).used
        {
            fn_host::completion_set(cursor);
            return ptr::null_mut();
        }
        if cursor.done > 0 {
            cursor.item = cursor.item.add(1);
        }
        cursor.done += 1;
        while !(*cursor.item).is_live(crate::hashtab::removed()) {
            cursor.item = cursor.item.add(1);
        }
        fn_host::completion_set(cursor);
        let fp = &*(*cursor.item)
            .key
            .byte_sub(offset_of!(Function, name))
            .cast::<Function>();
        let raw_name = CStr::from_ptr(name(fp).cast()).to_bytes();
        if fp.flags & FC_DICT != 0 || raw_name.starts_with(b"<lambda>") {
            return c"".as_ptr().cast_mut().cast();
        }
        if fp.name_len + 4 >= crate::value::expression::evaluator::userfunc::retired::IOSIZE {
            return name(fp);
        }
        let include_parens = *context.cast::<u8>().add(8).cast::<i32>()
            != crate::value::expression::evaluator::userfunc::retired::EXPAND_USER_FUNC;
        let out = core::slice::from_raw_parts_mut(
            fn_host::io_buffer(),
            crate::value::expression::evaluator::userfunc::retired::IOSIZE,
        );
        let _ = format_completion_name_into(
            raw_name,
            include_parens,
            fp.varargs == 0 && fp.args.len == 0,
            out,
        );
        fn_host::io_buffer()
    }
});
function!(list_func_vars,reovim_user_list_func_vars,(first:*mut i32)->(),{
    with_current_call(|fc| {
        if fc.locals.refs > 0 {
            // SAFETY: `fc.locals.table` is a valid local `HashTable` and `first` is a valid `*mut i32`.
            unsafe {
                vars::reovim_vars_list_table(
                    &raw mut fc.locals.table,
                    c"l:".as_ptr().cast(),
                    0,
                    first,
                );
            }
        }
    });
});

pub mod direct {
    pub(crate) use super::{
        reovim_user_func_tbl_get as func_tbl_get, reovim_user_restore_funccal as restore_funccal,
        reovim_user_save_funccal as save_funccal,
    };
}

/// Pure Safe Rust parser for `:function` trailing flags (`range`, `dict`, `abort`, `closure`).
/// Returns `(flags_bitmask, consumed_bytes, closure_at_toplevel_error)`.
fn parse_func_flags_bytes(input: &[u8], in_function: bool) -> (i32, usize, bool) {
    let mut pos = 0usize;
    let mut flags = 0i32;
    loop {
        while pos < input.len() && matches!(input[pos], b' ' | b'\t') {
            pos += 1;
        }
        let rest = &input[pos..];
        if rest.starts_with(b"range") {
            flags |= 2;
            pos += 5;
        } else if rest.starts_with(b"dict") {
            flags |= 4;
            pos += 4;
        } else if rest.starts_with(b"abort") {
            flags |= 1;
            pos += 5;
        } else if rest.starts_with(b"closure") {
            flags |= 8;
            pos += 7;
            if !in_function {
                return (flags, pos, true);
            }
        } else {
            break;
        }
    }
    (flags, pos, false)
}

#[cfg(test)]
mod heredoc_tests {
    use super::{heredoc_language_bytes, starts_with_keyword_delim};

    #[test]
    fn heredoc_language_bytes_matches_vim_languages_safely() {
        // Short inputs must never panic or read out of bounds.
        assert!(!heredoc_language_bytes(b""));
        assert!(!heredoc_language_bytes(b"p"));
        assert!(heredoc_language_bytes(b"py"));
        assert!(heredoc_language_bytes(b"py3 << EOF"));
        assert!(heredoc_language_bytes(b"python3 << EOF"));
        assert!(heredoc_language_bytes(b"pyx << EOF"));
        assert!(!heredoc_language_bytes(b"py3a << EOF"));
        assert!(heredoc_language_bytes(b"lua << EOF"));
        assert!(!heredoc_language_bytes(b"luajit << EOF"));
        assert!(heredoc_language_bytes(b"ruby << EOF"));
        assert!(heredoc_language_bytes(b"perl << EOF"));
        assert!(heredoc_language_bytes(b"tcl << EOF"));
        assert!(heredoc_language_bytes(b"mzscheme << EOF"));
    }

    #[test]
    fn keyword_delim_checks_word_boundary() {
        assert!(starts_with_keyword_delim(b"trim", b"trim"));
        assert!(starts_with_keyword_delim(b"trim EOF", b"trim"));
        assert!(starts_with_keyword_delim(b"trim\tEOF", b"trim"));
        assert!(!starts_with_keyword_delim(b"trimmed", b"trim"));
    }

    #[test]
    fn script_sid_and_find_byte_handle_short_inputs_safely() {
        assert!(!super::is_script_sid_bytes(b""));
        assert!(!super::is_script_sid_bytes(b"g"));
        assert!(super::is_script_sid_bytes(b"s:foo"));
        assert!(super::is_script_sid_bytes(b"<SID>foo"));
        assert!(super::is_script_sid_bytes(b"<sid>foo"));
        assert!(!super::is_script_sid_bytes(b"<SNR>1_foo"));
        assert_eq!(super::find_byte_offset(b"foo(a, b)", b'('), Some(3));
        assert_eq!(super::find_byte_offset(b"foo", b'('), None);
    }

    #[test]
    fn format_scriptlocal_funcname_and_parse_func_flags_work_safely() {
        assert_eq!(
            super::format_scriptlocal_funcname_bytes(b"s:MyFunc", 17),
            Some(b"<SNR>17_MyFunc".to_vec())
        );
        assert_eq!(
            super::format_scriptlocal_funcname_bytes(b"<SID>Foo", 3),
            Some(b"<SNR>3_Foo".to_vec())
        );
        assert_eq!(super::format_scriptlocal_funcname_bytes(b"g:Foo", 1), None);

        assert_eq!(
            super::parse_func_flags_bytes(b" range dict abort closure\nbody", true),
            (1 | 2 | 4 | 8, 25, false)
        );
        assert_eq!(
            super::parse_func_flags_bytes(b" abort closure", false),
            (1 | 8, 14, true)
        );
        assert_eq!(
            super::parse_func_flags_bytes(b"  \" comment", true),
            (0, 2, false)
        );
    }

    #[test]
    fn format_func_name_into_expands_snr_and_truncates() {
        let mut buf = [0xAAu8; 20];
        let len = super::format_func_name_into(b"MyFunc", &mut buf);
        assert_eq!(len, 6);
        assert_eq!(&buf[..7], b"MyFunc\0");

        let snr_raw = b"\x80\xfdR12_Helper";
        let len = super::format_func_name_into(snr_raw, &mut buf);
        assert_eq!(len, 14);
        assert_eq!(&buf[..15], b"<SNR>12_Helper\0");

        let mut tiny = [0xAAu8; 6];
        let trunc = super::format_func_name_into(snr_raw, &mut tiny);
        assert_eq!(trunc, 5);
        assert_eq!(&tiny, b"<SNR>\0");
    }

    #[test]
    fn validate_func_arg_name_and_plain_ident_follow_vim_rules() {
        assert_eq!(super::validate_func_arg_name(b"foo, bar)"), Some(3));
        assert_eq!(super::validate_func_arg_name(b"_arg1 = 0)"), Some(5));
        assert_eq!(super::validate_func_arg_name(b"firstline2)"), Some(10));
        assert_eq!(super::validate_func_arg_name(b""), None);
        assert_eq!(super::validate_func_arg_name(b"1abc)"), None);
        assert_eq!(super::validate_func_arg_name(b"firstline)"), None);
        assert_eq!(super::validate_func_arg_name(b"lastline, x)"), None);

        assert!(super::is_plain_ascii_ident(b"MyFunc_1", 41));
        assert!(!super::is_plain_ascii_ident(b"", 41));
        assert!(!super::is_plain_ascii_ident(b"s:MyFunc", 41));
        assert!(!super::is_plain_ascii_ident(b"auto#func", 41));
        assert!(!super::is_plain_ascii_ident(b"abcd", 4));
    }

    #[test]
    fn lambda_return_cmd_snr_and_completion_formatters_are_bounds_safe() {
        let mut lbuf = [0xFFu8; 24];
        let n = super::format_lambda_name_into(42, &mut lbuf);
        assert_eq!(n, 10);
        assert_eq!(&lbuf[..11], b"<lambda>42\0");
        let n_neg = super::format_lambda_name_into(-7, &mut lbuf);
        assert_eq!(n_neg, 10);
        assert_eq!(&lbuf[..11], b"<lambda>-7\0");

        assert_eq!(super::format_return_cmd_bytes(None, 64), b":return ");
        assert_eq!(
            super::format_return_cmd_bytes(Some(b"123"), 64),
            b":return 123"
        );
        assert_eq!(
            super::format_return_cmd_bytes(Some(b"abcdefghij"), 15),
            b":return abc..."
        );

        assert_eq!(super::format_snr_error_name(b"MyFunc"), None);
        assert_eq!(super::format_snr_error_name(b"\x80\x00R1_f"), None);
        assert_eq!(
            super::format_snr_error_name(b"\x80\xfdR7_Foo"),
            Some(b"<SNR>7_Foo\0".to_vec())
        );

        let mut cbuf = [0u8; 32];
        let clen = super::format_completion_name_into(b"\x80\xfdR3_Bar", true, true, &mut cbuf);
        assert_eq!(&cbuf[..clen + 1], b"<SNR>3_Bar()\0");
        let clen2 = super::format_completion_name_into(b"MyFunc", true, false, &mut cbuf);
        assert_eq!(&cbuf[..clen2 + 1], b"MyFunc(\0");
        let clen3 = super::format_completion_name_into(b"MyFunc", false, true, &mut cbuf);
        assert_eq!(&cbuf[..clen3 + 1], b"MyFunc\0");
    }

    #[test]
    fn sid_prefix_colon_check_and_func_call_error_codes_work() {
        assert_eq!(super::format_sid_prefix(None), vec![128, 253, 82]);
        assert_eq!(
            super::format_sid_prefix(Some(19)),
            vec![128, 253, 82, b'1', b'9', b'_']
        );
        assert!(super::has_disallowed_colon(b"a:b"));
        assert!(!super::has_disallowed_colon(b"MyFunc_1"));

        for (code, expected) in [
            (0, Some(super::FuncCallError::Unknown)),
            (1, Some(super::FuncCallError::TooManyArgs)),
            (2, Some(super::FuncCallError::TooFewArgs)),
            (3, Some(super::FuncCallError::SidOutsideScript)),
            (4, Some(super::FuncCallError::DictWithoutDict)),
            (5, Some(super::FuncCallError::Ok)),
            (6, None),
            (7, Some(super::FuncCallError::Deleted)),
            (8, Some(super::FuncCallError::CannotUseAsMethod)),
            (99, None),
        ] {
            assert_eq!(super::FuncCallError::from_code(code), expected);
            if let Some(err) = expected {
                assert_eq!(err.as_code(), code);
            }
        }
    }

    #[test]
    fn body_indent_heredoc_marker_and_funcname_work() {
        assert_eq!(super::adjust_body_indent(2, b"endif"), 2);
        assert_eq!(super::adjust_body_indent(4, b"endif"), 2);
        assert_eq!(super::adjust_body_indent(2, b"if a > 0"), 4);
        assert_eq!(super::adjust_body_indent(2, b"let x = 1"), 2);

        assert!(super::matches_heredoc_marker(b"EOF", b"EOF", None, true));
        assert!(!super::matches_heredoc_marker(b"  EOF", b"EOF", None, true));
        assert!(super::matches_heredoc_marker(
            b"  EOF",
            b"EOF",
            Some(b"  "),
            true
        ));
        assert!(super::matches_heredoc_marker(b"", b"", Some(b"  "), true));
        assert!(super::matches_heredoc_marker(
            b"END",
            b"END",
            Some(b"  "),
            true
        ));
        assert!(!super::matches_heredoc_marker(
            b"END",
            b"END",
            Some(b"  "),
            false
        ));
        assert!(!super::matches_heredoc_marker(
            b"\tEND",
            b"END",
            Some(b"  "),
            true
        ));

        assert!(super::is_valid_funcname_suffix(b"Foo_1"));
        assert!(super::is_valid_funcname_suffix(b"\x80\xfdR12_bar#baz"));
        assert!(!super::is_valid_funcname_suffix(b"1Bad"));
        assert!(super::is_valid_funcname_suffix(b""));
        assert!(super::is_valid_funcname_suffix(b"\x80\xfdR12_"));
    }

    #[test]
    fn snr_helpers_trim_ws_and_func_head_formatter_work() {
        assert_eq!(super::expand_snr_name_suffix(b"MyFunc"), None);
        assert_eq!(
            super::expand_snr_name_suffix(b"\x80\xfdR5_Helper"),
            Some(b"5_Helper".as_slice())
        );
        assert_eq!(super::expand_snr_name_suffix(b"\x80"), Some(b"".as_slice()));

        assert_eq!(
            super::trim_trailing_ascii_ws(b"1 + 2 \t  "),
            b"1 + 2".as_slice()
        );
        assert_eq!(super::trim_trailing_ascii_ws(b"  \t"), b"".as_slice());

        assert_eq!(
            super::encode_snr_prefix_bytes(b"<SNR>12_Foo"),
            b"\x80\xfdR12_Foo".to_vec()
        );
        assert_eq!(super::encode_snr_prefix_bytes(b"Plain"), b"Plain".to_vec());

        let head = super::format_func_head_bytes(
            b"<SNR>3_Run",
            &[b"a", b"b"],
            &[b"42"],
            true,
            super::FC_ABORT | super::FC_DICT | super::FC_CLOSURE,
            true,
            true,
        );
        assert_eq!(
            head,
            b"   function! <SNR>3_Run(a, b = 42, ...) abort dict closure\0"
        );

        let noargs_head = super::format_func_head_bytes(b"Ping", &[], &[], false, 0, false, false);
        assert_eq!(noargs_head, b"function Ping()\0");
    }

    #[test]
    fn prepare_user_func_call_validates_range_arity_and_dict() {
        let mut doesrange = false;
        assert_eq!(
            super::prepare_user_func_call(
                super::FC_RANGE | super::FC_DICT,
                2,
                1,
                false,
                2,
                true,
                Some(&mut doesrange),
            ),
            Ok(true)
        );
        assert!(doesrange);

        // Even when arity fails, `FC_RANGE` marks `doesrange`.
        let mut range_on_err = false;
        assert_eq!(
            super::prepare_user_func_call(
                super::FC_RANGE,
                2,
                0,
                false,
                1,
                false,
                Some(&mut range_on_err),
            ),
            Err(super::FuncCallError::TooFewArgs)
        );
        assert!(range_on_err);

        assert_eq!(
            super::prepare_user_func_call(0, 1, 0, false, 2, false, None),
            Err(super::FuncCallError::TooManyArgs)
        );
        assert_eq!(
            super::prepare_user_func_call(super::FC_DICT, 0, 0, true, 1, false, None),
            Err(super::FuncCallError::DictWithoutDict)
        );
        assert_eq!(
            super::prepare_user_func_call(0, 0, 0, true, 3, true, None),
            Ok(false)
        );
    }

    #[test]
    fn parse_heredoc_modifiers_and_clear_values_rev_work_safely() {
        assert_eq!(super::parse_heredoc_modifiers(b"EOF"), (0, false));
        assert_eq!(super::parse_heredoc_modifiers(b"  EOF"), (2, false));
        assert_eq!(super::parse_heredoc_modifiers(b" trim EOF"), (6, true));
        assert_eq!(super::parse_heredoc_modifiers(b" eval EOF"), (6, false));
        assert_eq!(
            super::parse_heredoc_modifiers(b" trim\teval  EOF"),
            (12, true)
        );
        assert_eq!(super::parse_heredoc_modifiers(b" trimmed"), (1, false));

        let mut vals = [
            super::number_value(1),
            super::number_value(2),
            super::empty_value(),
        ];
        super::clear_values_rev(&mut vals);
        // As tv_clear() in C: a cleared number is 0 and stays a number.
        assert!(vals[..2].iter().all(|v| v.kind == super::NUMBER));
        assert!(
            vals[..2]
                .iter()
                .all(|v| crate::value::expression::safe_tv::number_or_zero(v) == 0)
        );
        assert_eq!(vals[2].kind, super::UNKNOWN);
    }

    #[test]
    fn heredoc_and_endfunction_parsers_handle_all_variants() {
        assert_eq!(super::cstr_prefix_before_nul(b"abc\0def"), b"abc");
        assert_eq!(super::cstr_prefix_before_nul(b"abcdef"), b"abcdef");
        assert_eq!(super::cstr_prefix_before_nul(b"\0"), b"");

        assert_eq!(super::skip_cmd_prefix_len(b"  :\t:endif"), 5);
        assert_eq!(super::skip_cmd_prefix_len(b"return"), 0);

        assert_eq!(super::parse_endfunction_tail(b""), (0, false, false));
        assert_eq!(super::parse_endfunction_tail(b"!"), (1, false, false));
        assert_eq!(super::parse_endfunction_tail(b"!|echo 1"), (1, true, false));
        assert_eq!(
            super::parse_endfunction_tail(b" \" comment"),
            (0, false, true)
        );
        assert_eq!(
            super::parse_endfunction_tail(b"\" comment"),
            (0, false, false)
        );

        assert_eq!(
            super::parse_lang_heredoc_bytes(b"py3 << trim EOF", b"    py3 << trim EOF"),
            Some(super::HeredocSpec {
                marker: b"EOF".to_vec(),
                trimmed: Some(b"    ".to_vec()),
            })
        );
        assert_eq!(
            super::parse_lang_heredoc_bytes(b"lua <<", b"\t\tlua <<"),
            Some(super::HeredocSpec {
                marker: b".".to_vec(),
                trimmed: None,
            })
        );
        assert_eq!(
            super::parse_lang_heredoc_bytes(b"echo << EOF", b"echo << EOF"),
            None
        );

        assert_eq!(
            super::parse_assign_heredoc_bytes(b" trim eval END more", b"  let x =<< trim eval END"),
            super::HeredocSpec {
                marker: b"END".to_vec(),
                trimmed: Some(b"  ".to_vec()),
            }
        );
        assert_eq!(
            super::parse_assign_heredoc_bytes(b" EOF", b"let x =<< EOF"),
            super::HeredocSpec {
                marker: b"EOF".to_vec(),
                trimmed: None,
            }
        );

        assert_eq!(super::strip_global_scope_prefix(b"g:Foo"), b"Foo");
        assert_eq!(super::strip_global_scope_prefix(b"s:Foo"), b"s:Foo");
        assert_eq!(super::strip_global_scope_prefix(b"g"), b"g");

        assert_eq!(
            super::autoload_suffix_bytes(b"autoload/foo/bar.vim"),
            Some(b"/foo/bar.vim".as_slice())
        );
        assert_eq!(super::autoload_suffix_bytes(b"plain"), None);
    }

    #[test]
    fn parsed_func_args_and_body_command_matchers_are_safe() {
        let mut parsed = super::ParsedFuncArgs::default();
        assert!(parsed.push_unique_arg(b"first"));
        assert!(parsed.push_unique_arg(b"second"));
        assert!(!parsed.push_unique_arg(b"first"));
        parsed.push_default(b"42");
        parsed.varargs = true;
        assert_eq!(parsed.args, vec![b"first".to_vec(), b"second".to_vec()]);
        assert_eq!(parsed.defaults, vec![b"42".to_vec()]);
        assert!(parsed.varargs);

        assert_eq!(
            super::match_ex_cmd_bytes(b"endfunction | echo 1", b"endfunction", 4),
            Some(12)
        );
        assert_eq!(
            super::match_ex_cmd_bytes(b"endf! ", b"endfunction", 4),
            Some(4)
        );
        assert_eq!(super::match_ex_cmd_bytes(b"end ", b"endfunction", 4), None);
        assert_eq!(
            super::match_ex_cmd_bytes(b"endfextra", b"endfunction", 4),
            None
        );
        assert_eq!(
            super::match_ex_cmd_bytes(b"let\t x = 1", b"let", 2),
            Some(5)
        );
        assert_eq!(super::match_ex_cmd_bytes(b"le x = 1", b"let", 2), Some(3));
        assert_eq!(super::match_ex_cmd_bytes(b"l x = 1", b"let", 2), None);

        assert_eq!(super::match_body_text_cmd_bytes(b"append"), Some(6));
        assert_eq!(super::match_body_text_cmd_bytes(b"a!"), Some(1));
        assert_eq!(super::match_body_text_cmd_bytes(b"change\t"), Some(7));
        assert_eq!(super::match_body_text_cmd_bytes(b"insert|echo"), Some(6));
        assert_eq!(super::match_body_text_cmd_bytes(b"ab"), None);
        assert_eq!(super::match_body_text_cmd_bytes(b"call Foo()"), None);
    }

    #[test]
    fn stage3_safe_helpers_work_without_unsafe() {
        let mut locked_num = super::Value::from_scalar(crate::value::ScalarSnapshot::Number(42), 2);
        super::clone_value_in_place(&mut locked_num);
        assert_eq!(locked_num.lock, 0);
        assert_eq!(
            locked_num.scalar_snapshot(),
            Some(crate::value::ScalarSnapshot::Number(42))
        );

        let mut storage = [super::empty_value(); 21];
        let partial = [super::number_value(10), super::number_value(20)];
        let call_args = [super::number_value(30)];
        assert_eq!(
            super::combine_partial_and_call_args(2, &partial, 1, &call_args, &mut storage),
            Ok((2, 3))
        );
        assert_eq!(
            storage[..3]
                .iter()
                .map(|v| v.scalar_snapshot())
                .collect::<Vec<_>>(),
            vec![
                Some(crate::value::ScalarSnapshot::Number(10)),
                Some(crate::value::ScalarSnapshot::Number(20)),
                Some(crate::value::ScalarSnapshot::Number(30)),
            ]
        );
        assert_eq!(
            super::combine_partial_and_call_args(15, &[], 6, &[], &mut storage),
            Err(super::FuncCallError::TooManyArgs)
        );

        assert_eq!(super::line_number_pad_spaces(0), 2);
        assert_eq!(super::line_number_pad_spaces(8), 2);
        assert_eq!(super::line_number_pad_spaces(9), 1);
        assert_eq!(super::line_number_pad_spaces(98), 1);
        assert_eq!(super::line_number_pad_spaces(99), 0);

        assert_eq!(
            super::autoload_tail_candidate(b"/rt/autoload/foo/bar.vim", b"autoload/foo/bar.vim"),
            Some((b"/foo/bar.vim".as_slice(), b"/foo/bar.vim".as_slice()))
        );
        assert_eq!(
            super::autoload_tail_candidate(b"/foo/bar.vim", b"autoload/foo/bar.vim"),
            None
        );
        assert_eq!(
            super::autoload_tail_candidate(b"/rt/autoload/foo/bar.vim", b"plain"),
            None
        );

        let empty_fn = || super::Function {
            varargs: 0,
            flags: 0,
            calls: 0,
            cleared: false,
            args: super::empty_garray(),
            defaults: super::empty_garray(),
            lines: super::empty_garray(),
            profiling: 1,
            profile_initialized: 0,
            lua_ref: 0,
            time_count: 0,
            time_total: 10,
            time_self: 5,
            time_children: 30,
            line_count: core::ptr::null_mut(),
            line_total: core::ptr::null_mut(),
            line_self: core::ptr::null_mut(),
            line_start: 0,
            line_children: 0,
            line_wait: 0,
            line_index: 0,
            line_executed: 0,
            script: crate::value::abi_types::ScriptContext {
                id: 0,
                sequence: 0,
                line: 0,
                channel: 0,
            },
            refs: 1,
            scoped: core::ptr::null_mut(),
            expanded_name: core::ptr::null_mut(),
            name_len: 0,
            name: [],
        };
        let mut callee = empty_fn();
        let mut caller = empty_fn();
        super::record_profile_call_timing(
            &mut callee,
            super::ProfileCaller::Distinct(&mut caller),
            50,
            true,
        );
        assert_eq!(callee.time_total, 60);
        assert_eq!(callee.time_self, 25);
        assert_eq!(callee.profiling, 0);
        assert_eq!(caller.time_children, 80);
        assert_eq!(caller.line_children, 50);

        let mut self_rec = empty_fn();
        self_rec.time_children = 10;
        super::record_profile_call_timing(
            &mut self_rec,
            super::ProfileCaller::SameAsCallee,
            25,
            false,
        );
        assert_eq!(self_rec.time_total, 35);
        assert_eq!(self_rec.time_self, 20);
        assert_eq!(self_rec.time_children, 35);
        assert_eq!(self_rec.line_children, 25);
        assert_eq!(self_rec.profiling, 1);
    }
}
