//! Remaining name/path builtin bodies share existing Rust value and user-function kernels.
use super::*;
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
#[inline(always)]
fn definitions() -> *const Builtin {
    funcs_retired::BUILTIN_FUNCTIONS
}
#[inline(always)]
fn io() -> *mut u8 {
    funcs_retired::native::IObuff.get().cast()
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
#[inline(always)]
fn expand_fields() -> *const usize {
    (&raw const remaining_builtins_funcs_retired::reovim_remaining_expand_fields).cast()
}
#[inline(always)]
fn expand_constants() -> *const i32 {
    (&raw const remaining_builtins_funcs_retired::reovim_remaining_expand_constants).cast()
}
use reovim_features::safe_facade::tv_string_or_empty as string;
pub(crate) unsafe fn reovim_remaining_function_name(context: *mut c_void, index: i32) -> *mut u8 {
    // SAFETY: `context` is a live `expand_T*` and `BUILTIN_FUNCTIONS` is NUL-terminated.
    unsafe {
        if index == 0 {
            remaining_builtins_funcs_retired::set_name_index(-1);
        }
        if remaining_builtins_funcs_retired::get_name_index() < 0 {
            let name = userfunc::reovim_user_get_user_func_name(context, index);
            if !name.is_null() {
                let pattern = *context.cast::<*const u8>();
                if *name != 0 && *name != b'<' && *pattern == b'g' && *pattern.add(1) == b':' {
                    return parser::reovim_cat_prefix_varname(i32::from(b'g'), name);
                }
                return name;
            }
        }
        let next_idx = remaining_builtins_funcs_retired::get_name_index().wrapping_add(1);
        remaining_builtins_funcs_retired::set_name_index(next_idx);
        let definition = &*definitions().add(next_idx as usize);
        let key = definition.name;
        if key.is_null() {
            return ptr::null_mut();
        }
        let length = garray::string_len(key);
        ptr::copy_nonoverlapping(key, io(), length);
        *io().add(length) = b'(';
        if definition.max == 0 {
            *io().add(length + 1) = b')';
            *io().add(length + 2) = 0;
        } else {
            *io().add(length + 1) = 0;
        }
        io()
    }
}

pub(crate) fn reovim_remaining_tagfiles(result: &mut Value) {
    // SAFETY: `result` is a valid writable `Value` on the editor thread.
    unsafe {
        crate::value::reovim_tv_list_alloc_ret(result, -1);
        let filename = crate::allocation::xmalloc(PATH_CAPACITY).cast::<u8>();
        let mut first = 1;
        let mut cursor = TagCursor {
            tags: ptr::null_mut(),
            next: ptr::null_mut(),
            initialized: 0,
            help_index: 0,
            search: ptr::null_mut(),
        };
        while funcs_retired::native::get_tagfname((&raw mut cursor).cast(), first, filename) == 1 {
            crate::value::reovim_tv_list_append_string(result.data.list, filename, -1);
            first = 0;
        }
        funcs_retired::native::tagname_free((&raw mut cursor).cast());
        crate::allocation::xfree(filename.cast());
    }
}
pub(crate) fn reovim_remaining_menu(args: &mut [Value], result: &mut Value) {
    // SAFETY: `args` and `result` are valid references on the editor main thread.
    unsafe {
        crate::value::reovim_tv_list_alloc_ret(result, -3);
        let mut modes = MENU_ALL_MODES;
        let mut mode_buffer = [0u8; 65];
        if let Some(arg1) = args.get(1)
            && arg1.kind == STRING
        {
            let text = string(arg1, mode_buffer.as_mut_ptr());
            modes = funcs_retired::native::get_menu_cmd_modes(
                text,
                false,
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
        let mut path_buffer = [0u8; 65];
        let path = string(&args[0], path_buffer.as_mut_ptr());
        funcs_retired::native::menu_get(path.cast_mut(), modes, result.data.list);
    }
}
pub(crate) fn reovim_remaining_expandcmd(args: &mut [Value], result: &mut Value) {
    // SAFETY: `args` and `result` are valid references on the editor main thread.
    unsafe {
        let silent = !args.get(1).is_some_and(|arg1| {
            arg1.kind == DICT
                && crate::value::reovim_tv_dict_get_bool(
                    arg1.data.dict,
                    c"errmsg".as_ptr().cast(),
                    0,
                ) != 0
        });
        result.kind = STRING;
        let mut buffer = [0u8; 65];
        let text = string(&args[0], buffer.as_mut_ptr());
        let mut command = duplicate(text, garray::string_len(text));
        let mut ex = userfunc::empty_ex_command();
        ex.command = command;
        ex.arg = command;
        ex.index = EXPAND_USER_COMMAND;
        ex.argument_flags |= WILD_NOSPACE;
        let mut error = ptr::null();
        if silent {
            reovim_base::editor_globals::add_emsg_off(1);
        }
        if funcs_retired::native::expand_filename((&raw mut ex).cast(), &mut command, &mut error)
            == 0
            && !silent
            && !error.is_null()
            && *error != 0
        {
            (crate::value::typval_retired::reovim_value_message)(error);
        }
        if silent {
            reovim_base::editor_globals::add_emsg_off(-1);
        }
        result.data.string = command;
    }
}
pub(crate) fn reovim_remaining_expand(
    args: &mut [Value; 3],
    result: &mut Value,
    context_storage: &mut remaining_builtins_funcs_retired::ExpandStorage,
) {
    let context: *mut c_void = context_storage.as_mut_ptr().cast();
    // SAFETY: `args`, `result`, and `context_storage` are valid references on the editor main thread.
    unsafe {
        let flags = core::slice::from_raw_parts(expand_constants(), 7);
        let mut options = flags[0];
        let mut error = false;
        let saved = if completeslash().is_null() {
            ptr::null_mut()
        } else {
            let old = *completeslash();
            *completeslash() = empty_option();
            old
        };
        result.kind = STRING;
        if args[1].kind != UNKNOWN
            && args[2].kind != UNKNOWN
            && crate::value::reovim_tv_get_number_chk(&args[2], &mut error) != 0
            && !error
        {
            result.kind = LIST;
            result.data.list = ptr::null_mut();
        }
        let mut buffer = [0u8; 65];
        let text = string(&args[0], buffer.as_mut_ptr());
        if matches!(*text, b'%' | b'#' | b'<') {
            if *verbose() == 0 {
                reovim_base::editor_globals::add_emsg_off(1);
            }
            let mut length = 0;
            let mut message = ptr::null();
            let output = funcs_retired::native::eval_vars(
                text.cast_mut(),
                text,
                &mut length,
                ptr::null_mut(),
                &mut message,
                ptr::null_mut(),
                false,
            );
            if *verbose() == 0 {
                reovim_base::editor_globals::add_emsg_off(-1);
            } else if !message.is_null() {
                (crate::value::typval_retired::reovim_value_message)(message);
            }
            if result.kind == LIST {
                crate::value::reovim_tv_list_alloc_ret(result, isize::from(!output.is_null()));
                if !output.is_null() {
                    crate::value::reovim_tv_list_append_string(result.data.list, output, -1);
                }
                crate::allocation::xfree(output.cast());
            } else {
                result.data.string = output;
            }
        } else {
            if args[1].kind != UNKNOWN
                && crate::value::reovim_tv_get_number_chk(&args[1], &mut error) != 0
            {
                options |= flags[1];
            }
            if !error {
                funcs_retired::native::ExpandInit(context);
                *context.byte_add(*expand_fields()).cast::<i32>() = flags[4];
                if *wild_ignore_case() != 0 {
                    options = options.wrapping_add(flags[2]);
                }
                if result.kind == STRING {
                    result.data.string = funcs_retired::native::ExpandOne(
                        context,
                        text.cast_mut(),
                        ptr::null_mut(),
                        options,
                        flags[5],
                    );
                } else {
                    funcs_retired::native::ExpandOne(
                        context,
                        text.cast_mut(),
                        ptr::null_mut(),
                        options,
                        flags[6],
                    );
                    let count = *context.byte_add(*expand_fields().add(1)).cast::<i32>();
                    crate::value::reovim_tv_list_alloc_ret(result, count as isize);
                    let mut i = 0;
                    while i < *context.byte_add(*expand_fields().add(1)).cast::<i32>() {
                        let files = *context
                            .byte_add(*expand_fields().add(2))
                            .cast::<*mut *mut u8>();
                        crate::value::reovim_tv_list_append_string(
                            result.data.list,
                            *files.add(i as usize),
                            -1,
                        );
                        i += 1;
                    }
                    funcs_retired::native::ExpandCleanup(context);
                }
            } else {
                result.data.string = ptr::null_mut();
            }
        }
        if !completeslash().is_null() {
            *completeslash() = saved;
        }
    }
}

pub(crate) unsafe fn reovim_remaining_find_internal(
    name: *const u8,
    definitions: *const Builtin,
    positions: *const u8,
    length_count: usize,
    ranges: *const u16,
) -> *const Builtin {
    // SAFETY: `name` is NUL-terminated and bucket tables match `definitions`.
    unsafe {
        let length = garray::string_len(name);
        if length >= length_count {
            return ptr::null();
        }
        let position = *positions.add(length) as usize;
        if position >= length {
            return ptr::null();
        }
        let slot = length * 256 + usize::from(*name.add(position));
        let low = usize::from(*ranges.add(slot * 2));
        let high = usize::from(*ranges.add(slot * 2 + 1));
        let bytes = core::slice::from_raw_parts(name, length);
        for i in low..high {
            let candidate = definitions.add(i);
            if bytes == core::slice::from_raw_parts((*candidate).name, length) {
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

pub(crate) fn reovim_remaining_search_flags(value: &Value, flags: Option<&mut i32>) -> i32 {
    if value.kind == UNKNOWN {
        return 1;
    }
    // SAFETY: `value` is a live `Value` and `search_wrapscan` is initialized on the editor thread.
    unsafe {
        let wrapscan = remaining_builtins_funcs_retired::search_wrapscan();
        let mut buffer = [0u8; 65];
        let text = crate::value::reovim_tv_get_string_buf_chk(value, buffer.as_mut_ptr());
        if text.is_null() {
            return 0;
        }
        let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        match parse_search_flags(bytes, flags.is_some()) {
            Ok(parsed) => {
                if let Some(ws) = parsed.wrapscan {
                    *wrapscan = ws;
                }
                if let Some(flags) = flags {
                    *flags |= parsed.mask;
                }
                parsed.direction
            }
            Err((ws_opt, bad_offset)) => {
                if let Some(ws) = ws_opt {
                    *wrapscan = ws;
                }
                crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(
                    core::ffi::CStr::from_ptr(text.add(bad_offset).cast()),
                );
                0
            }
        }
    }
}

#[path = "remaining_builtins_funcs_retired.rs"]
pub mod remaining_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{ParsedSearchFlags, parse_search_flags};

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
}
