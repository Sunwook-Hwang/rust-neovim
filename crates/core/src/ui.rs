//! UI state and capability negotiation borrow native clients and emit native events.
use crate::decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::value::window::WindowHost;
use core::ffi::c_void;
const EXT_COUNT: usize = 10;
const GLOBAL_COUNT: usize = 5;
#[repr(C)]
pub struct RemoteUi {
    pub rgb: bool,
    pub override_capabilities: bool,
    pub composed: bool,
    pub extensions: [bool; EXT_COUNT],
    pub width: i32,
    pub height: i32,
    pub popup_lines: i32,
    pub popup_position: bool,
    pub popup_row: f64,
    pub popup_col: f64,
    pub popup_height: f64,
    pub popup_width: f64,
    pub term_name: *mut u8,
    pub term_background: *mut u8,
    pub term_colors: i32,
    pub stdin_tty: bool,
    pub stdout_tty: bool,
    pub channel: u64,
}
#[repr(C)]
pub struct UiHost {
    pub shape: *const crate::cursor::shape::Host,
    pub log_seen: *mut usize,
    pub last_log_event: *mut *const u8,
    pub entered_cleanup: *const bool,
    pub log_repeated: unsafe extern "C" fn(*const u8, usize),
    pub log_single: unsafe extern "C" fn(*const u8),
    pub destroy_callbacks: unsafe extern "C" fn(),
    pub free_resize_events: unsafe extern "C" fn(),

    pub clients: *mut *mut RemoteUi,
    pub count: *mut usize,
    pub extensions: *mut bool,
    pub callback_extensions: *const bool,
    pub extension_names: *const *const u8,
    pub windows: *const WindowHost,
    pub termguicolors: *const i32,
    pub client_channel: *const u64,
    pub cursor_row: *mut i32,
    pub cursor_col: *mut i32,
    pub cursor_grid: *mut i32,
    pub pending_cursor: *mut bool,
    pub pending_mode: *mut bool,
    pub pending_mouse: *mut i32,
    pub mode_index: *mut i32,
    pub has_mouse: *mut bool,
    pub state: *const i32,
    pub visual_active: *const bool,
    pub mouse: *const *mut u8,
    pub full_screen: *const bool,
    pub refresh_cmdheight: *const bool,
    pub updating_screen: *const bool,
    pub lazyredraw: *mut i32,
    pub exiting: *const bool,
    pub tab_cmdheight: usize,
    pub win_rightleft: usize,
    pub default_grid: *const c_void,
    pub win_allocated_grid: usize,
    pub options: unsafe extern "C" fn(ApiString, ApiObject),
    pub remote_option: unsafe extern "C" fn(*mut RemoteUi, ApiString, ApiObject),

    pub cwd: unsafe extern "C" fn(*mut u8, *mut usize) -> i32,
    pub path_size: usize,
    pub chdir_event: unsafe extern "C" fn(ApiString),
    pub enter: unsafe extern "C" fn(u64, bool),
    pub callback_count: *mut u32,
    pub callback_keys: *mut *mut u32,
    pub callback_values: *mut *mut *mut EventCallback,
    pub event_namespace: *mut u32,
    pub text_lock: *mut i32,
    pub expression_lock: *mut i32,
    pub callback_put: unsafe extern "C" fn(u32) -> *mut *mut EventCallback,
    pub callback_get: unsafe extern "C" fn(u32) -> *mut EventCallback,
    pub callback_delete: unsafe extern "C" fn(u32),
    pub remote_event: unsafe extern "C" fn(*mut RemoteUi, *mut u8, ApiArray),
    pub flush_was_busy: *mut bool,
    pub flush_cursor_obscured: *mut bool,
    pub pending_mode_info: *mut bool,
    pub starting: *const i32,
    pub guicursor: *const *mut u8,
    pub write_delay: *const i64,
    pub redraw_debug: *const u32,
    pub debug_line: u32,
    pub debug_flush: u32,
    pub busy_start: unsafe extern "C" fn(),
    pub busy_stop: unsafe extern "C" fn(),
    pub cursor_event: unsafe extern "C" fn(i32, i32, i32),

    pub mode_info_event: unsafe extern "C" fn(bool, ApiArray),
    pub mode_name: unsafe extern "C" fn(i32) -> *const u8,
    pub mode_event: unsafe extern "C" fn(ApiString, i32),
    pub mouse_on: unsafe extern "C" fn(),
    pub mouse_off: unsafe extern "C" fn(),
    pub flush_event: unsafe extern "C" fn(),
    pub sleep: unsafe extern "C" fn(u64),
    pub make_array: unsafe extern "C" fn(*mut Arena, usize) -> ApiArray,
    pub make_dict: unsafe extern "C" fn(*mut Arena, usize) -> ApiDict,
    pub called_beep: *mut bool,
    pub silent_errors: *const i32,
    pub assert_fails: *const bool,
    pub bell_flags: *const u32,
    pub bell_all: u32,
    pub visual_bell: *const i32,
    pub debug: *const *mut u8,
    pub beep_count: *mut i32,
    pub beep_start: *mut u64,
    pub clock: unsafe extern "C" fn() -> u64,
    pub bell: unsafe extern "C" fn(),
    pub visual_bell_event: unsafe extern "C" fn(),
    pub invalid_grid: unsafe extern "C" fn(*mut ApiError, i64),
    pub raw_line: unsafe extern "C" fn(i32, i32, i32, i32, i32, i32, i32, *const u32, *const i32),
    pub lua_runtime: *const crate::lua::converter::executor::RuntimeHost,
    pub messages: *const crate::message::Host,
    pub busy: *mut i32,
    pub pending_colors: *mut bool,
    pub colors: [*const i32; 5],
    pub default_colors: unsafe extern "C" fn(i64, i64, i64, i64, i64),
    pub max_clients: usize,
    pub namespace_name: unsafe extern "C" fn(u32) -> *const u8,
    pub callback_log: unsafe extern "C" fn(*const u8, *const u8, *const u8),
    pub enqueue_refresh: unsafe extern "C" fn(unsafe extern "C" fn(*mut *mut c_void), *mut c_void),
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { p.cast::<u8>().add(offset).cast::<T>().read() }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn client(h: &UiHost, index: usize) -> *mut RemoteUi {
    unsafe { *h.clients.add(index) }
}
unsafe fn string(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() {
                0
            } else {
                core::ffi::CStr::from_ptr(text.cast()).count_bytes()
            },
        }
    }
}
fn boolean(value: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: crate::decoration::ApiData { boolean: value },
    }
}
unsafe fn override_ui(h: &UiHost) -> bool {
    unsafe {
        for i in 0..*h.count {
            if (*client(h, i)).override_capabilities {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Host references live native UI clients and termguicolors configuration.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_rgb_attached(host: *const UiHost) -> bool {
    unsafe {
        let h = &*host;
        if *h.termguicolors != 0 {
            return true;
        }
        for i in 0..*h.count {
            let ui = client(h, i);
            if !((*ui).stdin_tty || (*ui).stdout_tty) && (*ui).rgb {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Host references live native UI clients.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_gui_attached(host: *const UiHost) -> bool {
    unsafe {
        let h = &*host;
        for i in 0..*h.count {
            let ui = client(h, i);
            if !((*ui).stdin_tty || (*ui).stdout_tty) {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Host references live native UI clients.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_override(host: *const UiHost) -> bool {
    unsafe { override_ui(&*host) }
}
unsafe fn refresh(h: &UiHost) {
    unsafe {
        if *h.client_channel != 0 {
            std::process::abort();
        }
        let mut width = i32::MAX;
        let mut height = i32::MAX;
        let inclusive = override_ui(h);
        let mut extensions = [*h.count != 0; EXT_COUNT];
        for i in 0..*h.count {
            let ui = client(h, i);
            width = width.min((*ui).width);
            height = height.min((*ui).height);
            for (j, ext) in extensions.iter_mut().enumerate() {
                *ext &= (*ui).extensions[j] || inclusive;
            }
        }
        *h.cursor_row = 0;
        *h.cursor_col = 0;
        *h.pending_cursor = true;
        let had_messages = *h.extensions.add(4);
        for (i, requested) in extensions.iter().enumerate() {
            *h.extensions.add(i) = *requested | *h.callback_extensions.add(i);
            if i < GLOBAL_COUNT {
                (h.options)(
                    string(*h.extension_names.add(i)),
                    boolean(*h.extensions.add(i)),
                );
            }
        }
        if had_messages != *h.extensions.add(4) {
            if *h.refresh_cmdheight {
                crate::options::reovim_set_option_value(
                    (*(*(*h.messages).options).table).command_height_index,
                    crate::options::OptionValue {
                        kind: 1,
                        data: crate::options::OptionData {
                            number: i64::from(had_messages),
                        },
                    },
                    0,
                    (*h.messages).options,
                );
                let w = &*h.windows;
                let mut tab = *w.first_tab;
                while !tab.is_null() {
                    *field::<i64>(tab, h.tab_cmdheight) = i64::from(had_messages);
                    tab = load(tab, w.tab_next);
                }
            }
            crate::message::reovim_msg_scroll_flush(h.messages);
        }
        crate::message::reovim_msg_ui_refresh(h.messages);
        if *h.count == 0 {
            return;
        }
        if *h.updating_screen {
            reovim_ui_schedule_refresh(h);
            return;
        }
        default_colors(h);
        let saved = *h.lazyredraw;
        *h.lazyredraw = 0;
        crate::screen::reovim_screen_resize(width, height, (*h.messages).screen);
        *h.lazyredraw = saved;
        reovim_ui_mode_info_set(h);
        *h.pending_mode = true;
        reovim_ui_cursor_shape(h);
        *h.pending_mouse = -1;
    }
}
/// # Safety
/// Host points to native UI negotiation, option and screen state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_refresh(host: *const UiHost) {
    unsafe {
        refresh(&*host);
    }
}
/// # Safety
/// Host points to native UI clients.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_pum_get_height(host: *const UiHost) -> i32 {
    unsafe {
        let h = &*host;
        let mut height = 0;
        for i in 0..*h.count {
            let requested = (*client(h, i)).popup_lines;
            if requested != 0 {
                height = if height != 0 {
                    height.min(requested)
                } else {
                    requested
                };
            }
        }
        height
    }
}
/// # Safety
/// Output pointers are writable; host points to native UI popup positions.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_pum_get_pos(
    width: *mut f64,
    height: *mut f64,
    row: *mut f64,
    col: *mut f64,
    host: *const UiHost,
) -> bool {
    unsafe {
        let h = &*host;
        for i in 0..*h.count {
            let ui = client(h, i);
            if !(*ui).popup_position {
                continue;
            }
            *width = (*ui).popup_width;
            *height = (*ui).popup_height;
            *row = (*ui).popup_row;
            *col = (*ui).popup_col;
            return true;
        }
        false
    }
}
unsafe fn set_extension(h: &UiHost, ui: *mut RemoteUi, extension: usize, active: bool) {
    unsafe {
        if extension < GLOBAL_COUNT {
            refresh(h);
            return;
        }
        let name = *h.extension_names.add(extension);
        if *name != b'_' || active {
            (h.remote_option)(ui, string(name), boolean(active));
        }
        if extension == 8 {
            default_colors(h);
        }
    }
}
/// # Safety
/// UI is native-owned and extension is a valid UIExtension value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_set_ext_option(
    ui: *mut RemoteUi,
    extension: i32,
    active: bool,
    host: *const UiHost,
) {
    unsafe {
        set_extension(&*host, ui, extension as usize, active);
    }
}
/// # Safety
/// Host points to native cursor state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_grid_cursor_goto(
    grid: i32,
    row: i32,
    col: i32,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        if row == *h.cursor_row && col == *h.cursor_col && grid == *h.cursor_grid {
            return;
        }
        *h.cursor_row = row;
        *h.cursor_col = col;
        *h.cursor_grid = grid;
        *h.pending_cursor = true;
    }
}
unsafe fn mouse_has(h: &UiHost, mode: i32) -> bool {
    unsafe {
        let mut cursor = *h.mouse;
        while *cursor != 0 {
            match *cursor {
                b'a' => {
                    if c"nvich"
                        .to_bytes_with_nul()
                        .iter()
                        .any(|&c| i32::from(c) == mode)
                    {
                        return true;
                    }
                }
                b'h' => {
                    if mode != b'r' as i32
                        && load::<bool>(*(*h.windows).current_buf, (*h.windows).buffer_help)
                    {
                        return true;
                    }
                }
                c => {
                    if mode == i32::from(c) {
                        return true;
                    }
                }
            }
            cursor = cursor.add(1);
        }
        false
    }
}
/// # Safety
/// Host references native mouse configuration and current buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_mouse_has(mode: i32, host: *const UiHost) -> bool {
    unsafe { mouse_has(&*host, mode) }
}
/// # Safety
/// Host references native mouse configuration and mode state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_check_mouse(host: *const UiHost) {
    unsafe {
        let h = &*host;
        *h.has_mouse = false;
        if **h.mouse == 0 {
            return;
        }
        let state = *h.state;
        let mode = if *h.visual_active {
            b'v'
        } else if matches!(state, 0x2001 | 0x3000 | 0x4000) {
            b'r'
        } else if state & 0x10 != 0 {
            b'i'
        } else if state & 8 != 0 {
            b'c'
        } else if state == 0x5000 {
            b' '
        } else {
            b'n'
        };
        if mouse_has(h, i32::from(mode)) {
            *h.has_mouse = true;
        }
    }
}
/// # Safety
/// Host points to native cursor mode state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_cursor_shape_no_check_conceal(host: *const UiHost) {
    unsafe {
        let h = &*host;
        if !*h.full_screen {
            return;
        }
        let mode = h.mode_idx();
        if mode != *h.mode_index {
            *h.mode_index = mode;
            *h.pending_mode = true;
        }
    }
}
/// # Safety
/// Host points to native current window geometry and compositor grids.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_cursor_is_behind_floatwin(host: *const UiHost) -> bool {
    unsafe {
        let h = &*host;
        if *h.state & 8 != 0
            || !crate::compositor::reovim_ui_comp_should_draw((*h.messages).compositor)
        {
            return false;
        }
        let w = &*h.windows;
        let window = *w.current_win;
        let row = load::<i32>(window, w.win_row)
            + load::<i32>(window, w.win_row_offset)
            + load::<i32>(window, w.win_wrow);
        let col = load::<i32>(window, w.win_col)
            + load::<i32>(window, w.win_col_offset)
            + if load::<i32>(window, h.win_rightleft) != 0 {
                load::<i32>(window, w.win_view_width) - load::<i32>(window, w.win_wcol) - 1
            } else {
                load::<i32>(window, w.win_wcol)
            };
        let grid =
            crate::compositor::reovim_ui_comp_get_grid_at_coord(row, col, (*h.messages).compositor)
                .cast();
        grid != field::<c_void>(window, h.win_allocated_grid) && grid != h.default_grid.cast_mut()
    }
}
/// # Safety
/// UI and host point to native clients; channel identifies that native UI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_attach_impl(
    ui: *mut RemoteUi,
    channel: u64,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        if *h.count >= 16 {
            std::process::abort();
        }
        if !(*ui).extensions[6] && !(*ui).extensions[9] && *h.client_channel == 0 {
            crate::compositor::reovim_ui_comp_attach(ui, (*h.messages).compositor);
        }
        *h.clients.add(*h.count) = ui;
        *h.count += 1;
        crate::options::reovim_ui_refresh_options((*h.messages).options);
        crate::storage::buffer::reovim_buffer_reset_title(
            (*(*(*h.messages).options).completion_status).storage_buffer,
        );
        let mut cwd = vec![0u8; h.path_size];
        let mut length = cwd.len();
        if (h.cwd)(cwd.as_mut_ptr(), &mut length) == 0 {
            (h.chdir_event)(ApiString {
                data: cwd.as_mut_ptr(),
                size: length,
            });
        }
        for i in GLOBAL_COUNT..EXT_COUNT {
            set_extension(h, ui, i, (*ui).extensions[i]);
        }
        let mut sent = false;
        if (*ui).extensions[7] {
            sent = crate::highlight::core::abi::reovim_hlcore_highlight_use_hlstate(
                (*(*(*h.messages).groups).groups).core,
            );
        }
        if !sent {
            crate::highlight::core::abi::reovim_hlcore_ui_send_all_hls(
                ui.cast(),
                (*(*(*h.messages).groups).groups).core,
            );
        }
        refresh(h);
        (h.enter)(channel, true);
    }
}
/// # Safety
/// UI is an attached native client; host points to native client and compositor state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_detach_impl(
    ui: *mut RemoteUi,
    channel: u64,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        if *h.count > 16 {
            std::process::abort();
        }
        let mut index = 16;
        for i in 0..*h.count {
            if client(h, i) == ui {
                index = i;
                break;
            }
        }
        if index >= 16 {
            std::process::abort();
        }
        while index < *h.count - 1 {
            *h.clients.add(index) = *h.clients.add(index + 1);
            index += 1;
        }
        *h.count -= 1;
        if *h.count != 0 && !*h.exiting {
            reovim_ui_schedule_refresh(h);
        }
        if !(*ui).extensions[6] && !(*ui).extensions[9] {
            crate::compositor::reovim_ui_comp_detach(ui, (*h.messages).compositor);
        }
        (h.enter)(channel, false);
    }
}

#[repr(C)]
pub struct EventCallback {
    pub reference: i32,
    pub errors: u8,
    pub extensions: [bool; GLOBAL_COUNT],
}
unsafe fn invoke_event(
    fast: bool,
    reference: i32,
    name: *const u8,
    args: ApiArray,
    error: *mut ApiError,
    h: &UiHost,
) -> ApiObject {
    unsafe {
        crate::lua::converter::executor::reovim_lua_call_ref_ctx(
            fast,
            reference,
            name,
            args,
            1,
            core::ptr::null_mut(),
            error,
            h.lua_runtime,
        )
    }
}
unsafe fn update_callback_extensions(h: &UiHost) {
    unsafe {
        // Match the native dense-map iteration; callbacks can replace its storage.
        let extensions = h.callback_extensions.cast_mut();
        extensions.write_bytes(0, EXT_COUNT);
        for ext in 0..GLOBAL_COUNT {
            let mut i = 0;
            while i < *h.callback_count as usize {
                let callback = *(*h.callback_values).add(i);
                if (*callback).extensions[ext] {
                    *extensions.add(ext) = true;
                    break;
                }
                i += 1;
            }
        }
    }
}
unsafe fn free_callback(h: &UiHost, callback: *mut EventCallback) {
    unsafe {
        crate::lua::converter::executor::reovim_lua_free_ref((*callback).reference, h.lua_runtime);
        crate::allocation::reovim_xfree(callback.cast(), (*h.messages).allocation);
    }
}
unsafe fn remove_callback(h: &UiHost, namespace: u32, check_error: bool) {
    unsafe {
        let callback = (h.callback_get)(namespace);
        if callback.is_null() {
            return;
        }
        if check_error {
            (*callback).errors = (*callback).errors.wrapping_add(1);
            if (*callback).errors <= 3 {
                return;
            }
        }
        (h.callback_delete)(namespace);
        free_callback(h, callback);
        update_callback_extensions(h);
        refresh(h);
        if check_error {
            excessive_errors(namespace, h);
        }
    }
}
/// # Safety
/// Host references the native callback map and capability storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_cb_update_ext(host: *const UiHost) {
    unsafe {
        update_callback_extensions(&*host);
    }
}
/// # Safety
/// Extensions references five booleans; reference ownership transfers to the native map.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_add_cb(
    namespace: u32,
    reference: i32,
    extensions: *const bool,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        let callback = crate::allocation::reovim_xcalloc(
            1,
            core::mem::size_of::<EventCallback>(),
            (*h.messages).allocation,
        )
        .cast::<EventCallback>();
        (*callback).reference = reference;
        core::ptr::copy_nonoverlapping(
            extensions,
            (*callback).extensions.as_mut_ptr(),
            GLOBAL_COUNT,
        );
        if (*callback).extensions[4] {
            (*callback).extensions[0] = true;
        }
        let slot = (h.callback_put)(namespace);
        if !(*slot).is_null() {
            free_callback(h, *slot);
        }
        *slot = callback;
        update_callback_extensions(h);
        refresh(h);
    }
}
/// # Safety
/// Host references the live native callback map and UI state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_remove_cb(
    namespace: u32,
    check_error: bool,
    host: *const UiHost,
) {
    unsafe {
        remove_callback(&*host, namespace, check_error);
    }
}
/// # Safety
/// Event and arguments follow the native event schema and remain live during dispatch.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_call_event(name: *mut u8, args: ApiArray, host: *const UiHost) {
    unsafe {
        let h = &*host;
        let mut fast = core::ffi::CStr::from_ptr(name.cast()).to_bytes() == b"msg_show";
        if fast {
            // A message without a kind has a NULL string; strequal() matches no kind then.
            let data = (*args.items).data.string.data;
            let category: &[u8] = if data.is_null() {
                &[]
            } else {
                core::ffi::CStr::from_ptr(data.cast()).to_bytes()
            };
            fast = ![
                b"empty".as_slice(),
                b"echo",
                b"echomsg",
                b"echoerr",
                b"list_cmd",
                b"lua_error",
                b"lua_print",
                b"progress",
                b"shell_cmd",
                b"shell_err",
                b"shell_out",
                b"shell_ret",
            ]
            .contains(&category);
        }
        let expression_lock = *h.expression_lock;
        let text_lock = *h.text_lock;
        *h.expression_lock = 0;
        *h.text_lock = 0;
        let mut handled = false;
        let mut i = 0;
        while i < *h.callback_count as usize {
            // Reload dense-map keys and values after each potentially reentrant Lua call.
            let namespace = *(*h.callback_keys).add(i);
            *h.event_namespace = namespace;
            let reference = (**(*h.callback_values).add(i)).reference;
            let mut error = ApiError {
                kind: -1,
                message: core::ptr::null_mut(),
            };
            let result = invoke_event(fast, reference, name, args, &mut error, h);
            *h.event_namespace = 0;
            handled |= result.kind == 1 && result.data.boolean;
            if error.kind != -1 {
                reovim_ui_attach_error(namespace, name, error.message, h);
                remove_callback(h, namespace, true);
            }
            crate::decoration::clear_api_error(&mut error, (*h.messages).allocation);
            i += 1;
        }
        *h.expression_lock = expression_lock;
        *h.text_lock = text_lock;
        if !handled {
            let mut i = 0;
            let mut any = false;
            while i < *h.count {
                (h.remote_event)(client(h, i), name, args);
                any = true;
                i += 1;
            }
            if any {
                reovim_ui_log(c"event".as_ptr().cast(), h);
            }
        }
        reovim_ui_log(name, h);
    }
}

#[repr(C)]
pub struct Arena {
    pub current_block: *mut u8,
    pub position: usize,
    pub size: usize,
}
#[repr(C)]
pub struct ScreenGridPrefix {
    pub handle: i32,
    pub chars: *mut u32,
    pub attributes: *mut i32,
    pub virtual_columns: *mut i32,
    pub line_offsets: *mut usize,
    pub dirty_columns: *mut i32,
    pub rows: i32,
    pub cols: i32,
}
/// # Safety
/// Grid storage and native event services remain live during the line emission.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_line(
    grid: *mut ScreenGridPrefix,
    row: i32,
    invalid_row: bool,
    start: i32,
    end: i32,
    clear: i32,
    attribute: i32,
    wrap: bool,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        debug_assert!(row >= 0 && row < (*grid).rows);
        let flags = i32::from(wrap) | if start == 0 && invalid_row { 2 } else { 0 };
        may_set_colors(h);
        let offset = (*(*grid).line_offsets.add(row as usize)).wrapping_add(start as usize);
        (h.raw_line)(
            (*grid).handle,
            row,
            start,
            end,
            clear,
            attribute,
            flags,
            (*grid).chars.add(offset),
            (*grid).attributes.add(offset),
        );
        if *h.write_delay != 0 && (*h.redraw_debug & h.debug_line) != 0 {
            (h.cursor_event)((*grid).handle, row, clear.min((*grid).cols - 1));
            (h.flush_event)();
            (h.sleep)((*h.write_delay).unsigned_abs());
            *h.pending_cursor = true;
        }
    }
}
/// # Safety
/// Host references native UI state, windows and synchronous event services.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_flush(host: *const UiHost) {
    unsafe {
        let h = &*host;
        debug_assert_eq!(*h.client_channel, 0);
        if *h.count == 0 {
            return;
        }
        let w = &*h.windows;
        let win = *w.current_win;
        if (*h.state & 8) == 0 && load::<bool>(win, w.win_floating) && load::<bool>(win, w.win_hide)
        {
            if !*h.flush_was_busy {
                (h.busy_start)();
                *h.flush_was_busy = true;
            }
        } else if *h.flush_was_busy {
            (h.busy_stop)();
            *h.flush_was_busy = false;
        }
        crate::value::window::reovim_win_ui_flush(false, h.windows);
        if *h.text_lock == 0 && *h.expression_lock == 0 {
            crate::completion::reovim_cmdline_ui_flush((*h.messages).options);
            crate::message::reovim_msg_ext_ui_flush(h.messages);
        }
        crate::message::reovim_msg_scroll_flush(h.messages);
        if *h.pending_cursor {
            (h.cursor_event)(*h.cursor_grid, *h.cursor_row, *h.cursor_col);
            *h.pending_cursor = false;
            crate::value::window::reovim_win_ui_flush(false, h.windows);
        }
        if *h.pending_mode_info {
            let mut arena = Arena {
                current_block: core::ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let style = h.mode_styles(&mut arena);
            (h.mode_info_event)(**h.guicursor != 0, style);
            let memory = crate::allocation::reovim_arena_finish(
                (&mut arena as *mut Arena).cast(),
                (*h.messages).allocation,
            );
            crate::allocation::reovim_arena_mem_free(memory, (*h.messages).allocation);
            *h.pending_mode_info = false;
        }
        let obscured = reovim_ui_cursor_is_behind_floatwin(host);
        if (obscured != *h.flush_cursor_obscured || *h.pending_mode) && *h.starting == 0 {
            let index = if obscured { 3 } else { *h.mode_index };
            (h.mode_event)(string((h.mode_name)(index)), index);
            *h.pending_mode = false;
            *h.flush_cursor_obscured = obscured;
        }
        if *h.pending_mouse != i32::from(*h.has_mouse) {
            if *h.has_mouse {
                (h.mouse_on)();
            } else {
                (h.mouse_off)();
            }
            *h.pending_mouse = i32::from(*h.has_mouse);
        }
        (h.flush_event)();
        if *h.write_delay != 0 && (*h.redraw_debug & h.debug_flush) != 0 {
            (h.sleep)((*h.write_delay).unsigned_abs());
        }
    }
}

fn integer(value: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: crate::decoration::ApiData { integer: value },
    }
}
unsafe fn put_info(dict: &mut ApiDict, key: *const u8, value: ApiObject) {
    unsafe {
        dict.items.add(dict.size).write(ApiPair {
            key: string(key),
            value,
        });
        dict.size += 1;
    }
}
/// # Safety
/// Arena is native-owned and outlives the returned UI dictionaries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_array(arena: *mut Arena, host: *const UiHost) -> ApiArray {
    unsafe {
        let h = &*host;
        let mut all = (h.make_array)(arena, *h.count);
        let mut i = 0;
        while i < *h.count {
            let ui = client(h, i);
            let mut info = (h.make_dict)(arena, 10 + EXT_COUNT);
            put_info(
                &mut info,
                c"width".as_ptr().cast(),
                integer((*ui).width as i64),
            );
            put_info(
                &mut info,
                c"height".as_ptr().cast(),
                integer((*ui).height as i64),
            );
            put_info(&mut info, c"rgb".as_ptr().cast(), boolean((*ui).rgb));
            put_info(
                &mut info,
                c"override".as_ptr().cast(),
                boolean((*ui).override_capabilities),
            );
            put_info(
                &mut info,
                c"term_name".as_ptr().cast(),
                ApiObject {
                    kind: 4,
                    data: crate::decoration::ApiData {
                        string: string((*ui).term_name),
                    },
                },
            );
            put_info(
                &mut info,
                c"term_background".as_ptr().cast(),
                ApiObject {
                    kind: 4,
                    data: crate::decoration::ApiData {
                        string: string(c"".as_ptr().cast()),
                    },
                },
            );
            put_info(
                &mut info,
                c"term_colors".as_ptr().cast(),
                integer((*ui).term_colors as i64),
            );
            put_info(
                &mut info,
                c"stdin_tty".as_ptr().cast(),
                boolean((*ui).stdin_tty),
            );
            put_info(
                &mut info,
                c"stdout_tty".as_ptr().cast(),
                boolean((*ui).stdout_tty),
            );
            for j in 0..EXT_COUNT {
                let key = *h.extension_names.add(j);
                if *key != b'_' || (*ui).extensions[j] {
                    put_info(&mut info, key, boolean((*ui).extensions[j]));
                }
            }
            put_info(
                &mut info,
                c"chan".as_ptr().cast(),
                integer((*ui).channel as i64),
            );
            all.items.add(all.size).write(ApiObject {
                kind: 6,
                data: crate::decoration::ApiData { dict: info },
            });
            all.size += 1;
            i += 1;
        }
        all
    }
}

/// # Safety
/// Host references native beep state, options and event services.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_vim_beep(value: u32, host: *const UiHost) {
    unsafe {
        let h = &*host;
        *h.called_beep = true;
        if *h.silent_errors != 0 || *h.assert_fails {
            return;
        }
        if (*h.bell_flags & (value | h.bell_all)) == 0 {
            if *h.beep_start == 0 || (h.clock)().wrapping_sub(*h.beep_start) > 500_000_000 {
                *h.beep_count = 0;
                *h.beep_start = (h.clock)();
            }
            *h.beep_count = (*h.beep_count).wrapping_add(1);
            if *h.beep_count <= 3 {
                if *h.visual_bell != 0 {
                    (h.visual_bell_event)();
                } else {
                    (h.bell)();
                }
            }
        }
        if core::ffi::CStr::from_ptr((*h.debug).cast())
            .to_bytes()
            .contains(&b'e')
        {
            {
                let message = &*h.messages;
                crate::message::reovim_msg_source(message.warning_highlight, h.messages);
                let text = ((*message.prompt_input).translate)(c"Beep!".as_ptr().cast());
                crate::message::reovim_msg(text, message.warning_highlight, h.messages);
            };
        }
    }
}

/// # Safety
/// Host references live native windows; error follows the native API ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_grid_resize(
    handle: i32,
    width: i32,
    height: i32,
    error: *mut ApiError,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        if handle == 1 {
            crate::screen::reovim_screen_resize(width, height, (*h.messages).screen);
            return;
        }
        let w = &*h.windows;
        let mut win = *w.first_win;
        while !win.is_null() {
            if load::<i32>(win, w.win_grid) == handle {
                break;
            }
            win = load(win, w.win_next);
        }
        if win.is_null() {
            (h.invalid_grid)(error, handle as i64);
            return;
        }
        if load::<bool>(win, w.win_floating) {
            if width != load::<i32>(win, w.win_width) || height != load::<i32>(win, w.win_height) {
                *field::<i32>(win, w.win_config_width) = width.max(1);
                *field::<i32>(win, w.win_config_height) = height.max(1);
                crate::value::window::configure_float_copy(w, win, field(win, w.win_config));
            }
        } else {
            *field::<i32>(win, w.win_height_request) = height.max(0);
            *field::<i32>(win, w.win_width_request) = width.max(0);
            crate::value::window::reovim_win_set_inner_size(win, true, w);
        }
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_log(name: *const u8, host: *const UiHost) {
    unsafe {
        let h = &*host;
        // Native release builds omit ui_log and leave both debug state fields
        // null. Direct Rust event dispatch must preserve that disabled state.
        if h.log_seen.is_null() || h.last_log_event.is_null() {
            return;
        }
        if !h.entered_cleanup.is_null() && *h.entered_cleanup {
            return;
        }
        if *h.last_log_event == name {
            *h.log_seen += 1;
        } else {
            if *h.log_seen > 0 {
                (h.log_repeated)(*h.last_log_event, *h.log_seen);
            }
            (h.log_single)(name);
            *h.log_seen = 0;
            *h.last_log_event = name;
        }
    }
}
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_free_all_mem(host: *const UiHost) {
    unsafe {
        let h = &*host;
        let mut index = 0;
        while index < *h.callback_count as usize {
            let callback = *(*h.callback_values).add(index);
            free_callback(h, callback);
            index += 1;
        }
        (h.destroy_callbacks)();
        (h.free_resize_events)();
    }
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_uihost(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<UiHost>(),
        core::mem::align_of::<UiHost>(),
        core::mem::offset_of!(UiHost, shape),
        core::mem::offset_of!(UiHost, log_seen),
        core::mem::offset_of!(UiHost, last_log_event),
        core::mem::offset_of!(UiHost, entered_cleanup),
        core::mem::offset_of!(UiHost, log_repeated),
        core::mem::offset_of!(UiHost, log_single),
        core::mem::offset_of!(UiHost, destroy_callbacks),
        core::mem::offset_of!(UiHost, free_resize_events),
        core::mem::offset_of!(UiHost, clients),
        core::mem::offset_of!(UiHost, count),
        core::mem::offset_of!(UiHost, extensions),
        core::mem::offset_of!(UiHost, callback_extensions),
        core::mem::offset_of!(UiHost, extension_names),
        core::mem::offset_of!(UiHost, windows),
        core::mem::offset_of!(UiHost, termguicolors),
        core::mem::offset_of!(UiHost, client_channel),
        core::mem::offset_of!(UiHost, cursor_row),
        core::mem::offset_of!(UiHost, cursor_col),
        core::mem::offset_of!(UiHost, cursor_grid),
        core::mem::offset_of!(UiHost, pending_cursor),
        core::mem::offset_of!(UiHost, pending_mode),
        core::mem::offset_of!(UiHost, pending_mouse),
        core::mem::offset_of!(UiHost, mode_index),
        core::mem::offset_of!(UiHost, has_mouse),
        core::mem::offset_of!(UiHost, state),
        core::mem::offset_of!(UiHost, visual_active),
        core::mem::offset_of!(UiHost, mouse),
        core::mem::offset_of!(UiHost, full_screen),
        core::mem::offset_of!(UiHost, refresh_cmdheight),
        core::mem::offset_of!(UiHost, updating_screen),
        core::mem::offset_of!(UiHost, lazyredraw),
        core::mem::offset_of!(UiHost, exiting),
        core::mem::offset_of!(UiHost, tab_cmdheight),
        core::mem::offset_of!(UiHost, win_rightleft),
        core::mem::offset_of!(UiHost, default_grid),
        core::mem::offset_of!(UiHost, win_allocated_grid),
        core::mem::offset_of!(UiHost, options),
        core::mem::offset_of!(UiHost, remote_option),
        core::mem::offset_of!(UiHost, cwd),
        core::mem::offset_of!(UiHost, path_size),
        core::mem::offset_of!(UiHost, chdir_event),
        core::mem::offset_of!(UiHost, enter),
        core::mem::offset_of!(UiHost, callback_count),
        core::mem::offset_of!(UiHost, callback_keys),
        core::mem::offset_of!(UiHost, callback_values),
        core::mem::offset_of!(UiHost, event_namespace),
        core::mem::offset_of!(UiHost, text_lock),
        core::mem::offset_of!(UiHost, expression_lock),
        core::mem::offset_of!(UiHost, callback_put),
        core::mem::offset_of!(UiHost, callback_get),
        core::mem::offset_of!(UiHost, callback_delete),
        core::mem::offset_of!(UiHost, remote_event),
        core::mem::offset_of!(UiHost, flush_was_busy),
        core::mem::offset_of!(UiHost, flush_cursor_obscured),
        core::mem::offset_of!(UiHost, pending_mode_info),
        core::mem::offset_of!(UiHost, starting),
        core::mem::offset_of!(UiHost, guicursor),
        core::mem::offset_of!(UiHost, write_delay),
        core::mem::offset_of!(UiHost, redraw_debug),
        core::mem::offset_of!(UiHost, debug_line),
        core::mem::offset_of!(UiHost, debug_flush),
        core::mem::offset_of!(UiHost, busy_start),
        core::mem::offset_of!(UiHost, busy_stop),
        core::mem::offset_of!(UiHost, cursor_event),
        core::mem::offset_of!(UiHost, mode_info_event),
        core::mem::offset_of!(UiHost, mode_name),
        core::mem::offset_of!(UiHost, mode_event),
        core::mem::offset_of!(UiHost, mouse_on),
        core::mem::offset_of!(UiHost, mouse_off),
        core::mem::offset_of!(UiHost, flush_event),
        core::mem::offset_of!(UiHost, sleep),
        core::mem::offset_of!(UiHost, make_array),
        core::mem::offset_of!(UiHost, make_dict),
        core::mem::offset_of!(UiHost, called_beep),
        core::mem::offset_of!(UiHost, silent_errors),
        core::mem::offset_of!(UiHost, assert_fails),
        core::mem::offset_of!(UiHost, bell_flags),
        core::mem::offset_of!(UiHost, bell_all),
        core::mem::offset_of!(UiHost, visual_bell),
        core::mem::offset_of!(UiHost, debug),
        core::mem::offset_of!(UiHost, beep_count),
        core::mem::offset_of!(UiHost, beep_start),
        core::mem::offset_of!(UiHost, clock),
        core::mem::offset_of!(UiHost, bell),
        core::mem::offset_of!(UiHost, visual_bell_event),
        core::mem::offset_of!(UiHost, invalid_grid),
        core::mem::offset_of!(UiHost, raw_line),
        core::mem::offset_of!(UiHost, lua_runtime),
        core::mem::offset_of!(UiHost, messages),
        core::mem::offset_of!(UiHost, busy),
        core::mem::offset_of!(UiHost, pending_colors),
        core::mem::offset_of!(UiHost, colors),
        core::mem::offset_of!(UiHost, default_colors),
        core::mem::offset_of!(UiHost, max_clients),
        core::mem::offset_of!(UiHost, namespace_name),
        core::mem::offset_of!(UiHost, callback_log),
        core::mem::offset_of!(UiHost, enqueue_refresh),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

unsafe fn may_set_colors(h: &UiHost) {
    unsafe {
        if *h.pending_colors {
            *h.pending_colors = false;
            (h.default_colors)(
                i64::from(*h.colors[0]),
                i64::from(*h.colors[1]),
                i64::from(*h.colors[2]),
                i64::from(*h.colors[3]),
                i64::from(*h.colors[4]),
            );
        }
    }
}
unsafe fn default_colors(h: &UiHost) {
    unsafe {
        *h.pending_colors = true;
        if *h.starting == 0 {
            may_set_colors(h);
        }
    }
}
macro_rules! core_export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// The host borrows live Native UI state and its existing service contracts.
 #[unsafe(no_mangle)] pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const UiHost)->$ret {unsafe {let $h=&*host;$body}}
 };
}
core_export!(reovim_do_autocmd_uienter_all,()->(),h,{let mut i=0;while i<*h.count {(h.enter)((*client(h,i)).channel,true);i+=1;}});
core_export!(reovim_free_ui_event_callback,(callback:*mut EventCallback)->(),h,{crate::lua::converter::executor::reovim_lua_free_ref((*callback).reference, h.lua_runtime);crate::allocation::reovim_xfree(callback.cast(), (*h.messages).allocation);});
core_export!(reovim_ui_active,()->usize,h,{*h.count});
core_export!(reovim_ui_can_attach_more,()->bool,h,{*h.count<h.max_clients});
core_export!(reovim_ui_has,(extension:i32)->bool,h,{*h.extensions.add(extension as usize)});

pub(crate) unsafe fn has(extension: i32) -> bool {
    unsafe { reovim_ui_has(extension, (*crate::api::incoming::ui_host()).ui) }
}

pub(crate) unsafe fn init() {
    unsafe { reovim_ui_init((*crate::api::incoming::ui_host()).ui) }
}

pub(crate) unsafe fn flush() {
    unsafe { reovim_ui_flush((*crate::api::incoming::ui_host()).ui) }
}
core_export!(reovim_ui_check_cursor_grid,(grid:i32)->(),h,{if *h.cursor_grid==grid {*h.pending_cursor=true;}});
core_export!(reovim_ui_current_col,()->i32,h,{*h.cursor_col});
core_export!(reovim_ui_current_row,()->i32,h,{*h.cursor_row});
core_export!(reovim_ui_cursor_goto,(row:i32,col:i32)->(),h,{reovim_ui_grid_cursor_goto(1,row,col,h);});
core_export!(reovim_ui_cursor_shape,()->(),h,{reovim_ui_cursor_shape_no_check_conceal(h);crate::screen::reovim_conceal_check_cursor_line((*h.messages).screen);});
core_export!(reovim_ui_busy_start,()->(),h,{let before=*h.busy;*h.busy+=1;if before==0 {(h.busy_start)();}});
core_export!(reovim_ui_busy_stop,()->(),h,{*h.busy-=1;if *h.busy==0 {(h.busy_stop)();}});
core_export!(reovim_ui_default_colors_set,()->(),h,{default_colors(h)});
core_export!(reovim_ui_may_set_default_colors,()->(),h,{may_set_colors(h)});
core_export!(reovim_ui_mode_info_set,()->(),h,{*h.pending_mode_info=true;});
core_export!(reovim_ui_init,()->(),h,{let message=&*h.messages;(*(h.default_grid.cast_mut().cast::<crate::compositor::Grid>())).handle=1;(*message.view).target=h.default_grid.cast_mut().cast();crate::compositor::reovim_ui_comp_init(message.compositor);});
core_export!(reovim_ui_refresh_event,(args:*mut *mut c_void)->(),h,{let _=args;reovim_ui_refresh(h);});
core_export!(reovim_ui_schedule_refresh,()->(),h,{(h.enqueue_refresh)(reovim_ui_refresh_callback,(h as *const UiHost).cast_mut().cast());});
core_export!(reovim_ui_attach_error,(namespace:u32,name:*const u8,text:*const u8)->(),h,{let ns=(h.namespace_name)(namespace);(h.callback_log)(name,ns,text);let mut args=[crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:name.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:ns.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:text.cast_mut()}},crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];crate::message::schedule_typed(c"Error in \"%s\" UI event handler (ns=%s):\n%s".as_ptr().cast(),args.as_mut_ptr(),true,&*h.messages);});
/// # Safety
/// Event argv[0] contains the live host enqueued by the matching scheduler.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_refresh_callback(args: *mut *mut c_void) {
    unsafe {
        reovim_ui_refresh((*args).cast());
    }
}

unsafe fn excessive_errors(namespace: u32, h: &UiHost) {
    unsafe {
        let ns = (h.namespace_name)(namespace);
        let mut args = [
            crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: ns.cast_mut(),
                },
            },
            crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            },
        ];
        crate::message::schedule_typed(
            c"Excessive errors in vim.ui_attach() callback (ns=%s)"
                .as_ptr()
                .cast(),
            args.as_mut_ptr(),
            false,
            &*h.messages,
        );
    }
}

/// # Safety
/// Output has capacity writable usize elements; Native callback storage shares this layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ui_event_callback_layout(
    out: *mut usize,
    capacity: usize,
) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let fields = [
        size_of::<EventCallback>(),
        align_of::<EventCallback>(),
        offset_of!(EventCallback, reference),
        offset_of!(EventCallback, errors),
        offset_of!(EventCallback, extensions),
    ];
    if capacity >= fields.len() && !out.is_null() {
        unsafe { core::ptr::copy_nonoverlapping(fields.as_ptr(), out, fields.len()) };
    }
    fields.len()
}

impl UiHost {
    #[inline]
    pub(crate) unsafe fn mode_idx(&self) -> i32 {
        unsafe { crate::cursor::shape::reovim_cursor_get_mode_idx(self.shape) }
    }
    #[inline]
    pub(crate) unsafe fn mode_styles(&self, a0: *mut Arena) -> ApiArray {
        unsafe { crate::cursor::shape::reovim_mode_style_array(a0.cast(), self.shape) }
    }
}

pub(crate) unsafe fn do_autocmd_uienter_all() {
    unsafe { reovim_do_autocmd_uienter_all(crate::host_tables::ui()) }
}

pub(crate) unsafe fn ui_busy_start() {
    unsafe { reovim_ui_busy_start(crate::host_tables::ui()) }
}

pub(crate) unsafe fn ui_busy_stop() {
    unsafe { reovim_ui_busy_stop(crate::host_tables::ui()) }
}

pub(crate) unsafe fn ui_cursor_shape() {
    unsafe { reovim_ui_cursor_shape(crate::host_tables::ui()) }
}

pub(crate) unsafe fn ui_flush() {
    unsafe { reovim_ui_flush(crate::host_tables::ui()) }
}

pub(crate) unsafe fn ui_mode_info_set() {
    unsafe { reovim_ui_mode_info_set(crate::host_tables::ui()) }
}

pub(crate) unsafe fn vim_beep(value: u32) {
    unsafe { reovim_vim_beep(value, crate::host_tables::ui()) }
}
