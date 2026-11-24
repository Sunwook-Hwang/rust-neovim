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
#[repr(C)]
pub struct Host(pub u8);
impl Host {
    #[inline(always)]
    fn evaluator(&self) -> *const EvaluatorHost {
        &raw const funcs_retired::native::reovim_evaluator_host
    }
    #[inline(always)]
    fn user(&self) -> *const userfunc::UserFunctionHost {
        &raw const funcs_retired::native::reovim_user_function_host
    }
    #[inline(always)]
    fn definitions(&self) -> *const Builtin {
        funcs_retired::BUILTIN_FUNCTIONS
    }
    #[inline(always)]
    fn name_index(&self) -> *mut i32 {
        &raw mut remaining_builtins_funcs_retired::reovim_remaining_name_index
    }
    #[inline(always)]
    fn io(&self) -> *mut u8 {
        (&raw mut funcs_retired::native::IObuff).cast()
    }
    #[inline(always)]
    fn emsg_off(&self) -> *mut i32 {
        (&raw mut funcs_retired::native::emsg_off).cast()
    }
    #[inline(always)]
    fn verbose(&self) -> *const i64 {
        (&raw const funcs_retired::native::p_verbose).cast()
    }
    #[inline(always)]
    fn wild_ignore_case(&self) -> *const i32 {
        (&raw const funcs_retired::native::p_wic).cast()
    }
    #[inline(always)]
    fn completeslash(&self) -> *mut *mut u8 {
        #[cfg(windows)]
        {
            &raw mut funcs_retired::native::p_csl
        }
        #[cfg(not(windows))]
        {
            ptr::null_mut()
        }
    }
    #[inline(always)]
    fn empty_option(&self) -> *mut u8 {
        #[cfg(windows)]
        {
            &raw mut funcs_retired::native::empty_string_option
        }
        #[cfg(not(windows))]
        {
            ptr::null_mut()
        }
    }
    #[inline(always)]
    fn expand_fields(&self) -> *const usize {
        (&raw const remaining_builtins_funcs_retired::reovim_remaining_expand_fields).cast()
    }
    #[inline(always)]
    fn expand_constants(&self) -> *const i32 {
        (&raw const remaining_builtins_funcs_retired::reovim_remaining_expand_constants).cast()
    }
}
unsafe fn value_host(_h: &Host) -> *const ValueHost {
    &raw const crate::value::typval_retired::reovim_value_host
}
unsafe fn string(h: &Host, value: *const Value, buffer: *mut u8) -> *const u8 {
    unsafe {
        let v = value_host(h);
        let text = crate::value::reovim_tv_get_string_buf_chk(v, value, buffer);
        if text.is_null() { (*v).empty() } else { text }
    }
}
/// # Safety
/// Completion context is a Native expand_T and definition table ends with a null name.
pub unsafe extern "C" fn reovim_remaining_function_name(
    context: *mut c_void,
    index: i32,
    host: *const Host,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if index == 0 {
            *h.name_index() = -1;
        }
        if *h.name_index() < 0 {
            let name = userfunc::reovim_user_get_user_func_name(h.user(), context, index);
            if !name.is_null() {
                let pattern = *context.cast::<*const u8>();
                if *name != 0 && *name != b'<' && *pattern == b'g' && *pattern.add(1) == b':' {
                    return parser::reovim_cat_prefix_varname(h.evaluator(), i32::from(b'g'), name);
                }
                return name;
            }
        }
        *h.name_index() = (*h.name_index()).wrapping_add(1);
        let definition = &*h.definitions().add(*h.name_index() as usize);
        let key = definition.name;
        if key.is_null() {
            return ptr::null_mut();
        }
        let length = garray::string_len(key);
        ptr::copy_nonoverlapping(key, h.io(), length);
        *h.io().add(length) = b'(';
        if definition.max == 0 {
            *h.io().add(length + 1) = b')';
            *h.io().add(length + 2) = 0;
        } else {
            *h.io().add(length + 1) = 0;
        }
        h.io()
    }
}
/// # Safety
/// Return list owns copied tag paths; cursor storage follows Native tagname_T layout.
pub unsafe extern "C" fn reovim_remaining_tagfiles(result: *mut Value, host: *const Host) {
    unsafe {
        let h = &*host;
        let v = value_host(h);
        crate::value::reovim_tv_list_alloc_ret(v, result, -1);
        let filename = crate::allocation::xmalloc(PATH_CAPACITY).cast::<u8>();
        let mut first = 1;
        let mut cursor = core::mem::MaybeUninit::<TagCursor>::uninit();
        while funcs_retired::native::get_tagfname(cursor.as_mut_ptr(), first, filename) == 1 {
            crate::value::reovim_tv_list_append_string(v, (*result).data.list, filename, -1);
            first = 0;
        }
        funcs_retired::native::tagname_free(cursor.as_mut_ptr());
        crate::allocation::xfree(filename.cast());
    }
}
/// # Safety
/// Values follow menu_get's optional string mode and Native menu tree contract.
pub unsafe extern "C" fn reovim_remaining_menu(
    args: *mut Value,
    result: *mut Value,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let v = value_host(h);
        crate::value::reovim_tv_list_alloc_ret(v, result, -3);
        let mut modes = MENU_ALL_MODES;
        let mut mode_buffer = [0u8; 65];
        if (*args.add(1)).kind == STRING {
            let text = string(h, args.add(1), mode_buffer.as_mut_ptr());
            modes = funcs_retired::native::get_menu_cmd_modes(
                text,
                false,
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
        let mut path_buffer = [0u8; 65];
        let path = string(h, args, path_buffer.as_mut_ptr());
        funcs_retired::native::menu_get(path.cast_mut(), modes, (*result).data.list);
    }
}
/// # Safety
/// Local Ex command owns its duplicated command string; expansion may replace that allocation.
pub unsafe extern "C" fn reovim_remaining_expandcmd(
    args: *mut Value,
    result: *mut Value,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let v = value_host(h);
        let silent = (*args.add(1)).kind != DICT
            || crate::value::reovim_tv_dict_get_bool(
                v,
                (*args.add(1)).data.dict,
                c"errmsg".as_ptr().cast(),
                0,
            ) == 0;
        (*result).kind = STRING;
        let mut buffer = [0u8; 65];
        let text = string(h, args, buffer.as_mut_ptr());
        let mut command = duplicate(&*v, text, garray::string_len(text));
        let mut ex: userfunc::ExCommand = core::mem::zeroed();
        ex.command = command;
        ex.arg = command;
        ex.index = EXPAND_USER_COMMAND;
        ex.argument_flags |= WILD_NOSPACE;
        let mut error = ptr::null();
        if silent {
            *h.emsg_off() = (*h.emsg_off()).wrapping_add(1);
        }
        if funcs_retired::native::expand_filename(&mut ex, &mut command, &mut error) == 0
            && !silent
            && !error.is_null()
            && *error != 0
        {
            (crate::value::typval_retired::reovim_value_message)(error);
        }
        if silent {
            *h.emsg_off() = (*h.emsg_off()).wrapping_sub(1);
        }
        (*result).data.string = command;
    }
}
/// # Safety
/// Native caller provides aligned expand_T scratch storage and platform field offsets.
pub unsafe extern "C" fn reovim_remaining_expand(
    args: *mut Value,
    result: *mut Value,
    context: *mut c_void,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let v = value_host(h);
        let flags = core::slice::from_raw_parts(h.expand_constants(), 7);
        let mut options = flags[0];
        let mut error = false;
        let saved = if h.completeslash().is_null() {
            ptr::null_mut()
        } else {
            let old = *h.completeslash();
            *h.completeslash() = h.empty_option();
            old
        };
        (*result).kind = STRING;
        if (*args.add(1)).kind != UNKNOWN
            && (*args.add(2)).kind != UNKNOWN
            && crate::value::reovim_tv_get_number_chk(v, args.add(2), &mut error) != 0
            && !error
        {
            (*result).kind = LIST;
            (*result).data.list = ptr::null_mut();
        }
        let mut buffer = [0u8; 65];
        let text = string(h, args, buffer.as_mut_ptr());
        if matches!(*text, b'%' | b'#' | b'<') {
            if *h.verbose() == 0 {
                *h.emsg_off() = (*h.emsg_off()).wrapping_add(1);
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
            if *h.verbose() == 0 {
                *h.emsg_off() = (*h.emsg_off()).wrapping_sub(1);
            } else if !message.is_null() {
                (crate::value::typval_retired::reovim_value_message)(message);
            }
            if (*result).kind == LIST {
                crate::value::reovim_tv_list_alloc_ret(v, result, isize::from(!output.is_null()));
                if !output.is_null() {
                    crate::value::reovim_tv_list_append_string(v, (*result).data.list, output, -1);
                }
                crate::allocation::xfree(output.cast());
            } else {
                (*result).data.string = output;
            }
        } else {
            if (*args.add(1)).kind != UNKNOWN
                && crate::value::reovim_tv_get_number_chk(v, args.add(1), &mut error) != 0
            {
                options |= flags[1];
            }
            if !error {
                funcs_retired::native::ExpandInit(context);
                *context.byte_add(*h.expand_fields()).cast::<i32>() = flags[4];
                if *h.wild_ignore_case() != 0 {
                    options = options.wrapping_add(flags[2]);
                }
                if (*result).kind == STRING {
                    (*result).data.string = funcs_retired::native::ExpandOne(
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
                    let count = *context.byte_add(*h.expand_fields().add(1)).cast::<i32>();
                    crate::value::reovim_tv_list_alloc_ret(v, result, count as isize);
                    let mut i = 0;
                    while i < *context.byte_add(*h.expand_fields().add(1)).cast::<i32>() {
                        let files = *context
                            .byte_add(*h.expand_fields().add(2))
                            .cast::<*mut *mut u8>();
                        crate::value::reovim_tv_list_append_string(
                            v,
                            (*result).data.list,
                            *files.add(i as usize),
                            -1,
                        );
                        i += 1;
                    }
                    funcs_retired::native::ExpandCleanup(context);
                }
            } else {
                (*result).data.string = ptr::null_mut();
            }
        }
        if !h.completeslash().is_null() {
            *h.completeslash() = saved;
        }
    }
}

/// # Safety
/// Generated bucket tables describe the current Native builtin definition table;
/// every candidate has the requested length and the supplied name is NUL terminated.
pub unsafe extern "C" fn reovim_remaining_find_internal(
    name: *const u8,
    definitions: *const Builtin,
    positions: *const u8,
    length_count: usize,
    ranges: *const u16,
) -> *const Builtin {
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
/// # Safety
/// Search flags are a Native value; optional output mask accumulates in caller storage.
pub unsafe extern "C" fn reovim_remaining_search_flags(
    value: *const Value,
    flags: *mut i32,
) -> i32 {
    unsafe {
        if (*value).kind == UNKNOWN {
            return 1;
        }
        let wrapscan = remaining_builtins_funcs_retired::search_wrapscan();
        let mut buffer = [0u8; 65];
        let mut text = crate::value::reovim_tv_get_string_buf_chk(
            &raw const crate::value::typval_retired::reovim_value_host,
            value,
            buffer.as_mut_ptr(),
        );
        if text.is_null() {
            return 0;
        }
        let mut direction = 1;
        while *text != 0 {
            match *text {
                b'b' => direction = -1,
                b'w' => *wrapscan = 1,
                b'W' => *wrapscan = 0,
                byte => {
                    let index = match byte {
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
                    let mask = if flags.is_null() {
                        0
                    } else {
                        index.map_or(0, |i| SEARCH_FLAG_MASKS[i])
                    };
                    if mask == 0 {
                        crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::reovim_rpc_invalid(text);
                        direction = 0;
                    } else {
                        *flags |= mask;
                    }
                }
            }
            if direction == 0 {
                break;
            }
            text = text.add(1);
        }
        direction
    }
}

#[path = "remaining_builtins_funcs_retired.rs"]
pub(crate) mod remaining_builtins_funcs_retired;
