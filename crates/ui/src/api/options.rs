//! Option APIs own validation and temporary filetype-buffer restoration together.
use super::{helpers, vim};
use crate::{
    allocation::{self, Arena},
    decoration::{ApiDict as Dict, ApiError as Error, ApiObject as Object, ApiString as String},
    options::{self, OptionData, OptionString, OptionValue},
    storage::{buffer, memline},
    value::window::{self},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Options {
    pub present: u64,
    pub scope: String,
    pub win: i32,
    pub buf: i32,
    pub filetype: String,
}

impl Options {
    fn has_scope(&self) -> bool {
        self.present & super::keydict_masks::option::BIT_SCOPE != 0
    }

    fn has_win(&self) -> bool {
        self.present & super::keydict_masks::option::BIT_WIN != 0
    }

    fn has_buf(&self) -> bool {
        self.present & super::keydict_masks::option::BIT_BUF != 0
    }

    fn has_filetype(&self) -> bool {
        self.present & super::keydict_masks::option::BIT_FILETYPE != 0
    }
}

fn parse_option_scope(scope: &[u8]) -> Option<i32> {
    match scope {
        b"local" => Some(2),
        b"global" => Some(1),
        _ => None,
    }
}

fn format_option_scope_mismatch(
    requested_scope: i32,
    is_global: bool,
    is_buf_local: bool,
    is_win_local: bool,
    name: &[u8],
) -> Vec<u8> {
    let mut text = Vec::with_capacity(54 + name.len());
    text.extend_from_slice(if requested_scope == 2 {
        b"'buf' cannot be passed for "
    } else {
        b"'win' cannot be passed for "
    });
    if is_global {
        text.extend_from_slice(b"global ");
    }
    if is_buf_local {
        text.extend_from_slice(b"buffer-local ");
    } else if is_win_local {
        text.extend_from_slice(b"window-local ");
    }
    text.extend_from_slice(b"option '");
    text.extend_from_slice(name);
    text.push(b'\'');
    text
}

/// `EVENT_FILETYPE`
const EVENT_FILETYPE: i32 = 58;
use super::helpers::{bytes, set_error as fail};
use crate::screen::field;
#[allow(clippy::too_many_arguments)] // Preserve the Native multi-output validator ABI.
unsafe fn validate(
    o: *const Options,
    name: *const u8,
    index: *mut i32,
    flags: *mut i32,
    scope: *mut i32,
    from: *mut *mut c_void,
    ft: *mut *const u8,
    e: *mut Error,
) -> i32 {
    unsafe {
        let o = &*o;
        if o.has_scope() {
            let Some(parsed) = parse_option_scope(bytes(o.scope.data)) else {
                helpers::expected(
                    e,
                    c"scope".as_ptr().cast(),
                    c"'local' or 'global'".as_ptr().cast(),
                    ptr::null(),
                );
                return 0;
            };
            *flags = parsed;
        }
        *scope = 0;
        if !ft.is_null() && o.has_filetype() {
            *ft = o.filetype.data;
        }
        if o.has_win() {
            *scope = 1;
            *from = helpers::reovim_api_find_window_by_handle(o.win, e);
            if (*e).kind != -1 {
                return 0;
            }
        }
        if o.has_buf() {
            if o.has_scope() && *flags == 1 {
                fail(e, 1, b"cannot use both global 'scope' and 'buf'");
                return 0;
            }
            *flags = 2;
            *scope = 2;
            *from = helpers::reovim_api_find_buffer_by_handle(o.buf, e);
            if (*e).kind != -1 {
                return 0;
            }
        }
        if o.has_filetype() && (o.has_buf() || o.has_scope() || o.has_win()) {
            fail(e, 1, b"cannot use 'filetype' with 'scope', 'buf' or 'win'");
            return 0;
        }
        if o.has_win() && o.has_buf() {
            fail(e, 1, b"cannot use both 'buf' and 'win'");
            return 0;
        }
        let name_bytes = bytes(name);
        *index = options::lookup::find(name_bytes);
        if *index == -1 {
            let mut text = Vec::with_capacity(16 + name_bytes.len());
            text.extend_from_slice(b"Unknown option '");
            text.extend_from_slice(name_bytes);
            text.push(b'\'');
            fail(e, 1, &text);
        } else if (*scope == 1 || *scope == 2) && !options::reovim_option_has_scope(*index, *scope)
        {
            let text = format_option_scope_mismatch(
                *scope,
                options::reovim_option_has_scope(*index, 0),
                options::reovim_option_has_scope(*index, 2),
                options::reovim_option_has_scope(*index, 1),
                name_bytes,
            );
            fail(e, 1, &text);
        }
        i32::from((*e).kind == -1)
    }
}
unsafe fn ft_buffer(
    ft: *const u8,
    aco: *mut c_void,
    used: *mut bool,
    e: *mut Error,
) -> *mut c_void {
    unsafe {
        *used = false;
        if ft.is_null() {
            return ptr::null_mut();
        }
        let b = window::reovim_buflist_new(
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            crate::value::window::DUMMY_BUFFER_CREATION_FLAG,
        );
        if b.is_null() {
            fail(e, 0, b"Could not create internal buffer");
            return b;
        }
        if memline::lifecycle::reovim_storage_open(b) == 0 {
            fail(e, 0, b"Could not load internal buffer");
            return b;
        }
        let mut reference = buffer::Reference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        };
        buffer::reovim_buffer_reference(&mut reference, b);
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(aco, b);
        *used = true;
        for (index, text) in [
            (vim::vim_hf::scratch_option_ids()[0], c"hide"),
            (vim::vim_hf::scratch_option_ids()[1], c"nofile"),
        ] {
            let value = OptionValue {
                kind: 2,
                data: OptionData {
                    string: OptionString {
                        data: text.as_ptr().cast_mut().cast(),
                        size: text.count_bytes(),
                    },
                },
            };
            options::reovim_set_option_direct(index, value, 2, crate::options::NO_SCRIPT_ID);
        }
        debug_assert!(
            *field::<i32>(
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .field(reovim_state::typed_refs::buf::MEMFILE),
                super::vim::MEMFILE_FD
            ) < 0
        );
        *field::<i32>(b, super::vim::SWAP_FILE) = 0;
        *field::<i32>(b, super::vim::MODELINE) = 0;
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .field(reovim_state::typed_refs::buf::FILETYPE) = allocation::reovim_xstrdup(ft);
        if !crate::value::window::eval_retired::reovim_window_has_event(EVENT_FILETYPE) {
            return b;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        let did = do_filetype_autocmd(b, true);
        helpers::reovim_api_try_leave(&saved, e);
        if !window::reovim_bufref_valid((&mut reference as *mut buffer::Reference).cast()) {
            if (*e).kind == -1 {
                fail(e, 0, b"Internal buffer was deleted");
            }
            return ptr::null_mut();
        }
        if !did && (*e).kind == -1 {
            fail(e, 0, b"Could not execute FileType autocommands");
        }
        b
    }
}
unsafe fn wipe(b: *mut c_void) {
    unsafe {
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut reference = buffer::Reference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        };
        buffer::reovim_buffer_reference(&mut reference, b);
        window::reovim_close_windows(b, false);
        if window::reovim_bufref_valid((&mut reference as *mut buffer::Reference).cast())
            && b != *crate::value::window::host::current_buf()
            && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::WINDOWS)
                == 0
        {
            window::reovim_wipe_buffer(b, false);
        }
        if window::reovim_bufref_valid((&mut reference as *mut buffer::Reference).cast()) {
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::FLAGS) &=
                !crate::value::window::DUMMY_BUFFER_FLAG;
        }
        crate::value::window::eval_retired::reovim_window_block(false);
    }
}
unsafe fn get(name: String, o: *const Options, e: *mut Error, aco: *mut c_void) -> Object {
    unsafe {
        let (mut index, mut flags, mut scope, mut from, mut ft) =
            (0, 0, 0, ptr::null_mut(), ptr::null());
        if validate(
            o, name.data, &mut index, &mut flags, &mut scope, &mut from, &mut ft, e,
        ) == 0
        {
            return helpers::nil();
        }
        let mut used = false;
        let b = ft_buffer(ft, aco, &mut used, e);
        if (*e).kind != -1 {
            if used {
                crate::value::window::eval_retired::reovim_buffer_restore_buffer(aco);
            }
            if !b.is_null() {
                wipe(b);
            }
            return helpers::nil();
        }
        if !b.is_null() {
            debug_assert!(from.is_null());
            from = b;
        }
        let value = options::reovim_get_option_value_for(index, flags, scope, from, e);
        if !b.is_null() {
            if used {
                crate::value::window::eval_retired::reovim_buffer_restore_buffer(aco);
            }
            wipe(b);
        }
        if (*e).kind == -1 && value.kind == -1 {
            helpers::reovim_api_api_err_invalid(e, c"option".as_ptr().cast(), name.data, 0, true);
        }
        if (*e).kind != -1 {
            options::reovim_optval_free(value);
            helpers::nil()
        } else {
            options::reovim_optval_as_object(value)
        }
    }
}
unsafe fn set(id: u64, name: String, value: Object, o: *const Options, e: *mut Error) {
    unsafe {
        let (mut index, mut flags, mut scope, mut to) = (0, 0, 0, ptr::null_mut());
        if validate(
            o,
            name.data,
            &mut index,
            &mut flags,
            &mut scope,
            &mut to,
            ptr::null_mut(),
            e,
        ) == 0
        {
            return;
        }
        if scope == 1 && flags == 0 && options::reovim_option_has_scope(index, 0) {
            flags = 2;
        }
        let mut invalid = false;
        let original_kind = value.kind;
        let value = options::reovim_object_as_optval(value, &mut invalid);
        if invalid {
            helpers::expected(
                e,
                c"value".as_ptr().cast(),
                c"valid option type".as_ptr().cast(),
                helpers::reovim_api_api_typename(original_kind),
            );
            return;
        }
        let saved = helpers::reovim_api_api_set_sctx(id);
        options::reovim_set_option_value_for(name.data, index, value, flags, scope, to, e);
        *crate::api::helpers::helpers_hf::script() = saved;
    }
}
unsafe fn all(a: *mut Arena, _e: *mut Error) -> Dict {
    unsafe { options::reovim_get_all_vimoptions(a.cast()) }
}
unsafe fn info(name: String, o: *const Options, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let (mut index, mut flags, mut scope, mut from) = (0, 0, 0, ptr::null_mut());
        if validate(
            o,
            name.data,
            &mut index,
            &mut flags,
            &mut scope,
            &mut from,
            ptr::null_mut(),
            e,
        ) == 0
        {
            return helpers::empty_dict();
        }
        let b = if scope == 2 {
            from
        } else {
            *crate::value::window::host::current_buf()
        };
        let win = if scope == 1 {
            from
        } else {
            *crate::value::window::host::current_win()
        };
        options::reovim_get_vimoption(
            OptionString {
                data: name.data,
                size: name.size,
            },
            flags,
            b,
            win,
            a.cast(),
            e,
        )
    }
}
// `api/options.c` is not compiled under REOVIM_RUST_CORE: its API entry points live here.
use crate::autocmd::retired::do_filetype_autocmd;
/// Stack scratch with the size and alignment of C `aco_save_T`.
#[repr(C, align(8))]
struct AcoSave([u8; 56]);
/// # Safety
/// Retains Neovim's `nvim_get_option_value` C entry point contract.
pub unsafe extern "C-unwind" fn entry_nvim_get_option_value(
    name: String,
    o: *const Options,
    e: *mut Error,
) -> Object {
    let mut aco = AcoSave([0u8; 56]);
    // SAFETY: `aco` is stack-owned with `aco_save_T` layout; caller upholds C-unwind ABI.
    unsafe { get(name, o, e, (&raw mut aco).cast()) }
}
/// # Safety
/// Retains Neovim's `nvim_set_option_value` C entry point contract.
pub unsafe extern "C-unwind" fn entry_nvim_set_option_value(
    id: u64,
    name: String,
    value: Object,
    o: *const Options,
    e: *mut Error,
) {
    unsafe { set(id, name, value, o, e) }
}
/// # Safety
/// Retains Neovim's `nvim_get_all_options_info` C entry point contract.
pub unsafe extern "C-unwind" fn entry_nvim_get_all_options_info(
    a: *mut Arena,
    e: *mut Error,
) -> Dict {
    unsafe { all(a, e) }
}
/// # Safety
/// Retains Neovim's `nvim_get_option_info2` C entry point contract.
pub unsafe extern "C-unwind" fn entry_nvim_get_option_info2(
    name: String,
    o: *const Options,
    a: *mut Arena,
    e: *mut Error,
) -> Dict {
    // SAFETY: Caller upholds Neovim's `nvim_get_option_info2` C entry point contract.
    unsafe { info(name, o, a, e) }
}

#[cfg(test)]
mod options_api_safe_tests {
    use super::{AcoSave, Options, format_option_scope_mismatch, parse_option_scope};

    #[test]
    fn parse_option_scope_and_mismatch_formatter() {
        assert_eq!(parse_option_scope(b"local"), Some(2));
        assert_eq!(parse_option_scope(b"global"), Some(1));
        assert_eq!(parse_option_scope(b"invalid"), None);

        assert_eq!(
            format_option_scope_mismatch(2, true, false, true, b"number"),
            b"'buf' cannot be passed for global window-local option 'number'"
        );
        assert_eq!(
            format_option_scope_mismatch(1, false, true, false, b"filetype"),
            b"'win' cannot be passed for buffer-local option 'filetype'"
        );

        let empty_str = crate::decoration::ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        };
        let opts = Options {
            present: super::super::keydict_masks::option::BIT_BUF
                | super::super::keydict_masks::option::BIT_SCOPE,
            scope: empty_str,
            win: 0,
            buf: 1,
            filetype: empty_str,
        };
        assert!(opts.has_scope());
        assert!(opts.has_buf());
        assert!(!opts.has_win());
        assert!(!opts.has_filetype());
        assert_eq!(core::mem::size_of::<AcoSave>(), 56);
        assert_eq!(core::mem::align_of::<AcoSave>(), 8);
    }
}
