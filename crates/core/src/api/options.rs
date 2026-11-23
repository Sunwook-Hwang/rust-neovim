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
#[repr(C)]
pub struct Host {
    pub api: *const vim::Host,
    pub buffers: *const buffer::Host,
    pub filetype_event: i32,
    pub filetype_autocmd: unsafe extern "C-unwind" fn(*mut c_void, bool) -> bool,
    pub bits: [u64; 4],
}
unsafe fn windows(h: &Host) -> &WindowHost {
    unsafe { &*(*h.api).windows }
}
unsafe fn options(h: &Host) -> *const OptionHost {
    unsafe { (*(*h.api).grids).options }
}
unsafe fn fail(h: &Host, e: *mut Error, kind: i32, text: &[u8]) {
    unsafe { helpers::set_error(&*(*h.api).helpers, e, kind, text) }
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.byte_add(o).cast() }
}
unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn has(h: &Host, o: &Options, k: usize) -> bool {
    o.present & h.bits[k] != 0
}
#[allow(clippy::too_many_arguments)] // Preserve the Native multi-output validator ABI.
unsafe fn validate(
    h: &Host,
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
        if has(h, o, 0) {
            *flags = match bytes(o.scope.data) {
                b"local" => 2,
                b"global" => 1,
                _ => {
                    helpers::expected(
                        &*(*h.api).helpers,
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
        if !ft.is_null() && has(h, o, 3) {
            *ft = o.filetype.data;
        }
        if has(h, o, 1) {
            *scope = 1;
            *from = helpers::reovim_api_find_window_by_handle((*h.api).helpers, o.win, e);
            if (*e).kind != -1 {
                return 0;
            }
        }
        if has(h, o, 2) {
            if has(h, o, 0) && *flags == 1 {
                fail(h, e, 1, b"cannot use both global 'scope' and 'buf'");
                return 0;
            }
            *flags = 2;
            *scope = 2;
            *from = helpers::reovim_api_find_buffer_by_handle((*h.api).helpers, o.buf, e);
            if (*e).kind != -1 {
                return 0;
            }
        }
        if has(h, o, 3) && (has(h, o, 2) || has(h, o, 0) || has(h, o, 1)) {
            fail(
                h,
                e,
                1,
                b"cannot use 'filetype' with 'scope', 'buf' or 'win'",
            );
            return 0;
        }
        if has(h, o, 1) && has(h, o, 2) {
            fail(h, e, 1, b"cannot use both 'buf' and 'win'");
            return 0;
        }
        let name_bytes = bytes(name);
        *index = options::lookup::find(name_bytes);
        if *index == -1 {
            let mut text = Vec::with_capacity(16 + name_bytes.len());
            text.extend_from_slice(b"Unknown option '");
            text.extend_from_slice(name_bytes);
            text.push(b'\'');
            fail(h, e, 1, &text);
        } else if (*scope == 1 || *scope == 2)
            && !options::reovim_option_has_scope(*index, *scope, options(h))
        {
            let mut text = Vec::with_capacity(54 + name_bytes.len());
            text.extend_from_slice(if *scope == 2 {
                b"'buf' cannot be passed for "
            } else {
                b"'win' cannot be passed for "
            });
            if options::reovim_option_has_scope(*index, 0, options(h)) {
                text.extend_from_slice(b"global ");
            }
            if options::reovim_option_has_scope(*index, 2, options(h)) {
                text.extend_from_slice(b"buffer-local ");
            } else if options::reovim_option_has_scope(*index, 1, options(h)) {
                text.extend_from_slice(b"window-local ");
            }
            text.extend_from_slice(b"option '");
            text.extend_from_slice(name_bytes);
            text.push(b'\'');
            fail(h, e, 1, &text);
        }
        i32::from((*e).kind == -1)
    }
}
unsafe fn ft_buffer(
    h: &Host,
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
        let w = windows(h);
        let api = &*h.api;
        let b = window::reovim_buflist_new(
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            w.dummy_buffer_creation_flag,
            api.windows,
        );
        if b.is_null() {
            fail(h, e, 0, b"Could not create internal buffer");
            return b;
        }
        if memline::lifecycle::reovim_storage_open(b, api.storage) == 0 {
            fail(h, e, 0, b"Could not load internal buffer");
            return b;
        }
        let mut reference = mem::zeroed::<buffer::Reference>();
        buffer::reovim_buffer_reference(&mut reference, b, h.buffers);
        (w.prep_buffer)(aco, b);
        *used = true;
        for (index, text) in [
            (api.scratch_option_ids[0], c"hide"),
            (api.scratch_option_ids[1], c"nofile"),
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
                (*options(h)).no_script_id,
                options(h),
            );
        }
        debug_assert!(
            *field::<i32>(*field::<*mut c_void>(b, w.buffer_memfile), api.memfile_fd) < 0
        );
        *field::<i32>(b, api.swap_file) = 0;
        *field::<i32>(b, api.modeline) = 0;
        *field::<*mut u8>(b, w.buffer_filetype) =
            allocation::reovim_xstrdup(ft, (*h.buffers).allocation);
        if !(w.has_event)(h.filetype_event) {
            return b;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(api.helpers, &mut saved);
        let did = (h.filetype_autocmd)(b, true);
        helpers::reovim_api_try_leave(api.helpers, &saved, e);
        if !window::reovim_bufref_valid(
            (&mut reference as *mut buffer::Reference).cast(),
            api.windows,
        ) {
            if (*e).kind == -1 {
                fail(h, e, 0, b"Internal buffer was deleted");
            }
            return ptr::null_mut();
        }
        if !did && (*e).kind == -1 {
            fail(h, e, 0, b"Could not execute FileType autocommands");
        }
        b
    }
}
unsafe fn wipe(h: &Host, b: *mut c_void) {
    unsafe {
        let w = windows(h);
        (w.block)(true);
        let mut reference = mem::zeroed::<buffer::Reference>();
        buffer::reovim_buffer_reference(&mut reference, b, h.buffers);
        window::reovim_close_windows(b, false, (*h.api).windows);
        if window::reovim_bufref_valid(
            (&mut reference as *mut buffer::Reference).cast(),
            (*h.api).windows,
        ) && b != *w.current_buf
            && *field::<i32>(b, w.buf_windows) == 0
        {
            window::reovim_wipe_buffer(b, false, (*h.api).windows);
        }
        if window::reovim_bufref_valid(
            (&mut reference as *mut buffer::Reference).cast(),
            (*h.api).windows,
        ) {
            *field::<i32>(b, w.buffer_flags) &= !w.dummy_buffer_flag;
        }
        (w.block)(false);
    }
}
unsafe fn get(
    h: &Host,
    name: String,
    o: *const Options,
    e: *mut Error,
    aco: *mut c_void,
) -> Object {
    unsafe {
        let (mut index, mut flags, mut scope, mut from, mut ft) =
            (0, 0, 0, ptr::null_mut(), ptr::null());
        if validate(
            h, o, name.data, &mut index, &mut flags, &mut scope, &mut from, &mut ft, e,
        ) == 0
        {
            return helpers::nil();
        }
        let mut used = false;
        let b = ft_buffer(h, ft, aco, &mut used, e);
        if (*e).kind != -1 {
            if used {
                (windows(h).restore_buffer)(aco);
            }
            if !b.is_null() {
                wipe(h, b);
            }
            return helpers::nil();
        }
        if !b.is_null() {
            debug_assert!(from.is_null());
            from = b;
        }
        let value = options::reovim_get_option_value_for(index, flags, scope, from, e, options(h));
        if !b.is_null() {
            if used {
                (windows(h).restore_buffer)(aco);
            }
            wipe(h, b);
        }
        if (*e).kind == -1 && value.kind == -1 {
            helpers::reovim_api_api_err_invalid(
                (*h.api).helpers,
                e,
                c"option".as_ptr().cast(),
                name.data,
                0,
                true,
            );
        }
        if (*e).kind != -1 {
            options::reovim_optval_free(value, options(h));
            helpers::nil()
        } else {
            options::reovim_optval_as_object(value, options(h))
        }
    }
}
unsafe fn set(h: &Host, id: u64, name: String, value: Object, o: *const Options, e: *mut Error) {
    unsafe {
        let (mut index, mut flags, mut scope, mut to) = (0, 0, 0, ptr::null_mut());
        if validate(
            h,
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
        if scope == 1 && flags == 0 && options::reovim_option_has_scope(index, 0, options(h)) {
            flags = 2;
        }
        let mut invalid = false;
        let original_kind = value.kind;
        let value = options::reovim_object_as_optval(value, &mut invalid, options(h));
        if invalid {
            helpers::expected(
                &*(*h.api).helpers,
                e,
                c"value".as_ptr().cast(),
                c"valid option type".as_ptr().cast(),
                helpers::reovim_api_api_typename(original_kind),
            );
            return;
        }
        let saved = helpers::reovim_api_api_set_sctx((*h.api).helpers, id);
        options::reovim_set_option_value_for(
            name.data,
            index,
            value,
            flags,
            scope,
            to,
            e,
            options(h),
        );
        *(*(*h.api).helpers).script = saved;
    }
}
unsafe fn all(h: &Host, a: *mut Arena, _e: *mut Error) -> Dict {
    unsafe { options::reovim_get_all_vimoptions(a.cast(), options(h)) }
}
unsafe fn info(h: &Host, name: String, o: *const Options, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let (mut index, mut flags, mut scope, mut from) = (0, 0, 0, ptr::null_mut());
        if validate(
            h,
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
        let w = windows(h);
        let b = if scope == 2 { from } else { *w.current_buf };
        let win = if scope == 1 { from } else { *w.current_win };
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
            options(h),
        )
    }
}
// `api/options.c` is not compiled under REOVIM_RUST_CORE: its Host table and API entry
// points live here.
unsafe extern "C" {
    static reovim_storage_buffer_host: buffer::Host;
}
unsafe extern "C-unwind" {
    fn do_filetype_autocmd(buf: *mut c_void, force: bool) -> bool;
}
unsafe impl Sync for Host {}
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_option_host: Host = Host {
    api: &raw const crate::api::vim::reovim_api_vim_host,
    buffers: &raw const reovim_storage_buffer_host,
    // EVENT_FILETYPE
    filetype_event: 58,
    filetype_autocmd: do_filetype_autocmd,
    // 1 << KEYSET_OPTIDX_option__{scope,win,buf,filetype}
    bits: [1 << 3, 1 << 2, 1 << 1, 1 << 4],
};
/// Stack scratch with the size and alignment of C `aco_save_T`.
#[repr(C, align(8))]
struct AcoSave([u8; 56]);
/// # Safety
/// Retains Neovim's `nvim_get_option_value` C entry point contract.
#[unsafe(export_name = "nvim_get_option_value")]
pub unsafe extern "C-unwind" fn entry_nvim_get_option_value(
    name: String,
    o: *const Options,
    e: *mut Error,
) -> Object {
    let mut aco = mem::MaybeUninit::<AcoSave>::uninit();
    unsafe {
        get(
            &crate::api::options::reovim_api_option_host,
            name,
            o,
            e,
            aco.as_mut_ptr().cast(),
        )
    }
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
    unsafe {
        set(
            &crate::api::options::reovim_api_option_host,
            id,
            name,
            value,
            o,
            e,
        )
    }
}
/// # Safety
/// Retains Neovim's `nvim_get_all_options_info` C entry point contract.
#[unsafe(export_name = "nvim_get_all_options_info")]
pub unsafe extern "C-unwind" fn entry_nvim_get_all_options_info(
    a: *mut Arena,
    e: *mut Error,
) -> Dict {
    unsafe { all(&crate::api::options::reovim_api_option_host, a, e) }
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
    unsafe { info(&crate::api::options::reovim_api_option_host, name, o, a, e) }
}

/// # Safety
/// Output holds capacity usize cells; null is valid only for a capacity query.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_option_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<Options>(),
        mem::align_of::<Options>(),
        mem::offset_of!(Options, present),
        mem::offset_of!(Options, scope),
        mem::offset_of!(Options, win),
        mem::offset_of!(Options, buf),
        mem::offset_of!(Options, filetype),
        mem::size_of::<Host>(),
        mem::align_of::<Host>(),
        mem::offset_of!(Host, api),
        mem::offset_of!(Host, buffers),
        mem::offset_of!(Host, filetype_event),
        mem::offset_of!(Host, filetype_autocmd),
        mem::offset_of!(Host, bits),
        mem::size_of::<OptionValue>(),
        mem::align_of::<OptionValue>(),
        mem::size_of::<buffer::Reference>(),
        mem::align_of::<buffer::Reference>(),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
