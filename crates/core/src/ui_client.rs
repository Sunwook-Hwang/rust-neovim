//! UI-client controllers own sequencing and borrow RPC/TUI/OS services.
#[path = "ui_client_retired.rs"]
pub(crate) mod retired;
use crate::event::{
    channel::retired::reovim_channel_host, libuv_proc::retired::reovim_socket_host,
    rpc_channel::retired::reovim_rpc_channel_host,
};
use crate::{
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString},
    highlight::{HlAttrs, core::dictionary::KeyHighlight},
};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use core::{ffi::c_void, ptr};

/// The server is this binary (`start_server` spawned it with `--embed`), so it
/// understands rvi-only UI options. Cleared when `:connect` switches servers.
static OWN_SERVER: AtomicBool = AtomicBool::new(false);
/// The last `nvim_ui_attach` asked for `rvi_ascii_runs`, so `grid_line` cells may
/// carry `[text, attr, 0]` runs that the unpacker expands byte by byte.
static ASCII_RUNS: AtomicBool = AtomicBool::new(false);

pub(crate) fn ascii_runs_negotiated() -> bool {
    ASCII_RUNS.load(Relaxed)
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Handler {
    pub name: *const u8,
    pub function: Option<unsafe extern "C" fn(ApiArray)>,
}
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
/// Every former `Host` field is a direct reference now; the type stays as an address token
/// because `tui/life.rs` declares `reovim_ui_client_host` and passes it to the `internal!` exports.
pub type Host = u8;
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
unsafe fn put(pairs: &mut [ApiPair], size: &mut usize, key: &core::ffi::CStr, value: ApiObject) {
    unsafe {
        pairs[*size] = ApiPair {
            key: string(key.as_ptr().cast()),
            value,
        };
        *size += 1;
    }
}
unsafe fn attach(width: i32, height: i32, term: *const u8, rgb: bool) {
    unsafe {
        let mut opts: [ApiPair; 9] = core::mem::zeroed();
        let mut size = 0;
        put(&mut opts, &mut size, c"rgb", boolean(rgb));
        put(&mut opts, &mut size, c"ext_linegrid", boolean(true));
        put(&mut opts, &mut size, c"ext_termcolors", boolean(true));
        let ascii_runs = OWN_SERVER.load(Relaxed);
        ASCII_RUNS.store(ascii_runs, Relaxed);
        if ascii_runs {
            put(&mut opts, &mut size, c"rvi_ascii_runs", boolean(true));
        }
        if !term.is_null() {
            put(&mut opts, &mut size, c"term_name", text(term));
        }
        put(
            &mut opts,
            &mut size,
            c"term_colors",
            integer(i64::from(
                *(&raw const crate::startup::globals_retired::t_colors).cast::<i32>(),
            )),
        );
        put(
            &mut opts,
            &mut size,
            c"stdin_tty",
            boolean(*(&raw const crate::startup::globals_retired::stdin_isatty).cast::<bool>()),
        );
        put(
            &mut opts,
            &mut size,
            c"stdout_tty",
            boolean(*(&raw const crate::startup::globals_retired::stdout_isatty).cast::<bool>()),
        );
        if *(&raw mut crate::startup::globals_retired::ui_client_forward_stdin).cast::<bool>() {
            put(&mut opts, &mut size, c"stdin_fd", integer(3));
            *(&raw mut crate::startup::globals_retired::ui_client_forward_stdin).cast::<bool>() =
                false;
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
            *(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>(),
            c"nvim_ui_attach".as_ptr().cast(),
            ApiArray {
                size: 3,
                capacity: 3,
                items: args.as_mut_ptr(),
            },
            &raw const reovim_rpc_channel_host,
        );
        *(&raw mut crate::startup::globals_retired::ui_client_attached).cast::<bool>() = true;
        crate::profile::reovim_startup_message(
            c"nvim_ui_attach".as_ptr().cast(),
            ptr::null(),
            (&raw const crate::ui_client::retired::reovim_startup_host)
                .cast::<crate::profile::StartupHost>(),
        );
        let m = crate::api::incoming::reovim_api_direct_api_metadata();
        let metadata = m.data.dict;
        assert!(metadata.size > 0);
        let mut version = ApiDict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        for i in 0..metadata.size {
            let item = *metadata.items.add(i);
            if core::ffi::CStr::from_ptr(item.key.data.cast()) == c"version" {
                version = item.value.data.dict;
                break;
            } else if i + 1 == metadata.size {
                std::process::abort();
            }
        }
        let mut info: [ApiPair; 9] = core::mem::zeroed();
        let mut size = 0;
        put(
            &mut info,
            &mut size,
            c"website",
            text(c"https://neovim.io".as_ptr().cast()),
        );
        put(
            &mut info,
            &mut size,
            c"license",
            text(c"Apache 2".as_ptr().cast()),
        );
        put(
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
            *(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>(),
            c"nvim_set_client_info".as_ptr().cast(),
            ApiArray {
                size: 5,
                capacity: 5,
                items: args.as_mut_ptr(),
            },
            &raw const reovim_rpc_channel_host,
        );
        crate::profile::reovim_startup_message(
            c"nvim_set_client_info".as_ptr().cast(),
            ptr::null(),
            (&raw const crate::ui_client::retired::reovim_startup_host)
                .cast::<crate::profile::StartupHost>(),
        );
    }
}
unsafe fn start_server(exepath: *const u8, argc: usize, argv: *const *const u8) -> u64 {
    unsafe {
        let args = (*(&raw const crate::ui_client::retired::reovim_allocation_host)
            .cast::<crate::allocation::AllocationHost>())
        .malloc((2 + argc) * core::mem::size_of::<*mut u8>())
        .cast::<*mut u8>();
        *args = crate::allocation::reovim_xstrdup(
            *argv,
            (&raw const crate::ui_client::retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>(),
        );
        *args.add(1) = crate::allocation::reovim_xstrdup(
            c"--embed".as_ptr().cast(),
            (&raw const crate::ui_client::retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>(),
        );
        for i in 1..argc {
            *args.add(i + 1) = crate::allocation::reovim_xstrdup(
                *argv.add(i),
                (&raw const crate::ui_client::retired::reovim_allocation_host)
                    .cast::<crate::allocation::AllocationHost>(),
            );
        }
        *args.add(argc + 1) = ptr::null_mut();
        let channel = retired::reovim_ui_client_start_job(args, exepath);
        if channel == 0 {
            return 0;
        }
        OWN_SERVER.store(true, Relaxed);
        if *(&raw mut crate::startup::globals_retired::ui_client_forward_stdin).cast::<bool>() {
            retired::reovim_ui_client_replace_stdin(
                if *(&raw const crate::startup::globals_retired::stderr_isatty).cast::<bool>() {
                    2
                } else {
                    1
                },
            );
        }
        channel
    }
}
unsafe fn resize(args: ApiArray) {
    unsafe {
        if args.size < 3 || (0..3).any(|i| (*args.items.add(i)).kind != 2) {
            retired::reovim_ui_client_log(0, c"grid_resize".as_ptr().cast(), ptr::null(), 0);
            return;
        }
        let _grid = (*args.items).data.integer;
        let width = (*args.items.add(1)).data.integer;
        let height = (*args.items.add(2)).data.integer;
        crate::tui::reovim_tui_grid_resize(
            *(&raw mut crate::ui_client::retired::tui).cast::<*mut core::ffi::c_void>(),
            width,
            height,
        );
        if *(&raw mut crate::startup::globals_retired::grid_line_buf_size).cast::<usize>()
            < width as usize
        {
            (*(&raw const crate::ui_client::retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>())
            .free(
                (*(&raw mut crate::startup::globals_retired::grid_line_buf_char)
                    .cast::<*mut u32>())
                .cast(),
            );
            (*(&raw const crate::ui_client::retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>())
            .free(
                (*(&raw mut crate::startup::globals_retired::grid_line_buf_attr)
                    .cast::<*mut i32>())
                .cast(),
            );
            *(&raw mut crate::startup::globals_retired::grid_line_buf_size).cast::<usize>() =
                width as usize;
            *(&raw mut crate::startup::globals_retired::grid_line_buf_char).cast::<*mut u32>() =
                (*(&raw const crate::ui_client::retired::reovim_allocation_host)
                    .cast::<crate::allocation::AllocationHost>())
                .malloc(
                    *(&raw mut crate::startup::globals_retired::grid_line_buf_size).cast::<usize>()
                        * core::mem::size_of::<u32>(),
                )
                .cast();
            *(&raw mut crate::startup::globals_retired::grid_line_buf_attr).cast::<*mut i32>() =
                (*(&raw const crate::ui_client::retired::reovim_allocation_host)
                    .cast::<crate::allocation::AllocationHost>())
                .malloc(
                    *(&raw mut crate::startup::globals_retired::grid_line_buf_size).cast::<usize>()
                        * core::mem::size_of::<i32>(),
                )
                .cast();
        }
    }
}
unsafe fn attributes(d: ApiDict, rgb: bool) -> HlAttrs {
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let mut key: KeyHighlight = core::mem::zeroed();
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
        let mut attrs = crate::highlight::core::abi::reovim_hlcore_dict2hlattrs(
            &mut key,
            rgb,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut err,
            (&raw const crate::ui_client::retired::reovim_highlight_core_host)
                .cast::<crate::highlight::core::Host>(),
        );
        if url {
            attrs.url = crate::tui::reovim_tui_add_url(key.url.data);
        }
        attrs
    }
}
unsafe fn connect_event(args: *mut *mut c_void) {
    unsafe {
        let address = (*args).cast::<u8>();
        let mut err = c"".as_ptr().cast();
        let tcp = !crate::event::socket::reovim_event_socket_socket_address_tcp_host_end(
            address,
            &raw const reovim_socket_host,
        )
        .is_null();
        let reader: crate::value::expression::evaluator::CallbackReader = core::mem::zeroed();
        let channel = crate::event::channel::reovim_channel_channel_connect(
            tcp,
            address,
            true,
            &reader,
            50,
            &mut err,
            ptr::null_mut(),
            &raw const reovim_channel_host,
        );
        if *err != 0 {
            retired::reovim_ui_client_log(1, address, err, 0);
            (*(&raw const crate::ui_client::retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>())
            .free(address.cast());
            *(&raw mut crate::startup::globals_retired::ui_client_exit_status).cast::<i32>() = 1;
            retired::os_exit(1);
        }
        *(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>() = channel;
        attach(
            *(&raw mut crate::ui_client::retired::tui_width).cast::<i32>(),
            *(&raw mut crate::ui_client::retired::tui_height).cast::<i32>(),
            *(&raw mut crate::ui_client::retired::tui_term).cast::<*mut u8>(),
            *(&raw mut crate::ui_client::retired::tui_rgb).cast::<bool>(),
        );
        retired::reovim_ui_client_log(3, address, ptr::null(), channel);
        (*(&raw const crate::ui_client::retired::reovim_allocation_host)
            .cast::<crate::allocation::AllocationHost>())
        .free(address.cast());
    }
}
unsafe fn restart() {
    unsafe {
        if !*(&raw mut crate::ui_client::retired::restart_pending).cast::<bool>() {
            return;
        }
        *(&raw mut crate::ui_client::retired::restart_pending).cast::<bool>() = false;
        let args = *(&raw mut crate::ui_client::retired::restart_args)
            .cast::<crate::decoration::ApiArray>();
        if args.size < 1 || (*args.items).kind != 4 {
            retired::reovim_ui_client_log(0, c"restart".as_ptr().cast(), ptr::null(), 0);
        } else {
            let address = (*args.items).data.string.data;
            let tcp = !crate::event::socket::reovim_event_socket_socket_address_tcp_host_end(
                address,
                &raw const reovim_socket_host,
            )
            .is_null();
            let mut err = c"".as_ptr().cast();
            let reader: crate::value::expression::evaluator::CallbackReader = core::mem::zeroed();
            let channel = crate::event::channel::reovim_channel_channel_connect(
                tcp,
                address,
                true,
                &reader,
                50,
                &mut err,
                ptr::null_mut(),
                &raw const reovim_channel_host,
            );
            if *err != 0 {
                retired::reovim_ui_client_log(2, address, err, 0);
            } else {
                *(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>() =
                    channel;
                attach(
                    *(&raw mut crate::ui_client::retired::tui_width).cast::<i32>(),
                    *(&raw mut crate::ui_client::retired::tui_height).cast::<i32>(),
                    *(&raw mut crate::ui_client::retired::tui_term).cast::<*mut u8>(),
                    *(&raw mut crate::ui_client::retired::tui_rgb).cast::<bool>(),
                );
                retired::reovim_ui_client_log(4, address, ptr::null(), channel);
            }
        }
        // Reload after callbacks, matching Native cleanup of its current restart array.
        crate::api::incoming::reovim_api_direct_api_free_array(
            *(&raw mut crate::ui_client::retired::restart_args)
                .cast::<crate::decoration::ApiArray>(),
        );
        *(&raw mut crate::ui_client::retired::restart_args).cast::<crate::decoration::ApiArray>() =
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
    }
}
unsafe fn run() -> ! {
    unsafe {
        crate::tui::reovim_tui_start(
            (&raw mut crate::ui_client::retired::tui).cast::<*mut core::ffi::c_void>(),
            (&raw mut crate::ui_client::retired::tui_width).cast::<i32>(),
            (&raw mut crate::ui_client::retired::tui_height).cast::<i32>(),
            (&raw mut crate::ui_client::retired::tui_term).cast::<*mut u8>(),
            (&raw mut crate::ui_client::retired::tui_rgb).cast::<bool>(),
        );
        attach(
            *(&raw mut crate::ui_client::retired::tui_width).cast::<i32>(),
            *(&raw mut crate::ui_client::retired::tui_height).cast::<i32>(),
            *(&raw mut crate::ui_client::retired::tui_term).cast::<*mut u8>(),
            *(&raw mut crate::ui_client::retired::tui_rgb).cast::<bool>(),
        );
        if crate::environment::reovim_os_env_exists(c"__NVIM_TEST_LOG".as_ptr().cast(), true) {
            retired::reovim_ui_client_log(5, ptr::null(), ptr::null(), 0);
        }
        crate::profile::reovim_startup_finish(
            (&raw const crate::ui_client::retired::reovim_startup_host)
                .cast::<crate::profile::StartupHost>(),
        );
        loop {
            retired::reovim_ui_client_process_events();
        }
    }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Native-owned UI-client storage and existing RPC/TUI/OS contracts remain valid.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const Host)->$ret {unsafe {let $h=&*host;$body}}
 };
}
macro_rules! internal {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Native-owned UI-client storage and existing RPC/TUI/OS contracts remain valid.
 pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const Host)->$ret {unsafe {let $h=&*host;$body}}
 };
}
internal!(reovim_ui_client_start_server,(exepath:*const u8,argc:usize,argv:*const *const u8)->u64,_h,{start_server(exepath,argc,argv)});
export!(reovim_ui_client_attach,(width:i32,height:i32,term:*const u8,rgb:bool)->(),_h,{attach(width,height,term,rgb)});
internal!(reovim_ui_client_detach,()->(),_h,{crate::event::rpc_channel::reovim_rpc_channel_rpc_send_event(*(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>(),c"nvim_ui_detach".as_ptr().cast(),ApiArray{size:0,capacity:0,items:ptr::null_mut()},&raw const reovim_rpc_channel_host);*(&raw mut crate::startup::globals_retired::ui_client_attached).cast::<bool>()=false;});
internal!(reovim_ui_client_run,()->!,_h,{run()});
export!(reovim_ui_client_stop,()->(),_h,{*(&raw mut crate::startup::globals_retired::ui_client_attached).cast::<bool>()=false;if !crate::tui::reovim_tui_is_stopped(*(&raw mut crate::ui_client::retired::tui).cast::<*mut core::ffi::c_void>()){crate::tui::reovim_tui_stop(*(&raw mut crate::ui_client::retired::tui).cast::<*mut core::ffi::c_void>());}});
export!(reovim_ui_client_set_size,(width:i32,height:i32)->(),_h,{if *(&raw mut crate::startup::globals_retired::ui_client_attached).cast::<bool>() {let mut args=[integer(i64::from(width)),integer(i64::from(height))];crate::event::rpc_channel::reovim_rpc_channel_rpc_send_event(*(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>(),c"nvim_ui_try_resize".as_ptr().cast(),ApiArray{size:2,capacity:2,items:args.as_mut_ptr()},&raw const reovim_rpc_channel_host);}*(&raw mut crate::ui_client::retired::tui_width).cast::<i32>()=width;*(&raw mut crate::ui_client::retired::tui_height).cast::<i32>()=height;});
internal!(reovim_ui_client_get_redraw_handler,(name:*const u8,length:usize,error:*mut ApiError)->Handler,_h,{let _=error;let hash=retired::ui_client_handler_hash(name,length);if hash<0{Handler{name:ptr::null(),function:None}}else{*(crate::ui_client::retired::EVENT_HANDLERS.0.as_ptr()).add(hash as usize)}});
internal!(reovim_handle_ui_client_redraw,(channel:u64,args:ApiArray,arena:*mut crate::allocation::Arena,error:*mut ApiError)->ApiObject,h,{let _=(channel,args,arena,h);crate::api::incoming::reovim_api_indirect_reovim_ui_client_request_error(error);ApiObject{kind:0,data:ApiData{integer:0}}});
export!(reovim_ui_client_dict2hlattrs,(d:ApiDict,rgb:bool)->HlAttrs,_h,{attributes(d,rgb)});
export!(reovim_ui_client_event_grid_resize,(args:ApiArray)->(),_h,{resize(args)});
internal!(reovim_ui_client_event_grid_line,(args:ApiArray)->!,h,{let _=(args,h);std::process::abort();});
export!(reovim_ui_client_event_raw_line,(line:*mut GridLine)->(),_h,{let g=&*line;let end=i64::from(g.args[2].wrapping_add(g.column));let clear=end+i64::from(g.clear);crate::tui::reovim_tui_raw_line(*(&raw mut crate::ui_client::retired::tui).cast::<*mut core::ffi::c_void>(),i64::from(g.args[1]),i64::from(g.args[2]),end,clear,i64::from(g.attribute),i32::from(g.wrap),*(&raw mut crate::startup::globals_retired::grid_line_buf_char).cast::<*mut u32>(),*(&raw mut crate::startup::globals_retired::grid_line_buf_attr).cast::<*mut i32>());});
internal!(reovim_ui_client_event_connect,(args:ApiArray)->(),h,{if args.size<1 || (*args.items).kind!=4 {retired::reovim_ui_client_log(6,c"connect".as_ptr().cast(),ptr::null(),0);return;}let text=(*args.items).data.string;let address=crate::allocation::reovim_xmemdupz(text.data.cast(),text.size,(&raw const crate::ui_client::retired::reovim_allocation_host).cast::<crate::allocation::AllocationHost>()).cast();OWN_SERVER.store(false,Relaxed);retired::reovim_ui_client_enqueue_connect(reovim_channel_connect_callback,address,h);*(&raw mut crate::startup::globals_retired::ui_client_channel_id).cast::<u64>()=u64::MAX;});
internal!(reovim_channel_connect_event,(args:*mut *mut c_void)->(),_h,{connect_event(args)});
export!(reovim_ui_client_event_restart,(args:ApiArray)->(),_h,{crate::api::incoming::reovim_api_direct_api_free_array(*(&raw mut crate::ui_client::retired::restart_args).cast::<crate::decoration::ApiArray>());*(&raw mut crate::ui_client::retired::restart_args).cast::<crate::decoration::ApiArray>()=crate::api::incoming::reovim_api_direct_copy_array(args,ptr::null_mut());*(&raw mut crate::ui_client::retired::restart_pending).cast::<bool>()=true;});
export!(reovim_ui_client_attach_to_restarted_server,()->(),_h,{restart()});
export!(reovim_ui_client_event_error_exit,(args:ApiArray)->(),_h,{if args.size<1 || (*args.items).kind!=2 {retired::reovim_ui_client_log(0,c"error_exit".as_ptr().cast(),ptr::null(),0);return;}*(&raw mut crate::startup::globals_retired::ui_client_error_exit).cast::<i32>()=(*args.items).data.integer as i32;});
internal!(reovim_ui_client_free_all_mem,()->(),_h,{crate::tui::reovim_tui_free_all_mem(*(&raw mut crate::ui_client::retired::tui).cast::<*mut core::ffi::c_void>());(*(&raw const crate::ui_client::retired::reovim_allocation_host).cast::<crate::allocation::AllocationHost>()).free((*(&raw mut crate::startup::globals_retired::grid_line_buf_char).cast::<*mut u32>()).cast());(*(&raw const crate::ui_client::retired::reovim_allocation_host).cast::<crate::allocation::AllocationHost>()).free((*(&raw mut crate::startup::globals_retired::grid_line_buf_attr).cast::<*mut i32>()).cast());});
/// # Safety
/// Enqueued arguments own the address and borrow the process-lifetime Host.
pub unsafe extern "C" fn reovim_channel_connect_callback(args: *mut *mut c_void) {
    unsafe {
        connect_event(args);
    }
}
