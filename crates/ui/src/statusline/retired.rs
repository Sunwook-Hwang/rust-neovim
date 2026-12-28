//! Retired `statusline.c` (REOVIM_RUST_CORE): its C entry points, thread-local state
//! (`did_show_ext_ruler`, busy flags, ruler column, reusable Vec-backed item builder),
//! and the `reovim_status_host` table.
#![allow(non_upper_case_globals)]
use super::{ClickRecord, HighlightRecord, LineFormat, LineMarks, StatusColumn, StatusItem};
use crate::decoration::ApiArray;
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::click_table::ClickAction;
use reovim_state::typed_refs::LiveWindow;
use std::rc::Rc;

/// Reusable `Vec`-backed storage for statusline/tabline/statuscolumn formatting,
/// replacing the five raw `xmalloc`/`xrealloc` buffers of `ReovimBuilderState`.
pub(super) struct StatusBuilder {
    pub(super) capacity: usize,
    items: Vec<StatusItem>,
    groups: Vec<i32>,
    separators: Vec<usize>,
    /// The memory of the names of the buffer.
    pub(super) name: Option<Box<[u8; super::NAME_CAPACITY]>>,
    pub(super) current: i32,
}

impl StatusBuilder {
    const INITIAL_CAPACITY: usize = 20;

    const fn new() -> Self {
        Self {
            capacity: Self::INITIAL_CAPACITY,
            items: Vec::new(),
            groups: Vec::new(),
            separators: Vec::new(),
            name: None,
            current: 0,
        }
    }

    pub(super) fn ensure_initialized(&mut self) {
        if self.items.is_empty() {
            self.resize_buffers(self.capacity);
        }
    }

    pub(super) fn grow(&mut self) {
        self.capacity = self.capacity * 3 / 2;
        self.resize_buffers(self.capacity);
    }

    fn resize_buffers(&mut self, cap: usize) {
        self.items.resize(
            cap,
            StatusItem {
                start: 0,
                command: None,
                minimum: 0,
                maximum: 0,
                kind: 0,
            },
        );
        self.groups.resize(cap, 0);
    }

    #[inline(always)]
    pub(super) fn items_mut(&mut self) -> &mut [StatusItem] {
        &mut self.items
    }
    /// The first `count` items and the list that takes their separators.
    pub(super) fn items_and_separators(
        &mut self,
        count: usize,
    ) -> (&mut [StatusItem], &mut Vec<usize>) {
        (&mut self.items[..count], &mut self.separators)
    }
    #[inline(always)]
    pub(super) fn groups_mut(&mut self) -> &mut [i32] {
        &mut self.groups
    }
}

// Thread-local state previously held in file-scope `static mut` globals.
thread_local! {
    static DID_SHOW_EXT_RULER: Cell<bool> = const { Cell::new(false) };
    static STATUS_BUSY: Cell<bool> = const { Cell::new(false) };
    static WINBAR_BUSY: Cell<bool> = const { Cell::new(false) };
    static CUSTOM_STATUS_BUSY: Cell<bool> = const { Cell::new(false) };
    static RENDER_BUSY: Cell<bool> = const { Cell::new(false) };
    static RULER_COLUMN: Cell<i32> = const { Cell::new(-1) };
    static BUILDER_SLOT: Cell<Option<Box<StatusBuilder>>> = const { Cell::new(None) };
}

/// The builder of one line, taken out of its slot. A line that an expression in the format builds
/// (`nvim_eval_statusline()`) finds the slot empty and gets a builder of its own.
pub(super) struct StatusBuilderGuard(Option<Box<StatusBuilder>>);

impl StatusBuilderGuard {
    pub(super) fn take() -> Self {
        let mut builder = BUILDER_SLOT
            .with(Cell::take)
            .unwrap_or_else(|| Box::new(StatusBuilder::new()));
        builder.ensure_initialized();
        Self(Some(builder))
    }

    #[inline(always)]
    pub(super) fn get_mut(&mut self) -> &mut StatusBuilder {
        self.0
            .as_deref_mut()
            .expect("StatusBuilderGuard holds an active builder")
    }
}

impl Drop for StatusBuilderGuard {
    fn drop(&mut self) {
        BUILDER_SLOT.with(|slot| slot.set(self.0.take()));
    }
}

pub(super) fn did_show_ext_ruler() -> bool {
    DID_SHOW_EXT_RULER.with(Cell::get)
}
pub(super) fn set_did_show_ext_ruler(v: bool) {
    DID_SHOW_EXT_RULER.with(|c| c.set(v));
}
pub(super) fn status_busy() -> bool {
    STATUS_BUSY.with(Cell::get)
}
pub(super) fn set_status_busy(v: bool) {
    STATUS_BUSY.with(|c| c.set(v));
}
pub(super) fn winbar_busy() -> bool {
    WINBAR_BUSY.with(Cell::get)
}
pub(super) fn set_winbar_busy(v: bool) {
    WINBAR_BUSY.with(|c| c.set(v));
}
pub(super) fn custom_busy() -> bool {
    CUSTOM_STATUS_BUSY.with(Cell::get)
}
pub(super) fn set_custom_busy(v: bool) {
    CUSTOM_STATUS_BUSY.with(|c| c.set(v));
}
pub(super) fn render_busy() -> bool {
    RENDER_BUSY.with(Cell::get)
}
pub(super) fn set_render_busy(v: bool) {
    RENDER_BUSY.with(|c| c.set(v));
}
pub(super) fn ruler_column() -> i32 {
    RULER_COLUMN.with(Cell::get)
}
pub(super) fn set_ruler_column(v: i32) {
    RULER_COLUMN.with(|c| c.set(v));
}
/// `STL_ALL`: every 'statusline' item flag, in the order of the C compound literal.
pub(super) static STL_ALL: [u8; 45] = *b"fFtcvVlLnkoObBrRhHyYwWmMqpPaNSCs{=<*#$TX@TX@\0";

/// `0 | 1 (UNIX) | 2 (BACKSLASH_IN_FILENAME) | 4 (MSWIN)`.
pub(super) const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;

/// `HL_ATTR(group)`
pub(crate) fn reovim_status_global_attribute(group: i32) -> i32 {
    reovim_base::group_attributes::active().get(group)
}
/// `ui_call_tabline_update((Tabpage)tab, tabs, (Buffer)buffer, buffers);`
pub(super) fn reovim_status_tabline_event(
    tab: i64,
    tabs: ApiArray,
    buffer: i64,
    buffers: ApiArray,
) {
    crate::ui::retired::ui_call_tabline_update(tab as i32, tabs, buffer as i32, buffers);
}

/// `stl_hlrec_t`
#[repr(C)]
pub struct NativeHighlight {
    start: *mut u8,
    user_highlight: i32,
    item: i32,
}
/// `StlClickRecord`: an `StlClickDefinition` and where it starts.
#[repr(C)]
pub struct NativeClick {
    kind: i32,
    tab: i32,
    function: *const core::ffi::c_char,
    start: *const u8,
}
/// The records of the last line that a C caller built. It reads them until it builds the next one.
struct LentRecords {
    highlights: Vec<NativeHighlight>,
    clicks: Vec<NativeClick>,
    functions: Vec<Rc<CStr>>,
}
thread_local! {
    static LENT: Cell<LentRecords> = const {
        Cell::new(LentRecords { highlights: Vec::new(), clicks: Vec::new(), functions: Vec::new() })
    };
}
/// The records in the form of C, as addresses in the line at `out`, each list with a record behind it
/// that has no start.
fn lend_records(
    out: *mut u8,
    highlights: &[HighlightRecord],
    clicks: Vec<ClickRecord>,
) -> (*mut NativeHighlight, *mut NativeClick) {
    let mut lent = LENT.replace(LentRecords {
        highlights: Vec::new(),
        clicks: Vec::new(),
        functions: Vec::new(),
    });
    lent.highlights.clear();
    lent.highlights
        .extend(highlights.iter().map(|record| NativeHighlight {
            start: out.wrapping_add(record.start),
            user_highlight: record.user_highlight,
            item: record.item,
        }));
    lent.highlights.push(NativeHighlight {
        start: ptr::null_mut(),
        user_highlight: 0,
        item: 0,
    });
    lent.clicks.clear();
    lent.functions.clear();
    for record in clicks {
        let start = out.wrapping_add(record.start).cast_const();
        let (kind, tab, function) = match record.action {
            ClickAction::None => (0, 0, ptr::null()),
            ClickAction::SelectTab(tab) => (1, tab, ptr::null()),
            ClickAction::CloseTab(tab) => (2, tab, ptr::null()),
            ClickAction::Call { function, id } => {
                let name = function.as_ptr();
                lent.functions.push(function);
                (3, id, name)
            }
        };
        lent.clicks.push(NativeClick {
            kind,
            tab,
            function,
            start,
        });
    }
    lent.clicks.push(NativeClick {
        kind: 0,
        tab: 0,
        function: ptr::null(),
        start: ptr::null(),
    });
    let lists = (lent.highlights.as_mut_ptr(), lent.clicks.as_mut_ptr());
    LENT.set(lent);
    lists
}

// C entry points of the retired `statusline.c`, for plugins that call them.

/// # Safety
/// `buf` points to at least `NAME_CAPACITY` writable bytes, and `stcp` is null or a valid `StatusColumn`.
#[unsafe(export_name = "build_statuscol_str")]
pub unsafe extern "C" fn build_statuscol_str(
    wp: *mut c_void,
    lnum: i32,
    relnum: i32,
    buf: *mut u8,
    stcp: *mut StatusColumn,
) -> i32 {
    let Some(win) = LiveWindow::from_raw(wp) else {
        return 0;
    };
    // SAFETY: Caller guarantees `stcp` is null or writable `StatusColumn` and `buf` holds `NAME_CAPACITY` bytes.
    let (Some(column), out) = (unsafe { stcp.as_mut() }, unsafe {
        core::slice::from_raw_parts_mut(buf, super::NAME_CAPACITY)
    }) else {
        return 0;
    };
    let mut highlights = Vec::new();
    let width = super::build_statuscol_str(win, (lnum, relnum), out, &mut highlights, column);
    column.c_records = lend_records(buf, &highlights, Vec::new()).0 as usize;
    width
}

// `int build_stl_str_hl(win_T *wp, char *out, size_t outlen, char *fmt, OptIndex opt_idx,
//   int opt_scope, schar_T fillchar, int maxwidth, stl_hlrec_t **hltab, size_t *hltab_len,
//   StlClickRecord **tabtab, statuscol_T *stcp)`
/// # Safety
/// `out` has `outlen` writable bytes, `fmt` is a NUL-terminated C string, and non-null out-pointers are writable.
#[unsafe(export_name = "build_stl_str_hl")]
pub unsafe extern "C" fn build_stl_str_hl(
    wp: *mut c_void,
    out: *mut u8,
    outlen: usize,
    fmt: *mut u8,
    opt_idx: i32,
    opt_scope: i32,
    fillchar: u32,
    maxwidth: i32,
    hltab: *mut *mut NativeHighlight,
    hltab_len: *mut usize,
    tabtab: *mut *mut NativeClick,
    stcp: *mut StatusColumn,
) -> i32 {
    let Some(win) = LiveWindow::from_raw(wp) else {
        return 0;
    };
    // SAFETY: Caller supplies NUL-terminated `fmt`, writable `out[..outlen]`, and valid nullable out-pointers.
    let (format, out_buf, column) = unsafe {
        (
            CStr::from_ptr(fmt.cast()).to_owned(),
            core::slice::from_raw_parts_mut(out, outlen),
            stcp.as_mut(),
        )
    };
    let source = LineFormat {
        format: &format,
        option: opt_idx,
        scope: opt_scope,
        fill: fillchar,
        maximum: maxwidth,
    };
    let (mut highlights, mut clicks) = (Vec::new(), Vec::new());
    let marks = LineMarks {
        highlights: (!hltab.is_null()).then_some(&mut highlights),
        clicks: (!tabtab.is_null()).then_some(&mut clicks),
    };
    let width = super::build_line(win, out_buf, &source, marks, column);
    // SAFETY: Non-null `hltab_len`, `hltab`, `tabtab` are writable per C ABI contract.
    unsafe {
        if let Some(length) = hltab_len.as_mut() {
            *length = highlights.len();
        }
        if !hltab.is_null() || !tabtab.is_null() {
            let (highlights, clicks) = lend_records(out, &highlights, clicks);
            if let Some(table) = hltab.as_mut() {
                *table = highlights;
            }
            if let Some(table) = tabtab.as_mut() {
                *table = clicks;
            }
        }
    }
    width
}
