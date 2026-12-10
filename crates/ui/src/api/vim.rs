//! Editor APIs compose canonical owners; callbacks retain Native ordering and lifetimes.
#![allow(clippy::too_many_arguments)]
use core::cell::Cell;
pub(crate) const SWAP_FILE: usize = 10672;
pub(crate) const MODELINE: usize = reovim_base::typed_refs::buf::MODELINE.offset();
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
use reovim_state::typed_refs::{BufferTag, LiveBufferMut, LiveTabpage, LiveWindow, buf, win};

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
const MAX_SCHAR: usize = 32;
const CLEAR_REDRAW: i32 = 50;
const PUT_END: i32 = 2;
const UPD_VALID: i32 = 10;
const COMPLETE_POPUP_FLAG: u32 = 16;
const COPY_BUFFER_FLAGS: i32 = 5;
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
        reovim_state::xmalloc_u8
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
fn cstr_literal(s: &'static CStr) -> String {
    String {
        data: s.as_ptr().cast_mut().cast(),
        size: s.to_bytes().len(),
    }
}
fn validation(err: &mut Error, message: &[u8]) {
    helpers::set_error(err, 1, message);
}
fn invalid_integer(err: &mut Error, name: &'static CStr, n: i64) {
    helpers::set_invalid_num(err, name, n);
}
/// Non-erroring global variable lookup (zero allocations on miss).
pub fn try_get_var(name: String, arena: Option<&mut Arena>) -> Option<Object> {
    let arena_ptr = arena.map_or(ptr::null_mut(), |a| a as *mut Arena);
    // SAFETY: Runs on the main editor thread; `name` is a live `ApiString` and `arena_ptr` is null or caller-owned.
    unsafe {
        let global_dict = crate::value::expression::evaluator::eval_host::global_dict();
        if let Some(obj) = helpers::try_dict_get_value(global_dict, name, arena_ptr) {
            return Some(obj);
        }
        // Only try autoload when the name contains `#` (autoload global variable).
        if name.size > 0
            && !name.data.is_null()
            && core::slice::from_raw_parts(name.data, name.size).contains(&b'#')
            && script_autoload(name.data, name.size, false)
            && !crate::ex_eval::reovim_aborting()
        {
            let global_dict = crate::value::expression::evaluator::eval_host::global_dict();
            return helpers::try_dict_get_value(global_dict, name, arena_ptr);
        }
        None
    }
}

fn get_var(name: String, arena: *mut Arena, err: &mut Error) -> Object {
    // SAFETY: Runs on the main editor thread; `name` is a live `ApiString` and `arena` is caller-owned.
    unsafe {
        let key_bytes = (!name.data.is_null()).then(|| helpers::bytes(name.data));
        let mut item = value::reovim_tv_dict_find(
            crate::value::expression::evaluator::eval_host::global_dict(),
            name.data,
            name.size as isize,
        );
        if item.is_null() {
            let found =
                script_autoload(name.data, name.size, false) && !crate::ex_eval::reovim_aborting();
            if !found {
                return missing_var(key_bytes, err);
            }
            // Autoload can replace the dictionary and its entries. Never retain a pre-callback slot.
            item = value::reovim_tv_dict_find(
                crate::value::expression::evaluator::eval_host::global_dict(),
                name.data,
                name.size as isize,
            );
        }
        if item.is_null() {
            return missing_var(key_bytes, err);
        }
        converter::vim_to_object(&mut (*item).value, arena, true)
    }
}
fn format_missing_var_error(key: Option<&[u8]>) -> Vec<u8> {
    let key_bytes = key.unwrap_or(b"(null)");
    let mut message = Vec::with_capacity(15 + key_bytes.len());
    message.extend_from_slice(b"Key not found: ");
    message.extend_from_slice(key_bytes);
    message
}
fn missing_var(key: Option<&[u8]>, err: &mut Error) -> Object {
    let message = format_missing_var_error(key);
    validation(err, &message);
    helpers::nil()
}
fn set_var(name: String, o: Object, err: &mut Error) {
    // SAFETY: Global dict is live on the main thread and `name`/`o` are valid API values.
    unsafe {
        helpers::dict_set(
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
fn del_var(name: String, err: &mut Error) {
    // SAFETY: Global dict is live on the main thread and `name` is a valid `ApiString`.
    unsafe {
        helpers::dict_set(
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
fn get_vvar(name: String, arena: *mut Arena, err: &mut Error) -> Object {
    // SAFETY: Vim dict is live on the main thread; `name` and `arena` are caller-owned.
    unsafe {
        helpers::dict_get(
            crate::value::expression::evaluator::eval_host::vim_dict(),
            name,
            arena,
            err,
        )
    }
}
fn set_vvar(name: String, o: Object, err: &mut Error) {
    // SAFETY: Vim dict is live on the main thread and `name`/`o` are valid API values.
    unsafe {
        helpers::dict_set(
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
fn list_buffers(arena: *mut Arena) -> Array {
    let items: Vec<Object> = crate::value::window::host::buffers_live_iter()
        .map(|b| Object {
            kind: 8,
            data: ApiData {
                integer: b.number() as i64,
            },
        })
        .collect();
    // SAFETY: `arena` is null or valid writable on the main thread.
    unsafe { helpers::arena_array_from_slice(arena, &items) }
}
fn first_window<'a>(tab: LiveTabpage<'a>) -> Option<LiveWindow<'a>> {
    if crate::value::window::host::curtab_live().is_some_and(|ct| ct.as_ptr() == tab.as_ptr()) {
        crate::value::window::host::firstwin_live()
    } else {
        tab.first_win()
    }
}
fn tab_windows_live<'a>(tab: LiveTabpage<'a>) -> impl Iterator<Item = LiveWindow<'a>> {
    core::iter::successors(first_window(tab), |w| w.next())
}
fn list_windows(arena: *mut Arena) -> Array {
    let items: Vec<Object> = crate::value::window::host::tabpages_live_iter()
        .flat_map(tab_windows_live)
        .map(|w| Object {
            kind: 9,
            data: ApiData {
                integer: w.handle() as i64,
            },
        })
        .collect();
    // SAFETY: `arena` is null or valid writable on the main thread.
    unsafe { helpers::arena_array_from_slice(arena, &items) }
}
fn list_tabs(arena: *mut Arena) -> Array {
    let items: Vec<Object> = crate::value::window::host::tabpages_live_iter()
        .map(|t| Object {
            kind: 10,
            data: ApiData {
                integer: t.handle() as i64,
            },
        })
        .collect();
    // SAFETY: `arena` is null or valid writable on the main thread.
    unsafe { helpers::arena_array_from_slice(arena, &items) }
}
fn get_current_buffer() -> i32 {
    crate::value::window::host::curbuf_live().map_or(0, |b| b.number())
}
fn get_current_window() -> i32 {
    crate::value::window::host::curwin_live().map_or(0, |w| w.handle())
}
fn get_current_tab() -> i32 {
    crate::value::window::host::curtab_live().map_or(0, |t| t.handle())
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

fn get_context(opts: &ContextOptions, arena: *mut Arena, err: &mut Error) -> Dict {
    // SAFETY: `opts.types` and `arena` satisfy the Neovim API call contract on the main thread.
    unsafe {
        let types = if opts.present & vim_hf::context_types_bit() != 0 {
            opts.types
        } else {
            helpers::empty_array()
        };
        let mut flags = if types.size == 0 {
            crate::value::context::kCtxAll
        } else {
            0
        };
        let items = if types.size == 0 || types.items.is_null() {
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
                helpers::invalid_cstr(err, c"type", None, 0, true);
                return helpers::empty_dict();
            }
            let s_bytes = helpers::bytes(s.data);
            let Some(bit) = parse_context_type_flag(s_bytes) else {
                helpers::invalid_cstr(err, c"type", Some(s_bytes), 0, true);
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
fn load_context(d: Dict, err: &mut Error) -> Object {
    // SAFETY: Context restore and `emsg` globals run on the main thread.
    unsafe {
        let mut ctx: Context = mem::zeroed();
        let emsg = crate::api::helpers::helpers_hf::emsg();
        let saved = *emsg;
        *emsg = 0;
        context::ctx_from_dict(d, &mut ctx, err);
        if err.kind == -1 {
            context::ctx_restore(&mut ctx, crate::value::context::kCtxAll);
        }
        context::ctx_free(&mut ctx);
        *emsg = saved;
        helpers::nil()
    }
}
fn get_mode(arena: *mut Arena) -> Dict {
    // SAFETY: `arena` is null or valid writable; mode/input queries run on the main thread.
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
fn api_info(id: u64, arena: *mut Arena) -> Array {
    assert!(id <= i64::MAX as u64);
    let items = [integer(id as i64), helpers::metadata_cached()];
    // SAFETY: `arena` is null or valid writable on the main thread.
    unsafe { helpers::arena_array_from_slice(arena, &items) }
}
fn client_info(
    id: u64,
    name: String,
    mut version: Dict,
    type_: String,
    methods: Dict,
    attributes: Dict,
    arena: *mut Arena,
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
            if !version_pairs.is_empty() {
                let dst = core::slice::from_raw_parts_mut(v.items, version_pairs.len());
                dst.copy_from_slice(version_pairs);
            }
            v.size = version.size;
            put(&mut v, c"major", integer(0));
            version = v;
        }
        let cstr_pair = |key: &'static CStr, value: Object| Pair {
            key: cstr_literal(key),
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
            helpers::copy_dict(info, ptr::null_mut()),
        );
    }
}
pub(crate) fn channel_detach(id: u64, detach: bool, err: &mut Error) {
    // SAFETY: Channel table lookup and detach flag write run on the main thread.
    unsafe {
        let ch = channel::find(id);
        if ch.is_null() {
            validation(
                err,
                helpers::truncate_at_nul(&crate::startup::globals_retired::e_invchan.0),
            );
            return;
        }
        ch.byte_add(channel::DETACH).cast::<bool>().write(detach);
    }
}
fn channel_info(id: u64, mut chan: i64, arena: *mut Arena) -> Dict {
    if chan < 0 {
        return helpers::empty_dict();
    }
    // Native internal-call mask includes every internal channel variant.
    if chan == 0 && id & vim_hf::internal_call_mask() == 0 {
        assert!(id <= i64::MAX as u64);
        chan = id as i64;
    }
    // SAFETY: Channel info query runs on the main thread and `arena` is null or valid.
    unsafe { channel::reovim_channel_channel_info(chan as u64, arena) }
}
use channel::reovim_channel_channel_all_info as list_channels;
fn channel_send(chan: i64, data: String, err: &mut Error) {
    if data.size == 0 {
        return;
    }
    // SAFETY: `data.data` is valid for `data.size` bytes; channel send runs on the main thread.
    unsafe {
        let mut error = ptr::null();
        channel::reovim_channel_channel_send(chan as u64, data.data, data.size, false, &mut error);
        if !error.is_null() {
            validation(err, helpers::bytes(error));
        }
    }
}
use helpers::{copy_array as identity_array, copy_dict as identity_dict, copy_object as identity};
fn identity_float(f: f64) -> f64 {
    f
}
fn stats(arena: *mut Arena) -> Dict {
    // SAFETY: Global stats struct and `arena` are live on the main thread.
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
fn color(name: String) -> i64 {
    // SAFETY: `name.data` is NUL-terminated per `ApiString` contract.
    unsafe {
        let mut index = 0;
        highlight_group::reovim_name_to_color(name.data, &mut index) as i64
    }
}
fn color_map(arena: *mut Arena) -> Dict {
    // SAFETY: `highlight_group::colors()` has `COLORS_COUNT` entries; `arena_dict` zero-initializes `COLORS_COUNT` slots.
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(arena, highlight_group::COLORS_COUNT);
        let colors =
            core::slice::from_raw_parts(highlight_group::colors(), highlight_group::COLORS_COUNT);
        let dst = core::slice::from_raw_parts_mut(out.items, highlight_group::COLORS_COUNT);
        for (slot, c) in dst
            .iter_mut()
            .zip(colors.iter().take_while(|c| !c.name.is_null()))
        {
            *slot = Pair {
                key: cstring(c.name),
                value: integer(c.color as i64),
            };
            out.size += 1;
        }
        out
    }
}
fn lua_exec(code: String, args: Array, arena: *mut Arena, err: &mut Error) -> Object {
    // SAFETY: Lua executor runs on the main thread with caller-owned `code`/`args`/`arena`.
    unsafe { executor::reovim_lua_exec(code, ptr::null(), args, 0, arena, err) }
}
fn proc_children(pid: i64, arena: *mut Arena, err: &mut Error) -> Array {
    if pid <= 0 || pid > i32::MAX as i64 {
        invalid_integer(err, c"pid", pid);
        return helpers::empty_array();
    }
    // SAFETY: Process query and arena allocation run on the main thread.
    unsafe {
        let mut out = helpers::empty_array();
        let mut processes = ptr::null_mut();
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
                cstr_literal(c"return vim._os_proc_children(...)"),
                args,
                arena,
                err,
            );
            if o.kind == 5 {
                out = o.data.array;
            } else if err.kind == -1 {
                helpers::set_error(
                    err,
                    0,
                    format!("Failed to get process children. pid={pid} error={rv}").as_bytes(),
                );
            }
        } else {
            out = helpers::arena_array(arena, n);
            if n > 0 {
                for &child in core::slice::from_raw_parts(processes, n) {
                    append(&mut out, integer(child as i64));
                }
            }
        }
        if !processes.is_null() {
            allocation::reovim_xfree(processes.cast());
        }
        out
    }
}
fn proc_info(pid: i64, arena: *mut Arena, err: &mut Error) -> Object {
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
        cstr_literal(c"return vim._os_proc_info(...)"),
        args,
        arena,
        err,
    );
    if o.kind == 6 {
        return o;
    }
    // SAFETY: `o.kind == 5` identifies the `array` variant of `ApiData`.
    if o.kind == 5 && unsafe { o.data.array.size == 0 } {
        return helpers::nil();
    }
    if err.kind == -1 {
        helpers::set_error(
            err,
            0,
            format!("Failed to get process info. pid={pid}").as_bytes(),
        );
    }
    helpers::nil()
}

fn get_highlight_id(name: String) -> i64 {
    // SAFETY: `name.data` is valid for `name.size` bytes on the main thread.
    unsafe { highlight_group::reovim_syn_check_group(name.data, name.size) as i64 }
}
fn get_highlight(ns: i64, opts: *const u8, arena: *mut Arena, err: &mut Error) -> Dict {
    // SAFETY: Highlight lookup runs on the main thread with valid `opts`/`arena`.
    unsafe { highlight_group::reovim_ns_get_hl_defs(ns as i32, opts, arena.cast(), err) }
}
fn set_highlight(
    id: u64,
    ns: i64,
    name: String,
    opts: &mut hlcore::dictionary::KeyHighlight,
    err: &mut Error,
) {
    if opts.present & vim_hf::hl_url_bit() != 0 {
        validation(err, b"Invalid key: 'url'");
        return;
    }
    // SAFETY: Highlight definition runs on the main thread with valid `name` and `opts`.
    unsafe {
        let hl = highlight_group::reovim_syn_check_group(name.data, name.size);
        if hl == 0 {
            let name_bytes = (!name.data.is_null()).then(|| helpers::bytes(name.data));
            helpers::invalid_cstr(err, c"highlight name", name_bytes, 0, true);
            return;
        }
        let mut link = -1;
        let mut base_attrs = highlight::core::empty_attrs();
        let base = if opts.present & vim_hf::hl_update_bit() != 0
            && opts.update
            && hlcore::namespace::hl_ns_get_attrs(ns as i32, hl, ptr::null_mut(), &mut base_attrs)
        {
            &base_attrs as *const _
        } else {
            ptr::null()
        };
        let attrs = hlcore::dictionary::dict2hlattrs(opts, true, &mut link, base, err);
        if err.kind == -1 {
            let saved = helpers::sctx(id);
            hlcore::namespace::ns_hl_def(ns as i32, hl, attrs, link, opts);
            *crate::api::helpers::helpers_hf::script() = saved;
        }
    }
}
fn get_highlight_ns(opts: &NamespaceOptions, err: &mut Error) -> i64 {
    if opts.present & vim_hf::ns_win_bit() != 0 {
        helpers::find_window_live(opts.win, err)
            .map_or(0, |w| w.read(win::HIGHLIGHT_NAMESPACE) as i64)
    } else {
        reovim_base::editor_globals::ns_hl_global() as i64
    }
}
fn set_highlight_ns(ns: i64, err: &mut Error) {
    if ns < 0 {
        invalid_integer(err, c"namespace", ns);
        return;
    }
    reovim_base::editor_globals::set_ns_hl_global(ns as i32);
    // SAFETY: Highlight namespace update runs on the main thread.
    unsafe {
        hlcore::namespace::hl_check_ns();
    }
    screen::reovim_redraw_all_later(UPD_NOT_VALID);
}
fn set_highlight_ns_fast(ns: i64, _err: &mut Error) {
    // SAFETY: Fast highlight namespace global update runs on the main thread.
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

pub(crate) fn feedkeys(keys: String, mode: String, escape: bool) {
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
fn input(id: u64, keys: String) -> i64 {
    crate::key_trace::on_enqueue();
    // SAFETY: Main-thread editor runtime is live; `id` and `keys` are valid API values.
    unsafe {
        crate::api::ui::may_trigger_vim_suspend_resume(false);
        os::reovim_input_enqueue(id, keys) as i64
    }
}
fn parse_mouse_modifiers(mod_bytes: &[u8]) -> Result<u8, u8> {
    let mut modmask = 0;
    for &b in mod_bytes {
        if b == b'-' {
            continue;
        }
        // Native char is signed on the supported platforms.
        let m = keycodes::reovim_name_to_mod_mask(i32::from(b as i8));
        if m == 0 {
            return Err(b);
        }
        modmask |= m;
    }
    Ok(modmask as u8)
}

fn input_mouse(
    button: String,
    action: String,
    modifier: String,
    grid: i64,
    row: i64,
    col: i64,
    err: &mut Error,
) {
    // SAFETY: Main-thread editor runtime is live; `button`, `action`, and `modifier` are valid `ApiString`s.
    let (button_bytes, action_bytes, mod_bytes) = unsafe {
        crate::api::ui::may_trigger_vim_suspend_resume(false);
        let button_bytes = (!button.data.is_null()).then(|| helpers::bytes(button.data));
        let action_bytes = (!action.data.is_null()).then(|| helpers::bytes(action.data));
        let mod_bytes = if modifier.size == 0 || modifier.data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(modifier.data, modifier.size)
        };
        (button_bytes, action_bytes, mod_bytes)
    };
    let (Some(button_bytes), Some(action_bytes)) = (button_bytes, action_bytes) else {
        validation(err, b"invalid button or action");
        return;
    };
    let Some(code) = parse_mouse_code(button_bytes, action_bytes, &vim_hf::mouse_codes()) else {
        validation(err, b"invalid button or action");
        return;
    };
    let modmask = match parse_mouse_modifiers(mod_bytes) {
        Ok(mask) => mask,
        Err(bad) => {
            let message = format_invalid_modifier_error(bad);
            // A NUL formatted by %c terminates the resulting C error string.
            validation(err, &message);
            return;
        }
    };
    os::reovim_input_enqueue_mouse(code, modmask, grid as i32, row as i32, col as i32);
}
fn replace_termcodes(text: String, from_part: bool, do_lt: bool, special: bool) -> String {
    if text.size == 0 {
        return helpers::empty_string();
    }
    // SAFETY: `text.data` is valid for `text.size` bytes; termcode replacement runs on main thread.
    unsafe {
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
fn get_keymap(mode: String, arena: *mut Arena) -> Array {
    // SAFETY: Keymap enumeration runs on the main thread with valid `mode`/`arena`.
    unsafe { mapping::reovim_keymap_array(mode, ptr::null_mut(), arena.cast()) }
}
fn set_keymap(
    id: u64,
    mode: String,
    lhs: String,
    rhs: String,
    opts: &mut mapping::KeymapOptions,
    err: &mut Error,
) {
    // SAFETY: Keymap mutation runs on the main thread with valid `mode`/`lhs`/`rhs`/`opts`.
    unsafe {
        mapping::reovim_modify_keymap(id, -1, false, mode, lhs, rhs, opts, err);
    }
}
fn del_keymap(id: u64, mode: String, lhs: String, err: &mut Error) {
    // SAFETY: Keymap deletion runs on the main thread with valid `mode`/`lhs`.
    unsafe {
        mapping::reovim_modify_keymap(
            id,
            -1,
            true,
            mode,
            lhs,
            cstr_literal(c""),
            ptr::null_mut(),
            err,
        );
    }
}

fn strwidth(text: Option<&[u8]>, err: &mut Error) -> i64 {
    let Some(bytes) = text else {
        helpers::set_invalid_bytes(err, b"text length", Some(b"(too long)"), 0, true);
        return 0;
    };
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::grid::controller::with_width_table(|table| {
        i64::from(crate::grid::controller::string_cells_slice(
            bytes, table, arabic,
        ))
    })
}
fn set_current_buffer(id: i32, err: &mut Error) {
    let Some(b) = helpers::find_buffer_live(id, err) else {
        return;
    };
    let num = b.number();
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `num` is a valid buffer number on the main editor thread.
    unsafe { window::reovim_do_buffer_ext(BUFFER_ACTION, BUFFER_FIRST, 1, num, 0) };
    helpers::try_leave(&saved, err);
}
fn set_current_window(id: i32, err: &mut Error) {
    let Some(win) = helpers::find_window_live(id, err) else {
        return;
    };
    let win_buf = win
        .read_linked::<BufferTag>(win::BUFFER)
        .map(reovim_state::typed_refs::LiveBuffer::as_ptr);
    let cur_buf =
        crate::value::window::host::curbuf_live().map(reovim_state::typed_refs::LiveBuffer::as_ptr);
    let win_ptr = win.as_ptr();
    let tab = window::reovim_win_find_tabpage(win_ptr);
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `win_ptr` and `tab` are live window/tabpage pointers on the main thread.
    unsafe {
        if win_buf != cur_buf {
            // This is the existing input owner service, not the original API body.
            crate::value::window::eval_retired::reset_VIsual_and_resel();
        }
        window::reovim_goto_tabpage_win(tab, win_ptr);
    }
    helpers::try_leave(&saved, err);
}
fn set_current_tab(id: i32, err: &mut Error) {
    let Some(tab) = helpers::find_tab_live(id, err) else {
        return;
    };
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `tab` is a live `tabpage_T` on the main thread.
    unsafe {
        window::reovim_goto_tabpage_tp(tab.as_ptr(), true, true);
    }
    helpers::try_leave(&saved, err);
}
fn current_line() -> (i32, i64) {
    let line = crate::value::window::host::curwin_live()
        .map_or(0, |w| w.read(win::CURSOR).line as i64 - 1);
    (get_current_buffer(), line)
}
fn get_current_line(arena: *mut Arena, err: &mut Error) -> String {
    let (b, l) = current_line();
    super::buffer::legacy_get(b, l, arena, err)
}
fn set_current_line(line: String, arena: *mut Arena, err: &mut Error) {
    let (b, l) = current_line();
    super::buffer::legacy_set(b, l, line, arena, err);
}
fn del_current_line(arena: *mut Arena, err: &mut Error) {
    let (b, l) = current_line();
    super::buffer::legacy_del(b, l, arena, err);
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
        let name_ptrs = if n <= 0 || names.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(names, n as usize)
        };
        for &raw_name in name_ptrs {
            let name = cstring(raw_name);
            collector
                .items
                .push(string(helpers::arena_string(collector.arena, name)));
            if !all {
                return true;
            }
        }
        n > 0
    }
}
fn runtime_file(name: String, all: bool, arena: *mut Arena, err: &mut Error) -> Array {
    let mut collector = RuntimeCollector {
        items: Vec::with_capacity(16),
        arena,
    };
    let flags = vim_hf::runtime_flags()[0] | if all { vim_hf::runtime_flags()[1] } else { 0 };
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `name` is empty or NUL-terminated and `collector` is live for the duration of the call.
    unsafe {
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
    }
    helpers::try_leave(&saved, err);
    // SAFETY: `arena` is null or valid writable on the main thread.
    unsafe { helpers::arena_array_from_slice(arena, &collector.items) }
}
fn runtime_paths(arena: *mut Arena, err: &mut Error) -> Array {
    runtime_file(helpers::empty_string(), true, arena, err)
}
/// # Safety
/// Streams runtimepath entries directly to `callback` without Arena/Array allocation.
pub unsafe fn for_each_runtime_path(
    callback: unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
    ctx: *mut c_void,
    err: *mut Error,
) {
    let flags = vim_hf::runtime_flags()[0] | vim_hf::runtime_flags()[1];
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: Caller passes a valid callback and context pointer for `do_in_runtimepath`.
    unsafe {
        crate::runtime::reovim_do_in_runtimepath(
            c"".as_ptr().cast_mut().cast(),
            flags,
            callback,
            ctx,
        );
    }
    // SAFETY: Caller passes a valid writable `Error` pointer.
    helpers::try_leave(&saved, unsafe { &mut *err });
}
use crate::runtime::named::reovim_runtime_inspect as runtime_inspect;
fn lib_dir() -> String {
    // SAFETY: `reovim_get_lib_dir` returns a valid NUL-terminated path string.
    unsafe { cstring(crate::runtime::reovim_get_lib_dir()) }
}
fn runtime_named(
    patterns: Array,
    all: bool,
    opts: &RuntimeOptions,
    arena: *mut Arena,
    err: &mut Error,
) -> Array {
    if opts.do_source && !crate::script::is_deferred_safe() {
        validation(err, b"'do_source' used in fast callback");
        return helpers::empty_array();
    }
    // SAFETY: `patterns` and `arena` are valid ABI values on the main editor thread.
    let out = unsafe {
        crate::runtime::named::reovim_runtime_get_named(opts.is_lua, patterns, all, arena)
    };
    if opts.do_source {
        // SAFETY: `out.items` has `out.size` String objects and `c_do_source` runs on the main thread.
        unsafe {
            let items = if out.size == 0 || out.items.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(out.items, out.size)
            };
            for item in items {
                crate::runtime::retired::c_do_source(
                    item.data.string.data,
                    false,
                    SOURCE_NONE,
                    ptr::null_mut(),
                );
            }
        }
    }
    out
}
fn copy_cstr_into_bounded(dst: &mut [u8], src: &[u8]) -> bool {
    if src.len() >= dst.len() {
        return false;
    }
    dst[..src.len()].copy_from_slice(src);
    dst[src.len()] = 0;
    true
}

fn current_dir(dir_bytes: &[u8], scratch: &mut [u8], err: &mut Error) {
    if !copy_cstr_into_bounded(scratch, dir_bytes) {
        helpers::set_invalid_bytes(err, b"directory name", Some(b"(too long)"), 0, true);
        return;
    }
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `scratch` is NUL-terminated by `copy_cstr_into_bounded`.
    unsafe {
        crate::command::directories::reovim_cmd_change_directory(scratch.as_mut_ptr(), CD_GLOBAL);
    }
    helpers::try_leave(&saved, err);
}

fn list_uis(arena: *mut Arena) -> Array {
    // SAFETY: UI list enumeration runs on the main thread with valid `arena`.
    unsafe { crate::ui::reovim_ui_array(arena.cast()) }
}
fn select_popup(item: i64, insert: bool, finish: bool, _opts: *mut c_void, _err: *mut Error) {
    crate::popupmenu::reovim_pum_ext_select_item(item as i32, insert || finish, finish);
}
fn inspect_cell(grid: i64, row: i64, col: i64, arena: *mut Arena, err: &mut Error) -> Array {
    // SAFETY: Grid/pum globals and highlight tables are live on the main thread.
    unsafe {
        let mut out = helpers::empty_array();
        let mut g = crate::grid::controller::GridCtl.default();
        let pum_grid = crate::startup::globals_retired::pum_grid
            .get()
            .cast::<crate::compositor::Grid>();
        if grid == (*pum_grid).handle as i64 {
            g = pum_grid;
        } else if grid > 1 {
            let win = crate::grid::controller::abi::reovim_grid_get_win_by_grid_handle(grid as i32);
            let Some(wref) = LiveWindow::from_raw(win) else {
                invalid_integer(err, c"grid handle", grid);
                return out;
            };
            g = wref.field_ptr(win::GRID).cast();
            if (*g).chars.is_null() {
                invalid_integer(err, c"grid handle", grid);
                return out;
            }
        }
        if row < 0 || row >= (*g).rows as i64 || col < 0 || col >= (*g).cols as i64 {
            return out;
        }
        out = helpers::arena_array(arena, 3);
        let line_offsets = core::slice::from_raw_parts((*g).line_offset, (*g).rows as usize);
        let row_base = line_offsets[row as usize];
        let cols = (*g).cols as usize;
        let row_chars = core::slice::from_raw_parts((*g).chars.add(row_base), cols);
        let row_attrs = core::slice::from_raw_parts((*g).attrs.add(row_base), cols);
        let text = allocation::reovim_arena_alloc(arena, MAX_SCHAR, false).cast::<u8>();
        crate::grid::controller::abi::reovim_grid_schar_get(text, row_chars[col as usize]);
        append(&mut out, string(cstring(text)));
        let attr = row_attrs[col as usize];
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
fn invalidate_glyphs() {
    crate::grid::controller::abi::reovim_grid_schar_cache_clear();
    reovim_base::editor_globals::set_must_redraw(CLEAR_REDRAW);
}
fn unpack(text: String, arena: *mut Arena, err: &mut Error) -> Object {
    // SAFETY: `text.data` is valid for `text.size` bytes and `arena` is null or valid.
    unsafe { crate::event::unpacker::reovim_unpack(text.data, text.size, arena, err) }
}
fn validate_mark_name(bytes: &[u8]) -> Result<(), &'static CStr> {
    if bytes.len() != 1 {
        return Err(c"mark name (must be a single char)");
    }
    if !bytes[0].is_ascii_uppercase() && !bytes[0].is_ascii_digit() {
        return Err(c"mark name (must be file/uppercase)");
    }
    Ok(())
}
fn valid_mark_bytes(name: Option<&[u8]>, err: &mut Error) -> bool {
    let bytes = name.unwrap_or(&[]);
    if let Err(reason) = validate_mark_name(bytes) {
        helpers::invalid_cstr(err, reason, name, 0, true);
        false
    } else {
        true
    }
}
fn del_mark(name: String, name_bytes: Option<&[u8]>, err: &mut Error) -> bool {
    valid_mark_bytes(name_bytes, err) && helpers::mark(None, name, 0, 0, err)
}
fn get_mark(
    name_bytes: Option<&[u8]>,
    _opts: *mut c_void,
    arena: *mut Arena,
    err: &mut Error,
) -> Array {
    if !valid_mark_bytes(name_bytes, err) {
        return helpers::empty_array();
    }
    let Some(&[mark_byte]) = name_bytes else {
        return helpers::empty_array();
    };
    // SAFETY: `valid_mark_bytes` confirmed `mark_byte` is a single valid mark byte; mark/buffer globals are live on main thread.
    unsafe {
        let m = value::marks::reovim_mark_get_global(false, i32::from(mark_byte));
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
        let items = [
            integer(row),
            integer(col),
            integer(number as i64),
            string(helpers::arena_string(arena, cstring(filename))),
        ];
        let out = helpers::arena_array_from_slice(arena, &items);
        if allocated {
            allocation::reovim_xfree(filename.cast());
        }
        out
    }
}
pub(crate) fn paste(
    id: u64,
    data: String,
    crlf: bool,
    phase: i64,
    arena: *mut Arena,
    err: &mut Error,
) -> bool {
    if !(-1..=3).contains(&phase) {
        invalid_integer(err, c"phase", phase);
        return false;
    }
    // SAFETY: Paste stream, Lua `vim.paste` callback, and `curbuf` run on the main thread.
    unsafe {
        match with_paste_stream_state(|st| st.begin_phase(phase)) {
            PasteBeginAction::StartStream => {
                let term = crate::value::window::host::curbuf_live()
                    .map_or(ptr::null_mut(), |b| b.read(buf::TERMINAL));
                if !term.is_null() {
                    crate::terminal::retired::c_terminal_set_streamed_paste(term, true);
                }
            }
            PasteBeginAction::ShortCircuitFalse => return false,
            PasteBeginAction::Continue => {}
        }
        let lines = helpers::lines(data, crlf, arena);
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
            cstr_literal(c"return vim.paste(...)"),
            ptr::null(),
            args,
            1,
            arena,
            err,
        );
        let accepted = err.kind == -1 && !(rv.kind == 1 && !rv.data.boolean);
        let plan = with_paste_stream_state(|st| st.finish_phase(phase, accepted));
        // vim.paste can change or wipe the current buffer; reread its terminal after the callback.
        let term = crate::value::window::host::curbuf_live()
            .map_or(ptr::null_mut(), |b| b.read(buf::TERMINAL));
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
fn put_text(
    lines: Array,
    type_: String,
    after: bool,
    follow: bool,
    arena: *mut Arena,
    err: &mut Error,
) {
    // SAFETY: `lines.items` has `lines.size` initialized `Object`s and `arena` is caller-owned.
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
            let type_bytes = (!type_.data.is_null()).then(|| helpers::bytes(type_.data));
            helpers::invalid_cstr(err, c"type", type_bytes, 0, true);
            return;
        }
        if lines.size == 0 || lines.items.is_null() {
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
                helpers::expect_cstr_kind(err, c"line", helpers::ApiObjectKind::String, o.kind);
                return;
            }
            let line = helpers::reovim_api_copy_string(o.data.string, arena);
            crate::text::reovim_text_memsub(line.data, 0, b'\n' as _, line.size);
            *dst = line;
        }
        register::reovim_finish_yankreg_from_object(&mut reg, false);
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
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
        helpers::try_leave(&saved, err);
    }
}

fn term_pause(_pause: bool, _data: *mut c_void) {}
fn term_resize(_width: u16, _height: u16, _data: *mut c_void) {}
fn term_resume(_data: *mut c_void) {}
unsafe fn term_write(bytes: *const u8, size: usize, ch: *mut c_void) {
    // SAFETY: Caller supplies a live channel pointer `ch` and readable `bytes[..size]`.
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
    // SAFETY: Caller supplies a live channel pointer `ch` being closed.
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

fn echo_valid(
    opts: &EchoOptions,
    kind: Option<&[u8]>,
    status: Option<&[u8]>,
    id_int: Option<i64>,
    progress: bool,
    err: &mut Error,
) -> bool {
    let has_progress_fields = opts.status.size != 0
        || opts.title.size != 0
        || opts.percent != 0
        || opts.data.size != 0
        || opts.source.size != 0;
    if let Err(err_kind) = validate_echo_fields(
        progress,
        kind,
        has_progress_fields,
        status,
        opts.percent,
        opts.source.size != 0,
    ) {
        match err_kind {
            EchoValidationError::ConflictWithKind(message) => validation(err, &message),
            EchoValidationError::InvalidStatus => {
                helpers::expect_cstr_bytes(err, c"status", b"success|failed|running|cancel", status)
            }
            EchoValidationError::PercentOutOfRange => helpers::set_out_of_range(err, c"percent"),
            EchoValidationError::MissingSource => helpers::set_required(err, c"opts.source"),
        }
        return false;
    }
    if let Some(id_val) = id_int
        && !crate::message::reovim_msg_id_exists(id_val)
    {
        validation(err, format!("Invalid 'id': {id_val}").as_bytes());
        return false;
    }
    true
}
pub(crate) fn echo(chunks: Array, history: bool, opts: &EchoOptions, err: &mut Error) -> Object {
    let parsed = helpers::parse_message(chunks, opts.err, err);
    let message = crate::message::Highlighted {
        size: parsed.size,
        capacity: parsed.capacity,
        items: parsed.items.cast(),
    };
    let mut id = integer(-1);
    // SAFETY: Message printing, verbose/truncate globals, and hl_msg_free run on the main thread.
    unsafe {
        if err.kind != -1 {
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
        let kind_slice = (!kind.is_null()).then(|| helpers::bytes(kind));
        let status_slice = (!opts.status.data.is_null()).then(|| helpers::bytes(opts.status.data));
        let id_int = (helpers::ApiObjectKind::from_raw(opts.id.kind)
            == Some(helpers::ApiObjectKind::Integer))
        .then_some(opts.id.data.integer);
        let progress = kind_slice == Some(b"progress");
        if !echo_valid(opts, kind_slice, status_slice, id_int, progress, err) {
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
            reovim_base::editor_globals::need_wait_return(),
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
            reovim_base::editor_globals::set_need_wait_return(saved_wait);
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

fn redraw_status(wref: LiveWindow<'_>, opts: &RedrawOptions, flush: &mut bool) {
    let win = wref.as_ptr();
    // SAFETY: `wref` is a live `win_T` on the main thread.
    unsafe {
        let mut wmut = wref.raw().as_live_mut();
        if opts.statuscolumn && !wref.read_cstr_bytes(win::STATUSCOLUMN).is_empty() {
            wmut.write(win::NRWIDTH_LINES, 0);
            crate::cursor::viewport::reovim_changed_window_setting(win);
        }
        let view = wref
            .field_ptr(win::GRIDVIEW)
            .cast::<crate::grid::controller::View>();
        let row = (*view).row;
        crate::grid::controller::abi::reovim_grid_win_grid_alloc(win);
        if wref.read(win::LINES_VALID) == 0 || (*view).row != row {
            *flush = true;
        }
        if opts.statusline || opts.winbar {
            if *flush {
                wmut.set_redr_status(true);
            } else {
                hlcore::namespace::win_check_ns_hl(win);
                if opts.winbar {
                    crate::statusline::reovim_win_redr_winbar(win);
                }
                if opts.statusline {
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

fn redraw(opts: &mut RedrawOptions, err: &mut Error) {
    let present = opts.present;
    let win = if present & vim_hf::redraw_bits()[0] != 0 {
        let Some(w) = helpers::find_window_live(opts.win, err) else {
            return;
        };
        Some(w)
    } else {
        None
    };
    let buf = if present & vim_hf::redraw_bits()[1] != 0 {
        if win.is_some() {
            validation(err, b"cannot use both 'buf' and 'win'");
            return;
        }
        let Some(b) = helpers::find_buffer_live(opts.buf, err) else {
            return;
        };
        Some(b)
    } else {
        None
    };
    if present.count_ones() <= u32::from(win.is_some()) + u32::from(buf.is_some()) {
        validation(err, b"at least one action required");
        return;
    }
    // SAFETY: Screen/window/buffer redraw globals run on the main thread.
    unsafe {
        let s = Screen;
        let has_valid = present & vim_hf::redraw_bits()[2] != 0;
        let has_range = present & vim_hf::redraw_bits()[3] != 0;
        if has_valid {
            let kind = if opts.valid { UPD_VALID } else { UPD_NOT_VALID };
            if let Some(w) = win {
                screen::reovim_redraw_later(w.as_ptr(), kind);
            } else if let Some(b) = buf {
                screen::reovim_redraw_buf_later(b.raw(), kind);
            } else {
                screen::reovim_redraw_all_later(kind);
            }
        }
        if has_range {
            let range = opts.range;
            let range_items = if range.size == 0 || range.items.is_null() {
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
            if let Some(rbuf) = win
                .and_then(|w| w.read_linked::<BufferTag>(win::BUFFER))
                .or(buf)
                .or_else(crate::value::window::host::curbuf_live)
            {
                let (begin, end) = clamp_redraw_range(begin_raw, end_raw, rbuf.line_count());
                if begin < end {
                    screen::reovim_redraw_buf_range_later(rbuf.raw(), 1 + begin, end);
                }
            }
        }
        if has_valid || has_range {
            opts.flush = if present & vim_hf::redraw_bits()[4] != 0 {
                opts.flush
            } else {
                true
            };
        }
        let mut flush_ui = opts.flush;
        if opts.tabline {
            if reovim_base::editor_globals::redraw_tabline()
                && crate::value::window::host::firstwin_live()
                    .is_some_and(|fw| fw.read(win::LINES_VALID) == 0)
            {
                opts.flush = true;
            } else {
                crate::statusline::reovim_draw_tabline();
            }
            flush_ui = true;
        }
        let saved_lazy = *s.lazyredraw() != 0;
        let saved_disabled = reovim_base::editor_globals::redrawing_disabled();
        reovim_base::editor_globals::set_redrawing_disabled(0);
        *s.lazyredraw().cast_mut() = 0;
        if opts.statuscolumn || opts.statusline || opts.winbar {
            let mut flush_flag = opts.flush;
            if let Some(wref) = win {
                redraw_status(wref, opts, &mut flush_flag);
            } else if let Some(ct) = crate::value::window::host::curtab_live() {
                for wref in tab_windows_live(ct) {
                    if buf.is_none_or(|b| wref.read(win::BUFFER) == b.as_ptr()) {
                        redraw_status(wref, opts, &mut flush_flag);
                    }
                }
            }
            opts.flush = flush_flag;
            flush_ui = true;
        }
        let cwin_live = win.or_else(crate::value::window::host::curwin_live);
        let cwin = cwin_live.map_or(ptr::null_mut(), LiveWindow::as_ptr);
        if opts.cursor
            && cwin_live.is_some_and(|w| {
                let view = &*w
                    .field_ptr(win::GRIDVIEW)
                    .cast::<crate::grid::controller::View>();
                view.target.is_null() || !(*view.target).valid
            })
        {
            opts.flush = true;
        }
        if opts.flush
            && !*vim_hf::command_preview()
            && let Some(cw) = crate::value::window::host::curwin_live()
        {
            crate::cursor::viewport::reovim_validate_cursor(cw.as_ptr());
            s.update_topline(cw.raw());
            screen::reovim_update_screen();
        }
        if opts.cursor {
            screen::reovim_setcursor_mayforce(cwin, true);
            flush_ui = true;
        }
        if flush_ui {
            crate::ui::reovim_ui_flush();
        }
        reovim_base::editor_globals::set_redrawing_disabled(saved_disabled);
        *s.lazyredraw().cast_mut() = i32::from(saved_lazy);
    }
}
fn complete_set(index: i64, opts: &CompleteOptions, arena: *mut Arena, err: &mut Error) -> Dict {
    // SAFETY: Popupmenu info and arena dict allocation run on the main thread.
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(arena, 2);
        if crate::input::complete::tail::reovim_get_cot_flags() & COMPLETE_POPUP_FLAG == 0 {
            helpers::set_error(err, 0, b"completeopt option does not include popup");
            return out;
        }
        if opts.present & vim_hf::complete_info_bit() != 0 {
            let info = (!opts.info.data.is_null())
                .then(|| core::ffi::CStr::from_ptr(opts.info.data.cast()));
            let win = crate::popupmenu::reovim_pum_set_info(index as i32, info);
            if let Some(wref) = LiveWindow::from_raw(win) {
                put(
                    &mut out,
                    c"winid",
                    Object {
                        kind: 9,
                        data: ApiData {
                            integer: wref.handle() as i64,
                        },
                    },
                );
                if let Some(bref) = wref.read_linked::<BufferTag>(win::BUFFER) {
                    put(
                        &mut out,
                        c"bufnr",
                        Object {
                            kind: 8,
                            data: ApiData {
                                integer: bref.number() as i64,
                            },
                        },
                    );
                }
            }
        }
        out
    }
}

pub(crate) fn create_buffer(listed: bool, scratch: bool, err: &mut Error) -> i32 {
    // SAFETY: Buffer allocation, memline open, option setup, and autocmds run on the main thread.
    unsafe {
        let mut result = 0;
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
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
            let Some(mut bref) = LiveBufferMut::from_raw(buf) else {
                crate::value::window::eval_retired::reovim_window_block(false);
                break 'create;
            };
            if crate::storage::memline::lifecycle::reovim_storage_open(buf) == 0 {
                crate::value::window::eval_retired::reovim_window_block(false);
                break 'create;
            }
            let tick = bref.as_ref().changedtick();
            bref.write(buf::LAST_TICK, tick);
            bref.write(buf::LAST_INSERT_TICK, tick);
            bref.write(buf::LAST_POPUP_TICK, tick);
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
                debug_assert!(read::<i32>(bref.read(buf::MEMFILE).cast(), MEMFILE_FD) < 0);
                bref.write(buf::SWAPFILE, 0);
                bref.write(buf::MODELINE, 0);
            }
            crate::value::window::eval_retired::reovim_window_block(false);
            let mut reference = window::BufferRef {
                buffer: buf,
                number: bref.read(buf::NUMBER),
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
            result = bref.read(buf::NUMBER);
        }
        helpers::try_leave(&saved, err);
        if result == 0 && err.kind == -1 {
            helpers::set_error(err, 0, b"Failed to create buffer");
        }
        result
    }
}
fn open_terminal(id: i32, opts: &mut TerminalOptions, err: &mut Error) -> i64 {
    let Some(bref) = super::buffer::ensure_loaded(id, err) else {
        return 0;
    };
    let b = bref.as_ptr();
    if b == crate::value::window::host::cmdwin_buffer_ptr() {
        helpers::set_error(
            err,
            0,
            helpers::truncate_at_nul(&crate::startup::globals_retired::e_cmdwin.0),
        );
        return 0;
    }
    // SAFETY: `bref` is a live loaded buffer on the main thread; terminal/channel setup runs on main thread.
    unsafe {
        let mut may_read = true;
        let terminal = bref.read(buf::TERMINAL);
        if !terminal.is_null() {
            if crate::value::window::eval_retired::reovim_buffer_terminal_running(terminal) {
                helpers::set_error(
                    err,
                    0,
                    format!(
                        "Terminal already connected to buffer {}",
                        bref.read(buf::NUMBER)
                    )
                    .as_bytes(),
                );
                return 0;
            }
            window::reovim_buf_close_terminal(b);
            may_read = false;
        }
        let callback = if opts.present & vim_hf::terminal_bits()[0] != 0 {
            let cb = opts.on_input;
            opts.on_input = channel::NO_REF;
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
        let mut options = ptr::read(vim_hf::terminal_callbacks());
        options.data = ch;
        if let Some(cwin) = crate::value::window::host::curwin_live() {
            options.width = (cwin.view_width()
                - crate::cursor::viewport::reovim_win_col_off(cwin.as_ptr()))
            .max(0) as u16;
            options.height = cwin.view_height() as u16;
        }
        options.force_crlf = opts.present & vim_hf::terminal_bits()[1] == 0 || opts.force_crlf;
        let mut contents = crate::decoration::NativeVec::<u8> {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if may_read {
            window::reovim_read_buffer_into(
                b,
                1,
                bref.read(buf::LINES),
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

unsafe fn statusline_highlight(
    arena: *mut Arena,
    start: i64,
    group: *const u8,
    combine: *const u8,
    include_combine: bool,
) -> Object {
    // SAFETY: `arena` is null or valid writable; `group` and `combine` are NUL-terminated.
    unsafe {
        let mut info = helpers::reovim_api_arena_dict(arena, 3);
        put(&mut info, c"start", integer(start));
        put(&mut info, c"group", string(cstring(group)));
        let group_items = if include_combine {
            vec![string(cstring(combine)), string(cstring(group))]
        } else {
            vec![string(cstring(group))]
        };
        let groups = helpers::arena_array_from_slice(arena, &group_items);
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
fn resolve_statuscol_hl_ids(
    use_cursorline_hl: bool,
    number_id: i32,
    relativenumber: i32,
    line: i32,
    cursor_line: i32,
    groups: &[i32; 6],
) -> (i32, i32) {
    let scl_id = if use_cursorline_hl {
        groups[0]
    } else {
        groups[1]
    };
    let stc_id = if number_id != 0 {
        number_id
    } else if use_cursorline_hl {
        groups[2]
    } else if relativenumber != 0 {
        if line < cursor_line {
            groups[3]
        } else {
            groups[4]
        }
    } else {
        groups[5]
    };
    (scl_id, stc_id)
}

fn eval_statusline(
    text: String,
    opts: &StatuslineOptions,
    arena: *mut Arena,
    err: &mut Error,
) -> Dict {
    // SAFETY: Statusline evaluation, window/buffer lookup, and arena allocation run on main thread.
    unsafe {
        let text_bytes = if text.size == 0 || text.data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(text.data, text.size)
        };
        if !text_bytes.starts_with(b"%!") {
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
                helpers::set_expected_bytes(err, b"fillchar", b"single character", None);
                return helpers::empty_dict();
            }
            let mut c = 0;
            fill = crate::grid::controller::api_schar(
                opts.fillchar.data,
                &mut c,
                &crate::grid::controller::GridCtl,
            );
        }
        let mut bools = i32::from(opts.winbar) + i32::from(opts.tabline);
        let win_live = if opts.tabline {
            crate::value::window::host::curwin_live()
        } else {
            helpers::find_window_live(opts.win, err)
        };
        let Some(win_live) = win_live else {
            helpers::set_error(err, 0, format!("unknown winid {}", opts.win).as_bytes());
            return helpers::empty_dict();
        };
        let win = win_live.as_ptr();
        let Some(buf_live) = win_live.read_linked::<BufferTag>(win::BUFFER) else {
            return helpers::empty_dict();
        };
        let buf = buf_live.as_ptr();
        let mut line = 0;
        if opts.present & vim_hf::statusline_bits()[1] != 0 {
            line = opts.statuscol_line as i32;
            if line <= 0 || line > buf_live.line_count() {
                helpers::set_out_of_range(err, c"use_statuscol_lnum");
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
            screen::reovim_win_update_cursorline(win_live.raw(), &mut fold);
            let use_cursorline_hl = crate::drawline::reovim_use_cursor_line_highlight(
                win,
                line,
                crate::statusline::status_hf::lines(),
            );
            column.sign_cursorline = if use_cursorline_hl { cursor_id } else { 0 };
            (scl_id, stc_id) = resolve_statuscol_hl_ids(
                use_cursorline_hl,
                number_id,
                win_live.read(win::RELATIVENUMBER),
                line,
                win_live.read(win::CURSOR).line,
                &vim_hf::statusline_groups(),
            );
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
            crate::value::window::host::columns_val()
        } else {
            win_live.read(win::WIDTH)
        };
        let mut out = helpers::reovim_api_arena_dict(arena, 3);
        let mut scratch = [0u8; MAX_PATH_SCRATCH];
        let buffer = scratch.as_mut_ptr();
        let mut records = ptr::null_mut();
        let mut n = 0;
        let mut win_mut = win_live.raw().as_live_mut();
        let saved = win_mut.read(win::CURSORBIND);
        win_mut.write(win::CURSORBIND, 0);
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
        win_mut.write(win::CURSORBIND, saved);
        if opts.highlights {
            let mut values = helpers::arena_array(arena, n + 1);
            let default_window = (!opts.tabline).then_some(win_live.raw());
            let default = helpers::stl(default_window, opts.winbar, stc_id);
            let record_slice = if records.is_null() || n == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(records, n)
            };
            if record_slice
                .first()
                .is_none_or(|first| first.start.is_null() || first.start != buffer)
            {
                append(
                    &mut values,
                    statusline_highlight(arena, 0, default, default, false),
                );
            }
            for r in record_slice.iter().take_while(|r| !r.start.is_null()) {
                let group = if r.user_highlight == 0 {
                    helpers::stl(default_window, opts.winbar, stc_id)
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

// The api/vim.c host table now lives here; remaining C users (api/autocmd.c,
// api/command.c, api/options.c, api/deprecated.c) take its address only.
use crate::fold::retired::entry_fold_info as fold_info;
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

fn process_info(pid: i32, arena: *mut Arena) -> Dict {
    #[cfg(windows)]
    {
        // SAFETY: Caller supplies valid `arena` on the main thread.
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
fn process_fallback_log() {}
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

macro_rules! api_entry {
    ($name:literal,$fn:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the Neovim API entry point contract of the retired api/vim.c.
        #[allow(non_snake_case)]
        pub unsafe fn $fn($($arg:$ty),*)->$ret { $body }
    };
    ($name:literal,$fn:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the Neovim API entry point contract of the retired api/vim.c.
        #[allow(non_snake_case)]
        pub unsafe fn $fn($($arg:$ty),*)->$ret {
            // SAFETY: Neovim API caller satisfies the retired `api/vim.c` entry-point contract.
            unsafe { $body }
        }
    };
}
macro_rules! api_entry_export {
    ($name:literal,$fn:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the Neovim API entry point contract of the retired api/vim.c.
        #[allow(non_snake_case)]
        #[unsafe(export_name = $name)]
        pub unsafe extern "C" fn $fn($($arg:$ty),*)->$ret { $body }
    };
    ($name:literal,$fn:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the Neovim API entry point contract of the retired api/vim.c.
        #[allow(non_snake_case)]
        #[unsafe(export_name = $name)]
        pub unsafe extern "C" fn $fn($($arg:$ty),*)->$ret {
            // SAFETY: Neovim API caller satisfies the retired `api/vim.c` entry-point contract.
            unsafe { $body }
        }
    };
}
api_entry!("nvim_get_hl_id_by_name",nvim_get_hl_id_by_name,safe,(name:String)->i64,get_highlight_id(name));
api_entry!("nvim_get_hl",nvim_get_hl,(ns:i64,opts:*const u8,arena:*mut Arena,err:*mut Error)->Dict,get_highlight(ns,opts,arena,&mut *err));
api_entry_export!("nvim_set_hl",nvim_set_hl,(id:u64,ns:i64,name:String,opts:*mut hlcore::dictionary::KeyHighlight,err:*mut Error)->(),set_highlight(id,ns,name,&mut *opts,&mut *err));
api_entry!("nvim_get_hl_ns",nvim_get_hl_ns,(opts:*const NamespaceOptions,err:*mut Error)->i64,get_highlight_ns(&*opts,&mut *err));
api_entry!("nvim_set_hl_ns",nvim_set_hl_ns,(ns:i64,err:*mut Error)->(),set_highlight_ns(ns,&mut *err));
api_entry!("nvim_set_hl_ns_fast",nvim_set_hl_ns_fast,(ns:i64,err:*mut Error)->(),set_highlight_ns_fast(ns,&mut *err));
api_entry!("nvim_feedkeys",nvim_feedkeys,safe,(keys:String,mode:String,escape:bool)->(),feedkeys(keys,mode,escape));
api_entry_export!("nvim_input",nvim_input,safe,(id:u64,keys:String)->i64,input(id,keys));
api_entry!("nvim_input_mouse",nvim_input_mouse,(button:String,action:String,modifier:String,grid:i64,row:i64,col:i64,err:*mut Error)->(),input_mouse(button,action,modifier,grid,row,col,&mut *err));
api_entry!("nvim_replace_termcodes",nvim_replace_termcodes,safe,(text:String,from_part:bool,do_lt:bool,special:bool)->String,replace_termcodes(text,from_part,do_lt,special));
api_entry_export!("nvim_exec_lua",nvim_exec_lua,(code:String,args:Array,arena:*mut Arena,err:*mut Error)->Object,lua_exec(code,args,arena,&mut *err));
api_entry!("nvim__exec_lua_fast",nvim__exec_lua_fast,(code:String,args:Array,arena:*mut Arena,err:*mut Error)->Object,lua_exec(code,args,arena,&mut *err));
api_entry!("nvim_strwidth",nvim_strwidth,(text:String,err:*mut Error)->i64,{
    let bytes = if text.size > i32::MAX as usize {
        None
    } else if text.data.is_null() || text.size == 0 {
        Some(&[][..])
    } else {
        Some(core::slice::from_raw_parts(text.data, text.size))
    };
    strwidth(bytes, &mut *err)
});
api_entry!("nvim_list_runtime_paths",nvim_list_runtime_paths,(arena:*mut Arena,err:*mut Error)->Array,runtime_paths(arena,&mut *err));
api_entry!("nvim__runtime_inspect",nvim__runtime_inspect,(arena:*mut Arena)->Array,runtime_inspect(arena));
api_entry!("nvim_get_runtime_file",nvim_get_runtime_file,(name:String,all:bool,arena:*mut Arena,err:*mut Error)->Array,runtime_file(name,all,arena,&mut *err));
api_entry!("nvim__get_lib_dir",nvim__get_lib_dir,safe,()->String,lib_dir());
api_entry!("nvim__get_runtime",nvim__get_runtime,(patterns:Array,all:bool,opts:*const RuntimeOptions,arena:*mut Arena,err:*mut Error)->Array,runtime_named(patterns,all,&*opts,arena,&mut *err));
api_entry!("nvim_get_current_line",nvim_get_current_line,(arena:*mut Arena,err:*mut Error)->String,get_current_line(arena,&mut *err));
api_entry!("nvim_set_current_line",nvim_set_current_line,(line:String,arena:*mut Arena,err:*mut Error)->(),set_current_line(line,arena,&mut *err));
api_entry!("nvim_del_current_line",nvim_del_current_line,(arena:*mut Arena,err:*mut Error)->(),del_current_line(arena,&mut *err));
api_entry!("nvim_get_var",nvim_get_var,(name:String,arena:*mut Arena,err:*mut Error)->Object,get_var(name,arena,&mut *err));
api_entry!("nvim_set_var",nvim_set_var,(name:String,o:Object,err:*mut Error)->(),set_var(name,o,&mut *err));
api_entry!("nvim_del_var",nvim_del_var,(name:String,err:*mut Error)->(),del_var(name,&mut *err));
api_entry_export!("nvim_get_vvar",nvim_get_vvar,(name:String,arena:*mut Arena,err:*mut Error)->Object,get_vvar(name,arena,&mut *err));
api_entry!("nvim_set_vvar",nvim_set_vvar,(name:String,o:Object,err:*mut Error)->(),set_vvar(name,o,&mut *err));
api_entry!("nvim_echo",nvim_echo,(chunks:Array,history:bool,opts:*const EchoOptions,err:*mut Error)->Object,echo(chunks,history,&*opts,&mut *err));
api_entry!("nvim_list_bufs",nvim_list_bufs,safe,(arena:*mut Arena)->Array,list_buffers(arena));
api_entry!("nvim_get_current_buf",nvim_get_current_buf,safe,()->i32,get_current_buffer());
api_entry!("nvim_set_current_buf",nvim_set_current_buf,(id:i32,err:*mut Error)->(),set_current_buffer(id,&mut *err));
api_entry!("nvim_list_wins",nvim_list_wins,safe,(arena:*mut Arena)->Array,list_windows(arena));
api_entry!("nvim_get_current_win",nvim_get_current_win,safe,()->i32,get_current_window());
api_entry!("nvim_set_current_win",nvim_set_current_win,(id:i32,err:*mut Error)->(),set_current_window(id,&mut *err));
api_entry!("nvim_create_buf",nvim_create_buf,(listed:bool,scratch:bool,err:*mut Error)->i32,create_buffer(listed,scratch,&mut *err));
api_entry!("nvim_open_term",nvim_open_term,(id:i32,opts:*mut TerminalOptions,err:*mut Error)->i64,open_terminal(id,&mut *opts,&mut *err));
api_entry!("nvim_chan_send",nvim_chan_send,(chan:i64,data:String,err:*mut Error)->(),channel_send(chan,data,&mut *err));
api_entry_export!("nvim_list_tabpages",nvim_list_tabpages,safe,(arena:*mut Arena)->Array,list_tabs(arena));
api_entry!("nvim_get_current_tabpage",nvim_get_current_tabpage,safe,()->i32,get_current_tab());
api_entry!("nvim_set_current_tabpage",nvim_set_current_tabpage,(id:i32,err:*mut Error)->(),set_current_tab(id,&mut *err));
api_entry!("nvim_paste",nvim_paste,(id:u64,data:String,crlf:bool,phase:i64,arena:*mut Arena,err:*mut Error)->bool,paste(id,data,crlf,phase,arena,&mut *err));
api_entry!("nvim_put",nvim_put,(lines:Array,type_:String,after:bool,follow:bool,arena:*mut Arena,err:*mut Error)->(),put_text(lines,type_,after,follow,arena,&mut *err));
api_entry!("nvim_get_color_by_name",nvim_get_color_by_name,safe,(name:String)->i64,color(name));
api_entry!("nvim_get_color_map",nvim_get_color_map,safe,(arena:*mut Arena)->Dict,color_map(arena));
api_entry!("nvim_get_context",nvim_get_context,(opts:*const ContextOptions,arena:*mut Arena,err:*mut Error)->Dict,get_context(&*opts,arena,&mut *err));
api_entry!("nvim_load_context",nvim_load_context,(d:Dict,err:*mut Error)->Object,load_context(d,&mut *err));
api_entry_export!("nvim_get_mode",nvim_get_mode,safe,(arena:*mut Arena)->Dict,get_mode(arena));
api_entry!("nvim_get_keymap",nvim_get_keymap,safe,(mode:String,arena:*mut Arena)->Array,get_keymap(mode,arena));
api_entry!("nvim_set_keymap",nvim_set_keymap,(id:u64,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,err:*mut Error)->(),set_keymap(id,mode,lhs,rhs,&mut *opts,&mut *err));
api_entry!("nvim_del_keymap",nvim_del_keymap,(id:u64,mode:String,lhs:String,err:*mut Error)->(),del_keymap(id,mode,lhs,&mut *err));
api_entry_export!("nvim_get_api_info",nvim_get_api_info,safe,(id:u64,arena:*mut Arena)->Array,api_info(id,arena));
api_entry_export!("nvim_set_client_info",nvim_set_client_info,safe,(id:u64,name:String,version:Dict,type_:String,methods:Dict,attributes:Dict,arena:*mut Arena,_err:*mut Error)->(),client_info(id,name,version,type_,methods,attributes,arena));
api_entry_export!("nvim__chan_set_detach",nvim__chan_set_detach,(id:u64,detach:bool,err:*mut Error)->(),channel_detach(id,detach,&mut *err));
api_entry_export!("nvim_get_chan_info",nvim_get_chan_info,safe,(id:u64,chan:i64,arena:*mut Arena,_err:*mut Error)->Dict,channel_info(id,chan,arena));
api_entry!("nvim_list_chans",nvim_list_chans,(arena:*mut Arena)->Array,list_channels(arena));
api_entry!("nvim__id",nvim__id,(o:Object,arena:*mut Arena)->Object,identity(o,arena));
api_entry!("nvim__id_array",nvim__id_array,(a:Array,arena:*mut Arena)->Array,identity_array(a,arena));
api_entry!("nvim__id_dict",nvim__id_dict,(d:Dict,arena:*mut Arena)->Dict,identity_dict(d,arena));
api_entry!("nvim__id_float",nvim__id_float,safe,(f:f64)->f64,identity_float(f));
api_entry!("nvim__stats",nvim__stats,safe,(arena:*mut Arena)->Dict,stats(arena));
api_entry_export!("nvim_list_uis",nvim_list_uis,safe,(arena:*mut Arena)->Array,list_uis(arena));
api_entry!("nvim_get_proc_children",nvim_get_proc_children,(pid:i64,arena:*mut Arena,err:*mut Error)->Array,proc_children(pid,arena,&mut *err));
api_entry!("nvim_get_proc",nvim_get_proc,(pid:i64,arena:*mut Arena,err:*mut Error)->Object,proc_info(pid,arena,&mut *err));
api_entry_export!("nvim_select_popupmenu_item",nvim_select_popupmenu_item,safe,(item:i64,insert:bool,finish:bool,opts:*mut c_void,err:*mut Error)->(),select_popup(item,insert,finish,opts,err));
api_entry!("nvim__inspect_cell",nvim__inspect_cell,(grid:i64,row:i64,col:i64,arena:*mut Arena,err:*mut Error)->Array,inspect_cell(grid,row,col,arena,&mut *err));
api_entry!("nvim__screenshot",nvim__screenshot,safe,(path:String)->(),screenshot(path));
api_entry!("nvim__invalidate_glyph_cache",nvim__invalidate_glyph_cache,safe,()->(),invalidate_glyphs());
api_entry!("nvim__unpack",nvim__unpack,(text:String,arena:*mut Arena,err:*mut Error)->Object,unpack(text,arena,&mut *err));
api_entry!("nvim_del_mark",nvim_del_mark,(name:String,err:*mut Error)->bool,{
    let name_bytes = (!name.data.is_null()).then(|| {
        if name.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(name.data, name.size)
        }
    });
    del_mark(name, name_bytes, &mut *err)
});
api_entry!("nvim_get_mark",nvim_get_mark,(name:String,opts:*mut c_void,arena:*mut Arena,err:*mut Error)->Array,{
    let name_bytes = (!name.data.is_null()).then(|| {
        if name.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(name.data, name.size)
        }
    });
    get_mark(name_bytes, opts, arena, &mut *err)
});
api_entry!("nvim_eval_statusline",nvim_eval_statusline,(text:String,opts:*const StatuslineOptions,arena:*mut Arena,err:*mut Error)->Dict,eval_statusline(text,&*opts,arena,&mut *err));
api_entry!("nvim__redraw",nvim__redraw,(opts:*mut RedrawOptions,err:*mut Error)->(),redraw(&mut *opts,&mut *err));
/// # Safety
/// Retains the Neovim API entry point contract of the retired api/vim.c.
pub unsafe extern "C" fn nvim_set_current_dir(dir: String, err: *mut Error) {
    let mut scratch = [0u8; MAX_PATH_SCRATCH];
    // SAFETY: Caller supplies a valid `ApiString` (`dir`) and writable `Error` pointer.
    let (dir_bytes, err_ref) = unsafe {
        let bytes = if dir.size != 0 && !dir.data.is_null() {
            core::slice::from_raw_parts(dir.data, dir.size)
        } else {
            &[]
        };
        (bytes, &mut *err)
    };
    current_dir(dir_bytes, &mut scratch, err_ref);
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
    // SAFETY: Caller supplies valid `CompleteOptions` and writable `Error` pointers.
    let (opts_ref, err_ref) = unsafe { (&*opts, &mut *err) };
    complete_set(index, opts_ref, arena, err_ref)
}

macro_rules! native_callback {
    (safe $name:ident,$kernel:ident,($($arg:ident:$ty:ty),*))=>{
        /// # Safety
        /// Terminal retains the canonical registered API host and channel lifetime.
        pub unsafe extern "C" fn $name($($arg:$ty),*) { $kernel($($arg),*) }
    };
    ($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*))=>{
        /// # Safety
        /// Terminal retains the canonical registered API host and channel lifetime.
        pub unsafe extern "C" fn $name($($arg:$ty),*) {
            // SAFETY: Terminal callback caller satisfies channel lifetime invariants.
            unsafe { $kernel($($arg),*) }
        }
    };
}
native_callback!(safe reovim_api_vim_term_pause_native,term_pause,(pause:bool,ch:*mut c_void));
native_callback!(reovim_api_vim_term_write_native,term_write,(bytes:*const u8,size:usize,ch:*mut c_void));
native_callback!(safe reovim_api_vim_term_resize_native,term_resize,(width:u16,height:u16,ch:*mut c_void));
native_callback!(safe reovim_api_vim_term_resume_native,term_resume,(ch:*mut c_void));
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

    #[test]
    fn mark_name_validator_accepts_uppercase_and_digits_only() {
        assert!(super::validate_mark_name(b"A").is_ok());
        assert!(super::validate_mark_name(b"0").is_ok());
        assert_eq!(
            super::validate_mark_name(b""),
            Err(c"mark name (must be a single char)")
        );
        assert_eq!(
            super::validate_mark_name(b"AB"),
            Err(c"mark name (must be a single char)")
        );
        assert_eq!(
            super::validate_mark_name(b"a"),
            Err(c"mark name (must be file/uppercase)")
        );
    }

    #[test]
    fn missing_var_error_and_cstr_literal_preserve_expected_bytes() {
        assert_eq!(
            super::format_missing_var_error(Some(b"foo")),
            b"Key not found: foo"
        );
        assert_eq!(
            super::format_missing_var_error(None),
            b"Key not found: (null)"
        );
        let empty = super::cstr_literal(c"");
        assert!(!empty.data.is_null());
        assert_eq!(empty.size, 0);
        let non_empty = super::cstr_literal(c"return vim.paste(...)");
        assert!(!non_empty.data.is_null());
        assert_eq!(non_empty.size, b"return vim.paste(...)".len());
    }

    #[test]
    fn parse_mouse_modifiers_and_statuscol_hl_ids_are_safe_rust() {
        assert_eq!(super::parse_mouse_modifiers(b""), Ok(0));
        assert_eq!(super::parse_mouse_modifiers(b"-"), Ok(0));
        assert_eq!(super::parse_mouse_modifiers(b"Z"), Err(b'Z'));

        let groups = [10, 20, 30, 40, 50, 60];
        assert_eq!(
            super::resolve_statuscol_hl_ids(true, 99, 1, 5, 10, &groups),
            (10, 99)
        );
        assert_eq!(
            super::resolve_statuscol_hl_ids(true, 0, 1, 5, 10, &groups),
            (10, 30)
        );
        assert_eq!(
            super::resolve_statuscol_hl_ids(false, 0, 1, 5, 10, &groups),
            (20, 40)
        );
        assert_eq!(
            super::resolve_statuscol_hl_ids(false, 0, 1, 10, 10, &groups),
            (20, 50)
        );
        assert_eq!(
            super::resolve_statuscol_hl_ids(false, 0, 0, 5, 10, &groups),
            (20, 60)
        );
    }

    #[test]
    fn strwidth_rejects_oversized_and_valid_mark_bytes_validates() {
        let mut err = super::Error {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        assert_eq!(super::strwidth(None, &mut err), 0);
        assert_eq!(err.kind, 1);
        super::helpers::clear_error_ref(&mut err);

        assert!(super::valid_mark_bytes(Some(b"A"), &mut err));
        assert_eq!(err.kind, -1);

        assert!(!super::valid_mark_bytes(None, &mut err));
        assert_eq!(err.kind, 1);
        super::helpers::clear_error_ref(&mut err);
    }
}
