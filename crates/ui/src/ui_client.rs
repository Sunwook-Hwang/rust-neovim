//! UI-client controllers own sequencing and borrow RPC/TUI/OS services.
#[path = "ui_client_retired.rs"]
pub(crate) mod retired;
use crate::event::{channel, rpc_channel, socket, stream_host};
use crate::{
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString},
    highlight::{HlAttrs, core::dictionary::KeyHighlight},
};
use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use core::{ffi::c_void, ptr};

/// Safe Rust runtime state for UI client TUI/restart bookkeeping, replacing all 7 raw `SyncCell`
/// globals in `ui_client_retired.rs`.
struct UiClientState {
    tui: *mut c_void,
    tui_width: i32,
    tui_height: i32,
    tui_term: *mut u8,
    tui_rgb: bool,
    restart_args: ApiArray,
    restart_pending: bool,
}

impl UiClientState {
    const fn new() -> Self {
        Self {
            tui: ptr::null_mut(),
            tui_width: 0,
            tui_height: 0,
            tui_term: c"".as_ptr().cast_mut().cast(),
            tui_rgb: false,
            restart_args: ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
            restart_pending: false,
        }
    }

    fn set_size(&mut self, width: i32, height: i32) {
        self.tui_width = width;
        self.tui_height = height;
    }

    fn set_started(&mut self, tui: *mut c_void, width: i32, height: i32, term: *mut u8, rgb: bool) {
        self.tui = tui;
        self.tui_width = width;
        self.tui_height = height;
        self.tui_term = term;
        self.tui_rgb = rgb;
    }

    fn attach_params(&self) -> (i32, i32, *const u8, bool) {
        (
            self.tui_width,
            self.tui_height,
            self.tui_term.cast_const(),
            self.tui_rgb,
        )
    }

    fn schedule_restart(&mut self, new_args: ApiArray) -> ApiArray {
        self.restart_pending = true;
        core::mem::replace(&mut self.restart_args, new_args)
    }

    fn take_pending_restart(&mut self) -> Option<ApiArray> {
        if self.restart_pending {
            self.restart_pending = false;
            Some(self.restart_args)
        } else {
            None
        }
    }

    fn clear_restart_args(&mut self) -> ApiArray {
        core::mem::replace(
            &mut self.restart_args,
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        )
    }
}

std::thread_local! {
    static CLIENT_STATE: RefCell<UiClientState> = const { RefCell::new(UiClientState::new()) };
}

#[inline]
fn with_client_state<R>(f: impl FnOnce(&mut UiClientState) -> R) -> R {
    CLIENT_STATE.with(|s| f(&mut s.borrow_mut()))
}

#[inline]
pub(super) fn tui_ptr() -> *mut c_void {
    with_client_state(|s| s.tui)
}

/// Pure Safe Rust validator for `grid_resize` event arg kinds (`[grid, width, height]`, all integer).
fn validate_grid_resize_kinds(kinds: &[i32]) -> bool {
    kinds.len() >= 3 && kinds[..3].iter().all(|&k| k == 2)
}

/// Pure Safe Rust span calculation for `raw_line` events (`(end_col, clear_col)`).
fn raw_line_span(start_col: i32, column: i32, clear: i32) -> (i64, i64) {
    let end = i64::from(start_col.wrapping_add(column));
    let clear_end = end + i64::from(clear);
    (end, clear_end)
}

/// Pure Safe Rust validator for `error_exit` event arg kind (`[status]`, integer).
fn validate_error_exit_kind(first_kind: Option<i32>) -> bool {
    first_kind == Some(2)
}

/// The server is this binary (`start_server` spawned it with `--embed`), so it
/// understands rvi-only UI options. Cleared when `:connect` switches servers.
static OWN_SERVER: AtomicBool = AtomicBool::new(false);
/// The last `nvim_ui_attach` asked for `rvi_ascii_runs`, so `grid_line` cells may
/// carry `[text, attr, 0]` runs that the unpacker expands byte by byte.
static ASCII_RUNS: AtomicBool = AtomicBool::new(false);

pub(crate) fn ascii_runs_negotiated() -> bool {
    ASCII_RUNS.load(Relaxed)
}
pub use crate::value::abi_types::UiClientHandler as Handler;
#[repr(C)]
pub struct GridLine {
    pub args: [i32; 3],
    pub cell: i32,
    pub cells: i32,
    pub column: i32,
    pub attribute: i32,
    pub clear: i32,
    pub wrap: bool,
}
unsafe fn string(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() {
                0
            } else {
                crate::garray::string_len(text)
            },
        }
    }
}
fn integer(n: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn boolean(n: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: ApiData { boolean: n },
    }
}
fn array(n: ApiArray) -> ApiObject {
    ApiObject {
        kind: 5,
        data: ApiData { array: n },
    }
}
fn dict(n: ApiDict) -> ApiObject {
    ApiObject {
        kind: 6,
        data: ApiData { dict: n },
    }
}
unsafe fn text(n: *const u8) -> ApiObject {
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData { string: string(n) },
        }
    }
}
const fn empty_api_string() -> ApiString {
    ApiString {
        data: ptr::null_mut(),
        size: 0,
    }
}

const fn empty_api_object() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}

const fn empty_api_pair() -> ApiPair {
    ApiPair {
        key: empty_api_string(),
        value: empty_api_object(),
    }
}

const fn empty_key_highlight() -> KeyHighlight {
    KeyHighlight {
        present: 0,
        altfont: false,
        blink: false,
        bold: false,
        conceal: false,
        dim: false,
        italic: false,
        nocombine: false,
        overline: false,
        reverse: false,
        standout: false,
        strikethrough: false,
        undercurl: false,
        underdashed: false,
        underdotted: false,
        underdouble: false,
        underline: false,
        default: false,
        cterm: ApiDict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        },
        foreground: empty_api_object(),
        fg: empty_api_object(),
        background: empty_api_object(),
        bg: empty_api_object(),
        ctermfg: empty_api_object(),
        ctermbg: empty_api_object(),
        special: empty_api_object(),
        sp: empty_api_object(),
        link: 0,
        link_global: 0,
        fallback: false,
        blend: 0,
        fg_indexed: false,
        bg_indexed: false,
        force: false,
        update: false,
        url: empty_api_string(),
    }
}

pub(crate) const fn empty_callback() -> crate::value::Callback {
    crate::value::Callback {
        data: crate::value::CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: 0,
    }
}

pub(crate) const fn empty_callback_reader() -> crate::value::expression::evaluator::CallbackReader {
    crate::value::expression::evaluator::CallbackReader {
        callback: empty_callback(),
        dict: ptr::null_mut(),
        buffer: crate::garray::GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        },
        eof: false,
        buffered: false,
        forward_error: false,
        kind: ptr::null(),
    }
}

fn push_pair(
    pairs: &mut [ApiPair],
    size: &mut usize,
    key: &'static core::ffi::CStr,
    value: ApiObject,
) {
    pairs[*size] = ApiPair {
        key: ApiString {
            data: key.as_ptr().cast_mut().cast(),
            size: key.to_bytes().len(),
        },
        value,
    };
    *size += 1;
}

unsafe fn attach(width: i32, height: i32, term: *const u8, rgb: bool) {
    // SAFETY: Caller guarantees editor globals and RPC channel state are live on the main thread.
    unsafe {
        let mut opts = [empty_api_pair(); 9];
        let mut size = 0;
        push_pair(&mut opts, &mut size, c"rgb", boolean(rgb));
        push_pair(&mut opts, &mut size, c"ext_linegrid", boolean(true));
        push_pair(&mut opts, &mut size, c"ext_termcolors", boolean(true));
        let ascii_runs = OWN_SERVER.load(Relaxed);
        ASCII_RUNS.store(ascii_runs, Relaxed);
        if ascii_runs {
            push_pair(&mut opts, &mut size, c"rvi_ascii_runs", boolean(true));
        }
        if !term.is_null() {
            push_pair(&mut opts, &mut size, c"term_name", text(term));
        }
        push_pair(
            &mut opts,
            &mut size,
            c"term_colors",
            integer(i64::from(
                *crate::startup::globals_retired::t_colors
                    .get()
                    .cast_const()
                    .cast::<i32>(),
            )),
        );
        push_pair(
            &mut opts,
            &mut size,
            c"stdin_tty",
            boolean(reovim_base::editor_globals::stdin_isatty()),
        );
        push_pair(
            &mut opts,
            &mut size,
            c"stdout_tty",
            boolean(reovim_base::editor_globals::stdout_isatty()),
        );
        if *crate::startup::globals_retired::ui_client_forward_stdin
            .get()
            .cast::<bool>()
        {
            push_pair(&mut opts, &mut size, c"stdin_fd", integer(3));
            *crate::startup::globals_retired::ui_client_forward_stdin
                .get()
                .cast::<bool>() = false;
        }
        let mut args = [
            integer(i64::from(width)),
            integer(i64::from(height)),
            dict(ApiDict {
                size,
                capacity: 9,
                items: opts.as_mut_ptr(),
            }),
        ];
        crate::event::rpc_channel::reovim_rpc_channel_rpc_send_event(
            *crate::startup::globals_retired::ui_client_channel_id
                .get()
                .cast::<u64>(),
            c"nvim_ui_attach".as_ptr().cast(),
            ApiArray {
                size: 3,
                capacity: 3,
                items: args.as_mut_ptr(),
            },
        );
        reovim_base::editor_globals::set_ui_client_attached(true);
        crate::profile::reovim_startup_message(c"nvim_ui_attach".as_ptr().cast(), ptr::null());
        let m = crate::api::incoming::reovim_api_direct_api_metadata();
        let metadata = m.data.dict;
        assert!(metadata.size > 0);
        let metadata_items = core::slice::from_raw_parts(metadata.items, metadata.size);
        let version = metadata_items
            .iter()
            .find(|item| core::ffi::CStr::from_ptr(item.key.data.cast()) == c"version")
            .map(|item| item.value.data.dict)
            .unwrap_or_else(|| std::process::abort());
        let mut info = [empty_api_pair(); 9];
        let mut size = 0;
        push_pair(
            &mut info,
            &mut size,
            c"website",
            text(c"https://neovim.io".as_ptr().cast()),
        );
        push_pair(
            &mut info,
            &mut size,
            c"license",
            text(c"Apache 2".as_ptr().cast()),
        );
        push_pair(
            &mut info,
            &mut size,
            c"pid",
            integer(std::process::id() as i64),
        );
        let empty = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let mut args = [
            text(c"nvim-tui".as_ptr().cast()),
            dict(version),
            text(c"ui".as_ptr().cast()),
            array(empty),
            dict(ApiDict {
                size,
                capacity: 9,
                items: info.as_mut_ptr(),
            }),
        ];
        crate::event::rpc_channel::reovim_rpc_channel_rpc_send_event(
            *crate::startup::globals_retired::ui_client_channel_id
                .get()
                .cast::<u64>(),
            c"nvim_set_client_info".as_ptr().cast(),
            ApiArray {
                size: 5,
                capacity: 5,
                items: args.as_mut_ptr(),
            },
        );
        crate::profile::reovim_startup_message(
            c"nvim_set_client_info".as_ptr().cast(),
            ptr::null(),
        );
    }
}
unsafe fn start_server(exepath: *const u8, argc: usize, argv: *const *const u8) -> u64 {
    unsafe {
        let args =
            reovim_base::allocation::ops::malloc((2 + argc) * core::mem::size_of::<*mut u8>())
                .cast::<*mut u8>();
        *args = crate::allocation::reovim_xstrdup(*argv);
        *args.add(1) = crate::allocation::reovim_xstrdup(c"--embed".as_ptr().cast());
        for i in 1..argc {
            *args.add(i + 1) = crate::allocation::reovim_xstrdup(*argv.add(i));
        }
        *args.add(argc + 1) = ptr::null_mut();
        let channel = retired::reovim_ui_client_start_job(args, exepath);
        if channel == 0 {
            return 0;
        }
        OWN_SERVER.store(true, Relaxed);
        if *crate::startup::globals_retired::ui_client_forward_stdin
            .get()
            .cast::<bool>()
        {
            retired::reovim_ui_client_replace_stdin(
                if *crate::startup::globals_retired::stderr_isatty
                    .get()
                    .cast_const()
                    .cast::<bool>()
                {
                    2
                } else {
                    1
                },
            );
        }
        channel
    }
}
fn resize(args: ApiArray) {
    // SAFETY: Main-thread UI event handler; `args.items` is valid for `args.size` entries when non-empty.
    unsafe {
        let kinds = [
            if args.size > 0 {
                (*args.items).kind
            } else {
                -1
            },
            if args.size > 1 {
                (*args.items.add(1)).kind
            } else {
                -1
            },
            if args.size > 2 {
                (*args.items.add(2)).kind
            } else {
                -1
            },
        ];
        if !validate_grid_resize_kinds(&kinds[..args.size.min(3)]) {
            retired::reovim_ui_client_log(0, c"grid_resize".as_ptr().cast(), ptr::null(), 0);
            return;
        }
        let width = (*args.items.add(1)).data.integer;
        let height = (*args.items.add(2)).data.integer;
        crate::tui::reovim_tui_grid_resize(tui_ptr(), width, height);
        if reovim_base::editor_globals::grid_line_buf_size() < width as usize {
            reovim_base::allocation::ops::free(
                (*crate::startup::globals_retired::grid_line_buf_char
                    .get()
                    .cast::<*mut u32>())
                .cast(),
            );
            reovim_base::allocation::ops::free(
                (*crate::startup::globals_retired::grid_line_buf_attr
                    .get()
                    .cast::<*mut i32>())
                .cast(),
            );
            reovim_base::editor_globals::set_grid_line_buf_size(width as usize);
            *crate::startup::globals_retired::grid_line_buf_char
                .get()
                .cast::<*mut u32>() = reovim_base::allocation::ops::malloc(
                reovim_base::editor_globals::grid_line_buf_size() * core::mem::size_of::<u32>(),
            )
            .cast();
            *crate::startup::globals_retired::grid_line_buf_attr
                .get()
                .cast::<*mut i32>() = reovim_base::allocation::ops::malloc(
                reovim_base::editor_globals::grid_line_buf_size() * core::mem::size_of::<i32>(),
            )
            .cast();
        }
    }
}
fn attributes(d: ApiDict, rgb: bool) -> HlAttrs {
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    let mut key = empty_key_highlight();
    let mut url = false;
    if !retired::reovim_ui_client_parse_highlight(d, &mut key, &mut err, &mut url) {
        return HlAttrs {
            rgb_ae_attr: 0,
            cterm_ae_attr: 0,
            rgb_fg_color: -1,
            rgb_bg_color: -1,
            rgb_sp_color: -1,
            cterm_fg_color: 0,
            cterm_bg_color: 0,
            hl_blend: -1,
            url: -1,
        };
    }
    // SAFETY: `key` and `err` are valid stack locals; `key.url.data` is valid when `url` is set.
    unsafe {
        let mut attrs = crate::highlight::core::abi::reovim_hlcore_dict2hlattrs(
            &mut key,
            rgb,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut err,
        );
        if url {
            attrs.url = crate::tui::reovim_tui_add_url(key.url.data);
        }
        attrs
    }
}
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C" fn connect_event(args: *mut *mut c_void) {
    unsafe {
        let address = (*args).cast::<u8>();
        let mut err = c"".as_ptr().cast();
        let tcp = !crate::event::socket::reovim_event_socket_socket_address_tcp_host_end(address)
            .is_null();
        let reader = empty_callback_reader();
        let channel = crate::event::channel::reovim_channel_channel_connect(
            tcp,
            address,
            true,
            &reader,
            50,
            &mut err,
            ptr::null_mut(),
        );
        if *err != 0 {
            retired::reovim_ui_client_log(1, address, err, 0);
            reovim_base::allocation::ops::free(address.cast());
            reovim_base::editor_globals::set_ui_client_exit_status(1);
            retired::os_exit(1);
        }
        *crate::startup::globals_retired::ui_client_channel_id
            .get()
            .cast::<u64>() = channel;
        let (width, height, term, rgb) = with_client_state(|s| s.attach_params());
        attach(width, height, term, rgb);
        retired::reovim_ui_client_log(3, address, ptr::null(), channel);
        reovim_base::allocation::ops::free(address.cast());
    }
}
fn restart() {
    let Some(args) = with_client_state(UiClientState::take_pending_restart) else {
        return;
    };
    // SAFETY: `args` is a valid copied `ApiArray` owned by `UiClientState`, and channel services are live.
    unsafe {
        if args.size < 1 || (*args.items).kind != 4 {
            retired::reovim_ui_client_log(0, c"restart".as_ptr().cast(), ptr::null(), 0);
        } else {
            let address = (*args.items).data.string.data;
            let tcp =
                !crate::event::socket::reovim_event_socket_socket_address_tcp_host_end(address)
                    .is_null();
            let mut err = c"".as_ptr().cast();
            let reader = empty_callback_reader();
            let channel = crate::event::channel::reovim_channel_channel_connect(
                tcp,
                address,
                true,
                &reader,
                50,
                &mut err,
                ptr::null_mut(),
            );
            if *err != 0 {
                retired::reovim_ui_client_log(2, address, err, 0);
            } else {
                *crate::startup::globals_retired::ui_client_channel_id
                    .get()
                    .cast::<u64>() = channel;
                let (width, height, term, rgb) = with_client_state(|s| s.attach_params());
                attach(width, height, term, rgb);
                retired::reovim_ui_client_log(4, address, ptr::null(), channel);
            }
        }
        // Reload after callbacks, matching Native cleanup of its current restart array.
        let to_free = with_client_state(UiClientState::clear_restart_args);
        crate::api::incoming::reovim_api_direct_api_free_array(to_free);
    }
}
fn run() -> ! {
    // SAFETY: Main UI client entry point initializes TUI state and runs the event loop.
    unsafe {
        let (mut tui, mut width, mut height, mut term, mut rgb) =
            with_client_state(|s| (s.tui, s.tui_width, s.tui_height, s.tui_term, s.tui_rgb));
        crate::tui::reovim_tui_start(&mut tui, &mut width, &mut height, &mut term, &mut rgb);
        with_client_state(|s| s.set_started(tui, width, height, term, rgb));
        attach(width, height, term.cast_const(), rgb);
        if crate::environment::reovim_os_env_exists(c"__NVIM_TEST_LOG".as_ptr().cast(), true) {
            retired::reovim_ui_client_log(5, ptr::null(), ptr::null(), 0);
        }
        crate::profile::reovim_startup_finish();
    }
    loop {
        retired::reovim_ui_client_process_events();
    }
}
macro_rules! export {
    (safe $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Main-thread UI-client storage and RPC/TUI/OS services are live.
            unsafe { $body }
        }
    };
    (safe_body $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
    ($name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native-owned UI-client storage and existing RPC/TUI/OS contracts remain valid.
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the native UI-client storage and RPC/TUI/OS contracts.
            unsafe { $body }
        }
    };
}
macro_rules! internal {
    (safe $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Main-thread UI-client storage and RPC/TUI/OS services are live.
            unsafe { $body }
        }
    };
    (safe_body $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
    ($name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native-owned UI-client storage and existing RPC/TUI/OS contracts remain valid.
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the native UI-client storage and RPC/TUI/OS contracts.
            unsafe { $body }
        }
    };
}
internal!(reovim_ui_client_start_server,(exepath:*const u8,argc:usize,argv:*const *const u8)->u64,{start_server(exepath,argc,argv)});
export!(reovim_ui_client_attach,(width:i32,height:i32,term:*const u8,rgb:bool)->(),{attach(width,height,term,rgb)});
internal!(safe reovim_ui_client_detach,()->(),{crate::event::rpc_channel::reovim_rpc_channel_rpc_send_event(*crate::startup::globals_retired::ui_client_channel_id.get().cast::<u64>(),c"nvim_ui_detach".as_ptr().cast(),ApiArray{size:0,capacity:0,items:ptr::null_mut()});reovim_base::editor_globals::set_ui_client_attached(false);});
internal!(safe_body reovim_ui_client_run,()->!,{run()});
export!(safe reovim_ui_client_stop,()->(),{reovim_base::editor_globals::set_ui_client_attached(false);let tui=tui_ptr();if !crate::tui::reovim_tui_is_stopped(tui){crate::tui::reovim_tui_stop(tui);}});
export!(safe reovim_ui_client_set_size,(width:i32,height:i32)->(),{if reovim_base::editor_globals::ui_client_attached(){let mut args=[integer(i64::from(width)),integer(i64::from(height))];crate::event::rpc_channel::reovim_rpc_channel_rpc_send_event(*crate::startup::globals_retired::ui_client_channel_id.get().cast::<u64>(),c"nvim_ui_try_resize".as_ptr().cast(),ApiArray{size:2,capacity:2,items:args.as_mut_ptr()});}with_client_state(|s|s.set_size(width,height));});
internal!(reovim_ui_client_get_redraw_handler,(name:*const u8,length:usize,error:*mut ApiError)->Handler,{let _=error;let hash=retired::ui_client_handler_hash(name,length);if hash<0{Handler{name:ptr::null(),function:None}}else{*(crate::ui_client::retired::EVENT_HANDLERS.0.as_ptr()).add(hash as usize)}});
internal!(reovim_handle_ui_client_redraw,(channel:u64,args:ApiArray,arena:*mut crate::allocation::Arena,error:*mut ApiError)->ApiObject,{let _=(channel,args,arena);crate::api::incoming::reovim_api_indirect_reovim_ui_client_request_error(error);ApiObject{kind:0,data:ApiData{integer:0}}});
export!(safe_body reovim_ui_client_dict2hlattrs,(d:ApiDict,rgb:bool)->HlAttrs,{attributes(d,rgb)});
pub unsafe extern "C" fn reovim_ui_client_event_grid_resize(args: ApiArray) {
    resize(args);
}
pub unsafe extern "C" fn reovim_ui_client_event_grid_line(args: ApiArray) {
    let _ = args;
    std::process::abort();
}
export!(reovim_ui_client_event_raw_line,(line:*mut GridLine)->(),{let g=&*line;let (end,clear)=raw_line_span(g.args[2],g.column,g.clear);crate::tui::reovim_tui_raw_line(tui_ptr(),i64::from(g.args[1]),i64::from(g.args[2]),end,clear,i64::from(g.attribute),i32::from(g.wrap),*crate::startup::globals_retired::grid_line_buf_char.get().cast::<*mut u32>(),*crate::startup::globals_retired::grid_line_buf_attr.get().cast::<*mut i32>());});
internal!(reovim_ui_client_event_connect,(args:ApiArray)->(),{if args.size<1 || (*args.items).kind!=4 {retired::reovim_ui_client_log(6,c"connect".as_ptr().cast(),ptr::null(),0);return;}let text=(*args.items).data.string;let address=crate::allocation::reovim_xmemdupz(text.data.cast(),text.size).cast();OWN_SERVER.store(false,Relaxed);retired::reovim_ui_client_enqueue_connect(reovim_channel_connect_callback,address);*crate::startup::globals_retired::ui_client_channel_id.get().cast::<u64>()=u64::MAX;});
export!(reovim_ui_client_event_restart,(args:ApiArray)->(),{let copied=crate::api::incoming::reovim_api_direct_copy_array(args,ptr::null_mut());let prev=with_client_state(|s|s.schedule_restart(copied));crate::api::incoming::reovim_api_direct_api_free_array(prev);});
export!(safe_body reovim_ui_client_attach_to_restarted_server,()->(),{restart()});
export!(reovim_ui_client_event_error_exit,(args:ApiArray)->(),{let first_kind=(args.size>=1 && !args.items.is_null()).then(||(*args.items).kind);if !validate_error_exit_kind(first_kind){retired::reovim_ui_client_log(0,c"error_exit".as_ptr().cast(),ptr::null(),0);return;}reovim_base::editor_globals::set_ui_client_error_exit((*args.items).data.integer as i32);});
internal!(safe reovim_ui_client_free_all_mem,()->(),{crate::tui::reovim_tui_free_all_mem(tui_ptr());reovim_base::allocation::ops::free((*crate::startup::globals_retired::grid_line_buf_char.get().cast::<*mut u32>()).cast());reovim_base::allocation::ops::free((*crate::startup::globals_retired::grid_line_buf_attr.get().cast::<*mut i32>()).cast());});
pub use self::connect_event as reovim_channel_connect_callback;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_client_state_lifecycle_and_restart_handoff() {
        let mut s = UiClientState::new();
        assert!(s.tui.is_null());
        assert!(s.take_pending_restart().is_none());

        s.set_started(
            core::ptr::dangling_mut(),
            120,
            40,
            c"xterm-256color".as_ptr().cast_mut().cast(),
            true,
        );
        assert_eq!(s.attach_params().0, 120);
        assert_eq!(s.attach_params().1, 40);
        assert!(s.attach_params().3);

        s.set_size(100, 30);
        assert_eq!((s.tui_width, s.tui_height), (100, 30));

        let a1 = ApiArray {
            size: 1,
            capacity: 1,
            items: core::ptr::dangling_mut(),
        };
        let prev0 = s.schedule_restart(a1);
        assert_eq!(prev0.size, 0);
        assert_eq!(s.take_pending_restart().map(|a| a.size), Some(1));
        assert!(s.take_pending_restart().is_none());
        assert_eq!(s.clear_restart_args().size, 1);
        assert_eq!(s.clear_restart_args().size, 0);
    }

    #[test]
    fn validate_grid_resize_raw_line_span_and_error_exit() {
        assert!(validate_grid_resize_kinds(&[2, 2, 2]));
        assert!(!validate_grid_resize_kinds(&[2, 2]));
        assert!(!validate_grid_resize_kinds(&[2, 4, 2]));

        assert_eq!(raw_line_span(5, 10, 4), (15, 19));

        assert!(validate_error_exit_kind(Some(2)));
        assert!(!validate_error_exit_kind(None));
        assert!(!validate_error_exit_kind(Some(4)));
    }

    #[test]
    fn ui_client_safe_pair_and_empty_constructors() {
        let mut pairs = [super::empty_api_pair(); 4];
        let mut size = 0;
        super::push_pair(&mut pairs, &mut size, c"rgb", super::boolean(true));
        super::push_pair(&mut pairs, &mut size, c"pid", super::integer(123));
        assert_eq!(size, 2);
        assert_eq!(pairs[0].key.size, 3);
        assert_eq!(pairs[0].value.kind, 1);
        assert_eq!(pairs[1].key.size, 3);
        assert_eq!(pairs[1].value.kind, 2);

        let key = super::empty_key_highlight();
        assert_eq!(key.present, 0);
        assert!(!key.bold);
        assert!(key.url.data.is_null());

        let reader = super::empty_callback_reader();
        assert_eq!(reader.callback.kind, 0);
        assert!(reader.dict.is_null());
        assert!(!reader.eof);
    }
}
