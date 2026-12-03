#![allow(unused_variables)]
//! Editor APIs compose canonical owners; callbacks retain Native ordering and lifetimes.
#![allow(clippy::too_many_arguments)]
pub(crate) const SWAP_FILE: usize = 10672;
pub(crate) const MODELINE: usize = 10576;
use super::{
    converter,
    helpers::{self, Host as HelpersHost},
};
use crate::grid::retired::reovim_grid_host;
use crate::highlight::core::retired::reovim_highlight_core_host;
use crate::script::lua_abi::reovim_lua_runtime_host;
use crate::{
    allocation::{self, Arena},
    command::normal,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    event::{channel, rpc_channel},
    highlight::{self, core as hlcore},
    highlight_group::{self, GroupHost},
    input::{
        buffer, mapping, os,
        register::{self, YankRegister},
        state,
    },
    keycodes::{self, KeyHost},
    screen::{self, ScreenHost},
    upcalls as executor,
    value::{
        self,
        context::{self, Context},
        window::{self, WindowHost},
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
const BUF_HANDLE: usize = 0;
const MODE_CAPACITY: usize = 4;
const UPD_NOT_VALID: i32 = 40;
const BUFFER_ACTION: i32 = 0;
const BUFFER_FIRST: i32 = 1;
const SOURCE_NONE: i32 = 0;
const CD_GLOBAL: i32 = 2;
const WIN_ALLOCATED_GRID: usize = 10320;
const MAX_SCHAR: usize = 32;
const CLEAR_REDRAW: i32 = 50;
const BUF_TERMINAL: usize = 12480;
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

pub type Host = u8;
#[allow(unused)]
pub mod vim_hf {
    use super::*;
    #[inline(always)]
    pub fn helpers() -> *const HelpersHost {
        (&raw const helpers::reovim_api_helpers_host)
    }
    #[inline(always)]
    pub(crate) fn windows() -> *const WindowHost {
        ((&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast::<WindowHost>())
    }
    #[inline(always)]
    pub(crate) fn channels() -> *const channel::Host {
        (&raw const crate::event::channel::retired::reovim_channel_host)
    }
    #[inline(always)]
    pub(crate) fn input() -> *const os::OsHost {
        (&raw const crate::input::os::retired::reovim_os_input_host)
    }
    #[inline(always)]
    pub(crate) fn state() -> *const state::StateHost {
        (&raw const crate::foundations::state_retired::reovim_state_host)
    }
    #[inline(always)]
    pub(crate) fn lua() -> *const executor::RuntimeHost {
        (&raw const reovim_lua_runtime_host)
    }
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
        ((&raw const crate::startup::globals_retired::g_stats).cast::<Stats>())
    }
    #[inline(always)]
    pub(crate) fn arena_alloc_count() -> *const usize {
        ((&raw const crate::startup::globals_retired::arena_alloc_count).cast::<usize>())
    }
    #[inline(always)]
    pub(crate) fn query_parse_count() -> *const u64 {
        ((&raw const crate::startup::globals_retired::tslua_query_parse_count).cast::<u64>())
    }
    #[inline(always)]
    pub(crate) fn highlights() -> *const GroupHost {
        (&raw const crate::highlight_group::retired::reovim_highlight_group_host)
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
    pub(crate) fn keys() -> *const KeyHost {
        (&raw const crate::keycodes::retired::reovim_key_host)
    }
    #[inline(always)]
    pub(crate) fn mapping() -> *const mapping::MappingHost {
        (&raw const crate::input::mapping::retired::reovim_mapping_host)
    }
    #[inline(always)]
    pub(crate) fn buffers() -> *const buffer::BufferHost {
        (&raw const crate::input::buffer::retired::reovim_input_buffer_host)
    }
    #[inline(always)]
    pub(crate) fn highlight_core() -> *const hlcore::Host {
        (&raw const reovim_highlight_core_host)
    }
    #[inline(always)]
    pub(crate) fn screen() -> *const ScreenHost {
        (&raw const crate::screen::retired::reovim_screen_host)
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
        ((&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>())
    }
    #[inline(always)]
    pub(crate) fn input_busy() -> *const i32 {
        ((&raw const crate::startup::globals_retired::vgetc_busy).cast::<i32>())
    }
    #[inline(always)]
    pub(crate) fn normal_busy() -> *mut i32 {
        ((&raw mut crate::startup::globals_retired::ex_normal_busy).cast::<i32>())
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
    pub fn grids() -> *const crate::grid::controller::Host {
        (&raw const reovim_grid_host)
    }
    #[inline(always)]
    pub(crate) fn runtime_flags() -> [i32; 2] {
        ([512, 1])
    }
    #[inline(always)]
    pub(crate) fn ui() -> *const crate::ui::UiHost {
        (&raw const crate::ui::retired::reovim_ui_host)
    }
    #[inline(always)]
    pub(crate) fn marks() -> *const value::marks::MarkHost {
        (&raw const crate::value::marks::retired::reovim_mark_host)
    }
    #[inline(always)]
    pub(crate) fn paste_cancelled() -> *mut bool {
        (&raw mut PASTE_CANCELLED)
    }
    #[inline(always)]
    pub(crate) fn registers() -> *const register::RegisterHost {
        (&raw const crate::input::register::retired::reovim_register_host)
    }
    #[inline(always)]
    pub(crate) fn messages() -> *const crate::message::Host {
        (&raw const reovim_message_core_host)
    }
    #[inline(always)]
    pub(crate) fn no_wait_return() -> *mut i32 {
        ((&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>())
    }
    #[inline(always)]
    pub(crate) fn textlock() -> *mut i32 {
        ((&raw mut crate::startup::globals_retired::textlock).cast::<i32>())
    }
    #[inline(always)]
    pub(crate) fn redraw_bits() -> [u64; 5] {
        ([4, 2, 32, 16, 8])
    }
    #[inline(always)]
    pub(crate) fn command_preview() -> *const bool {
        ((&raw const crate::startup::globals_retired::cmdpreview).cast::<bool>())
    }
    #[inline(always)]
    pub(crate) fn complete_info_bit() -> u64 {
        (2)
    }
    #[inline(always)]
    pub(crate) fn storage() -> *const crate::storage::memline::lifecycle::LifecycleHost {
        ((&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST)
            .cast::<crate::storage::memline::lifecycle::LifecycleHost>())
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
        ((&raw const crate::startup::globals_retired::cmdwin_buf).cast::<*mut c_void>())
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

unsafe fn read<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { p.byte_add(offset).cast::<T>().read() }
}
pub(crate) use crate::script::api_object::{
    append, boolean, cstring, dictionary, integer, put, string,
};
unsafe fn validation(h: &Host, err: *mut Error, message: &[u8]) {
    unsafe { helpers::set_error(&*vim_hf::helpers(), err, 1, message) }
}
unsafe fn invalid_integer(h: &Host, err: *mut Error, name: &'static CStr, n: i64) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            vim_hf::helpers(),
            err,
            name.as_ptr().cast(),
            ptr::null(),
            n,
            false,
        )
    }
}
/// Non-erroring global variable lookup (zero allocations on miss).
///
/// # Safety
/// Runs on the main editor thread; `name` is a live `ApiString` and `arena` is caller-owned.
pub unsafe fn try_get_var(name: String, arena: *mut Arena) -> Option<Object> {
    unsafe {
        let global_dict = (*crate::api::helpers::helpers_hf::evaluator()).global_dict();
        if let Some(obj) = helpers::try_dict_get_value(global_dict, name, arena) {
            return Some(obj);
        }
        // Only try autoload when the name contains `#` (autoload global variable).
        if name.size > 0
            && core::slice::from_raw_parts(name.data, name.size).contains(&b'#')
            && script_autoload(name.data, name.size, false)
            && !crate::ex_eval::reovim_aborting(
                (*crate::api::helpers::helpers_hf::exceptions()).primitive(),
            )
        {
            let global_dict = (*crate::api::helpers::helpers_hf::evaluator()).global_dict();
            return helpers::try_dict_get_value(global_dict, name, arena);
        }
        None
    }
}

unsafe fn get_var(h: &Host, name: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        let mut item = value::reovim_tv_dict_find(
            crate::api::helpers::helpers_hf::values(),
            (*crate::api::helpers::helpers_hf::evaluator()).global_dict(),
            name.data,
            name.size as isize,
        );
        if item.is_null() {
            let found = script_autoload(name.data, name.size, false)
                && !crate::ex_eval::reovim_aborting(
                    (*crate::api::helpers::helpers_hf::exceptions()).primitive(),
                );
            if !found {
                return missing_var(h, name, err);
            }
            // Autoload can replace the dictionary and its entries. Never retain a pre-callback slot.
            item = value::reovim_tv_dict_find(
                crate::api::helpers::helpers_hf::values(),
                (*crate::api::helpers::helpers_hf::evaluator()).global_dict(),
                name.data,
                name.size as isize,
            );
        }
        if item.is_null() {
            return missing_var(h, name, err);
        }
        converter::reovim_api_vim_to_object(
            vim_hf::helpers(),
            ptr::addr_of_mut!((*item).value),
            arena,
            true,
        )
    }
}
unsafe fn missing_var(h: &Host, name: String, err: *mut Error) -> Object {
    unsafe {
        let mut message = b"Key not found: ".to_vec();
        message.extend_from_slice(if name.data.is_null() {
            b"(null)"
        } else {
            helpers::bytes(name.data)
        });
        validation(h, err, &message);
        helpers::nil()
    }
}
unsafe fn set_var(h: &Host, name: String, o: Object, err: *mut Error) {
    unsafe {
        helpers::reovim_api_dict_set_var(
            vim_hf::helpers(),
            (*crate::api::helpers::helpers_hf::evaluator()).global_dict(),
            name,
            o,
            false,
            false,
            ptr::null_mut(),
            err,
        );
    }
}
unsafe fn del_var(h: &Host, name: String, err: *mut Error) {
    unsafe {
        helpers::reovim_api_dict_set_var(
            vim_hf::helpers(),
            (*crate::api::helpers::helpers_hf::evaluator()).global_dict(),
            name,
            helpers::nil(),
            true,
            false,
            ptr::null_mut(),
            err,
        );
    }
}
unsafe fn get_vvar(h: &Host, name: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        helpers::reovim_api_dict_get_value(
            vim_hf::helpers(),
            (*crate::api::helpers::helpers_hf::evaluator()).vim_dict(),
            name,
            arena,
            err,
        )
    }
}
unsafe fn set_vvar(h: &Host, name: String, o: Object, err: *mut Error) {
    unsafe {
        helpers::reovim_api_dict_set_var(
            vim_hf::helpers(),
            (*crate::api::helpers::helpers_hf::evaluator()).vim_dict(),
            name,
            o,
            false,
            false,
            ptr::null_mut(),
            err,
        );
    }
}
unsafe fn list_buffers(h: &Host, arena: *mut Arena) -> Array {
    unsafe {
        let w = &*vim_hf::windows();
        let mut n = 0;
        let mut b = *w.first_buffer();
        while !b.is_null() {
            n += 1;
            b = read(b, crate::value::window::BUFFER_NEXT);
        }
        let mut out = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, n);
        b = *w.first_buffer();
        while !b.is_null() {
            append(
                &mut out,
                Object {
                    kind: 8,
                    data: ApiData {
                        integer: read::<i32>(b, BUF_HANDLE) as i64,
                    },
                },
            );
            b = read(b, crate::value::window::BUFFER_NEXT);
        }
        out
    }
}
unsafe fn first_window(w: &WindowHost, tab: *mut c_void) -> *mut c_void {
    unsafe {
        if tab == *w.current_tab() {
            *w.first_win()
        } else {
            read(tab, crate::value::window::TAB_FIRST)
        }
    }
}
unsafe fn list_windows(h: &Host, arena: *mut Arena) -> Array {
    unsafe {
        let w = &*vim_hf::windows();
        let mut n = 0;
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            let mut win = first_window(w, tab);
            while !win.is_null() {
                n += 1;
                win = read(win, crate::value::window::WIN_NEXT);
            }
            tab = read(tab, crate::value::window::TAB_NEXT);
        }
        let mut out = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, n);
        tab = *w.first_tab();
        while !tab.is_null() {
            let mut win = first_window(w, tab);
            while !win.is_null() {
                append(
                    &mut out,
                    Object {
                        kind: 9,
                        data: ApiData {
                            integer: read::<i32>(win, crate::value::window::WIN_HANDLE) as i64,
                        },
                    },
                );
                win = read(win, crate::value::window::WIN_NEXT);
            }
            tab = read(tab, crate::value::window::TAB_NEXT);
        }
        out
    }
}
unsafe fn list_tabs(h: &Host, arena: *mut Arena) -> Array {
    unsafe {
        let w = &*vim_hf::windows();
        let mut n = 0;
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            n += 1;
            tab = read(tab, crate::value::window::TAB_NEXT);
        }
        let mut out = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, n);
        tab = *w.first_tab();
        while !tab.is_null() {
            append(
                &mut out,
                Object {
                    kind: 10,
                    data: ApiData {
                        integer: read::<i32>(tab, crate::value::window::TAB_HANDLE) as i64,
                    },
                },
            );
            tab = read(tab, crate::value::window::TAB_NEXT);
        }
        out
    }
}
unsafe fn get_current_buffer(h: &Host) -> i32 {
    unsafe { read(*(*vim_hf::windows()).current_buf(), BUF_HANDLE) }
}
unsafe fn get_current_window(h: &Host) -> i32 {
    unsafe {
        read(
            *(*vim_hf::windows()).current_win(),
            crate::value::window::WIN_HANDLE,
        )
    }
}
unsafe fn get_current_tab(h: &Host) -> i32 {
    unsafe {
        read(
            *(*vim_hf::windows()).current_tab(),
            crate::value::window::TAB_HANDLE,
        )
    }
}
unsafe fn get_context(
    h: &Host,
    opts: *const ContextOptions,
    arena: *mut Arena,
    err: *mut Error,
) -> Dict {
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
        for i in 0..types.size {
            let o = *types.items.add(i);
            if o.kind != 4 {
                continue;
            }
            let s = o.data.string;
            if s.data.is_null() {
                helpers::reovim_api_api_err_invalid(
                    vim_hf::helpers(),
                    err,
                    c"type".as_ptr().cast(),
                    s.data,
                    0,
                    true,
                );
                return helpers::empty_dict();
            }
            flags |= match helpers::bytes(s.data) {
                b"regs" => 1,
                b"jumps" => 2,
                b"bufs" => 4,
                b"gvars" => 8,
                b"sfuncs" => 16,
                b"funcs" => 32,
                _ => {
                    helpers::reovim_api_api_err_invalid(
                        vim_hf::helpers(),
                        err,
                        c"type".as_ptr().cast(),
                        s.data,
                        0,
                        true,
                    );
                    return helpers::empty_dict();
                }
            };
        }
        let mut ctx: Context = mem::zeroed();
        context::ctx_save(&mut ctx, flags);
        let out = context::ctx_to_dict(&mut ctx, arena);
        context::ctx_free(&mut ctx);
        out
    }
}
unsafe fn load_context(h: &Host, d: Dict, err: *mut Error) -> Object {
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
unsafe fn get_mode(h: &Host, arena: *mut Arena) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(vim_hf::helpers(), arena, 2);
        let text = allocation::reovim_arena_alloc(
            arena,
            MODE_CAPACITY,
            false,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<u8>();
        state::reovim_get_mode(text, vim_hf::state());
        let blocking = os::reovim_input_blocking(vim_hf::input());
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
    unsafe { state::reovim_get_mode(text.as_mut_ptr(), vim_hf::state()) };
    let len = text.iter().position(|&b| b == 0).unwrap_or(MODE_CAPACITY);
    std::string::String::from_utf8_lossy(&text[..len]).into_owned()
}
unsafe fn api_info(h: &Host, id: u64, arena: *mut Arena) -> Array {
    unsafe {
        let mut out = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, 2);
        assert!(id <= i64::MAX as u64);
        append(&mut out, integer(id as i64));
        append(
            &mut out,
            helpers::reovim_api_api_metadata(vim_hf::helpers()),
        );
        out
    }
}
unsafe fn client_info(
    h: &Host,
    id: u64,
    name: String,
    mut version: Dict,
    type_: String,
    methods: Dict,
    attributes: Dict,
    arena: *mut Arena,
    _err: *mut Error,
) {
    unsafe {
        let has_major = (0..version.size).any(|i| {
            !(*version.items.add(i)).key.data.is_null()
                && helpers::bytes((*version.items.add(i)).key.data) == b"major"
        });
        if !has_major {
            let mut v = helpers::reovim_api_arena_dict(vim_hf::helpers(), arena, version.size + 1);
            if version.size != 0 {
                ptr::copy_nonoverlapping(version.items, v.items, version.size);
            }
            v.size = version.size;
            put(&mut v, c"major", integer(0));
            version = v;
        }
        let mut items: [Pair; 5] = mem::zeroed();
        let mut info = Dict {
            size: 0,
            capacity: 5,
            items: items.as_mut_ptr(),
        };
        put(&mut info, c"name", string(name));
        put(&mut info, c"version", dictionary(version));
        put(&mut info, c"type", string(type_));
        put(&mut info, c"methods", dictionary(methods));
        put(&mut info, c"attributes", dictionary(attributes));
        rpc_channel::reovim_rpc_channel_rpc_set_client_info(
            id,
            helpers::reovim_api_copy_dict(vim_hf::helpers(), info, ptr::null_mut()),
            channel::channel_hf::rpc(),
        );
    }
}
unsafe fn channel_detach(h: &Host, id: u64, detach: bool, err: *mut Error) {
    unsafe {
        let ch = channel::find(id, &*vim_hf::channels());
        if ch.is_null() {
            validation(h, err, helpers::bytes(vim_hf::invalid_channel()));
            return;
        }
        ch.byte_add(channel::DETACH).cast::<bool>().write(detach);
    }
}
unsafe fn channel_info(
    h: &Host,
    id: u64,
    mut chan: i64,
    arena: *mut Arena,
    _err: *mut Error,
) -> Dict {
    unsafe {
        if chan < 0 {
            return helpers::empty_dict();
        }
        // Native internal-call mask includes every internal channel variant.
        if chan == 0 && id & vim_hf::internal_call_mask() == 0 {
            assert!(id <= i64::MAX as u64);
            chan = id as i64;
        }
        channel::reovim_channel_channel_info(chan as u64, arena, vim_hf::channels())
    }
}
unsafe fn list_channels(h: &Host, arena: *mut Arena) -> Array {
    unsafe { channel::reovim_channel_channel_all_info(arena, vim_hf::channels()) }
}
unsafe fn channel_send(h: &Host, chan: i64, data: String, err: *mut Error) {
    unsafe {
        if data.size == 0 {
            return;
        }
        let mut error = ptr::null();
        channel::reovim_channel_channel_send(
            chan as u64,
            data.data,
            data.size,
            false,
            &mut error,
            vim_hf::channels(),
        );
        if !error.is_null() {
            validation(h, err, helpers::bytes(error));
        }
    }
}
unsafe fn identity(h: &Host, o: Object, arena: *mut Arena) -> Object {
    unsafe { helpers::reovim_api_copy_object(vim_hf::helpers(), o, arena) }
}
unsafe fn identity_array(h: &Host, a: Array, arena: *mut Arena) -> Array {
    unsafe { helpers::reovim_api_copy_array(vim_hf::helpers(), a, arena) }
}
unsafe fn identity_dict(h: &Host, d: Dict, arena: *mut Arena) -> Dict {
    unsafe { helpers::reovim_api_copy_dict(vim_hf::helpers(), d, arena) }
}
unsafe fn identity_float(_h: &Host, f: f64) -> f64 {
    f
}
unsafe fn stats(h: &Host, arena: *mut Arena) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(vim_hf::helpers(), arena, 6);
        put(&mut out, c"fsync", integer((*vim_hf::stats()).fsync));
        put(
            &mut out,
            c"log_skip",
            integer((*vim_hf::stats()).log_skip as i64),
        );
        put(
            &mut out,
            c"lua_refcount",
            integer(executor::reovim_lua_ref_count(vim_hf::lua()) as i64),
        );
        put(&mut out, c"redraw", integer((*vim_hf::stats()).redraw));
        put(
            &mut out,
            c"arena_alloc_count",
            integer(*vim_hf::arena_alloc_count() as i64),
        );
        put(
            &mut out,
            c"ts_query_parse_count",
            integer(*vim_hf::query_parse_count() as i64),
        );
        out
    }
}
unsafe fn color(h: &Host, name: String) -> i64 {
    unsafe {
        let mut index = 0;
        highlight_group::reovim_name_to_color(name.data, &mut index, vim_hf::highlights()) as i64
    }
}
unsafe fn color_map(h: &Host, arena: *mut Arena) -> Dict {
    unsafe {
        let mut out =
            helpers::reovim_api_arena_dict(vim_hf::helpers(), arena, highlight_group::COLORS_COUNT);
        for i in 0..highlight_group::COLORS_COUNT {
            let c = &*(*vim_hf::highlights()).colors().add(i);
            if c.name.is_null() {
                break;
            }
            out.items.add(out.size).write(Pair {
                key: cstring(c.name),
                value: integer(c.color as i64),
            });
            out.size += 1;
        }
        out
    }
}
unsafe fn lua_exec(
    h: &Host,
    code: String,
    args: Array,
    arena: *mut Arena,
    err: *mut Error,
) -> Object {
    unsafe { executor::reovim_lua_exec(code, ptr::null(), args, 0, arena, err, vim_hf::lua()) }
}
unsafe fn proc_children(h: &Host, pid: i64, arena: *mut Arena, err: *mut Error) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let mut processes = ptr::null_mut();
        if pid <= 0 || pid > i32::MAX as i64 {
            invalid_integer(h, err, c"pid", pid);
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
                h,
                cstring(c"return vim._os_proc_children(...)".as_ptr().cast()),
                args,
                arena,
                err,
            );
            if o.kind == 5 {
                out = o.data.array;
            } else if (*err).kind == -1 {
                helpers::set_error(
                    &*vim_hf::helpers(),
                    err,
                    0,
                    format!("Failed to get process children. pid={pid} error={rv}").as_bytes(),
                );
            }
        } else {
            out = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, n);
            for i in 0..n {
                append(&mut out, integer(*processes.add(i) as i64));
            }
        }
        allocation::reovim_xfree(
            processes.cast(),
            crate::api::helpers::helpers_hf::allocation(),
        );
        out
    }
}
unsafe fn proc_info(h: &Host, pid: i64, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        if pid <= 0 || pid > i32::MAX as i64 {
            invalid_integer(h, err, c"pid", pid);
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
            h,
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
                &*vim_hf::helpers(),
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
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn $name(h:*const Host,$($arg:$ty),*)->$ret { unsafe {$kernel(&*h,$($arg),*)} }
}}
macro_rules! export_c {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Host layouts and arguments follow the original editor API ownership contract.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn $name(h:*const Host,$($arg:$ty),*)->$ret { unsafe {$kernel(&*h,$($arg),*)} }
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

unsafe fn get_highlight_id(h: &Host, name: String) -> i64 {
    unsafe {
        highlight_group::reovim_syn_check_group(name.data, name.size, vim_hf::highlights()) as i64
    }
}
unsafe fn get_highlight(
    h: &Host,
    ns: i64,
    opts: *const u8,
    arena: *mut Arena,
    err: *mut Error,
) -> Dict {
    unsafe {
        highlight_group::reovim_ns_get_hl_defs(
            ns as i32,
            opts,
            arena.cast(),
            err,
            vim_hf::highlights(),
        )
    }
}
unsafe fn set_highlight(
    h: &Host,
    id: u64,
    ns: i64,
    name: String,
    opts: *mut hlcore::dictionary::KeyHighlight,
    err: *mut Error,
) {
    unsafe {
        let hl =
            highlight_group::reovim_syn_check_group(name.data, name.size, vim_hf::highlights());
        if hl == 0 {
            helpers::reovim_api_api_err_invalid(
                vim_hf::helpers(),
                err,
                c"highlight name".as_ptr().cast(),
                name.data,
                0,
                true,
            );
            return;
        }
        if (*opts).present & vim_hf::hl_url_bit() != 0 {
            validation(h, err, b"Invalid key: 'url'");
            return;
        }
        let mut link = -1;
        let mut base_attrs = highlight::core::empty_attrs();
        let base = if (*opts).present & vim_hf::hl_update_bit() != 0
            && (*opts).update
            && hlcore::namespace::hl_ns_get_attrs(
                ns as i32,
                hl,
                ptr::null_mut(),
                &mut base_attrs,
                &*vim_hf::highlight_core(),
            ) {
            &base_attrs as *const _
        } else {
            ptr::null()
        };
        let attrs = hlcore::dictionary::dict2hlattrs(
            opts,
            true,
            &mut link,
            base,
            err,
            &*vim_hf::highlight_core(),
        );
        if (*err).kind == -1 {
            let saved = helpers::reovim_api_api_set_sctx(vim_hf::helpers(), id);
            hlcore::namespace::ns_hl_def(
                ns as i32,
                hl,
                attrs,
                link,
                opts,
                &*vim_hf::highlight_core(),
            );
            *crate::api::helpers::helpers_hf::script() = saved;
        }
    }
}
unsafe fn get_highlight_ns(h: &Host, opts: *const NamespaceOptions, err: *mut Error) -> i64 {
    unsafe {
        if (*opts).present & vim_hf::ns_win_bit() != 0 {
            let win =
                helpers::reovim_api_find_window_by_handle(vim_hf::helpers(), (*opts).win, err);
            if win.is_null() {
                0
            } else {
                read::<i32>(win, crate::value::window::WIN_NS_HL) as i64
            }
        } else {
            *(*vim_hf::highlight_core()).ns_global() as i64
        }
    }
}
unsafe fn set_highlight_ns(h: &Host, ns: i64, err: *mut Error) {
    unsafe {
        if ns < 0 {
            invalid_integer(h, err, c"namespace", ns);
            return;
        }
        *(*vim_hf::highlight_core()).ns_global().cast_mut() = ns as i32;
        hlcore::namespace::hl_check_ns(&*vim_hf::highlight_core());
        screen::reovim_redraw_all_later(UPD_NOT_VALID, vim_hf::screen());
    }
}
unsafe fn set_highlight_ns_fast(h: &Host, ns: i64, _err: *mut Error) {
    unsafe {
        *(*vim_hf::highlight_core()).ns_fast().cast_mut() = ns as i32;
        hlcore::namespace::hl_check_ns(&*vim_hf::highlight_core());
    }
}
unsafe fn feedkeys(h: &Host, keys: String, mode: String, escape: bool) {
    unsafe {
        let (mut remap, mut insert, mut typed, mut execute, mut dangerous, mut lowlevel) =
            (true, false, false, false, false, false);
        // Mode is length-delimited; key insertion deliberately retains Native C-string semantics.
        for i in 0..mode.size {
            match *mode.data.add(i) {
                b'n' => remap = false,
                b'm' => remap = true,
                b't' => typed = true,
                b'i' => insert = true,
                b'x' => execute = true,
                b'!' => dangerous = true,
                b'L' => lowlevel = true,
                _ => (),
            }
        }
        if keys.size == 0 && !execute {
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
        if lowlevel {
            os::reovim_input_enqueue_raw(escaped, helpers::bytes(escaped).len(), vim_hf::input());
        } else {
            buffer::reovim_ins_typebuf(
                escaped,
                vim_hf::remap()[usize::from(!remap)],
                if insert {
                    0
                } else {
                    (*crate::input::buffer::buffer_hf::type_buffer()).length
                },
                !typed,
                false,
                vim_hf::buffers(),
            );
            if *vim_hf::input_busy() != 0 {
                *crate::input::buffer::buffer_hf::filled() = true;
            }
        }
        if escape {
            allocation::reovim_xfree(
                escaped.cast(),
                crate::api::helpers::helpers_hf::allocation(),
            );
        }
        if execute {
            let scroll = crate::input::buffer::buffer_hf::message_scroll();
            let saved = *scroll;
            *scroll = 0;
            if !dangerous {
                *vim_hf::normal_busy() += 1;
            }
            normal::reovim_execute_normal(true, lowlevel);
            if !dangerous {
                *vim_hf::normal_busy() -= 1;
            }
            *scroll |= saved;
        }
    }
}
unsafe fn input(h: &Host, id: u64, keys: String) -> i64 {
    unsafe {
        crate::key_trace::on_enqueue();
        crate::api::ui::may_trigger_vim_suspend_resume(false);
        os::reovim_input_enqueue(id, keys, vim_hf::input()) as i64
    }
}
unsafe fn input_mouse(
    h: &Host,
    button: String,
    action: String,
    modifier: String,
    grid: i64,
    row: i64,
    col: i64,
    err: *mut Error,
) {
    unsafe {
        crate::api::ui::may_trigger_vim_suspend_resume(false);
        if button.data.is_null() || action.data.is_null() {
            validation(h, err, b"invalid button or action");
            return;
        }
        let mut code = match helpers::bytes(button.data) {
            b"left" => vim_hf::mouse_codes()[0],
            b"middle" => vim_hf::mouse_codes()[1],
            b"right" => vim_hf::mouse_codes()[2],
            b"wheel" => vim_hf::mouse_codes()[3],
            b"x1" => vim_hf::mouse_codes()[4],
            b"x2" => vim_hf::mouse_codes()[5],
            b"move" => vim_hf::mouse_codes()[6],
            _ => {
                validation(h, err, b"invalid button or action");
                return;
            }
        };
        if code == vim_hf::mouse_codes()[3] {
            code = match helpers::bytes(action.data) {
                b"down" => vim_hf::mouse_codes()[7],
                b"up" => code,
                b"left" => vim_hf::mouse_codes()[8],
                b"right" => vim_hf::mouse_codes()[9],
                _ => {
                    validation(h, err, b"invalid button or action");
                    return;
                }
            };
        } else if code != vim_hf::mouse_codes()[6] {
            code += match helpers::bytes(action.data) {
                b"press" => 0,
                b"drag" => vim_hf::mouse_codes()[10] - vim_hf::mouse_codes()[0],
                b"release" => vim_hf::mouse_codes()[11] - vim_hf::mouse_codes()[0],
                _ => {
                    validation(h, err, b"invalid button or action");
                    return;
                }
            };
        }
        let mut modmask = 0;
        for i in 0..modifier.size {
            let b = *modifier.data.add(i);
            if b == b'-' {
                continue;
            }
            // Native char is signed on the supported platforms.
            let m = keycodes::reovim_name_to_mod_mask(b as i8 as i32, vim_hf::keys());
            if m == 0 {
                let message = [b"Invalid modifier: ".as_slice(), &[b]].concat();
                // A NUL formatted by %c terminates the resulting C error string.
                validation(h, err, &message);
                return;
            }
            modmask |= m;
        }
        os::reovim_input_enqueue_mouse(
            code,
            modmask as u8,
            grid as i32,
            row as i32,
            col as i32,
            vim_hf::input(),
        );
    }
}
unsafe fn replace_termcodes(
    h: &Host,
    text: String,
    from_part: bool,
    do_lt: bool,
    special: bool,
) -> String {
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
            vim_hf::keys(),
        );
        cstring(result)
    }
}
unsafe fn get_keymap(h: &Host, mode: String, arena: *mut Arena) -> Array {
    unsafe { mapping::reovim_keymap_array(mode, ptr::null_mut(), arena.cast(), vim_hf::mapping()) }
}
unsafe fn set_keymap(
    h: &Host,
    id: u64,
    mode: String,
    lhs: String,
    rhs: String,
    opts: *mut mapping::KeymapOptions,
    err: *mut Error,
) {
    unsafe {
        mapping::reovim_modify_keymap(id, -1, false, mode, lhs, rhs, opts, err, vim_hf::mapping());
    }
}
unsafe fn del_keymap(h: &Host, id: u64, mode: String, lhs: String, err: *mut Error) {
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
            vim_hf::mapping(),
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

unsafe fn strwidth(h: &Host, text: String, err: *mut Error) -> i64 {
    unsafe {
        if text.size > i32::MAX as usize {
            helpers::reovim_api_api_err_invalid(
                vim_hf::helpers(),
                err,
                c"text length".as_ptr().cast(),
                c"(too long)".as_ptr().cast(),
                0,
                true,
            );
            return 0;
        }
        let g = &*vim_hf::grids();
        let o = &*g.options();
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            text.data,
            0,
            false,
            &widths,
            o.unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        ) as i64
    }
}
unsafe fn set_current_buffer(h: &Host, id: i32, err: *mut Error) {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(vim_hf::helpers(), id, err);
        if b.is_null() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
        window::reovim_do_buffer_ext(
            BUFFER_ACTION,
            BUFFER_FIRST,
            1,
            read(b, crate::value::window::BUF_NUMBER),
            0,
            vim_hf::windows(),
        );
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
    }
}
unsafe fn set_current_window(h: &Host, id: i32, err: *mut Error) {
    unsafe {
        let win = helpers::reovim_api_find_window_by_handle(vim_hf::helpers(), id, err);
        if win.is_null() || win == *(*vim_hf::windows()).current_win() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
        if read::<*mut c_void>(win, crate::value::window::WIN_BUFFER)
            != *(*vim_hf::windows()).current_buf()
        {
            // This is the existing input owner service, not the original API body.
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        }
        let tab = window::reovim_win_find_tabpage(win, vim_hf::windows());
        window::reovim_goto_tabpage_win(tab, win, vim_hf::windows());
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
    }
}
unsafe fn set_current_tab(h: &Host, id: i32, err: *mut Error) {
    unsafe {
        let tab = helpers::reovim_api_find_tab_by_handle(vim_hf::helpers(), id, err);
        if tab.is_null() || tab == *(*vim_hf::windows()).current_tab() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
        window::reovim_goto_tabpage_tp(tab, true, true, vim_hf::windows());
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
    }
}
unsafe fn current_line(h: &Host) -> (i32, i64) {
    unsafe {
        (
            get_current_buffer(h),
            read::<crate::value::mbyte::Position>(
                *(*vim_hf::windows()).current_win(),
                (*vim_hf::windows()).win_cursor(),
            )
            .line as i64
                - 1,
        )
    }
}
unsafe fn get_current_line(h: &Host, arena: *mut Arena, err: *mut Error) -> String {
    unsafe {
        let (b, l) = current_line(h);
        super::buffer::reovim_api_buffer_legacy_get_line(b, l, arena, err)
    }
}
unsafe fn set_current_line(h: &Host, line: String, arena: *mut Arena, err: *mut Error) {
    unsafe {
        let (b, l) = current_line(h);
        super::buffer::reovim_api_buffer_legacy_set_line(b, l, line, arena, err)
    }
}
unsafe fn del_current_line(h: &Host, arena: *mut Arena, err: *mut Error) {
    unsafe {
        let (b, l) = current_line(h);
        super::buffer::reovim_api_buffer_legacy_del_line(b, l, arena, err)
    }
}
#[repr(C)]
pub struct RuntimeCookie {
    pub builder: helpers::Builder,
    pub arena: *mut Arena,
}
struct RuntimeCall {
    cookie: RuntimeCookie,
    helpers: *const HelpersHost,
}
unsafe fn runtime_callback(
    helpers: *const HelpersHost,
    n: i32,
    names: *mut *mut u8,
    all: bool,
    data: *mut c_void,
) -> bool {
    unsafe {
        let cookie = &mut *data.cast::<RuntimeCookie>();
        let b = &mut cookie.builder;
        for i in 0..n {
            if b.array.size == b.array.capacity {
                // Match the Native small-vector growth, retaining its inline sixteen slots.
                let capacity = b.array.capacity * 2;
                let inline = ptr::addr_of_mut!(b.initial).cast::<Object>();
                b.array.items = if b.array.items == inline {
                    let items = allocation::reovim_xmalloc(
                        capacity * mem::size_of::<Object>(),
                        crate::api::helpers::helpers_hf::allocation(),
                    )
                    .cast();
                    ptr::copy_nonoverlapping(inline, items, b.array.size);
                    items
                } else {
                    allocation::reovim_xrealloc(
                        b.array.items.cast(),
                        capacity * mem::size_of::<Object>(),
                        crate::api::helpers::helpers_hf::allocation(),
                    )
                    .cast()
                };
                b.array.capacity = capacity;
            }
            let name = cstring(*names.add(i as usize));
            append(
                &mut b.array,
                string(helpers::reovim_api_arena_string(
                    helpers,
                    cookie.arena,
                    name,
                )),
            );
            if !all {
                return true;
            }
        }
        n > 0
    }
}
unsafe extern "C" fn find_runtime_callback(
    n: i32,
    names: *mut *mut u8,
    all: bool,
    data: *mut c_void,
) -> bool {
    unsafe {
        let call = &mut *data.cast::<RuntimeCall>();
        runtime_callback(
            call.helpers,
            n,
            names,
            all,
            ptr::addr_of_mut!(call.cookie).cast(),
        )
    }
}
unsafe fn native_runtime_callback(
    h: &Host,
    n: i32,
    names: *mut *mut u8,
    all: bool,
    data: *mut c_void,
) -> bool {
    unsafe { runtime_callback(vim_hf::helpers(), n, names, all, data) }
}
unsafe fn runtime_file(
    h: &Host,
    name: String,
    all: bool,
    arena: *mut Arena,
    err: *mut Error,
) -> Array {
    unsafe {
        let mut call = RuntimeCall {
            cookie: RuntimeCookie {
                arena,
                builder: mem::zeroed(),
            },
            helpers: vim_hf::helpers(),
        };
        call.cookie.builder.array.capacity = 16;
        call.cookie.builder.array.items = call.cookie.builder.initial.as_mut_ptr();
        let flags = vim_hf::runtime_flags()[0] | if all { vim_hf::runtime_flags()[1] } else { 0 };
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
        crate::runtime::reovim_do_in_runtimepath(
            if name.size == 0 {
                c"".as_ptr().cast_mut().cast()
            } else {
                name.data
            },
            flags,
            find_runtime_callback,
            ptr::addr_of_mut!(call).cast(),
        );
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
        helpers::reovim_api_arena_take_arraybuilder(
            vim_hf::helpers(),
            arena,
            &mut call.cookie.builder,
        )
    }
}
unsafe fn runtime_paths(h: &Host, arena: *mut Arena, err: *mut Error) -> Array {
    unsafe { runtime_file(h, helpers::empty_string(), true, arena, err) }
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
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
        crate::runtime::reovim_do_in_runtimepath(
            c"".as_ptr().cast_mut().cast(),
            flags,
            callback,
            ctx,
        );
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
    }
}
unsafe fn runtime_inspect(_: &Host, arena: *mut Arena) -> Array {
    unsafe { crate::runtime::named::reovim_runtime_inspect(arena) }
}
unsafe fn lib_dir(_: &Host) -> String {
    unsafe { cstring(crate::runtime::reovim_get_lib_dir()) }
}
unsafe fn runtime_named(
    h: &Host,
    patterns: Array,
    all: bool,
    opts: *const RuntimeOptions,
    arena: *mut Arena,
    err: *mut Error,
) -> Array {
    unsafe {
        if (*opts).do_source && !executor::reovim_lua_deferred_safe(vim_hf::lua()) {
            validation(h, err, b"'do_source' used in fast callback");
            return helpers::empty_array();
        }
        let out =
            crate::runtime::named::reovim_runtime_get_named((*opts).is_lua, patterns, all, arena);
        if (*opts).do_source {
            for i in 0..out.size {
                do_source_const(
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
unsafe fn current_dir(h: &Host, dir: String, scratch: *mut u8, err: *mut Error) {
    unsafe {
        if dir.size >= MAX_PATH_SCRATCH {
            helpers::reovim_api_api_err_invalid(
                vim_hf::helpers(),
                err,
                c"directory name".as_ptr().cast(),
                c"(too long)".as_ptr().cast(),
                0,
                true,
            );
            return;
        }
        // The public Native wrapper supplies MAXPATHL stack scratch.
        let p = scratch;
        if dir.size != 0 {
            ptr::copy_nonoverlapping(dir.data, p, dir.size);
        }
        *p.add(dir.size) = 0;
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
        crate::command::directories::reovim_cmd_change_directory(p, CD_GLOBAL);
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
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

unsafe fn list_uis(h: &Host, arena: *mut Arena) -> Array {
    unsafe { crate::ui::reovim_ui_array(arena.cast(), vim_hf::ui()) }
}
unsafe fn select_popup(
    _h: &Host,
    item: i64,
    insert: bool,
    finish: bool,
    _opts: *mut c_void,
    _err: *mut Error,
) {
    unsafe {
        crate::popupmenu::reovim_pum_ext_select_item(item as i32, insert || finish, finish);
    }
}
unsafe fn inspect_cell(
    h: &Host,
    grid: i64,
    row: i64,
    col: i64,
    arena: *mut Arena,
    err: *mut Error,
) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let mut g = (*vim_hf::grids()).default();
        let pum_grid =
            (&raw mut crate::startup::globals_retired::pum_grid).cast::<crate::compositor::Grid>();
        if grid == (*pum_grid).handle as i64 {
            g = pum_grid;
        } else if grid > 1 {
            let win = crate::grid::controller::abi::reovim_grid_get_win_by_grid_handle(
                grid as i32,
                vim_hf::grids(),
            );
            if win.is_null() {
                invalid_integer(h, err, c"grid handle", grid);
                return out;
            }
            g = win.byte_add(WIN_ALLOCATED_GRID).cast();
            if (*g).chars.is_null() {
                invalid_integer(h, err, c"grid handle", grid);
                return out;
            }
        }
        if row < 0 || row >= (*g).rows as i64 || col < 0 || col >= (*g).cols as i64 {
            return out;
        }
        out = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, 3);
        let off = *(*g).line_offset.add(row as usize) + col as usize;
        let text = allocation::reovim_arena_alloc(
            arena,
            MAX_SCHAR,
            false,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<u8>();
        crate::grid::controller::abi::reovim_grid_schar_get(
            text,
            *(*g).chars.add(off),
            vim_hf::grids(),
        );
        append(&mut out, string(cstring(text)));
        let attr = *(*g).attrs.add(off);
        append(
            &mut out,
            dictionary(hlcore::abi::reovim_hlcore_hl_get_attr_by_id(
                attr as i64,
                true,
                arena,
                err,
                vim_hf::highlight_core(),
            )),
        );
        if !hlcore::highlight_use_hlstate(&*vim_hf::highlight_core()) {
            append(
                &mut out,
                Object {
                    kind: 5,
                    data: ApiData {
                        array: hlcore::abi::reovim_hlcore_hl_inspect(
                            attr,
                            arena,
                            vim_hf::highlight_core(),
                        ),
                    },
                },
            );
        }
        out
    }
}
unsafe fn screenshot(_h: &Host, path: String) {
    unsafe {
        ui_call_screenshot(path);
    }
}
unsafe fn invalidate_glyphs(h: &Host) {
    unsafe {
        crate::grid::controller::abi::reovim_grid_schar_cache_clear(vim_hf::grids());
        *(*vim_hf::screen()).must_redraw() = CLEAR_REDRAW;
    }
}
unsafe fn unpack(_h: &Host, text: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        crate::event::unpacker::reovim_unpack(
            text.data,
            text.size,
            arena,
            err,
            crate::api::helpers::helpers_hf::unpacker(),
        )
    }
}
unsafe fn valid_mark(h: &Host, name: String, err: *mut Error) -> bool {
    unsafe {
        let reason = if name.size != 1 {
            Some(c"mark name (must be a single char)")
        } else if !(*name.data).is_ascii_uppercase() && !(*name.data).is_ascii_digit() {
            Some(c"mark name (must be file/uppercase)")
        } else {
            None
        };
        if let Some(reason) = reason {
            helpers::reovim_api_api_err_invalid(
                vim_hf::helpers(),
                err,
                reason.as_ptr().cast(),
                name.data,
                0,
                true,
            );
            false
        } else {
            true
        }
    }
}
unsafe fn del_mark(h: &Host, name: String, err: *mut Error) -> bool {
    unsafe {
        valid_mark(h, name, err)
            && helpers::reovim_api_set_mark(vim_hf::helpers(), ptr::null_mut(), name, 0, 0, err)
    }
}
unsafe fn get_mark(
    h: &Host,
    name: String,
    _opts: *mut c_void,
    arena: *mut Arena,
    err: *mut Error,
) -> Array {
    unsafe {
        if !valid_mark(h, name, err) {
            return helpers::empty_array();
        }
        let m = value::marks::reovim_mark_get_global(false, *name.data as i32, vim_hf::marks());
        let pos = (*m).mark.position;
        let mut allocated = (*m).mark.number != 0;
        let mut number = (*m).mark.number;
        let mut filename = if allocated {
            window::reovim_buflist_nr2name(number, 1, 1, vim_hf::windows())
        } else {
            (*m).name
        };
        let (row, col) = if filename.is_null() || pos.line <= 0 {
            if allocated {
                allocation::reovim_xfree(
                    filename.cast(),
                    crate::api::helpers::helpers_hf::allocation(),
                );
                allocated = false;
            }
            filename = c"".as_ptr().cast_mut().cast();
            number = 0;
            (0, 0)
        } else {
            (pos.line as i64, pos.col as i64)
        };
        let mut out = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, 4);
        append(&mut out, integer(row));
        append(&mut out, integer(col));
        append(&mut out, integer(number as i64));
        append(
            &mut out,
            string(helpers::reovim_api_arena_string(
                vim_hf::helpers(),
                arena,
                cstring(filename),
            )),
        );
        if allocated {
            allocation::reovim_xfree(
                filename.cast(),
                crate::api::helpers::helpers_hf::allocation(),
            );
        }
        out
    }
}
unsafe fn paste(
    h: &Host,
    id: u64,
    data: String,
    crlf: bool,
    phase: i64,
    arena: *mut Arena,
    err: *mut Error,
) -> bool {
    unsafe {
        if !(-1..=3).contains(&phase) {
            invalid_integer(h, err, c"phase", phase);
            return false;
        }
        if phase == -1 || phase == 1 {
            *vim_hf::paste_cancelled() = false;
            let term = read::<*mut c_void>(*(*vim_hf::windows()).current_buf(), BUF_TERMINAL);
            if !term.is_null() {
                crate::terminal::retired::c_terminal_set_streamed_paste(term, true);
            }
        } else if *vim_hf::paste_cancelled() {
            let result = !*vim_hf::paste_cancelled();
            if phase == 3 {
                *vim_hf::paste_cancelled() = false;
            }
            return result;
        }
        let lines = helpers::reovim_api_string_to_array(vim_hf::helpers(), data, crlf, arena);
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
            vim_hf::lua(),
        );
        let accepted = !(rv.kind == 1 && !rv.data.boolean);
        if (*err).kind != -1 || !accepted {
            *vim_hf::paste_cancelled() = true;
        }
        // vim.paste can change or wipe the current buffer; reread its terminal after the callback.
        let term = read::<*mut c_void>(*(*vim_hf::windows()).current_buf(), BUF_TERMINAL);
        if (phase == -1 || phase == 3 || *vim_hf::paste_cancelled()) && !term.is_null() {
            crate::terminal::retired::c_terminal_set_streamed_paste(term, false);
        }
        if !*vim_hf::paste_cancelled() && (phase == -1 || phase == 1) {
            buffer::reovim_paste_store(id, 0, helpers::empty_string(), crlf, vim_hf::buffers());
        }
        if !*vim_hf::paste_cancelled() {
            buffer::reovim_paste_store(id, -1, data, crlf, vim_hf::buffers());
        }
        if phase == 3 || phase == if *vim_hf::paste_cancelled() { 2 } else { -1 } {
            buffer::reovim_paste_store(id, 1, helpers::empty_string(), crlf, vim_hf::buffers());
        }
        let result = !*vim_hf::paste_cancelled();
        if phase == -1 || phase == 3 {
            *vim_hf::paste_cancelled() = false;
        }
        result
    }
}
unsafe fn put_text(
    h: &Host,
    lines: Array,
    type_: String,
    after: bool,
    follow: bool,
    arena: *mut Arena,
    err: *mut Error,
) {
    unsafe {
        let mut reg: YankRegister = mem::zeroed();
        if !register::reovim_prepare_yankreg_from_object(
            &mut reg,
            type_,
            lines.size,
            vim_hf::registers(),
        ) {
            helpers::reovim_api_api_err_invalid(
                vim_hf::helpers(),
                err,
                c"type".as_ptr().cast(),
                type_.data,
                0,
                true,
            );
            return;
        }
        if lines.size == 0 {
            return;
        }
        reg.lines = allocation::reovim_arena_alloc(
            arena,
            lines.size * mem::size_of::<String>(),
            true,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast();
        reg.count = lines.size;
        for i in 0..lines.size {
            let o = *lines.items.add(i);
            if o.kind != 4 {
                helpers::reovim_api_api_err_exp(
                    vim_hf::helpers(),
                    err,
                    c"line".as_ptr().cast(),
                    helpers::reovim_api_api_typename(4),
                    helpers::reovim_api_api_typename(o.kind),
                );
                return;
            }
            let line = helpers::reovim_api_copy_string(vim_hf::helpers(), o.data.string, arena);
            crate::text::reovim_text_memsub(line.data, 0, b'\n' as _, line.size);
            reg.lines.add(i).write(line);
        }
        register::reovim_finish_yankreg_from_object(&mut reg, false, vim_hf::registers());
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
        let visual = *(*vim_hf::windows()).visual_active();
        let silent = (*crate::input::input_hf::messages()).silent();
        *silent += 1;
        register::put::reovim_do_put(
            0,
            &mut reg,
            if after { 1 } else { -1 },
            1,
            if follow { PUT_END } else { 0 },
            crate::input::register::reg_hf::put_host(),
        );
        *silent -= 1;
        *(*vim_hf::windows()).visual_active() = visual;
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
    }
}
export!(reovim_api_vim_list_uis,list_uis,(arena:*mut Arena)->Array);
export!(reovim_api_vim_select_popupmenu_item,select_popup,(item:i64,insert:bool,finish:bool,opts:*mut c_void,err:*mut Error)->());
export!(reovim_api_vim_inspect_cell,inspect_cell,(grid:i64,row:i64,col:i64,arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_screenshot,screenshot,(path:String)->());
export!(reovim_api_vim_invalidate_glyph_cache,invalidate_glyphs,()->());
export!(reovim_api_vim_unpack,unpack,(text:String,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_vim_del_mark,del_mark,(name:String,err:*mut Error)->bool);
export!(reovim_api_vim_get_mark,get_mark,(name:String,opts:*mut c_void,arena:*mut Arena,err:*mut Error)->Array);
export!(reovim_api_vim_paste,paste,(id:u64,data:String,crlf:bool,phase:i64,arena:*mut Arena,err:*mut Error)->bool);
export!(reovim_api_vim_put,put_text,(lines:Array,type_:String,after:bool,follow:bool,arena:*mut Arena,err:*mut Error)->());

unsafe fn term_pause(_h: &Host, _pause: bool, _data: *mut c_void) {}
unsafe fn term_resize(_h: &Host, _width: u16, _height: u16, _data: *mut c_void) {}
unsafe fn term_resume(_h: &Host, _data: *mut c_void) {}
unsafe fn term_write(h: &Host, bytes: *const u8, size: usize, ch: *mut c_void) {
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
            vim_hf::lua(),
        );
        *vim_hf::textlock() -= 1;
    }
}
unsafe fn term_close(h: &Host, ch: *mut c_void) {
    unsafe {
        channel::retired::terminal_destroy(ch.byte_add(channel::TERM).cast());
        executor::reovim_lua_free_ref(read(ch, channel::INTERNAL_CB), vim_hf::lua());
        ch.byte_add(channel::INTERNAL_CB)
            .cast::<i32>()
            .write(channel::NO_REF);
        channel::reovim_channel_channel_decref(ch, vim_hf::channels());
    }
}
unsafe fn echo_valid(
    h: &Host,
    opts: &EchoOptions,
    kind: *const u8,
    progress: bool,
    err: *mut Error,
) -> bool {
    unsafe {
        if !progress
            && (opts.status.size != 0
                || opts.title.size != 0
                || opts.percent != 0
                || opts.data.size != 0
                || opts.source.size != 0)
        {
            let mut message =
                b"Conflict: title/source/status/percent/data not allowed with kind='".to_vec();
            message.extend_from_slice(if kind.is_null() {
                b"(null)"
            } else {
                helpers::bytes(kind)
            });
            message.push(b'\'');
            validation(h, err, &message);
            return false;
        }
        if progress
            && (opts.status.data.is_null()
                || !matches!(
                    helpers::bytes(opts.status.data),
                    b"success" | b"failed" | b"running" | b"cancel"
                ))
        {
            helpers::reovim_api_api_err_exp(
                vim_hf::helpers(),
                err,
                c"status".as_ptr().cast(),
                c"success|failed|running|cancel".as_ptr().cast(),
                opts.status.data,
            );
            return false;
        }
        if progress && !(0..=100).contains(&opts.percent) {
            helpers::reovim_api_api_err_invalid(
                vim_hf::helpers(),
                err,
                c"percent".as_ptr().cast(),
                c"out of range".as_ptr().cast(),
                0,
                false,
            );
            return false;
        }
        if progress && opts.source.size == 0 {
            helpers::reovim_api_api_err_required(
                vim_hf::helpers(),
                err,
                c"opts.source".as_ptr().cast(),
            );
            return false;
        }
        if opts.id.kind == 2
            && !crate::message::reovim_msg_id_exists(opts.id.data.integer, vim_hf::messages())
        {
            validation(
                h,
                err,
                format!("Invalid 'id': {}", opts.id.data.integer).as_bytes(),
            );
            return false;
        }
        true
    }
}
unsafe fn echo(
    h: &Host,
    chunks: Array,
    history: bool,
    opts: *const EchoOptions,
    err: *mut Error,
) -> Object {
    unsafe {
        let opts = &*opts;
        let parsed = helpers::reovim_api_parse_hl_msg(vim_hf::helpers(), chunks, opts.err, err);
        let message = crate::message::Highlighted {
            size: parsed.size,
            capacity: parsed.capacity,
            items: parsed.items.cast(),
        };
        let mut id = integer(-1);
        if (*err).kind != -1 {
            crate::message::reovim_hl_msg_free(message, vim_hf::messages());
            return id;
        }
        let mut kind = opts.kind.data.cast_const();
        if opts.verbose {
            crate::message::reovim_verbose_enter(vim_hf::messages());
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
        if !echo_valid(h, opts, kind, progress, err) {
            crate::message::reovim_hl_msg_free(message, vim_hf::messages());
            return id;
        }
        let m = &*vim_hf::messages();
        let mut data = crate::message::MessageData {
            title: opts.title,
            status: opts.status,
            percent: opts.percent,
            data: opts.data,
            source: opts.source,
        };
        let (saved_wait, saved_lines, saved_any) =
            (*m.wait_return(), *m.lines_left(), *m.did_any());
        let mut needs_clear = !history;
        if opts.truncate {
            *vim_hf::no_wait_return() += 1;
            *m.lines_left() = 0;
            *m.did_any() = true;
            *m.no_more().cast_mut() = true;
        }
        id = crate::message::reovim_msg_multihl(
            opts.id,
            message,
            kind,
            history,
            opts.err,
            &mut data,
            &mut needs_clear,
            vim_hf::messages(),
        );
        if opts.truncate {
            *m.no_more().cast_mut() = false;
            *m.did_any() = saved_any;
            *m.lines_left() = saved_lines;
            *vim_hf::no_wait_return() -= 1;
            *m.wait_return() = saved_wait;
        }
        if opts.verbose {
            crate::message::reovim_verbose_leave(vim_hf::messages());
            crate::message::reovim_verbose_stop(vim_hf::messages());
        }
        if progress {
            crate::message::reovim_do_autocmd_progress(id, message, &mut data, vim_hf::messages());
        }
        if needs_clear {
            crate::message::reovim_hl_msg_free(message, vim_hf::messages());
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

unsafe fn redraw_status(h: &Host, win: *mut c_void, opts: *mut RedrawOptions, flush: *mut bool) {
    unsafe {
        if (*opts).statuscolumn
            && *read::<*const u8>(win, crate::value::window::WIN_STATUSCOLUMN) != 0
        {
            win.byte_add(crate::screen::WIN_NRWIDTH_LINE_COUNT)
                .cast::<i32>()
                .write(0);
            (*vim_hf::screen()).changed_window(win);
        }
        let view = win
            .byte_add(crate::value::window::WIN_GRIDVIEW)
            .cast::<crate::grid::controller::View>();
        let row = (*view).row;
        crate::grid::controller::abi::reovim_grid_win_grid_alloc(win, vim_hf::grids());
        if read::<i32>(win, crate::value::window::WIN_LINES_VALID) == 0 || (*view).row != row {
            *flush = true;
        }
        if (*opts).statusline || (*opts).winbar {
            if *flush {
                win.byte_add(crate::value::window::WIN_REDR_STATUS)
                    .cast::<bool>()
                    .write(true);
            } else {
                hlcore::namespace::win_check_ns_hl(win, &*vim_hf::highlight_core());
                if (*opts).winbar {
                    crate::statusline::reovim_win_redr_winbar(win, (*vim_hf::screen()).status());
                }
                if (*opts).statusline {
                    crate::statusline::reovim_win_redr_status(win, (*vim_hf::screen()).status());
                }
                hlcore::namespace::win_check_ns_hl(ptr::null_mut(), &*vim_hf::highlight_core());
            }
        }
    }
}
unsafe fn redraw(h: &Host, opts: *mut RedrawOptions, err: *mut Error) {
    unsafe {
        let w = &*vim_hf::windows();
        let s = &*vim_hf::screen();
        let present = (*opts).present;
        let mut win = ptr::null_mut();
        let mut buf = ptr::null_mut();
        if present & vim_hf::redraw_bits()[0] != 0 {
            win = helpers::reovim_api_find_window_by_handle(vim_hf::helpers(), (*opts).win, err);
            if (*err).kind != -1 {
                return;
            }
        }
        if present & vim_hf::redraw_bits()[1] != 0 {
            if !win.is_null() {
                validation(h, err, b"cannot use both 'buf' and 'win'");
                return;
            }
            buf = helpers::reovim_api_find_buffer_by_handle(vim_hf::helpers(), (*opts).buf, err);
            if (*err).kind != -1 {
                return;
            }
        }
        if present.count_ones() <= u32::from(!win.is_null()) + u32::from(!buf.is_null()) {
            validation(h, err, b"at least one action required");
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
                screen::reovim_redraw_later(win, kind, vim_hf::screen());
            } else if !buf.is_null() {
                screen::reovim_redraw_buf_later(buf, kind, vim_hf::screen());
            } else {
                screen::reovim_redraw_all_later(kind, vim_hf::screen());
            }
        }
        if has_range {
            let range = (*opts).range;
            if range.size != 2
                || (*range.items).kind != 2
                || (*range.items.add(1)).kind != 2
                || (*range.items).data.integer < 0
                || (*range.items.add(1)).data.integer < -1
            {
                validation(h, err, b"Invalid 'range': Expected 2-tuple of Integers");
                return;
            }
            let begin_raw = (*range.items).data.integer;
            let end_raw = (*range.items.add(1)).data.integer;
            let rbuf = if !win.is_null() {
                read(win, crate::value::window::WIN_BUFFER)
            } else if !buf.is_null() {
                buf
            } else {
                *w.current_buf()
            };
            let count = read::<i32>(rbuf, crate::value::window::BUF_LINES);
            let begin = begin_raw.min(count as i64) as i32;
            let end = if end_raw == -1 {
                count
            } else {
                end_raw.max(begin as i64).min(count as i64) as i32
            };
            if begin < end {
                screen::reovim_redraw_buf_range_later(rbuf, 1 + begin, end, vim_hf::screen());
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
            if *s.redraw_tabline()
                && read::<i32>(*w.first_win(), crate::value::window::WIN_LINES_VALID) == 0
            {
                (*opts).flush = true;
            } else {
                crate::statusline::reovim_draw_tabline(s.status());
            }
            flush_ui = true;
        }
        let saved_lazy = *s.lazyredraw() != 0;
        let saved_disabled = *s.redrawing_disabled();
        *s.redrawing_disabled() = 0;
        *s.lazyredraw().cast_mut() = 0;
        if (*opts).statuscolumn || (*opts).statusline || (*opts).winbar {
            if win.is_null() {
                let mut wp = first_window(w, *w.current_tab());
                while !wp.is_null() {
                    if buf.is_null()
                        || read::<*mut c_void>(wp, crate::value::window::WIN_BUFFER) == buf
                    {
                        redraw_status(h, wp, opts, ptr::addr_of_mut!((*opts).flush));
                    }
                    wp = read(wp, crate::value::window::WIN_NEXT);
                }
            } else {
                redraw_status(h, win, opts, ptr::addr_of_mut!((*opts).flush));
            }
            flush_ui = true;
        }
        let cwin = if win.is_null() { *w.current_win() } else { win };
        let view = &*cwin
            .byte_add(crate::value::window::WIN_GRIDVIEW)
            .cast::<crate::grid::controller::View>();
        if (*opts).cursor && (view.target.is_null() || !(*view.target).valid) {
            (*opts).flush = true;
        }
        if (*opts).flush && !*vim_hf::command_preview() {
            s.validate_cursor(*w.current_win());
            s.update_topline(*w.current_win());
            screen::reovim_update_screen(vim_hf::screen());
        }
        if (*opts).cursor {
            screen::reovim_setcursor_mayforce(cwin, true, vim_hf::screen());
            flush_ui = true;
        }
        if flush_ui {
            crate::ui::reovim_ui_flush(vim_hf::ui());
        }
        *s.redrawing_disabled() = saved_disabled;
        *s.lazyredraw().cast_mut() = i32::from(saved_lazy);
    }
}
unsafe fn complete_set(
    h: &Host,
    index: i64,
    opts: *const CompleteOptions,
    arena: *mut Arena,
    err: *mut Error,
    scratch: *mut c_void,
) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(vim_hf::helpers(), arena, 2);
        if crate::input::complete::tail::reovim_get_cot_flags(
            &raw const crate::input::complete::retired::reovim_complete_host,
        ) & COMPLETE_POPUP_FLAG
            == 0
        {
            helpers::set_error(
                &*vim_hf::helpers(),
                err,
                0,
                b"completeopt option does not include popup",
            );
            return out;
        }
        if (*opts).present & vim_hf::complete_info_bit() != 0 {
            let win =
                crate::popupmenu::reovim_pum_set_info(index as i32, (*opts).info.data, scratch);
            if !win.is_null() {
                put(
                    &mut out,
                    c"winid",
                    Object {
                        kind: 9,
                        data: ApiData {
                            integer: read::<i32>(win, crate::value::window::WIN_HANDLE) as i64,
                        },
                    },
                );
                let buf = read::<*mut c_void>(win, crate::value::window::WIN_BUFFER);
                put(
                    &mut out,
                    c"bufnr",
                    Object {
                        kind: 8,
                        data: ApiData {
                            integer: read::<i32>(buf, BUF_HANDLE) as i64,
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

unsafe fn create_buffer(h: &Host, listed: bool, scratch: bool, err: *mut Error) -> i32 {
    unsafe {
        let mut result = 0;
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(vim_hf::helpers(), &mut saved);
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
                vim_hf::windows(),
            );
            if buf.is_null() {
                crate::value::window::eval_retired::reovim_window_block(false);
                break 'create;
            }
            if crate::storage::memline::lifecycle::reovim_storage_open(buf, vim_hf::storage()) == 0
            {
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
            let options = (*vim_hf::grids()).options();
            crate::options::reovim_buf_copy_options(buf, COPY_BUFFER_FLAGS, options);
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
                        options,
                    );
                }
                debug_assert!(
                    read::<i32>(read(buf, crate::value::window::BUFFER_MEMFILE), MEMFILE_FD) < 0
                );
                buf.byte_add(BUF_SWAP_FILE).cast::<i32>().write(0);
                buf.byte_add(BUF_MODELINE).cast::<i32>().write(0);
            }
            crate::value::window::eval_retired::reovim_window_block(false);
            let mut reference = window::BufferRef {
                buffer: buf,
                number: read(buf, crate::value::window::BUF_NUMBER),
                free_count: *crate::storage::buffer_retired::reovim_buffer_free_count(),
            };
            let autocmd = channel::retired::reovim_channel_autocmd;
            if autocmd(
                vim_hf::new_buffer_events()[0],
                ptr::null(),
                ptr::null(),
                false,
                buf,
            ) && !window::reovim_bufref_valid(&mut reference, vim_hf::windows())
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
                && !window::reovim_bufref_valid(&mut reference, vim_hf::windows())
            {
                break 'create;
            }
            result = read(buf, crate::value::window::BUF_NUMBER);
        }
        helpers::reovim_api_try_leave(vim_hf::helpers(), &saved, err);
        if result == 0 && (*err).kind == -1 {
            helpers::set_error(&*vim_hf::helpers(), err, 0, b"Failed to create buffer");
        }
        result
    }
}
unsafe fn open_terminal(h: &Host, id: i32, opts: *mut TerminalOptions, err: *mut Error) -> i64 {
    unsafe {
        let b = super::buffer::reovim_api_buffer_ensure_loaded(id, err);
        if b.is_null() {
            return 0;
        }
        let w = &*vim_hf::windows();
        if b == *vim_hf::command_buffer() {
            helpers::set_error(
                &*vim_hf::helpers(),
                err,
                0,
                helpers::bytes(vim_hf::command_window_error()),
            );
            return 0;
        }
        let mut may_read = true;
        let terminal = read::<*mut c_void>(b, BUF_TERMINAL);
        if !terminal.is_null() {
            if crate::value::window::eval_retired::reovim_buffer_terminal_running(terminal) {
                helpers::set_error(
                    &*vim_hf::helpers(),
                    err,
                    0,
                    format!(
                        "Terminal already connected to buffer {}",
                        read::<i32>(b, BUF_HANDLE)
                    )
                    .as_bytes(),
                );
                return 0;
            }
            window::reovim_buf_close_terminal(b, vim_hf::windows());
            may_read = false;
        }
        let callback = if (*opts).present & vim_hf::terminal_bits()[0] != 0 {
            let cb = (*opts).on_input;
            (*opts).on_input = channel::NO_REF;
            cb
        } else {
            channel::NO_REF
        };
        let ch = channel::reovim_channel_channel_alloc(INTERNAL_STREAM_KIND, vim_hf::channels());
        ch.byte_add(channel::INTERNAL_CB)
            .cast::<i32>()
            .write(callback);
        ch.byte_add(channel::INTERNAL_CLOSED)
            .cast::<bool>()
            .write(false);
        let win = *w.current_win();
        let mut options = ptr::read(vim_hf::terminal_callbacks());
        options.data = ch;
        options.width = (read::<i32>(win, crate::value::window::WIN_VIEW_WIDTH)
            - crate::cursor::viewport::reovim_win_col_off(
                win,
                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
            ))
        .max(0) as u16;
        options.height = read::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) as u16;
        options.force_crlf =
            (*opts).present & vim_hf::terminal_bits()[1] == 0 || (*opts).force_crlf;
        let mut contents: crate::decoration::NativeVec<u8> = mem::zeroed();
        if may_read {
            window::reovim_read_buffer_into(
                b,
                1,
                read(b, crate::value::window::BUF_LINES),
                ptr::addr_of_mut!(contents).cast(),
                vim_hf::windows(),
            );
        }
        channel::reovim_channel_channel_incref(ch, vim_hf::channels());
        let terminal_slot = ch.byte_add(channel::TERM).cast::<*mut c_void>();
        *terminal_slot = channel::retired::terminal_alloc(b, options);
        crate::terminal::retired::c_terminal_open(terminal_slot, b);
        if !(*terminal_slot).is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(*terminal_slot);
        }
        channel::reovim_channel_channel_decref(ch, vim_hf::channels());
        if contents.size > 0 {
            let mut error = ptr::null();
            channel::reovim_channel_channel_send(
                read(ch, channel::ID),
                contents.items,
                contents.size,
                true,
                &mut error,
                vim_hf::channels(),
            );
            if !error.is_null() {
                validation(h, err, helpers::bytes(error));
            }
        }
        read::<u64>(ch, channel::ID) as i64
    }
}
export!(reovim_api_vim_create_buf,create_buffer,(listed:bool,scratch:bool,err:*mut Error)->i32);
export!(reovim_api_vim_open_term,open_terminal,(id:i32,opts:*mut TerminalOptions,err:*mut Error)->i64);

unsafe fn statusline_highlight(
    h: &Host,
    arena: *mut Arena,
    start: i64,
    group: *const u8,
    combine: *const u8,
    include_combine: bool,
) -> Object {
    unsafe {
        let mut info = helpers::reovim_api_arena_dict(vim_hf::helpers(), arena, 3);
        put(&mut info, c"start", integer(start));
        put(&mut info, c"group", string(cstring(group)));
        let mut groups = helpers::reovim_api_arena_array(
            vim_hf::helpers(),
            arena,
            1 + usize::from(include_combine),
        );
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
    h: &Host,
    text: String,
    opts: *const StatuslineOptions,
    arena: *mut Arena,
    err: *mut Error,
) -> Dict {
    unsafe {
        let opts = &*opts;
        let w = &*vim_hf::windows();
        let status = (*vim_hf::screen()).status();
        let s = &*status;
        if text.size < 2 || *text.data != b'%' || *text.data.add(1) != b'!' {
            let error =
                crate::options::reovim_check_stl_option(text.data, (*vim_hf::grids()).options());
            if !error.is_null() {
                validation(h, err, helpers::bytes(error));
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
                    vim_hf::helpers(),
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
            *w.current_win()
        } else {
            helpers::reovim_api_find_window_by_handle(vim_hf::helpers(), opts.win, err)
        };
        if win.is_null() {
            helpers::set_error(
                &*vim_hf::helpers(),
                err,
                0,
                format!("unknown winid {}", opts.win).as_bytes(),
            );
            return helpers::empty_dict();
        }
        let buf = read::<*mut c_void>(win, crate::value::window::WIN_BUFFER);
        let mut line = 0;
        if opts.present & vim_hf::statusline_bits()[1] != 0 {
            line = opts.statuscol_line as i32;
            if line <= 0 || line > read::<i32>(buf, crate::value::window::BUF_LINES) {
                helpers::reovim_api_api_err_invalid(
                    vim_hf::helpers(),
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
                h,
                err,
                b"Can only use one of 'use_winbar', 'use_tabline' and 'use_statuscol_lnum'",
            );
            return helpers::empty_dict();
        }
        let (mut stc_id, mut scl_id) = (0, 0);
        let mut column: crate::statusline::StatusColumn = mem::zeroed();
        let mut signs: [crate::decoration::SignTextAttrs; 9] = mem::zeroed();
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
                (*vim_hf::screen()).decorations(),
            );
            column.signs = signs.as_mut_ptr();
            column.fold = fold_info_screen(win, line);
            let mut fold = mem::zeroed();
            screen::reovim_win_update_cursorline(win, &mut fold, vim_hf::screen());
            column.sign_cursorline =
                if crate::drawline::reovim_use_cursor_line_highlight(win, line, s.lines()) {
                    cursor_id
                } else {
                    0
                };
            scl_id = if crate::drawline::reovim_use_cursor_line_highlight(win, line, s.lines()) {
                vim_hf::statusline_groups()[0]
            } else {
                vim_hf::statusline_groups()[1]
            };
            stc_id = if number_id != 0 {
                number_id
            } else if crate::drawline::reovim_use_cursor_line_highlight(win, line, s.lines()) {
                vim_hf::statusline_groups()[2]
            } else if read::<i32>(win, crate::value::window::WIN_RELATIVENUMBER) != 0 {
                if line < read::<crate::value::mbyte::Position>(win, w.win_cursor()).line {
                    vim_hf::statusline_groups()[3]
                } else {
                    vim_hf::statusline_groups()[4]
                }
            } else {
                vim_hf::statusline_groups()[5]
            };
            let vars = (&raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host);
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                s.line_variable(),
                line as i64,
                vars,
            );
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                s.relative_line_variable(),
                (crate::cursor::reovim_get_cursor_rel_lnum(win, line, (*s.lines()).cursor) as i64)
                    .abs(),
                vars,
            );
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                s.virtual_line_variable(),
                0,
                vars,
            );
        } else if fill == 0 && !opts.tabline {
            if opts.winbar {
                fill = read(win, s.winbar_character());
            } else {
                let mut group = 0;
                fill = crate::statusline::reovim_fillchar_status(&mut group, win, status);
            }
        }
        let maximum = if opts.present & vim_hf::statusline_bits()[2] != 0 {
            opts.max_width as i32
        } else if line != 0 {
            crate::cursor::viewport::reovim_win_col_off(
                win,
                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
            )
        } else if opts.tabline
            || (!opts.winbar && window::reovim_global_stl_height(vim_hf::windows()) > 0)
        {
            *w.columns()
        } else {
            read(win, crate::value::window::WIN_WIDTH)
        };
        let mut out = helpers::reovim_api_arena_dict(vim_hf::helpers(), arena, 3);
        let mut scratch = mem::MaybeUninit::<[u8; MAX_PATH_SCRATCH]>::uninit();
        let buffer = scratch.as_mut_ptr().cast::<u8>();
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
            status,
        );
        put(&mut out, c"width", integer(width as i64));
        *cursorbind = saved;
        if opts.highlights {
            let mut values = helpers::reovim_api_arena_array(vim_hf::helpers(), arena, n + 1);
            let default_window = if opts.tabline { ptr::null_mut() } else { win };
            let default = helpers::reovim_api_get_default_stl_hl(
                vim_hf::helpers(),
                default_window,
                opts.winbar,
                stc_id,
            );
            if (*records).start.is_null() || (*records).start.offset_from(buffer) != 0 {
                append(
                    &mut values,
                    statusline_highlight(h, arena, 0, default, default, false),
                );
            }
            let mut record = records;
            while !(*record).start.is_null() {
                let r = &*record;
                let group = if r.user_highlight == 0 {
                    helpers::reovim_api_get_default_stl_hl(
                        vim_hf::helpers(),
                        default_window,
                        opts.winbar,
                        stc_id,
                    )
                } else if r.user_highlight < 0 {
                    crate::highlight_group::boundary::reovim_group_syn_id2name(-r.user_highlight)
                } else {
                    let mut name = format!("User{}", r.user_highlight).into_bytes();
                    name.push(0);
                    allocation::reovim_arena_strdup(
                        arena,
                        name.as_ptr(),
                        crate::api::helpers::helpers_hf::allocation(),
                    )
                    .cast_const()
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
                        h,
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
        let dup = allocation::reovim_arena_memdupz(
            arena,
            rendered.data,
            rendered.size,
            crate::api::helpers::helpers_hf::allocation(),
        );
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

export_c!(reovim_api_vim_find_runtime_cb,native_runtime_callback,(n:i32,names:*mut *mut u8,all:bool,data:*mut c_void)->bool);

// The api/vim.c host table now lives here; remaining C users (api/autocmd.c,
// api/command.c, api/options.c, api/deprecated.c) take its address only.
use crate::fold::retired::entry_fold_info as fold_info;
use crate::foundations::memory_retired::xmalloc;
use crate::message::retired::reovim_message_core_host;
use crate::os_proc::os_proc_children;
#[cfg(windows)]
use crate::os_proc::os_proc_info;
use crate::runtime::retired::c_script_autoload as script_autoload;
use crate::ui::retired::ui_call_screenshot;
static mut PASTE_CANCELLED: bool = false;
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
#[allow(non_upper_case_globals)]
pub static reovim_api_vim_host: Host = 0;
/// C `MAXPATHL` stack scratch for `nvim_set_current_dir` (asserted by the retirement test).
const MAX_PATH_SCRATCH: usize = 4096;
/// The canonical api/vim host table.
#[inline]
pub(crate) fn vim_host() -> &'static Host {
    &reovim_api_vim_host
}

macro_rules! api_entry {($name:literal,$fn:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Retains the Neovim API entry point contract of the retired api/vim.c.
    #[allow(non_snake_case)]
    pub unsafe extern "C" fn $fn($($arg:$ty),*)->$ret { unsafe {$kernel(vim_host(),$($arg),*)} }
}}
macro_rules! api_entry_export {($name:literal,$fn:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Retains the Neovim API entry point contract of the retired api/vim.c.
    #[allow(non_snake_case)]
    #[unsafe(export_name = $name)]
    pub unsafe extern "C" fn $fn($($arg:$ty),*)->$ret { unsafe {$kernel(vim_host(),$($arg),*)} }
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
    let mut scratch = mem::MaybeUninit::<[u8; MAX_PATH_SCRATCH]>::uninit();
    unsafe { current_dir(vim_host(), dir, scratch.as_mut_ptr().cast(), err) }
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
    let mut scratch = mem::MaybeUninit::<[usize; 128]>::uninit();
    unsafe {
        complete_set(
            vim_host(),
            index,
            opts,
            arena,
            err,
            scratch.as_mut_ptr().cast(),
        )
    }
}

macro_rules! native_callback {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*))=>{
    /// # Safety
    /// Terminal retains the canonical registered API host and channel lifetime.
    pub unsafe extern "C" fn $name($($arg:$ty),*) { unsafe {$kernel(vim_host(),$($arg),*)} }
}}
macro_rules! native_callback_export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*))=>{
    /// # Safety
    /// Terminal retains the canonical registered API host and channel lifetime.
    #[unsafe(no_mangle)] pub unsafe extern "C" fn $name($($arg:$ty),*) { unsafe {$kernel(vim_host(),$($arg),*)} }
}}
native_callback!(reovim_api_vim_term_pause_native,term_pause,(pause:bool,ch:*mut c_void));
native_callback_export!(reovim_api_vim_term_write_native,term_write,(bytes:*const u8,size:usize,ch:*mut c_void));
native_callback!(reovim_api_vim_term_resize_native,term_resize,(width:u16,height:u16,ch:*mut c_void));
native_callback!(reovim_api_vim_term_resume_native,term_resume,(ch:*mut c_void));
native_callback!(reovim_api_vim_term_close_native,term_close,(ch:*mut c_void));

#[inline(always)]
unsafe fn do_source_const(path: *const u8, check: bool, is_vimrc: i32, ret_sid: *mut i32) -> i32 {
    unsafe { crate::runtime::retired::c_do_source(path.cast_mut(), check, is_vimrc, ret_sid) }
}
#[inline(always)]
unsafe fn fold_info_screen(wp: *mut c_void, lnum: i32) -> crate::screen::FoldInfo {
    unsafe { mem::transmute::<crate::fold::FoldInfo, crate::screen::FoldInfo>(fold_info(wp, lnum)) }
}
