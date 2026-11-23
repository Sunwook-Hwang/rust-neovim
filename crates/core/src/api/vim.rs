//! Editor APIs compose canonical owners; callbacks retain Native ordering and lifetimes.
#![allow(clippy::too_many_arguments)]
use super::{
    converter,
    helpers::{self, Host as HelpersHost},
};
use crate::{
    allocation::{self, Arena},
    command::normal::{self, NormalCommandHost},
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
    lua::converter::executor,
    screen::{self, ScreenHost},
    value::{
        self,
        context::{self, Context, ContextHost},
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
#[repr(C)]
pub struct Host {
    pub helpers: *const HelpersHost,
    pub windows: *const WindowHost,
    pub channels: *const channel::Host,
    pub context: *const ContextHost,
    pub input: *const os::OsHost,
    pub state: *const state::StateHost,
    pub lua: *const executor::RuntimeHost,
    pub buffer_handle: usize,
    pub autoload: unsafe extern "C" fn(*const u8, usize, bool) -> bool,
    pub context_types_bit: u64,
    pub context_all: *const i32,
    pub mode_capacity: usize,
    pub stats: *const Stats,
    pub arena_alloc_count: *const usize,
    pub query_parse_count: *const u64,
    pub highlights: *const GroupHost,
    pub internal_call_mask: u64,
    pub invalid_channel: *const u8,
    pub process_children: unsafe extern "C" fn(i32, *mut *mut i32, *mut usize) -> i32,
    pub process_info: unsafe extern "C" fn(i32, *mut Arena) -> Dict,
    pub windows_platform: bool,
    pub process_fallback_log: unsafe extern "C" fn(),
    pub keys: *const KeyHost,
    pub mapping: *const mapping::MappingHost,
    pub buffers: *const buffer::BufferHost,
    pub highlight_core: *const hlcore::Host,
    pub screen: *const ScreenHost,
    pub ns_win_bit: u64,
    pub hl_update_bit: u64,
    pub hl_url_bit: u64,
    pub not_valid: i32,
    pub mouse_codes: [i32; 12],
    pub term_flags: [i32; 3],
    pub remap: [i32; 2],
    pub compatibility: *const *mut u8,
    pub input_busy: *const i32,
    pub normal_busy: *mut i32,
    pub suspend_resume: unsafe extern "C-unwind" fn(bool),
    pub normal: *const NormalCommandHost,
    pub key_special: [i32; 3],
    pub key_allocate: crate::text::Alloc,
    pub grids: *const crate::grid::controller::Host,
    pub buffer_action: i32,
    pub buffer_first: i32,
    pub runtime_flags: [i32; 2],
    pub source: unsafe extern "C" fn(*const u8, bool, i32, *mut i32) -> i32,
    pub source_none: i32,
    pub max_path: usize,
    pub cd_global: i32,
    pub directory: *const crate::command::directories::DirectoryHost,
    // Temporary cross-API services close when api/buffer.c is ported in this same goal.
    pub ui: *const crate::ui::UiHost,
    pub popup: *const crate::popupmenu::Host,
    pub allocated_grid: usize,
    pub max_schar: usize,
    pub screenshot: unsafe extern "C" fn(String),
    pub clear_redraw: i32,
    pub marks: *const value::marks::MarkHost,
    pub paste_cancelled: *mut bool,
    pub buffer_terminal: usize,
    pub streamed_paste: unsafe extern "C" fn(*mut c_void, bool),
    pub registers: *const register::RegisterHost,
    pub put_end: i32,
    pub messages: *const crate::message::Host,
    pub no_wait_return: *mut i32,
    pub textlock: *mut i32,
    pub redraw_bits: [u64; 5],
    pub valid_redraw: i32,
    pub command_preview: *const bool,
    pub complete_info_bit: u64,
    pub complete_popup_flag: u32,
    pub storage: *const crate::storage::memline::lifecycle::LifecycleHost,
    pub new_buffer_flags: [i32; 3],
    pub copy_buffer_flags: i32,
    pub changedticks: [usize; 3],
    pub swap_file: usize,
    pub modeline: usize,
    pub memfile_fd: usize,
    pub scratch_option_ids: [i32; 2],
    pub local_option: i32,
    pub buffer_option_scope: i32,
    pub new_buffer_events: [i32; 2],
    pub command_buffer: *const *mut c_void,
    pub command_window_error: *const u8,
    pub terminal_bits: [u64; 2],
    pub internal_stream_kind: i32,
    pub terminal_callbacks: *const channel::TerminalOptions,
    pub terminal_open: unsafe extern "C" fn(*mut *mut c_void, *mut c_void),
    pub statusline_bits: [u64; 3],
    pub statusline_groups: [i32; 6],
    pub fold_info: unsafe extern "C" fn(*mut c_void, i32) -> crate::screen::FoldInfo,
}
unsafe fn read<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { p.byte_add(offset).cast::<T>().read() }
}
pub(crate) fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
pub(crate) fn boolean(b: bool) -> Object {
    Object {
        kind: 1,
        data: ApiData { boolean: b },
    }
}
pub(crate) fn string(s: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string: s },
    }
}
pub(crate) fn dictionary(d: Dict) -> Object {
    Object {
        kind: 6,
        data: ApiData { dict: d },
    }
}
unsafe fn cstring(p: *const u8) -> String {
    unsafe {
        String {
            data: p.cast_mut(),
            size: if p.is_null() {
                0
            } else {
                CStr::from_ptr(p.cast()).count_bytes()
            },
        }
    }
}
pub(crate) unsafe fn append(a: &mut Array, o: Object) {
    unsafe {
        assert!(a.size < a.capacity);
        a.items.add(a.size).write(o);
        a.size += 1;
    }
}
pub(crate) unsafe fn put(d: &mut Dict, key: &'static CStr, o: Object) {
    unsafe {
        assert!(d.size < d.capacity);
        d.items.add(d.size).write(Pair {
            key: cstring(key.as_ptr().cast()),
            value: o,
        });
        d.size += 1;
    }
}
unsafe fn validation(h: &Host, err: *mut Error, message: &[u8]) {
    unsafe { helpers::set_error(&*h.helpers, err, 1, message) }
}
unsafe fn invalid_integer(h: &Host, err: *mut Error, name: &'static CStr, n: i64) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            h.helpers,
            err,
            name.as_ptr().cast(),
            ptr::null(),
            n,
            false,
        )
    }
}
unsafe fn get_var(h: &Host, name: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        let helpers = &*h.helpers;
        let mut item = value::reovim_tv_dict_find(
            helpers.values,
            (*(*h.helpers).evaluator).global_dict,
            name.data,
            name.size as isize,
        );
        if item.is_null() {
            let found = (h.autoload)(name.data, name.size, false)
                && !crate::ex_eval::reovim_aborting((*(*h.helpers).exceptions).primitive);
            if !found {
                return missing_var(h, name, err);
            }
            // Autoload can replace the dictionary and its entries. Never retain a pre-callback slot.
            item = value::reovim_tv_dict_find(
                helpers.values,
                (*(*h.helpers).evaluator).global_dict,
                name.data,
                name.size as isize,
            );
        }
        if item.is_null() {
            return missing_var(h, name, err);
        }
        converter::reovim_api_vim_to_object(
            h.helpers,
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
            h.helpers,
            (*(*h.helpers).evaluator).global_dict,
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
            h.helpers,
            (*(*h.helpers).evaluator).global_dict,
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
            h.helpers,
            (*(*h.helpers).evaluator).vim_dict,
            name,
            arena,
            err,
        )
    }
}
unsafe fn set_vvar(h: &Host, name: String, o: Object, err: *mut Error) {
    unsafe {
        helpers::reovim_api_dict_set_var(
            h.helpers,
            (*(*h.helpers).evaluator).vim_dict,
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
        let w = &*h.windows;
        let mut n = 0;
        let mut b = *w.first_buffer;
        while !b.is_null() {
            n += 1;
            b = read(b, w.buffer_next);
        }
        let mut out = helpers::reovim_api_arena_array(h.helpers, arena, n);
        b = *w.first_buffer;
        while !b.is_null() {
            append(
                &mut out,
                Object {
                    kind: 8,
                    data: ApiData {
                        integer: read::<i32>(b, h.buffer_handle) as i64,
                    },
                },
            );
            b = read(b, w.buffer_next);
        }
        out
    }
}
unsafe fn first_window(w: &WindowHost, tab: *mut c_void) -> *mut c_void {
    unsafe {
        if tab == *w.current_tab {
            *w.first_win
        } else {
            read(tab, w.tab_first)
        }
    }
}
unsafe fn list_windows(h: &Host, arena: *mut Arena) -> Array {
    unsafe {
        let w = &*h.windows;
        let mut n = 0;
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            let mut win = first_window(w, tab);
            while !win.is_null() {
                n += 1;
                win = read(win, w.win_next);
            }
            tab = read(tab, w.tab_next);
        }
        let mut out = helpers::reovim_api_arena_array(h.helpers, arena, n);
        tab = *w.first_tab;
        while !tab.is_null() {
            let mut win = first_window(w, tab);
            while !win.is_null() {
                append(
                    &mut out,
                    Object {
                        kind: 9,
                        data: ApiData {
                            integer: read::<i32>(win, w.win_handle) as i64,
                        },
                    },
                );
                win = read(win, w.win_next);
            }
            tab = read(tab, w.tab_next);
        }
        out
    }
}
unsafe fn list_tabs(h: &Host, arena: *mut Arena) -> Array {
    unsafe {
        let w = &*h.windows;
        let mut n = 0;
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            n += 1;
            tab = read(tab, w.tab_next);
        }
        let mut out = helpers::reovim_api_arena_array(h.helpers, arena, n);
        tab = *w.first_tab;
        while !tab.is_null() {
            append(
                &mut out,
                Object {
                    kind: 10,
                    data: ApiData {
                        integer: read::<i32>(tab, w.tab_handle) as i64,
                    },
                },
            );
            tab = read(tab, w.tab_next);
        }
        out
    }
}
unsafe fn get_current_buffer(h: &Host) -> i32 {
    unsafe { read(*(*h.windows).current_buf, h.buffer_handle) }
}
unsafe fn get_current_window(h: &Host) -> i32 {
    unsafe { read(*(*h.windows).current_win, (*h.windows).win_handle) }
}
unsafe fn get_current_tab(h: &Host) -> i32 {
    unsafe { read(*(*h.windows).current_tab, (*h.windows).tab_handle) }
}
unsafe fn get_context(
    h: &Host,
    opts: *const ContextOptions,
    arena: *mut Arena,
    err: *mut Error,
) -> Dict {
    unsafe {
        let types = if (*opts).present & h.context_types_bit != 0 {
            (*opts).types
        } else {
            helpers::empty_array()
        };
        let mut flags = if types.size == 0 { *h.context_all } else { 0 };
        for i in 0..types.size {
            let o = *types.items.add(i);
            if o.kind != 4 {
                continue;
            }
            let s = o.data.string;
            if s.data.is_null() {
                helpers::reovim_api_api_err_invalid(
                    h.helpers,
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
                        h.helpers,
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
        context::reovim_ctx_save(&mut ctx, flags, h.context);
        let out = context::reovim_ctx_to_dict(&mut ctx, arena, h.context);
        context::reovim_ctx_free(&mut ctx, h.context);
        out
    }
}
unsafe fn load_context(h: &Host, d: Dict, err: *mut Error) -> Object {
    unsafe {
        let mut ctx: Context = mem::zeroed();
        let emsg = (*h.helpers).emsg;
        let saved = *emsg;
        *emsg = 0;
        context::reovim_ctx_from_dict(d, &mut ctx, err, h.context);
        if (*err).kind == -1 {
            context::reovim_ctx_restore(&mut ctx, *h.context_all, h.context);
        }
        context::reovim_ctx_free(&mut ctx, h.context);
        *emsg = saved;
        helpers::nil()
    }
}
unsafe fn get_mode(h: &Host, arena: *mut Arena) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(h.helpers, arena, 2);
        let text =
            allocation::reovim_arena_alloc(arena, h.mode_capacity, false, (*h.helpers).allocation)
                .cast::<u8>();
        state::reovim_get_mode(text, h.state);
        let blocking = os::reovim_input_blocking(h.input);
        put(&mut out, c"mode", string(cstring(text)));
        put(&mut out, c"blocking", boolean(blocking));
        out
    }
}
unsafe fn api_info(h: &Host, id: u64, arena: *mut Arena) -> Array {
    unsafe {
        let mut out = helpers::reovim_api_arena_array(h.helpers, arena, 2);
        assert!(id <= i64::MAX as u64);
        append(&mut out, integer(id as i64));
        append(&mut out, helpers::reovim_api_api_metadata(h.helpers));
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
            let mut v = helpers::reovim_api_arena_dict(h.helpers, arena, version.size + 1);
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
            helpers::reovim_api_copy_dict(h.helpers, info, ptr::null_mut()),
            (*h.channels).rpc,
        );
    }
}
unsafe fn channel_detach(h: &Host, id: u64, detach: bool, err: *mut Error) {
    unsafe {
        let ch = channel::find(id, &*h.channels);
        if ch.is_null() {
            validation(h, err, helpers::bytes(h.invalid_channel));
            return;
        }
        ch.byte_add((*h.channels).detach)
            .cast::<bool>()
            .write(detach);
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
        if chan == 0 && id & h.internal_call_mask == 0 {
            assert!(id <= i64::MAX as u64);
            chan = id as i64;
        }
        channel::reovim_channel_channel_info(chan as u64, arena, h.channels)
    }
}
unsafe fn list_channels(h: &Host, arena: *mut Arena) -> Array {
    unsafe { channel::reovim_channel_channel_all_info(arena, h.channels) }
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
            h.channels,
        );
        if !error.is_null() {
            validation(h, err, helpers::bytes(error));
        }
    }
}
unsafe fn identity(h: &Host, o: Object, arena: *mut Arena) -> Object {
    unsafe { helpers::reovim_api_copy_object(h.helpers, o, arena) }
}
unsafe fn identity_array(h: &Host, a: Array, arena: *mut Arena) -> Array {
    unsafe { helpers::reovim_api_copy_array(h.helpers, a, arena) }
}
unsafe fn identity_dict(h: &Host, d: Dict, arena: *mut Arena) -> Dict {
    unsafe { helpers::reovim_api_copy_dict(h.helpers, d, arena) }
}
unsafe fn identity_float(_h: &Host, f: f64) -> f64 {
    f
}
unsafe fn stats(h: &Host, arena: *mut Arena) -> Dict {
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(h.helpers, arena, 6);
        put(&mut out, c"fsync", integer((*h.stats).fsync));
        put(&mut out, c"log_skip", integer((*h.stats).log_skip as i64));
        put(
            &mut out,
            c"lua_refcount",
            integer(executor::reovim_lua_ref_count(h.lua) as i64),
        );
        put(&mut out, c"redraw", integer((*h.stats).redraw));
        put(
            &mut out,
            c"arena_alloc_count",
            integer(*h.arena_alloc_count as i64),
        );
        put(
            &mut out,
            c"ts_query_parse_count",
            integer(*h.query_parse_count as i64),
        );
        out
    }
}
unsafe fn color(h: &Host, name: String) -> i64 {
    unsafe {
        let mut index = 0;
        highlight_group::reovim_name_to_color(name.data, &mut index, h.highlights) as i64
    }
}
unsafe fn color_map(h: &Host, arena: *mut Arena) -> Dict {
    unsafe {
        let mut out =
            helpers::reovim_api_arena_dict(h.helpers, arena, (*h.highlights).colors_count);
        for i in 0..(*h.highlights).colors_count {
            let c = &*(*h.highlights).colors.add(i);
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
    unsafe { executor::reovim_lua_exec(code, ptr::null(), args, 0, arena, err, h.lua) }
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
        let rv = (h.process_children)(pid as i32, &mut processes, &mut n);
        if rv == 2 {
            (h.process_fallback_log)();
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
                    &*h.helpers,
                    err,
                    0,
                    format!("Failed to get process children. pid={pid} error={rv}").as_bytes(),
                );
            }
        } else {
            out = helpers::reovim_api_arena_array(h.helpers, arena, n);
            for i in 0..n {
                append(&mut out, integer(*processes.add(i) as i64));
            }
        }
        allocation::reovim_xfree(processes.cast(), (*h.helpers).allocation);
        out
    }
}
unsafe fn proc_info(h: &Host, pid: i64, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        if pid <= 0 || pid > i32::MAX as i64 {
            invalid_integer(h, err, c"pid", pid);
            return helpers::nil();
        }
        if h.windows_platform {
            let d = (h.process_info)(pid as i32, arena);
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
                &*h.helpers,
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
    unsafe { highlight_group::reovim_syn_check_group(name.data, name.size, h.highlights) as i64 }
}
unsafe fn get_highlight(
    h: &Host,
    ns: i64,
    opts: *const u8,
    arena: *mut Arena,
    err: *mut Error,
) -> Dict {
    unsafe {
        highlight_group::reovim_ns_get_hl_defs(ns as i32, opts, arena.cast(), err, h.highlights)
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
        let hl = highlight_group::reovim_syn_check_group(name.data, name.size, h.highlights);
        if hl == 0 {
            helpers::reovim_api_api_err_invalid(
                h.helpers,
                err,
                c"highlight name".as_ptr().cast(),
                name.data,
                0,
                true,
            );
            return;
        }
        if (*opts).present & h.hl_url_bit != 0 {
            validation(h, err, b"Invalid key: 'url'");
            return;
        }
        let mut link = -1;
        let mut base_attrs = highlight::core::empty_attrs();
        let base = if (*opts).present & h.hl_update_bit != 0
            && (*opts).update
            && hlcore::namespace::hl_ns_get_attrs(
                ns as i32,
                hl,
                ptr::null_mut(),
                &mut base_attrs,
                &*h.highlight_core,
            ) {
            &base_attrs as *const _
        } else {
            ptr::null()
        };
        let attrs =
            hlcore::dictionary::dict2hlattrs(opts, true, &mut link, base, err, &*h.highlight_core);
        if (*err).kind == -1 {
            let saved = helpers::reovim_api_api_set_sctx(h.helpers, id);
            hlcore::namespace::ns_hl_def(ns as i32, hl, attrs, link, opts, &*h.highlight_core);
            *(*h.helpers).script = saved;
        }
    }
}
unsafe fn get_highlight_ns(h: &Host, opts: *const NamespaceOptions, err: *mut Error) -> i64 {
    unsafe {
        if (*opts).present & h.ns_win_bit != 0 {
            let win = helpers::reovim_api_find_window_by_handle(h.helpers, (*opts).win, err);
            if win.is_null() {
                0
            } else {
                read::<i32>(win, (*h.windows).win_ns_hl) as i64
            }
        } else {
            *(*h.highlight_core).ns_global as i64
        }
    }
}
unsafe fn set_highlight_ns(h: &Host, ns: i64, err: *mut Error) {
    unsafe {
        if ns < 0 {
            invalid_integer(h, err, c"namespace", ns);
            return;
        }
        *(*h.highlight_core).ns_global.cast_mut() = ns as i32;
        hlcore::namespace::hl_check_ns(&*h.highlight_core);
        screen::reovim_redraw_all_later(h.not_valid, h.screen);
    }
}
unsafe fn set_highlight_ns_fast(h: &Host, ns: i64, _err: *mut Error) {
    unsafe {
        *(*h.highlight_core).ns_fast.cast_mut() = ns as i32;
        hlcore::namespace::hl_check_ns(&*h.highlight_core);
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
                h.key_special[0],
                h.key_special[1],
                h.key_special[2],
                h.key_allocate,
            )
        } else {
            keys.data
        };
        if lowlevel {
            os::reovim_input_enqueue_raw(escaped, helpers::bytes(escaped).len(), h.input);
        } else {
            buffer::reovim_ins_typebuf(
                escaped,
                h.remap[usize::from(!remap)],
                if insert {
                    0
                } else {
                    (*(*h.buffers).type_buffer).length
                },
                !typed,
                false,
                h.buffers,
            );
            if *h.input_busy != 0 {
                *(*h.buffers).filled = true;
            }
        }
        if escape {
            allocation::reovim_xfree(escaped.cast(), (*h.helpers).allocation);
        }
        if execute {
            let scroll = (*h.buffers).message_scroll;
            let saved = *scroll;
            *scroll = 0;
            if !dangerous {
                *h.normal_busy += 1;
            }
            normal::reovim_execute_normal(true, lowlevel, h.normal);
            if !dangerous {
                *h.normal_busy -= 1;
            }
            *scroll |= saved;
        }
    }
}
unsafe fn input(h: &Host, id: u64, keys: String) -> i64 {
    unsafe {
        (h.suspend_resume)(false);
        os::reovim_input_enqueue(id, keys, h.input) as i64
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
        (h.suspend_resume)(false);
        if button.data.is_null() || action.data.is_null() {
            validation(h, err, b"invalid button or action");
            return;
        }
        let mut code = match helpers::bytes(button.data) {
            b"left" => h.mouse_codes[0],
            b"middle" => h.mouse_codes[1],
            b"right" => h.mouse_codes[2],
            b"wheel" => h.mouse_codes[3],
            b"x1" => h.mouse_codes[4],
            b"x2" => h.mouse_codes[5],
            b"move" => h.mouse_codes[6],
            _ => {
                validation(h, err, b"invalid button or action");
                return;
            }
        };
        if code == h.mouse_codes[3] {
            code = match helpers::bytes(action.data) {
                b"down" => h.mouse_codes[7],
                b"up" => code,
                b"left" => h.mouse_codes[8],
                b"right" => h.mouse_codes[9],
                _ => {
                    validation(h, err, b"invalid button or action");
                    return;
                }
            };
        } else if code != h.mouse_codes[6] {
            code += match helpers::bytes(action.data) {
                b"press" => 0,
                b"drag" => h.mouse_codes[10] - h.mouse_codes[0],
                b"release" => h.mouse_codes[11] - h.mouse_codes[0],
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
            let m = keycodes::reovim_name_to_mod_mask(b as i8 as i32, h.keys);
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
            h.input,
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
        let flags = if from_part { h.term_flags[0] } else { 0 }
            | if do_lt { h.term_flags[1] } else { 0 }
            | if !special { h.term_flags[2] } else { 0 };
        let mut result = ptr::null_mut();
        keycodes::reovim_replace_termcodes(
            text.data,
            text.size,
            &mut result,
            0,
            flags,
            ptr::null_mut(),
            *h.compatibility,
            h.keys,
        );
        cstring(result)
    }
}
unsafe fn get_keymap(h: &Host, mode: String, arena: *mut Arena) -> Array {
    unsafe { mapping::reovim_keymap_array(mode, ptr::null_mut(), arena.cast(), h.mapping) }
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
        mapping::reovim_modify_keymap(id, -1, false, mode, lhs, rhs, opts, err, h.mapping);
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
            h.mapping,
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
                h.helpers,
                err,
                c"text length".as_ptr().cast(),
                c"(too long)".as_ptr().cast(),
                0,
                true,
            );
            return 0;
        }
        let g = &*h.grids;
        let o = &*g.options;
        let widths = (o.unicode_width_options)();
        crate::unicode::reovim_string_cells(
            text.data,
            0,
            false,
            &widths,
            o.unicode_property,
            (*g.regex).grapheme_break,
            *g.arabic != 0 && *g.bidi == 0,
        ) as i64
    }
}
unsafe fn set_current_buffer(h: &Host, id: i32, err: *mut Error) {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(h.helpers, id, err);
        if b.is_null() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        window::reovim_do_buffer_ext(
            h.buffer_action,
            h.buffer_first,
            1,
            read(b, (*h.windows).buf_number),
            0,
            h.windows,
        );
        helpers::reovim_api_try_leave(h.helpers, &saved, err);
    }
}
unsafe fn set_current_window(h: &Host, id: i32, err: *mut Error) {
    unsafe {
        let win = helpers::reovim_api_find_window_by_handle(h.helpers, id, err);
        if win.is_null() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        if read::<*mut c_void>(win, (*h.windows).win_buffer) != *(*h.windows).current_buf {
            // This is the existing input owner service, not the original API body.
            ((*h.windows).reset_visual)();
        }
        let tab = window::reovim_win_find_tabpage(win, h.windows);
        window::reovim_goto_tabpage_win(tab, win, h.windows);
        helpers::reovim_api_try_leave(h.helpers, &saved, err);
    }
}
unsafe fn set_current_tab(h: &Host, id: i32, err: *mut Error) {
    unsafe {
        let tab = helpers::reovim_api_find_tab_by_handle(h.helpers, id, err);
        if tab.is_null() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        window::reovim_goto_tabpage_tp(tab, true, true, h.windows);
        helpers::reovim_api_try_leave(h.helpers, &saved, err);
    }
}
unsafe fn current_line(h: &Host) -> (i32, i64) {
    unsafe {
        (
            get_current_buffer(h),
            read::<crate::value::mbyte::Position>(
                *(*h.windows).current_win,
                (*h.windows).win_cursor,
            )
            .line as i64
                - 1,
        )
    }
}
unsafe fn get_current_line(h: &Host, arena: *mut Arena, err: *mut Error) -> String {
    unsafe {
        let (b, l) = current_line(h);
        super::buffer::reovim_api_buffer_legacy_get_line(
            ptr::addr_of!(super::buffer::reovim_api_buffer_host),
            b,
            l,
            arena,
            err,
        )
    }
}
unsafe fn set_current_line(h: &Host, line: String, arena: *mut Arena, err: *mut Error) {
    unsafe {
        let (b, l) = current_line(h);
        super::buffer::reovim_api_buffer_legacy_set_line(
            ptr::addr_of!(super::buffer::reovim_api_buffer_host),
            b,
            l,
            line,
            arena,
            err,
        )
    }
}
unsafe fn del_current_line(h: &Host, arena: *mut Arena, err: *mut Error) {
    unsafe {
        let (b, l) = current_line(h);
        super::buffer::reovim_api_buffer_legacy_del_line(
            ptr::addr_of!(super::buffer::reovim_api_buffer_host),
            b,
            l,
            arena,
            err,
        )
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
                        (*helpers).allocation,
                    )
                    .cast();
                    ptr::copy_nonoverlapping(inline, items, b.array.size);
                    items
                } else {
                    allocation::reovim_xrealloc(
                        b.array.items.cast(),
                        capacity * mem::size_of::<Object>(),
                        (*helpers).allocation,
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
    unsafe { runtime_callback(h.helpers, n, names, all, data) }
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
            helpers: h.helpers,
        };
        call.cookie.builder.array.capacity = 16;
        call.cookie.builder.array.items = call.cookie.builder.initial.as_mut_ptr();
        let flags = h.runtime_flags[0] | if all { h.runtime_flags[1] } else { 0 };
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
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
        helpers::reovim_api_try_leave(h.helpers, &saved, err);
        helpers::reovim_api_arena_take_arraybuilder(h.helpers, arena, &mut call.cookie.builder)
    }
}
unsafe fn runtime_paths(h: &Host, arena: *mut Arena, err: *mut Error) -> Array {
    unsafe { runtime_file(h, helpers::empty_string(), true, arena, err) }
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
        if (*opts).do_source && !executor::reovim_lua_deferred_safe(h.lua) {
            validation(h, err, b"'do_source' used in fast callback");
            return helpers::empty_array();
        }
        let out =
            crate::runtime::named::reovim_runtime_get_named((*opts).is_lua, patterns, all, arena);
        if (*opts).do_source {
            for i in 0..out.size {
                (h.source)(
                    (*out.items.add(i)).data.string.data,
                    false,
                    h.source_none,
                    ptr::null_mut(),
                );
            }
        }
        out
    }
}
unsafe fn current_dir(h: &Host, dir: String, scratch: *mut u8, err: *mut Error) {
    unsafe {
        if dir.size >= h.max_path {
            helpers::reovim_api_api_err_invalid(
                h.helpers,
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
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        crate::command::directories::reovim_cmd_change_directory(p, h.cd_global, h.directory);
        helpers::reovim_api_try_leave(h.helpers, &saved, err);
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
    unsafe { crate::ui::reovim_ui_array(arena.cast(), h.ui) }
}
unsafe fn select_popup(
    h: &Host,
    item: i64,
    insert: bool,
    finish: bool,
    _opts: *mut c_void,
    _err: *mut Error,
) {
    unsafe {
        crate::popupmenu::reovim_pum_ext_select_item(
            item as i32,
            insert || finish,
            finish,
            h.popup,
        );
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
        let mut g = (*h.grids).default;
        if grid == (*(*h.popup).grid).handle as i64 {
            g = (*h.popup).grid;
        } else if grid > 1 {
            let win = crate::grid::controller::abi::reovim_grid_get_win_by_grid_handle(
                grid as i32,
                h.grids,
            );
            if win.is_null() {
                invalid_integer(h, err, c"grid handle", grid);
                return out;
            }
            g = win.byte_add(h.allocated_grid).cast();
            if (*g).chars.is_null() {
                invalid_integer(h, err, c"grid handle", grid);
                return out;
            }
        }
        if row < 0 || row >= (*g).rows as i64 || col < 0 || col >= (*g).cols as i64 {
            return out;
        }
        out = helpers::reovim_api_arena_array(h.helpers, arena, 3);
        let off = *(*g).line_offset.add(row as usize) + col as usize;
        let text =
            allocation::reovim_arena_alloc(arena, h.max_schar, false, (*h.helpers).allocation)
                .cast::<u8>();
        crate::grid::controller::abi::reovim_grid_schar_get(text, *(*g).chars.add(off), h.grids);
        append(&mut out, string(cstring(text)));
        let attr = *(*g).attrs.add(off);
        append(
            &mut out,
            dictionary(hlcore::abi::reovim_hlcore_hl_get_attr_by_id(
                attr as i64,
                true,
                arena,
                err,
                h.highlight_core,
            )),
        );
        if !hlcore::highlight_use_hlstate(&*h.highlight_core) {
            append(
                &mut out,
                Object {
                    kind: 5,
                    data: ApiData {
                        array: hlcore::abi::reovim_hlcore_hl_inspect(attr, arena, h.highlight_core),
                    },
                },
            );
        }
        out
    }
}
unsafe fn screenshot(h: &Host, path: String) {
    unsafe {
        (h.screenshot)(path);
    }
}
unsafe fn invalidate_glyphs(h: &Host) {
    unsafe {
        crate::grid::controller::abi::reovim_grid_schar_cache_clear(h.grids);
        *(*h.screen).must_redraw = h.clear_redraw;
    }
}
unsafe fn unpack(h: &Host, text: String, arena: *mut Arena, err: *mut Error) -> Object {
    unsafe {
        crate::event::unpacker::reovim_unpack(
            text.data,
            text.size,
            arena,
            err,
            (*h.helpers).unpacker,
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
                h.helpers,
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
            && helpers::reovim_api_set_mark(h.helpers, ptr::null_mut(), name, 0, 0, err)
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
        let m = value::marks::reovim_mark_get_global(false, *name.data as i32, h.marks);
        let pos = (*m).mark.position;
        let mut allocated = (*m).mark.number != 0;
        let mut number = (*m).mark.number;
        let mut filename = if allocated {
            window::reovim_buflist_nr2name(number, 1, 1, h.windows)
        } else {
            (*m).name
        };
        let (row, col) = if filename.is_null() || pos.line <= 0 {
            if allocated {
                allocation::reovim_xfree(filename.cast(), (*h.helpers).allocation);
                allocated = false;
            }
            filename = c"".as_ptr().cast_mut().cast();
            number = 0;
            (0, 0)
        } else {
            (pos.line as i64, pos.col as i64)
        };
        let mut out = helpers::reovim_api_arena_array(h.helpers, arena, 4);
        append(&mut out, integer(row));
        append(&mut out, integer(col));
        append(&mut out, integer(number as i64));
        append(
            &mut out,
            string(helpers::reovim_api_arena_string(
                h.helpers,
                arena,
                cstring(filename),
            )),
        );
        if allocated {
            allocation::reovim_xfree(filename.cast(), (*h.helpers).allocation);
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
            *h.paste_cancelled = false;
            let term = read::<*mut c_void>(*(*h.windows).current_buf, h.buffer_terminal);
            if !term.is_null() {
                (h.streamed_paste)(term, true);
            }
        } else if *h.paste_cancelled {
            let result = !*h.paste_cancelled;
            if phase == 3 {
                *h.paste_cancelled = false;
            }
            return result;
        }
        let lines = helpers::reovim_api_string_to_array(h.helpers, data, crlf, arena);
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
            h.lua,
        );
        if (*err).kind != -1 || (rv.kind == 1 && !rv.data.boolean) {
            *h.paste_cancelled = true;
        }
        // vim.paste can change or wipe the current buffer; reread its terminal after the callback.
        let term = read::<*mut c_void>(*(*h.windows).current_buf, h.buffer_terminal);
        if (phase == -1 || phase == 3 || *h.paste_cancelled) && !term.is_null() {
            (h.streamed_paste)(term, false);
        }
        if !*h.paste_cancelled && (phase == -1 || phase == 1) {
            buffer::reovim_paste_store(id, 0, helpers::empty_string(), crlf, h.buffers);
        }
        if !*h.paste_cancelled {
            buffer::reovim_paste_store(id, -1, data, crlf, h.buffers);
        }
        if phase == 3 || phase == if *h.paste_cancelled { 2 } else { -1 } {
            buffer::reovim_paste_store(id, 1, helpers::empty_string(), crlf, h.buffers);
        }
        let result = !*h.paste_cancelled;
        if phase == -1 || phase == 3 {
            *h.paste_cancelled = false;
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
        if !register::reovim_prepare_yankreg_from_object(&mut reg, type_, lines.size, h.registers) {
            helpers::reovim_api_api_err_invalid(
                h.helpers,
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
            (*h.helpers).allocation,
        )
        .cast();
        reg.count = lines.size;
        for i in 0..lines.size {
            let o = *lines.items.add(i);
            if o.kind != 4 {
                helpers::reovim_api_api_err_exp(
                    h.helpers,
                    err,
                    c"line".as_ptr().cast(),
                    helpers::reovim_api_api_typename(4),
                    helpers::reovim_api_api_typename(o.kind),
                );
                return;
            }
            let line = helpers::reovim_api_copy_string(h.helpers, o.data.string, arena);
            crate::text::reovim_text_memsub(line.data, 0, b'\n' as _, line.size);
            reg.lines.add(i).write(line);
        }
        register::reovim_finish_yankreg_from_object(&mut reg, false, h.registers);
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        let visual = *(*h.windows).visual_active;
        let silent = (*(*(*h.registers).input).messages).silent;
        *silent += 1;
        register::put::reovim_do_put(
            0,
            &mut reg,
            if after { 1 } else { -1 },
            1,
            if follow { h.put_end } else { 0 },
            (*h.registers).put_host,
        );
        *silent -= 1;
        *(*h.windows).visual_active = visual;
        helpers::reovim_api_try_leave(h.helpers, &saved, err);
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
        let c = &*h.channels;
        let callback = read::<i32>(ch, c.internal_cb);
        if callback == c.no_ref {
            return;
        }
        let mut items = [
            integer(read::<u64>(ch, c.id) as i64),
            Object {
                kind: 8,
                data: ApiData {
                    integer: (c.terminal_buf)(read(ch, c.term)) as i64,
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
        *h.textlock += 1;
        executor::reovim_lua_call_ref(
            callback,
            c"input".as_ptr().cast(),
            args,
            1,
            ptr::null_mut(),
            ptr::null_mut(),
            h.lua,
        );
        *h.textlock -= 1;
    }
}
unsafe fn term_close(h: &Host, ch: *mut c_void) {
    unsafe {
        let c = &*h.channels;
        (c.terminal_destroy)(ch.byte_add(c.term).cast());
        executor::reovim_lua_free_ref(read(ch, c.internal_cb), h.lua);
        ch.byte_add(c.internal_cb).cast::<i32>().write(c.no_ref);
        channel::reovim_channel_channel_decref(ch, h.channels);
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
                h.helpers,
                err,
                c"status".as_ptr().cast(),
                c"success|failed|running|cancel".as_ptr().cast(),
                opts.status.data,
            );
            return false;
        }
        if progress && !(0..=100).contains(&opts.percent) {
            helpers::reovim_api_api_err_invalid(
                h.helpers,
                err,
                c"percent".as_ptr().cast(),
                c"out of range".as_ptr().cast(),
                0,
                false,
            );
            return false;
        }
        if progress && opts.source.size == 0 {
            helpers::reovim_api_api_err_required(h.helpers, err, c"opts.source".as_ptr().cast());
            return false;
        }
        if opts.id.kind == 2
            && !crate::message::reovim_msg_id_exists(opts.id.data.integer, h.messages)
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
        let parsed = helpers::reovim_api_parse_hl_msg(h.helpers, chunks, opts.err, err);
        let message = crate::message::Highlighted {
            size: parsed.size,
            capacity: parsed.capacity,
            items: parsed.items.cast(),
        };
        let mut id = integer(-1);
        if (*err).kind != -1 {
            crate::message::reovim_hl_msg_free(message, h.messages);
            return id;
        }
        let mut kind = opts.kind.data.cast_const();
        if opts.verbose {
            crate::message::reovim_verbose_enter(h.messages);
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
            crate::message::reovim_hl_msg_free(message, h.messages);
            return id;
        }
        let m = &*h.messages;
        let mut data = crate::message::MessageData {
            title: opts.title,
            status: opts.status,
            percent: opts.percent,
            data: opts.data,
            source: opts.source,
        };
        let (saved_wait, saved_lines, saved_any) = (*m.wait_return, *m.lines_left, *m.did_any);
        let mut needs_clear = !history;
        if opts.truncate {
            *h.no_wait_return += 1;
            *m.lines_left = 0;
            *m.did_any = true;
            *m.no_more.cast_mut() = true;
        }
        id = crate::message::reovim_msg_multihl(
            opts.id,
            message,
            kind,
            history,
            opts.err,
            &mut data,
            &mut needs_clear,
            h.messages,
        );
        if opts.truncate {
            *m.no_more.cast_mut() = false;
            *m.did_any = saved_any;
            *m.lines_left = saved_lines;
            *h.no_wait_return -= 1;
            *m.wait_return = saved_wait;
        }
        if opts.verbose {
            crate::message::reovim_verbose_leave(h.messages);
            crate::message::reovim_verbose_stop(h.messages);
        }
        if progress {
            crate::message::reovim_do_autocmd_progress(id, message, &mut data, h.messages);
        }
        if needs_clear {
            crate::message::reovim_hl_msg_free(message, h.messages);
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
        let w = &*h.windows;
        if (*opts).statuscolumn && *read::<*const u8>(win, w.win_statuscolumn) != 0 {
            win.byte_add((*h.screen).win_nrwidth_line_count)
                .cast::<i32>()
                .write(0);
            (*h.screen).changed_window(win);
        }
        let view = win
            .byte_add(w.win_gridview)
            .cast::<crate::grid::controller::View>();
        let row = (*view).row;
        crate::grid::controller::abi::reovim_grid_win_grid_alloc(win, h.grids);
        if read::<i32>(win, w.win_lines_valid) == 0 || (*view).row != row {
            *flush = true;
        }
        if (*opts).statusline || (*opts).winbar {
            if *flush {
                win.byte_add(w.win_redr_status).cast::<bool>().write(true);
            } else {
                hlcore::namespace::win_check_ns_hl(win, &*h.highlight_core);
                if (*opts).winbar {
                    crate::statusline::reovim_win_redr_winbar(win, (*h.screen).status);
                }
                if (*opts).statusline {
                    crate::statusline::reovim_win_redr_status(win, (*h.screen).status);
                }
                hlcore::namespace::win_check_ns_hl(ptr::null_mut(), &*h.highlight_core);
            }
        }
    }
}
unsafe fn redraw(h: &Host, opts: *mut RedrawOptions, err: *mut Error) {
    unsafe {
        let w = &*h.windows;
        let s = &*h.screen;
        let present = (*opts).present;
        let mut win = ptr::null_mut();
        let mut buf = ptr::null_mut();
        if present & h.redraw_bits[0] != 0 {
            win = helpers::reovim_api_find_window_by_handle(h.helpers, (*opts).win, err);
            if (*err).kind != -1 {
                return;
            }
        }
        if present & h.redraw_bits[1] != 0 {
            if !win.is_null() {
                validation(h, err, b"cannot use both 'buf' and 'win'");
                return;
            }
            buf = helpers::reovim_api_find_buffer_by_handle(h.helpers, (*opts).buf, err);
            if (*err).kind != -1 {
                return;
            }
        }
        if present.count_ones() <= u32::from(!win.is_null()) + u32::from(!buf.is_null()) {
            validation(h, err, b"at least one action required");
            return;
        }
        let has_valid = present & h.redraw_bits[2] != 0;
        let has_range = present & h.redraw_bits[3] != 0;
        if has_valid {
            let kind = if (*opts).valid {
                h.valid_redraw
            } else {
                h.not_valid
            };
            if !win.is_null() {
                screen::reovim_redraw_later(win, kind, h.screen);
            } else if !buf.is_null() {
                screen::reovim_redraw_buf_later(buf, kind, h.screen);
            } else {
                screen::reovim_redraw_all_later(kind, h.screen);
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
                read(win, w.win_buffer)
            } else if !buf.is_null() {
                buf
            } else {
                *w.current_buf
            };
            let count = read::<i32>(rbuf, w.buf_lines);
            let begin = begin_raw.min(count as i64) as i32;
            let end = if end_raw == -1 {
                count
            } else {
                end_raw.max(begin as i64).min(count as i64) as i32
            };
            if begin < end {
                screen::reovim_redraw_buf_range_later(rbuf, 1 + begin, end, h.screen);
            }
        }
        if has_valid || has_range {
            (*opts).flush = if present & h.redraw_bits[4] != 0 {
                (*opts).flush
            } else {
                true
            };
        }
        let mut flush_ui = (*opts).flush;
        if (*opts).tabline {
            if *s.redraw_tabline && read::<i32>(*w.first_win, w.win_lines_valid) == 0 {
                (*opts).flush = true;
            } else {
                crate::statusline::reovim_draw_tabline(s.status);
            }
            flush_ui = true;
        }
        let saved_lazy = *s.lazyredraw != 0;
        let saved_disabled = *s.redrawing_disabled;
        *s.redrawing_disabled = 0;
        *s.lazyredraw.cast_mut() = 0;
        if (*opts).statuscolumn || (*opts).statusline || (*opts).winbar {
            if win.is_null() {
                let mut wp = first_window(w, *w.current_tab);
                while !wp.is_null() {
                    if buf.is_null() || read::<*mut c_void>(wp, w.win_buffer) == buf {
                        redraw_status(h, wp, opts, ptr::addr_of_mut!((*opts).flush));
                    }
                    wp = read(wp, w.win_next);
                }
            } else {
                redraw_status(h, win, opts, ptr::addr_of_mut!((*opts).flush));
            }
            flush_ui = true;
        }
        let cwin = if win.is_null() { *w.current_win } else { win };
        let view = &*cwin
            .byte_add(w.win_gridview)
            .cast::<crate::grid::controller::View>();
        if (*opts).cursor && (view.target.is_null() || !(*view.target).valid) {
            (*opts).flush = true;
        }
        if (*opts).flush && !*h.command_preview {
            s.validate_cursor(*w.current_win);
            s.update_topline(*w.current_win);
            screen::reovim_update_screen(h.screen);
        }
        if (*opts).cursor {
            screen::reovim_setcursor_mayforce(cwin, true, h.screen);
            flush_ui = true;
        }
        if flush_ui {
            crate::ui::reovim_ui_flush(h.ui);
        }
        *s.redrawing_disabled = saved_disabled;
        *s.lazyredraw.cast_mut() = i32::from(saved_lazy);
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
        let mut out = helpers::reovim_api_arena_dict(h.helpers, arena, 2);
        if crate::input::complete::tail::reovim_get_cot_flags((*h.popup).completion)
            & h.complete_popup_flag
            == 0
        {
            helpers::set_error(
                &*h.helpers,
                err,
                0,
                b"completeopt option does not include popup",
            );
            return out;
        }
        if (*opts).present & h.complete_info_bit != 0 {
            let win = crate::popupmenu::reovim_pum_set_info(
                index as i32,
                (*opts).info.data,
                scratch,
                h.popup,
            );
            if !win.is_null() {
                put(
                    &mut out,
                    c"winid",
                    Object {
                        kind: 9,
                        data: ApiData {
                            integer: read::<i32>(win, (*h.windows).win_handle) as i64,
                        },
                    },
                );
                let buf = read::<*mut c_void>(win, (*h.windows).win_buffer);
                put(
                    &mut out,
                    c"bufnr",
                    Object {
                        kind: 8,
                        data: ApiData {
                            integer: read::<i32>(buf, h.buffer_handle) as i64,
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
        let w = &*h.windows;
        let mut result = 0;
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        'create: {
            (w.block)(true);
            let buf = window::reovim_buflist_new(
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                h.new_buffer_flags[0]
                    | h.new_buffer_flags[1]
                    | if listed { h.new_buffer_flags[2] } else { 0 },
                h.windows,
            );
            if buf.is_null() {
                (w.block)(false);
                break 'create;
            }
            if crate::storage::memline::lifecycle::reovim_storage_open(buf, h.storage) == 0 {
                (w.block)(false);
                break 'create;
            }
            let tick = (*buf.byte_add(w.buffer_tick_value).cast::<value::Value>())
                .data
                .number;
            for offset in h.changedticks {
                buf.byte_add(offset).cast::<i64>().write(tick);
            }
            let options = (*h.grids).options;
            crate::options::reovim_buf_copy_options(buf, h.copy_buffer_flags, options);
            if scratch {
                for (index, text) in [
                    (h.scratch_option_ids[0], c"hide"),
                    (h.scratch_option_ids[1], c"nofile"),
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
                        h.local_option,
                        0,
                        h.buffer_option_scope,
                        buf,
                        options,
                    );
                }
                debug_assert!(read::<i32>(read(buf, w.buffer_memfile), h.memfile_fd) < 0);
                buf.byte_add(h.swap_file).cast::<i32>().write(0);
                buf.byte_add(h.modeline).cast::<i32>().write(0);
            }
            (w.block)(false);
            let mut reference = window::BufferRef {
                buffer: buf,
                number: read(buf, w.buf_number),
                free_count: *(w.buffer_free_count)(),
            };
            let autocmd = (*h.channels).autocmd;
            if autocmd(h.new_buffer_events[0], ptr::null(), ptr::null(), false, buf)
                && !window::reovim_bufref_valid(&mut reference, h.windows)
            {
                break 'create;
            }
            if listed
                && autocmd(h.new_buffer_events[1], ptr::null(), ptr::null(), false, buf)
                && !window::reovim_bufref_valid(&mut reference, h.windows)
            {
                break 'create;
            }
            result = read(buf, w.buf_number);
        }
        helpers::reovim_api_try_leave(h.helpers, &saved, err);
        if result == 0 && (*err).kind == -1 {
            helpers::set_error(&*h.helpers, err, 0, b"Failed to create buffer");
        }
        result
    }
}
unsafe fn open_terminal(h: &Host, id: i32, opts: *mut TerminalOptions, err: *mut Error) -> i64 {
    unsafe {
        let b = super::buffer::reovim_api_buffer_ensure_loaded(
            ptr::addr_of!(super::buffer::reovim_api_buffer_host),
            id,
            err,
        );
        if b.is_null() {
            return 0;
        }
        let w = &*h.windows;
        let c = &*h.channels;
        if b == *h.command_buffer {
            helpers::set_error(&*h.helpers, err, 0, helpers::bytes(h.command_window_error));
            return 0;
        }
        let mut may_read = true;
        let terminal = read::<*mut c_void>(b, h.buffer_terminal);
        if !terminal.is_null() {
            if (w.terminal_running)(terminal) {
                helpers::set_error(
                    &*h.helpers,
                    err,
                    0,
                    format!(
                        "Terminal already connected to buffer {}",
                        read::<i32>(b, h.buffer_handle)
                    )
                    .as_bytes(),
                );
                return 0;
            }
            window::reovim_buf_close_terminal(b, h.windows);
            may_read = false;
        }
        let callback = if (*opts).present & h.terminal_bits[0] != 0 {
            let cb = (*opts).on_input;
            (*opts).on_input = c.no_ref;
            cb
        } else {
            c.no_ref
        };
        let ch = channel::reovim_channel_channel_alloc(h.internal_stream_kind, h.channels);
        ch.byte_add(c.internal_cb).cast::<i32>().write(callback);
        ch.byte_add(c.internal_closed).cast::<bool>().write(false);
        let win = *w.current_win;
        let mut options = ptr::read(h.terminal_callbacks);
        options.data = ch;
        options.width = (read::<i32>(win, w.win_view_width)
            - crate::cursor::viewport::reovim_win_col_off(win, (*w.mouse).viewport))
        .max(0) as u16;
        options.height = read::<i32>(win, w.win_view_height) as u16;
        options.force_crlf = (*opts).present & h.terminal_bits[1] == 0 || (*opts).force_crlf;
        let mut contents: crate::decoration::NativeVec<u8> = mem::zeroed();
        if may_read {
            window::reovim_read_buffer_into(
                b,
                1,
                read(b, w.buf_lines),
                ptr::addr_of_mut!(contents).cast(),
                h.windows,
            );
        }
        channel::reovim_channel_channel_incref(ch, h.channels);
        let terminal_slot = ch.byte_add(c.term).cast::<*mut c_void>();
        *terminal_slot = (c.terminal_alloc)(b, options);
        (h.terminal_open)(terminal_slot, b);
        if !(*terminal_slot).is_null() {
            (w.terminal_size)(*terminal_slot);
        }
        channel::reovim_channel_channel_decref(ch, h.channels);
        if contents.size > 0 {
            let mut error = ptr::null();
            channel::reovim_channel_channel_send(
                read(ch, c.id),
                contents.items,
                contents.size,
                true,
                &mut error,
                h.channels,
            );
            if !error.is_null() {
                validation(h, err, helpers::bytes(error));
            }
        }
        read::<u64>(ch, c.id) as i64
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
        let mut info = helpers::reovim_api_arena_dict(h.helpers, arena, 3);
        put(&mut info, c"start", integer(start));
        put(&mut info, c"group", string(cstring(group)));
        let mut groups =
            helpers::reovim_api_arena_array(h.helpers, arena, 1 + usize::from(include_combine));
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
        let w = &*h.windows;
        let status = (*h.screen).status;
        let s = &*status;
        if text.size < 2 || *text.data != b'%' || *text.data.add(1) != b'!' {
            let error = crate::options::reovim_check_stl_option(text.data, (*h.grids).options);
            if !error.is_null() {
                validation(h, err, helpers::bytes(error));
                return helpers::empty_dict();
            }
        }
        let mut fill = 0;
        if opts.present & h.statusline_bits[0] != 0 {
            if *opts.fillchar.data == 0
                || crate::grapheme::reovim_utfc_ptr2len(
                    opts.fillchar.data,
                    (*(*h.marks).mbyte).compose,
                ) as usize
                    != opts.fillchar.size
            {
                helpers::reovim_api_api_err_exp(
                    h.helpers,
                    err,
                    c"fillchar".as_ptr().cast(),
                    c"single character".as_ptr().cast(),
                    ptr::null(),
                );
                return helpers::empty_dict();
            }
            let mut c = 0;
            fill = crate::render::api_schar(opts.fillchar.data, &mut c, h.grids);
        }
        let mut bools = i32::from(opts.winbar) + i32::from(opts.tabline);
        let win = if opts.tabline {
            *w.current_win
        } else {
            helpers::reovim_api_find_window_by_handle(h.helpers, opts.win, err)
        };
        if win.is_null() {
            helpers::set_error(
                &*h.helpers,
                err,
                0,
                format!("unknown winid {}", opts.win).as_bytes(),
            );
            return helpers::empty_dict();
        }
        let buf = read::<*mut c_void>(win, w.win_buffer);
        let mut line = 0;
        if opts.present & h.statusline_bits[1] != 0 {
            line = opts.statuscol_line as i32;
            if line <= 0 || line > read::<i32>(buf, w.buf_lines) {
                helpers::reovim_api_api_err_invalid(
                    h.helpers,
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
                (*h.screen).decorations,
            );
            column.signs = signs.as_mut_ptr();
            column.fold = (h.fold_info)(win, line);
            let mut fold = mem::zeroed();
            screen::reovim_win_update_cursorline(win, &mut fold, h.screen);
            column.sign_cursorline =
                if crate::drawline::reovim_use_cursor_line_highlight(win, line, s.lines) {
                    cursor_id
                } else {
                    0
                };
            scl_id = if crate::drawline::reovim_use_cursor_line_highlight(win, line, s.lines) {
                h.statusline_groups[0]
            } else {
                h.statusline_groups[1]
            };
            stc_id = if number_id != 0 {
                number_id
            } else if crate::drawline::reovim_use_cursor_line_highlight(win, line, s.lines) {
                h.statusline_groups[2]
            } else if read::<i32>(win, w.win_relativenumber) != 0 {
                if line < read::<crate::value::mbyte::Position>(win, w.win_cursor).line {
                    h.statusline_groups[3]
                } else {
                    h.statusline_groups[4]
                }
            } else {
                h.statusline_groups[5]
            };
            let vars = (*h.messages).vars;
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                s.line_variable,
                line as i64,
                vars,
            );
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                s.relative_line_variable,
                (crate::cursor::reovim_get_cursor_rel_lnum(win, line, (*s.lines).cursor) as i64)
                    .abs(),
                vars,
            );
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                s.virtual_line_variable,
                0,
                vars,
            );
        } else if fill == 0 && !opts.tabline {
            if opts.winbar {
                fill = read(win, s.winbar_character);
            } else {
                let mut group = 0;
                fill = crate::statusline::reovim_fillchar_status(&mut group, win, status);
            }
        }
        let maximum = if opts.present & h.statusline_bits[2] != 0 {
            opts.max_width as i32
        } else if line != 0 {
            crate::cursor::viewport::reovim_win_col_off(win, (*w.mouse).viewport)
        } else if opts.tabline || (!opts.winbar && window::reovim_global_stl_height(h.windows) > 0)
        {
            *w.columns
        } else {
            read(win, w.win_width)
        };
        let mut out = helpers::reovim_api_arena_dict(h.helpers, arena, 3);
        let buffer =
            allocation::reovim_arena_alloc(arena, h.max_path, false, (*h.helpers).allocation)
                .cast::<u8>();
        let mut records = ptr::null_mut();
        let mut n = 0;
        let cursorbind = win.byte_add(w.win_cursorbind).cast::<i32>();
        let saved = *cursorbind;
        *cursorbind = 0;
        let width = crate::statusline::reovim_build_stl_str_hl(
            win,
            buffer,
            h.max_path,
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
            let mut values = helpers::reovim_api_arena_array(h.helpers, arena, n + 1);
            let default_window = if opts.tabline { ptr::null_mut() } else { win };
            let default = helpers::reovim_api_get_default_stl_hl(
                h.helpers,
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
                        h.helpers,
                        default_window,
                        opts.winbar,
                        stc_id,
                    )
                } else if r.user_highlight < 0 {
                    crate::highlight_group::boundary::reovim_group_syn_id2name(
                        -r.user_highlight,
                        (*h.helpers).groups,
                    )
                } else {
                    let mut name = format!("User{}", r.user_highlight).into_bytes();
                    name.push(0);
                    allocation::reovim_arena_strdup(arena, name.as_ptr(), (*h.helpers).allocation)
                        .cast_const()
                };
                let combine = if r.item == b's' as i32 {
                    crate::highlight_group::boundary::reovim_group_syn_id2name(
                        scl_id,
                        (*h.helpers).groups,
                    )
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
        put(&mut out, c"str", string(cstring(buffer)));
        out
    }
}
export!(reovim_api_vim_eval_statusline,eval_statusline,(text:String,opts:*const StatuslineOptions,arena:*mut Arena,err:*mut Error)->Dict);

export!(reovim_api_vim_find_runtime_cb,native_runtime_callback,(n:i32,names:*mut *mut u8,all:bool,data:*mut c_void)->bool);

// The api/vim.c host table now lives here; remaining C users (api/autocmd.c,
// api/command.c, api/options.c, api/deprecated.c) take its address only.
unsafe extern "C" {
    static reovim_channel_host: channel::Host;
    static reovim_context_host: ContextHost;
    static reovim_os_input_host: os::OsHost;
    static reovim_state_host: state::StateHost;
    static reovim_lua_runtime_host: executor::RuntimeHost;
    static reovim_highlight_group_host: GroupHost;
    static reovim_key_host: KeyHost;
    static reovim_mapping_host: mapping::MappingHost;
    static reovim_input_buffer_host: buffer::BufferHost;
    static reovim_highlight_core_host: hlcore::Host;
    static reovim_screen_host: ScreenHost;
    static reovim_normal_command_host: NormalCommandHost;
    static reovim_grid_host: crate::grid::controller::Host;
    static reovim_directory_host: crate::command::directories::DirectoryHost;
    static reovim_ui_host: crate::ui::UiHost;
    static reovim_pum_host: crate::popupmenu::Host;
    static reovim_mark_host: value::marks::MarkHost;
    static reovim_register_host: register::RegisterHost;
    static reovim_message_core_host: crate::message::Host;
    static reovim_storage_lifecycle_host: crate::storage::memline::lifecycle::LifecycleHost;
    static reovim_window_host: WindowHost;
    static kCtxAll: i32;
    static g_stats: Stats;
    static arena_alloc_count: usize;
    static tslua_query_parse_count: u64;
    static e_invchan: u8;
    static e_cmdwin: u8;
    static mut p_cpo: *mut u8;
    static vgetc_busy: i32;
    static mut ex_normal_busy: i32;
    static mut no_wait_return: i32;
    static mut textlock: i32;
    static cmdpreview: bool;
    static cmdwin_buf: *mut c_void;
    fn script_autoload(name: *const u8, len: usize, reload: bool) -> bool;
    fn os_proc_children(ppid: i32, list: *mut *mut i32, count: *mut usize) -> i32;
    fn xmalloc(size: usize) -> *mut c_void;
    fn do_source(path: *mut u8, check_other: bool, is_vimrc: i32, sid: *mut i32) -> i32;
    fn ui_call_screenshot(path: String);
    fn terminal_set_streamed_paste(term: *mut c_void, streamed: bool);
    fn terminal_open(term: *mut *mut c_void, opts: *mut c_void);
    fn fold_info(win: *mut c_void, line: i32) -> crate::screen::FoldInfo;
}
#[cfg(windows)]
unsafe extern "C" {
    fn os_proc_info(pid: i32, arena: *mut Arena) -> Dict;
}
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
unsafe impl Sync for Host {}
// Integer fields mirror the C initializer expressions (offsetof/enums/keyset bits);
// tests/api_retired_vim_verify.py checks every one against the C headers.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_vim_host: Host = Host {
    helpers: &raw const helpers::reovim_api_helpers_host,
    windows: &raw const reovim_window_host,
    channels: &raw const reovim_channel_host,
    context: &raw const reovim_context_host,
    input: &raw const reovim_os_input_host,
    state: &raw const reovim_state_host,
    lua: &raw const reovim_lua_runtime_host,
    buffer_handle: 0,
    autoload: script_autoload,
    context_types_bit: 2,
    context_all: &raw const kCtxAll,
    mode_capacity: 4,
    stats: &raw const g_stats,
    arena_alloc_count: &raw const arena_alloc_count,
    query_parse_count: &raw const tslua_query_parse_count,
    highlights: &raw const reovim_highlight_group_host,
    internal_call_mask: 1 << 63,
    invalid_channel: &raw const e_invchan,
    process_children: os_proc_children,
    process_info,
    windows_platform: cfg!(windows),
    process_fallback_log,
    keys: &raw const reovim_key_host,
    mapping: &raw const reovim_mapping_host,
    buffers: &raw const reovim_input_buffer_host,
    highlight_core: &raw const reovim_highlight_core_host,
    screen: &raw const reovim_screen_host,
    ns_win_bit: 2,
    hl_update_bit: 8192,
    hl_url_bit: 32,
    not_valid: 40,
    mouse_codes: [44, 47, 50, 75, 89, 92, 100, 76, 78, 77, 45, 46],
    term_flags: [1, 2, 4],
    remap: [0, -1],
    compatibility: &raw const p_cpo,
    input_busy: &raw const vgetc_busy,
    normal_busy: &raw mut ex_normal_busy,
    suspend_resume: crate::api::ui::may_trigger_vim_suspend_resume,
    normal: &raw const reovim_normal_command_host,
    key_special: [128, 254, 88],
    // SAFETY: xmalloc returns a fresh allocation; the pointee type is irrelevant.
    key_allocate: unsafe {
        mem::transmute::<unsafe extern "C" fn(usize) -> *mut c_void, crate::text::Alloc>(xmalloc)
    },
    grids: &raw const reovim_grid_host,
    buffer_action: 0,
    buffer_first: 1,
    runtime_flags: [512, 1],
    // SAFETY: do_source never writes through its path argument.
    source: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(*mut u8, bool, i32, *mut i32) -> i32,
            unsafe extern "C" fn(*const u8, bool, i32, *mut i32) -> i32,
        >(do_source)
    },
    source_none: 0,
    max_path: MAX_PATH_SCRATCH,
    cd_global: 2,
    directory: &raw const reovim_directory_host,
    ui: &raw const reovim_ui_host,
    popup: &raw const reovim_pum_host,
    allocated_grid: 10320,
    max_schar: 32,
    screenshot: ui_call_screenshot,
    clear_redraw: 50,
    marks: &raw const reovim_mark_host,
    paste_cancelled: &raw mut PASTE_CANCELLED,
    buffer_terminal: 12480,
    streamed_paste: terminal_set_streamed_paste,
    registers: &raw const reovim_register_host,
    put_end: 2,
    messages: &raw const reovim_message_core_host,
    no_wait_return: &raw mut no_wait_return,
    textlock: &raw mut textlock,
    redraw_bits: [4, 2, 32, 16, 8],
    valid_redraw: 10,
    command_preview: &raw const cmdpreview,
    complete_info_bit: 2,
    complete_popup_flag: 16,
    storage: &raw const reovim_storage_lifecycle_host,
    new_buffer_flags: [16, 8, 2],
    copy_buffer_flags: 5,
    changedticks: [248, 256, 264],
    swap_file: 10672,
    modeline: 10576,
    memfile_fd: 16,
    scratch_option_ids: [27, 29],
    local_option: 2,
    buffer_option_scope: 2,
    new_buffer_events: [9, 0],
    command_buffer: &raw const cmdwin_buf,
    command_window_error: &raw const e_cmdwin,
    terminal_bits: [2, 4],
    internal_stream_kind: 4,
    terminal_callbacks: &raw const TERMINAL_CALLBACKS.0,
    terminal_open,
    statusline_bits: [4, 128, 8],
    statusline_groups: [16, 35, 15, 13, 14, 12],
    fold_info,
};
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
    #[unsafe(export_name = $name)]
    pub unsafe extern "C" fn $fn($($arg:$ty),*)->$ret { unsafe {$kernel(vim_host(),$($arg),*)} }
}}
api_entry!("nvim_get_hl_id_by_name",nvim_get_hl_id_by_name,get_highlight_id,(name:String)->i64);
api_entry!("nvim_get_hl",nvim_get_hl,get_highlight,(ns:i64,opts:*const u8,arena:*mut Arena,err:*mut Error)->Dict);
api_entry!("nvim_set_hl",nvim_set_hl,set_highlight,(id:u64,ns:i64,name:String,opts:*mut hlcore::dictionary::KeyHighlight,err:*mut Error)->());
api_entry!("nvim_get_hl_ns",nvim_get_hl_ns,get_highlight_ns,(opts:*const NamespaceOptions,err:*mut Error)->i64);
api_entry!("nvim_set_hl_ns",nvim_set_hl_ns,set_highlight_ns,(ns:i64,err:*mut Error)->());
api_entry!("nvim_set_hl_ns_fast",nvim_set_hl_ns_fast,set_highlight_ns_fast,(ns:i64,err:*mut Error)->());
api_entry!("nvim_feedkeys",nvim_feedkeys,feedkeys,(keys:String,mode:String,escape:bool)->());
api_entry!("nvim_input",nvim_input,input,(id:u64,keys:String)->i64);
api_entry!("nvim_input_mouse",nvim_input_mouse,input_mouse,(button:String,action:String,modifier:String,grid:i64,row:i64,col:i64,err:*mut Error)->());
api_entry!("nvim_replace_termcodes",nvim_replace_termcodes,replace_termcodes,(text:String,from_part:bool,do_lt:bool,special:bool)->String);
api_entry!("nvim_exec_lua",nvim_exec_lua,lua_exec,(code:String,args:Array,arena:*mut Arena,err:*mut Error)->Object);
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
api_entry!("nvim_get_vvar",nvim_get_vvar,get_vvar,(name:String,arena:*mut Arena,err:*mut Error)->Object);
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
api_entry!("nvim_list_tabpages",nvim_list_tabpages,list_tabs,(arena:*mut Arena)->Array);
api_entry!("nvim_get_current_tabpage",nvim_get_current_tabpage,get_current_tab,()->i32);
api_entry!("nvim_set_current_tabpage",nvim_set_current_tabpage,set_current_tab,(id:i32,err:*mut Error)->());
api_entry!("nvim_paste",nvim_paste,paste,(id:u64,data:String,crlf:bool,phase:i64,arena:*mut Arena,err:*mut Error)->bool);
api_entry!("nvim_put",nvim_put,put_text,(lines:Array,type_:String,after:bool,follow:bool,arena:*mut Arena,err:*mut Error)->());
api_entry!("nvim_get_color_by_name",nvim_get_color_by_name,color,(name:String)->i64);
api_entry!("nvim_get_color_map",nvim_get_color_map,color_map,(arena:*mut Arena)->Dict);
api_entry!("nvim_get_context",nvim_get_context,get_context,(opts:*const ContextOptions,arena:*mut Arena,err:*mut Error)->Dict);
api_entry!("nvim_load_context",nvim_load_context,load_context,(d:Dict,err:*mut Error)->Object);
api_entry!("nvim_get_mode",nvim_get_mode,get_mode,(arena:*mut Arena)->Dict);
api_entry!("nvim_get_keymap",nvim_get_keymap,get_keymap,(mode:String,arena:*mut Arena)->Array);
api_entry!("nvim_set_keymap",nvim_set_keymap,set_keymap,(id:u64,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,err:*mut Error)->());
api_entry!("nvim_del_keymap",nvim_del_keymap,del_keymap,(id:u64,mode:String,lhs:String,err:*mut Error)->());
api_entry!("nvim_get_api_info",nvim_get_api_info,api_info,(id:u64,arena:*mut Arena)->Array);
api_entry!("nvim_set_client_info",nvim_set_client_info,client_info,(id:u64,name:String,version:Dict,type_:String,methods:Dict,attributes:Dict,arena:*mut Arena,err:*mut Error)->());
api_entry!("nvim__chan_set_detach",nvim__chan_set_detach,channel_detach,(id:u64,detach:bool,err:*mut Error)->());
api_entry!("nvim_get_chan_info",nvim_get_chan_info,channel_info,(id:u64,chan:i64,arena:*mut Arena,err:*mut Error)->Dict);
api_entry!("nvim_list_chans",nvim_list_chans,list_channels,(arena:*mut Arena)->Array);
api_entry!("nvim__id",nvim__id,identity,(o:Object,arena:*mut Arena)->Object);
api_entry!("nvim__id_array",nvim__id_array,identity_array,(a:Array,arena:*mut Arena)->Array);
api_entry!("nvim__id_dict",nvim__id_dict,identity_dict,(d:Dict,arena:*mut Arena)->Dict);
api_entry!("nvim__id_float",nvim__id_float,identity_float,(f:f64)->f64);
api_entry!("nvim__stats",nvim__stats,stats,(arena:*mut Arena)->Dict);
api_entry!("nvim_list_uis",nvim_list_uis,list_uis,(arena:*mut Arena)->Array);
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
#[unsafe(export_name = "nvim_set_current_dir")]
pub unsafe extern "C" fn nvim_set_current_dir(dir: String, err: *mut Error) {
    let mut scratch = mem::MaybeUninit::<[u8; MAX_PATH_SCRATCH]>::uninit();
    unsafe { current_dir(vim_host(), dir, scratch.as_mut_ptr().cast(), err) }
}
/// # Safety
/// Retains the Neovim API entry point contract of the retired api/vim.c.
#[allow(non_snake_case)]
#[unsafe(export_name = "nvim__complete_set")]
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
    #[unsafe(no_mangle)] pub unsafe extern "C" fn $name($($arg:$ty),*) { unsafe {$kernel(vim_host(),$($arg),*)} }
}}
native_callback!(reovim_api_vim_term_pause_native,term_pause,(pause:bool,ch:*mut c_void));
native_callback!(reovim_api_vim_term_write_native,term_write,(bytes:*const u8,size:usize,ch:*mut c_void));
native_callback!(reovim_api_vim_term_resize_native,term_resize,(width:u16,height:u16,ch:*mut c_void));
native_callback!(reovim_api_vim_term_resume_native,term_resume,(ch:*mut c_void));
native_callback!(reovim_api_vim_term_close_native,term_close,(ch:*mut c_void));

/// # Safety
/// `out` must hold `capacity` values; it may be null at zero capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_vim_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<ContextOptions>(),
        mem::align_of::<ContextOptions>(),
        mem::offset_of!(ContextOptions, present),
        mem::offset_of!(ContextOptions, types),
        mem::size_of::<NamespaceOptions>(),
        mem::align_of::<NamespaceOptions>(),
        mem::offset_of!(NamespaceOptions, present),
        mem::offset_of!(NamespaceOptions, win),
        mem::size_of::<RuntimeOptions>(),
        mem::align_of::<RuntimeOptions>(),
        mem::offset_of!(RuntimeOptions, is_lua),
        mem::offset_of!(RuntimeOptions, do_source),
        mem::size_of::<EchoOptions>(),
        mem::align_of::<EchoOptions>(),
        mem::offset_of!(EchoOptions, present),
        mem::offset_of!(EchoOptions, err),
        mem::offset_of!(EchoOptions, verbose),
        mem::offset_of!(EchoOptions, truncate),
        mem::offset_of!(EchoOptions, kind),
        mem::offset_of!(EchoOptions, id),
        mem::offset_of!(EchoOptions, title),
        mem::offset_of!(EchoOptions, status),
        mem::offset_of!(EchoOptions, percent),
        mem::offset_of!(EchoOptions, source),
        mem::offset_of!(EchoOptions, data),
        mem::size_of::<RedrawOptions>(),
        mem::align_of::<RedrawOptions>(),
        mem::offset_of!(RedrawOptions, present),
        mem::offset_of!(RedrawOptions, flush),
        mem::offset_of!(RedrawOptions, cursor),
        mem::offset_of!(RedrawOptions, valid),
        mem::offset_of!(RedrawOptions, statuscolumn),
        mem::offset_of!(RedrawOptions, statusline),
        mem::offset_of!(RedrawOptions, tabline),
        mem::offset_of!(RedrawOptions, winbar),
        mem::offset_of!(RedrawOptions, range),
        mem::offset_of!(RedrawOptions, win),
        mem::offset_of!(RedrawOptions, buf),
        mem::size_of::<CompleteOptions>(),
        mem::align_of::<CompleteOptions>(),
        mem::offset_of!(CompleteOptions, present),
        mem::offset_of!(CompleteOptions, info),
        mem::size_of::<TerminalOptions>(),
        mem::align_of::<TerminalOptions>(),
        mem::offset_of!(TerminalOptions, present),
        mem::offset_of!(TerminalOptions, on_input),
        mem::offset_of!(TerminalOptions, force_crlf),
        mem::size_of::<StatuslineOptions>(),
        mem::align_of::<StatuslineOptions>(),
        mem::offset_of!(StatuslineOptions, present),
        mem::offset_of!(StatuslineOptions, win),
        mem::offset_of!(StatuslineOptions, max_width),
        mem::offset_of!(StatuslineOptions, fillchar),
        mem::offset_of!(StatuslineOptions, highlights),
        mem::offset_of!(StatuslineOptions, winbar),
        mem::offset_of!(StatuslineOptions, tabline),
        mem::offset_of!(StatuslineOptions, statuscol_line),
        mem::size_of::<Stats>(),
        mem::align_of::<Stats>(),
        mem::offset_of!(Stats, fsync),
        mem::offset_of!(Stats, redraw),
        mem::offset_of!(Stats, log_skip),
        mem::size_of::<RuntimeCookie>(),
        mem::align_of::<RuntimeCookie>(),
        mem::offset_of!(RuntimeCookie, builder),
        mem::offset_of!(RuntimeCookie, arena),
        mem::size_of::<Host>(),
        mem::align_of::<Host>(),
        mem::offset_of!(Host, helpers),
        mem::offset_of!(Host, windows),
        mem::offset_of!(Host, channels),
        mem::offset_of!(Host, context),
        mem::offset_of!(Host, input),
        mem::offset_of!(Host, state),
        mem::offset_of!(Host, lua),
        mem::offset_of!(Host, buffer_handle),
        mem::offset_of!(Host, autoload),
        mem::offset_of!(Host, context_types_bit),
        mem::offset_of!(Host, context_all),
        mem::offset_of!(Host, mode_capacity),
        mem::offset_of!(Host, stats),
        mem::offset_of!(Host, arena_alloc_count),
        mem::offset_of!(Host, query_parse_count),
        mem::offset_of!(Host, highlights),
        mem::offset_of!(Host, internal_call_mask),
        mem::offset_of!(Host, invalid_channel),
        mem::offset_of!(Host, process_children),
        mem::offset_of!(Host, process_info),
        mem::offset_of!(Host, windows_platform),
        mem::offset_of!(Host, process_fallback_log),
        mem::offset_of!(Host, keys),
        mem::offset_of!(Host, mapping),
        mem::offset_of!(Host, buffers),
        mem::offset_of!(Host, highlight_core),
        mem::offset_of!(Host, screen),
        mem::offset_of!(Host, ns_win_bit),
        mem::offset_of!(Host, hl_update_bit),
        mem::offset_of!(Host, hl_url_bit),
        mem::offset_of!(Host, not_valid),
        mem::offset_of!(Host, mouse_codes),
        mem::offset_of!(Host, term_flags),
        mem::offset_of!(Host, remap),
        mem::offset_of!(Host, compatibility),
        mem::offset_of!(Host, input_busy),
        mem::offset_of!(Host, normal_busy),
        mem::offset_of!(Host, suspend_resume),
        mem::offset_of!(Host, normal),
        mem::offset_of!(Host, key_special),
        mem::offset_of!(Host, key_allocate),
        mem::offset_of!(Host, grids),
        mem::offset_of!(Host, buffer_action),
        mem::offset_of!(Host, buffer_first),
        mem::offset_of!(Host, runtime_flags),
        mem::offset_of!(Host, source),
        mem::offset_of!(Host, source_none),
        mem::offset_of!(Host, max_path),
        mem::offset_of!(Host, cd_global),
        mem::offset_of!(Host, directory),
        mem::offset_of!(Host, ui),
        mem::offset_of!(Host, popup),
        mem::offset_of!(Host, allocated_grid),
        mem::offset_of!(Host, max_schar),
        mem::offset_of!(Host, screenshot),
        mem::offset_of!(Host, clear_redraw),
        mem::offset_of!(Host, marks),
        mem::offset_of!(Host, paste_cancelled),
        mem::offset_of!(Host, buffer_terminal),
        mem::offset_of!(Host, streamed_paste),
        mem::offset_of!(Host, registers),
        mem::offset_of!(Host, put_end),
        mem::offset_of!(Host, messages),
        mem::offset_of!(Host, no_wait_return),
        mem::offset_of!(Host, textlock),
        mem::offset_of!(Host, redraw_bits),
        mem::offset_of!(Host, valid_redraw),
        mem::offset_of!(Host, command_preview),
        mem::offset_of!(Host, complete_info_bit),
        mem::offset_of!(Host, complete_popup_flag),
        mem::offset_of!(Host, storage),
        mem::offset_of!(Host, new_buffer_flags),
        mem::offset_of!(Host, copy_buffer_flags),
        mem::offset_of!(Host, changedticks),
        mem::offset_of!(Host, swap_file),
        mem::offset_of!(Host, modeline),
        mem::offset_of!(Host, memfile_fd),
        mem::offset_of!(Host, scratch_option_ids),
        mem::offset_of!(Host, local_option),
        mem::offset_of!(Host, buffer_option_scope),
        mem::offset_of!(Host, new_buffer_events),
        mem::offset_of!(Host, command_buffer),
        mem::offset_of!(Host, command_window_error),
        mem::offset_of!(Host, terminal_bits),
        mem::offset_of!(Host, internal_stream_kind),
        mem::offset_of!(Host, terminal_callbacks),
        mem::offset_of!(Host, terminal_open),
        mem::offset_of!(Host, statusline_bits),
        mem::offset_of!(Host, statusline_groups),
        mem::offset_of!(Host, fold_info),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
