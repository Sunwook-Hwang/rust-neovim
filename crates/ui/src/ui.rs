//! UI state and capability negotiation borrow native clients and emit native events.
#[path = "ui_retired.rs"]
pub mod retired;
#[path = "ui_upcall_exports.rs"]
pub mod upcall_exports;
use crate::decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::runtime_rs::uv::os;
use core::cell::RefCell;
use core::ffi::c_void;
const EXT_COUNT: usize = 10;
const GLOBAL_COUNT: usize = 5;
/// `SHAPE_IDX_N` (`cursor_shape.h`), `DEFAULT_GRID_HANDLE` (`grid.h`).
const SHAPE_IDX_N: i32 = 0;
const DEFAULT_GRID_HANDLE: i32 = 1;
/// `MAX_UI_COUNT` (`ui.c`).
pub(crate) const MAX_UI_COUNT: usize = 16;
/// `MAXPATHL` (`os_defs.h`).
const MAXPATHL: usize = 4096;
/// `kOptRdbFlagLine`, `kOptRdbFlagFlush`, `kOptBoFlagAll` (`option_vars.h`).
const OPT_RDB_FLAG_LINE: u32 = 16;
const OPT_RDB_FLAG_FLUSH: u32 = 32;
const OPT_BO_FLAG_ALL: u32 = 1;
/// Rate-limit window for `vim_beep` (500 ms in nanoseconds) and max bells per window.
const BEEP_WINDOW_NS: u64 = 500_000_000;
const BEEP_MAX_PER_WINDOW: i32 = 3;

/// Pure Safe Rust rate limiter for `vim_beep`: allows at most 3 bells per 500ms window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BeepRateLimiter {
    count: i32,
    window_start_ns: u64,
}

impl BeepRateLimiter {
    const fn new() -> Self {
        Self {
            count: 0,
            window_start_ns: 0,
        }
    }

    fn record_beep(&mut self, now_ns: u64) -> bool {
        if self.window_start_ns == 0 || now_ns.wrapping_sub(self.window_start_ns) > BEEP_WINDOW_NS {
            self.count = 0;
            self.window_start_ns = now_ns;
        }
        self.count = self.count.wrapping_add(1);
        self.count <= BEEP_MAX_PER_WINDOW
    }
}

/// Pure Safe Rust repeat-event coalescer for debug `ui_log`.
#[derive(Clone, Copy, Debug)]
struct UiLogCoalescer {
    seen: usize,
    last_event: *const u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiLogAction {
    Coalesced,
    Emit {
        repeated_prev: Option<(*const u8, usize)>,
        current: *const u8,
    },
}

impl UiLogCoalescer {
    const fn new() -> Self {
        Self {
            seen: 0,
            last_event: core::ptr::null(),
        }
    }

    fn record(&mut self, name: *const u8) -> UiLogAction {
        if self.last_event == name {
            self.seen += 1;
            UiLogAction::Coalesced
        } else {
            let repeated_prev = (self.seen > 0).then_some((self.last_event, self.seen));
            self.seen = 0;
            self.last_event = name;
            UiLogAction::Emit {
                repeated_prev,
                current: name,
            }
        }
    }
}

/// Safe Rust runtime state machine for `ui.rs`, replacing 17 raw `SyncCell` globals.
/// Borrowed only for short, non-reentrant transitions (never held across FFI/callback calls).
struct UiRuntimeState {
    ui_mode_idx: i32,
    cursor_row: i32,
    cursor_col: i32,
    cursor_grid_handle: i32,
    pending_cursor_update: bool,
    busy: i32,
    pending_mode_info_update: bool,
    pending_mode_update: bool,
    has_mouse: bool,
    pending_has_mouse: Option<bool>,
    pending_default_colors: bool,
    flush_was_busy: bool,
    flush_cursor_obscured: bool,
    beep: BeepRateLimiter,
    uilog: UiLogCoalescer,
    attached_uis: Vec<*mut RemoteUi>,
}

impl UiRuntimeState {
    const fn new() -> Self {
        Self {
            ui_mode_idx: SHAPE_IDX_N,
            cursor_row: 0,
            cursor_col: 0,
            cursor_grid_handle: DEFAULT_GRID_HANDLE,
            pending_cursor_update: false,
            busy: 0,
            pending_mode_info_update: false,
            pending_mode_update: false,
            has_mouse: false,
            pending_has_mouse: None,
            pending_default_colors: false,
            flush_was_busy: false,
            flush_cursor_obscured: false,
            beep: BeepRateLimiter::new(),
            uilog: UiLogCoalescer::new(),
            attached_uis: Vec::new(),
        }
    }

    fn attach_ui(&mut self, ui: *mut RemoteUi) -> usize {
        self.attached_uis.push(ui);
        self.attached_uis.len()
    }

    fn detach_ui(&mut self, ui: *mut RemoteUi) -> Option<usize> {
        let index = self.attached_uis.iter().position(|&item| item == ui)?;
        self.attached_uis.remove(index);
        Some(self.attached_uis.len())
    }

    fn attached_ui_at(&self, index: usize) -> Option<*mut RemoteUi> {
        self.attached_uis.get(index).copied()
    }

    fn reset_cursor_for_refresh(&mut self) {
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.pending_cursor_update = true;
    }

    fn goto(&mut self, grid: i32, row: i32, col: i32) -> bool {
        if row == self.cursor_row && col == self.cursor_col && grid == self.cursor_grid_handle {
            return false;
        }
        self.cursor_row = row;
        self.cursor_col = col;
        self.cursor_grid_handle = grid;
        self.pending_cursor_update = true;
        true
    }

    fn check_cursor_grid(&mut self, grid: i32) {
        if self.cursor_grid_handle == grid {
            self.pending_cursor_update = true;
        }
    }

    fn take_pending_cursor(&mut self) -> Option<(i32, i32, i32)> {
        if self.pending_cursor_update {
            self.pending_cursor_update = false;
            Some((self.cursor_grid_handle, self.cursor_row, self.cursor_col))
        } else {
            None
        }
    }

    fn set_mode(&mut self, mode: i32) -> bool {
        if mode != self.ui_mode_idx {
            self.ui_mode_idx = mode;
            self.pending_mode_update = true;
            true
        } else {
            false
        }
    }

    fn busy_start(&mut self) -> bool {
        let before = self.busy;
        self.busy += 1;
        before == 0
    }

    fn busy_stop(&mut self) -> bool {
        self.busy -= 1;
        self.busy == 0
    }

    fn sync_flush_busy(&mut self, should_be_busy: bool) -> Option<bool> {
        if should_be_busy && !self.flush_was_busy {
            self.flush_was_busy = true;
            Some(true)
        } else if !should_be_busy && self.flush_was_busy {
            self.flush_was_busy = false;
            Some(false)
        } else {
            None
        }
    }

    fn take_pending_mode_info(&mut self) -> bool {
        core::mem::replace(&mut self.pending_mode_info_update, false)
    }

    fn take_flush_mode_change(&mut self, obscured: bool, starting: bool) -> Option<i32> {
        if (obscured != self.flush_cursor_obscured || self.pending_mode_update) && !starting {
            let index = if obscured { 3 } else { self.ui_mode_idx };
            self.pending_mode_update = false;
            self.flush_cursor_obscured = obscured;
            Some(index)
        } else {
            None
        }
    }

    fn sync_mouse_event(&mut self) -> Option<bool> {
        if self.pending_has_mouse != Some(self.has_mouse) {
            self.pending_has_mouse = Some(self.has_mouse);
            Some(self.has_mouse)
        } else {
            None
        }
    }

    fn take_pending_default_colors(&mut self) -> bool {
        core::mem::replace(&mut self.pending_default_colors, false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct UiEventCallbackEntry {
    namespace: u32,
    reference: i32,
    extensions: [bool; EXT_COUNT],
    errors: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RemoveCallbackOutcome {
    NotFound,
    Kept,
    Removed {
        reference: i32,
        excessive_errors: bool,
    },
}

/// Safe Rust dense registry for UI event callbacks (`ui_event_cbs`) and their aggregated
/// capability flags (`ui_cb_ext`), replacing the raw C `Map` + `xcalloc`/`xfree` storage.
struct UiEventCallbackRegistry {
    entries: Vec<UiEventCallbackEntry>,
    cb_ext: [bool; EXT_COUNT],
}

impl UiEventCallbackRegistry {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
            cb_ext: [false; EXT_COUNT],
        }
    }

    fn recompute_ext(&mut self) {
        self.cb_ext = [false; EXT_COUNT];
        for ext in 0..GLOBAL_COUNT {
            if self.entries.iter().any(|entry| entry.extensions[ext]) {
                self.cb_ext[ext] = true;
            }
        }
    }

    /// Inserts or replaces a callback for `namespace`, returning the replaced Lua reference
    /// (if any) so the caller can release it outside the borrow.
    fn add(
        &mut self,
        namespace: u32,
        reference: i32,
        ext_flags: [bool; GLOBAL_COUNT],
    ) -> Option<i32> {
        let mut extensions = [false; EXT_COUNT];
        extensions[..GLOBAL_COUNT].copy_from_slice(&ext_flags);
        if extensions[4] {
            extensions[0] = true;
        }
        let entry = UiEventCallbackEntry {
            namespace,
            reference,
            extensions,
            errors: 0,
        };
        let replaced =
            if let Some(slot) = self.entries.iter_mut().find(|e| e.namespace == namespace) {
                let old_ref = slot.reference;
                *slot = entry;
                Some(old_ref)
            } else {
                self.entries.push(entry);
                None
            };
        self.recompute_ext();
        replaced
    }

    /// Removes `namespace` (or increments its error count when `check_error` is true,
    /// removing once `errors > 3`). Uses `swap_remove` to match C dense-map deletion.
    fn remove(&mut self, namespace: u32, check_error: bool) -> RemoveCallbackOutcome {
        let Some(pos) = self.entries.iter().position(|e| e.namespace == namespace) else {
            return RemoveCallbackOutcome::NotFound;
        };
        if check_error {
            let errors = self.entries[pos].errors.wrapping_add(1);
            self.entries[pos].errors = errors;
            if errors <= 3 {
                return RemoveCallbackOutcome::Kept;
            }
        }
        let removed = self.entries.swap_remove(pos);
        self.recompute_ext();
        RemoveCallbackOutcome::Removed {
            reference: removed.reference,
            excessive_errors: check_error,
        }
    }

    fn get_at(&self, index: usize) -> Option<(u32, i32)> {
        self.entries.get(index).map(|e| (e.namespace, e.reference))
    }

    fn drain_refs(&mut self) -> Vec<i32> {
        let refs = self.entries.drain(..).map(|e| e.reference).collect();
        self.cb_ext = [false; EXT_COUNT];
        refs
    }

    fn cb_ext(&self, index: usize) -> bool {
        self.cb_ext.get(index).copied().unwrap_or(false)
    }
}

/// Pure Safe Rust classifier for whether a UI event can use the fast Lua dispatch path.
fn is_fast_ui_event(name: &[u8], first_arg_kind: Option<&[u8]>) -> bool {
    if name != b"msg_show" {
        return false;
    }
    let category = first_arg_kind.unwrap_or(&[]);
    ![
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
    .contains(&category)
}

std::thread_local! {
    static UI_STATE: RefCell<UiRuntimeState> = const { RefCell::new(UiRuntimeState::new()) };
    static UI_EVENT_CBS: RefCell<UiEventCallbackRegistry> =
        const { RefCell::new(UiEventCallbackRegistry::new()) };
}

#[inline]
fn with_ui_state<R>(f: impl FnOnce(&mut UiRuntimeState) -> R) -> R {
    UI_STATE.with(|state| f(&mut state.borrow_mut()))
}

#[inline]
fn with_ui_event_cbs<R>(f: impl FnOnce(&mut UiEventCallbackRegistry) -> R) -> R {
    UI_EVENT_CBS.with(|reg| f(&mut reg.borrow_mut()))
}

/// Pure Safe Rust mouse option matcher for `'mouse'`.
fn mouse_option_matches(p_mouse: &[u8], mode: u8, is_help_buf: bool) -> bool {
    for &c in p_mouse {
        match c {
            b'a' => {
                if matches!(mode, b'n' | b'v' | b'i' | b'c' | b'h' | 0) {
                    return true;
                }
            }
            b'h' => {
                if mode != b'r' && is_help_buf {
                    return true;
                }
            }
            other => {
                if mode == other {
                    return true;
                }
            }
        }
    }
    false
}

/// Pure Safe Rust mapping from editor `(State, VIsual_active)` to `'mouse'` mode letter.
fn mouse_mode_for_state(state: i32, visual_active: bool) -> u8 {
    if visual_active {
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
    }
}

/// Pure Safe Rust capability and dimension negotiation across attached UIs.
fn negotiate_ui_dimensions_and_ext(clients: &[&RemoteUi]) -> (i32, i32, [bool; EXT_COUNT]) {
    let mut width = i32::MAX;
    let mut height = i32::MAX;
    let inclusive = clients.iter().any(|ui| ui.override_capabilities);
    let mut extensions = [!clients.is_empty(); EXT_COUNT];
    for ui in clients {
        width = width.min(ui.width);
        height = height.min(ui.height);
        for (j, ext) in extensions.iter_mut().enumerate() {
            *ext &= ui.extensions[j] || inclusive;
        }
    }
    (width, height, extensions)
}

/// Pure Safe Rust minimum non-zero popupmenu height across attached UIs.
fn pum_min_height(clients: &[&RemoteUi]) -> i32 {
    clients
        .iter()
        .map(|ui| ui.popup_lines)
        .filter(|&requested| requested != 0)
        .min()
        .unwrap_or(0)
}

/// Pure Safe Rust first reported popupmenu geometry across attached UIs.
fn pum_first_pos(clients: &[&RemoteUi]) -> Option<(f64, f64, f64, f64)> {
    clients
        .iter()
        .find(|ui| ui.popup_position)
        .map(|ui| (ui.popup_width, ui.popup_height, ui.popup_row, ui.popup_col))
}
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
    pub(crate) fn count() -> *mut usize {
        retired::ui_count_ptr()
    }
    #[inline(always)]
    pub(crate) fn extensions() -> *mut bool {
        retired::ui_ext_ptr()
    }

    pub(crate) use crate::cursor::shape::reovim_cursor_get_mode_idx as mode_idx;
}
use crate::screen::field;
pub(crate) fn attached_ui_at(index: usize) -> Option<*mut RemoteUi> {
    with_ui_state(|s| s.attached_ui_at(index))
}
fn client(index: usize) -> *mut RemoteUi {
    attached_ui_at(index).unwrap_or(core::ptr::null_mut())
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
pub fn override_ui() -> bool {
    // SAFETY: Main-thread UI state; `0..*ui_hf::count()` indices hold live `RemoteUi` pointers.
    unsafe {
        for i in 0..*ui_hf::count() {
            if (*client(i)).override_capabilities {
                return true;
            }
        }
        false
    }
}
/// Reports whether an RGB-capable UI or `'termguicolors'` is attached.
pub fn reovim_ui_rgb_attached() -> bool {
    // SAFETY: Main-thread editor globals and attached `RemoteUi` slots are initialized.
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
/// Reports whether a non-TTY (GUI) UI is attached.
pub fn reovim_ui_gui_attached() -> bool {
    // SAFETY: Main-thread UI state; `0..*ui_hf::count()` indices hold live `RemoteUi` pointers.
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
/// Reports whether any attached UI overrides terminal capabilities.
pub use override_ui as reovim_ui_override;
pub fn refresh() {
    // SAFETY: Main-thread UI refresh accesses live attached `RemoteUi`s, options, and screen state.
    unsafe {
        if *crate::startup::globals_retired::ui_client_channel_id
            .get()
            .cast_const()
            .cast::<u64>()
            != 0
        {
            std::process::abort();
        }
        let count = *ui_hf::count();
        let mut attached = [core::ptr::null::<RemoteUi>(); MAX_UI_COUNT];
        for (slot, i) in attached.iter_mut().zip(0..count) {
            *slot = client(i).cast_const();
        }
        let client_refs: Vec<&RemoteUi> = attached[..count].iter().map(|&p| &*p).collect();
        let (width, height, extensions) = negotiate_ui_dimensions_and_ext(&client_refs);
        with_ui_state(UiRuntimeState::reset_cursor_for_refresh);
        let had_messages = *ui_hf::extensions().add(4);
        let cb_ext = with_ui_event_cbs(|reg| reg.cb_ext);
        for (i, requested) in extensions.iter().enumerate() {
            *ui_hf::extensions().add(i) = *requested | cb_ext[i];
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
            if reovim_base::editor_globals::ui_refresh_cmdheight() {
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
        if reovim_base::editor_globals::updating_screen() {
            reovim_ui_schedule_refresh();
            return;
        }
        default_colors();
        let saved = *crate::startup::globals_retired::p_lz.get().cast::<i32>();
        *crate::startup::globals_retired::p_lz.get().cast::<i32>() = 0;
        crate::screen::reovim_screen_resize(width, height);
        *crate::startup::globals_retired::p_lz.get().cast::<i32>() = saved;
        reovim_ui_mode_info_set();
        with_ui_state(|s| s.pending_mode_update = true);
        reovim_ui_cursor_shape();
        with_ui_state(|s| s.pending_has_mouse = None);
    }
}
/// Refreshes UI dimensions, extensions, and screen state.
pub use refresh as reovim_ui_refresh;
/// Returns the minimum popupmenu height across attached UIs.
pub fn reovim_ui_pum_get_height() -> i32 {
    // SAFETY: Caller guarantees `ui_count` attached `RemoteUi` pointers are live.
    unsafe {
        let count = *ui_hf::count();
        let mut refs = Vec::with_capacity(count);
        for i in 0..count {
            refs.push(&*client(i).cast_const());
        }
        pum_min_height(&refs)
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
    // SAFETY: Caller guarantees output pointers are writable and `ui_count` clients are live.
    unsafe {
        let count = *ui_hf::count();
        let mut refs = Vec::with_capacity(count);
        for i in 0..count {
            refs.push(&*client(i).cast_const());
        }
        if let Some((w, h, r, c)) = pum_first_pos(&refs) {
            *width = w;
            *height = h;
            *row = r;
            *col = c;
            true
        } else {
            false
        }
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
/// Updates the pending UI cursor position on `grid`.
pub fn reovim_ui_grid_cursor_goto(grid: i32, row: i32, col: i32) {
    with_ui_state(|s| {
        s.goto(grid, row, col);
    });
}
fn mouse_has(mode: i32) -> bool {
    // SAFETY: Main-thread `p_mouse` is a valid NUL-terminated option string and `curbuf` is live.
    unsafe {
        let p_mouse = *crate::startup::globals_retired::p_mouse
            .get()
            .cast_const()
            .cast::<*mut u8>();
        let bytes = core::ffi::CStr::from_ptr(p_mouse.cast()).to_bytes();
        let is_help = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::HELP);
        u8::try_from(mode).is_ok_and(|m| mouse_option_matches(bytes, m, is_help))
    }
}
/// Reports whether `'mouse'` enables mouse support for `mode`.
pub fn reovim_ui_mouse_has(mode: i32) -> bool {
    mouse_has(mode)
}
/// Recomputes whether mouse support is active for the current editor mode.
pub fn reovim_ui_check_mouse() {
    // SAFETY: Main-thread `p_mouse`, `State`, and `VIsual_active` globals are initialized.
    unsafe {
        with_ui_state(|s| s.has_mouse = false);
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
        let visual_active = *crate::startup::globals_retired::VIsual_active
            .get()
            .cast_const()
            .cast::<bool>();
        let mode = mouse_mode_for_state(state, visual_active);
        if mouse_has(i32::from(mode)) {
            with_ui_state(|s| s.has_mouse = true);
        }
    }
}
/// Updates the cursor shape mode index without re-checking conceal lines.
pub fn reovim_ui_cursor_shape_no_check_conceal() {
    // SAFETY: `ui_hf::mode_idx` is safe to query on the main thread.
    unsafe {
        if !reovim_base::editor_globals::full_screen() {
            return;
        }
        let mode = ui_hf::mode_idx();
        with_ui_state(|s| {
            s.set_mode(mode);
        });
    }
}
/// Reports whether the cursor in the current window is obscured by a floating window.
pub fn reovim_ui_cursor_is_behind_floatwin() -> bool {
    // SAFETY: Main-thread `State`, `curwin`, and compositor grids are live.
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
        *ui_hf::count() = with_ui_state(|s| s.attach_ui(ui));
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
        if *ui_hf::count() > MAX_UI_COUNT {
            std::process::abort();
        }
        let Some(new_count) = with_ui_state(|s| s.detach_ui(ui)) else {
            std::process::abort();
        };
        *ui_hf::count() = new_count;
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
pub fn update_callback_extensions() {
    with_ui_event_cbs(UiEventCallbackRegistry::recompute_ext);
}
pub fn remove_callback(namespace: u32, check_error: bool) {
    match with_ui_event_cbs(|reg| reg.remove(namespace, check_error)) {
        RemoveCallbackOutcome::NotFound | RemoveCallbackOutcome::Kept => {}
        RemoveCallbackOutcome::Removed {
            reference,
            excessive_errors: too_many,
        } => {
            // SAFETY: Main-thread Lua runtime is live for freeing the removed callback ref.
            unsafe {
                crate::upcalls::reovim_lua_free_ref(reference);
            }
            refresh();
            if too_many {
                excessive_errors(namespace);
            }
        }
    }
}
/// Recomputes aggregated UI callback extension flags.
pub use update_callback_extensions as reovim_ui_cb_update_ext;
/// # Safety
/// Extensions references five booleans; reference ownership transfers to the callback registry.
pub unsafe extern "C" fn reovim_ui_add_cb(namespace: u32, reference: i32, extensions: *const bool) {
    // SAFETY: Caller guarantees `extensions` points to `GLOBAL_COUNT` readable booleans.
    let ext_flags: [bool; GLOBAL_COUNT] = unsafe {
        let slice = core::slice::from_raw_parts(extensions, GLOBAL_COUNT);
        [slice[0], slice[1], slice[2], slice[3], slice[4]]
    };
    let old_ref = with_ui_event_cbs(|reg| reg.add(namespace, reference, ext_flags));
    // SAFETY: Caller guarantees Lua runtime and UI state are live on the main thread.
    unsafe {
        if let Some(old_ref) = old_ref {
            crate::upcalls::reovim_lua_free_ref(old_ref);
        }
        refresh();
    }
}
/// # Safety
/// Host references the live callback registry and UI state.
pub use remove_callback as reovim_ui_remove_cb;
/// # Safety
/// Event and arguments follow the native event schema and remain live during dispatch.
pub unsafe extern "C" fn reovim_ui_call_event(name: *mut u8, args: ApiArray) {
    unsafe {
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let first_arg_kind = if name_bytes == b"msg_show" {
            // A message without a kind has a NULL string; strequal() matches no kind then.
            let data = (*args.items).data.string.data;
            if data.is_null() {
                None
            } else {
                Some(core::ffi::CStr::from_ptr(data.cast()).to_bytes())
            }
        } else {
            None
        };
        let fast = is_fast_ui_event(name_bytes, first_arg_kind);
        let expression_lock = reovim_base::editor_globals::expr_map_lock();
        let text_lock = *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>();
        reovim_base::editor_globals::set_expr_map_lock(0);
        *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>() = 0;
        let mut handled = false;
        let mut i = 0;
        while let Some((namespace, reference)) = with_ui_event_cbs(|reg| reg.get_at(i)) {
            // Reload dense-registry entries after each potentially reentrant Lua call.
            *crate::startup::globals_retired::ui_event_ns_id
                .get()
                .cast::<u32>() = namespace;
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
        reovim_base::editor_globals::set_expr_map_lock(expression_lock);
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
            with_ui_state(|s| s.pending_cursor_update = true);
        }
    }
}
/// Flushes pending UI state, cursor, mode, and message updates to attached UIs.
pub fn reovim_ui_flush() {
    // SAFETY: Main-thread UI flush accesses live editor globals, windows, and UI dispatchers.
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
        let should_be_busy = (*crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>()
            & 8)
            == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::FLOATING)
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::HIDE);
        match with_ui_state(|s| s.sync_flush_busy(should_be_busy)) {
            Some(true) => retired::ui_call_busy_start(),
            Some(false) => retired::ui_call_busy_stop(),
            None => {}
        }
        crate::value::window::reovim_win_ui_flush(false);
        if *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>()
            == 0
            && reovim_base::editor_globals::expr_map_lock() == 0
        {
            crate::completion::reovim_cmdline_ui_flush();
            crate::message::reovim_msg_ext_ui_flush();
        }
        crate::message::reovim_msg_scroll_flush();
        if let Some((grid, row, col)) = with_ui_state(UiRuntimeState::take_pending_cursor) {
            retired::reovim_ui_cursor_event(grid, row, col);
            crate::value::window::reovim_win_ui_flush(false);
        }
        if with_ui_state(UiRuntimeState::take_pending_mode_info) {
            let mut arena = Arena {
                current_block: core::ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let style = crate::cursor::shape::reovim_mode_style_array((&raw mut arena).cast());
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
        }
        let obscured = reovim_ui_cursor_is_behind_floatwin();
        let starting = *crate::startup::globals_retired::starting
            .get()
            .cast_const()
            .cast::<i32>()
            != 0;
        if let Some(index) = with_ui_state(|s| s.take_flush_mode_change(obscured, starting)) {
            let name = (*crate::cursor::shape_retired::shape_table
                .get()
                .cast::<crate::cursor::shape::Entry>()
                .add(index as usize))
            .full_name
            .cast_const();
            retired::ui_call_mode_change(string(name), index as i64);
        }
        if let Some(enabled) = with_ui_state(UiRuntimeState::sync_mouse_event) {
            if enabled {
                retired::ui_call_mouse_on();
            } else {
                retired::ui_call_mouse_off();
            }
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

/// Triggers the editor beep or visual bell according to `'belloff'` and `'visualbell'`.
pub fn reovim_vim_beep(value: u32) {
    // SAFETY: Main-thread beep reads initialized editor option globals and dispatches UI bell events.
    unsafe {
        reovim_base::editor_globals::set_called_vim_beep(true);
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
            let now = crate::os_time::reovim_os_hrtime();
            if with_ui_state(|s| s.beep.record_beep(now)) {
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
    // Native release builds omit ui_log. Preserve that disabled state.
    if !cfg!(debug_assertions) {
        return;
    }
    if let UiLogAction::Emit {
        repeated_prev,
        current,
    } = with_ui_state(|s| s.uilog.record(name))
    {
        // SAFETY: Caller guarantees event name pointers are valid static NUL-terminated C strings.
        unsafe {
            if let Some((prev, count)) = repeated_prev {
                retired::reovim_ui_log_repeated(prev, count);
            }
            retired::reovim_ui_log_single(current);
        }
    }
}
/// Logs a static C-string UI event name when debug assertions are enabled.
pub(crate) fn reovim_ui_log_cstr(name: &'static core::ffi::CStr) {
    // SAFETY: `name` is a static NUL-terminated C string literal.
    unsafe { reovim_ui_log(name.as_ptr().cast()) }
}

/// Frees all UI event callback references during shutdown.
pub fn reovim_ui_free_all_mem() {
    let refs = with_ui_event_cbs(UiEventCallbackRegistry::drain_refs);
    // SAFETY: Invoked during main-thread shutdown while the Lua runtime is still valid for ref cleanup.
    unsafe {
        for reference in refs {
            crate::upcalls::reovim_lua_free_ref(reference);
        }
    }
}

fn may_set_colors() {
    if with_ui_state(UiRuntimeState::take_pending_default_colors) {
        // SAFETY: Main-thread normal color globals are initialized.
        let (fg, bg) = unsafe {
            (
                i64::from(
                    *crate::startup::globals_retired::normal_fg
                        .get()
                        .cast_const()
                        .cast::<i32>(),
                ),
                i64::from(
                    *crate::startup::globals_retired::normal_bg
                        .get()
                        .cast_const()
                        .cast::<i32>(),
                ),
            )
        };
        retired::ui_call_default_colors_set(
            fg,
            bg,
            i64::from(reovim_base::editor_globals::normal_sp()),
            i64::from(reovim_base::editor_globals::cterm_normal_fg_color()),
            i64::from(reovim_base::editor_globals::cterm_normal_bg_color()),
        );
    }
}
fn default_colors() {
    with_ui_state(|s| s.pending_default_colors = true);
    // SAFETY: Main-thread `starting` global is initialized.
    let starting = unsafe {
        *crate::startup::globals_retired::starting
            .get()
            .cast_const()
            .cast::<i32>()
    };
    if starting == 0 {
        may_set_colors();
    }
}
macro_rules! core_export {
    (safe $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Main-thread UI state and service contracts are live.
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
        /// Live Native UI state and its existing service contracts remain valid.
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds live native UI state and pointer preconditions.
            unsafe { $body }
        }
    };
}
core_export!(safe reovim_do_autocmd_uienter_all,()->(),{let mut i=0;while i<*ui_hf::count() {retired::do_autocmd_uienter((*client(i)).channel,true);i+=1;}});
core_export!(reovim_free_ui_event_callback,(callback:*mut EventCallback)->(),{crate::upcalls::reovim_lua_free_ref((*callback).reference);crate::allocation::reovim_xfree(callback.cast());});
core_export!(safe reovim_ui_active,()->usize,{*ui_hf::count()});
core_export!(safe reovim_ui_can_attach_more,()->bool,{*ui_hf::count()<MAX_UI_COUNT});
core_export!(safe reovim_ui_has,(extension:i32)->bool,{*ui_hf::extensions().add(extension as usize)});

pub(crate) use reovim_ui_flush as flush;
pub(crate) use reovim_ui_has as has;
pub(crate) use reovim_ui_init as init;
/// Resets pending cursor state if it targets `grid`.
pub fn reovim_ui_check_cursor_grid(grid: i32) {
    with_ui_state(|s| s.check_cursor_grid(grid));
}
/// Returns the current UI cursor column.
pub fn reovim_ui_current_col() -> i32 {
    with_ui_state(|s| s.cursor_col)
}
/// Returns the current UI cursor row.
pub fn reovim_ui_current_row() -> i32 {
    with_ui_state(|s| s.cursor_row)
}
/// Moves the pending UI cursor on the default grid to `(row, col)`.
pub fn reovim_ui_cursor_goto(row: i32, col: i32) {
    with_ui_state(|s| {
        s.goto(DEFAULT_GRID_HANDLE, row, col);
    });
}
core_export!(safe_body reovim_ui_cursor_shape,()->(),{reovim_ui_cursor_shape_no_check_conceal();crate::screen::reovim_conceal_check_cursor_line();});
core_export!(safe_body reovim_ui_busy_start,()->(),{if with_ui_state(UiRuntimeState::busy_start) {retired::ui_call_busy_start();}});
core_export!(safe_body reovim_ui_busy_stop,()->(),{if with_ui_state(UiRuntimeState::busy_stop) {retired::ui_call_busy_stop();}});
core_export!(safe_body reovim_ui_default_colors_set,()->(),{default_colors()});
core_export!(safe_body reovim_ui_may_set_default_colors,()->(),{may_set_colors()});
/// Marks cursor mode info as needing an update on the next flush.
pub fn reovim_ui_mode_info_set() {
    with_ui_state(|s| s.pending_mode_info_update = true);
}
core_export!(safe reovim_ui_init,()->(),{(*(crate::startup::globals_retired::default_grid.get().cast::<core::ffi::c_void>().cast::<crate::compositor::Grid>())).handle=1;(*crate::message::host::view()).target=crate::startup::globals_retired::default_grid.get().cast::<core::ffi::c_void>().cast();crate::compositor::reovim_ui_comp_init();});
core_export!(safe_body reovim_ui_refresh_event,(args:*mut *mut c_void)->(),{let _=args;reovim_ui_refresh();});
core_export!(safe reovim_ui_schedule_refresh,()->(),{retired::reovim_ui_enqueue_refresh(reovim_ui_refresh_callback,core::ptr::null_mut());});
core_export!(reovim_ui_attach_error,(namespace:u32,name:*const u8,text:*const u8)->(),{let ns=crate::api::incoming::reovim_api_indirect_reovim_ui_namespace_name(namespace);retired::reovim_ui_callback_log(name,ns,text);let mut args=[crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:name.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:ns.cast_mut()}},crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:text.cast_mut()}},crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}}];crate::message::schedule_typed(c"Error in \"%s\" UI event handler (ns=%s):\n%s".as_ptr().cast(),args.as_mut_ptr(),true);});
/// # Safety
/// Event argv[0] contains the live host enqueued by the matching scheduler.
pub unsafe extern "C" fn reovim_ui_refresh_callback(_args: *mut *mut c_void) {
    reovim_ui_refresh();
}

fn excessive_errors(namespace: u32) {
    // SAFETY: Main-thread message scheduling with valid namespace name and format string.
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

pub(crate) use reovim_do_autocmd_uienter_all as do_autocmd_uienter_all;
pub(crate) use reovim_ui_busy_start as ui_busy_start;
pub(crate) use reovim_ui_busy_stop as ui_busy_stop;
pub(crate) use reovim_ui_cursor_shape as ui_cursor_shape;
pub(crate) use reovim_ui_flush as ui_flush;
pub(crate) use reovim_ui_mode_info_set as ui_mode_info_set;
pub(crate) use reovim_vim_beep as vim_beep;

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ui(width: i32, height: i32, override_cap: bool, exts: [bool; EXT_COUNT]) -> RemoteUi {
        RemoteUi {
            rgb: true,
            override_capabilities: override_cap,
            composed: false,
            extensions: exts,
            width,
            height,
            popup_lines: 0,
            popup_position: false,
            popup_row: 0.0,
            popup_col: 0.0,
            popup_height: 0.0,
            popup_width: 0.0,
            term_name: core::ptr::null_mut(),
            term_background: core::ptr::null_mut(),
            term_colors: 256,
            stdin_tty: true,
            stdout_tty: true,
            channel: 1,
        }
    }

    #[test]
    fn beep_rate_limiter_allows_three_per_window_and_resets() {
        let mut limiter = BeepRateLimiter::new();
        assert!(limiter.record_beep(1_000));
        assert!(limiter.record_beep(2_000));
        assert!(limiter.record_beep(3_000));
        assert!(!limiter.record_beep(4_000));
        // Still within 500ms window.
        assert!(!limiter.record_beep(1_000 + BEEP_WINDOW_NS));
        // Just past 500ms window -> resets.
        assert!(limiter.record_beep(1_000 + BEEP_WINDOW_NS + 1));
        assert!(limiter.record_beep(1_000 + BEEP_WINDOW_NS + 2));
    }

    #[test]
    fn uilog_coalescer_batches_repeats_and_flushes_on_change() {
        let mut log = UiLogCoalescer::new();
        let a = c"a".as_ptr().cast::<u8>();
        let b = c"b".as_ptr().cast::<u8>();
        assert_eq!(
            log.record(a),
            UiLogAction::Emit {
                repeated_prev: None,
                current: a
            }
        );
        assert_eq!(log.record(a), UiLogAction::Coalesced);
        assert_eq!(log.record(a), UiLogAction::Coalesced);
        assert_eq!(
            log.record(b),
            UiLogAction::Emit {
                repeated_prev: Some((a, 2)),
                current: b
            }
        );
        assert_eq!(
            log.record(a),
            UiLogAction::Emit {
                repeated_prev: None,
                current: a
            }
        );
    }

    #[test]
    fn ui_runtime_state_cursor_busy_mouse_and_mode_transitions() {
        let mut s = UiRuntimeState::new();
        assert!(!s.goto(DEFAULT_GRID_HANDLE, 0, 0));
        assert_eq!(s.take_pending_cursor(), None);

        assert!(s.goto(2, 5, 10));
        assert_eq!(s.take_pending_cursor(), Some((2, 5, 10)));
        assert_eq!(s.take_pending_cursor(), None);

        s.check_cursor_grid(1);
        assert_eq!(s.take_pending_cursor(), None);
        s.check_cursor_grid(2);
        assert_eq!(s.take_pending_cursor(), Some((2, 5, 10)));

        assert!(s.busy_start());
        assert!(!s.busy_start());
        assert!(!s.busy_stop());
        assert!(s.busy_stop());

        assert_eq!(s.sync_flush_busy(false), None);
        assert_eq!(s.sync_flush_busy(true), Some(true));
        assert_eq!(s.sync_flush_busy(true), None);
        assert_eq!(s.sync_flush_busy(false), Some(false));

        // Initial mouse state is unknown (`None`), so first sync always emits.
        assert_eq!(s.sync_mouse_event(), Some(false));
        assert_eq!(s.sync_mouse_event(), None);
        s.has_mouse = true;
        assert_eq!(s.sync_mouse_event(), Some(true));
        assert_eq!(s.sync_mouse_event(), None);

        assert!(s.set_mode(2));
        assert_eq!(s.take_flush_mode_change(false, true), None);
        assert_eq!(s.take_flush_mode_change(false, false), Some(2));
        assert_eq!(s.take_flush_mode_change(false, false), None);
        // Obscured forces mode index 3.
        assert_eq!(s.take_flush_mode_change(true, false), Some(3));
        assert_eq!(s.take_flush_mode_change(true, false), None);
        assert_eq!(s.take_flush_mode_change(false, false), Some(2));
    }

    #[test]
    fn mouse_option_and_state_mapping_match_neovim_rules() {
        assert!(mouse_option_matches(b"a", b'n', false));
        assert!(mouse_option_matches(b"a", b'i', false));
        assert!(!mouse_option_matches(b"a", b'r', false));
        assert!(mouse_option_matches(b"h", b'n', true));
        assert!(!mouse_option_matches(b"h", b'n', false));
        assert!(!mouse_option_matches(b"h", b'r', true));
        assert!(mouse_option_matches(b"nv", b'v', false));
        assert!(!mouse_option_matches(b"nv", b'c', false));

        assert_eq!(mouse_mode_for_state(0, true), b'v');
        assert_eq!(mouse_mode_for_state(0x3000, false), b'r');
        assert_eq!(mouse_mode_for_state(0x10, false), b'i');
        assert_eq!(mouse_mode_for_state(0x08, false), b'c');
        assert_eq!(mouse_mode_for_state(0x5000, false), b' ');
        assert_eq!(mouse_mode_for_state(0x01, false), b'n');
    }

    #[test]
    fn negotiate_ui_capabilities_and_pum_helpers() {
        let mut ext1 = [false; EXT_COUNT];
        ext1[0] = true;
        ext1[2] = true;
        let mut ext2 = [false; EXT_COUNT];
        ext2[0] = true;
        ext2[3] = true;

        let mut u1 = test_ui(120, 40, false, ext1);
        u1.popup_lines = 15;
        let mut u2 = test_ui(80, 50, false, ext2);
        u2.popup_lines = 10;
        u2.popup_position = true;
        u2.popup_width = 20.0;
        u2.popup_height = 8.0;
        u2.popup_row = 3.0;
        u2.popup_col = 4.0;

        let (w, h, exts) = negotiate_ui_dimensions_and_ext(&[&u1, &u2]);
        assert_eq!((w, h), (80, 40));
        assert!(exts[0]);
        assert!(!exts[2]);
        assert!(!exts[3]);

        // With override_capabilities, extensions are unioned (inclusive = true).
        u2.override_capabilities = true;
        let (_, _, exts_override) = negotiate_ui_dimensions_and_ext(&[&u1, &u2]);
        assert!(exts_override.iter().all(|&e| e));

        assert_eq!(pum_min_height(&[&u1, &u2]), 10);
        assert_eq!(pum_first_pos(&[&u1, &u2]), Some((20.0, 8.0, 3.0, 4.0)));
        assert_eq!(pum_min_height(&[]), 0);
        assert_eq!(pum_first_pos(&[&u1]), None);
    }

    #[test]
    fn ui_event_callback_registry_lifecycle_ext_aggregation_and_error_threshold() {
        let mut reg = UiEventCallbackRegistry::new();
        assert_eq!(reg.get_at(0), None);
        assert!(!reg.cb_ext(0));

        // Adding ext[4] (ext_messages) automatically implies ext[0] (ext_cmdline).
        assert_eq!(reg.add(10, 100, [false, false, false, false, true]), None);
        assert!(reg.cb_ext(4));
        assert!(reg.cb_ext(0));
        assert_eq!(reg.get_at(0), Some((10, 100)));

        // Replacing same namespace returns old Lua ref and updates capabilities.
        assert_eq!(
            reg.add(10, 101, [false, true, false, false, false]),
            Some(100)
        );
        assert!(!reg.cb_ext(4));
        assert!(!reg.cb_ext(0));
        assert!(reg.cb_ext(1));
        assert_eq!(reg.get_at(0), Some((10, 101)));

        // Error threshold: first 3 errors keep callback; 4th removes with excessive_errors = true.
        assert_eq!(reg.remove(10, true), RemoveCallbackOutcome::Kept);
        assert_eq!(reg.remove(10, true), RemoveCallbackOutcome::Kept);
        assert_eq!(reg.remove(10, true), RemoveCallbackOutcome::Kept);
        assert_eq!(
            reg.remove(10, true),
            RemoveCallbackOutcome::Removed {
                reference: 101,
                excessive_errors: true
            }
        );
        assert!(!reg.cb_ext(1));
        assert_eq!(reg.remove(10, false), RemoveCallbackOutcome::NotFound);

        // Drain returns all refs and clears cb_ext.
        reg.add(20, 200, [true, false, false, false, false]);
        reg.add(30, 300, [false, false, true, false, false]);
        assert_eq!(reg.drain_refs(), vec![200, 300]);
        assert!(!reg.cb_ext(0));
        assert!(!reg.cb_ext(2));
    }

    #[test]
    fn is_fast_ui_event_filters_msg_show_categories() {
        assert!(!is_fast_ui_event(b"grid_line", None));
        assert!(is_fast_ui_event(b"msg_show", None));
        assert!(is_fast_ui_event(b"msg_show", Some(b"emsg")));
        assert!(!is_fast_ui_event(b"msg_show", Some(b"echo")));
        assert!(!is_fast_ui_event(b"msg_show", Some(b"lua_error")));
        assert!(!is_fast_ui_event(b"msg_show", Some(b"shell_out")));
    }

    #[test]
    fn ui_runtime_state_attached_uis_preserves_order_on_attach_and_detach() {
        let mut state = UiRuntimeState::new();
        assert_eq!(state.attached_ui_at(0), None);

        let a = core::ptr::without_provenance_mut::<RemoteUi>(0x1000);
        let b = core::ptr::without_provenance_mut::<RemoteUi>(0x2000);
        let c = core::ptr::without_provenance_mut::<RemoteUi>(0x3000);

        assert_eq!(state.attach_ui(a), 1);
        assert_eq!(state.attach_ui(b), 2);
        assert_eq!(state.attach_ui(c), 3);
        assert_eq!(state.attached_ui_at(0), Some(a));
        assert_eq!(state.attached_ui_at(1), Some(b));
        assert_eq!(state.attached_ui_at(2), Some(c));
        assert_eq!(state.attached_ui_at(3), None);

        // Detaching middle element shifts trailing elements left without gaps.
        assert_eq!(state.detach_ui(b), Some(2));
        assert_eq!(state.attached_ui_at(0), Some(a));
        assert_eq!(state.attached_ui_at(1), Some(c));
        assert_eq!(state.attached_ui_at(2), None);
        assert_eq!(state.detach_ui(b), None);

        assert_eq!(state.detach_ui(a), Some(1));
        assert_eq!(state.detach_ui(c), Some(0));
        assert_eq!(state.attached_ui_at(0), None);
    }

    #[test]
    fn thread_local_ui_and_screen_ptrs_are_stable_and_non_null() {
        let ext1 = retired::ui_ext_ptr();
        let ext2 = retired::ui_ext_ptr();
        assert!(!ext1.is_null() && ext1 == ext2);

        let cnt1 = retired::ui_count_ptr();
        let cnt2 = retired::ui_count_ptr();
        assert!(!cnt1.is_null() && cnt1 == cnt2);

        let susp1 = crate::screen::retired::suspended_text_ptr();
        let susp2 = crate::screen::retired::suspended_text_ptr();
        assert!(!susp1.is_null() && susp1 == susp2);
    }
}
