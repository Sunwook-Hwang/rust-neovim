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
#[allow(unused)]
pub(crate) mod ui_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn clients() -> *mut *mut RemoteUi {
        retired::uis.get().cast()
    }
    #[inline(always)]
    pub(crate) fn count() -> *mut usize {
        retired::ui_count.get()
    }
    #[inline(always)]
    pub(crate) fn extensions() -> *mut bool {
        retired::ui_ext.get().cast()
    }

    #[inline]
    pub(crate) unsafe fn mode_idx() -> i32 {
        unsafe { crate::cursor::shape::reovim_cursor_get_mode_idx() }
    }
    #[inline]
    pub(crate) unsafe fn mode_styles(a0: *mut Arena) -> ApiArray {
        unsafe { crate::cursor::shape::reovim_mode_style_array(a0.cast()) }
    }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn client(index: usize) -> *mut RemoteUi {
    unsafe { *ui_hf::clients().add(index) }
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
unsafe fn override_ui() -> bool {
    unsafe {
        for i in 0..*ui_hf::count() {
            if (*client(i)).override_capabilities {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Host references live native UI clients and termguicolors configuration.
pub unsafe extern "C" fn reovim_ui_rgb_attached() -> bool {
    unsafe {
        if *crate::startup::globals_retired::p_tgc
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
        {
            return true;
        }
        for i in 0..*ui_hf::count() {
            let ui = client(i);
            if !((*ui).stdin_tty || (*ui).stdout_tty) && (*ui).rgb {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Host references live native UI clients.
pub unsafe extern "C" fn reovim_ui_gui_attached() -> bool {
    unsafe {
        for i in 0..*ui_hf::count() {
            let ui = client(i);
            if !((*ui).stdin_tty || (*ui).stdout_tty) {
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Host references live native UI clients.
pub unsafe extern "C" fn reovim_ui_override() -> bool {
    unsafe { override_ui() }
}
unsafe fn refresh() {
    unsafe {
        if *crate::startup::globals_retired::ui_client_channel_id
            .get()
            .cast_const()
            .cast::<u64>()
            != 0
        {
            std::process::abort();
        }
        let mut width = i32::MAX;
        let mut height = i32::MAX;
        let inclusive = override_ui();
        let mut extensions = [*ui_hf::count() != 0; EXT_COUNT];
        for i in 0..*ui_hf::count() {
            let ui = client(i);
            width = width.min((*ui).width);
            height = height.min((*ui).height);
            for (j, ext) in extensions.iter_mut().enumerate() {
                *ext &= (*ui).extensions[j] || inclusive;
            }
        }
        *crate::ui::retired::cursor_row.get().cast::<i32>() = 0;
        *crate::ui::retired::cursor_col.get().cast::<i32>() = 0;
        *crate::ui::retired::pending_cursor_update
            .get()
            .cast::<bool>() = true;
        let had_messages = *ui_hf::extensions().add(4);
        for (i, requested) in extensions.iter().enumerate() {
            *ui_hf::extensions().add(i) = *requested
                | *crate::ui::retired::ui_cb_ext
                    .get()
                    .cast_const()
                    .cast::<bool>()
                    .add(i);
            if i < GLOBAL_COUNT {
                retired::ui_call_option_set(
                    string(
                        *(&raw const crate::startup::globals_retired::ui_ext_names)
                            .cast::<*const u8>()
                            .add(i),
                    ),
                    boolean(*ui_hf::extensions().add(i)),
                );
            }
        }
        if had_messages != *ui_hf::extensions().add(4) {
            if *crate::startup::globals_retired::ui_refresh_cmdheight
                .get()
                .cast_const()
                .cast::<bool>()
            {
                crate::options::reovim_set_option_value(
                    crate::options::lifecycle::COMMAND_HEIGHT_INDEX,
                    crate::options::OptionValue {
                        kind: 1,
                        data: crate::options::OptionData {
                            number: i64::from(had_messages),
                        },
                    },
                    0,
                );
                let mut tab = *crate::value::window::host::first_tab();
                while !tab.is_null() {
                    *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                        .field(reovim_state::typed_refs::tab::CH_USED) = i64::from(had_messages);
                    tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                        .read(reovim_state::typed_refs::tab::NEXT)
                        .cast();
                }
            }
            crate::message::reovim_msg_scroll_flush();
        }
        crate::message::reovim_msg_ui_refresh();
        if *ui_hf::count() == 0 {
            return;
        }
        if *crate::startup::globals_retired::updating_screen
            .get()
            .cast_const()
            .cast::<bool>()
        {
            reovim_ui_schedule_refresh();
            return;
        }
        default_colors();
        let saved = *crate::startup::globals_retired::p_lz.get().cast::<i32>();
        *crate::startup::globals_retired::p_lz.get().cast::<i32>() = 0;
        crate::screen::reovim_screen_resize(width, height);
        *crate::startup::globals_retired::p_lz.get().cast::<i32>() = saved;
        reovim_ui_mode_info_set();
        *crate::ui::retired::pending_mode_update.get().cast::<bool>() = true;
        reovim_ui_cursor_shape();
        *crate::ui::retired::pending_has_mouse.get().cast::<i32>() = -1;
    }
}
/// # Safety
/// Host points to native UI negotiation, option and screen state.
pub unsafe extern "C" fn reovim_ui_refresh() {
    unsafe {
        refresh();
    }
}
/// # Safety
/// Host points to native UI clients.
pub unsafe extern "C" fn reovim_ui_pum_get_height() -> i32 {
    unsafe {
        let mut height = 0;
        for i in 0..*ui_hf::count() {
            let requested = (*client(i)).popup_lines;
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
) -> bool {
    unsafe {
        for i in 0..*ui_hf::count() {
            let ui = client(i);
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
unsafe fn set_extension(ui: *mut RemoteUi, extension: usize, active: bool) {
    unsafe {
        if extension < GLOBAL_COUNT {
            refresh();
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
pub unsafe extern "C" fn reovim_ui_set_ext_option(ui: *mut RemoteUi, extension: i32, active: bool) {
    unsafe {
        set_extension(ui, extension as usize, active);
    }
}
/// # Safety
/// Host points to native cursor state.
pub unsafe extern "C" fn reovim_ui_grid_cursor_goto(grid: i32, row: i32, col: i32) {
    unsafe {
        if row == *crate::ui::retired::cursor_row.get().cast::<i32>()
            && col == *crate::ui::retired::cursor_col.get().cast::<i32>()
            && grid == *crate::ui::retired::cursor_grid_handle.get().cast::<i32>()
        {
            return;
        }
        *crate::ui::retired::cursor_row.get().cast::<i32>() = row;
        *crate::ui::retired::cursor_col.get().cast::<i32>() = col;
        *crate::ui::retired::cursor_grid_handle.get().cast::<i32>() = grid;
        *crate::ui::retired::pending_cursor_update
            .get()
            .cast::<bool>() = true;
    }
}
unsafe fn mouse_has(mode: i32) -> bool {
    unsafe {
        let mut cursor = *crate::startup::globals_retired::p_mouse
            .get()
            .cast_const()
            .cast::<*mut u8>();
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
                        && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *crate::value::window::host::current_buf(),
                        )
                        .read(reovim_state::typed_refs::buf::HELP)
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
pub unsafe extern "C" fn reovim_ui_mouse_has(mode: i32) -> bool {
    unsafe { mouse_has(mode) }
}
/// # Safety
/// Host references native mouse configuration and mode state.
pub unsafe extern "C" fn reovim_ui_check_mouse() {
    unsafe {
        *crate::ui::retired::has_mouse.get().cast::<bool>() = false;
        if **crate::startup::globals_retired::p_mouse
            .get()
            .cast_const()
            .cast::<*mut u8>()
            == 0
        {
            return;
        }
        let state = *crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>();
        let mode = if *crate::startup::globals_retired::VIsual_active
            .get()
            .cast_const()
            .cast::<bool>()
        {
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
            *crate::ui::retired::has_mouse.get().cast::<bool>() = true;
        }
    }
}
/// # Safety
/// Host points to native cursor mode state.
pub unsafe extern "C" fn reovim_ui_cursor_shape_no_check_conceal() {
    unsafe {
        if !*crate::startup::globals_retired::full_screen
            .get()
            .cast_const()
            .cast::<bool>()
        {
            return;
        }
        let mode = ui_hf::mode_idx();
        if mode != *crate::ui::retired::ui_mode_idx.get().cast::<i32>() {
            *crate::ui::retired::ui_mode_idx.get().cast::<i32>() = mode;
            *crate::ui::retired::pending_mode_update.get().cast::<bool>() = true;
        }
    }
}
/// # Safety
/// Host points to native current window geometry and compositor grids.
pub unsafe extern "C" fn reovim_ui_cursor_is_behind_floatwin() -> bool {
    unsafe {
        if *crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>()
            & 8
            != 0
            || !crate::compositor::reovim_ui_comp_should_draw()
        {
            return false;
        }
        let window = *crate::value::window::host::current_win();
        let row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::ROW)
            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::ROW_OFFSET)
            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::WROW);
        let col = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::COL)
            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::COL_OFFSET)
            + if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::RIGHTLEFT)
                != 0
            {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::WCOL)
                    - 1
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::WCOL)
            };
        let grid = crate::compositor::reovim_ui_comp_get_grid_at_coord(row, col).cast();
        grid != reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::GRID)
            && grid
                != crate::startup::globals_retired::default_grid
                    .get()
                    .cast_const()
                    .cast::<core::ffi::c_void>()
                    .cast_mut()
    }
}
/// # Safety
/// UI and host point to native clients; channel identifies that native UI.
pub unsafe extern "C" fn reovim_ui_attach_impl(ui: *mut RemoteUi, channel: u64) {
    unsafe {
        if *ui_hf::count() >= 16 {
            std::process::abort();
        }
        if !(*ui).extensions[6]
            && !(*ui).extensions[9]
            && *crate::startup::globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>()
                == 0
        {
            crate::compositor::reovim_ui_comp_attach(ui);
        }
        *ui_hf::clients().add(*ui_hf::count()) = ui;
        *ui_hf::count() += 1;
        crate::options::reovim_ui_refresh_options();
        crate::storage::buffer::reovim_buffer_reset_title();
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
            set_extension(ui, i, (*ui).extensions[i]);
        }
        let mut sent = false;
        if (*ui).extensions[7] {
            sent = crate::highlight::core::abi::reovim_hlcore_highlight_use_hlstate();
        }
        if !sent {
            crate::highlight::core::abi::reovim_hlcore_ui_send_all_hls(ui.cast());
        }
        refresh();
        retired::do_autocmd_uienter(channel, true);
    }
}
/// # Safety
/// UI is an attached native client; host points to native client and compositor state.
pub unsafe extern "C" fn reovim_ui_detach_impl(ui: *mut RemoteUi, channel: u64) {
    unsafe {
        if *ui_hf::count() > 16 {
            std::process::abort();
        }
        let mut index = 16;
        for i in 0..*ui_hf::count() {
            if client(i) == ui {
                index = i;
                break;
            }
        }
        if index >= 16 {
            std::process::abort();
        }
        while index < *ui_hf::count() - 1 {
            *ui_hf::clients().add(index) = *ui_hf::clients().add(index + 1);
            index += 1;
        }
        *ui_hf::count() -= 1;
        if *ui_hf::count() != 0
            && !*crate::startup::globals_retired::exiting
                .get()
                .cast_const()
                .cast::<bool>()
        {
            reovim_ui_schedule_refresh();
        }
        if !(*ui).extensions[6] && !(*ui).extensions[9] {
            crate::compositor::reovim_ui_comp_detach(ui);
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
) -> ApiObject {
    unsafe {
        crate::upcalls::reovim_lua_call_ref_ctx(
            fast,
            reference,
            name,
            args,
            1,
            core::ptr::null_mut(),
            error,
        )
    }
}
unsafe fn update_callback_extensions() {
    unsafe {
        // Match the native dense-map iteration; callbacks can replace its storage.
        let extensions = crate::ui::retired::ui_cb_ext
            .get()
            .cast_const()
            .cast::<bool>()
            .cast_mut();
        extensions.write_bytes(0, EXT_COUNT);
        for ext in 0..GLOBAL_COUNT {
            let mut i = 0;
            while i < (*crate::ui::retired::ui_event_cbs.get()).set.hash.keys as usize {
                let callback = *(*((&raw mut (*crate::ui::retired::ui_event_cbs.get()).values)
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
unsafe fn free_callback(callback: *mut EventCallback) {
    unsafe {
        crate::upcalls::reovim_lua_free_ref((*callback).reference);
        crate::allocation::reovim_xfree(callback.cast());
    }
}
unsafe fn remove_callback(namespace: u32, check_error: bool) {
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
        free_callback(callback);
        update_callback_extensions();
        refresh();
        if check_error {
            excessive_errors(namespace);
        }
    }
}
/// # Safety
/// Host references the native callback map and capability storage.
pub unsafe extern "C" fn reovim_ui_cb_update_ext() {
    unsafe {
        update_callback_extensions();
    }
}
/// # Safety
/// Extensions references five booleans; reference ownership transfers to the native map.
pub unsafe extern "C" fn reovim_ui_add_cb(namespace: u32, reference: i32, extensions: *const bool) {
    unsafe {
        let callback = crate::allocation::reovim_xcalloc(1, core::mem::size_of::<EventCallback>())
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
            free_callback(*slot);
        }
        *slot = callback;
        update_callback_extensions();
        refresh();
    }
}
/// # Safety
/// Host references the live native callback map and UI state.
pub unsafe extern "C" fn reovim_ui_remove_cb(namespace: u32, check_error: bool) {
    unsafe {
        remove_callback(namespace, check_error);
    }
}
/// # Safety
/// Event and arguments follow the native event schema and remain live during dispatch.
pub unsafe extern "C" fn reovim_ui_call_event(name: *mut u8, args: ApiArray) {
    unsafe {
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
        let expression_lock = *crate::startup::globals_retired::expr_map_lock
            .get()
            .cast::<i32>();
        let text_lock = *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>();
        *crate::startup::globals_retired::expr_map_lock
            .get()
            .cast::<i32>() = 0;
        *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>() = 0;
        let mut handled = false;
        let mut i = 0;
        while i < (*crate::ui::retired::ui_event_cbs.get()).set.hash.keys as usize {
            // Reload dense-map keys and values after each potentially reentrant Lua call.
            let namespace = *(*((&raw mut (*crate::ui::retired::ui_event_cbs.get()).set.keys)
                .cast::<*mut u32>()))
            .add(i);
            *crate::startup::globals_retired::ui_event_ns_id
                .get()
                .cast::<u32>() = namespace;
            let reference = (**(*((&raw mut (*crate::ui::retired::ui_event_cbs.get()).values)
                .cast::<*mut *mut EventCallback>()))
            .add(i))
            .reference;
            let mut error = ApiError {
                kind: -1,
                message: core::ptr::null_mut(),
            };
            let result = invoke_event(fast, reference, name, args, &mut error);
            *crate::startup::globals_retired::ui_event_ns_id
                .get()
                .cast::<u32>() = 0;
            handled |= result.kind == 1 && result.data.boolean;
            if error.kind != -1 {
                reovim_ui_attach_error(namespace, name, error.message);
                remove_callback(namespace, true);
            }
            crate::decoration::clear_api_error(&mut error);
            i += 1;
        }
        *crate::startup::globals_retired::expr_map_lock
            .get()
            .cast::<i32>() = expression_lock;
        *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>() = text_lock;
        if !handled {
            let mut i = 0;
            let mut any = false;
            while i < *ui_hf::count() {
                crate::api::incoming::reovim_api_direct_remote_ui_event(
                    client(i).cast(),
                    name,
                    args,
                );
                any = true;
                i += 1;
            }
            if any {
                reovim_ui_log(c"event".as_ptr().cast());
            }
        }
        reovim_ui_log(name);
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
        if *crate::startup::globals_retired::p_wd
            .get()
            .cast_const()
            .cast::<i64>()
            != 0
            && (*crate::startup::globals_retired::rdb_flags
                .get()
                .cast_const()
                .cast::<u32>()
                & OPT_RDB_FLAG_LINE)
                != 0
        {
            retired::reovim_ui_cursor_event((*grid).handle, row, clear.min((*grid).cols - 1));
            retired::ui_call_flush();
            crate::os_time::reovim_os_sleep(
                (*crate::startup::globals_retired::p_wd
                    .get()
                    .cast_const()
                    .cast::<i64>())
                .unsigned_abs(),
            );
            *crate::ui::retired::pending_cursor_update
                .get()
                .cast::<bool>() = true;
        }
    }
}
/// # Safety
/// Host references native UI state, windows and synchronous event services.
pub unsafe extern "C" fn reovim_ui_flush() {
    unsafe {
        debug_assert_eq!(
            *crate::startup::globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>(),
            0
        );
        if *ui_hf::count() == 0 {
            return;
        }
        let trace_t0 = crate::key_trace::enter_stage();
        let win = *crate::value::window::host::current_win();
        if (*crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>()
            & 8)
            == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::FLOATING)
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::HIDE)
        {
            if !*crate::ui::retired::reovim_flush_was_busy
                .get()
                .cast::<bool>()
            {
                retired::ui_call_busy_start();
                *crate::ui::retired::reovim_flush_was_busy
                    .get()
                    .cast::<bool>() = true;
            }
        } else if *crate::ui::retired::reovim_flush_was_busy
            .get()
            .cast::<bool>()
        {
            retired::ui_call_busy_stop();
            *crate::ui::retired::reovim_flush_was_busy
                .get()
                .cast::<bool>() = false;
        }
        crate::value::window::reovim_win_ui_flush(false);
        if *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>()
            == 0
            && *crate::startup::globals_retired::expr_map_lock
                .get()
                .cast::<i32>()
                == 0
        {
            crate::completion::reovim_cmdline_ui_flush();
            crate::message::reovim_msg_ext_ui_flush();
        }
        crate::message::reovim_msg_scroll_flush();
        if *crate::ui::retired::pending_cursor_update
            .get()
            .cast::<bool>()
        {
            retired::reovim_ui_cursor_event(
                *crate::ui::retired::cursor_grid_handle.get().cast::<i32>(),
                *crate::ui::retired::cursor_row.get().cast::<i32>(),
                *crate::ui::retired::cursor_col.get().cast::<i32>(),
            );
            *crate::ui::retired::pending_cursor_update
                .get()
                .cast::<bool>() = false;
            crate::value::window::reovim_win_ui_flush(false);
        }
        if *crate::ui::retired::pending_mode_info_update
            .get()
            .cast::<bool>()
        {
            let mut arena = Arena {
                current_block: core::ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let style = ui_hf::mode_styles(&mut arena);
            retired::ui_call_mode_info_set(
                **crate::startup::globals_retired::p_guicursor
                    .get()
                    .cast_const()
                    .cast::<*mut u8>()
                    != 0,
                style,
            );
            let memory = crate::allocation::reovim_arena_finish((&mut arena as *mut Arena).cast());
            crate::allocation::reovim_arena_mem_free(memory);
            *crate::ui::retired::pending_mode_info_update
                .get()
                .cast::<bool>() = false;
        }
        let obscured = reovim_ui_cursor_is_behind_floatwin();
        if (obscured
            != *crate::ui::retired::reovim_flush_cursor_obscured
                .get()
                .cast::<bool>()
            || *crate::ui::retired::pending_mode_update.get().cast::<bool>())
            && *crate::startup::globals_retired::starting
                .get()
                .cast_const()
                .cast::<i32>()
                == 0
        {
            let index = if obscured {
                3
            } else {
                *crate::ui::retired::ui_mode_idx.get().cast::<i32>()
            };
            let name = (*crate::cursor::shape_retired::shape_table
                .get()
                .cast::<crate::cursor::shape::Entry>()
                .add(index as usize))
            .full_name
            .cast_const();
            retired::reovim_ui_mode_event(string(name), index);
            *crate::ui::retired::pending_mode_update.get().cast::<bool>() = false;
            *crate::ui::retired::reovim_flush_cursor_obscured
                .get()
                .cast::<bool>() = obscured;
        }
        if *crate::ui::retired::pending_has_mouse.get().cast::<i32>()
            != i32::from(*crate::ui::retired::has_mouse.get().cast::<bool>())
        {
            if *crate::ui::retired::has_mouse.get().cast::<bool>() {
                retired::ui_call_mouse_on();
            } else {
                retired::ui_call_mouse_off();
            }
            *crate::ui::retired::pending_has_mouse.get().cast::<i32>() =
                i32::from(*crate::ui::retired::has_mouse.get().cast::<bool>());
        }
        retired::ui_call_flush();
        crate::key_trace::record_ui_flush(trace_t0);
        if *crate::startup::globals_retired::p_wd
            .get()
            .cast_const()
            .cast::<i64>()
            != 0
            && (*crate::startup::globals_retired::rdb_flags
                .get()
                .cast_const()
                .cast::<u32>()
                & OPT_RDB_FLAG_FLUSH)
                != 0
        {
            crate::os_time::reovim_os_sleep(
                (*crate::startup::globals_retired::p_wd
                    .get()
                    .cast_const()
                    .cast::<i64>())
                .unsigned_abs(),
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
pub unsafe extern "C" fn reovim_ui_array(arena: *mut Arena) -> ApiArray {
    unsafe {
        let mut all =
            crate::api::incoming::reovim_api_direct_arena_array(arena.cast(), *ui_hf::count());
        let mut i = 0;
        while i < *ui_hf::count() {
            let ui = client(i);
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
pub unsafe extern "C" fn reovim_vim_beep(value: u32) {
    unsafe {
        *crate::startup::globals_retired::called_vim_beep
            .get()
            .cast::<bool>() = true;
        if *crate::startup::globals_retired::emsg_silent
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            || *crate::startup::globals_retired::in_assert_fails
                .get()
                .cast_const()
                .cast::<bool>()
        {
            return;
        }
        if (*crate::startup::globals_retired::bo_flags
            .get()
            .cast_const()
            .cast::<u32>()
            & (value | OPT_BO_FLAG_ALL))
            == 0
        {
            if *crate::ui::retired::reovim_beep_start.get().cast::<u64>() == 0
                || crate::os_time::reovim_os_hrtime()
                    .wrapping_sub(*crate::ui::retired::reovim_beep_start.get().cast::<u64>())
                    > 500_000_000
            {
                *crate::ui::retired::reovim_beep_count.get().cast::<i32>() = 0;
                *crate::ui::retired::reovim_beep_start.get().cast::<u64>() =
                    crate::os_time::reovim_os_hrtime();
            }
            *crate::ui::retired::reovim_beep_count.get().cast::<i32>() =
                (*crate::ui::retired::reovim_beep_count.get().cast::<i32>()).wrapping_add(1);
            if *crate::ui::retired::reovim_beep_count.get().cast::<i32>() <= 3 {
                if *crate::startup::globals_retired::p_vb
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    != 0
                {
                    retired::ui_call_visual_bell();
                } else {
                    retired::ui_call_bell();
                }
            }
        }
        if core::ffi::CStr::from_ptr(
            (*crate::startup::globals_retired::p_debug
                .get()
                .cast_const()
                .cast::<*mut u8>())
            .cast(),
        )
        .to_bytes()
        .contains(&b'e')
        {
            {
                crate::message::reovim_msg_source(crate::message::host::warning_highlight());
                let text = c"Beep!".as_ptr().cast();
                crate::message::reovim_msg(text, crate::message::host::warning_highlight());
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
) {
    unsafe {
        if handle == 1 {
            crate::screen::reovim_screen_resize(width, height);
            return;
        }
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::GRID)
                .cast::<i32>()
                .read()
                == handle
            {
                break;
            }
            win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        if win.is_null() {
            crate::api::incoming::reovim_api_indirect_reovim_ui_invalid_grid(error, handle as i64);
            return;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FLOATING)
        {
            if width
                != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::WIDTH)
                || height
                    != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::HEIGHT)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::CONFIG_WIDTH) = width.max(1);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::CONFIG_HEIGHT) = height.max(1);
                crate::value::window::configure_float_copy(
                    win,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .field(reovim_state::typed_refs::win::CONFIG)
                        .cast(),
                );
            }
        } else {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::HEIGHT_REQUEST) = height.max(0);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::WIDTH_REQUEST) = width.max(0);
            crate::value::window::reovim_win_set_inner_size(win, true);
        }
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
pub unsafe extern "C" fn reovim_ui_log(name: *const u8) {
    unsafe {
        // Native release builds omit ui_log and leave both debug state pointers
        // null. Direct Rust event dispatch must preserve that disabled state.
        let seen: *mut usize = if cfg!(debug_assertions) {
            retired::uilog_seen.get()
        } else {
            core::ptr::null_mut()
        };
        let last: *mut *const u8 = if cfg!(debug_assertions) {
            retired::uilog_last_event.get()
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
pub unsafe extern "C" fn reovim_ui_free_all_mem() {
    unsafe {
        let mut index = 0;
        while index < (*crate::ui::retired::ui_event_cbs.get()).set.hash.keys as usize {
            let callback = *(*((&raw mut (*crate::ui::retired::ui_event_cbs.get()).values)
                .cast::<*mut *mut EventCallback>()))
            .add(index);
            free_callback(callback);
            index += 1;
        }
    }
}

unsafe fn may_set_colors() {
    unsafe {
        if *crate::ui::retired::pending_default_colors
            .get()
            .cast::<bool>()
        {
            *crate::ui::retired::pending_default_colors
                .get()
                .cast::<bool>() = false;
            retired::ui_call_default_colors_set(
                i64::from(
                    *([
                        crate::startup::globals_retired::normal_fg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_bg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_sp
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_fg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_bg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                    ])[0],
                ),
                i64::from(
                    *([
                        crate::startup::globals_retired::normal_fg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_bg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_sp
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_fg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_bg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                    ])[1],
                ),
                i64::from(
                    *([
                        crate::startup::globals_retired::normal_fg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_bg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_sp
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_fg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_bg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                    ])[2],
                ),
                i64::from(
                    *([
                        crate::startup::globals_retired::normal_fg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_bg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_sp
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_fg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_bg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                    ])[3],
                ),
                i64::from(
                    *([
                        crate::startup::globals_retired::normal_fg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_bg
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::normal_sp
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_fg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                        crate::startup::globals_retired::cterm_normal_bg_color
                            .get()
                            .cast_const()
                            .cast::<i32>(),
                    ])[4],
                ),
            );
        }
    }
}
unsafe fn default_colors() {
    unsafe {
        *crate::ui::retired::pending_default_colors
            .get()
            .cast::<bool>() = true;
        if *crate::startup::globals_retired::starting
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
        {
            may_set_colors();
        }
    }
}
macro_rules! core_export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Live Native UI state and its existing service contracts remain valid.
pub unsafe fn $name($($arg:$ty),*)->$ret {unsafe {$body}}
 };
}
core_export!(reovim_do_autocmd_uienter_all,()->(),{let mut i=0;while i<*ui_hf::count() {retired::do_autocmd_uienter((*client(i)).channel,true);i+=1;}});
core_export!(reovim_free_ui_event_callback,(callback:*mut EventCallback)->(),{crate::upcalls::reovim_lua_free_ref((*callback).reference);crate::allocation::reovim_xfree(callback.cast());});
core_export!(reovim_ui_active,()->usize,{*ui_hf::count()});
core_export!(reovim_ui_can_attach_more,()->bool,{*ui_hf::count()<MAX_UI_COUNT});
core_export!(reovim_ui_has,(extension:i32)->bool,{*ui_hf::extensions().add(extension as usize)});

pub(crate) unsafe fn has(extension: i32) -> bool {
    unsafe { reovim_ui_has(extension) }
}

pub(crate) unsafe fn init() {
    unsafe { reovim_ui_init() }
}

pub(crate) unsafe fn flush() {
    unsafe { reovim_ui_flush() }
}
core_export!(reovim_ui_check_cursor_grid,(grid:i32)->(),{if *crate::ui::retired::cursor_grid_handle.get().cast::<i32>()==grid {*crate::ui::retired::pending_cursor_update.get().cast::<bool>()=true;}});
core_export!(reovim_ui_current_col,()->i32,{*crate::ui::retired::cursor_col.get().cast::<i32>()});
core_export!(reovim_ui_current_row,()->i32,{*crate::ui::retired::cursor_row.get().cast::<i32>()});
core_export!(reovim_ui_cursor_goto,(row:i32,col:i32)->(),{reovim_ui_grid_cursor_goto(1,row,col);});
core_export!(reovim_ui_cursor_shape,()->(),{reovim_ui_cursor_shape_no_check_conceal();crate::screen::reovim_conceal_check_cursor_line();});
core_export!(reovim_ui_busy_start,()->(),{let before=*crate::ui::retired::busy.get().cast::<i32>();*crate::ui::retired::busy.get().cast::<i32>()+=1;if before==0 {retired::ui_call_busy_start();}});
core_export!(reovim_ui_busy_stop,()->(),{*crate::ui::retired::busy.get().cast::<i32>()-=1;if *crate::ui::retired::busy.get().cast::<i32>()==0 {retired::ui_call_busy_stop();}});
core_export!(reovim_ui_default_colors_set,()->(),{default_colors()});
core_export!(reovim_ui_may_set_default_colors,()->(),{may_set_colors()});
core_export!(reovim_ui_mode_info_set,()->(),{*crate::ui::retired::pending_mode_info_update.get().cast::<bool>()=true;});
core_export!(reovim_ui_init,()->(),{(*(crate::startup::globals_retired::default_grid.get().cast::<core::ffi::c_void>().cast::<crate::compositor::Grid>())).handle=1;(*crate::message::host::view()).target=crate::startup::globals_retired::default_grid.get().cast::<core::ffi::c_void>().cast();crate::compositor::reovim_ui_comp_init();});
core_export!(reovim_ui_refresh_event,(args:*mut *mut c_void)->(),{let _=args;reovim_ui_refresh();});
core_export!(reovim_ui_schedule_refresh,()->(),{retired::reovim_ui_enqueue_refresh(reovim_ui_refresh_callback,core::ptr::null_mut());});
core_export!(reovim_ui_attach_error,(namespace:u32,name:*const u8,text:*const u8)->(),{let ns=crate::api::incoming::reovim_api_indirect_reovim_ui_namespace_name(namespace);retired::reovim_ui_callback_log(name,ns,text);let mut args=[crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:name.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:ns.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:text.cast_mut()}},crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];crate::message::schedule_typed(c"Error in \"%s\" UI event handler (ns=%s):\n%s".as_ptr().cast(),args.as_mut_ptr(),true);});
/// # Safety
/// Event argv[0] contains the live host enqueued by the matching scheduler.
pub unsafe extern "C" fn reovim_ui_refresh_callback(_args: *mut *mut c_void) {
    unsafe {
        reovim_ui_refresh();
    }
}

unsafe fn excessive_errors(namespace: u32) {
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
        );
    }
}

/// # Safety
/// Output has capacity writable usize elements; Native callback storage shares this layout.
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

pub(crate) use reovim_do_autocmd_uienter_all as do_autocmd_uienter_all;
pub(crate) use reovim_ui_busy_start as ui_busy_start;
pub(crate) use reovim_ui_busy_stop as ui_busy_stop;
pub(crate) use reovim_ui_cursor_shape as ui_cursor_shape;
pub(crate) use reovim_ui_flush as ui_flush;
pub(crate) use reovim_ui_mode_info_set as ui_mode_info_set;
pub(crate) use reovim_vim_beep as vim_beep;
