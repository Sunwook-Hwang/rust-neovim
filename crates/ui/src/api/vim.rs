#![allow(unused_variables)]
//! Editor APIs compose canonical owners; callbacks retain Native ordering and lifetimes.
#![allow(clippy::too_many_arguments)]
use core::cell::Cell;
pub(crate) const SWAP_FILE: usize = 10672;
pub(crate) const MODELINE: usize = 10576;
use super::{converter, helpers};
use crate::{
    allocation::{self, Arena},
    command::normal,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    event::{channel, rpc_channel},
    highlight::{self, core as hlcore},
    highlight_group,
    input::{
        buffer, mapping, os,
        register::{self, YankRegister},
        state,
    },
    keycodes,
    screen::{self, Screen},
    upcalls as executor,
    value::{
        self,
        context::{self, Context},
        window::{self},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};

#[repr(C)]
pub struct ContextOptions {
    pub present: u64,
    pub types: Array,
}
#[repr(C)]
pub struct NamespaceOptions {
    pub present: u64,
    pub win: i32,
}
#[repr(C)]
pub struct RuntimeOptions {
    pub is_lua: bool,
    pub do_source: bool,
}
#[repr(C)]
pub struct EchoOptions {
    pub present: u64,
    pub err: bool,
    pub verbose: bool,
    pub truncate: bool,
    pub kind: String,
    pub id: Object,
    pub title: String,
    pub status: String,
    pub percent: i64,
    pub source: String,
    pub data: Dict,
}
impl Default for EchoOptions {
    fn default() -> Self {
        Self {
            present: 0,
            err: false,
            verbose: false,
            truncate: false,
            kind: helpers::empty_string(),
            id: helpers::nil(),
            title: helpers::empty_string(),
            status: helpers::empty_string(),
            percent: 0,
            source: helpers::empty_string(),
            data: helpers::empty_dict(),
        }
    }
}
#[repr(C)]
pub struct RedrawOptions {
    pub present: u64,
    pub flush: bool,
    pub cursor: bool,
    pub valid: bool,
    pub statuscolumn: bool,
    pub statusline: bool,
    pub tabline: bool,
    pub winbar: bool,
    pub range: Array,
    pub win: i32,
    pub buf: i32,
}
#[repr(C)]
pub struct CompleteOptions {
    pub present: u64,
    pub info: String,
}
#[repr(C)]
pub struct TerminalOptions {
    pub present: u64,
    pub on_input: i32,
    pub force_crlf: bool,
}
#[repr(C)]
pub struct StatuslineOptions {
    pub present: u64,
    pub win: i32,
    pub max_width: i64,
    pub fillchar: String,
    pub highlights: bool,
    pub winbar: bool,
    pub tabline: bool,
    pub statuscol_line: i64,
}
#[repr(C)]
pub struct Stats {
    pub fsync: i64,
    pub redraw: i64,
    pub log_skip: i16,
}
// `buf_T`, `win_T`, `memfile_T` offsets and API/UI constants.
const MODE_CAPACITY: usize = 4;
const UPD_NOT_VALID: i32 = 40;
const BUFFER_ACTION: i32 = 0;
const BUFFER_FIRST: i32 = 1;
const SOURCE_NONE: i32 = 0;
const CD_GLOBAL: i32 = 2;
const WIN_ALLOCATED_GRID: usize = 10320;
const MAX_SCHAR: usize = 32;
const CLEAR_REDRAW: i32 = 50;
const PUT_END: i32 = 2;
const UPD_VALID: i32 = 10;
const COMPLETE_POPUP_FLAG: u32 = 16;
const COPY_BUFFER_FLAGS: i32 = 5;
const BUF_SWAP_FILE: usize = 10672;
const BUF_MODELINE: usize = 10576;
pub(crate) const MEMFILE_FD: usize = 16;
const LOCAL_OPTION: i32 = 2;
const BUFFER_OPTION_SCOPE: i32 = 2;
const INTERNAL_STREAM_KIND: i32 = 4;

#[allow(unused)]
pub mod vim_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn context_types_bit() -> u64 {
        (2)
    }
    #[inline(always)]
    pub(crate) fn context_all() -> *const i32 {
        (&raw const crate::value::context::kCtxAll)
    }
    #[inline(always)]
    pub(crate) fn stats() -> *const Stats {
        (crate::startup::globals_retired::g_stats
            .get()
            .cast_const()
            .cast::<Stats>())
    }
    #[inline(always)]
    pub(crate) fn internal_call_mask() -> u64 {
        (1 << 63)
    }
    #[inline(always)]
    pub(crate) fn invalid_channel() -> *const u8 {
        ((&raw const crate::startup::globals_retired::e_invchan).cast::<u8>())
    }
    #[inline(always)]
    pub(crate) fn windows_platform() -> bool {
        (cfg!(windows))
    }
    #[inline(always)]
    pub(crate) fn screen() -> *const Screen {
        &Screen
    }
    #[inline(always)]
    pub(crate) fn ns_win_bit() -> u64 {
        (2)
    }
    #[inline(always)]
    pub(crate) fn hl_update_bit() -> u64 {
        (8192)
    }
    #[inline(always)]
    pub(crate) fn hl_url_bit() -> u64 {
        (32)
    }
    #[inline(always)]
    pub(crate) fn mouse_codes() -> [i32; 12] {
        ([44, 47, 50, 75, 89, 92, 100, 76, 78, 77, 45, 46])
    }
    #[inline(always)]
    pub(crate) fn term_flags() -> [i32; 3] {
        ([1, 2, 4])
    }
    #[inline(always)]
    pub(crate) fn remap() -> [i32; 2] {
        ([0, -1])
    }
    #[inline(always)]
    pub(crate) fn compatibility() -> *const *mut u8 {
        (crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast::<*mut u8>())
    }
    #[inline(always)]
    pub(crate) fn key_special() -> [i32; 3] {
        ([128, 254, 88])
    }
    #[inline(always)]
    pub(crate) fn key_allocate() -> crate::text::Alloc {
        (unsafe {
            mem::transmute::<unsafe extern "C" fn(usize) -> *mut c_void, crate::text::Alloc>(
                xmalloc,
            )
        })
    }
    #[inline(always)]
    pub fn grids() -> *const crate::grid::controller::GridCtl {
        &crate::grid::controller::GridCtl
    }
    #[inline(always)]
    pub(crate) fn runtime_flags() -> [i32; 2] {
        ([512, 1])
    }
    #[inline(always)]
    pub(crate) fn no_wait_return() -> *mut i32 {
        (crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>())
    }
    #[inline(always)]
    pub(crate) fn textlock() -> *mut i32 {
        (crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>())
    }
    #[inline(always)]
    pub(crate) fn redraw_bits() -> [u64; 5] {
        ([4, 2, 32, 16, 8])
    }
    #[inline(always)]
    pub(crate) fn command_preview() -> *const bool {
        (crate::startup::globals_retired::cmdpreview
            .get()
            .cast_const()
            .cast::<bool>())
    }
    #[inline(always)]
    pub(crate) fn complete_info_bit() -> u64 {
        (2)
    }
    #[inline(always)]
    pub(crate) fn new_buffer_flags() -> [i32; 3] {
        ([16, 8, 2])
    }
    #[inline(always)]
    pub(crate) fn changedticks() -> [usize; 3] {
        ([248, 256, 264])
    }
    #[inline(always)]
    pub(crate) fn scratch_option_ids() -> [i32; 2] {
        ([27, 29])
    }
    #[inline(always)]
    pub(crate) fn new_buffer_events() -> [i32; 2] {
        ([9, 0])
    }
    #[inline(always)]
    pub(crate) fn command_buffer() -> *const *mut c_void {
        (crate::startup::globals_retired::cmdwin_buf
            .get()
            .cast_const()
            .cast::<*mut c_void>())
    }
    #[inline(always)]
    pub(crate) fn command_window_error() -> *const u8 {
        ((&raw const crate::startup::globals_retired::e_cmdwin).cast::<u8>())
    }
    #[inline(always)]
    pub(crate) fn terminal_bits() -> [u64; 2] {
        ([2, 4])
    }
    #[inline(always)]
    pub(crate) fn terminal_callbacks() -> *const channel::TerminalOptions {
        (&raw const TERMINAL_CALLBACKS.0)
    }
    #[inline(always)]
    pub(crate) fn statusline_bits() -> [u64; 3] {
        ([4, 128, 8])
    }
    #[inline(always)]
    pub(crate) fn statusline_groups() -> [i32; 6] {
        ([16, 35, 15, 13, 14, 12])
    }
}

use crate::screen::load as read;
pub(crate) use crate::script::api_object::{
    append, boolean, cstring, dictionary, integer, put, string,
};
unsafe fn validation(err: *mut Error, message: &[u8]) {
    unsafe { helpers::set_error(err, 1, message) }
}
unsafe fn invalid_integer(err: *mut Error, name: &'static CStr, n: i64) {
    unsafe { helpers::reovim_api_api_err_invalid(err, name.as_ptr().cast(), ptr::null(), n, false) }
}
/// Non-erroring global variable lookup (zero allocations on miss).
///
/// # Safety
/// Runs on the main editor thread; `name` is a live `ApiString` and `arena` is caller-owned.
pub unsafe fn try_get_var(name: String, arena: *mut Arena) -> Option<Object> {
    unsafe {
        let global_dict = crate::value::expression::evaluator::eval_host::global_dict();
        if let Some(obj) = helpers::try_dict_get_value(global_dict, name, arena) {
            return Some(obj);
        }
        // Only try autoload when the name contains `#` (autoload global variable).
        if name.size > 0
            && core::slice::from_raw_parts(name.data, name.size).contains(&b'#')
            && script_autoload(name.data, name.size, false)
            && !crate::ex_eval::reovim_aborting()
        {
            let global_dict = crate::value::expression::evaluator::eval_host::global_dict();
            return helpers::try_dict_get_value(global_dict, name, arena);
        }
        None
    }
}

unsafe fn get_var(name: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        let mut item = value::reovim_tv_dict_find(
            crate::value::expression::evaluator::eval_host::global_dict(),
            name.data,
            name.size as isize,
        );
        if item.is_null() {
            let found =
                script_autoload(name.data, name.size, false) && !crate::ex_eval::reovim_aborting();
            if !found {
                return missing_var(name, err);
            }
            // Autoload can replace the dictionary and its entries. Never retain a pre-callback slot.
            item = value::reovim_tv_dict_find(
                crate::value::expression::evaluator::eval_host::global_dict(),
                name.data,
                name.size as isize,
            );
        }
        if item.is_null() {
            return missing_var(name, err);
        }
        converter::vim_to_object(&mut (*item).value, arena, true)
    }
}
unsafe fn missing_var(name: String, err: *mut Error) -> Object {
    unsafe {
        let mut message = b"Key not found: ".to_vec();
        message.extend_from_slice(if name.data.is_null() {
            b"(null)"
        } else {
            helpers::bytes(name.data)
        });
        validation(err, &message);
        helpers::nil()
    }
}
unsafe fn set_var(name: String, o: Object, err: *mut Error) {
    unsafe {
        helpers::reovim_api_dict_set_var(
            crate::value::expression::evaluator::eval_host::global_dict(),
            name,
            o,
            false,
            false,
            ptr::null_mut(),
            err,
        );
    }
}
unsafe fn del_var(name: String, err: *mut Error) {
    unsafe {
        helpers::reovim_api_dict_set_var(
            crate::value::expression::evaluator::eval_host::global_dict(),
            name,
            helpers::nil(),
            true,
            false,
            ptr::null_mut(),
            err,
        );
    }
}
unsafe fn get_vvar(name: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        helpers::reovim_api_dict_get_value(
            crate::value::expression::evaluator::eval_host::vim_dict(),
            name,
            arena,
            err,
        )
    }
}
unsafe fn set_vvar(name: String, o: Object, err: *mut Error) {
    unsafe {
        helpers::reovim_api_dict_set_var(
            crate::value::expression::evaluator::eval_host::vim_dict(),
            name,
            o,
            false,
            false,
            ptr::null_mut(),
            err,
        );
    }
}
unsafe fn list_buffers(arena: *mut Arena) -> Array {
    unsafe {
        let mut n = 0;
        let mut b = *crate::value::window::host::first_buffer();
        while !b.is_null() {
            n += 1;
            b = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::NEXT)
                .cast();
        }
        let mut out = helpers::reovim_api_arena_array(arena, n);
        b = *crate::value::window::host::first_buffer();
        while !b.is_null() {
            append(
                &mut out,
                Object {
                    kind: 8,
                    data: ApiData {
                        integer: reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                            .read(reovim_state::typed_refs::buf::NUMBER)
                            as i64,
                    },
                },
            );
            b = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::NEXT)
                .cast();
        }
        out
    }
}
unsafe fn first_window(tab: *mut c_void) -> *mut c_void {
    unsafe {
        if tab == *crate::value::window::host::current_tab() {
            *crate::value::window::host::first_win()
        } else {
            reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::FIRST)
                .cast()
        }
    }
}
unsafe fn list_windows(arena: *mut Arena) -> Array {
    unsafe {
        let mut n = 0;
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut win = first_window(tab);
            while !win.is_null() {
                n += 1;
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        let mut out = helpers::reovim_api_arena_array(arena, n);
        tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut win = first_window(tab);
            while !win.is_null() {
                append(
                    &mut out,
                    Object {
                        kind: 9,
                        data: ApiData {
                            integer: reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                .read(reovim_state::typed_refs::win::HANDLE)
                                as i64,
                        },
                    },
                );
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        out
    }
}
unsafe fn list_tabs(arena: *mut Arena) -> Array {
    unsafe {
        let mut n = 0;
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            n += 1;
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        let mut out = helpers::reovim_api_arena_array(arena, n);
        tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            append(
                &mut out,
                Object {
                    kind: 10,
                    data: ApiData {
                        integer: reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                            .read(reovim_state::typed_refs::tab::HANDLE)
                            as i64,
                    },
                },
            );
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        out
    }
}
unsafe fn get_current_buffer() -> i32 {
    unsafe {
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::NUMBER)
    }
}
unsafe fn get_current_window() -> i32 {
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .read(reovim_state::typed_refs::win::HANDLE)
    }
}
unsafe fn get_current_tab() -> i32 {
    unsafe {
        reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
            *crate::value::window::host::current_tab(),
        )
        .read(reovim_state::typed_refs::tab::HANDLE)
    }
}
fn parse_context_type_flag(name: &[u8]) -> Option<i32> {
    match name {
        b"regs" => Some(1),
        b"jumps" => Some(2),
        b"bufs" => Some(4),
        b"gvars" => Some(8),
        b"sfuncs" => Some(16),
        b"funcs" => Some(32),
        _ => None,
    }
}

unsafe fn get_context(opts: *const ContextOptions, arena: *mut Arena, err: *mut Error) -> Dict {
    // SAFETY: `opts`, `arena`, and `err` satisfy the Neovim API call contract.
    unsafe {
        let types = if (*opts).present & vim_hf::context_types_bit() != 0 {
            (*opts).types
        } else {
            helpers::empty_array()
        };
        let mut flags = if types.size == 0 {
            *vim_hf::context_all()
        } else {
            0
        };
        let items = if types.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(types.items, types.size)
        };
        for &o in items {
            if helpers::ApiObjectKind::from_raw(o.kind) != Some(helpers::ApiObjectKind::String) {
                continue;
            }
            let s = o.data.string;
            if s.data.is_null() {
                helpers::reovim_api_api_err_invalid(err, c"type".as_ptr().cast(), s.data, 0, true);
                return helpers::empty_dict();
            }
            let Some(bit) = parse_context_type_flag(helpers::bytes(s.data)) else {
                helpers::reovim_api_api_err_invalid(err, c"type".as_ptr().cast(), s.data, 0, true);
                return helpers::empty_dict();
            };
            flags |= bit;
        }
        let mut ctx: Context = mem::zeroed();
        context::ctx_save(&mut ctx, flags);
        let out = context::ctx_to_dict(&mut ctx, arena);
        context::ctx_free(&mut ctx);
        out
    }
}
unsafe fn load_context(d: Dict, err: *mut Error) -> Object {
    unsafe {
        let mut ctx: Context = mem::zeroed();
        let emsg = crate::api::helpers::helpers_hf::emsg();
        let saved = *emsg;
        *emsg = 0;
        context::ctx_from_dict(d, &mut ctx, err);
        if (*err).kind == -1 {
            context::ctx_restore(&mut ctx, *vim_hf::context_all());
        }
        context::ctx_free(&mut ctx);
        *emsg = saved;
        helpers::nil()
    }
}
unsafe fn get_mode(arena: *mut Arena) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(arena, 2);
        let text = allocation::reovim_arena_alloc(arena, MODE_CAPACITY, false).cast::<u8>();
        state::reovim_get_mode(text);
        let blocking = os::reovim_input_blocking();
        put(&mut out, c"mode", string(cstring(text)));
        put(&mut out, c"blocking", boolean(blocking));
        out
    }
}
/// The `mode` field of `nvim_get_mode()` for Rust callers.
#[cfg(not(test))]
pub(crate) fn current_mode() -> std::string::String {
    let mut text = [0u8; MODE_CAPACITY];
    // SAFETY: `text` holds MODE_CAPACITY bytes, the size `get_mode` gives it.
    unsafe { state::reovim_get_mode(text.as_mut_ptr()) };
    let len = text.iter().position(|&b| b == 0).unwrap_or(MODE_CAPACITY);
    std::string::String::from_utf8_lossy(&text[..len]).into_owned()
}
unsafe fn api_info(id: u64, arena: *mut Arena) -> Array {
    unsafe {
        let mut out = helpers::reovim_api_arena_array(arena, 2);
        assert!(id <= i64::MAX as u64);
        append(&mut out, integer(id as i64));
        append(&mut out, helpers::reovim_api_api_metadata());
        out
    }
}
unsafe fn client_info(
    id: u64,
    name: String,
    mut version: Dict,
    type_: String,
    methods: Dict,
    attributes: Dict,
    arena: *mut Arena,
    _err: *mut Error,
) {
    // SAFETY: `version.items` has `version.size` initialized pairs; `arena` is caller-owned.
    unsafe {
        let version_pairs = if version.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(version.items, version.size)
        };
        let has_major = version_pairs
            .iter()
            .any(|p| !p.key.data.is_null() && helpers::bytes(p.key.data) == b"major");
        if !has_major {
            let mut v = helpers::reovim_api_arena_dict(arena, version.size + 1);
            if version.size != 0 {
                let src = core::slice::from_raw_parts(version.items, version.size);
                let dst = core::slice::from_raw_parts_mut(v.items, version.size);
                dst.copy_from_slice(src);
            }
            v.size = version.size;
            put(&mut v, c"major", integer(0));
            version = v;
        }
        let cstr_pair = |key: &'static CStr, value: Object| Pair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        };
        let mut items = [
            cstr_pair(c"name", string(name)),
            cstr_pair(c"version", dictionary(version)),
            cstr_pair(c"type", string(type_)),
            cstr_pair(c"methods", dictionary(methods)),
            cstr_pair(c"attributes", dictionary(attributes)),
        ];
        let info = Dict {
            size: items.len(),
            capacity: items.len(),
            items: items.as_mut_ptr(),
        };
        rpc_channel::reovim_rpc_channel_rpc_set_client_info(
            id,
            helpers::reovim_api_copy_dict(info, ptr::null_mut()),
        );
    }
}
unsafe fn channel_detach(id: u64, detach: bool, err: *mut Error) {
    unsafe {
        let ch = channel::find(id);
        if ch.is_null() {
            validation(err, helpers::bytes(vim_hf::invalid_channel()));
            return;
        }
        ch.byte_add(channel::DETACH).cast::<bool>().write(detach);
    }
}
unsafe fn channel_info(id: u64, mut chan: i64, arena: *mut Arena, _err: *mut Error) -> Dict {
    unsafe {
        if chan < 0 {
            return helpers::empty_dict();
        }
        // Native internal-call mask includes every internal channel variant.
        if chan == 0 && id & vim_hf::internal_call_mask() == 0 {
            assert!(id <= i64::MAX as u64);
            chan = id as i64;
        }
        channel::reovim_channel_channel_info(chan as u64, arena)
    }
}
use channel::reovim_channel_channel_all_info as list_channels;
unsafe fn channel_send(chan: i64, data: String, err: *mut Error) {
    unsafe {
        if data.size == 0 {
            return;
        }
        let mut error = ptr::null();
        channel::reovim_channel_channel_send(chan as u64, data.data, data.size, false, &mut error);
        if !error.is_null() {
            validation(err, helpers::bytes(error));
        }
    }
}
use helpers::{
    reovim_api_copy_array as identity_array, reovim_api_copy_dict as identity_dict,
    reovim_api_copy_object as identity,
};
unsafe fn identity_float(f: f64) -> f64 {
    f
}
unsafe fn stats(arena: *mut Arena) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(arena, 6);
        put(&mut out, c"fsync", integer((*vim_hf::stats()).fsync));
        put(
            &mut out,
            c"log_skip",
            integer((*vim_hf::stats()).log_skip as i64),
        );
        put(
            &mut out,
            c"lua_refcount",
            integer(executor::reovim_lua_ref_count() as i64),
        );
        put(&mut out, c"redraw", integer((*vim_hf::stats()).redraw));
        put(
            &mut out,
            c"arena_alloc_count",
            integer(reovim_base::editor_globals::arena_alloc_count() as i64),
        );
        put(
            &mut out,
            c"ts_query_parse_count",
            integer(reovim_base::editor_globals::tslua_query_parse_count() as i64),
        );
        out
    }
}
unsafe fn color(name: String) -> i64 {
    unsafe {
        let mut index = 0;
        highlight_group::reovim_name_to_color(name.data, &mut index) as i64
    }
}
unsafe fn color_map(arena: *mut Arena) -> Dict {
    // SAFETY: `highlight_group::colors()` has `COLORS_COUNT` entries; `arena_dict` zero-initializes `COLORS_COUNT` slots.
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(arena, highlight_group::COLORS_COUNT);
        let colors =
            core::slice::from_raw_parts(highlight_group::colors(), highlight_group::COLORS_COUNT);
        let dst = core::slice::from_raw_parts_mut(out.items, highlight_group::COLORS_COUNT);
        for c in colors {
            if c.name.is_null() {
                break;
            }
            dst[out.size] = Pair {
                key: cstring(c.name),
                value: integer(c.color as i64),
            };
            out.size += 1;
        }
        out
    }
}
unsafe fn lua_exec(code: String, args: Array, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe { executor::reovim_lua_exec(code, ptr::null(), args, 0, arena, err) }
}
unsafe fn proc_children(pid: i64, arena: *mut Arena, err: *mut Error) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let mut processes = ptr::null_mut();
        if pid <= 0 || pid > i32::MAX as i64 {
            invalid_integer(err, c"pid", pid);
            return out;
        }
        let mut n = 0;
        let rv = os_proc_children(pid as i32, &mut processes, &mut n);
        if rv == 2 {
            process_fallback_log();
            let mut arg = integer(pid);
            let args = Array {
                size: 1,
                capacity: 1,
                items: &mut arg,
            };
            let o = lua_exec(
                cstring(c"return vim._os_proc_children(...)".as_ptr().cast()),
                args,
                arena,
                err,
            );
            if o.kind == 5 {
                out = o.data.array;
            } else if (*err).kind == -1 {
                helpers::set_error(
                    err,
                    0,
                    format!("Failed to get process children. pid={pid} error={rv}").as_bytes(),
                );
            }
        } else {
            out = helpers::reovim_api_arena_array(arena, n);
            if n > 0 {
                for &child in core::slice::from_raw_parts(processes, n) {
                    append(&mut out, integer(child as i64));
                }
            }
        }
        allocation::reovim_xfree(processes.cast());
        out
    }
}
unsafe fn proc_info(pid: i64, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        if pid <= 0 || pid > i32::MAX as i64 {
            invalid_integer(err, c"pid", pid);
            return helpers::nil();
        }
        if vim_hf::windows_platform() {
            let d = process_info(pid as i32, arena);
            return if d.size == 0 {
                helpers::nil()
            } else {
                dictionary(d)
            };
        }
        let mut arg = integer(pid);
        let args = Array {
            size: 1,
            capacity: 1,
            items: &mut arg,
        };
        let o = lua_exec(
            cstring(c"return vim._os_proc_info(...)".as_ptr().cast()),
            args,
            arena,
            err,
        );
        if o.kind == 6 {
            return o;
        }
        if o.kind == 5 && o.data.array.size == 0 {
            return helpers::nil();
        }
        if (*err).kind == -1 {
            helpers::set_error(
                err,
                0,
                format!("Failed to get process info. pid={pid}").as_bytes(),
            );
        }
        helpers::nil()
    }
}
macro_rules! export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Host layouts and arguments follow the original editor API ownership contract.
    pub unsafe fn $name($($arg:$ty),*)->$ret { unsafe {$kernel($($arg),*)} }
}}
export!(reovim_api_vim_get_var,get_var,(name:String,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_vim_set_var,set_var,(name:String,o:Object,err:*mut Error)->());
export!(reovim_api_vim_del_var,del_var,(name:String,err:*mut Error)->());
export!(reovim_api_vim_get_vvar,get_vvar,(name:String,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_vim_set_vvar,set_vvar,(name:String,o:Object,err:*mut Error)->());
export!(reovim_api_vim_list_bufs,list_buffers,(arena:*mut Arena)->Array);
export!(reovim_api_vim_list_wins,list_windows,(arena:*mut Arena)->Array);
export!(reovim_api_vim_list_tabpages,list_tabs,(arena:*mut Arena)->Array);
export!(reovim_api_vim_get_current_buf,get_current_buffer,()->i32);
export!(reovim_api_vim_get_current_win,get_current_window,()->i32);
export!(reovim_api_vim_get_current_tabpage,get_current_tab,()->i32);
export!(reovim_api_vim_get_context,get_context,(opts:*const ContextOptions,arena:*mut Arena,err:*mut Error)->Dict);
export!(reovim_api_vim_load_context,load_context,(d:Dict,err:*mut Error)->Object);
export!(reovim_api_vim_get_mode,get_mode,(arena:*mut Arena)->Dict);
export!(reovim_api_vim_get_api_info,api_info,(id:u64,arena:*mut Arena)->Array);
export!(reovim_api_vim_set_client_info,client_info,(id:u64,name:String,version:Dict,type_:String,methods:Dict,attributes:Dict,arena:*mut Arena,err:*mut Error)->());
export!(reovim_api_vim_chan_set_detach,channel_detach,(id:u64,detach:bool,err:*mut Error)->());
export!(reovim_api_vim_get_chan_info,channel_info,(id:u64,chan:i64,arena:*mut Arena,err:*mut Error)->Dict);
export!(reovim_api_vim_list_chans,list_channels,(arena:*mut Arena)->Array);
export!(reovim_api_vim_chan_send,channel_send,(chan:i64,data:String,err:*mut Error)->());
export!(reovim_api_vim_id,identity,(o:Object,arena:*mut Arena)->Object);
export!(reovim_api_vim_id_array,identity_array,(a:Array,arena:*mut Arena)->Array);
export!(reovim_api_vim_id_dict,identity_dict,(d:Dict,arena:*mut Arena)->Dict);
export!(reovim_api_vim_id_float,identity_float,(f:f64)->f64);
export!(reovim_api_vim_stats,stats,(arena:*mut Arena)->Dict);
export!(reovim_api_vim_get_color_by_name,color,(name:String)->i64);
export!(reovim_api_vim_get_color_map,color_map,(arena:*mut Arena)->Dict);
export!(reovim_api_vim_exec_lua,lua_exec,(code:String,args:Array,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_vim_exec_lua_fast,lua_exec,(code:String,args:Array,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_vim_get_proc_children,proc_children,(pid:i64,arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_get_proc,proc_info,(pid:i64,arena:*mut Arena,err:*mut Error)->Object);

unsafe fn get_highlight_id(name: String) -> i64 {
    unsafe { highlight_group::reovim_syn_check_group(name.data, name.size) as i64 }
}
unsafe fn get_highlight(ns: i64, opts: *const u8, arena: *mut Arena, err: *mut Error) -> Dict {
    unsafe { highlight_group::reovim_ns_get_hl_defs(ns as i32, opts, arena.cast(), err) }
}
unsafe fn set_highlight(
    id: u64,
    ns: i64,
    name: String,
    opts: *mut hlcore::dictionary::KeyHighlight,
    err: *mut Error,
) {
    unsafe {
        let hl = highlight_group::reovim_syn_check_group(name.data, name.size);
        if hl == 0 {
            helpers::reovim_api_api_err_invalid(
                err,
                c"highlight name".as_ptr().cast(),
                name.data,
                0,
                true,
            );
            return;
        }
        if (*opts).present & vim_hf::hl_url_bit() != 0 {
            validation(err, b"Invalid key: 'url'");
            return;
        }
        let mut link = -1;
        let mut base_attrs = highlight::core::empty_attrs();
        let base = if (*opts).present & vim_hf::hl_update_bit() != 0
            && (*opts).update
            && hlcore::namespace::hl_ns_get_attrs(ns as i32, hl, ptr::null_mut(), &mut base_attrs)
        {
            &base_attrs as *const _
        } else {
            ptr::null()
        };
        let attrs = hlcore::dictionary::dict2hlattrs(opts, true, &mut link, base, err);
        if (*err).kind == -1 {
            let saved = helpers::reovim_api_api_set_sctx(id);
            hlcore::namespace::ns_hl_def(ns as i32, hl, attrs, link, opts);
            *crate::api::helpers::helpers_hf::script() = saved;
        }
    }
}
unsafe fn get_highlight_ns(opts: *const NamespaceOptions, err: *mut Error) -> i64 {
    unsafe {
        if (*opts).present & vim_hf::ns_win_bit() != 0 {
            let win = helpers::reovim_api_find_window_by_handle((*opts).win, err);
            if win.is_null() {
                0
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::HIGHLIGHT_NAMESPACE) as i64
            }
        } else {
            reovim_base::editor_globals::ns_hl_global() as i64
        }
    }
}
unsafe fn set_highlight_ns(ns: i64, err: *mut Error) {
    unsafe {
        if ns < 0 {
            invalid_integer(err, c"namespace", ns);
            return;
        }
        reovim_base::editor_globals::set_ns_hl_global(ns as i32);
        hlcore::namespace::hl_check_ns();
        screen::reovim_redraw_all_later(UPD_NOT_VALID);
    }
}
unsafe fn set_highlight_ns_fast(ns: i64, _err: *mut Error) {
    unsafe {
        *hlcore::ns_fast().cast_mut() = ns as i32;
        hlcore::namespace::hl_check_ns();
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FeedkeysMode {
    remap: bool,
    insert: bool,
    typed: bool,
    execute: bool,
    dangerous: bool,
    lowlevel: bool,
}

fn parse_feedkeys_mode(mode: &[u8]) -> FeedkeysMode {
    let mut parsed = FeedkeysMode {
        remap: true,
        insert: false,
        typed: false,
        execute: false,
        dangerous: false,
        lowlevel: false,
    };
    for &b in mode {
        match b {
            b'n' => parsed.remap = false,
            b'm' => parsed.remap = true,
            b't' => parsed.typed = true,
            b'i' => parsed.insert = true,
            b'x' => parsed.execute = true,
            b'!' => parsed.dangerous = true,
            b'L' => parsed.lowlevel = true,
            _ => (),
        }
    }
    parsed
}

fn parse_mouse_code(button: &[u8], action: &[u8], codes: &[i32; 12]) -> Option<i32> {
    let mut code = match button {
        b"left" => codes[0],
        b"middle" => codes[1],
        b"right" => codes[2],
        b"wheel" => codes[3],
        b"x1" => codes[4],
        b"x2" => codes[5],
        b"move" => codes[6],
        _ => return None,
    };
    if code == codes[3] {
        code = match action {
            b"down" => codes[7],
            b"up" => code,
            b"left" => codes[8],
            b"right" => codes[9],
            _ => return None,
        };
    } else if code != codes[6] {
        code += match action {
            b"press" => 0,
            b"drag" => codes[10] - codes[0],
            b"release" => codes[11] - codes[0],
            _ => return None,
        };
    }
    Some(code)
}

fn format_invalid_modifier_error(b: u8) -> Vec<u8> {
    let mut message = Vec::with_capacity(19);
    message.extend_from_slice(b"Invalid modifier: ");
    message.push(b);
    message
}

unsafe fn feedkeys(keys: String, mode: String, escape: bool) {
    // SAFETY: `keys` and `mode` are valid `ApiString`s; typebuf/input globals are live on main thread.
    unsafe {
        let mode_bytes = if mode.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(mode.data, mode.size)
        };
        // Mode is length-delimited; key insertion deliberately retains Native C-string semantics.
        let parsed = parse_feedkeys_mode(mode_bytes);
        if keys.size == 0 && !parsed.execute {
            return;
        }
        let escaped = if escape {
            crate::text_unicode::reovim_text_escape_keys(
                keys.data,
                vim_hf::key_special()[0],
                vim_hf::key_special()[1],
                vim_hf::key_special()[2],
                vim_hf::key_allocate(),
            )
        } else {
            keys.data
        };
        if parsed.lowlevel {
            os::reovim_input_enqueue_raw(escaped, helpers::bytes(escaped).len());
        } else {
            buffer::reovim_ins_typebuf(
                escaped,
                vim_hf::remap()[usize::from(!parsed.remap)],
                if parsed.insert {
                    0
                } else {
                    (*crate::input::buffer::buffer_hf::type_buffer()).length
                },
                !parsed.typed,
                false,
            );
            if reovim_base::editor_globals::vgetc_busy() != 0 {
                *crate::input::buffer::buffer_hf::filled() = true;
            }
        }
        if escape {
            allocation::reovim_xfree(escaped.cast());
        }
        if parsed.execute {
            let saved = reovim_base::editor_globals::msg_scroll();
            reovim_base::editor_globals::set_msg_scroll(0);
            if !parsed.dangerous {
                reovim_base::editor_globals::add_ex_normal_busy(1);
            }
            normal::reovim_execute_normal(true, parsed.lowlevel);
            if !parsed.dangerous {
                reovim_base::editor_globals::add_ex_normal_busy(-1);
            }
            reovim_base::editor_globals::set_msg_scroll(
                reovim_base::editor_globals::msg_scroll() | saved,
            );
        }
    }
}
unsafe fn input(id: u64, keys: String) -> i64 {
    // SAFETY: Caller passes a valid channel id and `ApiString`.
    unsafe {
        crate::key_trace::on_enqueue();
        crate::api::ui::may_trigger_vim_suspend_resume(false);
        os::reovim_input_enqueue(id, keys) as i64
    }
}
unsafe fn input_mouse(
    button: String,
    action: String,
    modifier: String,
    grid: i64,
    row: i64,
    col: i64,
    err: *mut Error,
) {
    // SAFETY: `button`, `action`, `modifier` are valid `ApiString`s and `err` is writable.
    unsafe {
        crate::api::ui::may_trigger_vim_suspend_resume(false);
        if button.data.is_null() || action.data.is_null() {
            validation(err, b"invalid button or action");
            return;
        }
        let Some(code) = parse_mouse_code(
            helpers::bytes(button.data),
            helpers::bytes(action.data),
            &vim_hf::mouse_codes(),
        ) else {
            validation(err, b"invalid button or action");
            return;
        };
        let mut modmask = 0;
        let mod_bytes = if modifier.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(modifier.data, modifier.size)
        };
        for &b in mod_bytes {
            if b == b'-' {
                continue;
            }
            // Native char is signed on the supported platforms.
            let m = keycodes::reovim_name_to_mod_mask(b as i8 as i32);
            if m == 0 {
                let message = format_invalid_modifier_error(b);
                // A NUL formatted by %c terminates the resulting C error string.
                validation(err, &message);
                return;
            }
            modmask |= m;
        }
        os::reovim_input_enqueue_mouse(code, modmask as u8, grid as i32, row as i32, col as i32);
    }
}
unsafe fn replace_termcodes(text: String, from_part: bool, do_lt: bool, special: bool) -> String {
    unsafe {
        if text.size == 0 {
            return helpers::empty_string();
        }
        let flags = if from_part {
            vim_hf::term_flags()[0]
        } else {
            0
        } | if do_lt { vim_hf::term_flags()[1] } else { 0 }
            | if !special { vim_hf::term_flags()[2] } else { 0 };
        let mut result = ptr::null_mut();
        keycodes::reovim_replace_termcodes(
            text.data,
            text.size,
            &mut result,
            0,
            flags,
            ptr::null_mut(),
            *vim_hf::compatibility(),
        );
        cstring(result)
    }
}
unsafe fn get_keymap(mode: String, arena: *mut Arena) -> Array {
    unsafe { mapping::reovim_keymap_array(mode, ptr::null_mut(), arena.cast()) }
}
unsafe fn set_keymap(
    id: u64,
    mode: String,
    lhs: String,
    rhs: String,
    opts: *mut mapping::KeymapOptions,
    err: *mut Error,
) {
    unsafe {
        mapping::reovim_modify_keymap(id, -1, false, mode, lhs, rhs, opts, err);
    }
}
unsafe fn del_keymap(id: u64, mode: String, lhs: String, err: *mut Error) {
    unsafe {
        mapping::reovim_modify_keymap(
            id,
            -1,
            true,
            mode,
            lhs,
            String {
                data: c"".as_ptr().cast_mut().cast(),
                size: 0,
            },
            ptr::null_mut(),
            err,
        );
    }
}

export!(reovim_api_vim_get_hl_id_by_name,get_highlight_id,(name:String)->i64);
export!(reovim_api_vim_get_hl,get_highlight,(ns:i64,opts:*const u8,arena:*mut Arena,err:*mut Error)->Dict);
export!(reovim_api_vim_set_hl,set_highlight,(id:u64,ns:i64,name:String,opts:*mut hlcore::dictionary::KeyHighlight,err:*mut Error)->());
export!(reovim_api_vim_get_hl_ns,get_highlight_ns,(opts:*const NamespaceOptions,err:*mut Error)->i64);
export!(reovim_api_vim_set_hl_ns,set_highlight_ns,(ns:i64,err:*mut Error)->());
export!(reovim_api_vim_set_hl_ns_fast,set_highlight_ns_fast,(ns:i64,err:*mut Error)->());
export!(reovim_api_vim_feedkeys,feedkeys,(keys:String,mode:String,escape:bool)->());
export!(reovim_api_vim_input,input,(id:u64,keys:String)->i64);
export!(reovim_api_vim_input_mouse,input_mouse,(button:String,action:String,modifier:String,grid:i64,row:i64,col:i64,err:*mut Error)->());
export!(reovim_api_vim_replace_termcodes,replace_termcodes,(text:String,from_part:bool,do_lt:bool,special:bool)->String);
export!(reovim_api_vim_get_keymap,get_keymap,(mode:String,arena:*mut Arena)->Array);
export!(reovim_api_vim_set_keymap,set_keymap,(id:u64,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,err:*mut Error)->());
export!(reovim_api_vim_del_keymap,del_keymap,(id:u64,mode:String,lhs:String,err:*mut Error)->());

unsafe fn strwidth(text: String, err: *mut Error) -> i64 {
    unsafe {
        if text.size > i32::MAX as usize {
            helpers::reovim_api_api_err_invalid(
                err,
                c"text length".as_ptr().cast(),
                c"(too long)".as_ptr().cast(),
                0,
                true,
            );
            return 0;
        }
        let g = &*vim_hf::grids();
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            text.data,
            0,
            false,
            &widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        ) as i64
    }
}
unsafe fn set_current_buffer(id: i32, err: *mut Error) {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(id, err);
        if b.is_null() {
            return;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        window::reovim_do_buffer_ext(
            BUFFER_ACTION,
            BUFFER_FIRST,
            1,
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::NUMBER),
            0,
        );
        helpers::reovim_api_try_leave(&saved, err);
    }
}
unsafe fn set_current_window(id: i32, err: *mut Error) {
    unsafe {
        let win = helpers::reovim_api_find_window_by_handle(id, err);
        if win.is_null() {
            return;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER)
            != *crate::value::window::host::current_buf()
        {
            // This is the existing input owner service, not the original API body.
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        }
        let tab = window::reovim_win_find_tabpage(win);
        window::reovim_goto_tabpage_win(tab, win);
        helpers::reovim_api_try_leave(&saved, err);
    }
}
unsafe fn set_current_tab(id: i32, err: *mut Error) {
    unsafe {
        let tab = helpers::reovim_api_find_tab_by_handle(id, err);
        if tab.is_null() {
            return;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        window::reovim_goto_tabpage_tp(tab, true, true);
        helpers::reovim_api_try_leave(&saved, err);
    }
}
unsafe fn current_line() -> (i32, i64) {
    unsafe {
        (
            get_current_buffer(),
            read::<crate::value::mbyte::Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            )
            .line as i64
                - 1,
        )
    }
}
unsafe fn get_current_line(arena: *mut Arena, err: *mut Error) -> String {
    // SAFETY: Caller supplies a live arena and error slot on the main thread.
    unsafe {
        let (b, l) = current_line();
        super::buffer::legacy_get(b, l, arena, &mut *err)
    }
}
unsafe fn set_current_line(line: String, arena: *mut Arena, err: *mut Error) {
    // SAFETY: Caller supplies a live arena and error slot on the main thread.
    unsafe {
        let (b, l) = current_line();
        super::buffer::legacy_set(b, l, line, arena, &mut *err)
    }
}
unsafe fn del_current_line(arena: *mut Arena, err: *mut Error) {
    // SAFETY: Caller supplies a live arena and error slot on the main thread.
    unsafe {
        let (b, l) = current_line();
        super::buffer::legacy_del(b, l, arena, &mut *err)
    }
}
struct RuntimeCollector {
    items: Vec<Object>,
    arena: *mut Arena,
}

unsafe extern "C" fn find_runtime_callback(
    n: i32,
    names: *mut *mut u8,
    all: bool,
    data: *mut c_void,
) -> bool {
    // SAFETY: `data` points to the live `RuntimeCollector` on `runtime_file`'s stack and
    // `names` has `n` NUL-terminated path strings for the duration of the callback.
    unsafe {
        let collector = &mut *data.cast::<RuntimeCollector>();
        for i in 0..n {
            let name = cstring(*names.add(i as usize));
            collector
                .items
                .push(string(helpers::reovim_api_arena_string(
                    collector.arena,
                    name,
                )));
            if !all {
                return true;
            }
        }
        n > 0
    }
}
unsafe fn runtime_file(name: String, all: bool, arena: *mut Arena, err: *mut Error) -> Array {
    // SAFETY: Caller passes valid API string, arena, and error pointers on the main thread.
    unsafe {
        let mut collector = RuntimeCollector {
            items: Vec::with_capacity(16),
            arena,
        };
        let flags = vim_hf::runtime_flags()[0] | if all { vim_hf::runtime_flags()[1] } else { 0 };
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        crate::runtime::reovim_do_in_runtimepath(
            if name.size == 0 {
                c"".as_ptr().cast_mut().cast()
            } else {
                name.data
            },
            flags,
            find_runtime_callback,
            ptr::addr_of_mut!(collector).cast(),
        );
        helpers::reovim_api_try_leave(&saved, err);
        let mut out = helpers::arena_array(arena, collector.items.len());
        for item in collector.items {
            append(&mut out, item);
        }
        out
    }
}
unsafe fn runtime_paths(arena: *mut Arena, err: *mut Error) -> Array {
    unsafe { runtime_file(helpers::empty_string(), true, arena, err) }
}
/// # Safety
/// Streams runtimepath entries directly to `callback` without Arena/Array allocation.
pub unsafe fn for_each_runtime_path(
    callback: unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
    ctx: *mut c_void,
    err: *mut Error,
) {
    // SAFETY: Caller passes valid callback, context, and ApiError pointer on the main thread.
    unsafe {
        let flags = vim_hf::runtime_flags()[0] | vim_hf::runtime_flags()[1];
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        crate::runtime::reovim_do_in_runtimepath(
            c"".as_ptr().cast_mut().cast(),
            flags,
            callback,
            ctx,
        );
        helpers::reovim_api_try_leave(&saved, err);
    }
}
use crate::runtime::named::reovim_runtime_inspect as runtime_inspect;
unsafe fn lib_dir() -> String {
    unsafe { cstring(crate::runtime::reovim_get_lib_dir()) }
}
unsafe fn runtime_named(
    patterns: Array,
    all: bool,
    opts: *const RuntimeOptions,
    arena: *mut Arena,
    err: *mut Error,
) -> Array {
    unsafe {
        if (*opts).do_source && !crate::script::is_deferred_safe() {
            validation(err, b"'do_source' used in fast callback");
            return helpers::empty_array();
        }
        let out =
            crate::runtime::named::reovim_runtime_get_named((*opts).is_lua, patterns, all, arena);
        if (*opts).do_source {
            for i in 0..out.size {
                crate::runtime::retired::c_do_source(
                    (*out.items.add(i)).data.string.data,
                    false,
                    SOURCE_NONE,
                    ptr::null_mut(),
                );
            }
        }
        out
    }
}
fn copy_cstr_into_bounded(dst: &mut [u8], src: &[u8]) -> bool {
    if src.len() >= dst.len() {
        return false;
    }
    dst[..src.len()].copy_from_slice(src);
    dst[src.len()] = 0;
    true
}

unsafe fn current_dir(dir: String, scratch: *mut u8, err: *mut Error) {
    unsafe {
        let dir_bytes = if dir.size != 0 && !dir.data.is_null() {
            core::slice::from_raw_parts(dir.data, dir.size)
        } else {
            &[]
        };
        let buf = core::slice::from_raw_parts_mut(scratch, MAX_PATH_SCRATCH);
        if !copy_cstr_into_bounded(buf, dir_bytes) {
            helpers::reovim_api_api_err_invalid(
                err,
                c"directory name".as_ptr().cast(),
                c"(too long)".as_ptr().cast(),
                0,
                true,
            );
            return;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        crate::command::directories::reovim_cmd_change_directory(buf.as_mut_ptr(), CD_GLOBAL);
        helpers::reovim_api_try_leave(&saved, err);
    }
}
export!(reovim_api_vim_strwidth,strwidth,(text:String,err:*mut Error)->i64);
export!(reovim_api_vim_set_current_buf,set_current_buffer,(id:i32,err:*mut Error)->());
export!(reovim_api_vim_set_current_win,set_current_window,(id:i32,err:*mut Error)->());
export!(reovim_api_vim_set_current_tabpage,set_current_tab,(id:i32,err:*mut Error)->());
export!(reovim_api_vim_get_current_line,get_current_line,(arena:*mut Arena,err:*mut Error)->String);
export!(reovim_api_vim_set_current_line,set_current_line,(line:String,arena:*mut Arena,err:*mut Error)->());
export!(reovim_api_vim_del_current_line,del_current_line,(arena:*mut Arena,err:*mut Error)->());
export!(reovim_api_vim_get_runtime_file,runtime_file,(name:String,all:bool,arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_list_runtime_paths,runtime_paths,(arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_runtime_inspect,runtime_inspect,(arena:*mut Arena)->Array);
export!(reovim_api_vim_get_lib_dir,lib_dir,()->String);
export!(reovim_api_vim_get_runtime,runtime_named,(patterns:Array,all:bool,opts:*const RuntimeOptions,arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_set_current_dir,current_dir,(dir:String,scratch:*mut u8,err:*mut Error)->());

unsafe fn list_uis(arena: *mut Arena) -> Array {
    unsafe { crate::ui::reovim_ui_array(arena.cast()) }
}
fn select_popup(item: i64, insert: bool, finish: bool, _opts: *mut c_void, _err: *mut Error) {
    crate::popupmenu::reovim_pum_ext_select_item(item as i32, insert || finish, finish);
}
unsafe fn inspect_cell(grid: i64, row: i64, col: i64, arena: *mut Arena, err: *mut Error) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let mut g = (*vim_hf::grids()).default();
        let pum_grid = crate::startup::globals_retired::pum_grid
            .get()
            .cast::<crate::compositor::Grid>();
        if grid == (*pum_grid).handle as i64 {
            g = pum_grid;
        } else if grid > 1 {
            let win = crate::grid::controller::abi::reovim_grid_get_win_by_grid_handle(grid as i32);
            if win.is_null() {
                invalid_integer(err, c"grid handle", grid);
                return out;
            }
            g = win.byte_add(WIN_ALLOCATED_GRID).cast();
            if (*g).chars.is_null() {
                invalid_integer(err, c"grid handle", grid);
                return out;
            }
        }
        if row < 0 || row >= (*g).rows as i64 || col < 0 || col >= (*g).cols as i64 {
            return out;
        }
        out = helpers::reovim_api_arena_array(arena, 3);
        let off = *(*g).line_offset.add(row as usize) + col as usize;
        let text = allocation::reovim_arena_alloc(arena, MAX_SCHAR, false).cast::<u8>();
        crate::grid::controller::abi::reovim_grid_schar_get(text, *(*g).chars.add(off));
        append(&mut out, string(cstring(text)));
        let attr = *(*g).attrs.add(off);
        append(
            &mut out,
            dictionary(hlcore::abi::reovim_hlcore_hl_get_attr_by_id(
                attr as i64,
                true,
                arena,
                err,
            )),
        );
        if !hlcore::highlight_use_hlstate() {
            append(
                &mut out,
                Object {
                    kind: 5,
                    data: ApiData {
                        array: hlcore::abi::reovim_hlcore_hl_inspect(attr, arena),
                    },
                },
            );
        }
        out
    }
}
use ui_call_screenshot as screenshot;
unsafe fn invalidate_glyphs() {
    unsafe {
        crate::grid::controller::abi::reovim_grid_schar_cache_clear();
        reovim_base::editor_globals::set_must_redraw(CLEAR_REDRAW);
    }
}
unsafe fn unpack(text: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe { crate::event::unpacker::reovim_unpack(text.data, text.size, arena, err) }
}
unsafe fn valid_mark(name: String, err: *mut Error) -> bool {
    unsafe {
        let reason = if name.size != 1 {
            Some(c"mark name (must be a single char)")
        } else if !(*name.data).is_ascii_uppercase() && !(*name.data).is_ascii_digit() {
            Some(c"mark name (must be file/uppercase)")
        } else {
            None
        };
        if let Some(reason) = reason {
            helpers::reovim_api_api_err_invalid(err, reason.as_ptr().cast(), name.data, 0, true);
            false
        } else {
            true
        }
    }
}
unsafe fn del_mark(name: String, err: *mut Error) -> bool {
    unsafe {
        valid_mark(name, err) && helpers::reovim_api_set_mark(ptr::null_mut(), name, 0, 0, err)
    }
}
unsafe fn get_mark(name: String, _opts: *mut c_void, arena: *mut Arena, err: *mut Error) -> Array {
    unsafe {
        if !valid_mark(name, err) {
            return helpers::empty_array();
        }
        let m = value::marks::reovim_mark_get_global(false, *name.data as i32);
        let pos = (*m).mark.position;
        let mut allocated = (*m).mark.number != 0;
        let mut number = (*m).mark.number;
        let mut filename = if allocated {
            window::reovim_buflist_nr2name(number, 1, 1)
        } else {
            (*m).name
        };
        let (row, col) = if filename.is_null() || pos.line <= 0 {
            if allocated {
                allocation::reovim_xfree(filename.cast());
                allocated = false;
            }
            filename = c"".as_ptr().cast_mut().cast();
            number = 0;
            (0, 0)
        } else {
            (pos.line as i64, pos.col as i64)
        };
        let mut out = helpers::reovim_api_arena_array(arena, 4);
        append(&mut out, integer(row));
        append(&mut out, integer(col));
        append(&mut out, integer(number as i64));
        append(
            &mut out,
            string(helpers::reovim_api_arena_string(arena, cstring(filename))),
        );
        if allocated {
            allocation::reovim_xfree(filename.cast());
        }
        out
    }
}
unsafe fn paste(
    id: u64,
    data: String,
    crlf: bool,
    phase: i64,
    arena: *mut Arena,
    err: *mut Error,
) -> bool {
    unsafe {
        if !(-1..=3).contains(&phase) {
            invalid_integer(err, c"phase", phase);
            return false;
        }
        match with_paste_stream_state(|st| st.begin_phase(phase)) {
            PasteBeginAction::StartStream => {
                let term = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .read(reovim_state::typed_refs::buf::TERMINAL);
                if !term.is_null() {
                    crate::terminal::retired::c_terminal_set_streamed_paste(term, true);
                }
            }
            PasteBeginAction::ShortCircuitFalse => return false,
            PasteBeginAction::Continue => {}
        }
        let lines = helpers::reovim_api_string_to_array(data, crlf, arena);
        let mut items = [
            Object {
                kind: 5,
                data: ApiData { array: lines },
            },
            integer(phase),
        ];
        let args = Array {
            size: 2,
            capacity: 2,
            items: items.as_mut_ptr(),
        };
        let rv = executor::reovim_lua_exec(
            cstring(c"return vim.paste(...)".as_ptr().cast()),
            ptr::null(),
            args,
            1,
            arena,
            err,
        );
        let accepted = (*err).kind == -1 && !(rv.kind == 1 && !rv.data.boolean);
        let plan = with_paste_stream_state(|st| st.finish_phase(phase, accepted));
        // vim.paste can change or wipe the current buffer; reread its terminal after the callback.
        let term = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::TERMINAL);
        if plan.clear_streamed_paste && !term.is_null() {
            crate::terminal::retired::c_terminal_set_streamed_paste(term, false);
        }
        if plan.store_start {
            buffer::reovim_paste_store(id, 0, helpers::empty_string(), crlf);
        }
        if plan.store_chunk {
            buffer::reovim_paste_store(id, -1, data, crlf);
        }
        if plan.store_end {
            buffer::reovim_paste_store(id, 1, helpers::empty_string(), crlf);
        }
        plan.result
    }
}
unsafe fn put_text(
    lines: Array,
    type_: String,
    after: bool,
    follow: bool,
    arena: *mut Arena,
    err: *mut Error,
) {
    // SAFETY: `lines.items` has `lines.size` initialized `Object`s, `arena` is caller-owned, and `err` is writable.
    unsafe {
        let mut reg = YankRegister {
            lines: ptr::null_mut(),
            count: 0,
            motion: 0,
            width: 0,
            timestamp: 0,
            additional: ptr::null_mut(),
        };
        if !register::reovim_prepare_yankreg_from_object(&mut reg, type_, lines.size) {
            helpers::reovim_api_api_err_invalid(err, c"type".as_ptr().cast(), type_.data, 0, true);
            return;
        }
        if lines.size == 0 {
            return;
        }
        reg.lines =
            allocation::reovim_arena_alloc(arena, lines.size * mem::size_of::<String>(), true)
                .cast();
        reg.count = lines.size;
        let src_lines = core::slice::from_raw_parts(lines.items, lines.size);
        let dst_lines = core::slice::from_raw_parts_mut(reg.lines, lines.size);
        for (dst, &o) in dst_lines.iter_mut().zip(src_lines.iter()) {
            if helpers::ApiObjectKind::from_raw(o.kind) != Some(helpers::ApiObjectKind::String) {
                helpers::reovim_api_api_err_exp(
                    err,
                    c"line".as_ptr().cast(),
                    helpers::reovim_api_api_typename(4),
                    helpers::reovim_api_api_typename(o.kind),
                );
                return;
            }
            let line = helpers::reovim_api_copy_string(o.data.string, arena);
            crate::text::reovim_text_memsub(line.data, 0, b'\n' as _, line.size);
            *dst = line;
        }
        register::reovim_finish_yankreg_from_object(&mut reg, false);
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        let visual = *crate::value::window::host::visual_active();
        reovim_base::editor_globals::add_msg_silent(1);
        register::put::reovim_do_put(
            0,
            &mut reg,
            if after { 1 } else { -1 },
            1,
            if follow { PUT_END } else { 0 },
        );
        reovim_base::editor_globals::add_msg_silent(-1);
        *crate::value::window::host::visual_active() = visual;
        helpers::reovim_api_try_leave(&saved, err);
    }
}
export!(reovim_api_vim_list_uis,list_uis,(arena:*mut Arena)->Array);
pub fn reovim_api_vim_select_popupmenu_item(
    item: i64,
    insert: bool,
    finish: bool,
    opts: *mut c_void,
    err: *mut Error,
) {
    select_popup(item, insert, finish, opts, err);
}
export!(reovim_api_vim_inspect_cell,inspect_cell,(grid:i64,row:i64,col:i64,arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_screenshot,screenshot,(path:String)->());
export!(reovim_api_vim_invalidate_glyph_cache,invalidate_glyphs,()->());
export!(reovim_api_vim_unpack,unpack,(text:String,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_vim_del_mark,del_mark,(name:String,err:*mut Error)->bool);
export!(reovim_api_vim_get_mark,get_mark,(name:String,opts:*mut c_void,arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_paste,paste,(id:u64,data:String,crlf:bool,phase:i64,arena:*mut Arena,err:*mut Error)->bool);
export!(reovim_api_vim_put,put_text,(lines:Array,type_:String,after:bool,follow:bool,arena:*mut Arena,err:*mut Error)->());

unsafe fn term_pause(_pause: bool, _data: *mut c_void) {}
unsafe fn term_resize(_width: u16, _height: u16, _data: *mut c_void) {}
unsafe fn term_resume(_data: *mut c_void) {}
unsafe fn term_write(bytes: *const u8, size: usize, ch: *mut c_void) {
    unsafe {
        let callback = read::<i32>(ch, channel::INTERNAL_CB);
        if callback == channel::NO_REF {
            return;
        }
        let mut items = [
            integer(read::<u64>(ch, channel::ID) as i64),
            Object {
                kind: 8,
                data: ApiData {
                    integer: channel::retired::terminal_buf(read(ch, channel::TERM)) as i64,
                },
            },
            string(String {
                data: bytes.cast_mut(),
                size,
            }),
        ];
        let args = Array {
            size: 3,
            capacity: 3,
            items: items.as_mut_ptr(),
        };
        *vim_hf::textlock() += 1;
        executor::reovim_lua_call_ref(
            callback,
            c"input".as_ptr().cast(),
            args,
            1,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        *vim_hf::textlock() -= 1;
    }
}
unsafe fn term_close(ch: *mut c_void) {
    unsafe {
        channel::retired::terminal_destroy(ch.byte_add(channel::TERM).cast());
        executor::reovim_lua_free_ref(read(ch, channel::INTERNAL_CB));
        ch.byte_add(channel::INTERNAL_CB)
            .cast::<i32>()
            .write(channel::NO_REF);
        channel::reovim_channel_channel_decref(ch);
    }
}
#[derive(Debug, PartialEq, Eq)]
enum EchoValidationError {
    ConflictWithKind(Vec<u8>),
    InvalidStatus,
    PercentOutOfRange,
    MissingSource,
}

fn validate_echo_fields(
    progress: bool,
    kind: Option<&[u8]>,
    has_progress_fields: bool,
    status: Option<&[u8]>,
    percent: i64,
    has_source: bool,
) -> Result<(), EchoValidationError> {
    if !progress && has_progress_fields {
        let mut message =
            b"Conflict: title/source/status/percent/data not allowed with kind='".to_vec();
        message.extend_from_slice(kind.unwrap_or(b"(null)"));
        message.push(b'\'');
        return Err(EchoValidationError::ConflictWithKind(message));
    }
    if progress {
        let valid_status = matches!(
            status,
            Some(b"success" | b"failed" | b"running" | b"cancel")
        );
        if !valid_status {
            return Err(EchoValidationError::InvalidStatus);
        }
        if !(0..=100).contains(&percent) {
            return Err(EchoValidationError::PercentOutOfRange);
        }
        if !has_source {
            return Err(EchoValidationError::MissingSource);
        }
    }
    Ok(())
}

unsafe fn echo_valid(opts: &EchoOptions, kind: *const u8, progress: bool, err: *mut Error) -> bool {
    // SAFETY: `kind` and `opts.status.data` are null or NUL-terminated; `err` is writable.
    unsafe {
        let has_progress_fields = opts.status.size != 0
            || opts.title.size != 0
            || opts.percent != 0
            || opts.data.size != 0
            || opts.source.size != 0;
        let kind_slice = (!kind.is_null()).then(|| helpers::bytes(kind));
        let status_slice = (!opts.status.data.is_null()).then(|| helpers::bytes(opts.status.data));
        if let Err(err_kind) = validate_echo_fields(
            progress,
            kind_slice,
            has_progress_fields,
            status_slice,
            opts.percent,
            opts.source.size != 0,
        ) {
            match err_kind {
                EchoValidationError::ConflictWithKind(message) => validation(err, &message),
                EchoValidationError::InvalidStatus => helpers::reovim_api_api_err_exp(
                    err,
                    c"status".as_ptr().cast(),
                    c"success|failed|running|cancel".as_ptr().cast(),
                    opts.status.data,
                ),
                EchoValidationError::PercentOutOfRange => helpers::reovim_api_api_err_invalid(
                    err,
                    c"percent".as_ptr().cast(),
                    c"out of range".as_ptr().cast(),
                    0,
                    false,
                ),
                EchoValidationError::MissingSource => {
                    helpers::reovim_api_api_err_required(err, c"opts.source".as_ptr().cast())
                }
            }
            return false;
        }
        if helpers::ApiObjectKind::from_raw(opts.id.kind) == Some(helpers::ApiObjectKind::Integer)
            && !crate::message::reovim_msg_id_exists(opts.id.data.integer)
        {
            validation(
                err,
                format!("Invalid 'id': {}", opts.id.data.integer).as_bytes(),
            );
            return false;
        }
        true
    }
}
unsafe fn echo(chunks: Array, history: bool, opts: *const EchoOptions, err: *mut Error) -> Object {
    unsafe {
        let opts = &*opts;
        let parsed = helpers::reovim_api_parse_hl_msg(chunks, opts.err, err);
        let message = crate::message::Highlighted {
            size: parsed.size,
            capacity: parsed.capacity,
            items: parsed.items.cast(),
        };
        let mut id = integer(-1);
        if (*err).kind != -1 {
            crate::message::reovim_hl_msg_free(message);
            return id;
        }
        let mut kind = opts.kind.data.cast_const();
        if opts.verbose {
            crate::message::reovim_verbose_enter();
        } else if kind.is_null() {
            kind = if opts.err {
                c"echoerr"
            } else if history {
                c"echomsg"
            } else {
                c"echo"
            }
            .as_ptr()
            .cast();
        }
        let progress = !kind.is_null() && helpers::bytes(kind) == b"progress";
        if !echo_valid(opts, kind, progress, err) {
            crate::message::reovim_hl_msg_free(message);
            return id;
        }
        let mut data = crate::message::MessageData {
            title: opts.title,
            status: opts.status,
            percent: opts.percent,
            data: opts.data,
            source: opts.source,
        };
        let (saved_wait, saved_lines, saved_any) = (
            *crate::message::host::wait_return(),
            reovim_base::editor_globals::lines_left(),
            reovim_base::editor_globals::msg_didany(),
        );
        let mut needs_clear = !history;
        if opts.truncate {
            *vim_hf::no_wait_return() += 1;
            reovim_base::editor_globals::set_lines_left(0);
            reovim_base::editor_globals::set_msg_didany(true);
            *crate::message::host::no_more().cast_mut() = true;
        }
        id = crate::message::reovim_msg_multihl(
            opts.id,
            message,
            kind,
            history,
            opts.err,
            &mut data,
            &mut needs_clear,
        );
        if opts.truncate {
            *crate::message::host::no_more().cast_mut() = false;
            reovim_base::editor_globals::set_msg_didany(saved_any);
            reovim_base::editor_globals::set_lines_left(saved_lines);
            *vim_hf::no_wait_return() -= 1;
            *crate::message::host::wait_return() = saved_wait;
        }
        if opts.verbose {
            crate::message::reovim_verbose_leave();
            crate::message::reovim_verbose_stop();
        }
        if progress {
            crate::message::reovim_do_autocmd_progress(id, message, &mut data);
        }
        if needs_clear {
            crate::message::reovim_hl_msg_free(message);
        }
        id
    }
}
export!(reovim_api_vim_term_read_pause,term_pause,(pause:bool,data:*mut c_void)->());
export!(reovim_api_vim_term_resize,term_resize,(width:u16,height:u16,data:*mut c_void)->());
export!(reovim_api_vim_term_resume,term_resume,(data:*mut c_void)->());
export!(reovim_api_vim_term_write,term_write,(bytes:*const u8,size:usize,data:*mut c_void)->());
export!(reovim_api_vim_term_close,term_close,(data:*mut c_void)->());
export!(reovim_api_vim_echo,echo,(chunks:Array,history:bool,opts:*const EchoOptions,err:*mut Error)->Object);

unsafe fn redraw_status(win: *mut c_void, opts: *mut RedrawOptions, flush: *mut bool) {
    unsafe {
        if (*opts).statuscolumn
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::STATUSCOLUMN)
                .cast_const()
                != 0
        {
            win.byte_add(crate::screen::WIN_NRWIDTH_LINE_COUNT)
                .cast::<i32>()
                .write(0);
            crate::cursor::viewport::reovim_changed_window_setting(win);
        }
        let view = win
            .byte_add(crate::value::window::WIN_GRIDVIEW)
            .cast::<crate::grid::controller::View>();
        let row = (*view).row;
        crate::grid::controller::abi::reovim_grid_win_grid_alloc(win);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::LINES_VALID)
            == 0
            || (*view).row != row
        {
            *flush = true;
        }
        if (*opts).statusline || (*opts).winbar {
            if *flush {
                win.byte_add(crate::value::window::WIN_REDR_STATUS)
                    .cast::<bool>()
                    .write(true);
            } else {
                hlcore::namespace::win_check_ns_hl(win);
                if (*opts).winbar {
                    crate::statusline::reovim_win_redr_winbar(win);
                }
                if (*opts).statusline {
                    crate::statusline::reovim_win_redr_status(win);
                }
                hlcore::namespace::win_check_ns_hl(ptr::null_mut());
            }
        }
    }
}
fn clamp_redraw_range(begin_raw: i64, end_raw: i64, line_count: i32) -> (i32, i32) {
    let begin = begin_raw.min(line_count as i64) as i32;
    let end = if end_raw == -1 {
        line_count
    } else {
        end_raw.max(begin as i64).min(line_count as i64) as i32
    };
    (begin, end)
}

unsafe fn redraw(opts: *mut RedrawOptions, err: *mut Error) {
    unsafe {
        let s = &*vim_hf::screen();
        let present = (*opts).present;
        let mut win = ptr::null_mut();
        let mut buf = ptr::null_mut();
        if present & vim_hf::redraw_bits()[0] != 0 {
            win = helpers::reovim_api_find_window_by_handle((*opts).win, err);
            if (*err).kind != -1 {
                return;
            }
        }
        if present & vim_hf::redraw_bits()[1] != 0 {
            if !win.is_null() {
                validation(err, b"cannot use both 'buf' and 'win'");
                return;
            }
            buf = helpers::reovim_api_find_buffer_by_handle((*opts).buf, err);
            if (*err).kind != -1 {
                return;
            }
        }
        if present.count_ones() <= u32::from(!win.is_null()) + u32::from(!buf.is_null()) {
            validation(err, b"at least one action required");
            return;
        }
        let has_valid = present & vim_hf::redraw_bits()[2] != 0;
        let has_range = present & vim_hf::redraw_bits()[3] != 0;
        if has_valid {
            let kind = if (*opts).valid {
                UPD_VALID
            } else {
                UPD_NOT_VALID
            };
            if !win.is_null() {
                screen::reovim_redraw_later(win, kind);
            } else if !buf.is_null() {
                screen::reovim_redraw_buf_later(buf, kind);
            } else {
                screen::reovim_redraw_all_later(kind);
            }
        }
        if has_range {
            let range = (*opts).range;
            let range_items = if range.size == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(range.items, range.size)
            };
            if range_items.len() != 2
                || helpers::ApiObjectKind::from_raw(range_items[0].kind)
                    != Some(helpers::ApiObjectKind::Integer)
                || helpers::ApiObjectKind::from_raw(range_items[1].kind)
                    != Some(helpers::ApiObjectKind::Integer)
                || range_items[0].data.integer < 0
                || range_items[1].data.integer < -1
            {
                validation(err, b"Invalid 'range': Expected 2-tuple of Integers");
                return;
            }
            let begin_raw = range_items[0].data.integer;
            let end_raw = range_items[1].data.integer;
            let rbuf = if !win.is_null() {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast()
            } else if !buf.is_null() {
                buf
            } else {
                *crate::value::window::host::current_buf()
            };
            let count = reovim_state::typed_refs::BufferRef::from_raw_unchecked(rbuf)
                .read(reovim_state::typed_refs::buf::LINES);
            let (begin, end) = clamp_redraw_range(begin_raw, end_raw, count);
            if begin < end {
                screen::reovim_redraw_buf_range_later(rbuf, 1 + begin, end);
            }
        }
        if has_valid || has_range {
            (*opts).flush = if present & vim_hf::redraw_bits()[4] != 0 {
                (*opts).flush
            } else {
                true
            };
        }
        let mut flush_ui = (*opts).flush;
        if (*opts).tabline {
            if reovim_base::editor_globals::redraw_tabline()
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::first_win(),
                )
                .read(reovim_state::typed_refs::win::LINES_VALID)
                    == 0
            {
                (*opts).flush = true;
            } else {
                crate::statusline::reovim_draw_tabline();
            }
            flush_ui = true;
        }
        let saved_lazy = *s.lazyredraw() != 0;
        let saved_disabled = *s.redrawing_disabled();
        *s.redrawing_disabled() = 0;
        *s.lazyredraw().cast_mut() = 0;
        if (*opts).statuscolumn || (*opts).statusline || (*opts).winbar {
            if win.is_null() {
                let mut wp = first_window(*crate::value::window::host::current_tab());
                while !wp.is_null() {
                    if buf.is_null()
                        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::BUFFER)
                            == buf
                    {
                        redraw_status(wp, opts, ptr::addr_of_mut!((*opts).flush));
                    }
                    wp = reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                        .read(reovim_state::typed_refs::win::NEXT)
                        .cast();
                }
            } else {
                redraw_status(win, opts, ptr::addr_of_mut!((*opts).flush));
            }
            flush_ui = true;
        }
        let cwin = if win.is_null() {
            *crate::value::window::host::current_win()
        } else {
            win
        };
        let view = &*cwin
            .byte_add(crate::value::window::WIN_GRIDVIEW)
            .cast::<crate::grid::controller::View>();
        if (*opts).cursor && (view.target.is_null() || !(*view.target).valid) {
            (*opts).flush = true;
        }
        if (*opts).flush && !*vim_hf::command_preview() {
            crate::cursor::viewport::reovim_validate_cursor(
                *crate::value::window::host::current_win(),
            );
            s.update_topline(*crate::value::window::host::current_win());
            screen::reovim_update_screen();
        }
        if (*opts).cursor {
            screen::reovim_setcursor_mayforce(cwin, true);
            flush_ui = true;
        }
        if flush_ui {
            crate::ui::reovim_ui_flush();
        }
        *s.redrawing_disabled() = saved_disabled;
        *s.lazyredraw().cast_mut() = i32::from(saved_lazy);
    }
}
unsafe fn complete_set(
    index: i64,
    opts: *const CompleteOptions,
    arena: *mut Arena,
    err: *mut Error,
    _scratch: *mut c_void,
) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(arena, 2);
        if crate::input::complete::tail::reovim_get_cot_flags() & COMPLETE_POPUP_FLAG == 0 {
            helpers::set_error(err, 0, b"completeopt option does not include popup");
            return out;
        }
        if (*opts).present & vim_hf::complete_info_bit() != 0 {
            let win = crate::popupmenu::reovim_pum_set_info(index as i32, (*opts).info.data);
            if !win.is_null() {
                put(
                    &mut out,
                    c"winid",
                    Object {
                        kind: 9,
                        data: ApiData {
                            integer: reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                .read(reovim_state::typed_refs::win::HANDLE)
                                as i64,
                        },
                    },
                );
                let buf = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER);
                put(
                    &mut out,
                    c"bufnr",
                    Object {
                        kind: 8,
                        data: ApiData {
                            integer: reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                                .read(reovim_state::typed_refs::buf::NUMBER)
                                as i64,
                        },
                    },
                );
            }
        }
        out
    }
}
export!(reovim_api_vim_redraw_status,redraw_status,(win:*mut c_void,opts:*mut RedrawOptions,flush:*mut bool)->());
export!(reovim_api_vim_redraw,redraw,(opts:*mut RedrawOptions,err:*mut Error)->());
export!(reovim_api_vim_complete_set,complete_set,(index:i64,opts:*const CompleteOptions,arena:*mut Arena,err:*mut Error,scratch:*mut c_void)->Dict);

unsafe fn create_buffer(listed: bool, scratch: bool, err: *mut Error) -> i32 {
    unsafe {
        let mut result = 0;
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        'create: {
            crate::value::window::eval_retired::reovim_window_block(true);
            let buf = window::reovim_buflist_new(
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                vim_hf::new_buffer_flags()[0]
                    | vim_hf::new_buffer_flags()[1]
                    | if listed {
                        vim_hf::new_buffer_flags()[2]
                    } else {
                        0
                    },
            );
            if buf.is_null() {
                crate::value::window::eval_retired::reovim_window_block(false);
                break 'create;
            }
            if crate::storage::memline::lifecycle::reovim_storage_open(buf) == 0 {
                crate::value::window::eval_retired::reovim_window_block(false);
                break 'create;
            }
            let tick = (*buf
                .byte_add(crate::value::window::BUFFER_TICK_VALUE)
                .cast::<value::Value>())
            .data
            .number;
            for offset in vim_hf::changedticks() {
                buf.byte_add(offset).cast::<i64>().write(tick);
            }
            crate::options::reovim_buf_copy_options(buf, COPY_BUFFER_FLAGS);
            if scratch {
                for (index, text) in [
                    (vim_hf::scratch_option_ids()[0], c"hide"),
                    (vim_hf::scratch_option_ids()[1], c"nofile"),
                ] {
                    let v = crate::options::OptionValue {
                        kind: 2,
                        data: crate::options::OptionData {
                            string: crate::options::OptionString {
                                data: text.as_ptr().cast_mut().cast(),
                                size: text.count_bytes(),
                            },
                        },
                    };
                    crate::options::reovim_set_option_direct_for(
                        index,
                        v,
                        LOCAL_OPTION,
                        0,
                        BUFFER_OPTION_SCOPE,
                        buf,
                    );
                }
                debug_assert!(
                    read::<i32>(
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                            .read(reovim_state::typed_refs::buf::MEMFILE)
                            .cast(),
                        MEMFILE_FD
                    ) < 0
                );
                buf.byte_add(BUF_SWAP_FILE).cast::<i32>().write(0);
                buf.byte_add(BUF_MODELINE).cast::<i32>().write(0);
            }
            crate::value::window::eval_retired::reovim_window_block(false);
            let mut reference = window::BufferRef {
                buffer: buf,
                number: reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                    .read(reovim_state::typed_refs::buf::NUMBER),
                free_count: *crate::storage::buffer_retired::reovim_buffer_free_count(),
            };
            let autocmd = channel::retired::reovim_channel_autocmd;
            if autocmd(
                vim_hf::new_buffer_events()[0],
                ptr::null(),
                ptr::null(),
                false,
                buf,
            ) && !window::reovim_bufref_valid(&mut reference)
            {
                break 'create;
            }
            if listed
                && autocmd(
                    vim_hf::new_buffer_events()[1],
                    ptr::null(),
                    ptr::null(),
                    false,
                    buf,
                )
                && !window::reovim_bufref_valid(&mut reference)
            {
                break 'create;
            }
            result = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                .read(reovim_state::typed_refs::buf::NUMBER);
        }
        helpers::reovim_api_try_leave(&saved, err);
        if result == 0 && (*err).kind == -1 {
            helpers::set_error(err, 0, b"Failed to create buffer");
        }
        result
    }
}
unsafe fn open_terminal(id: i32, opts: *mut TerminalOptions, err: *mut Error) -> i64 {
    unsafe {
        let Some(bref) = super::buffer::ensure_loaded(id, &mut *err) else {
            return 0;
        };
        let b = bref.as_ptr();
        if b == *vim_hf::command_buffer() {
            helpers::set_error(err, 0, helpers::bytes(vim_hf::command_window_error()));
            return 0;
        }
        let mut may_read = true;
        let terminal = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::TERMINAL);
        if !terminal.is_null() {
            if crate::value::window::eval_retired::reovim_buffer_terminal_running(terminal) {
                helpers::set_error(
                    err,
                    0,
                    format!(
                        "Terminal already connected to buffer {}",
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                            .read(reovim_state::typed_refs::buf::NUMBER)
                    )
                    .as_bytes(),
                );
                return 0;
            }
            window::reovim_buf_close_terminal(b);
            may_read = false;
        }
        let callback = if (*opts).present & vim_hf::terminal_bits()[0] != 0 {
            let cb = (*opts).on_input;
            (*opts).on_input = channel::NO_REF;
            cb
        } else {
            channel::NO_REF
        };
        let ch = channel::reovim_channel_channel_alloc(INTERNAL_STREAM_KIND);
        ch.byte_add(channel::INTERNAL_CB)
            .cast::<i32>()
            .write(callback);
        ch.byte_add(channel::INTERNAL_CLOSED)
            .cast::<bool>()
            .write(false);
        let win = *crate::value::window::host::current_win();
        let mut options = ptr::read(vim_hf::terminal_callbacks());
        options.data = ch;
        options.width = (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            - crate::cursor::viewport::reovim_win_col_off(win))
        .max(0) as u16;
        options.height = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_HEIGHT) as u16;
        options.force_crlf =
            (*opts).present & vim_hf::terminal_bits()[1] == 0 || (*opts).force_crlf;
        let mut contents = crate::decoration::NativeVec::<u8> {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if may_read {
            window::reovim_read_buffer_into(
                b,
                1,
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::LINES),
                ptr::addr_of_mut!(contents).cast(),
            );
        }
        channel::reovim_channel_channel_incref(ch);
        let terminal_slot = ch.byte_add(channel::TERM).cast::<*mut c_void>();
        *terminal_slot = channel::retired::terminal_alloc(b, options);
        crate::terminal::retired::c_terminal_open(terminal_slot, b);
        if !(*terminal_slot).is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(*terminal_slot);
        }
        channel::reovim_channel_channel_decref(ch);
        if contents.size > 0 {
            let mut error = ptr::null();
            channel::reovim_channel_channel_send(
                read(ch, channel::ID),
                contents.items,
                contents.size,
                true,
                &mut error,
            );
            if !error.is_null() {
                validation(err, helpers::bytes(error));
            }
        }
        read::<u64>(ch, channel::ID) as i64
    }
}
export!(reovim_api_vim_create_buf,create_buffer,(listed:bool,scratch:bool,err:*mut Error)->i32);
export!(reovim_api_vim_open_term,open_terminal,(id:i32,opts:*mut TerminalOptions,err:*mut Error)->i64);

unsafe fn statusline_highlight(
    arena: *mut Arena,
    start: i64,
    group: *const u8,
    combine: *const u8,
    include_combine: bool,
) -> Object {
    unsafe {
        let mut info = helpers::reovim_api_arena_dict(arena, 3);
        put(&mut info, c"start", integer(start));
        put(&mut info, c"group", string(cstring(group)));
        let mut groups = helpers::reovim_api_arena_array(arena, 1 + usize::from(include_combine));
        if include_combine {
            append(&mut groups, string(cstring(combine)));
        }
        append(&mut groups, string(cstring(group)));
        put(
            &mut info,
            c"groups",
            Object {
                kind: 5,
                data: ApiData { array: groups },
            },
        );
        dictionary(info)
    }
}
unsafe fn eval_statusline(
    text: String,
    opts: *const StatuslineOptions,
    arena: *mut Arena,
    err: *mut Error,
) -> Dict {
    unsafe {
        let opts = &*opts;
        if text.size < 2 || *text.data != b'%' || *text.data.add(1) != b'!' {
            let error = crate::options::reovim_check_stl_option(text.data);
            if !error.is_null() {
                validation(err, helpers::bytes(error));
                return helpers::empty_dict();
            }
        }
        let mut fill = 0;
        if opts.present & vim_hf::statusline_bits()[0] != 0 {
            if *opts.fillchar.data == 0
                || crate::grapheme::reovim_utfc_ptr2len(
                    opts.fillchar.data,
                    crate::value::mbyte::retired::utf_composinglike,
                ) as usize
                    != opts.fillchar.size
            {
                helpers::reovim_api_api_err_exp(
                    err,
                    c"fillchar".as_ptr().cast(),
                    c"single character".as_ptr().cast(),
                    ptr::null(),
                );
                return helpers::empty_dict();
            }
            let mut c = 0;
            fill = crate::grid::controller::api_schar(opts.fillchar.data, &mut c, vim_hf::grids());
        }
        let mut bools = i32::from(opts.winbar) + i32::from(opts.tabline);
        let win = if opts.tabline {
            *crate::value::window::host::current_win()
        } else {
            helpers::reovim_api_find_window_by_handle(opts.win, err)
        };
        if win.is_null() {
            helpers::set_error(err, 0, format!("unknown winid {}", opts.win).as_bytes());
            return helpers::empty_dict();
        }
        let buf = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER);
        let mut line = 0;
        if opts.present & vim_hf::statusline_bits()[1] != 0 {
            line = opts.statuscol_line as i32;
            if line <= 0
                || line
                    > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                        .read(reovim_state::typed_refs::buf::LINES)
            {
                helpers::reovim_api_api_err_invalid(
                    err,
                    c"use_statuscol_lnum".as_ptr().cast(),
                    c"out of range".as_ptr().cast(),
                    0,
                    false,
                );
                return helpers::empty_dict();
            }
            bools += 1;
        }
        if bools > 1 {
            validation(
                err,
                b"Can only use one of 'use_winbar', 'use_tabline' and 'use_statuscol_lnum'",
            );
            return helpers::empty_dict();
        }
        const EMPTY_SIGN: crate::decoration::SignTextAttrs = crate::decoration::SignTextAttrs {
            text: [0, 0],
            highlight: 0,
        };
        let (mut stc_id, mut scl_id) = (0, 0);
        let mut column = crate::statusline::StatusColumn::default();
        let mut signs = [EMPTY_SIGN; 9];
        if line != 0 {
            let (mut line_id, mut cursor_id, mut number_id) = (0, 0, 0);
            crate::decoration::reovim_decor_redraw_signs(
                win,
                buf,
                line - 1,
                signs.as_mut_ptr(),
                &mut line_id,
                &mut cursor_id,
                &mut number_id,
            );
            column.signs = signs.as_mut_ptr();
            column.fold = crate::screen::FoldInfo::from(fold_info(win, line));
            let mut fold = crate::screen::FoldInfo::default();
            screen::reovim_win_update_cursorline(win, &mut fold);
            column.sign_cursorline = if crate::drawline::reovim_use_cursor_line_highlight(
                win,
                line,
                crate::statusline::status_hf::lines(),
            ) {
                cursor_id
            } else {
                0
            };
            scl_id = if crate::drawline::reovim_use_cursor_line_highlight(
                win,
                line,
                crate::statusline::status_hf::lines(),
            ) {
                vim_hf::statusline_groups()[0]
            } else {
                vim_hf::statusline_groups()[1]
            };
            stc_id = if number_id != 0 {
                number_id
            } else if crate::drawline::reovim_use_cursor_line_highlight(
                win,
                line,
                crate::statusline::status_hf::lines(),
            ) {
                vim_hf::statusline_groups()[2]
            } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                != 0
            {
                if line
                    < read::<crate::value::mbyte::Position>(
                        win,
                        crate::value::window::host::win_cursor(),
                    )
                    .line
                {
                    vim_hf::statusline_groups()[3]
                } else {
                    vim_hf::statusline_groups()[4]
                }
            } else {
                vim_hf::statusline_groups()[5]
            };
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                crate::statusline::status_hf::line_variable(),
                line as i64,
            );
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                crate::statusline::status_hf::relative_line_variable(),
                (crate::cursor::reovim_get_cursor_rel_lnum(win, line) as i64).abs(),
            );
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                crate::statusline::status_hf::virtual_line_variable(),
                0,
            );
        } else if fill == 0 && !opts.tabline {
            if opts.winbar {
                fill = read(win, crate::statusline::status_hf::winbar_character());
            } else {
                let mut group = 0;
                fill = crate::statusline::reovim_fillchar_status(&mut group, win);
            }
        }
        let maximum = if opts.present & vim_hf::statusline_bits()[2] != 0 {
            opts.max_width as i32
        } else if line != 0 {
            crate::cursor::viewport::reovim_win_col_off(win)
        } else if opts.tabline || (!opts.winbar && window::reovim_global_stl_height() > 0) {
            *crate::value::window::host::columns()
        } else {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::WIDTH)
        };
        let mut out = helpers::reovim_api_arena_dict(arena, 3);
        let mut scratch = [0u8; MAX_PATH_SCRATCH];
        let buffer = scratch.as_mut_ptr();
        let mut records = ptr::null_mut();
        let mut n = 0;
        let cursorbind = win
            .byte_add(crate::value::window::WIN_CURSORBIND)
            .cast::<i32>();
        let saved = *cursorbind;
        *cursorbind = 0;
        let width = crate::statusline::reovim_build_stl_str_hl(
            win,
            buffer,
            MAX_PATH_SCRATCH,
            text.data,
            -1,
            0,
            fill,
            maximum,
            if opts.highlights {
                &mut records
            } else {
                ptr::null_mut()
            },
            &mut n,
            ptr::null_mut(),
            if line != 0 {
                &mut column
            } else {
                ptr::null_mut()
            },
        );
        put(&mut out, c"width", integer(width as i64));
        *cursorbind = saved;
        if opts.highlights {
            let mut values = helpers::reovim_api_arena_array(arena, n + 1);
            let default_window = if opts.tabline { ptr::null_mut() } else { win };
            let default =
                helpers::reovim_api_get_default_stl_hl(default_window, opts.winbar, stc_id);
            if (*records).start.is_null() || (*records).start.offset_from(buffer) != 0 {
                append(
                    &mut values,
                    statusline_highlight(arena, 0, default, default, false),
                );
            }
            let mut record = records;
            while !(*record).start.is_null() {
                let r = &*record;
                let group = if r.user_highlight == 0 {
                    helpers::reovim_api_get_default_stl_hl(default_window, opts.winbar, stc_id)
                } else if r.user_highlight < 0 {
                    crate::highlight_group::boundary::reovim_group_syn_id2name(-r.user_highlight)
                } else {
                    let mut name = format!("User{}", r.user_highlight).into_bytes();
                    name.push(0);
                    allocation::reovim_arena_strdup(arena, name.as_ptr()).cast_const()
                };
                let combine = if r.item == b's' as i32 {
                    crate::highlight_group::boundary::reovim_group_syn_id2name(scl_id)
                } else if r.item == b'C' as i32 {
                    group
                } else {
                    default
                };
                append(
                    &mut values,
                    statusline_highlight(
                        arena,
                        r.start.offset_from(buffer) as i64,
                        group,
                        combine,
                        combine != group,
                    ),
                );
                record = record.add(1);
            }
            put(
                &mut out,
                c"highlights",
                Object {
                    kind: 5,
                    data: ApiData { array: values },
                },
            );
        }
        let rendered = cstring(buffer);
        let dup = allocation::reovim_arena_memdupz(arena, rendered.data, rendered.size);
        put(
            &mut out,
            c"str",
            string(String {
                data: dup,
                size: rendered.size,
            }),
        );
        out
    }
}
export!(reovim_api_vim_eval_statusline,eval_statusline,(text:String,opts:*const StatuslineOptions,arena:*mut Arena,err:*mut Error)->Dict);

// The api/vim.c host table now lives here; remaining C users (api/autocmd.c,
// api/command.c, api/options.c, api/deprecated.c) take its address only.
use crate::fold::retired::entry_fold_info as fold_info;
use crate::foundations::memory_retired::xmalloc;
use crate::os_proc::os_proc_children;
#[cfg(windows)]
use crate::os_proc::os_proc_info;
use crate::runtime::retired::c_script_autoload as script_autoload;
use crate::ui::retired::ui_call_screenshot;

/// Pure Safe Rust state machine for `nvim_paste` streamed-paste cancellation (`phase` -1/1/2/3),
/// replacing `PASTE_CANCELLED: SyncCell<bool>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PasteStreamState {
    cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PasteBeginAction {
    StartStream,
    Continue,
    ShortCircuitFalse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PasteFinishPlan {
    clear_streamed_paste: bool,
    store_start: bool,
    store_chunk: bool,
    store_end: bool,
    result: bool,
}

impl PasteStreamState {
    const fn new() -> Self {
        Self { cancelled: false }
    }

    fn begin_phase(&mut self, phase: i64) -> PasteBeginAction {
        if phase == -1 || phase == 1 {
            self.cancelled = false;
            PasteBeginAction::StartStream
        } else if self.cancelled {
            if phase == 3 {
                self.cancelled = false;
            }
            PasteBeginAction::ShortCircuitFalse
        } else {
            PasteBeginAction::Continue
        }
    }

    fn finish_phase(&mut self, phase: i64, accepted: bool) -> PasteFinishPlan {
        if !accepted {
            self.cancelled = true;
        }
        let cancelled = self.cancelled;
        let plan = PasteFinishPlan {
            clear_streamed_paste: phase == -1 || phase == 3 || cancelled,
            store_start: !cancelled && (phase == -1 || phase == 1),
            store_chunk: !cancelled,
            store_end: phase == 3 || phase == if cancelled { 2 } else { -1 },
            result: !cancelled,
        };
        if phase == -1 || phase == 3 {
            self.cancelled = false;
        }
        plan
    }
}

std::thread_local! {
    static PASTE_STREAM_STATE: Cell<PasteStreamState> =
        const { Cell::new(PasteStreamState::new()) };
}

fn with_paste_stream_state<R>(f: impl FnOnce(&mut PasteStreamState) -> R) -> R {
    PASTE_STREAM_STATE.with(|cell| {
        let mut st = cell.get();
        let out = f(&mut st);
        cell.set(st);
        out
    })
}

unsafe extern "C" fn process_info(pid: i32, arena: *mut Arena) -> Dict {
    #[cfg(windows)]
    {
        unsafe { os_proc_info(pid, arena) }
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, arena);
        Dict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        }
    }
}
// C `DLOG` compiles to nothing outside Debug builds (no NVIM_LOG_DEBUG).
unsafe extern "C" fn process_fallback_log() {}
pub struct SyncTerminalOptions(pub channel::TerminalOptions);
unsafe impl Sync for SyncTerminalOptions {}
static TERMINAL_CALLBACKS: SyncTerminalOptions = SyncTerminalOptions(channel::TerminalOptions {
    data: ptr::null_mut(),
    width: 0,
    height: 0,
    pause: reovim_api_vim_term_pause_native,
    write: reovim_api_vim_term_write_native,
    resize: reovim_api_vim_term_resize_native,
    resume: reovim_api_vim_term_resume_native,
    close: reovim_api_vim_term_close_native,
    force_crlf: false,
});
// Integer fields mirror the C initializer expressions (offsetof/enums/keyset bits);
// tests/api_retired_vim_verify.py checks every one against the C headers.
/// C `MAXPATHL` stack scratch for `nvim_set_current_dir` (asserted by the retirement test).
const MAX_PATH_SCRATCH: usize = 4096;

macro_rules! api_entry {($name:literal,$fn:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Retains the Neovim API entry point contract of the retired api/vim.c.
    #[allow(non_snake_case, unused_unsafe)]
    pub unsafe fn $fn($($arg:$ty),*)->$ret { unsafe {$kernel($($arg),*)} }
}}
macro_rules! api_entry_export {($name:literal,$fn:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Retains the Neovim API entry point contract of the retired api/vim.c.
    #[allow(non_snake_case)]
    #[unsafe(export_name = $name)]
    pub unsafe extern "C" fn $fn($($arg:$ty),*)->$ret { unsafe {$kernel($($arg),*)} }
}}
api_entry!("nvim_get_hl_id_by_name",nvim_get_hl_id_by_name,get_highlight_id,(name:String)->i64);
api_entry!("nvim_get_hl",nvim_get_hl,get_highlight,(ns:i64,opts:*const u8,arena:*mut Arena,err:*mut Error)->Dict);
api_entry_export!("nvim_set_hl",nvim_set_hl,set_highlight,(id:u64,ns:i64,name:String,opts:*mut hlcore::dictionary::KeyHighlight,err:*mut Error)->());
api_entry!("nvim_get_hl_ns",nvim_get_hl_ns,get_highlight_ns,(opts:*const NamespaceOptions,err:*mut Error)->i64);
api_entry!("nvim_set_hl_ns",nvim_set_hl_ns,set_highlight_ns,(ns:i64,err:*mut Error)->());
api_entry!("nvim_set_hl_ns_fast",nvim_set_hl_ns_fast,set_highlight_ns_fast,(ns:i64,err:*mut Error)->());
api_entry!("nvim_feedkeys",nvim_feedkeys,feedkeys,(keys:String,mode:String,escape:bool)->());
api_entry_export!("nvim_input",nvim_input,input,(id:u64,keys:String)->i64);
api_entry!("nvim_input_mouse",nvim_input_mouse,input_mouse,(button:String,action:String,modifier:String,grid:i64,row:i64,col:i64,err:*mut Error)->());
api_entry!("nvim_replace_termcodes",nvim_replace_termcodes,replace_termcodes,(text:String,from_part:bool,do_lt:bool,special:bool)->String);
api_entry_export!("nvim_exec_lua",nvim_exec_lua,lua_exec,(code:String,args:Array,arena:*mut Arena,err:*mut Error)->Object);
api_entry!("nvim__exec_lua_fast",nvim__exec_lua_fast,lua_exec,(code:String,args:Array,arena:*mut Arena,err:*mut Error)->Object);
api_entry!("nvim_strwidth",nvim_strwidth,strwidth,(text:String,err:*mut Error)->i64);
api_entry!("nvim_list_runtime_paths",nvim_list_runtime_paths,runtime_paths,(arena:*mut Arena,err:*mut Error)->Array);
api_entry!("nvim__runtime_inspect",nvim__runtime_inspect,runtime_inspect,(arena:*mut Arena)->Array);
api_entry!("nvim_get_runtime_file",nvim_get_runtime_file,runtime_file,(name:String,all:bool,arena:*mut Arena,err:*mut Error)->Array);
api_entry!("nvim__get_lib_dir",nvim__get_lib_dir,lib_dir,()->String);
api_entry!("nvim__get_runtime",nvim__get_runtime,runtime_named,(patterns:Array,all:bool,opts:*const RuntimeOptions,arena:*mut Arena,err:*mut Error)->Array);
api_entry!("nvim_get_current_line",nvim_get_current_line,get_current_line,(arena:*mut Arena,err:*mut Error)->String);
api_entry!("nvim_set_current_line",nvim_set_current_line,set_current_line,(line:String,arena:*mut Arena,err:*mut Error)->());
api_entry!("nvim_del_current_line",nvim_del_current_line,del_current_line,(arena:*mut Arena,err:*mut Error)->());
api_entry!("nvim_get_var",nvim_get_var,get_var,(name:String,arena:*mut Arena,err:*mut Error)->Object);
api_entry!("nvim_set_var",nvim_set_var,set_var,(name:String,o:Object,err:*mut Error)->());
api_entry!("nvim_del_var",nvim_del_var,del_var,(name:String,err:*mut Error)->());
api_entry_export!("nvim_get_vvar",nvim_get_vvar,get_vvar,(name:String,arena:*mut Arena,err:*mut Error)->Object);
api_entry!("nvim_set_vvar",nvim_set_vvar,set_vvar,(name:String,o:Object,err:*mut Error)->());
api_entry!("nvim_echo",nvim_echo,echo,(chunks:Array,history:bool,opts:*const EchoOptions,err:*mut Error)->Object);
api_entry!("nvim_list_bufs",nvim_list_bufs,list_buffers,(arena:*mut Arena)->Array);
api_entry!("nvim_get_current_buf",nvim_get_current_buf,get_current_buffer,()->i32);
api_entry!("nvim_set_current_buf",nvim_set_current_buf,set_current_buffer,(id:i32,err:*mut Error)->());
api_entry!("nvim_list_wins",nvim_list_wins,list_windows,(arena:*mut Arena)->Array);
api_entry!("nvim_get_current_win",nvim_get_current_win,get_current_window,()->i32);
api_entry!("nvim_set_current_win",nvim_set_current_win,set_current_window,(id:i32,err:*mut Error)->());
api_entry!("nvim_create_buf",nvim_create_buf,create_buffer,(listed:bool,scratch:bool,err:*mut Error)->i32);
api_entry!("nvim_open_term",nvim_open_term,open_terminal,(id:i32,opts:*mut TerminalOptions,err:*mut Error)->i64);
api_entry!("nvim_chan_send",nvim_chan_send,channel_send,(chan:i64,data:String,err:*mut Error)->());
api_entry_export!("nvim_list_tabpages",nvim_list_tabpages,list_tabs,(arena:*mut Arena)->Array);
api_entry!("nvim_get_current_tabpage",nvim_get_current_tabpage,get_current_tab,()->i32);
api_entry!("nvim_set_current_tabpage",nvim_set_current_tabpage,set_current_tab,(id:i32,err:*mut Error)->());
api_entry!("nvim_paste",nvim_paste,paste,(id:u64,data:String,crlf:bool,phase:i64,arena:*mut Arena,err:*mut Error)->bool);
api_entry!("nvim_put",nvim_put,put_text,(lines:Array,type_:String,after:bool,follow:bool,arena:*mut Arena,err:*mut Error)->());
api_entry!("nvim_get_color_by_name",nvim_get_color_by_name,color,(name:String)->i64);
api_entry!("nvim_get_color_map",nvim_get_color_map,color_map,(arena:*mut Arena)->Dict);
api_entry!("nvim_get_context",nvim_get_context,get_context,(opts:*const ContextOptions,arena:*mut Arena,err:*mut Error)->Dict);
api_entry!("nvim_load_context",nvim_load_context,load_context,(d:Dict,err:*mut Error)->Object);
api_entry_export!("nvim_get_mode",nvim_get_mode,get_mode,(arena:*mut Arena)->Dict);
api_entry!("nvim_get_keymap",nvim_get_keymap,get_keymap,(mode:String,arena:*mut Arena)->Array);
api_entry!("nvim_set_keymap",nvim_set_keymap,set_keymap,(id:u64,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,err:*mut Error)->());
api_entry!("nvim_del_keymap",nvim_del_keymap,del_keymap,(id:u64,mode:String,lhs:String,err:*mut Error)->());
api_entry_export!("nvim_get_api_info",nvim_get_api_info,api_info,(id:u64,arena:*mut Arena)->Array);
api_entry_export!("nvim_set_client_info",nvim_set_client_info,client_info,(id:u64,name:String,version:Dict,type_:String,methods:Dict,attributes:Dict,arena:*mut Arena,err:*mut Error)->());
api_entry_export!("nvim__chan_set_detach",nvim__chan_set_detach,channel_detach,(id:u64,detach:bool,err:*mut Error)->());
api_entry_export!("nvim_get_chan_info",nvim_get_chan_info,channel_info,(id:u64,chan:i64,arena:*mut Arena,err:*mut Error)->Dict);
api_entry!("nvim_list_chans",nvim_list_chans,list_channels,(arena:*mut Arena)->Array);
api_entry!("nvim__id",nvim__id,identity,(o:Object,arena:*mut Arena)->Object);
api_entry!("nvim__id_array",nvim__id_array,identity_array,(a:Array,arena:*mut Arena)->Array);
api_entry!("nvim__id_dict",nvim__id_dict,identity_dict,(d:Dict,arena:*mut Arena)->Dict);
api_entry!("nvim__id_float",nvim__id_float,identity_float,(f:f64)->f64);
api_entry!("nvim__stats",nvim__stats,stats,(arena:*mut Arena)->Dict);
api_entry_export!("nvim_list_uis",nvim_list_uis,list_uis,(arena:*mut Arena)->Array);
api_entry!("nvim_get_proc_children",nvim_get_proc_children,proc_children,(pid:i64,arena:*mut Arena,err:*mut Error)->Array);
api_entry!("nvim_get_proc",nvim_get_proc,proc_info,(pid:i64,arena:*mut Arena,err:*mut Error)->Object);
api_entry!("nvim_select_popupmenu_item",nvim_select_popupmenu_item,select_popup,(item:i64,insert:bool,finish:bool,opts:*mut c_void,err:*mut Error)->());
api_entry!("nvim__inspect_cell",nvim__inspect_cell,inspect_cell,(grid:i64,row:i64,col:i64,arena:*mut Arena,err:*mut Error)->Array);
api_entry!("nvim__screenshot",nvim__screenshot,screenshot,(path:String)->());
api_entry!("nvim__invalidate_glyph_cache",nvim__invalidate_glyph_cache,invalidate_glyphs,()->());
api_entry!("nvim__unpack",nvim__unpack,unpack,(text:String,arena:*mut Arena,err:*mut Error)->Object);
api_entry!("nvim_del_mark",nvim_del_mark,del_mark,(name:String,err:*mut Error)->bool);
api_entry!("nvim_get_mark",nvim_get_mark,get_mark,(name:String,opts:*mut c_void,arena:*mut Arena,err:*mut Error)->Array);
api_entry!("nvim_eval_statusline",nvim_eval_statusline,eval_statusline,(text:String,opts:*const StatuslineOptions,arena:*mut Arena,err:*mut Error)->Dict);
api_entry!("nvim__redraw",nvim__redraw,redraw,(opts:*mut RedrawOptions,err:*mut Error)->());
/// # Safety
/// Retains the Neovim API entry point contract of the retired api/vim.c.
pub unsafe extern "C" fn nvim_set_current_dir(dir: String, err: *mut Error) {
    let mut scratch = [0u8; MAX_PATH_SCRATCH];
    // SAFETY: Caller upholds the Neovim API contract; `scratch` is a valid `MAX_PATH_SCRATCH` buffer.
    unsafe { current_dir(dir, scratch.as_mut_ptr(), err) }
}
/// # Safety
/// Retains the Neovim API entry point contract of the retired api/vim.c.
#[allow(non_snake_case)]
pub unsafe extern "C" fn nvim__complete_set(
    index: i64,
    opts: *const CompleteOptions,
    arena: *mut Arena,
    err: *mut Error,
) -> Dict {
    // Native WinConfig scratch (the C wrapper's stack `WinConfig`); the
    // retirement test asserts sizeof/alignof(WinConfig) fit this storage.
    let mut scratch = [0usize; 128];
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { complete_set(index, opts, arena, err, scratch.as_mut_ptr().cast()) }
}

macro_rules! native_callback {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*))=>{
    /// # Safety
    /// Terminal retains the canonical registered API host and channel lifetime.
    pub unsafe extern "C" fn $name($($arg:$ty),*) { unsafe {$kernel($($arg),*)} }
}}
macro_rules! native_callback_export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*))=>{
    /// # Safety
    /// Terminal retains the canonical registered API host and channel lifetime.
pub unsafe extern "C" fn $name($($arg:$ty),*) { unsafe {$kernel($($arg),*)} }
}}
native_callback!(reovim_api_vim_term_pause_native,term_pause,(pause:bool,ch:*mut c_void));
native_callback_export!(reovim_api_vim_term_write_native,term_write,(bytes:*const u8,size:usize,ch:*mut c_void));
native_callback!(reovim_api_vim_term_resize_native,term_resize,(width:u16,height:u16,ch:*mut c_void));
native_callback!(reovim_api_vim_term_resume_native,term_resume,(ch:*mut c_void));
native_callback!(reovim_api_vim_term_close_native,term_close,(ch:*mut c_void));

#[cfg(test)]
mod vim_api_safe_tests {
    use super::{PasteBeginAction, PasteFinishPlan, PasteStreamState};

    #[test]
    fn paste_stream_state_handles_oneshot_stream_and_cancellation() {
        let mut st = PasteStreamState::new();
        assert_eq!(st.begin_phase(-1), PasteBeginAction::StartStream);
        assert_eq!(
            st.finish_phase(-1, true),
            PasteFinishPlan {
                clear_streamed_paste: true,
                store_start: true,
                store_chunk: true,
                store_end: true,
                result: true,
            }
        );
        assert!(!st.cancelled);

        assert_eq!(st.begin_phase(1), PasteBeginAction::StartStream);
        assert_eq!(
            st.finish_phase(1, true),
            PasteFinishPlan {
                clear_streamed_paste: false,
                store_start: true,
                store_chunk: true,
                store_end: false,
                result: true,
            }
        );
        assert_eq!(st.begin_phase(2), PasteBeginAction::Continue);
        assert_eq!(
            st.finish_phase(2, false),
            PasteFinishPlan {
                clear_streamed_paste: true,
                store_start: false,
                store_chunk: false,
                store_end: true,
                result: false,
            }
        );
        assert!(st.cancelled);
        assert_eq!(st.begin_phase(2), PasteBeginAction::ShortCircuitFalse);
        assert!(st.cancelled);
        assert_eq!(st.begin_phase(3), PasteBeginAction::ShortCircuitFalse);
        assert!(!st.cancelled);
    }

    #[test]
    fn copy_cstr_into_bounded_copies_and_rejects_overflow() {
        let mut buf = [0xAAu8; 8];
        assert!(super::copy_cstr_into_bounded(&mut buf, b"/tmp"));
        assert_eq!(&buf[..5], b"/tmp\0");
        assert!(super::copy_cstr_into_bounded(&mut buf, b""));
        assert_eq!(buf[0], 0);
        assert!(!super::copy_cstr_into_bounded(&mut buf, b"12345678"));
    }

    #[test]
    fn context_type_flag_parser_maps_known_and_rejects_unknown() {
        assert_eq!(super::parse_context_type_flag(b"regs"), Some(1));
        assert_eq!(super::parse_context_type_flag(b"jumps"), Some(2));
        assert_eq!(super::parse_context_type_flag(b"bufs"), Some(4));
        assert_eq!(super::parse_context_type_flag(b"gvars"), Some(8));
        assert_eq!(super::parse_context_type_flag(b"sfuncs"), Some(16));
        assert_eq!(super::parse_context_type_flag(b"funcs"), Some(32));
        assert_eq!(super::parse_context_type_flag(b"unknown"), None);
        assert_eq!(super::parse_context_type_flag(b""), None);
    }

    #[test]
    fn feedkeys_mode_parser_decodes_flags_and_last_remap_wins() {
        let default = super::parse_feedkeys_mode(b"");
        assert!(default.remap);
        assert!(
            !default.insert
                && !default.typed
                && !default.execute
                && !default.dangerous
                && !default.lowlevel
        );

        let full = super::parse_feedkeys_mode(b"ntix!L");
        assert!(!full.remap);
        assert!(full.typed && full.insert && full.execute && full.dangerous && full.lowlevel);

        let overridden = super::parse_feedkeys_mode(b"nm");
        assert!(overridden.remap);
    }

    #[test]
    fn mouse_code_parser_handles_buttons_wheel_move_and_invalid() {
        let codes = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120];
        assert_eq!(super::parse_mouse_code(b"left", b"press", &codes), Some(10));
        assert_eq!(
            super::parse_mouse_code(b"middle", b"drag", &codes),
            Some(120)
        );
        assert_eq!(
            super::parse_mouse_code(b"right", b"release", &codes),
            Some(140)
        );
        assert_eq!(super::parse_mouse_code(b"wheel", b"up", &codes), Some(40));
        assert_eq!(super::parse_mouse_code(b"wheel", b"down", &codes), Some(80));
        assert_eq!(super::parse_mouse_code(b"wheel", b"left", &codes), Some(90));
        assert_eq!(
            super::parse_mouse_code(b"wheel", b"right", &codes),
            Some(100)
        );
        assert_eq!(
            super::parse_mouse_code(b"move", b"anything", &codes),
            Some(70)
        );
        assert_eq!(super::parse_mouse_code(b"wheel", b"press", &codes), None);
        assert_eq!(super::parse_mouse_code(b"left", b"up", &codes), None);
        assert_eq!(super::parse_mouse_code(b"bad", b"press", &codes), None);
        assert_eq!(
            super::format_invalid_modifier_error(b'Z'),
            b"Invalid modifier: Z"
        );
    }

    #[test]
    fn echo_field_validator_enforces_progress_and_conflict_rules() {
        use super::EchoValidationError;
        assert!(super::validate_echo_fields(false, Some(b"echo"), false, None, 0, false).is_ok());
        assert_eq!(
            super::validate_echo_fields(false, Some(b"echo"), true, None, 0, false),
            Err(EchoValidationError::ConflictWithKind(
                b"Conflict: title/source/status/percent/data not allowed with kind='echo'".to_vec()
            ))
        );
        assert_eq!(
            super::validate_echo_fields(false, None, true, None, 0, false),
            Err(EchoValidationError::ConflictWithKind(
                b"Conflict: title/source/status/percent/data not allowed with kind='(null)'"
                    .to_vec()
            ))
        );
        assert_eq!(
            super::validate_echo_fields(true, Some(b"progress"), true, Some(b"bad"), 50, true),
            Err(EchoValidationError::InvalidStatus)
        );
        assert_eq!(
            super::validate_echo_fields(true, Some(b"progress"), true, Some(b"running"), 101, true),
            Err(EchoValidationError::PercentOutOfRange)
        );
        assert_eq!(
            super::validate_echo_fields(true, Some(b"progress"), true, Some(b"running"), 50, false),
            Err(EchoValidationError::MissingSource)
        );
        assert!(
            super::validate_echo_fields(true, Some(b"progress"), true, Some(b"success"), 100, true)
                .is_ok()
        );
    }

    #[test]
    fn redraw_range_and_statusline_defaults() {
        assert_eq!(super::clamp_redraw_range(0, -1, 10), (0, 10));
        assert_eq!(super::clamp_redraw_range(5, 2, 10), (5, 5));
        assert_eq!(super::clamp_redraw_range(20, 30, 10), (10, 10));

        let fold = crate::screen::FoldInfo::from(crate::fold::FoldInfo {
            line: 3,
            level: 2,
            low_level: 1,
            lines: 5,
        });
        assert_eq!(
            (fold.line, fold.level, fold.low_level, fold.lines),
            (3, 2, 1, 5)
        );

        let col = crate::statusline::StatusColumn::default();
        assert!(col.highlights.is_null());
        assert!(col.signs.is_null());
        assert_eq!(col.fold_columns, [0; 9]);
    }
}
