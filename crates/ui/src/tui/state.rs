//! The terminal UI's state: one owned `Tui`, created by `start` and dropped by `free_all_mem`.
use super::{
    clipboard::Clipboard, output::OUTBUF_SIZE, render::events, style::CursorShape, tty::Tty,
};
use crate::{
    grid::tui::Grid,
    highlight::HlAttrs,
    input::tui::stream::TermInput,
    runtime_rs::uv::{signal::SignalId, timer::TimerId},
    terminfo::entries::TermCaps,
};
use core::{cell::Cell, ffi::c_void, mem::ManuallyDrop};
use std::{ffi::CString, fs::File};

pub(crate) struct Tui {
    pub(super) loop_: *mut c_void,
    pub(super) winch_signal: Option<SignalId>,
    pub(super) startup_delay_timer: Option<TimerId>,
    pub(super) input: TermInput,
    pub(super) tty: Tty,
    pub(super) clipboard: Clipboard,
    /// Highlight definitions by attribute id; id 0 is the default.
    pub(super) attrs: Vec<HlAttrs>,
    pub(super) clear_attrs: HlAttrs,
    pub(super) print_attr_id: i32,
    pub(super) default_attr: bool,
    pub(super) set_default_colors: bool,
    pub(super) url: i32,
    pub(super) urlbuf: Vec<u8>,
    pub(super) grid: Grid,
    pub(super) invalid_regions: Vec<events::Rect>,
    /// Rows whose last cell must wrap onto the next row when repainted.
    pub(super) pending_wraps: Vec<i32>,
    pub(super) pending_resize_events: i32,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) row: i32,
    pub(super) col: i32,
    pub(super) term: CString,
    pub(super) ti: TermCaps,
    pub(super) terminfo_found_in_db: bool,
    pub(super) screen_or_tmux: bool,
    pub(super) rgb: bool,
    pub(super) is_starting: bool,
    pub(super) stopped: bool,
    pub(super) can_change_scroll_region: bool,
    pub(super) can_set_lr_margin: bool,
    pub(super) can_scroll: bool,
    pub(super) can_erase_chars: bool,
    pub(super) immediate_wrap_after_last_column: bool,
    /// The grid cursor went to the start of the next row, the terminal's did not: it waits at the
    /// right edge and moves with the next character. See `final_column_wrap`.
    pub(super) wrap_deferred: bool,
    pub(super) bce: bool,
    pub(super) can_clear_attr: bool,
    pub(super) can_resize_screen: bool,
    pub(super) can_set_title: bool,
    pub(super) can_set_underline_color: bool,
    pub(super) has_left_and_right_margin_mode: bool,
    pub(super) has_sync_mode: bool,
    pub(super) is_invisible: bool,
    pub(super) want_invisible: bool,
    pub(super) busy: bool,
    pub(super) set_cursor_color_as_str: bool,
    pub(super) cursor_has_color: bool,
    pub(super) resize_events_enabled: bool,
    pub(super) title_enabled: bool,
    pub(super) mouse_enabled: bool,
    pub(super) mouse_enabled_save: bool,
    pub(super) mouse_move_enabled: bool,
    pub(super) sync_output: bool,
    pub(super) mode_grapheme_clusters: bool,
    pub(super) mode_resize_events: bool,
    pub(super) mode_theme_updates: bool,
    pub(super) showing_mode: i32,
    pub(super) cursor_shapes: [CursorShape; 18],
    pub(super) verbose: i64,
    /// While set, output goes to this file instead of the terminal.
    pub(super) screenshot: Option<File>,
    /// Sequences without a terminfo capability; empty when the terminal has none.
    pub(super) enable_focus_reporting: &'static [u8],
    pub(super) disable_focus_reporting: &'static [u8],
    pub(super) reset_scroll_region: &'static [u8],
    pub(super) enter_altfont_mode: &'static [u8],
    pub(super) bufpos: usize,
    pub(super) buf: Box<[u8]>,
}

impl Tui {
    pub(super) fn new(loop_: *mut c_void) -> Box<Self> {
        Box::new(Self {
            loop_,
            winch_signal: None,
            startup_delay_timer: None,
            input: TermInput::default(),
            tty: Tty::new(),
            clipboard: Clipboard::default(),
            attrs: vec![events::DEFAULT_HL_ATTRS],
            clear_attrs: HlAttrs {
                rgb_ae_attr: 0,
                cterm_ae_attr: 0,
                rgb_fg_color: 0,
                rgb_bg_color: 0,
                rgb_sp_color: 0,
                cterm_fg_color: 0,
                cterm_bg_color: 0,
                hl_blend: 0,
                url: 0,
            },
            print_attr_id: 0,
            default_attr: false,
            set_default_colors: false,
            url: -1,
            urlbuf: Vec::new(),
            grid: Grid::new(),
            invalid_regions: Vec::new(),
            pending_wraps: Vec::new(),
            pending_resize_events: 0,
            width: 0,
            height: 0,
            row: 0,
            col: 0,
            term: CString::default(),
            ti: TermCaps::new(),
            terminfo_found_in_db: false,
            screen_or_tmux: false,
            rgb: false,
            is_starting: true,
            stopped: false,
            can_change_scroll_region: false,
            can_set_lr_margin: false,
            can_scroll: false,
            can_erase_chars: false,
            immediate_wrap_after_last_column: false,
            wrap_deferred: false,
            bce: false,
            can_clear_attr: false,
            can_resize_screen: false,
            can_set_title: false,
            can_set_underline_color: false,
            has_left_and_right_margin_mode: false,
            has_sync_mode: false,
            is_invisible: false,
            want_invisible: false,
            busy: false,
            set_cursor_color_as_str: false,
            cursor_has_color: false,
            resize_events_enabled: false,
            title_enabled: false,
            mouse_enabled: false,
            mouse_enabled_save: false,
            mouse_move_enabled: false,
            sync_output: false,
            mode_grapheme_clusters: false,
            mode_resize_events: false,
            mode_theme_updates: false,
            showing_mode: 0,
            cursor_shapes: [CursorShape::default(); 18],
            verbose: 0,
            screenshot: None,
            enable_focus_reporting: b"",
            disable_focus_reporting: b"",
            reset_scroll_region: b"",
            enter_altfont_mode: b"",
            bufpos: 0,
            buf: vec![0; OUTBUF_SIZE].into_boxed_slice(),
        })
    }
}

std::thread_local! {
    /// The running TUI, except while a call borrows it. Thread exit does not drop it: libuv may
    /// still link to the handles inside.
    static ACTIVE: ManuallyDrop<Cell<Option<Box<Tui>>>> =
        const { ManuallyDrop::new(Cell::new(None)) };
}

/// Make `tui` the running TUI.
pub(super) fn activate(tui: Box<Tui>) {
    ACTIVE.with(|active| active.set(Some(tui)));
}

/// Take the running TUI back out.
pub(super) fn deactivate() -> Option<Box<Tui>> {
    ACTIVE.with(|active| active.take())
}

/// Run `f` on the running TUI. `None` when there is none, or when `f`'s caller already holds it.
///
/// Every libuv and input callback enters here, so no two calls ever hold the TUI at once.
pub(crate) fn with_active<R>(f: impl FnOnce(&mut Tui) -> R) -> Option<R> {
    let mut tui = deactivate()?;
    let result = f(&mut tui);
    activate(tui);
    Some(result)
}
