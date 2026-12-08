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

/// Ordered, deduplication-free list of active slots with shift-preserving removal.
struct OrderedClientSlots<T> {
    items: Vec<T>,
}

impl<T: Copy + PartialEq> OrderedClientSlots<T> {
    const fn new() -> Self {
        Self { items: Vec::new() }
    }

    fn attach(&mut self, item: T) -> usize {
        self.items.push(item);
        self.items.len()
    }

    fn detach(&mut self, item: T) -> Option<usize> {
        let index = self.items.iter().position(|existing| *existing == item)?;
        self.items.remove(index);
        Some(self.items.len())
    }

    fn len(&self) -> usize {
        self.items.len()
    }

    fn get(&self, index: usize) -> Option<T> {
        self.items.get(index).copied()
    }

    fn as_slice(&self) -> &[T] {
        &self.items
    }
}

/// Typed handle to a live main-thread `RemoteUi` attached via `reovim_ui_attach_impl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AttachedUi(core::ptr::NonNull<RemoteUi>);

impl AttachedUi {
    /// Wraps a live main-thread `RemoteUi` pointer at the attach FFI boundary.
    ///
    /// # Safety
    /// `ui` must point to a valid, aligned `RemoteUi` that stays alive on the main
    /// thread until `reovim_ui_detach_impl` removes it from `UiRuntimeState`.
    unsafe fn from_ffi(ui: *mut RemoteUi) -> Self {
        let Some(nn) = core::ptr::NonNull::new(ui) else {
            std::process::abort();
        };
        Self(nn)
    }

    #[inline]
    const fn as_ptr(self) -> *mut RemoteUi {
        self.0.as_ptr()
    }

    #[inline]
    fn as_ref(&self) -> &RemoteUi {
        // SAFETY: `AttachedUi` is constructed only for live main-thread `RemoteUi`
        // instances and removed before detachment/freeing.
        unsafe { self.0.as_ref() }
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
    ui_ext: [bool; EXT_COUNT],
    attached_uis: OrderedClientSlots<AttachedUi>,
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
            ui_ext: [false; EXT_COUNT],
            attached_uis: OrderedClientSlots::new(),
        }
    }

    fn set_extensions(&mut self, extensions: [bool; EXT_COUNT]) -> bool {
        core::mem::replace(&mut self.ui_ext, extensions)[4]
    }

    fn has_extension(&self, index: usize) -> bool {
        self.ui_ext.get(index).copied().unwrap_or(false)
    }

    fn attach_ui(&mut self, ui: AttachedUi) -> usize {
        self.attached_uis.attach(ui)
    }

    fn detach_ui(&mut self, ui: *mut RemoteUi) -> Option<(usize, [bool; EXT_COUNT])> {
        let nn = core::ptr::NonNull::new(ui)?;
        let attached = AttachedUi(nn);
        let extensions = attached.as_ref().extensions;
        let count = self.attached_uis.detach(attached)?;
        Some((count, extensions))
    }

    fn attached_count(&self) -> usize {
        self.attached_uis.len()
    }

    fn attached_ui_at(&self, index: usize) -> Option<*mut RemoteUi> {
        self.attached_uis.get(index).map(AttachedUi::as_ptr)
    }

    fn attached_ptrs(&self) -> Vec<*mut RemoteUi> {
        self.attached_uis
            .as_slice()
            .iter()
            .map(|ui| ui.as_ptr())
            .collect()
    }

    fn with_clients<R>(&self, f: impl FnOnce(&[&RemoteUi]) -> R) -> R {
        let refs: Vec<&RemoteUi> = self
            .attached_uis
            .as_slice()
            .iter()
            .map(AttachedUi::as_ref)
            .collect();
        f(&refs)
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
fn with_ui_clients<R>(f: impl FnOnce(&[&RemoteUi]) -> R) -> R {
    UI_STATE.with(|state| state.borrow().with_clients(f))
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

/// Pure Safe Rust combination of negotiated client extensions and callback extensions.
fn merge_ui_extensions(
    requested: [bool; EXT_COUNT],
    cb_ext: [bool; EXT_COUNT],
) -> [bool; EXT_COUNT] {
    core::array::from_fn(|i| requested[i] | cb_ext[i])
}

/// Pure Safe Rust check for whether any attached non-TTY client supports RGB color.
fn has_rgb_client(clients: &[&RemoteUi]) -> bool {
    clients
        .iter()
        .any(|ui| !(ui.stdin_tty || ui.stdout_tty) && ui.rgb)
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
const UI_EXT_NAMES: [&core::ffi::CStr; EXT_COUNT] = [
    c"ext_cmdline",
    c"ext_popupmenu",
    c"ext_tabline",
    c"ext_wildmenu",
    c"ext_messages",
    c"ext_linegrid",
    c"ext_multigrid",
    c"ext_hlstate",
    c"ext_termcolors",
    c"_debug_float",
];

const EMPTY_API_STRING: ApiString = ApiString {
    data: core::ptr::null_mut(),
    size: 0,
};

#[inline]
const fn api_string(s: &core::ffi::CStr) -> ApiString {
    ApiString {
        data: s.as_ptr().cast_mut().cast(),
        size: s.count_bytes(),
    }
}

pub(crate) fn attached_ui_at(index: usize) -> Option<*mut RemoteUi> {
    with_ui_state(|s| s.attached_ui_at(index))
}
fn boolean(value: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: crate::decoration::ApiData { boolean: value },
    }
}
pub fn override_ui() -> bool {
    with_ui_clients(|clients| clients.iter().any(|ui| ui.override_capabilities))
}
/// Reports whether an RGB-capable UI or `'termguicolors'` is attached.
pub fn reovim_ui_rgb_attached() -> bool {
    // SAFETY: Main-thread `p_tgc` option global is initialized.
    let tgc = unsafe {
        *crate::startup::globals_retired::p_tgc
            .get()
            .cast_const()
            .cast::<i32>()
    };
    tgc != 0 || with_ui_clients(has_rgb_client)
}
/// Reports whether a non-TTY (GUI) UI is attached.
pub fn reovim_ui_gui_attached() -> bool {
    with_ui_clients(|clients| clients.iter().any(|ui| !(ui.stdin_tty || ui.stdout_tty)))
}
/// Reports whether any attached UI overrides terminal capabilities.
pub use override_ui as reovim_ui_override;
pub fn refresh() {
    let (width, height, extensions) = with_ui_clients(negotiate_ui_dimensions_and_ext);
    with_ui_state(UiRuntimeState::reset_cursor_for_refresh);
    let cb_ext = with_ui_event_cbs(|reg| reg.cb_ext);
    let merged_ext = merge_ui_extensions(extensions, cb_ext);
    let had_messages = with_ui_state(|s| s.set_extensions(merged_ext));
    // SAFETY: Main-thread UI refresh accesses live `ui_client_channel_id`, `UI_EXT`,
    // options, message state, and `p_lz` while updating UI capabilities and screen size.
    unsafe {
        if *crate::startup::globals_retired::ui_client_channel_id
            .get()
            .cast_const()
            .cast::<u64>()
            != 0
        {
            std::process::abort();
        }
        *ui_hf::extensions().cast::<[bool; EXT_COUNT]>() = merged_ext;
        for (&name, &active) in UI_EXT_NAMES[..GLOBAL_COUNT]
            .iter()
            .zip(&merged_ext[..GLOBAL_COUNT])
        {
            retired::ui_call_option_set(api_string(name), boolean(active));
        }
        if had_messages != merged_ext[4] {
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
                for tab in crate::value::window::host::tabpages_iter() {
                    tab.write(
                        reovim_state::typed_refs::tab::CH_USED,
                        i64::from(had_messages),
                    );
                }
            }
            crate::message::reovim_msg_scroll_flush();
        }
        crate::message::reovim_msg_ui_refresh();
        if with_ui_state(|s| s.attached_count()) == 0 {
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
    }
    reovim_ui_mode_info_set();
    with_ui_state(|s| s.pending_mode_update = true);
    reovim_ui_cursor_shape();
    with_ui_state(|s| s.pending_has_mouse = None);
}
/// Refreshes UI dimensions, extensions, and screen state.
pub use refresh as reovim_ui_refresh;
/// Returns the minimum popupmenu height across attached UIs.
pub fn reovim_ui_pum_get_height() -> i32 {
    with_ui_clients(pum_min_height)
}
/// # Safety
/// Output pointers are writable; host points to native UI popup positions.
pub unsafe extern "C" fn reovim_ui_pum_get_pos(
    width: *mut f64,
    height: *mut f64,
    row: *mut f64,
    col: *mut f64,
) -> bool {
    let Some((w, h, r, c)) = with_ui_clients(pum_first_pos) else {
        return false;
    };
    // SAFETY: Caller guarantees `width`, `height`, `row`, and `col` are writable pointers.
    unsafe {
        *width = w;
        *height = h;
        *row = r;
        *col = c;
    }
    true
}
/// Pure Safe Rust classification of a `UIExtension` update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExtOptionAction {
    Invalid,
    RefreshGlobal,
    Remote {
        option_name: Option<&'static core::ffi::CStr>,
        reset_default_colors: bool,
    },
}

fn classify_ext_option(extension: usize, active: bool) -> ExtOptionAction {
    if extension < GLOBAL_COUNT {
        return ExtOptionAction::RefreshGlobal;
    }
    let Some(&name) = UI_EXT_NAMES.get(extension) else {
        return ExtOptionAction::Invalid;
    };
    let option_name = (name.to_bytes().first() != Some(&b'_') || active).then_some(name);
    ExtOptionAction::Remote {
        option_name,
        reset_default_colors: extension == 8,
    }
}

/// # Safety
/// `ui` must be a live `RemoteUi` pointer on the main editor thread.
unsafe fn set_extension(ui: *mut RemoteUi, extension: usize, active: bool) {
    match classify_ext_option(extension, active) {
        ExtOptionAction::Invalid => {}
        ExtOptionAction::RefreshGlobal => refresh(),
        ExtOptionAction::Remote {
            option_name,
            reset_default_colors,
        } => {
            if let Some(name) = option_name {
                // SAFETY: `ui` is a live `RemoteUi` pointer on the main editor thread.
                unsafe {
                    retired::remote_ui_option_set(ui.cast(), api_string(name), boolean(active));
                }
            }
            if reset_default_colors {
                default_colors();
            }
        }
    }
}
/// # Safety
/// UI is native-owned and extension is a valid UIExtension value.
pub unsafe extern "C" fn reovim_ui_set_ext_option(ui: *mut RemoteUi, extension: i32, active: bool) {
    let Ok(extension) = usize::try_from(extension) else {
        return;
    };
    // SAFETY: Caller passes a valid `RemoteUi` pointer and `UIExtension` index.
    unsafe {
        set_extension(ui, extension, active);
    }
}
/// Updates the pending UI cursor position on `grid`.
pub fn reovim_ui_grid_cursor_goto(grid: i32, row: i32, col: i32) {
    with_ui_state(|s| {
        s.goto(grid, row, col);
    });
}
fn mouse_has(mode: i32) -> bool {
    let is_help = crate::value::window::host::curbuf_live()
        .is_some_and(reovim_base::typed_refs::LiveBuffer::is_help);
    // SAFETY: Main-thread `p_mouse` is a valid NUL-terminated option string.
    let bytes = unsafe {
        let p_mouse = *crate::startup::globals_retired::p_mouse
            .get()
            .cast_const()
            .cast::<*mut u8>();
        core::ffi::CStr::from_ptr(p_mouse.cast()).to_bytes()
    };
    u8::try_from(mode).is_ok_and(|m| mouse_option_matches(bytes, m, is_help))
}
/// Reports whether `'mouse'` enables mouse support for `mode`.
pub fn reovim_ui_mouse_has(mode: i32) -> bool {
    mouse_has(mode)
}
/// Recomputes whether mouse support is active for the current editor mode.
pub fn reovim_ui_check_mouse() {
    with_ui_state(|s| s.has_mouse = false);
    // SAFETY: Main-thread `p_mouse`, `State`, and `VIsual_active` globals are initialized.
    let (empty, state, visual_active) = unsafe {
        (
            **crate::startup::globals_retired::p_mouse
                .get()
                .cast_const()
                .cast::<*mut u8>()
                == 0,
            *crate::startup::globals_retired::State
                .get()
                .cast_const()
                .cast::<i32>(),
            *crate::startup::globals_retired::VIsual_active
                .get()
                .cast_const()
                .cast::<bool>(),
        )
    };
    if empty {
        return;
    }
    let mode = mouse_mode_for_state(state, visual_active);
    if mouse_has(i32::from(mode)) {
        with_ui_state(|s| s.has_mouse = true);
    }
}
/// Updates the cursor shape mode index without re-checking conceal lines.
pub fn reovim_ui_cursor_shape_no_check_conceal() {
    if !reovim_base::editor_globals::full_screen() {
        return;
    }
    // SAFETY: `ui_hf::mode_idx` is safe to query on the main thread.
    let mode = unsafe { ui_hf::mode_idx() };
    with_ui_state(|s| {
        s.set_mode(mode);
    });
}
/// Reports whether the cursor in the current window is obscured by a floating window.
pub fn reovim_ui_cursor_is_behind_floatwin() -> bool {
    if !crate::compositor::reovim_ui_comp_should_draw() {
        return false;
    }
    let Some(win) = crate::value::window::host::curwin_live() else {
        return false;
    };
    let row = win.row()
        + win.read(reovim_state::typed_refs::win::ROW_OFFSET)
        + win.read(reovim_state::typed_refs::win::WROW);
    let wcol = win.read(reovim_state::typed_refs::win::WCOL);
    let col = win.col()
        + win.read(reovim_state::typed_refs::win::COL_OFFSET)
        + if win.read(reovim_state::typed_refs::win::RIGHTLEFT) != 0 {
            win.view_width() - wcol - 1
        } else {
            wcol
        };
    // SAFETY: Main-thread `State` global is initialized.
    let state = unsafe {
        *crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>()
    };
    if state & 8 != 0 {
        return false;
    }
    let grid = crate::compositor::reovim_ui_comp_get_grid_at_coord(row, col).cast();
    grid != win.field_ptr(reovim_state::typed_refs::win::GRID).cast()
        && grid
            != crate::startup::globals_retired::default_grid
                .get()
                .cast_const()
                .cast::<core::ffi::c_void>()
                .cast_mut()
}
/// # Safety
/// UI and host point to native clients; channel identifies that native UI.
pub unsafe extern "C" fn reovim_ui_attach_impl(ui: *mut RemoteUi, channel: u64) {
    if with_ui_state(|s| s.attached_count()) >= MAX_UI_COUNT {
        std::process::abort();
    }
    let cwd = os::cwd().ok();
    // SAFETY: `ui` is a live `RemoteUi` pointer on the main editor thread.
    unsafe {
        let attached = AttachedUi::from_ffi(ui);
        let ui_ext = attached.as_ref().extensions;
        if !ui_ext[6]
            && !ui_ext[9]
            && *crate::startup::globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>()
                == 0
        {
            crate::compositor::reovim_ui_comp_attach(attached.as_ptr());
        }
        *ui_hf::count() = with_ui_state(|s| s.attach_ui(attached));
        crate::options::reovim_ui_refresh_options();
        crate::storage::buffer::reovim_buffer_reset_title();
        if let Some(mut cwd) = cwd {
            retired::ui_call_chdir(ApiString {
                data: cwd.as_mut_ptr(),
                size: cwd.len(),
            });
        }
        for (i, &active) in ui_ext.iter().enumerate().skip(GLOBAL_COUNT) {
            set_extension(attached.as_ptr(), i, active);
        }
        let mut sent = false;
        if ui_ext[7] {
            sent = crate::highlight::core::abi::reovim_hlcore_highlight_use_hlstate();
        }
        if !sent {
            crate::highlight::core::abi::reovim_hlcore_ui_send_all_hls(attached.as_ptr().cast());
        }
        refresh();
        retired::do_autocmd_uienter(channel, true);
    }
}
/// # Safety
/// UI is an attached native client; host points to native client and compositor state.
pub unsafe extern "C" fn reovim_ui_detach_impl(ui: *mut RemoteUi, channel: u64) {
    if with_ui_state(|s| s.attached_count()) > MAX_UI_COUNT {
        std::process::abort();
    }
    let Some((new_count, ui_ext)) = with_ui_state(|s| s.detach_ui(ui)) else {
        std::process::abort();
    };
    // SAFETY: `ui` is a live attached `RemoteUi` pointer on the main editor thread.
    unsafe {
        *ui_hf::count() = new_count;
        if new_count != 0
            && !*crate::startup::globals_retired::exiting
                .get()
                .cast_const()
                .cast::<bool>()
        {
            reovim_ui_schedule_refresh();
        }
        if !ui_ext[6] && !ui_ext[9] {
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
    let mut ext_flags = [false; GLOBAL_COUNT];
    // SAFETY: Caller guarantees `extensions` points to `GLOBAL_COUNT` readable booleans.
    unsafe {
        ext_flags.copy_from_slice(core::slice::from_raw_parts(extensions, GLOBAL_COUNT));
    }
    let old_ref = with_ui_event_cbs(|reg| reg.add(namespace, reference, ext_flags));
    if let Some(old_ref) = old_ref {
        // SAFETY: Caller guarantees Lua runtime is live on the main thread.
        unsafe {
            crate::upcalls::reovim_lua_free_ref(old_ref);
        }
    }
    refresh();
}
/// # Safety
/// Host references the live callback registry and UI state.
pub use remove_callback as reovim_ui_remove_cb;
/// # Safety
/// Event and arguments follow the native event schema and remain live during dispatch.
pub unsafe extern "C" fn reovim_ui_call_event(name: *mut u8, args: ApiArray) {
    // SAFETY: `name` is a valid NUL-terminated C string and `args` matches the UI event schema.
    unsafe {
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let first_arg_kind = if name_bytes == b"msg_show" {
            // A message without a kind has a NULL string; strequal() matches no kind then.
            let first = (!args.items.is_null())
                .then(|| core::slice::from_raw_parts(args.items, args.size).first())
                .flatten();
            match first {
                Some(item) if !item.data.string.data.is_null() => {
                    Some(core::ffi::CStr::from_ptr(item.data.string.data.cast()).to_bytes())
                }
                _ => None,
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
            let result = crate::upcalls::reovim_lua_call_ref_ctx(
                fast,
                reference,
                name,
                args,
                1,
                core::ptr::null_mut(),
                &mut error,
            );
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
            let ptrs = with_ui_state(|s| s.attached_ptrs());
            for ui_ptr in &ptrs {
                crate::api::incoming::reovim_api_direct_remote_ui_event(
                    (*ui_ptr).cast(),
                    name,
                    args,
                );
            }
            if !ptrs.is_empty() {
                reovim_ui_log_cstr(c"event");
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
fn raw_line_flags(start: i32, invalid_row: bool, wrap: bool) -> i32 {
    i32::from(wrap) | if start == 0 && invalid_row { 2 } else { 0 }
}

fn row_cell_offset(offsets: &[usize], row: i32, start: i32) -> Option<usize> {
    let row_idx = usize::try_from(row).ok()?;
    offsets
        .get(row_idx)
        .map(|base| base.wrapping_add(start as usize))
}

fn sleep_ms_u64(ms: u64) {
    os::sleep_ms(ms.min(u64::from(u32::MAX)) as u32);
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
    let flags = raw_line_flags(start, invalid_row, wrap);
    may_set_colors();
    // SAFETY: `grid` is a live `ScreenGridPrefix` with valid row offsets and cell planes.
    unsafe {
        let grid_ref = &*grid.cast_const();
        debug_assert!(row >= 0 && row < grid_ref.rows);
        let rows = usize::try_from(grid_ref.rows).unwrap_or(0);
        let offsets = core::slice::from_raw_parts(grid_ref.line_offsets, rows);
        let Some(offset) = row_cell_offset(offsets, row, start) else {
            return;
        };
        retired::reovim_ui_raw_line(
            grid_ref.handle,
            row,
            start,
            end,
            clear,
            attribute,
            flags,
            grid_ref.chars.add(offset),
            grid_ref.attributes.add(offset),
        );
        let wd = *crate::startup::globals_retired::p_wd
            .get()
            .cast_const()
            .cast::<i64>();
        if wd != 0
            && (*crate::startup::globals_retired::rdb_flags
                .get()
                .cast_const()
                .cast::<u32>()
                & OPT_RDB_FLAG_LINE)
                != 0
        {
            retired::reovim_ui_cursor_event(grid_ref.handle, row, clear.min(grid_ref.cols - 1));
            retired::ui_call_flush();
            sleep_ms_u64(wd.unsigned_abs());
            with_ui_state(|s| s.pending_cursor_update = true);
        }
    }
}
/// Flushes pending UI state, cursor, mode, and message updates to attached UIs.
pub fn reovim_ui_flush() {
    if with_ui_state(|s| s.attached_count()) == 0 {
        return;
    }
    let trace_t0 = crate::key_trace::enter_stage();
    // SAFETY: Main-thread UI flush accesses live editor globals, windows, and UI dispatchers.
    unsafe {
        debug_assert_eq!(
            *crate::startup::globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>(),
            0
        );
        let win_busy = crate::value::window::host::curwin_live()
            .is_some_and(|w| w.is_floating() && w.is_hidden());
        let should_be_busy = (*crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>()
            & 8)
            == 0
            && win_busy;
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
            let style = crate::cursor::shape::reovim_mode_style_array(
                core::ptr::from_mut(&mut arena).cast(),
            );
            retired::ui_call_mode_info_set(
                **crate::startup::globals_retired::p_guicursor
                    .get()
                    .cast_const()
                    .cast::<*mut u8>()
                    != 0,
                style,
            );
            let memory =
                crate::allocation::reovim_arena_finish(core::ptr::from_mut(&mut arena).cast());
            crate::allocation::reovim_arena_mem_free(memory);
        }
        let obscured = reovim_ui_cursor_is_behind_floatwin();
        let starting = crate::value::window::host::starting_val() != 0;
        if let Some(index) = with_ui_state(|s| s.take_flush_mode_change(obscured, starting)) {
            let shape_table = &*crate::cursor::shape_retired::shape_table.get();
            let name = usize::try_from(index)
                .ok()
                .and_then(|idx| shape_table.get(idx))
                .map_or(core::ptr::null(), |entry| entry.full_name.cast_const());
            let name_str = if name.is_null() {
                EMPTY_API_STRING
            } else {
                api_string(core::ffi::CStr::from_ptr(name.cast()))
            };
            retired::ui_call_mode_change(name_str, index as i64);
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
        let wd = *crate::startup::globals_retired::p_wd
            .get()
            .cast_const()
            .cast::<i64>();
        if wd != 0
            && (*crate::startup::globals_retired::rdb_flags
                .get()
                .cast_const()
                .cast::<u32>()
                & OPT_RDB_FLAG_FLUSH)
                != 0
        {
            sleep_ms_u64(wd.unsigned_abs());
        }
    }
}

fn integer(value: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: crate::decoration::ApiData { integer: value },
    }
}
fn string_obj(string: ApiString) -> ApiObject {
    ApiObject {
        kind: 4,
        data: crate::decoration::ApiData { string },
    }
}
fn dict_obj(dict: ApiDict) -> ApiObject {
    ApiObject {
        kind: 6,
        data: crate::decoration::ApiData { dict },
    }
}
fn push_info(dict: &mut ApiDict, items: &mut [ApiPair], key: &core::ffi::CStr, value: ApiObject) {
    items[dict.size] = ApiPair {
        key: api_string(key),
        value,
    };
    dict.size += 1;
}

/// Pure Safe Rust snapshot of a `RemoteUi`'s exported capability fields.
#[derive(Clone, Copy)]
struct UiInfoSnapshot {
    width: i32,
    height: i32,
    rgb: bool,
    override_capabilities: bool,
    term_name: *mut u8,
    term_colors: i32,
    stdin_tty: bool,
    stdout_tty: bool,
    extensions: [bool; EXT_COUNT],
    channel: u64,
}

impl UiInfoSnapshot {
    fn from_ui(ui: &RemoteUi) -> Self {
        Self {
            width: ui.width,
            height: ui.height,
            rgb: ui.rgb,
            override_capabilities: ui.override_capabilities,
            term_name: ui.term_name,
            term_colors: ui.term_colors,
            stdin_tty: ui.stdin_tty,
            stdout_tty: ui.stdout_tty,
            extensions: ui.extensions,
            channel: ui.channel,
        }
    }
}

/// Pure Safe Rust encoder for a single attached UI's `nvim_list_uis()` dictionary.
fn populate_ui_info_dict(
    ui: &UiInfoSnapshot,
    term_name: ApiString,
    info: &mut ApiDict,
    items: &mut [ApiPair],
) {
    push_info(info, items, c"width", integer(i64::from(ui.width)));
    push_info(info, items, c"height", integer(i64::from(ui.height)));
    push_info(info, items, c"rgb", boolean(ui.rgb));
    push_info(info, items, c"override", boolean(ui.override_capabilities));
    push_info(info, items, c"term_name", string_obj(term_name));
    push_info(info, items, c"term_background", string_obj(api_string(c"")));
    push_info(
        info,
        items,
        c"term_colors",
        integer(i64::from(ui.term_colors)),
    );
    push_info(info, items, c"stdin_tty", boolean(ui.stdin_tty));
    push_info(info, items, c"stdout_tty", boolean(ui.stdout_tty));
    for (j, &key) in UI_EXT_NAMES.iter().enumerate() {
        if key.to_bytes().first() != Some(&b'_') || ui.extensions[j] {
            push_info(info, items, key, boolean(ui.extensions[j]));
        }
    }
    push_info(info, items, c"chan", integer(ui.channel as i64));
}

/// # Safety
/// Arena is native-owned and outlives the returned UI dictionaries.
pub unsafe extern "C" fn reovim_ui_array(arena: *mut Arena) -> ApiArray {
    let snapshots: Vec<UiInfoSnapshot> = with_ui_clients(|clients| {
        clients
            .iter()
            .map(|ui| UiInfoSnapshot::from_ui(ui))
            .collect()
    });
    // SAFETY: `arena` is a valid arena and each `term_name` pointer comes from a live `RemoteUi`.
    unsafe {
        let mut all =
            crate::api::incoming::reovim_api_direct_arena_array(arena.cast(), snapshots.len());
        if snapshots.is_empty() {
            return all;
        }
        let all_items = if all.capacity == 0 || all.items.is_null() {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(all.items, all.capacity)
        };
        for (slot, snapshot) in all_items.iter_mut().zip(&snapshots) {
            let mut info =
                crate::api::incoming::reovim_api_direct_arena_dict(arena.cast(), 10 + EXT_COUNT);
            let items = if info.capacity == 0 || info.items.is_null() {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(info.items, info.capacity)
            };
            let term_name = if snapshot.term_name.is_null() {
                EMPTY_API_STRING
            } else {
                api_string(core::ffi::CStr::from_ptr(snapshot.term_name.cast()))
            };
            populate_ui_info_dict(snapshot, term_name, &mut info, items);
            *slot = dict_obj(info);
            all.size += 1;
        }
        all
    }
}

/// Triggers the editor beep or visual bell according to `'belloff'` and `'visualbell'`.
pub fn reovim_vim_beep(value: u32) {
    reovim_base::editor_globals::set_called_vim_beep(true);
    // SAFETY: Main-thread beep reads initialized editor option globals and dispatches UI bell events.
    unsafe {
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
            let now = os::hrtime_ns();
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
    if handle == 1 {
        crate::screen::reovim_screen_resize(width, height);
        return;
    }
    let Some(win) = crate::value::window::host::windows_live_iter()
        .find(|w| w.read(reovim_state::typed_refs::win::GRID_HANDLE) == handle)
    else {
        // SAFETY: `error` is a valid `ApiError` pointer supplied by the C API caller.
        unsafe {
            crate::api::incoming::reovim_api_indirect_reovim_ui_invalid_grid(error, handle as i64);
        }
        return;
    };
    if win.is_floating() {
        if width != win.width() || height != win.height() {
            // SAFETY: `win` is a live mutable `win_T` on the main editor thread.
            unsafe {
                let mut win_mut = win.raw().as_live_mut();
                win_mut.write(reovim_state::typed_refs::win::CONFIG_WIDTH, width.max(1));
                win_mut.write(reovim_state::typed_refs::win::CONFIG_HEIGHT, height.max(1));
                crate::value::window::configure_float_copy(
                    win.as_ptr(),
                    win.field_ptr(reovim_state::typed_refs::win::CONFIG).cast(),
                );
            }
        }
    } else {
        // SAFETY: `win` is a live mutable `win_T` on the main editor thread.
        unsafe {
            let mut win_mut = win.raw().as_live_mut();
            win_mut.write(reovim_state::typed_refs::win::HEIGHT_REQUEST, height.max(0));
            win_mut.write(reovim_state::typed_refs::win::WIDTH_REQUEST, width.max(0));
            crate::value::window::reovim_win_set_inner_size(win.as_ptr(), true);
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
    if crate::value::window::host::starting_val() == 0 {
        may_set_colors();
    }
}

pub fn reovim_do_autocmd_uienter_all() {
    let channels: Vec<u64> =
        with_ui_clients(|clients| clients.iter().map(|ui| ui.channel).collect());
    for channel in channels {
        // SAFETY: Main-thread editor runtime is live for dispatching UIEnter autocmds.
        unsafe { retired::do_autocmd_uienter(channel, true) };
    }
}

/// # Safety
/// `callback` must be a valid heap-allocated `EventCallback` pointer.
pub unsafe fn reovim_free_ui_event_callback(callback: *mut EventCallback) {
    // SAFETY: Caller passes a valid `EventCallback` pointer owned by the UI callback registry.
    unsafe {
        crate::upcalls::reovim_lua_free_ref((*callback).reference);
        crate::allocation::reovim_xfree(callback.cast());
    }
}

pub fn reovim_ui_active() -> usize {
    with_ui_state(|s| s.attached_count())
}

pub fn reovim_ui_can_attach_more() -> bool {
    with_ui_state(|s| s.attached_count()) < MAX_UI_COUNT
}

pub fn reovim_ui_has(extension: i32) -> bool {
    usize::try_from(extension)
        .ok()
        .is_some_and(|idx| with_ui_state(|s| s.has_extension(idx)))
}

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
pub fn reovim_ui_cursor_shape() {
    reovim_ui_cursor_shape_no_check_conceal();
    crate::screen::reovim_conceal_check_cursor_line();
}
pub fn reovim_ui_busy_start() {
    if with_ui_state(UiRuntimeState::busy_start) {
        retired::ui_call_busy_start();
    }
}
pub fn reovim_ui_busy_stop() {
    if with_ui_state(UiRuntimeState::busy_stop) {
        retired::ui_call_busy_stop();
    }
}
pub fn reovim_ui_default_colors_set() {
    default_colors();
}
pub fn reovim_ui_may_set_default_colors() {
    may_set_colors();
}
/// Marks cursor mode info as needing an update on the next flush.
pub fn reovim_ui_mode_info_set() {
    with_ui_state(|s| s.pending_mode_info_update = true);
}
pub fn reovim_ui_init() {
    // SAFETY: Main-thread `default_grid` and `message::host::view()` globals are initialized.
    unsafe {
        let grid_ptr = crate::startup::globals_retired::default_grid
            .get()
            .cast::<core::ffi::c_void>();
        (*grid_ptr.cast::<crate::compositor::Grid>()).handle = 1;
        (*crate::message::host::view()).target = grid_ptr.cast();
    }
    crate::compositor::reovim_ui_comp_init();
}
pub fn reovim_ui_refresh_event(_args: *mut *mut c_void) {
    reovim_ui_refresh();
}
pub fn reovim_ui_schedule_refresh() {
    // SAFETY: `reovim_ui_refresh_callback` matches the event-loop callback signature.
    unsafe {
        retired::reovim_ui_enqueue_refresh(reovim_ui_refresh_callback, core::ptr::null_mut());
    }
}
const fn cstr_value(s: *const u8) -> crate::value::Value {
    crate::value::Value {
        kind: 2,
        lock: 0,
        data: crate::value::Payload {
            string: s.cast_mut(),
        },
    }
}

const fn sentinel_value() -> crate::value::Value {
    crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }
}

fn ui_namespace_name(namespace: u32) -> *const u8 {
    // SAFETY: Main-thread lookup of a UI callback namespace name.
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_ui_namespace_name(namespace) }
}

/// # Safety
/// `name` and `text` must be valid NUL-terminated C strings.
pub unsafe fn reovim_ui_attach_error(namespace: u32, name: *const u8, text: *const u8) {
    let ns = ui_namespace_name(namespace);
    let mut args = [
        cstr_value(name),
        cstr_value(ns),
        cstr_value(text),
        sentinel_value(),
    ];
    // SAFETY: Caller supplies valid NUL-terminated `name` and `text` on the main editor thread.
    unsafe {
        retired::reovim_ui_callback_log(name, ns, text);
        crate::message::schedule_typed(
            c"Error in \"%s\" UI event handler (ns=%s):\n%s"
                .as_ptr()
                .cast(),
            args.as_mut_ptr(),
            true,
        );
    }
}
/// # Safety
/// Event argv[0] contains the live host enqueued by the matching scheduler.
pub unsafe extern "C" fn reovim_ui_refresh_callback(_args: *mut *mut c_void) {
    reovim_ui_refresh();
}

fn excessive_errors(namespace: u32) {
    let ns = ui_namespace_name(namespace);
    let mut args = [cstr_value(ns), sentinel_value()];
    // SAFETY: Main-thread message scheduling with valid namespace name and format string.
    unsafe {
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

        let mut exts = [false; EXT_COUNT];
        exts[4] = true;
        assert!(!s.has_extension(4));
        assert!(!s.set_extensions(exts));
        assert!(s.has_extension(4));
        assert!(!s.has_extension(EXT_COUNT));
        assert!(s.set_extensions([false; EXT_COUNT]));
        assert!(!s.has_extension(4));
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
    fn ordered_client_slots_preserves_order_on_attach_and_detach() {
        let mut slots = OrderedClientSlots::new();
        assert_eq!(slots.get(0), None);
        assert_eq!(slots.len(), 0);

        assert_eq!(slots.attach(10usize), 1);
        assert_eq!(slots.attach(20), 2);
        assert_eq!(slots.attach(30), 3);
        assert_eq!(slots.as_slice(), &[10, 20, 30]);
        assert_eq!(slots.get(0), Some(10));
        assert_eq!(slots.get(1), Some(20));
        assert_eq!(slots.get(2), Some(30));
        assert_eq!(slots.get(3), None);

        // Detaching middle element shifts trailing elements left without gaps.
        assert_eq!(slots.detach(20), Some(2));
        assert_eq!(slots.as_slice(), &[10, 30]);
        assert_eq!(slots.get(0), Some(10));
        assert_eq!(slots.get(1), Some(30));
        assert_eq!(slots.get(2), None);
        assert_eq!(slots.detach(20), None);

        assert_eq!(slots.detach(10), Some(1));
        assert_eq!(slots.detach(30), Some(0));
        assert_eq!(slots.get(0), None);
    }

    #[test]
    fn safe_ui_helpers_merge_extensions_rgb_classify_and_line_offsets() {
        let mut req = [false; EXT_COUNT];
        req[0] = true;
        let mut cb = [false; EXT_COUNT];
        cb[4] = true;
        let merged = merge_ui_extensions(req, cb);
        assert!(merged[0]);
        assert!(!merged[1]);
        assert!(merged[4]);

        let mut tty_rgb = test_ui(80, 24, false, [false; EXT_COUNT]);
        tty_rgb.rgb = true;
        assert!(!has_rgb_client(&[&tty_rgb]));
        let mut gui_no_rgb = test_ui(80, 24, false, [false; EXT_COUNT]);
        gui_no_rgb.stdin_tty = false;
        gui_no_rgb.rgb = false;
        assert!(!has_rgb_client(&[&gui_no_rgb]));
        let mut gui_rgb = test_ui(80, 24, false, [false; EXT_COUNT]);
        gui_rgb.stdin_tty = false;
        gui_rgb.stdout_tty = false;
        gui_rgb.rgb = true;
        assert!(has_rgb_client(&[&tty_rgb, &gui_no_rgb, &gui_rgb]));

        assert_eq!(classify_ext_option(0, true), ExtOptionAction::RefreshGlobal);
        assert_eq!(
            classify_ext_option(EXT_COUNT, true),
            ExtOptionAction::Invalid
        );
        assert_eq!(
            classify_ext_option(8, true),
            ExtOptionAction::Remote {
                option_name: Some(c"ext_termcolors"),
                reset_default_colors: true,
            }
        );
        assert_eq!(
            classify_ext_option(9, false),
            ExtOptionAction::Remote {
                option_name: None,
                reset_default_colors: false,
            }
        );
        assert_eq!(
            classify_ext_option(9, true),
            ExtOptionAction::Remote {
                option_name: Some(c"_debug_float"),
                reset_default_colors: false,
            }
        );

        assert_eq!(raw_line_flags(0, false, false), 0);
        assert_eq!(raw_line_flags(0, false, true), 1);
        assert_eq!(raw_line_flags(0, true, false), 2);
        assert_eq!(raw_line_flags(2, true, true), 1);

        let offsets = [0usize, 80, 160];
        assert_eq!(row_cell_offset(&offsets, 0, 5), Some(5));
        assert_eq!(row_cell_offset(&offsets, 2, 12), Some(172));
        assert_eq!(row_cell_offset(&offsets, -1, 0), None);
        assert_eq!(row_cell_offset(&offsets, 3, 0), None);
    }

    #[test]
    fn populate_ui_info_dict_encodes_capabilities_and_omits_inactive_debug_float() {
        let mut exts = [false; EXT_COUNT];
        exts[5] = true;
        let mut ui = test_ui(100, 40, true, exts);
        ui.channel = 7;
        ui.term_colors = 256;
        let snapshot = UiInfoSnapshot::from_ui(&ui);

        let empty_pair = ApiPair {
            key: EMPTY_API_STRING,
            value: boolean(false),
        };
        let mut pairs = [empty_pair; 10 + EXT_COUNT];
        let mut dict = ApiDict {
            size: 0,
            capacity: pairs.len(),
            items: core::ptr::null_mut(),
        };
        populate_ui_info_dict(&snapshot, EMPTY_API_STRING, &mut dict, &mut pairs);
        // 10 scalar fields + 9 public extensions (`_debug_float` omitted when false) = 19 entries.
        assert_eq!(dict.size, 19);

        let mut exts_with_debug = exts;
        exts_with_debug[9] = true;
        let snapshot_debug = UiInfoSnapshot::from_ui(&test_ui(100, 40, false, exts_with_debug));
        let mut dict_debug = ApiDict {
            size: 0,
            capacity: pairs.len(),
            items: core::ptr::null_mut(),
        };
        populate_ui_info_dict(
            &snapshot_debug,
            EMPTY_API_STRING,
            &mut dict_debug,
            &mut pairs,
        );
        assert_eq!(dict_debug.size, 20);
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
