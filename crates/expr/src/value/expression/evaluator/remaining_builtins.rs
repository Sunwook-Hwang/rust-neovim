//! Remaining name/path builtin bodies share existing Rust value and user-function kernels.
use super::*;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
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
/// `MAXPATHL` (formerly `Host::path_capacity`).
const PATH_CAPACITY: usize = 4096;
/// `MENU_ALL_MODES` (formerly `Host::menu_all`).
const MENU_ALL_MODES: i32 = 127;
/// `EXPAND_USER_COMMANDS` sentinel (formerly `Host::user_command`).
const EXPAND_USER_COMMAND: i32 = -1;
/// `WILD_NOSPACE`-style flag (formerly `Host::nospace`).
const WILD_NOSPACE: u32 = 16;
/// `IObuff` capacity (`IOSIZE` in `globals_retired.rs`).
const IO_BUFFER_SIZE: usize = 1025;

impl TagCursor {
    const fn empty() -> Self {
        Self {
            tags: ptr::null_mut(),
            next: ptr::null_mut(),
            initialized: 0,
            help_index: 0,
            search: ptr::null_mut(),
        }
    }
}

#[inline(always)]
fn definitions() -> *const Builtin {
    funcs_retired::BUILTIN_FUNCTIONS
}
#[inline(always)]
fn io() -> *mut u8 {
    funcs_retired::native::IObuff.get().cast()
}
#[inline(always)]
fn wild_ignore_case() -> *const i32 {
    funcs_retired::native::p_wic.get().cast_const().cast()
}

/// Restores `'completeslash'` (`p_csl`) on drop on Windows; no-op elsewhere.
#[cfg(windows)]
struct CompleteSlashGuard(*mut u8);

#[cfg(windows)]
impl CompleteSlashGuard {
    fn swap(value: *mut u8) -> *mut u8 {
        // SAFETY: On Windows, `p_csl` is initialized main-thread option storage.
        unsafe { ptr::replace(funcs_retired::native::p_csl.get(), value) }
    }

    fn enter() -> Self {
        Self(Self::swap(
            funcs_retired::native::empty_string_option.get().cast(),
        ))
    }
}

#[cfg(windows)]
impl Drop for CompleteSlashGuard {
    fn drop(&mut self) {
        Self::swap(self.0);
    }
}

#[cfg(not(windows))]
struct CompleteSlashGuard;

#[cfg(not(windows))]
impl CompleteSlashGuard {
    fn enter() -> Self {
        Self
    }
}

/// Temporarily suppresses error message emission (`emsg_off`) when `silent` is true.
struct EmsgOffGuard(bool);

impl EmsgOffGuard {
    fn enter(silent: bool) -> Self {
        if silent {
            reovim_base::editor_globals::add_emsg_off(1);
        }
        Self(silent)
    }
}

impl Drop for EmsgOffGuard {
    fn drop(&mut self) {
        if self.0 {
            reovim_base::editor_globals::add_emsg_off(-1);
        }
    }
}

fn should_prefix_global_user_func(name: &[u8], pattern: &[u8]) -> bool {
    !name.is_empty() && name[0] != b'<' && pattern.starts_with(b"g:")
}

fn format_builtin_completion_name(key: &[u8], zero_args: bool, dst: &mut [u8]) -> Option<usize> {
    let suffix: &[u8] = if zero_args { b"()\0" } else { b"(\0" };
    let total = key.len().checked_add(suffix.len())?;
    let out = dst.get_mut(..total)?;
    out[..key.len()].copy_from_slice(key);
    out[key.len()..].copy_from_slice(suffix);
    Some(total)
}

pub(crate) unsafe fn reovim_remaining_function_name(context: *mut c_void, index: i32) -> *mut u8 {
    if index == 0 {
        remaining_builtins_funcs_retired::set_name_index(-1);
    }
    // SAFETY: `context` is a live `expand_T*`, `BUILTIN_FUNCTIONS` is NUL-terminated, and `IObuff` has `IO_BUFFER_SIZE` bytes.
    unsafe {
        if remaining_builtins_funcs_retired::get_name_index() < 0 {
            let name = userfunc::reovim_user_get_user_func_name(context, index);
            if !name.is_null() {
                let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
                let pattern = *context.cast::<*const u8>();
                let pattern_bytes = if pattern.is_null() {
                    &[][..]
                } else {
                    CStr::from_ptr(pattern.cast()).to_bytes()
                };
                if should_prefix_global_user_func(name_bytes, pattern_bytes) {
                    return parser::reovim_cat_prefix_varname(i32::from(b'g'), name);
                }
                return name;
            }
        }
        let next_idx = remaining_builtins_funcs_retired::get_name_index().wrapping_add(1);
        remaining_builtins_funcs_retired::set_name_index(next_idx);
        let Ok(idx) = usize::try_from(next_idx) else {
            return ptr::null_mut();
        };
        let definition = &*definitions().add(idx);
        let key = definition.name;
        if key.is_null() {
            return ptr::null_mut();
        }
        let key_bytes = CStr::from_ptr(key.cast()).to_bytes();
        let dst = core::slice::from_raw_parts_mut(io(), IO_BUFFER_SIZE);
        if format_builtin_completion_name(key_bytes, definition.max == 0, dst).is_none() {
            return ptr::null_mut();
        }
        io()
    }
}

pub(crate) fn reovim_remaining_tagfiles(result: &mut Value) {
    let mut ret_val = ValueMut::from_value(result);
    let Some(mut list) = ret_val.alloc_list(-1) else {
        return;
    };
    let mut cursor = TagCursor::empty();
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
        .and_then(|v| safe_tv::get_string_buf(v, &mut path_buffer))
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
        .and_then(|v| safe_tv::get_string_buf(v, &mut buffer))
        .unwrap_or(c"");
    let mut command = crate::value::duplicate_bytes(text.to_bytes());
    let mut ex = userfunc::empty_ex_command();
    ex.command = command;
    ex.arg = command;
    ex.index = EXPAND_USER_COMMAND;
    ex.argument_flags |= WILD_NOSPACE;
    let mut error = ptr::null();
    let _emsg_guard = EmsgOffGuard::enter(silent);
    // SAFETY: `ex`, `command`, and `error` are live stack storage; `error`, when non-null, is NUL-terminated.
    unsafe {
        if funcs_retired::native::expand_filename((&raw mut ex).cast(), &mut command, &mut error)
            == 0
            && !silent
            && !error.is_null()
            && *error != 0
        {
            safe_tv::emit_error(CStr::from_ptr(error.cast()));
        }
    }
    ValueMut::from_value(result).set_owned_string(command);
}

fn expand_var_expr(text: &CStr, result: &mut Value, want_list: bool) {
    let silent_verbose = retired::hosts::p_verbose() == 0;
    let emsg_guard = EmsgOffGuard::enter(silent_verbose);
    let mut length = 0;
    let mut message = ptr::null();
    // SAFETY: `text` is a valid `CStr`; `eval_vars` returns an owned string or null and sets `message` to a NUL-terminated error string or null.
    let output = unsafe {
        let out = funcs_retired::native::eval_vars(
            text.as_ptr().cast_mut().cast(),
            text.as_ptr().cast(),
            &mut length,
            ptr::null_mut(),
            &mut message,
            ptr::null_mut(),
            false,
        );
        drop(emsg_guard);
        if !silent_verbose && !message.is_null() {
            safe_tv::emit_error(CStr::from_ptr(message.cast()));
        }
        if want_list {
            if let Some(mut list) =
                ValueMut::from_value(result).alloc_list(isize::from(!out.is_null()))
                && !out.is_null()
            {
                list.append_bytes(CStr::from_ptr(out.cast()).to_bytes());
            }
            crate::allocation::xfree(out.cast());
            return;
        }
        out
    };
    ValueMut::from_value(result).set_owned_string(output);
}

fn write_expand_i32_field(
    storage: &mut remaining_builtins_funcs_retired::ExpandStorage,
    byte_offset: usize,
    value: i32,
) {
    let word = byte_offset / 8;
    let shift = byte_offset % 8;
    let mut bytes = storage[word].to_ne_bytes();
    bytes[shift..shift + 4].copy_from_slice(&value.to_ne_bytes());
    storage[word] = u64::from_ne_bytes(bytes);
}

fn read_expand_i32_field(
    storage: &remaining_builtins_funcs_retired::ExpandStorage,
    byte_offset: usize,
) -> i32 {
    let word = byte_offset / 8;
    let shift = byte_offset % 8;
    let bytes = storage[word].to_ne_bytes();
    let mut out = [0u8; 4];
    out.copy_from_slice(&bytes[shift..shift + 4]);
    i32::from_ne_bytes(out)
}

pub(crate) fn reovim_remaining_expand(
    args: &mut [Value; 3],
    result: &mut Value,
    context_storage: &mut remaining_builtins_funcs_retired::ExpandStorage,
) {
    let flags = &remaining_builtins_funcs_retired::reovim_remaining_expand_constants;
    let fields = &remaining_builtins_funcs_retired::reovim_remaining_expand_fields;
    let mut options = flags[0];
    let mut error = false;
    let _csl_guard = CompleteSlashGuard::enter();
    ValueMut::from_value(result).set_empty_string();
    let mut want_list = false;
    if !TypvalRef::from_ref(&args[1]).is_unknown() && !TypvalRef::from_ref(&args[2]).is_unknown() {
        let (n, err) = safe_tv::get_number_checked(&args[2]);
        if err {
            error = true;
        } else if n != 0 {
            result.kind = LIST;
            result.data.list = ptr::null_mut();
            want_list = true;
        }
    }
    let mut buffer = [0u8; 65];
    let text = safe_tv::get_string_buf(&args[0], &mut buffer).unwrap_or(c"");
    if matches!(text.to_bytes().first(), Some(b'%' | b'#' | b'<')) {
        expand_var_expr(text, result, want_list);
    } else {
        if !TypvalRef::from_ref(&args[1]).is_unknown() {
            let (n, err) = safe_tv::get_number_checked(&args[1]);
            if err {
                error = true;
            }
            if n != 0 {
                options |= flags[1];
            }
        }
        if !error {
            // SAFETY: `context_storage` is valid `ExpandStorage` (`392` bytes) and `fields` holds valid `expand_T` offsets.
            unsafe {
                funcs_retired::native::ExpandInit(context_storage.as_mut_ptr().cast());
                write_expand_i32_field(context_storage, fields[0], flags[4]);
                if *wild_ignore_case() != 0 {
                    options = options.wrapping_add(flags[2]);
                }
                if !want_list {
                    let expanded = funcs_retired::native::ExpandOne(
                        context_storage.as_mut_ptr().cast(),
                        text.as_ptr().cast_mut().cast(),
                        ptr::null_mut(),
                        options,
                        flags[5],
                    );
                    ValueMut::from_value(result).set_owned_string(expanded);
                } else {
                    funcs_retired::native::ExpandOne(
                        context_storage.as_mut_ptr().cast(),
                        text.as_ptr().cast_mut().cast(),
                        ptr::null_mut(),
                        options,
                        flags[6],
                    );
                    let count = read_expand_i32_field(context_storage, fields[1]);
                    if let Some(mut list) = ValueMut::from_value(result).alloc_list(count as isize)
                    {
                        let files_ptr = *context_storage
                            .as_ptr()
                            .byte_add(fields[2])
                            .cast::<*mut *mut u8>();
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
                    funcs_retired::native::ExpandCleanup(context_storage.as_mut_ptr().cast());
                }
            }
        }
    }
}

fn lookup_builtin_bucket_range(
    name: &[u8],
    positions: &[u8],
    ranges: &[u16],
) -> Option<core::ops::Range<usize>> {
    let length = name.len();
    let &position = positions.get(length)?;
    let &ch = name.get(usize::from(position))?;
    let slot = length.checked_mul(256)?.checked_add(usize::from(ch))?;
    let base = slot.checked_mul(2)?;
    let low = usize::from(*ranges.get(base)?);
    let high = usize::from(*ranges.get(base + 1)?);
    (low <= high).then_some(low..high)
}

pub(crate) unsafe fn reovim_remaining_find_internal(
    name: *const u8,
    definitions: *const Builtin,
    positions: *const u8,
    length_count: usize,
    ranges: *const u16,
) -> *const Builtin {
    // SAFETY: `name` is NUL-terminated and bucket tables (`positions`, `ranges`, `definitions`) match `length_count`.
    unsafe {
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        let positions_slice = core::slice::from_raw_parts(positions, length_count);
        let ranges_slice = core::slice::from_raw_parts(ranges, length_count * 256 * 2);
        let Some(range) = lookup_builtin_bucket_range(bytes, positions_slice, ranges_slice) else {
            return ptr::null();
        };
        for i in range {
            let candidate = definitions.add(i);
            if CStr::from_ptr((*candidate).name.cast()).to_bytes() == bytes {
                return candidate;
            }
        }
        ptr::null()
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
        ParsedSearchFlags, format_builtin_completion_name, lookup_builtin_bucket_range,
        parse_search_flags, read_expand_i32_field, should_prefix_global_user_func,
        write_expand_i32_field,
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
    fn completion_and_expand_storage_helpers_are_pure_safe() {
        assert!(should_prefix_global_user_func(b"Foo", b"g:F"));
        assert!(!should_prefix_global_user_func(b"", b"g:"));
        assert!(!should_prefix_global_user_func(b"<SNR>1_f", b"g:"));
        assert!(!should_prefix_global_user_func(b"Foo", b"g"));

        let mut buf = [0u8; 16];
        assert_eq!(
            format_builtin_completion_name(b"len", false, &mut buf),
            Some(5)
        );
        assert_eq!(&buf[..5], b"len(\0");
        assert_eq!(
            format_builtin_completion_name(b"pwd", true, &mut buf),
            Some(6)
        );
        assert_eq!(&buf[..6], b"pwd()\0");
        let mut tiny = [0u8; 4];
        assert_eq!(
            format_builtin_completion_name(b"pwd", true, &mut tiny),
            None
        );

        let mut storage = [0u64; 49];
        write_expand_i32_field(&mut storage, 8, 2);
        write_expand_i32_field(&mut storage, 80, 42);
        assert_eq!(read_expand_i32_field(&storage, 8), 2);
        assert_eq!(read_expand_i32_field(&storage, 80), 42);
    }

    #[test]
    fn lookup_builtin_bucket_range_bounds_checks_tables() {
        let positions = [0u8, 0, 1];
        let mut ranges = vec![0u16; 3 * 256 * 2];
        let slot = 2 * 256 + usize::from(b'r');
        ranges[slot * 2] = 4;
        ranges[slot * 2 + 1] = 7;

        assert_eq!(
            lookup_builtin_bucket_range(b"tr", &positions, &ranges),
            Some(4..7)
        );
        assert_eq!(
            lookup_builtin_bucket_range(b"long", &positions, &ranges),
            None
        );
        assert_eq!(lookup_builtin_bucket_range(b"", &positions, &ranges), None);
    }
}
