//! Remaining name/path builtin bodies share existing Rust value and user-function kernels.
use super::*;
use crate::value::expression::safe_tv;
use crate::value::{ScalarSnapshot, ValueMut};
use core::ffi::CStr;
use reovim_features::safe_facade::{DictRef, TypvalKind, TypvalRef};

#[repr(C)]
pub struct TagCursor {
    tags: *mut u8,
    next: *mut u8,
    initialized: i32,
    help_index: i32,
    search: *mut c_void,
}

impl Default for TagCursor {
    fn default() -> Self {
        Self {
            tags: ptr::null_mut(),
            next: ptr::null_mut(),
            initialized: 0,
            help_index: 0,
            search: ptr::null_mut(),
        }
    }
}

/// `MAXPATHL` (formerly `Host::path_capacity`).
const PATH_CAPACITY: usize = 4096;
/// `MENU_ALL_MODES` (formerly `Host::menu_all`).
const MENU_ALL_MODES: i32 = 127;
/// `EXPAND_USER_COMMANDS` sentinel (formerly `Host::user_command`).
const EXPAND_USER_COMMAND: i32 = -1;
/// `WILD_NOSPACE`-style flag (formerly `Host::nospace`).
const WILD_NOSPACE: u32 = 16;
#[inline(always)]
fn definitions() -> *const Builtin {
    funcs_retired::BUILTIN_FUNCTIONS
}
#[inline(always)]
fn verbose() -> *const i64 {
    funcs_retired::native::p_verbose.get().cast_const().cast()
}
#[inline(always)]
fn wild_ignore_case() -> *const i32 {
    funcs_retired::native::p_wic.get().cast_const().cast()
}
#[inline(always)]
fn completeslash() -> *mut *mut u8 {
    #[cfg(windows)]
    {
        funcs_retired::native::p_csl.get()
    }
    #[cfg(not(windows))]
    {
        ptr::null_mut()
    }
}
#[inline(always)]
fn empty_option() -> *mut u8 {
    #[cfg(windows)]
    {
        funcs_retired::native::empty_string_option.get()
    }
    #[cfg(not(windows))]
    {
        ptr::null_mut()
    }
}

/// Returns `true` when a user-function completion candidate should be prefixed with `g:`.
fn should_prefix_global_func(name: &[u8], pattern: &[u8]) -> bool {
    !name.is_empty() && name[0] != b'<' && pattern.starts_with(b"g:")
}

/// Formats a builtin function completion name (`name()` or `name(`) into `dst`.
fn format_builtin_completion_name(key: &[u8], zero_arity: bool, dst: &mut [u8]) -> bool {
    let suffix: &[u8] = if zero_arity { b"()\0" } else { b"(\0" };
    let Some(total) = key.len().checked_add(suffix.len()) else {
        return false;
    };
    if total > dst.len() {
        return false;
    }
    dst[..key.len()].copy_from_slice(key);
    dst[key.len()..total].copy_from_slice(suffix);
    true
}

pub(crate) unsafe fn reovim_remaining_function_name(context: *mut c_void, index: i32) -> *mut u8 {
    if index == 0 {
        remaining_builtins_funcs_retired::set_name_index(-1);
    }
    // SAFETY: `context` is a live `expand_T*`, `BUILTIN_FUNCTIONS` is NUL-terminated, and `IObuff` is main-thread scratch storage.
    unsafe {
        if remaining_builtins_funcs_retired::get_name_index() < 0 {
            let name = userfunc::reovim_user_get_user_func_name(context, index);
            if !name.is_null() {
                let pattern = *context.cast::<*const u8>();
                let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
                let pattern_bytes = if pattern.is_null() {
                    &[][..]
                } else {
                    CStr::from_ptr(pattern.cast()).to_bytes()
                };
                if should_prefix_global_func(name_bytes, pattern_bytes) {
                    return parser::reovim_cat_prefix_varname(i32::from(b'g'), name);
                }
                return name;
            }
        }
        let next_idx = remaining_builtins_funcs_retired::get_name_index().wrapping_add(1);
        remaining_builtins_funcs_retired::set_name_index(next_idx);
        let Ok(offset) = usize::try_from(next_idx) else {
            return ptr::null_mut();
        };
        let definition = &*definitions().add(offset);
        let key = definition.name;
        if key.is_null() {
            return ptr::null_mut();
        }
        let key_bytes = CStr::from_ptr(key.cast()).to_bytes();
        let io_buf = &mut (*funcs_retired::native::IObuff.get()).0;
        if format_builtin_completion_name(key_bytes, definition.max == 0, io_buf) {
            io_buf.as_mut_ptr()
        } else {
            ptr::null_mut()
        }
    }
}

pub(crate) fn reovim_remaining_tagfiles(result: &mut Value) {
    let mut ret_val = ValueMut::from_value(result);
    let Some(mut list) = ret_val.alloc_list(-1) else {
        return;
    };
    let mut cursor = TagCursor::default();
    let mut filename = [0u8; PATH_CAPACITY];
    // SAFETY: `cursor` is valid `TagCursor` storage and `filename` is a `PATH_CAPACITY`-byte writable buffer.
    unsafe {
        let mut first = 1;
        while funcs_retired::native::get_tagfname(
            (&raw mut cursor).cast(),
            first,
            filename.as_mut_ptr(),
        ) == 1
        {
            let bytes = CStr::from_bytes_until_nul(&filename).map_or(&[][..], CStr::to_bytes);
            list.append_bytes(bytes);
            first = 0;
        }
        funcs_retired::native::tagname_free((&raw mut cursor).cast());
    }
}

pub(crate) fn reovim_remaining_menu(args: &mut [Value], result: &mut Value) {
    let mut ret_val = ValueMut::from_value(result);
    let Some(mut list) = ret_val.alloc_list(-3) else {
        return;
    };
    let mut modes = MENU_ALL_MODES;
    if let Some(arg1) = args.get(1)
        && TypvalRef::from_ref(arg1).kind() == TypvalKind::String
    {
        let mut mode_buffer = [0u8; 65];
        let text = safe_tv::get_string_buf(arg1, &mut mode_buffer).unwrap_or(c"");
        // SAFETY: `text` is a valid NUL-terminated `CStr` on the editor main thread.
        modes = unsafe {
            funcs_retired::native::get_menu_cmd_modes(
                text.as_ptr().cast(),
                false,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
    }
    let mut path_buffer = [0u8; 65];
    let path = args
        .first()
        .and_then(|arg0| safe_tv::get_string_buf(arg0, &mut path_buffer))
        .unwrap_or(c"");
    // SAFETY: `path` is a valid NUL-terminated `CStr` and `list` is a live `List`.
    unsafe {
        funcs_retired::native::menu_get(path.as_ptr().cast_mut().cast(), modes, list.as_ptr());
    }
}

pub(crate) fn reovim_remaining_expandcmd(args: &mut [Value], result: &mut Value) {
    let silent = !args
        .get(1)
        .and_then(safe_tv::dict_ref)
        .is_some_and(|dict| DictRef::from_ref(dict).get_bool(c"errmsg", 0));
    let mut buffer = [0u8; 65];
    let text = args
        .first()
        .and_then(|arg0| safe_tv::get_string_buf(arg0, &mut buffer))
        .unwrap_or(c"");
    let mut command = crate::value::duplicate_bytes(text.to_bytes());
    let mut ex = userfunc::empty_ex_command();
    ex.command = command;
    ex.arg = command;
    ex.index = EXPAND_USER_COMMAND;
    ex.argument_flags |= WILD_NOSPACE;
    let mut error = ptr::null();
    if silent {
        reovim_base::editor_globals::add_emsg_off(1);
    }
    // SAFETY: `ex`, `command`, and `error` are live stack storage; `error`, when non-null, is NUL-terminated.
    unsafe {
        if funcs_retired::native::expand_filename((&raw mut ex).cast(), &mut command, &mut error)
            == 0
            && !silent
            && !error.is_null()
        {
            let err_cstr = CStr::from_ptr(error.cast());
            if !err_cstr.is_empty() {
                safe_tv::emit_error(err_cstr);
            }
        }
    }
    if silent {
        reovim_base::editor_globals::add_emsg_off(-1);
    }
    ValueMut::from_value(result).set_owned_string(command);
}

fn expand_var_expr(text: &CStr, result: &mut Value, want_list: bool) {
    let mut length = 0;
    let mut message = ptr::null();
    // SAFETY: `verbose()` points to main-thread `p_verbose`, `text` is valid `CStr`, and `eval_vars` returns an owned string or null.
    let output = unsafe {
        if *verbose() == 0 {
            reovim_base::editor_globals::add_emsg_off(1);
        }
        let output = funcs_retired::native::eval_vars(
            text.as_ptr().cast_mut().cast(),
            text.as_ptr().cast(),
            &mut length,
            ptr::null_mut(),
            &mut message,
            ptr::null_mut(),
            false,
        );
        if *verbose() == 0 {
            reovim_base::editor_globals::add_emsg_off(-1);
        } else if !message.is_null() {
            safe_tv::emit_error(CStr::from_ptr(message.cast()));
        }
        if want_list {
            if let Some(mut list) =
                ValueMut::from_value(result).alloc_list(isize::from(!output.is_null()))
                && !output.is_null()
            {
                list.append_bytes(CStr::from_ptr(output.cast()).to_bytes());
            }
            crate::allocation::xfree(output.cast());
            return;
        }
        output
    };
    ValueMut::from_value(result).set_owned_string(output);
}

/// Temporarily clears `'completeslash'` on Windows while `expand()` runs and restores it on drop.
struct CompleteSlashGuard(*mut u8);

impl CompleteSlashGuard {
    fn enter() -> Self {
        let slot = completeslash();
        if slot.is_null() {
            return Self(ptr::null_mut());
        }
        // SAFETY: On Windows `slot` points to the initialized main-thread `p_csl` option cell.
        unsafe {
            let old = *slot;
            *slot = empty_option();
            Self(old)
        }
    }
}

impl Drop for CompleteSlashGuard {
    fn drop(&mut self) {
        let slot = completeslash();
        if !slot.is_null() {
            // SAFETY: Restores the `p_csl` pointer saved in `CompleteSlashGuard::enter`.
            unsafe {
                *slot = self.0;
            }
        }
    }
}

fn should_expand_as_list(arg1: &Value, arg2: &Value) -> Result<bool, ()> {
    if TypvalRef::from_ref(arg1).is_unknown() || TypvalRef::from_ref(arg2).is_unknown() {
        return Ok(false);
    }
    let (n, err) = safe_tv::get_number_checked(arg2);
    if err { Err(()) } else { Ok(n != 0) }
}

fn expand_nosuf_option(arg1: &Value, keep_all_flag: i32) -> Result<i32, ()> {
    if TypvalRef::from_ref(arg1).is_unknown() {
        return Ok(0);
    }
    let (n, err) = safe_tv::get_number_checked(arg1);
    if err {
        Err(())
    } else if n != 0 {
        Ok(keep_all_flag)
    } else {
        Ok(0)
    }
}

pub(crate) fn reovim_remaining_expand(
    args: &mut [Value; 3],
    result: &mut Value,
    context_storage: &mut remaining_builtins_funcs_retired::ExpandStorage,
) {
    let flags = &remaining_builtins_funcs_retired::reovim_remaining_expand_constants;
    let fields = &remaining_builtins_funcs_retired::reovim_remaining_expand_fields;
    let [
        base_options,
        keep_all_flag,
        icase_flag,
        _,
        expand_files_ctx,
        wild_all,
        wild_all_keep,
    ] = *flags;
    let [xp_context_off, xp_numfiles_off, xp_files_off] = *fields;
    let _csl_guard = CompleteSlashGuard::enter();

    ValueMut::from_value(result).set_empty_string();
    let mut error = false;
    let want_list = match should_expand_as_list(&args[1], &args[2]) {
        Ok(true) => {
            *result = Value::from_scalar(ScalarSnapshot::NullContainer(LIST), 0);
            true
        }
        Ok(false) => false,
        Err(()) => {
            error = true;
            false
        }
    };

    let mut buffer = [0u8; 65];
    let text = safe_tv::get_string_buf(&args[0], &mut buffer).unwrap_or(c"");
    if matches!(text.to_bytes().first(), Some(b'%' | b'#' | b'<')) {
        expand_var_expr(text, result, want_list);
        return;
    }

    let mut options = base_options;
    match expand_nosuf_option(&args[1], keep_all_flag) {
        Ok(flag) => options |= flag,
        Err(()) => error = true,
    }
    if error {
        return;
    }

    let context: *mut c_void = context_storage.as_mut_ptr().cast();
    let mode = if want_list { wild_all_keep } else { wild_all };
    // SAFETY: `context_storage` is valid `ExpandStorage` (`392` bytes) and `fields` holds valid `expand_T` offsets.
    unsafe {
        funcs_retired::native::ExpandInit(context);
        *context.byte_add(xp_context_off).cast::<i32>() = expand_files_ctx;
        if *wild_ignore_case() != 0 {
            options = options.wrapping_add(icase_flag);
        }
        let expanded = funcs_retired::native::ExpandOne(
            context,
            text.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            options,
            mode,
        );
        if !want_list {
            ValueMut::from_value(result).set_owned_string(expanded);
        } else {
            let count = *context.byte_add(xp_numfiles_off).cast::<i32>();
            if let Some(mut list) = ValueMut::from_value(result).alloc_list(count as isize) {
                let files_ptr = *context.byte_add(xp_files_off).cast::<*mut *mut u8>();
                let files = if count <= 0 || files_ptr.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(files_ptr, count as usize)
                };
                for &file in files {
                    let bytes = if file.is_null() {
                        &[][..]
                    } else {
                        CStr::from_ptr(file.cast()).to_bytes()
                    };
                    list.append_bytes(bytes);
                }
            }
            funcs_retired::native::ExpandCleanup(context);
        }
    }
}

/// Pure Safe Rust lookup of the candidate `Builtin` index range `(low..high)` from `positions`/`ranges`.
pub(crate) fn find_internal_slot(
    name: &[u8],
    positions: &[u8],
    ranges: &[[u16; 2]],
) -> Option<core::ops::Range<usize>> {
    let length = name.len();
    let &position = positions.get(length)?;
    let &ch = name.get(usize::from(position))?;
    let slot = length.checked_mul(256)?.checked_add(usize::from(ch))?;
    let &[low, high] = ranges.get(slot)?;
    let low = usize::from(low);
    let high = usize::from(high);
    (low < high).then_some(low..high)
}

pub(crate) unsafe fn reovim_remaining_find_internal(
    name: *const u8,
    definitions: *const Builtin,
    positions: *const u8,
    length_count: usize,
    ranges: *const u16,
) -> *const Builtin {
    if name.is_null() || definitions.is_null() || positions.is_null() || ranges.is_null() {
        return ptr::null();
    }
    let Some(range_count) = length_count.checked_mul(256) else {
        return ptr::null();
    };
    // SAFETY: `name` is NUL-terminated; `positions` has `length_count` bytes, `ranges` has `range_count` `[u16; 2]` pairs, and `definitions` covers any returned range.
    unsafe {
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        let positions_slice = core::slice::from_raw_parts(positions, length_count);
        let ranges_slice = core::slice::from_raw_parts(ranges.cast::<[u16; 2]>(), range_count);
        let Some(range) = find_internal_slot(bytes, positions_slice, ranges_slice) else {
            return ptr::null();
        };
        let defs = core::slice::from_raw_parts(definitions, range.end);
        defs[range]
            .iter()
            .find(|def| !def.name.is_null() && CStr::from_ptr(def.name.cast()).to_bytes() == bytes)
            .map_or(ptr::null(), ptr::from_ref)
    }
}

/// SP_START, SP_END, SP_RETCOUNT, SP_NOMOVE, SP_SUBPAT, SP_REPEAT, SP_SETPCMARK, SP_COLUMN
const SEARCH_FLAG_MASKS: [i32; 8] = [0x10, 0x40, 0x04, 0x01, 0x20, 0x02, 0x08, 0x80];

/// Pure Safe Rust result of parsing `search()` / `searchpair()` flag characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ParsedSearchFlags {
    pub(crate) direction: i32,
    pub(crate) wrapscan: Option<i32>,
    pub(crate) mask: i32,
}

/// Pure Safe Rust parser for Vimscript search flags; returns `Err((wrapscan, byte_offset))` on invalid flag.
pub(crate) fn parse_search_flags(
    bytes: &[u8],
    allow_flags: bool,
) -> Result<ParsedSearchFlags, (Option<i32>, usize)> {
    let mut direction = 1;
    let mut wrapscan = None;
    let mut mask = 0;
    for (idx, &byte) in bytes.iter().enumerate() {
        match byte {
            b'b' => direction = -1,
            b'w' => wrapscan = Some(1),
            b'W' => wrapscan = Some(0),
            other => {
                let index = match other {
                    b'c' => Some(0),
                    b'e' => Some(1),
                    b'm' => Some(2),
                    b'n' => Some(3),
                    b'p' => Some(4),
                    b'r' => Some(5),
                    b's' => Some(6),
                    b'z' => Some(7),
                    _ => None,
                };
                let bit = if allow_flags {
                    index.map_or(0, |i| SEARCH_FLAG_MASKS[i])
                } else {
                    0
                };
                if bit == 0 {
                    return Err((wrapscan, idx));
                }
                mask |= bit;
            }
        }
    }
    Ok(ParsedSearchFlags {
        direction,
        wrapscan,
        mask,
    })
}

fn set_wrapscan(ws: i32) {
    // SAFETY: `search_wrapscan()` points to the initialized main-thread `'wrapscan'` option cell.
    unsafe {
        *remaining_builtins_funcs_retired::search_wrapscan() = ws;
    }
}

pub(crate) fn reovim_remaining_search_flags(value: &Value, flags: Option<&mut i32>) -> i32 {
    if TypvalRef::from_ref(value).is_unknown() {
        return 1;
    }
    let mut buffer = [0u8; 65];
    let Some(text) = safe_tv::get_string_buf(value, &mut buffer) else {
        return 0;
    };
    match parse_search_flags(text.to_bytes(), flags.is_some()) {
        Ok(parsed) => {
            if let Some(ws) = parsed.wrapscan {
                set_wrapscan(ws);
            }
            if let Some(flags) = flags {
                *flags |= parsed.mask;
            }
            parsed.direction
        }
        Err((ws_opt, bad_offset)) => {
            if let Some(ws) = ws_opt {
                set_wrapscan(ws);
            }
            let bad_cstr =
                CStr::from_bytes_with_nul(&text.to_bytes_with_nul()[bad_offset..]).unwrap_or(c"");
            crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(
                bad_cstr,
            );
            0
        }
    }
}

#[path = "remaining_builtins_funcs_retired.rs"]
pub mod remaining_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        ParsedSearchFlags, find_internal_slot, format_builtin_completion_name, parse_search_flags,
        should_prefix_global_func,
    };

    #[test]
    fn parse_search_flags_decodes_direction_wrapscan_and_masks() {
        assert_eq!(
            parse_search_flags(b"bcnW", true),
            Ok(ParsedSearchFlags {
                direction: -1,
                wrapscan: Some(0),
                mask: 0x10 | 0x01,
            })
        );
        assert_eq!(
            parse_search_flags(b"w", false),
            Ok(ParsedSearchFlags {
                direction: 1,
                wrapscan: Some(1),
                mask: 0,
            })
        );
        assert_eq!(parse_search_flags(b"wc", false), Err((Some(1), 1)));
        assert_eq!(parse_search_flags(b"bX", true), Err((None, 1)));
    }

    #[test]
    fn should_prefix_global_func_checks_nonempty_non_snr_and_prefix() {
        assert!(should_prefix_global_func(b"Foo", b"g:F"));
        assert!(!should_prefix_global_func(b"<SNR>1_Foo", b"g:"));
        assert!(!should_prefix_global_func(b"", b"g:"));
        assert!(!should_prefix_global_func(b"Foo", b"F"));
        assert!(!should_prefix_global_func(b"Foo", b"g"));
    }

    #[test]
    fn format_builtin_completion_name_appends_parens_within_bounds() {
        let mut buf = [0u8; 16];
        assert!(format_builtin_completion_name(b"abs", false, &mut buf));
        assert_eq!(&buf[..5], b"abs(\0");

        assert!(format_builtin_completion_name(b"argc", true, &mut buf));
        assert_eq!(&buf[..7], b"argc()\0");

        let mut tiny = [0u8; 4];
        assert!(!format_builtin_completion_name(b"abs", false, &mut tiny));
    }

    #[test]
    fn find_internal_slot_bounds_checks_positions_and_ranges() {
        let positions = [0u8, 0u8, 1u8, 0u8];
        let mut ranges = [[0u16; 2]; 4 * 256];
        ranges[3 * 256 + usize::from(b'a')] = [4, 7];
        ranges[2 * 256 + usize::from(b'x')] = [5, 5];

        assert_eq!(find_internal_slot(b"abs", &positions, &ranges), Some(4..7));
        assert_eq!(find_internal_slot(b"ax", &positions, &ranges), None);
        assert_eq!(find_internal_slot(b"toolong", &positions, &ranges), None);
        assert_eq!(find_internal_slot(b"abs", &positions, &[]), None);
    }
}
