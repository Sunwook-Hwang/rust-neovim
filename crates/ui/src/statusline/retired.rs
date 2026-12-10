//! Retired `statusline.c` (REOVIM_RUST_CORE): its C entry points, thread-local state
//! (`did_show_ext_ruler`, busy flags, ruler column, reusable Vec-backed item builder),
//! and the `reovim_status_host` table.
#![allow(non_upper_case_globals)]
use super::{ClickDefinition, ClickRecord, HighlightRecord, StatusColumn, StatusItem};
use crate::{decoration::ApiArray, startup::globals_retired};
use core::{cell::Cell, ffi::c_void, ptr};

/// Reusable `Vec`-backed storage for statusline/tabline/statuscolumn formatting,
/// replacing the five raw `xmalloc`/`xrealloc` buffers of `ReovimBuilderState`.
pub(super) struct StatusBuilder {
    pub(super) capacity: usize,
    items: Vec<StatusItem>,
    groups: Vec<i32>,
    highlights: Vec<HighlightRecord>,
    clicks: Vec<ClickRecord>,
    separators: Vec<i32>,
    pub(super) current: i32,
}

impl StatusBuilder {
    const INITIAL_CAPACITY: usize = 20;

    const fn new() -> Self {
        Self {
            capacity: Self::INITIAL_CAPACITY,
            items: Vec::new(),
            groups: Vec::new(),
            highlights: Vec::new(),
            clicks: Vec::new(),
            separators: Vec::new(),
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
                start: ptr::null_mut(),
                command: ptr::null_mut(),
                minimum: 0,
                maximum: 0,
                kind: 0,
            },
        );
        self.groups.resize(cap, 0);
        self.highlights.resize(
            cap + 1,
            HighlightRecord {
                start: ptr::null_mut(),
                user_highlight: 0,
                item: 0,
            },
        );
        self.clicks.resize(
            cap + 1,
            ClickRecord {
                definition: ClickDefinition {
                    kind: 0,
                    tab: 0,
                    function: ptr::null_mut(),
                },
                start: ptr::null(),
            },
        );
        self.separators.resize(cap, 0);
    }

    #[inline(always)]
    pub(super) fn items_mut(&mut self) -> &mut [StatusItem] {
        &mut self.items
    }
    /// Disjoint views for post-processing `len` items from `start`: those items, and the
    /// separator, highlight and click record arrays (`len + 1` records, terminator included).
    pub(super) fn postprocess_views(
        &mut self,
        start: usize,
        len: usize,
    ) -> (
        &mut [StatusItem],
        &mut [i32],
        &mut [HighlightRecord],
        &mut [ClickRecord],
    ) {
        (
            &mut self.items[start..start + len],
            &mut self.separators[..len],
            &mut self.highlights[..len + 1],
            &mut self.clicks[..len + 1],
        )
    }
    #[inline(always)]
    pub(super) fn groups_mut(&mut self) -> &mut [i32] {
        &mut self.groups
    }
    #[inline(always)]
    pub(super) fn highlights_ptr(&mut self) -> *mut HighlightRecord {
        self.highlights.as_mut_ptr()
    }
    #[inline(always)]
    pub(super) fn clicks_ptr(&mut self) -> *mut ClickRecord {
        self.clicks.as_mut_ptr()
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
    static ACTIVE_BUILDER: Cell<*mut StatusBuilder> = const { Cell::new(ptr::null_mut()) };
}

/// Re-entrancy-safe RAII guard over the thread-local `StatusBuilder`.
/// Nested `nvim_eval_statusline()` calls inside `%{...}` / `%!...` receive a fresh
/// `Box<StatusBuilder>`, eliminating `&mut` aliasing UB while keeping returned
/// `highlights`/`clicks` pointers valid in `BUILDER_SLOT` after drop.
pub(super) struct StatusBuilderGuard {
    builder: Option<Box<StatusBuilder>>,
    prev_active: *mut StatusBuilder,
}

impl StatusBuilderGuard {
    pub(super) fn take() -> Self {
        let mut builder = BUILDER_SLOT
            .with(Cell::take)
            .unwrap_or_else(|| Box::new(StatusBuilder::new()));
        builder.ensure_initialized();
        let ptr: *mut StatusBuilder = &mut *builder;
        let prev_active = ACTIVE_BUILDER.with(|active| active.replace(ptr));
        Self {
            builder: Some(builder),
            prev_active,
        }
    }

    #[inline(always)]
    pub(super) fn get_mut(&mut self) -> &mut StatusBuilder {
        self.builder
            .as_deref_mut()
            .expect("StatusBuilderGuard holds an active builder")
    }

    #[inline(always)]
    pub(super) fn as_ptr(&mut self) -> *mut StatusBuilder {
        &mut **self.builder.as_mut().expect("status builder guard active")
    }
}

impl Drop for StatusBuilderGuard {
    fn drop(&mut self) {
        ACTIVE_BUILDER.with(|active| active.set(self.prev_active));
        if let Some(builder) = self.builder.take() {
            BUILDER_SLOT.with(|slot| slot.set(Some(builder)));
        }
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
pub(super) fn builder_ptr() -> *mut StatusBuilder {
    ACTIVE_BUILDER.with(Cell::get)
}

/// `STL_ALL`: every 'statusline' item flag, in the order of the C compound literal.
pub(super) static STL_ALL: [u8; 45] = *b"fFtcvVlLnkoObBrRhHyYwWmMqpPaNSCs{=<*#$TX@TX@\0";

/// `0 | 1 (UNIX) | 2 (BACKSLASH_IN_FILENAME) | 4 (MSWIN)`.
pub(super) const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
/// `(void)home_replace(buf, src, dst, size, one);`
pub(super) unsafe extern "C" fn reovim_status_home_replace(
    buf: *mut c_void,
    src: *const u8,
    dst: *mut u8,
    size: usize,
    one: bool,
) {
    // SAFETY: Caller passes valid buffer, NUL-terminated source path, and writable dst buffer.
    unsafe {
        crate::environment::home::home_replace_c(buf.cast_const(), src, dst, size, one);
    }
}
/// `HL_ATTR(group)`
pub(crate) fn reovim_status_global_attribute(group: i32) -> i32 {
    // SAFETY: `hl_attr_active` is initialized with `HLF_COUNT` slots and `group` is a valid HLF index.
    unsafe {
        *(*globals_retired::hl_attr_active
            .get()
            .cast_const()
            .cast::<*const i32>())
        .offset(group as isize)
    }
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
/// `local ? _(msg_loclist) : _(msg_qflist)`
pub(super) fn reovim_status_quickfix_name(local: bool) -> *mut u8 {
    // SAFETY: `msg_loclist` and `msg_qflist` are process-lifetime static C string pointers.
    unsafe {
        if local {
            *(&raw const globals_retired::msg_loclist).cast::<*mut u8>()
        } else {
            *(&raw const globals_retired::msg_qflist).cast::<*mut u8>()
        }
    }
}
/// `_(text)`
pub(super) fn reovim_status_translate_message(text: *const u8) -> *mut u8 {
    text.cast_mut()
}

// C entry points of the retired `statusline.c`, calling the Rust controllers directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `statusline.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{
  // SAFETY: Caller satisfies the retired `statusline.c` C ABI contract.
  unsafe{$body}
 }
}}
entry!("win_redr_status",win_redr_status,(wp:*mut c_void),super::reovim_win_redr_status(wp));
entry!("get_trans_bufname",get_trans_bufname,(buf:*mut c_void),super::reovim_get_trans_bufname(buf));
entry!("stl_connected",stl_connected,(wp:*mut c_void)->bool,super::reovim_stl_connected(wp));
entry!("stl_clear_click_defs",stl_clear_click_defs,(click_defs:*mut ClickDefinition,click_defs_size:usize),
    super::reovim_stl_clear_click_defs(click_defs,click_defs_size));
entry!("stl_alloc_click_defs",stl_alloc_click_defs,(cdp:*mut ClickDefinition,width:i32,size:*mut usize)->*mut ClickDefinition,
    super::reovim_stl_alloc_click_defs(cdp,width,size));
entry!("stl_fill_click_defs",stl_fill_click_defs,(click_defs:*mut ClickDefinition,click_recs:*mut ClickRecord,buf:*const u8,width:i32,tabline:bool),
    super::reovim_stl_fill_click_defs(click_defs,click_recs,buf,width,tabline));
entry!("win_redr_winbar",win_redr_winbar,(wp:*mut c_void),super::reovim_win_redr_winbar(wp));
entry!(
    "redraw_ruler",
    redraw_ruler,
    (),
    super::reovim_redraw_ruler()
);
entry!("fillchar_status",fillchar_status,(group:*mut i32,wp:*mut c_void)->u32,super::reovim_fillchar_status(group,wp));
entry!("redraw_custom_statusline",redraw_custom_statusline,(wp:*mut c_void),super::reovim_redraw_custom_statusline(wp));
entry!(
    "draw_tabline",
    draw_tabline,
    (),
    super::reovim_draw_tabline()
);
entry!("build_statuscol_str",build_statuscol_str,(wp:*mut c_void,lnum:i32,relnum:i32,buf:*mut u8,stcp:*mut StatusColumn)->i32,
    super::reovim_build_statuscol_str(wp,lnum,relnum,buf,stcp));
// `int build_stl_str_hl(win_T *wp, char *out, size_t outlen, char *fmt, OptIndex opt_idx,
//   int opt_scope, schar_T fillchar, int maxwidth, stl_hlrec_t **hltab, size_t *hltab_len,
//   StlClickRecord **tabtab, statuscol_T *stcp)`
entry!("build_stl_str_hl",build_stl_str_hl,(wp:*mut c_void,out:*mut u8,outlen:usize,fmt:*mut u8,opt_idx:i32,opt_scope:i32,
    fillchar:u32,maxwidth:i32,hltab:*mut *mut HighlightRecord,hltab_len:*mut usize,tabtab:*mut *mut ClickRecord,stcp:*mut StatusColumn)->i32,
    super::reovim_build_stl_str_hl(wp,out,outlen,fmt,opt_idx,opt_scope,fillchar,maxwidth,hltab,hltab_len,tabtab,stcp));
