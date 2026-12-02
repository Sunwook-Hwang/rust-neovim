//! Option APIs own validation and temporary filetype-buffer restoration together.
use super::{helpers, vim};
use crate::{
    allocation::{self, Arena},
    decoration::{ApiDict as Dict, ApiError as Error, ApiObject as Object, ApiString as String},
    options::{self, OptionData, OptionHost, OptionString, OptionValue},
    storage::{buffer, memline},
    value::window::{self, WindowHost},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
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
/// `EVENT_FILETYPE`
const EVENT_FILETYPE: i32 = 58;
/// `1 << KEYSET_OPTIDX_option__{scope,win,buf,filetype}`
const OPTION_BITS: [u64; 4] = [
    super::keydict_masks::option::BIT_SCOPE,
    super::keydict_masks::option::BIT_WIN,
    super::keydict_masks::option::BIT_BUF,
    super::keydict_masks::option::BIT_FILETYPE,
];

unsafe fn api() -> &'static vim::Host {
    &vim::reovim_api_vim_host
}
unsafe fn windows() -> &'static WindowHost {
    unsafe { &*vim::vim_hf::windows() }
}
unsafe fn options() -> *const OptionHost {
    unsafe { (*vim::vim_hf::grids()).options() }
}
unsafe fn fail(e: *mut Error, kind: i32, text: &[u8]) {
    unsafe { helpers::set_error(&*vim::vim_hf::helpers(), e, kind, text) }
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.byte_add(o).cast() }
}
unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
fn has(o: &Options, k: usize) -> bool {
    o.present & OPTION_BITS[k] != 0
}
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
        if has(o, 0) {
            *flags = match bytes(o.scope.data) {
                b"local" => 2,
                b"global" => 1,
                _ => {
                    helpers::expected(
                        &*vim::vim_hf::helpers(),
                        e,
                        c"scope".as_ptr().cast(),
                        c"'local' or 'global'".as_ptr().cast(),
                        ptr::null(),
                    );
                    return 0;
                }
            };
        }
        *scope = 0;
        if !ft.is_null() && has(o, 3) {
            *ft = o.filetype.data;
        }
        if has(o, 1) {
            *scope = 1;
            *from = helpers::reovim_api_find_window_by_handle(vim::vim_hf::helpers(), o.win, e);
            if (*e).kind != -1 {
                return 0;
            }
        }
        if has(o, 2) {
            if has(o, 0) && *flags == 1 {
                fail(e, 1, b"cannot use both global 'scope' and 'buf'");
                return 0;
            }
            *flags = 2;
            *scope = 2;
            *from = helpers::reovim_api_find_buffer_by_handle(vim::vim_hf::helpers(), o.buf, e);
            if (*e).kind != -1 {
                return 0;
            }
        }
        if has(o, 3) && (has(o, 2) || has(o, 0) || has(o, 1)) {
            fail(e, 1, b"cannot use 'filetype' with 'scope', 'buf' or 'win'");
            return 0;
        }
        if has(o, 1) && has(o, 2) {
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
        } else if (*scope == 1 || *scope == 2)
            && !options::reovim_option_has_scope(*index, *scope, options())
        {
            let mut text = Vec::with_capacity(54 + name_bytes.len());
            text.extend_from_slice(if *scope == 2 {
                b"'buf' cannot be passed for "
            } else {
                b"'win' cannot be passed for "
            });
            if options::reovim_option_has_scope(*index, 0, options()) {
                text.extend_from_slice(b"global ");
            }
            if options::reovim_option_has_scope(*index, 2, options()) {
                text.extend_from_slice(b"buffer-local ");
            } else if options::reovim_option_has_scope(*index, 1, options()) {
                text.extend_from_slice(b"window-local ");
            }
            text.extend_from_slice(b"option '");
            text.extend_from_slice(name_bytes);
            text.push(b'\'');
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
        let _a = api();
        let buffers = (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host)
            .cast::<buffer::Host>();
        let b = window::reovim_buflist_new(
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            crate::value::window::DUMMY_BUFFER_CREATION_FLAG,
            vim::vim_hf::windows(),
        );
        if b.is_null() {
            fail(e, 0, b"Could not create internal buffer");
            return b;
        }
        if memline::lifecycle::reovim_storage_open(b, vim::vim_hf::storage()) == 0 {
            fail(e, 0, b"Could not load internal buffer");
            return b;
        }
        let mut reference = mem::zeroed::<buffer::Reference>();
        buffer::reovim_buffer_reference(&mut reference, b, buffers);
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
            options::reovim_set_option_direct(
                index,
                value,
                2,
                crate::options::NO_SCRIPT_ID,
                options(),
            );
        }
        debug_assert!(
            *field::<i32>(
                *field::<*mut c_void>(b, crate::value::window::BUFFER_MEMFILE),
                super::vim::MEMFILE_FD
            ) < 0
        );
        *field::<i32>(b, super::vim::SWAP_FILE) = 0;
        *field::<i32>(b, super::vim::MODELINE) = 0;
        *field::<*mut u8>(b, crate::value::window::BUFFER_FILETYPE) =
            allocation::reovim_xstrdup(ft, (*buffers).allocation());
        if !crate::value::window::eval_retired::reovim_window_has_event(EVENT_FILETYPE) {
            return b;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim::vim_hf::helpers(), &mut saved);
        let did = do_filetype_autocmd(b, true);
        helpers::reovim_api_try_leave(vim::vim_hf::helpers(), &saved, e);
        if !window::reovim_bufref_valid(
            (&mut reference as *mut buffer::Reference).cast(),
            vim::vim_hf::windows(),
        ) {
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
        let w = windows();
        let _a = api();
        crate::value::window::eval_retired::reovim_window_block(true);
        let mut reference = mem::zeroed::<buffer::Reference>();
        buffer::reovim_buffer_reference(
            &mut reference,
            b,
            (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host)
                .cast::<buffer::Host>(),
        );
        window::reovim_close_windows(b, false, vim::vim_hf::windows());
        if window::reovim_bufref_valid(
            (&mut reference as *mut buffer::Reference).cast(),
            vim::vim_hf::windows(),
        ) && b != *w.current_buf()
            && *field::<i32>(b, crate::value::window::BUF_WINDOWS) == 0
        {
            window::reovim_wipe_buffer(b, false, vim::vim_hf::windows());
        }
        if window::reovim_bufref_valid(
            (&mut reference as *mut buffer::Reference).cast(),
            vim::vim_hf::windows(),
        ) {
            *field::<i32>(b, crate::value::window::BUFFER_FLAGS) &=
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
        let value = options::reovim_get_option_value_for(index, flags, scope, from, e, options());
        if !b.is_null() {
            if used {
                crate::value::window::eval_retired::reovim_buffer_restore_buffer(aco);
            }
            wipe(b);
        }
        if (*e).kind == -1 && value.kind == -1 {
            helpers::reovim_api_api_err_invalid(
                vim::vim_hf::helpers(),
                e,
                c"option".as_ptr().cast(),
                name.data,
                0,
                true,
            );
        }
        if (*e).kind != -1 {
            options::reovim_optval_free(value, options());
            helpers::nil()
        } else {
            options::reovim_optval_as_object(value, options())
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
        if scope == 1 && flags == 0 && options::reovim_option_has_scope(index, 0, options()) {
            flags = 2;
        }
        let mut invalid = false;
        let original_kind = value.kind;
        let value = options::reovim_object_as_optval(value, &mut invalid, options());
        if invalid {
            helpers::expected(
                &*vim::vim_hf::helpers(),
                e,
                c"value".as_ptr().cast(),
                c"valid option type".as_ptr().cast(),
                helpers::reovim_api_api_typename(original_kind),
            );
            return;
        }
        let saved = helpers::reovim_api_api_set_sctx(vim::vim_hf::helpers(), id);
        options::reovim_set_option_value_for(
            name.data,
            index,
            value,
            flags,
            scope,
            to,
            e,
            options(),
        );
        *crate::api::helpers::helpers_hf::script() = saved;
    }
}
unsafe fn all(a: *mut Arena, _e: *mut Error) -> Dict {
    unsafe { options::reovim_get_all_vimoptions(a.cast(), options()) }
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
            return mem::zeroed();
        }
        let w = windows();
        let b = if scope == 2 { from } else { *w.current_buf() };
        let win = if scope == 1 { from } else { *w.current_win() };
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
            options(),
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
    let mut aco = mem::MaybeUninit::<AcoSave>::uninit();
    unsafe { get(name, o, e, aco.as_mut_ptr().cast()) }
}
/// # Safety
/// Retains Neovim's `nvim_set_option_value` C entry point contract.
#[unsafe(export_name = "nvim_set_option_value")]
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
#[unsafe(export_name = "nvim_get_option_info2")]
pub unsafe extern "C-unwind" fn entry_nvim_get_option_info2(
    name: String,
    o: *const Options,
    a: *mut Arena,
    e: *mut Error,
) -> Dict {
    unsafe { info(name, o, a, e) }
}
