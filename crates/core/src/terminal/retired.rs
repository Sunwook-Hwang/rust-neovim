//! Direct C entry points, private `Terminal` layout, and host structs for retired `terminal.c`.
use super::{
    Terminal, Transport,
    cells::{self, Cells},
    keys::Mouse,
    main_loop,
    mode::{self, Layout as ModeLayout},
    owner::{self, Owner},
    refresh::{self, Pos, Rect, Refresh},
    reovim_option_host,
    requests::{self, Properties, Requests},
    shape_table, vterm_state_set_penattr, vterm_state_set_termprop,
};
use crate::{
    decoration::ApiString,
    event::{multiqueue::Queue, runtime as event_runtime},
    format::output::Builder,
    garray::array_host,
    maps::{self, Set},
    options::option_variable,
    value::window::reovim_window_host,
};
use core::{
    ffi::c_void,
    mem::{MaybeUninit, offset_of, size_of},
    ptr,
};
use std::sync::OnceLock;

const TEXTBUF_SIZE: usize = 0x1fff;
const POINTER_KIND: u32 = (size_of::<*mut c_void>() == 8) as u32;

const UPD_NOT_VALID: i32 = 40;
const UPD_VALID: i32 = 10;
const UPD_SOME_VALID: i32 = 35;
const MSCR_UP: i32 = 1;
const MSCR_DOWN: i32 = 0;
const MSCR_LEFT: i32 = -1;
const MSCR_RIGHT: i32 = -2;
const K_OPT_BO_FLAG_TERM: u32 = 262_144;
const K_OPT_BUFTYPE: i32 = 29;
const K_OPT_SCROLLBACK: i32 = 244;
const OPT_LOCAL: i32 = 2;
const K_OPT_VAL_TYPE_STRING: i32 = 2;
const K_OPT_CULOPT_FLAG_NUMBER: u8 = 4;
const SB_MAX: i64 = 1_000_000;
const TERM_ATTRS_MAX: i32 = 1024;
const K_MARK_ADJUST_TERM: i32 = 2;
const K_EXTMARK_UNDO: i32 = 1;
const EVENT_TERMREQUEST: i32 = 122;
const EVENT_TERMOPEN: i32 = 121;
const EVENT_TERMCLOSE: i32 = 118;
const EVENT_TERMENTER: i32 = 119;
const EVENT_TERMLEAVE: i32 = 120;
const EVENT_TEXTCHANGEDT: i32 = 127;
const VV_TERMREQUEST: i32 = 10;
const AUGROUP_ALL: i32 = -3;
const VTERM_SELECTION_PRIMARY: i32 = 2;
const VTERM_DAMAGE_SCROLL: i32 = 3;
const SHAPE_IDX_TERM: usize = 17;
const SHAPE_BLOCK: i32 = 0;
const SHAPE_HOR: i32 = 1;
const SHAPE_VER: i32 = 2;
const SHAPE_CURSOR: i32 = 2;
const DOBUF_WIPE: i32 = 4;
const DOBUF_FIRST: i32 = 1;
const FORWARD: i32 = 1;
const ML_EMPTY: i32 = 1;
const K_PASTE_START: i32 = -21328;
const K_EVENT: i32 = -26365;
const K_COMMAND: i32 = -26877;
const K_LUA: i32 = -26621;
const K_IGNORE: i32 = -13821;
const K_NOP: i32 = -25085;
const VTERM_ATTR_URI: i32 = 13;
const VTERM_VALUETYPE_INT: i32 = 2;
const VTERM_PROP_TITLE: i32 = 4;

const WI_WIN_OFF: usize = 0;
const WI_MARK_LNUM_OFF: usize = 8;
const WI_OPTSET_OFF: usize = 48;
const WI_OPT_OFF: usize = 56;
const WO_CUC_OFF: usize = 232;
const WO_CUL_OFF: usize = 236;
const WO_CULOPT_OFF: usize = 240;
const WO_SISO_OFF: usize = 344;
const WO_SO_OFF: usize = 352;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct TerminalOptions {
    data: *mut c_void,
    width: u16,
    height: u16,
    read_pause_cb: *mut c_void,
    write_cb: *mut c_void,
    resize_cb: *mut c_void,
    resume_cb: *mut c_void,
    close_cb: *mut c_void,
    force_crlf: bool,
}

#[repr(C)]
struct TermCursor {
    row: i32,
    col: i32,
    shape: i32,
    visible: bool,
    blink: bool,
}

#[repr(C)]
struct TermPending {
    resize: bool,
    cursor: bool,
    send: *mut Builder,
    events: *mut Queue,
}

#[repr(C)]
struct TermData {
    opts: TerminalOptions,
    vt: *mut c_void,
    vts: *mut c_void,
    textbuf: [u8; TEXTBUF_SIZE],
    sb_buffer: *mut *mut c_void,
    sb_current: usize,
    sb_size: usize,
    sb_pending: i32,
    sb_deleted: usize,
    old_sb_deleted: usize,
    old_height: i32,
    title: *mut u8,
    title_len: usize,
    title_size: usize,
    buf_handle: i32,
    in_altscreen: bool,
    suspended: bool,
    closed: bool,
    destroy: bool,
    forward_mouse: bool,
    invalid_start: i32,
    invalid_end: i32,
    cursor: TermCursor,
    pending: TermPending,
    streamed_paste: bool,
    theme_updates: bool,
    synchronized_output: bool,
    sync_flush_pending: bool,
    color_set: [bool; 16],
    selection_buffer: *mut u8,
    selection: Builder,
    termrequest_buffer: Builder,
    termrequest_terminator: i32,
    refcount: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct VTermStringFragment {
    str_: *const u8,
    bits: u32,
    terminator: i32,
}

impl VTermStringFragment {
    fn len(self) -> usize {
        (self.bits & 0x3fff_ffff) as usize
    }
    fn initial(self) -> bool {
        (self.bits >> 30) & 1 != 0
    }
    fn final_(self) -> bool {
        (self.bits >> 31) & 1 != 0
    }
}

#[repr(C)]
pub(super) union VTermValue {
    number: i32,
    string: VTermStringFragment,
}

#[repr(C)]
struct VTermScreenCallbacks {
    damage: Option<unsafe extern "C" fn(Rect, Terminal) -> i32>,
    moverect: Option<unsafe extern "C" fn(Rect, Rect, Terminal) -> i32>,
    movecursor: Option<unsafe extern "C" fn(Pos, Pos, i32, Terminal) -> i32>,
    settermprop: Option<unsafe extern "C" fn(i32, *mut VTermValue, Terminal) -> i32>,
    bell: Option<unsafe extern "C" fn(Terminal) -> i32>,
    resize: Option<unsafe extern "C" fn(i32, i32, Terminal) -> i32>,
    theme: Option<unsafe extern "C" fn(*mut bool, Terminal) -> i32>,
    sb_pushline: Option<unsafe extern "C" fn(i32, *const cells::Cell, Terminal) -> i32>,
    sb_popline: Option<unsafe extern "C" fn(i32, *mut cells::Cell, Terminal) -> i32>,
    sb_clear: Option<unsafe extern "C" fn(Terminal) -> i32>,
}

#[repr(C)]
struct VTermSelectionCallbacks {
    set: Option<unsafe extern "C" fn(i32, VTermStringFragment, Terminal) -> i32>,
    query: Option<unsafe extern "C" fn(i32, Terminal) -> i32>,
}

#[repr(C)]
struct VTermStateFallbacks {
    control: *const c_void,
    csi: *const c_void,
    osc: Option<unsafe extern "C" fn(i32, VTermStringFragment, Terminal) -> i32>,
    dcs: Option<unsafe extern "C" fn(*const u8, usize, VTermStringFragment, Terminal) -> i32>,
    apc: Option<unsafe extern "C" fn(VTermStringFragment, Terminal) -> i32>,
    pm: *const c_void,
    sos: *const c_void,
}

unsafe extern "C-unwind" fn getcmdkeycmd_wrap(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { super::getcmdkeycmd(c, cookie, indent, do_concat) }
}

static mut INVALIDATED_TERMINALS: MaybeUninit<Set> = MaybeUninit::zeroed();
static mut REFRESH_TIMER: [u64; 32] = [0; 32];
static mut REFRESH_PENDING: bool = false;

unsafe extern "C" fn term_settermprop_cb(prop: i32, val: *mut VTermValue, data: Terminal) -> i32 {
    unsafe {
        if prop == VTERM_PROP_TITLE {
            let frag = (*val).string;
            requests::reovim_term_settermprop(
                prop,
                0,
                frag.str_,
                frag.len(),
                frag.initial(),
                frag.final_(),
                data,
            )
        } else {
            requests::reovim_term_settermprop(
                prop,
                (*val).number,
                ptr::null(),
                0,
                false,
                false,
                data,
            )
        }
    }
}

unsafe extern "C" fn term_selection_set_cb(
    mask: i32,
    frag: VTermStringFragment,
    user: Terminal,
) -> i32 {
    unsafe {
        requests::reovim_term_selection_set(
            mask,
            frag.str_,
            frag.len(),
            frag.initial(),
            frag.final_(),
            user,
        )
    }
}

unsafe extern "C" fn on_osc_cb(command: i32, frag: VTermStringFragment, user: Terminal) -> i32 {
    unsafe {
        requests::reovim_terminal_on_osc(
            command,
            frag.str_,
            frag.len(),
            frag.initial(),
            frag.final_(),
            frag.terminator,
            user,
        )
    }
}

unsafe extern "C" fn on_dcs_cb(
    command: *const u8,
    commandlen: usize,
    frag: VTermStringFragment,
    user: Terminal,
) -> i32 {
    unsafe {
        requests::reovim_terminal_on_dcs(
            command,
            commandlen,
            frag.str_,
            frag.len(),
            frag.initial(),
            frag.final_(),
            frag.terminator,
            user,
        )
    }
}

unsafe extern "C" fn on_apc_cb(frag: VTermStringFragment, user: Terminal) -> i32 {
    unsafe {
        requests::reovim_terminal_on_apc(
            frag.str_,
            frag.len(),
            frag.initial(),
            frag.final_(),
            frag.terminator,
            user,
        )
    }
}

static mut VTERM_SCREEN_CALLBACKS: VTermScreenCallbacks = VTermScreenCallbacks {
    damage: Some(refresh::reovim_term_damage),
    moverect: Some(refresh::reovim_term_moverect),
    movecursor: Some(refresh::reovim_term_movecursor),
    settermprop: Some(term_settermprop_cb),
    bell: Some(super::reovim_term_bell),
    resize: None,
    theme: Some(super::reovim_term_theme),
    sb_pushline: Some(cells::reovim_term_sb_push),
    sb_popline: Some(cells::reovim_term_sb_pop),
    sb_clear: Some(cells::reovim_term_sb_clear),
};

static mut VTERM_SELECTION_CALLBACKS: VTermSelectionCallbacks = VTermSelectionCallbacks {
    set: Some(term_selection_set_cb),
    query: None,
};

static mut VTERM_FALLBACKS: VTermStateFallbacks = VTermStateFallbacks {
    control: ptr::null(),
    csi: ptr::null(),
    osc: Some(on_osc_cb),
    dcs: Some(on_dcs_cb),
    apc: Some(on_apc_cb),
    pm: ptr::null(),
    sos: ptr::null(),
};

unsafe extern "C" fn screen_attrs(a: *const MaybeUninit<u32>) -> u32 {
    unsafe {
        let bits = (*a).assume_init();
        let bold = bits & 1;
        let underline = (bits >> 1) & 3;
        let italic = (bits >> 3) & 1;
        let blink = (bits >> 4) & 1;
        let reverse = (bits >> 5) & 1;
        let conceal = (bits >> 6) & 1;
        let strike = (bits >> 7) & 1;
        let dim = (bits >> 18) & 1;
        let overline = (bits >> 19) & 1;
        bold | (dim << 1)
            | (blink << 2)
            | (conceal << 3)
            | (overline << 4)
            | (italic << 5)
            | (reverse << 6)
            | (strike << 7)
            | (underline << 8)
    }
}

unsafe extern "C" fn set_uri(state: Terminal, attr: i32) {
    unsafe {
        let mut val = VTermValue { number: attr };
        vterm_state_set_penattr(state, VTERM_ATTR_URI, VTERM_VALUETYPE_INT, &raw mut val);
    }
}

unsafe extern "C" fn set_prop_int(state: Terminal, prop: i32, num: i32) {
    unsafe {
        let mut val = VTermValue { number: num };
        vterm_state_set_termprop(state, prop, &raw mut val);
    }
}

unsafe extern "C" fn run_command_key() {
    unsafe {
        crate::command::commandline::do_cmdline(
            ptr::null_mut(),
            Some(getcmdkeycmd_wrap),
            ptr::null_mut(),
            0,
        );
    }
}

unsafe extern "C" fn set_put_ptr(
    set: *mut c_void,
    key: Terminal,
    slot: *mut *mut Terminal,
) -> bool {
    unsafe {
        maps::reovim_set_put(
            set.cast(),
            (&raw const key).cast(),
            size_of::<Terminal>(),
            POINTER_KIND,
            slot.cast(),
            array_host(),
        )
    }
}

unsafe impl Send for Transport {}
unsafe impl Sync for Transport {}
unsafe impl Send for Mouse {}
unsafe impl Sync for Mouse {}
unsafe impl Send for Cells {}
unsafe impl Sync for Cells {}
unsafe impl Send for Requests {}
unsafe impl Sync for Requests {}
unsafe impl Send for Properties {}
unsafe impl Sync for Properties {}
unsafe impl Send for Refresh {}
unsafe impl Sync for Refresh {}
unsafe impl Send for Owner {}
unsafe impl Sync for Owner {}
unsafe impl Send for ModeLayout {}
unsafe impl Sync for ModeLayout {}

static TRANSPORT: OnceLock<Transport> = OnceLock::new();
static MOUSE: OnceLock<Mouse> = OnceLock::new();
static CELLS: OnceLock<Cells> = OnceLock::new();
static REQUESTS: Requests = Requests {
    buffer: offset_of!(TermData, termrequest_buffer),
    terminator: offset_of!(TermData, termrequest_terminator),
    pending: offset_of!(TermData, sb_pending),
    events: offset_of!(TermData, pending) + offset_of!(TermPending, events),
    cursor_row: offset_of!(TermData, cursor) + offset_of!(TermCursor, row),
    cursor_col: offset_of!(TermData, cursor) + offset_of!(TermCursor, col),
    deleted: offset_of!(TermData, sb_deleted),
    refcount: offset_of!(TermData, refcount),
    destroy: offset_of!(TermData, destroy),
    close: offset_of!(TermData, opts) + offset_of!(TerminalOptions, close_cb),
    selection: offset_of!(TermData, selection),
    event: EVENT_TERMREQUEST,
    vvar: VV_TERMREQUEST,
    group: AUGROUP_ALL,
    primary: VTERM_SELECTION_PRIMARY,
    set_uri,
};
static PROPERTIES: OnceLock<Properties> = OnceLock::new();
static REFRESH: OnceLock<Refresh> = OnceLock::new();
static OWNER: OnceLock<Owner> = OnceLock::new();
static MODE: OnceLock<ModeLayout> = OnceLock::new();

pub(super) fn transport() -> &'static Transport {
    TRANSPORT.get_or_init(|| unsafe {
        let ev = event_runtime::native_host();
        Transport {
            vt: offset_of!(TermData, vt),
            vts: offset_of!(TermData, vts),
            closed: offset_of!(TermData, closed),
            suspended: offset_of!(TermData, suspended),
            buf_handle: offset_of!(TermData, buf_handle),
            pending_send: offset_of!(TermData, pending) + offset_of!(TermPending, send),
            stream: offset_of!(TermData, streamed_paste),
            theme: offset_of!(TermData, theme_updates),
            crlf: offset_of!(TermData, opts) + offset_of!(TerminalOptions, force_crlf),
            sync_pending: offset_of!(TermData, sync_flush_pending),
            start: offset_of!(TermData, invalid_start),
            end: offset_of!(TermData, invalid_end),
            write_cb: offset_of!(TermData, opts) + offset_of!(TerminalOptions, write_cb),
            data: offset_of!(TermData, opts) + offset_of!(TerminalOptions, data),
            buf_term: reovim_window_host.buf_terminal,
            events: (&raw mut main_loop).byte_add(ev.loop_events).cast(),
            refresh: refresh::reovim_terminal_refresh_terminal,
            bell: K_OPT_BO_FLAG_TERM,
        }
    })
}

pub(super) fn mouse() -> &'static Mouse {
    MOUSE.get_or_init(|| unsafe {
        Mouse {
            buffer: reovim_window_host.win_buffer,
            height: reovim_window_host.win_height,
            width: reovim_window_host.win_width,
            winbar: reovim_window_host.win_bar_height,
            redraw: reovim_window_host.win_redr_status,
            forward: offset_of!(TermData, forward_mouse),
            invalid: UPD_NOT_VALID,
            scroll_up: MSCR_UP,
            scroll_down: MSCR_DOWN,
            scroll_left: MSCR_LEFT,
            scroll_right: MSCR_RIGHT,
            invalidate: refresh::reovim_terminal_invalidate_terminal,
        }
    })
}

pub(super) fn cells() -> &'static Cells {
    CELLS.get_or_init(|| unsafe {
        let cur = *reovim_window_host.current_buf;
        let scbk_ptr = option_variable(&reovim_option_host, K_OPT_SCROLLBACK, OPT_LOCAL);
        let opt = (scbk_ptr as usize).wrapping_sub(cur as usize);
        Cells {
            rows: offset_of!(TermData, sb_buffer),
            current: offset_of!(TermData, sb_current),
            capacity: offset_of!(TermData, sb_size),
            pending: offset_of!(TermData, sb_pending),
            deleted: offset_of!(TermData, sb_deleted),
            old_deleted: offset_of!(TermData, old_sb_deleted),
            old_height: offset_of!(TermData, old_height),
            altscreen: offset_of!(TermData, in_altscreen),
            sync: offset_of!(TermData, synchronized_output),
            text: offset_of!(TermData, textbuf),
            colors: offset_of!(TermData, color_set),
            opt,
            lines: reovim_window_host.buf_lines,
            pause: offset_of!(TermData, opts) + offset_of!(TerminalOptions, read_pause_cb),
            invalid_set: (&raw mut INVALIDATED_TERMINALS).cast(),
            insert: set_put_ptr,
            invalidate: refresh::reovim_terminal_invalidate_terminal,
            max_scrollback: SB_MAX,
            max_attrs: TERM_ATTRS_MAX,
            mark_term: K_MARK_ADJUST_TERM,
            ext_undo: K_EXTMARK_UNDO,
            attrs: screen_attrs,
            highlight: [
                2, 512, 32768, 65536, 131072, 4, 1, 128, 8, 24, 16, 4096, 2048,
            ],
        }
    })
}

pub(super) fn requests() -> &'static Requests {
    &REQUESTS
}

pub(super) fn properties() -> &'static Properties {
    PROPERTIES.get_or_init(|| unsafe {
        Properties {
            alt: offset_of!(TermData, in_altscreen),
            visible: offset_of!(TermData, cursor) + offset_of!(TermCursor, visible),
            forward: offset_of!(TermData, forward_mouse),
            blink: offset_of!(TermData, cursor) + offset_of!(TermCursor, blink),
            shape: offset_of!(TermData, cursor) + offset_of!(TermCursor, shape),
            pending: offset_of!(TermData, pending) + offset_of!(TermPending, cursor),
            theme: offset_of!(TermData, theme_updates),
            sync: offset_of!(TermData, synchronized_output),
            title: offset_of!(TermData, title),
            len: offset_of!(TermData, title_len),
            capacity: offset_of!(TermData, title_size),
            locked: reovim_window_host.buffer_locked,
            vars: reovim_window_host.buffer_vars,
            invalidate: refresh::reovim_terminal_invalidate_terminal,
        }
    })
}

pub(super) fn refresh_host() -> &'static Refresh {
    REFRESH.get_or_init(|| unsafe {
        let ev = event_runtime::native_host();
        let timer_ptr: Terminal = (&raw mut REFRESH_TIMER).cast();
        Refresh {
            row: offset_of!(TermData, cursor) + offset_of!(TermCursor, row),
            col: offset_of!(TermData, cursor) + offset_of!(TermCursor, col),
            visible: offset_of!(TermData, cursor) + offset_of!(TermCursor, visible),
            blink: offset_of!(TermData, cursor) + offset_of!(TermCursor, blink),
            shape: offset_of!(TermData, cursor) + offset_of!(TermCursor, shape),
            want_cursor: offset_of!(TermData, pending) + offset_of!(TermPending, cursor),
            resize: offset_of!(TermData, pending) + offset_of!(TermPending, resize),
            resize_cb: offset_of!(TermData, opts) + offset_of!(TerminalOptions, resize_cb),
            sync: offset_of!(TermData, synchronized_output),
            events: offset_of!(TermData, pending) + offset_of!(TermPending, events),
            buf_lines: reovim_window_host.buf_lines,
            buf_last: reovim_window_host.buffer_last_cursor,
            buf_win_count: reovim_window_host.buffer_infos_size,
            buf_win_items: reovim_window_host.buffer_infos_items,
            info_line: WI_MARK_LNUM_OFF,
            tp_first: reovim_window_host.tab_first,
            tp_next: reovim_window_host.tab_next,
            win_next: reovim_window_host.win_next,
            win_buf: reovim_window_host.win_buffer,
            view_height: reovim_window_host.win_view_height,
            view_width: reovim_window_host.win_view_width,
            leftcol: reovim_window_host.win_leftcol,
            topline: reovim_window_host.win_topline,
            cursor: reovim_window_host.win_cursor,
            win_rl: reovim_option_host.rightleft_window,
            timer: timer_ptr,
            timer_events: timer_ptr.byte_add(ev.time_events).cast(),
            main_loop: (&raw mut main_loop).cast(),
            waiting: &raw mut REFRESH_PENDING,
            dirty: (&raw mut INVALIDATED_TERMINALS).cast(),
            shape_entry: (&raw mut shape_table)
                .cast::<crate::cursor::shape::Entry>()
                .add(SHAPE_IDX_TERM),
            block: SHAPE_BLOCK,
            hor: SHAPE_HOR,
            ver: SHAPE_VER,
        }
    })
}

pub(super) fn owner() -> &'static Owner {
    OWNER.get_or_init(|| unsafe {
        Owner {
            size: size_of::<TermData>(),
            opts: offset_of!(TermData, opts),
            opts_size: size_of::<TerminalOptions>(),
            handle: reovim_window_host.buf_number,
            buf_vars: reovim_window_host.buffer_vars,
            buf_flags: reovim_window_host.buffer_mlflags,
            buf_lines: reovim_window_host.buf_lines,
            locked: reovim_window_host.buffer_locked,
            ffname: reovim_window_host.buffer_full_name,
            old_height: offset_of!(TermData, old_height),
            sb: offset_of!(TermData, sb_buffer),
            current_rows: offset_of!(TermData, sb_current),
            title: offset_of!(TermData, title),
            selection_buf: offset_of!(TermData, selection_buffer),
            selection: offset_of!(TermData, selection),
            request: offset_of!(TermData, termrequest_buffer),
            pending: offset_of!(TermData, pending) + offset_of!(TermPending, events),
            refcount: offset_of!(TermData, refcount),
            destroy: offset_of!(TermData, destroy),
            close: offset_of!(TermData, opts) + offset_of!(TerminalOptions, close_cb),
            cursor_row: offset_of!(TermData, cursor) + offset_of!(TermCursor, row),
            colors: offset_of!(TermData, color_set),
            win_buf: reovim_window_host.win_buffer,
            win_next: reovim_window_host.win_next,
            status: reovim_window_host.win_redr_status,
            cursor: reovim_window_host.win_cursor,
            scb: reovim_window_host.win_scrollbind,
            crb: reovim_window_host.win_cursorbind,
            screen_cbs: (&raw mut VTERM_SCREEN_CALLBACKS).cast(),
            fallback: (&raw mut VTERM_FALLBACKS).cast(),
            select_cbs: (&raw mut VTERM_SELECTION_CALLBACKS).cast(),
            shape: (&raw mut shape_table)
                .cast::<crate::cursor::shape::Entry>()
                .add(SHAPE_IDX_TERM),
            dirty: (&raw mut INVALIDATED_TERMINALS).cast(),
            kind: POINTER_KIND,
            opt_idx: K_OPT_BUFTYPE,
            local: OPT_LOCAL,
            string_kind: K_OPT_VAL_TYPE_STRING,
            empty: ML_EMPTY,
            damage: VTERM_DAMAGE_SCROLL,
            block: SHAPE_BLOCK,
            hor: SHAPE_HOR,
            ver: SHAPE_VER,
            open: EVENT_TERMOPEN,
            close_event: EVENT_TERMCLOSE,
            group: AUGROUP_ALL,
            set_prop: set_prop_int,
        }
    })
}

pub(super) fn mode_host() -> &'static ModeLayout {
    MODE.get_or_init(|| unsafe {
        ModeLayout {
            win_handle: reovim_window_host.win_handle,
            win_buf: reovim_window_host.win_buffer,
            onebuf: reovim_window_host.win_onebuf_options,
            win_flags: reovim_option_host.window_cursorline_flags,
            cul: WO_CUL_OFF,
            culopt: WO_CULOPT_OFF,
            cuc: WO_CUC_OFF,
            so: WO_SO_OFF,
            siso: WO_SISO_OFF,
            buf_handle: reovim_window_host.buf_number,
            info_count: reovim_window_host.buffer_infos_size,
            info_items: reovim_window_host.buffer_infos_items,
            info_win: WI_WIN_OFF,
            info_valid: WI_OPTSET_OFF,
            info_opt: WI_OPT_OFF,
            tick: reovim_window_host.buffer_tick_value,
            last_i: reovim_window_host.buffer_last_insert_tick,
            last: reovim_window_host.buffer_last_tick,
            refcount: offset_of!(TermData, refcount),
            destroy: offset_of!(TermData, destroy),
            close: offset_of!(TermData, opts) + offset_of!(TerminalOptions, close_cb),
            resume: offset_of!(TermData, opts) + offset_of!(TerminalOptions, resume_cb),
            want_cursor: offset_of!(TermData, pending) + offset_of!(TermPending, cursor),
            number: K_OPT_CULOPT_FLAG_NUMBER,
            valid: UPD_VALID,
            some_valid: UPD_SOME_VALID,
            shape: SHAPE_CURSOR,
            enter: EVENT_TERMENTER,
            leave: EVENT_TERMLEAVE,
            text: EVENT_TEXTCHANGEDT,
            wipe: DOBUF_WIPE,
            first: DOBUF_FIRST,
            forward: FORWARD,
            paste: K_PASTE_START,
            event: K_EVENT,
            command: K_COMMAND,
            lua: K_LUA,
            ignore: K_IGNORE,
            nop: K_NOP,
            run_cmd: run_command_key,
        }
    })
}

#[unsafe(export_name = "on_scrollback_option_changed")]
pub unsafe extern "C" fn c_on_scrollback_option_changed(term: Terminal) {
    unsafe { cells::reovim_terminal_on_scrollback_option_changed(term) }
}

#[unsafe(export_name = "terminal_alloc")]
pub unsafe extern "C" fn c_terminal_alloc(buf: Terminal, opts: TerminalOptions) -> Terminal {
    unsafe {
        owner::reovim_terminal_alloc(
            buf,
            (&raw const opts).cast_mut().cast(),
            opts.width,
            opts.height,
        )
    }
}

#[unsafe(export_name = "terminal_buf")]
pub unsafe extern "C" fn c_terminal_buf(term: Terminal) -> i32 {
    unsafe { super::reovim_terminal_buf(term) }
}

#[unsafe(export_name = "terminal_check_refresh")]
pub unsafe extern "C" fn c_terminal_check_refresh() {
    unsafe { refresh::reovim_terminal_check_refresh() }
}

#[unsafe(export_name = "terminal_check_size")]
pub unsafe extern "C" fn c_terminal_check_size(term: Terminal) {
    unsafe { refresh::reovim_terminal_check_size(term) }
}

#[unsafe(export_name = "terminal_close")]
pub unsafe extern "C" fn c_terminal_close(termpp: *mut Terminal, status: i32) {
    unsafe {
        let mut save = [0u64; 48];
        #[cfg(feature = "exitfree")]
        let free_all = super::entered_free_all_mem;
        #[cfg(not(feature = "exitfree"))]
        let free_all = false;
        owner::reovim_terminal_close(termpp, status, save.as_mut_ptr().cast(), free_all);
    }
}

#[unsafe(export_name = "terminal_destroy")]
pub unsafe extern "C" fn c_terminal_destroy(termpp: *mut Terminal) {
    unsafe { owner::reovim_terminal_destroy(termpp) }
}

#[unsafe(export_name = "terminal_enter")]
pub unsafe extern "C" fn c_terminal_enter() -> bool {
    unsafe { mode::reovim_terminal_enter() }
}

#[unsafe(export_name = "terminal_get_line_attributes")]
pub unsafe extern "C" fn c_terminal_get_line_attributes(
    term: Terminal,
    wp: Terminal,
    linenr: i32,
    term_attrs: *mut i32,
) {
    unsafe { cells::reovim_terminal_get_line_attributes(term, wp, linenr, term_attrs) }
}

#[unsafe(export_name = "terminal_init")]
pub unsafe extern "C" fn c_terminal_init() {
    unsafe { refresh::reovim_terminal_init() }
}

#[unsafe(export_name = "terminal_notify_theme")]
pub unsafe extern "C" fn c_terminal_notify_theme(term: Terminal, dark: bool) {
    unsafe { super::reovim_terminal_notify_theme(term, dark) }
}

#[unsafe(export_name = "terminal_open")]
pub unsafe extern "C" fn c_terminal_open(termpp: *mut Terminal, buf: Terminal) {
    unsafe {
        let mut aco = [0u64; 16];
        owner::reovim_terminal_open(termpp, buf, aco.as_mut_ptr().cast());
    }
}

#[unsafe(export_name = "terminal_paste")]
pub unsafe extern "C" fn c_terminal_paste(count: i32, y_array: *const ApiString, y_size: usize) {
    unsafe { super::reovim_terminal_paste(count, y_array, y_size) }
}

#[unsafe(export_name = "terminal_receive")]
pub unsafe extern "C" fn c_terminal_receive(term: Terminal, data: *const u8, len: usize) {
    unsafe { super::reovim_terminal_receive(term, data, len) }
}

#[unsafe(export_name = "terminal_running")]
pub unsafe extern "C" fn c_terminal_running(term: Terminal) -> bool {
    unsafe { super::reovim_terminal_running(term) }
}

#[unsafe(export_name = "terminal_set_state")]
pub unsafe extern "C" fn c_terminal_set_state(term: Terminal, suspended: bool) {
    unsafe { refresh::reovim_terminal_set_state(term, suspended) }
}

#[unsafe(export_name = "terminal_set_streamed_paste")]
pub unsafe extern "C" fn c_terminal_set_streamed_paste(term: Terminal, streamed: bool) {
    unsafe { super::reovim_terminal_set_streamed_paste(term, streamed) }
}

#[unsafe(export_name = "terminal_suspended")]
pub unsafe extern "C" fn c_terminal_suspended(term: Terminal) -> bool {
    unsafe { super::reovim_terminal_suspended(term) }
}

#[unsafe(export_name = "terminal_teardown")]
pub unsafe extern "C" fn c_terminal_teardown() {
    unsafe { refresh::reovim_terminal_teardown() }
}
