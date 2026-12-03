//! UI state and capability negotiation borrow native clients and emit native events.
#[path = "ui_retired.rs"]
pub mod retired;
#[path = "ui_upcall_exports.rs"]
pub mod upcall_exports;
use crate::decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::runtime_rs::uv::os;
use core::ffi::c_void;
const EXT_COUNT: usize = 10;
const GLOBAL_COUNT: usize = 5;
/// `MAX_UI_COUNT` (`ui.c`).
pub(crate) const MAX_UI_COUNT: usize = 16;
/// `MAXPATHL` (`os_defs.h`).
const MAXPATHL: usize = 4096;
/// `kOptRdbFlagLine`, `kOptRdbFlagFlush`, `kOptBoFlagAll` (`option_vars.h`).
const OPT_RDB_FLAG_LINE: u32 = 16;
const OPT_RDB_FLAG_FLUSH: u32 = 32;
const OPT_BO_FLAG_ALL: u32 = 1;
/// `offsetof(tabpage_T, tp_ch_used)`, `offsetof(win_T, w_p_rl)`, `offsetof(win_T, w_grid_alloc)`.
const TAB_CMDHEIGHT_OFFSET: usize = 72;
const WIN_RIGHTLEFT_OFFSET: usize = 1008;
const WIN_ALLOCATED_GRID_OFFSET: usize = 10320;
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
pub struct UiHost(pub u8);

impl UiHost {
    #[inline(always)]
    pub(crate) fn shape(&self) -> *const crate::cursor::shape::Host {
        &raw const crate::cursor::shape_retired::reovim_cursor_shape_host
    }
    #[inline(always)]
    pub(crate) fn clients(&self) -> *mut *mut RemoteUi {
        (&raw mut retired::uis).cast()
    }
    #[inline(always)]
    pub(crate) fn count(&self) -> *mut usize {
        &raw mut retired::ui_count
    }
    #[inline(always)]
    pub(crate) fn extensions(&self) -> *mut bool {
        (&raw mut retired::ui_ext).cast()
    }
    #[inline(always)]
    pub(crate) fn lua_runtime(&self) -> *const crate::script::lua_abi::RuntimeHost {
        &raw const crate::script::lua_abi::reovim_lua_runtime_host
    }
    #[inline(always)]
    pub(crate) fn messages(&self) -> *const crate::message::Host {
        &raw const crate::message::retired::reovim_message_core_host
    }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { p.cast::<u8>().add(offset).cast::<T>().read() }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn client(h: &UiHost, index: usize) -> *mut RemoteUi {
    unsafe { *h.clients().add(index) }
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
        for i in 0..*h.count() {
            if (*client(h, i)).override_capabilities {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Host references live native UI clients and termguicolors configuration.
pub unsafe extern "C" fn reovim_ui_rgb_attached(host: *const UiHost) -> bool {
    unsafe {
        let h = &*host;
        if *(&raw const crate::startup::globals_retired::p_tgc).cast::<i32>() != 0 {
            return true;
        }
        for i in 0..*h.count() {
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
pub unsafe extern "C" fn reovim_ui_gui_attached(host: *const UiHost) -> bool {
    unsafe {
        let h = &*host;
        for i in 0..*h.count() {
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
pub unsafe extern "C" fn reovim_ui_override(host: *const UiHost) -> bool {
    unsafe { override_ui(&*host) }
}
unsafe fn refresh(h: &UiHost) {
    unsafe {
        if *(&raw const crate::startup::globals_retired::ui_client_channel_id).cast::<u64>() != 0 {
            std::process::abort();
        }
        let mut width = i32::MAX;
        let mut height = i32::MAX;
        let inclusive = override_ui(h);
        let mut extensions = [*h.count() != 0; EXT_COUNT];
        for i in 0..*h.count() {
            let ui = client(h, i);
            width = width.min((*ui).width);
            height = height.min((*ui).height);
            for (j, ext) in extensions.iter_mut().enumerate() {
                *ext &= (*ui).extensions[j] || inclusive;
            }
        }
        *(&raw mut crate::ui::retired::cursor_row).cast::<i32>() = 0;
        *(&raw mut crate::ui::retired::cursor_col).cast::<i32>() = 0;
        *(&raw mut crate::ui::retired::pending_cursor_update).cast::<bool>() = true;
        let had_messages = *h.extensions().add(4);
        for (i, requested) in extensions.iter().enumerate() {
            *h.extensions().add(i) = *requested
                | *(&raw const crate::ui::retired::ui_cb_ext)
                    .cast::<bool>()
                    .add(i);
            if i < GLOBAL_COUNT {
                retired::ui_call_option_set(
                    string(
                        *(&raw const crate::startup::globals_retired::ui_ext_names)
                            .cast::<*const u8>()
                            .add(i),
                    ),
                    boolean(*h.extensions().add(i)),
                );
            }
        }
        if had_messages != *h.extensions().add(4) {
            if *(&raw const crate::startup::globals_retired::ui_refresh_cmdheight).cast::<bool>() {
                crate::options::reovim_set_option_value(
                    crate::options::lifecycle::COMMAND_HEIGHT_INDEX,
                    crate::options::OptionValue {
                        kind: 1,
                        data: crate::options::OptionData {
                            number: i64::from(had_messages),
                        },
                    },
                    0,
                    (*h.messages()).options(),
                );
                let w = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>();
                let mut tab = *w.first_tab();
                while !tab.is_null() {
                    *field::<i64>(tab, TAB_CMDHEIGHT_OFFSET) = i64::from(had_messages);
                    tab = load(tab, crate::value::window::TAB_NEXT);
                }
            }
            crate::message::reovim_msg_scroll_flush(h.messages());
        }
        crate::message::reovim_msg_ui_refresh(h.messages());
        if *h.count() == 0 {
            return;
        }
        if *(&raw const crate::startup::globals_retired::updating_screen).cast::<bool>() {
            reovim_ui_schedule_refresh(h);
            return;
        }
        default_colors();
        let saved = *(&raw mut crate::startup::globals_retired::p_lz).cast::<i32>();
        *(&raw mut crate::startup::globals_retired::p_lz).cast::<i32>() = 0;
        crate::screen::reovim_screen_resize(
            width,
            height,
            &raw const crate::screen::retired::reovim_screen_host,
        );
        *(&raw mut crate::startup::globals_retired::p_lz).cast::<i32>() = saved;
        reovim_ui_mode_info_set(h);
        *(&raw mut crate::ui::retired::pending_mode_update).cast::<bool>() = true;
        reovim_ui_cursor_shape(h);
        *(&raw mut crate::ui::retired::pending_has_mouse).cast::<i32>() = -1;
    }
}
/// # Safety
/// Host points to native UI negotiation, option and screen state.
pub unsafe extern "C" fn reovim_ui_refresh(host: *const UiHost) {
    unsafe {
        refresh(&*host);
    }
}
/// # Safety
/// Host points to native UI clients.
pub unsafe extern "C" fn reovim_ui_pum_get_height(host: *const UiHost) -> i32 {
    unsafe {
        let h = &*host;
        let mut height = 0;
        for i in 0..*h.count() {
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
pub unsafe extern "C" fn reovim_ui_pum_get_pos(
    width: *mut f64,
    height: *mut f64,
    row: *mut f64,
    col: *mut f64,
    host: *const UiHost,
) -> bool {
    unsafe {
        let h = &*host;
        for i in 0..*h.count() {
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
        let name = *(&raw const crate::startup::globals_retired::ui_ext_names)
            .cast::<*const u8>()
            .add(extension);
        if *name != b'_' || active {
            retired::remote_ui_option_set(ui.cast(), string(name), boolean(active));
        }
        if extension == 8 {
            default_colors();
        }
    }
}
/// # Safety
/// UI is native-owned and extension is a valid UIExtension value.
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
pub unsafe extern "C" fn reovim_ui_grid_cursor_goto(
    grid: i32,
    row: i32,
    col: i32,
    _host: *const UiHost,
) {
    unsafe {
        if row == *(&raw mut crate::ui::retired::cursor_row).cast::<i32>()
            && col == *(&raw mut crate::ui::retired::cursor_col).cast::<i32>()
            && grid == *(&raw mut crate::ui::retired::cursor_grid_handle).cast::<i32>()
        {
            return;
        }
        *(&raw mut crate::ui::retired::cursor_row).cast::<i32>() = row;
        *(&raw mut crate::ui::retired::cursor_col).cast::<i32>() = col;
        *(&raw mut crate::ui::retired::cursor_grid_handle).cast::<i32>() = grid;
        *(&raw mut crate::ui::retired::pending_cursor_update).cast::<bool>() = true;
    }
}
unsafe fn mouse_has(mode: i32) -> bool {
    unsafe {
        let mut cursor = *(&raw const crate::startup::globals_retired::p_mouse).cast::<*mut u8>();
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
                        && load::<bool>(
                            *(*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                                .cast::<crate::value::window::WindowHost>())
                            .current_buf(),
                            crate::value::window::BUFFER_HELP,
                        )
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
pub unsafe extern "C" fn reovim_ui_mouse_has(mode: i32, _host: *const UiHost) -> bool {
    unsafe { mouse_has(mode) }
}
/// # Safety
/// Host references native mouse configuration and mode state.
pub unsafe extern "C" fn reovim_ui_check_mouse(_host: *const UiHost) {
    unsafe {
        *(&raw mut crate::ui::retired::has_mouse).cast::<bool>() = false;
        if **(&raw const crate::startup::globals_retired::p_mouse).cast::<*mut u8>() == 0 {
            return;
        }
        let state = *(&raw const crate::startup::globals_retired::State).cast::<i32>();
        let mode = if *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>() {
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
        if mouse_has(i32::from(mode)) {
            *(&raw mut crate::ui::retired::has_mouse).cast::<bool>() = true;
        }
    }
}
/// # Safety
/// Host points to native cursor mode state.
pub unsafe extern "C" fn reovim_ui_cursor_shape_no_check_conceal(host: *const UiHost) {
    unsafe {
        let h = &*host;
        if !*(&raw const crate::startup::globals_retired::full_screen).cast::<bool>() {
            return;
        }
        let mode = h.mode_idx();
        if mode != *(&raw mut crate::ui::retired::ui_mode_idx).cast::<i32>() {
            *(&raw mut crate::ui::retired::ui_mode_idx).cast::<i32>() = mode;
            *(&raw mut crate::ui::retired::pending_mode_update).cast::<bool>() = true;
        }
    }
}
/// # Safety
/// Host points to native current window geometry and compositor grids.
pub unsafe extern "C" fn reovim_ui_cursor_is_behind_floatwin(host: *const UiHost) -> bool {
    unsafe {
        let _h = &*host;
        if *(&raw const crate::startup::globals_retired::State).cast::<i32>() & 8 != 0
            || !crate::compositor::reovim_ui_comp_should_draw(
                &raw const crate::compositor::retired::reovim_compositor_host,
            )
        {
            return false;
        }
        let w = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<crate::value::window::WindowHost>();
        let window = *w.current_win();
        let row = load::<i32>(window, crate::value::window::WIN_ROW)
            + load::<i32>(window, crate::value::window::WIN_ROW_OFFSET)
            + load::<i32>(window, crate::value::window::WIN_WROW);
        let col = load::<i32>(window, crate::value::window::WIN_COL)
            + load::<i32>(window, crate::value::window::WIN_COL_OFFSET)
            + if load::<i32>(window, WIN_RIGHTLEFT_OFFSET) != 0 {
                load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH)
                    - load::<i32>(window, crate::value::window::WIN_WCOL)
                    - 1
            } else {
                load::<i32>(window, crate::value::window::WIN_WCOL)
            };
        let grid = crate::compositor::reovim_ui_comp_get_grid_at_coord(
            row,
            col,
            &raw const crate::compositor::retired::reovim_compositor_host,
        )
        .cast();
        grid != field::<c_void>(window, WIN_ALLOCATED_GRID_OFFSET)
            && grid
                != (&raw const crate::startup::globals_retired::default_grid)
                    .cast::<core::ffi::c_void>()
                    .cast_mut()
    }
}
/// # Safety
/// UI and host point to native clients; channel identifies that native UI.
pub unsafe extern "C" fn reovim_ui_attach_impl(
    ui: *mut RemoteUi,
    channel: u64,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        if *h.count() >= 16 {
            std::process::abort();
        }
        if !(*ui).extensions[6]
            && !(*ui).extensions[9]
            && *(&raw const crate::startup::globals_retired::ui_client_channel_id).cast::<u64>()
                == 0
        {
            crate::compositor::reovim_ui_comp_attach(
                ui,
                &raw const crate::compositor::retired::reovim_compositor_host,
            );
        }
        *h.clients().add(*h.count()) = ui;
        *h.count() += 1;
        crate::options::reovim_ui_refresh_options((*h.messages()).options());
        crate::storage::buffer::reovim_buffer_reset_title(
            (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host).cast(),
        );
        let mut cwd = vec![0u8; MAXPATHL];
        let mut length = cwd.len();
        // SAFETY: cwd supplies the writable capacity passed in length.
        if os::cwd_into(cwd.as_mut_ptr(), &mut length) == 0 {
            retired::ui_call_chdir(ApiString {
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
                &raw const crate::highlight::core::retired::reovim_highlight_core_host,
            );
        }
        if !sent {
            crate::highlight::core::abi::reovim_hlcore_ui_send_all_hls(
                ui.cast(),
                &raw const crate::highlight::core::retired::reovim_highlight_core_host,
            );
        }
        refresh(h);
        retired::do_autocmd_uienter(channel, true);
    }
}
/// # Safety
/// UI is an attached native client; host points to native client and compositor state.
pub unsafe extern "C" fn reovim_ui_detach_impl(
    ui: *mut RemoteUi,
    channel: u64,
    host: *const UiHost,
) {
    unsafe {
        let h = &*host;
        if *h.count() > 16 {
            std::process::abort();
        }
        let mut index = 16;
        for i in 0..*h.count() {
            if client(h, i) == ui {
                index = i;
                break;
            }
        }
        if index >= 16 {
            std::process::abort();
        }
        while index < *h.count() - 1 {
            *h.clients().add(index) = *h.clients().add(index + 1);
            index += 1;
        }
        *h.count() -= 1;
        if *h.count() != 0 && !*(&raw const crate::startup::globals_retired::exiting).cast::<bool>()
        {
            reovim_ui_schedule_refresh(h);
        }
        if !(*ui).extensions[6] && !(*ui).extensions[9] {
            crate::compositor::reovim_ui_comp_detach(
                ui,
                &raw const crate::compositor::retired::reovim_compositor_host,
            );
        }
        retired::do_autocmd_uienter(channel, false);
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
        #[cfg(feature = "steel")]
        if let Some(steel_ref) = crate::script::steel_hooks::decode_steel_ui_ref(reference) {
            return crate::script::steel_hooks::invoke_ui_event(fast, steel_ref, name, args, error);
        }
        crate::upcalls::reovim_lua_call_ref_ctx(
            fast,
            reference,
            name,
            args,
            1,
            core::ptr::null_mut(),
            error,
            h.lua_runtime(),
        )
    }
}
unsafe fn update_callback_extensions() {
    unsafe {
        // Match the native dense-map iteration; callbacks can replace its storage.
        let extensions = (&raw const crate::ui::retired::ui_cb_ext)
            .cast::<bool>()
            .cast_mut();
        extensions.write_bytes(0, EXT_COUNT);
        for ext in 0..GLOBAL_COUNT {
            let mut i = 0;
            while i < crate::ui::retired::ui_event_cbs.set.hash.keys as usize {
                let callback = *(*((&raw mut crate::ui::retired::ui_event_cbs.values)
                    .cast::<*mut *mut EventCallback>()))
                .add(i);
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
        #[cfg(feature = "steel")]
        if let Some(steel_ref) =
            crate::script::steel_hooks::decode_steel_ui_ref((*callback).reference)
        {
            crate::script::steel_hooks::free_ref(steel_ref);
            crate::allocation::reovim_xfree(callback.cast(), (*h.messages()).allocation());
            return;
        }
        crate::upcalls::reovim_lua_free_ref((*callback).reference, h.lua_runtime());
        crate::allocation::reovim_xfree(callback.cast(), (*h.messages()).allocation());
    }
}
unsafe fn remove_callback(h: &UiHost, namespace: u32, check_error: bool) {
    unsafe {
        let callback = retired::reovim_ui_callback_get(namespace);
        if callback.is_null() {
            return;
        }
        if check_error {
            (*callback).errors = (*callback).errors.wrapping_add(1);
            if (*callback).errors <= 3 {
                return;
            }
        }
        retired::reovim_ui_callback_delete(namespace);
        free_callback(h, callback);
        update_callback_extensions();
        refresh(h);
        if check_error {
            excessive_errors(namespace, h);
        }
    }
}
/// # Safety
/// Host references the native callback map and capability storage.
pub unsafe extern "C" fn reovim_ui_cb_update_ext(_host: *const UiHost) {
    unsafe {
        update_callback_extensions();
    }
}
/// # Safety
/// Extensions references five booleans; reference ownership transfers to the native map.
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
            (*h.messages()).allocation(),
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
        let slot = retired::reovim_ui_callback_put(namespace);
        if !(*slot).is_null() {
            free_callback(h, *slot);
        }
        *slot = callback;
        update_callback_extensions();
        refresh(h);
    }
}
/// # Safety
/// Host references the live native callback map and UI state.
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
        let expression_lock =
            *(&raw mut crate::startup::globals_retired::expr_map_lock).cast::<i32>();
        let text_lock = *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>();
        *(&raw mut crate::startup::globals_retired::expr_map_lock).cast::<i32>() = 0;
        *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() = 0;
        let mut handled = false;
        let mut i = 0;
        while i < crate::ui::retired::ui_event_cbs.set.hash.keys as usize {
            // Reload dense-map keys and values after each potentially reentrant Lua call.
            let namespace = *(*((&raw mut crate::ui::retired::ui_event_cbs.set.keys)
                .cast::<*mut u32>()))
            .add(i);
            *(&raw mut crate::startup::globals_retired::ui_event_ns_id).cast::<u32>() = namespace;
            let reference = (**(*((&raw mut crate::ui::retired::ui_event_cbs.values)
                .cast::<*mut *mut EventCallback>()))
            .add(i))
            .reference;
            let mut error = ApiError {
                kind: -1,
                message: core::ptr::null_mut(),
            };
            let result = invoke_event(fast, reference, name, args, &mut error, h);
            *(&raw mut crate::startup::globals_retired::ui_event_ns_id).cast::<u32>() = 0;
            handled |= result.kind == 1 && result.data.boolean;
            if error.kind != -1 {
                reovim_ui_attach_error(namespace, name, error.message, h);
                remove_callback(h, namespace, true);
            }
            crate::decoration::clear_api_error(&mut error, (*h.messages()).allocation());
            i += 1;
        }
        *(&raw mut crate::startup::globals_retired::expr_map_lock).cast::<i32>() = expression_lock;
        *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() = text_lock;
        if !handled {
            let mut i = 0;
            let mut any = false;
            while i < *h.count() {
                crate::api::incoming::reovim_api_direct_remote_ui_event(
                    client(h, i).cast(),
                    name,
                    args,
                );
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

pub use crate::script::api_object::UiArena as Arena;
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
pub unsafe extern "C" fn reovim_ui_line(
    grid: *mut ScreenGridPrefix,
    row: i32,
    invalid_row: bool,
    start: i32,
    end: i32,
    clear: i32,
    attribute: i32,
    wrap: bool,
    _host: *const UiHost,
) {
    unsafe {
        debug_assert!(row >= 0 && row < (*grid).rows);
        let flags = i32::from(wrap) | if start == 0 && invalid_row { 2 } else { 0 };
        may_set_colors();
        let offset = (*(*grid).line_offsets.add(row as usize)).wrapping_add(start as usize);
        retired::reovim_ui_raw_line(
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
        if *(&raw const crate::startup::globals_retired::p_wd).cast::<i64>() != 0
            && (*(&raw const crate::startup::globals_retired::rdb_flags).cast::<u32>()
                & OPT_RDB_FLAG_LINE)
                != 0
        {
            retired::reovim_ui_cursor_event((*grid).handle, row, clear.min((*grid).cols - 1));
            retired::ui_call_flush();
            crate::os_time::reovim_os_sleep(
                (*(&raw const crate::startup::globals_retired::p_wd).cast::<i64>()).unsigned_abs(),
            );
            *(&raw mut crate::ui::retired::pending_cursor_update).cast::<bool>() = true;
        }
    }
}
/// # Safety
/// Host references native UI state, windows and synchronous event services.
pub unsafe extern "C" fn reovim_ui_flush(host: *const UiHost) {
    unsafe {
        let h = &*host;
        debug_assert_eq!(
            *(&raw const crate::startup::globals_retired::ui_client_channel_id).cast::<u64>(),
            0
        );
        if reovim_state::DEFERRED_MACRO_REDRAWSTATUS
            .swap(false, core::sync::atomic::Ordering::Relaxed)
        {
            let disabled =
                *(&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>();
            let lazy = *(&raw mut crate::startup::globals_retired::p_lz).cast::<i32>();
            *(&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>() = 0;
            *(&raw mut crate::startup::globals_retired::p_lz).cast::<i32>() = 0;
            crate::screen::redraw_statuslines();
            *(&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>() = disabled;
            *(&raw mut crate::startup::globals_retired::p_lz).cast::<i32>() = lazy;
        }
        if *h.count() == 0 {
            return;
        }
        let trace_t0 = crate::key_trace::enter_stage();
        let w = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<crate::value::window::WindowHost>();
        let win = *w.current_win();
        if (*(&raw const crate::startup::globals_retired::State).cast::<i32>() & 8) == 0
            && load::<bool>(win, crate::value::window::WIN_FLOATING)
            && load::<bool>(win, crate::value::window::WIN_HIDE)
        {
            if !*(&raw mut crate::ui::retired::reovim_flush_was_busy).cast::<bool>() {
                retired::ui_call_busy_start();
                *(&raw mut crate::ui::retired::reovim_flush_was_busy).cast::<bool>() = true;
            }
        } else if *(&raw mut crate::ui::retired::reovim_flush_was_busy).cast::<bool>() {
            retired::ui_call_busy_stop();
            *(&raw mut crate::ui::retired::reovim_flush_was_busy).cast::<bool>() = false;
        }
        crate::value::window::reovim_win_ui_flush(
            false,
            (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                .cast::<crate::value::window::WindowHost>(),
        );
        if *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() == 0
            && *(&raw mut crate::startup::globals_retired::expr_map_lock).cast::<i32>() == 0
        {
            crate::completion::reovim_cmdline_ui_flush((*h.messages()).options());
            crate::message::reovim_msg_ext_ui_flush(h.messages());
        }
        crate::message::reovim_msg_scroll_flush(h.messages());
        if *(&raw mut crate::ui::retired::pending_cursor_update).cast::<bool>() {
            retired::reovim_ui_cursor_event(
                *(&raw mut crate::ui::retired::cursor_grid_handle).cast::<i32>(),
                *(&raw mut crate::ui::retired::cursor_row).cast::<i32>(),
                *(&raw mut crate::ui::retired::cursor_col).cast::<i32>(),
            );
            *(&raw mut crate::ui::retired::pending_cursor_update).cast::<bool>() = false;
            crate::value::window::reovim_win_ui_flush(
                false,
                (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>(),
            );
        }
        if *(&raw mut crate::ui::retired::pending_mode_info_update).cast::<bool>() {
            let mut arena = Arena {
                current_block: core::ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let style = h.mode_styles(&mut arena);
            retired::ui_call_mode_info_set(
                **(&raw const crate::startup::globals_retired::p_guicursor).cast::<*mut u8>() != 0,
                style,
            );
            let memory = crate::allocation::reovim_arena_finish(
                (&mut arena as *mut Arena).cast(),
                (*h.messages()).allocation(),
            );
            crate::allocation::reovim_arena_mem_free(memory, (*h.messages()).allocation());
            *(&raw mut crate::ui::retired::pending_mode_info_update).cast::<bool>() = false;
        }
        let obscured = reovim_ui_cursor_is_behind_floatwin(host);
        if (obscured != *(&raw mut crate::ui::retired::reovim_flush_cursor_obscured).cast::<bool>()
            || *(&raw mut crate::ui::retired::pending_mode_update).cast::<bool>())
            && *(&raw const crate::startup::globals_retired::starting).cast::<i32>() == 0
        {
            let index = if obscured {
                3
            } else {
                *(&raw mut crate::ui::retired::ui_mode_idx).cast::<i32>()
            };
            let name = (*(&raw mut crate::cursor::shape_retired::shape_table)
                .cast::<crate::cursor::shape::Entry>()
                .add(index as usize))
            .full_name
            .cast_const();
            retired::reovim_ui_mode_event(string(name), index);
            *(&raw mut crate::ui::retired::pending_mode_update).cast::<bool>() = false;
            *(&raw mut crate::ui::retired::reovim_flush_cursor_obscured).cast::<bool>() = obscured;
        }
        if *(&raw mut crate::ui::retired::pending_has_mouse).cast::<i32>()
            != i32::from(*(&raw mut crate::ui::retired::has_mouse).cast::<bool>())
        {
            if *(&raw mut crate::ui::retired::has_mouse).cast::<bool>() {
                retired::ui_call_mouse_on();
            } else {
                retired::ui_call_mouse_off();
            }
            *(&raw mut crate::ui::retired::pending_has_mouse).cast::<i32>() =
                i32::from(*(&raw mut crate::ui::retired::has_mouse).cast::<bool>());
        }
        retired::ui_call_flush();
        crate::key_trace::record_ui_flush(trace_t0);
        if *(&raw const crate::startup::globals_retired::p_wd).cast::<i64>() != 0
            && (*(&raw const crate::startup::globals_retired::rdb_flags).cast::<u32>()
                & OPT_RDB_FLAG_FLUSH)
                != 0
        {
            crate::os_time::reovim_os_sleep(
                (*(&raw const crate::startup::globals_retired::p_wd).cast::<i64>()).unsigned_abs(),
            );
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
pub unsafe extern "C" fn reovim_ui_array(arena: *mut Arena, host: *const UiHost) -> ApiArray {
    unsafe {
        let h = &*host;
        let mut all = crate::api::incoming::reovim_api_direct_arena_array(arena.cast(), *h.count());
        let mut i = 0;
        while i < *h.count() {
            let ui = client(h, i);
            let mut info =
                crate::api::incoming::reovim_api_direct_arena_dict(arena.cast(), 10 + EXT_COUNT);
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
                let key = *(&raw const crate::startup::globals_retired::ui_ext_names)
                    .cast::<*const u8>()
                    .add(j);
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
pub unsafe extern "C" fn reovim_vim_beep(value: u32, host: *const UiHost) {
    unsafe {
        let h = &*host;
        *(&raw mut crate::startup::globals_retired::called_vim_beep).cast::<bool>() = true;
        if *(&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>() != 0
            || *(&raw const crate::startup::globals_retired::in_assert_fails).cast::<bool>()
        {
            return;
        }
        if (*(&raw const crate::startup::globals_retired::bo_flags).cast::<u32>()
            & (value | OPT_BO_FLAG_ALL))
            == 0
        {
            if *(&raw mut crate::ui::retired::reovim_beep_start).cast::<u64>() == 0
                || crate::os_time::reovim_os_hrtime()
                    .wrapping_sub(*(&raw mut crate::ui::retired::reovim_beep_start).cast::<u64>())
                    > 500_000_000
            {
                *(&raw mut crate::ui::retired::reovim_beep_count).cast::<i32>() = 0;
                *(&raw mut crate::ui::retired::reovim_beep_start).cast::<u64>() =
                    crate::os_time::reovim_os_hrtime();
            }
            *(&raw mut crate::ui::retired::reovim_beep_count).cast::<i32>() =
                (*(&raw mut crate::ui::retired::reovim_beep_count).cast::<i32>()).wrapping_add(1);
            if *(&raw mut crate::ui::retired::reovim_beep_count).cast::<i32>() <= 3 {
                if *(&raw const crate::startup::globals_retired::p_vb).cast::<i32>() != 0 {
                    retired::ui_call_visual_bell();
                } else {
                    retired::ui_call_bell();
                }
            }
        }
        if core::ffi::CStr::from_ptr(
            (*(&raw const crate::startup::globals_retired::p_debug).cast::<*mut u8>()).cast(),
        )
        .to_bytes()
        .contains(&b'e')
        {
            {
                let message = &*h.messages();
                crate::message::reovim_msg_source(message.warning_highlight(), h.messages());
                let text = c"Beep!".as_ptr().cast();
                crate::message::reovim_msg(text, message.warning_highlight(), h.messages());
            };
        }
    }
}

/// # Safety
/// Host references live native windows; error follows the native API ownership contract.
pub unsafe extern "C" fn reovim_ui_grid_resize(
    handle: i32,
    width: i32,
    height: i32,
    error: *mut ApiError,
    host: *const UiHost,
) {
    unsafe {
        let _h = &*host;
        if handle == 1 {
            crate::screen::reovim_screen_resize(
                width,
                height,
                &raw const crate::screen::retired::reovim_screen_host,
            );
            return;
        }
        let w = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<crate::value::window::WindowHost>();
        let mut win = *w.first_win();
        while !win.is_null() {
            if load::<i32>(win, crate::value::window::WIN_GRID) == handle {
                break;
            }
            win = load(win, crate::value::window::WIN_NEXT);
        }
        if win.is_null() {
            crate::api::incoming::reovim_api_indirect_reovim_ui_invalid_grid(error, handle as i64);
            return;
        }
        if load::<bool>(win, crate::value::window::WIN_FLOATING) {
            if width != load::<i32>(win, crate::value::window::WIN_WIDTH)
                || height != load::<i32>(win, crate::value::window::WIN_HEIGHT)
            {
                *field::<i32>(win, crate::value::window::WIN_CONFIG_WIDTH) = width.max(1);
                *field::<i32>(win, crate::value::window::WIN_CONFIG_HEIGHT) = height.max(1);
                crate::value::window::configure_float_copy(
                    w,
                    win,
                    field(win, crate::value::window::WIN_CONFIG),
                );
            }
        } else {
            *field::<i32>(win, crate::value::window::WIN_HEIGHT_REQUEST) = height.max(0);
            *field::<i32>(win, crate::value::window::WIN_WIDTH_REQUEST) = width.max(0);
            crate::value::window::reovim_win_set_inner_size(win, true, w);
        }
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
pub unsafe extern "C" fn reovim_ui_log(name: *const u8, _host: *const UiHost) {
    unsafe {
        // Native release builds omit ui_log and leave both debug state pointers
        // null. Direct Rust event dispatch must preserve that disabled state.
        let seen: *mut usize = if cfg!(debug_assertions) {
            &raw mut retired::uilog_seen
        } else {
            core::ptr::null_mut()
        };
        let last: *mut *const u8 = if cfg!(debug_assertions) {
            &raw mut retired::uilog_last_event
        } else {
            core::ptr::null_mut()
        };
        if seen.is_null() || last.is_null() {
            return;
        }
        // `entered_cleanup` (`&entered_free_all_mem`, EXITFREE only) was NULL in the retired
        // table, so its early return never fired and is gone with the field.
        if *last == name {
            *seen += 1;
        } else {
            if *seen > 0 {
                retired::reovim_ui_log_repeated(*last, *seen);
            }
            retired::reovim_ui_log_single(name);
            *seen = 0;
            *last = name;
        }
    }
}
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
pub unsafe extern "C" fn reovim_ui_free_all_mem(host: *const UiHost) {
    unsafe {
        let h = &*host;
        let mut index = 0;
        while index < crate::ui::retired::ui_event_cbs.set.hash.keys as usize {
            let callback = *(*((&raw mut crate::ui::retired::ui_event_cbs.values)
                .cast::<*mut *mut EventCallback>()))
            .add(index);
            free_callback(h, callback);
            index += 1;
        }
    }
}

unsafe fn may_set_colors() {
    unsafe {
        if *(&raw mut crate::ui::retired::pending_default_colors).cast::<bool>() {
            *(&raw mut crate::ui::retired::pending_default_colors).cast::<bool>() = false;
            retired::ui_call_default_colors_set(
                i64::from(
                    *([
                        (&raw const crate::startup::globals_retired::normal_fg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_bg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_sp).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_fg_color)
                            .cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_bg_color)
                            .cast::<i32>(),
                    ])[0],
                ),
                i64::from(
                    *([
                        (&raw const crate::startup::globals_retired::normal_fg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_bg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_sp).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_fg_color)
                            .cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_bg_color)
                            .cast::<i32>(),
                    ])[1],
                ),
                i64::from(
                    *([
                        (&raw const crate::startup::globals_retired::normal_fg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_bg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_sp).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_fg_color)
                            .cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_bg_color)
                            .cast::<i32>(),
                    ])[2],
                ),
                i64::from(
                    *([
                        (&raw const crate::startup::globals_retired::normal_fg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_bg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_sp).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_fg_color)
                            .cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_bg_color)
                            .cast::<i32>(),
                    ])[3],
                ),
                i64::from(
                    *([
                        (&raw const crate::startup::globals_retired::normal_fg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_bg).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::normal_sp).cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_fg_color)
                            .cast::<i32>(),
                        (&raw const crate::startup::globals_retired::cterm_normal_bg_color)
                            .cast::<i32>(),
                    ])[4],
                ),
            );
        }
    }
}
unsafe fn default_colors() {
    unsafe {
        *(&raw mut crate::ui::retired::pending_default_colors).cast::<bool>() = true;
        if *(&raw const crate::startup::globals_retired::starting).cast::<i32>() == 0 {
            may_set_colors();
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
core_export!(reovim_do_autocmd_uienter_all,()->(),h,{let mut i=0;while i<*h.count() {retired::do_autocmd_uienter((*client(h,i)).channel,true);i+=1;}});
core_export!(reovim_free_ui_event_callback,(callback:*mut EventCallback)->(),h,{crate::upcalls::reovim_lua_free_ref((*callback).reference, h.lua_runtime());crate::allocation::reovim_xfree(callback.cast(), (*h.messages()).allocation());});
core_export!(reovim_ui_active,()->usize,h,{*h.count()});
core_export!(reovim_ui_can_attach_more,()->bool,h,{*h.count()<MAX_UI_COUNT});
core_export!(reovim_ui_has,(extension:i32)->bool,h,{*h.extensions().add(extension as usize)});

pub(crate) unsafe fn has(extension: i32) -> bool {
    unsafe { reovim_ui_has(extension, &raw const crate::ui::retired::reovim_ui_host) }
}

pub(crate) unsafe fn init() {
    unsafe { reovim_ui_init(&raw const crate::ui::retired::reovim_ui_host) }
}

pub(crate) unsafe fn flush() {
    unsafe { reovim_ui_flush(&raw const crate::ui::retired::reovim_ui_host) }
}
core_export!(reovim_ui_check_cursor_grid,(grid:i32)->(),_h,{if *(&raw mut crate::ui::retired::cursor_grid_handle).cast::<i32>()==grid {*(&raw mut crate::ui::retired::pending_cursor_update).cast::<bool>()=true;}});
core_export!(reovim_ui_current_col,()->i32,_h,{*(&raw mut crate::ui::retired::cursor_col).cast::<i32>()});
core_export!(reovim_ui_current_row,()->i32,_h,{*(&raw mut crate::ui::retired::cursor_row).cast::<i32>()});
core_export!(reovim_ui_cursor_goto,(row:i32,col:i32)->(),h,{reovim_ui_grid_cursor_goto(1,row,col,h);});
core_export!(reovim_ui_cursor_shape,()->(),h,{reovim_ui_cursor_shape_no_check_conceal(h);crate::screen::reovim_conceal_check_cursor_line(&raw const crate::screen::retired::reovim_screen_host);});
core_export!(reovim_ui_busy_start,()->(),_h,{let before=*(&raw mut crate::ui::retired::busy).cast::<i32>();*(&raw mut crate::ui::retired::busy).cast::<i32>()+=1;if before==0 {retired::ui_call_busy_start();}});
core_export!(reovim_ui_busy_stop,()->(),_h,{*(&raw mut crate::ui::retired::busy).cast::<i32>()-=1;if *(&raw mut crate::ui::retired::busy).cast::<i32>()==0 {retired::ui_call_busy_stop();}});
core_export!(reovim_ui_default_colors_set,()->(),_h,{default_colors()});
core_export!(reovim_ui_may_set_default_colors,()->(),_h,{may_set_colors()});
core_export!(reovim_ui_mode_info_set,()->(),_h,{*(&raw mut crate::ui::retired::pending_mode_info_update).cast::<bool>()=true;});
core_export!(reovim_ui_init,()->(),h,{let message=&*h.messages();(*((&raw const crate::startup::globals_retired::default_grid).cast::<core::ffi::c_void>().cast_mut().cast::<crate::compositor::Grid>())).handle=1;(*message.view()).target=(&raw const crate::startup::globals_retired::default_grid).cast::<core::ffi::c_void>().cast_mut().cast();crate::compositor::reovim_ui_comp_init(&raw const crate::compositor::retired::reovim_compositor_host);});
core_export!(reovim_ui_refresh_event,(args:*mut *mut c_void)->(),h,{let _=args;reovim_ui_refresh(h);});
core_export!(reovim_ui_schedule_refresh,()->(),h,{retired::reovim_ui_enqueue_refresh(reovim_ui_refresh_callback,(h as *const UiHost).cast_mut().cast());});
core_export!(reovim_ui_attach_error,(namespace:u32,name:*const u8,text:*const u8)->(),h,{let ns=crate::api::incoming::reovim_api_indirect_reovim_ui_namespace_name(namespace);retired::reovim_ui_callback_log(name,ns,text);let mut args=[crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:name.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:ns.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:text.cast_mut()}},crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];crate::message::schedule_typed(c"Error in \"%s\" UI event handler (ns=%s):\n%s".as_ptr().cast(),args.as_mut_ptr(),true,&*h.messages());});
/// # Safety
/// Event argv[0] contains the live host enqueued by the matching scheduler.
pub unsafe extern "C" fn reovim_ui_refresh_callback(args: *mut *mut c_void) {
    unsafe {
        reovim_ui_refresh((*args).cast());
    }
}

unsafe fn excessive_errors(namespace: u32, h: &UiHost) {
    unsafe {
        let ns = crate::api::incoming::reovim_api_indirect_reovim_ui_namespace_name(namespace);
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
            &*h.messages(),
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
        unsafe { crate::cursor::shape::reovim_cursor_get_mode_idx(self.shape()) }
    }
    #[inline]
    pub(crate) unsafe fn mode_styles(&self, a0: *mut Arena) -> ApiArray {
        unsafe { crate::cursor::shape::reovim_mode_style_array(a0.cast(), self.shape()) }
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
