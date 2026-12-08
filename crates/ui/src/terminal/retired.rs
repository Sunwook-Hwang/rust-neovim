//! Direct C entry points, private `Terminal` layout, and host structs for retired `terminal.c`.
#![allow(dead_code)]
use super::{
    MAIN_LOOP, Terminal, Transport,
    cells::{self, Cells},
    emulator::Emulator,
    keys::Mouse,
    mode::Layout as ModeLayout,
    owner::{self, Owner},
    refresh::{self, Refresh},
    requests::{Properties, Requests},
    shape_table,
};
use crate::{
    event::{multiqueue::Queue, runtime as event_runtime},
    format::output::Builder,
    maps::{self, Set},
    options::option_variable,
};
use core::{
    ffi::c_void,
    mem::{MaybeUninit, offset_of, size_of},
    ptr,
};
use reovim_base::SyncCell;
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
use crate::options::ids::{K_OPT_BUFTYPE, K_OPT_SCROLLBACK};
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

const WI_WIN_OFF: usize = 0;
const WI_MARK_LNUM_OFF: usize = 8;
const WI_OPTSET_OFF: usize = 48;
const WI_OPT_OFF: usize = 56;
const WO_CUC_OFF: usize = 232;
const WO_CUL_OFF: usize = 236;
const WO_CULOPT_OFF: usize = 240;
const WO_SISO_OFF: usize = 344;
const WO_SO_OFF: usize = 352;

pub use crate::value::abi_types::TerminalOptions;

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
pub(super) struct TermData {
    opts: TerminalOptions,
    vt: *mut Emulator,
    textbuf: [u8; TEXTBUF_SIZE],
    scrollback: cells::Scrollback,
    sb_pending: i32,
    sb_deleted: usize,
    old_sb_deleted: usize,
    old_height: i32,
    title: Vec<u8>,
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
    selection: Builder,
    termrequest_buffer: Builder,
    termrequest_terminator: i32,
    refcount: usize,
}

pub(super) fn alloc_term_data(opts: TerminalOptions) -> Terminal {
    let data = Box::new(TermData {
        opts,
        vt: ptr::null_mut(),
        textbuf: [0; TEXTBUF_SIZE],
        scrollback: cells::Scrollback::default(),
        sb_pending: 0,
        sb_deleted: 0,
        old_sb_deleted: 0,
        old_height: 0,
        title: Vec::new(),
        buf_handle: 0,
        in_altscreen: false,
        suspended: false,
        closed: false,
        destroy: false,
        forward_mouse: false,
        invalid_start: 0,
        invalid_end: 0,
        cursor: TermCursor {
            row: 0,
            col: 0,
            shape: 0,
            visible: false,
            blink: false,
        },
        pending: TermPending {
            resize: false,
            cursor: false,
            send: ptr::null_mut(),
            events: ptr::null_mut(),
        },
        streamed_paste: false,
        theme_updates: false,
        synchronized_output: false,
        sync_flush_pending: false,
        color_set: [false; 16],
        selection: Builder {
            items: ptr::null_mut(),
            size: 0,
            capacity: 0,
        },
        termrequest_buffer: Builder {
            items: ptr::null_mut(),
            size: 0,
            capacity: 0,
        },
        termrequest_terminator: 0,
        refcount: 0,
    });
    Box::into_raw(data).cast()
}

unsafe extern "C-unwind" fn getcmdkeycmd_wrap(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { super::getcmdkeycmd(c, cookie, indent, do_concat) }
}

static INVALIDATED_TERMINALS: SyncCell<MaybeUninit<Set>> = SyncCell::new(MaybeUninit::zeroed());
static REFRESH_TIMER: SyncCell<[u64; 32]> = SyncCell::new([0; 32]);
static REFRESH_PENDING: SyncCell<bool> = SyncCell::new(false);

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
};
static PROPERTIES: OnceLock<Properties> = OnceLock::new();
static REFRESH: OnceLock<Refresh> = OnceLock::new();
static OWNER: OnceLock<Owner> = OnceLock::new();
static MODE: OnceLock<ModeLayout> = OnceLock::new();

pub(super) fn transport() -> &'static Transport {
    TRANSPORT.get_or_init(|| unsafe {
        Transport {
            vt: offset_of!(TermData, vt),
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
            buf_term: crate::value::window::BUF_TERMINAL,
            events: MAIN_LOOP.byte_add(event_runtime::LOOP_EVENTS).cast(),
            refresh: refresh::reovim_terminal_refresh_terminal,
            bell: K_OPT_BO_FLAG_TERM,
        }
    })
}

pub(super) fn mouse() -> &'static Mouse {
    MOUSE.get_or_init(|| Mouse {
        buffer: crate::value::window::WIN_BUFFER,
        height: crate::value::window::WIN_HEIGHT,
        width: crate::value::window::WIN_WIDTH,
        winbar: crate::value::window::WIN_BAR_HEIGHT,
        redraw: crate::value::window::WIN_REDR_STATUS,
        forward: offset_of!(TermData, forward_mouse),
        invalid: UPD_NOT_VALID,
        scroll_up: MSCR_UP,
        scroll_down: MSCR_DOWN,
        scroll_left: MSCR_LEFT,
        scroll_right: MSCR_RIGHT,
        invalidate: refresh::reovim_terminal_invalidate_terminal,
    })
}

pub(super) fn cells() -> &'static Cells {
    CELLS.get_or_init(|| unsafe {
        let cur = *crate::value::window::host::current_buf();
        let scbk_ptr = option_variable(K_OPT_SCROLLBACK, OPT_LOCAL);
        let opt = (scbk_ptr as usize).wrapping_sub(cur as usize);
        Cells {
            scrollback: offset_of!(TermData, scrollback),
            pending: offset_of!(TermData, sb_pending),
            deleted: offset_of!(TermData, sb_deleted),
            old_deleted: offset_of!(TermData, old_sb_deleted),
            old_height: offset_of!(TermData, old_height),
            altscreen: offset_of!(TermData, in_altscreen),
            sync: offset_of!(TermData, synchronized_output),
            text: offset_of!(TermData, textbuf),
            colors: offset_of!(TermData, color_set),
            opt,
            lines: crate::value::window::BUF_LINES,
            pause: offset_of!(TermData, opts) + offset_of!(TerminalOptions, read_pause_cb),
            invalid_set: INVALIDATED_TERMINALS.get().cast(),
            insert: set_put_ptr,
            invalidate: refresh::reovim_terminal_invalidate_terminal,
            max_scrollback: SB_MAX,
            max_attrs: TERM_ATTRS_MAX,
            mark_term: K_MARK_ADJUST_TERM,
            ext_undo: K_EXTMARK_UNDO,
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
    PROPERTIES.get_or_init(|| Properties {
        alt: offset_of!(TermData, in_altscreen),
        visible: offset_of!(TermData, cursor) + offset_of!(TermCursor, visible),
        forward: offset_of!(TermData, forward_mouse),
        blink: offset_of!(TermData, cursor) + offset_of!(TermCursor, blink),
        shape: offset_of!(TermData, cursor) + offset_of!(TermCursor, shape),
        pending: offset_of!(TermData, pending) + offset_of!(TermPending, cursor),
        theme: offset_of!(TermData, theme_updates),
        sync: offset_of!(TermData, synchronized_output),
        title: offset_of!(TermData, title),
        locked: crate::value::window::BUFFER_LOCKED,
        vars: crate::value::window::BUFFER_VARS,
        invalidate: refresh::reovim_terminal_invalidate_terminal,
    })
}

pub(super) fn refresh_host() -> &'static Refresh {
    REFRESH.get_or_init(|| unsafe {
        let timer_ptr: Terminal = REFRESH_TIMER.get().cast();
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
            buf_lines: crate::value::window::BUF_LINES,
            buf_last: crate::value::window::BUFFER_LAST_CURSOR,
            buf_win_count: crate::value::window::BUFFER_INFOS_SIZE,
            buf_win_items: crate::value::window::BUFFER_INFOS_ITEMS,
            info_line: WI_MARK_LNUM_OFF,
            tp_first: crate::value::window::TAB_FIRST,
            tp_next: crate::value::window::TAB_NEXT,
            win_next: crate::value::window::WIN_NEXT,
            win_buf: crate::value::window::WIN_BUFFER,
            view_height: crate::value::window::WIN_VIEW_HEIGHT,
            view_width: crate::value::window::WIN_VIEW_WIDTH,
            leftcol: crate::value::window::WIN_LEFTCOL,
            topline: crate::value::window::WIN_TOPLINE,
            cursor: crate::value::window::host::win_cursor(),
            win_rl: crate::options::RIGHTLEFT_WINDOW,
            timer: timer_ptr,
            timer_events: timer_ptr.byte_add(event_runtime::TIME_EVENTS).cast(),
            main_loop: MAIN_LOOP.cast(),
            waiting: REFRESH_PENDING.get(),
            dirty: INVALIDATED_TERMINALS.get().cast(),
            shape_entry: shape_table
                .get()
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
            handle: crate::value::window::BUF_NUMBER,
            buf_vars: crate::value::window::BUFFER_VARS,
            buf_flags: crate::value::window::BUFFER_MLFLAGS,
            buf_lines: crate::value::window::BUF_LINES,
            locked: crate::value::window::BUFFER_LOCKED,
            ffname: crate::value::window::BUFFER_FULL_NAME,
            old_height: offset_of!(TermData, old_height),
            scrollback: offset_of!(TermData, scrollback),
            selection: offset_of!(TermData, selection),
            request: offset_of!(TermData, termrequest_buffer),
            pending: offset_of!(TermData, pending) + offset_of!(TermPending, events),
            refcount: offset_of!(TermData, refcount),
            destroy: offset_of!(TermData, destroy),
            close: offset_of!(TermData, opts) + offset_of!(TerminalOptions, close_cb),
            cursor_row: offset_of!(TermData, cursor) + offset_of!(TermCursor, row),
            colors: offset_of!(TermData, color_set),
            win_buf: crate::value::window::WIN_BUFFER,
            win_next: crate::value::window::WIN_NEXT,
            status: crate::value::window::WIN_REDR_STATUS,
            cursor: crate::value::window::host::win_cursor(),
            scb: crate::value::window::WIN_SCROLLBIND,
            crb: crate::value::window::WIN_CURSORBIND,
            shape: shape_table
                .get()
                .cast::<crate::cursor::shape::Entry>()
                .add(SHAPE_IDX_TERM),
            dirty: INVALIDATED_TERMINALS.get().cast(),
            kind: POINTER_KIND,
            opt_idx: K_OPT_BUFTYPE,
            local: OPT_LOCAL,
            string_kind: K_OPT_VAL_TYPE_STRING,
            empty: ML_EMPTY,
            block: SHAPE_BLOCK,
            hor: SHAPE_HOR,
            ver: SHAPE_VER,
            open: EVENT_TERMOPEN,
            close_event: EVENT_TERMCLOSE,
            group: AUGROUP_ALL,
        }
    })
}

pub(super) fn mode_host() -> &'static ModeLayout {
    MODE.get_or_init(|| ModeLayout {
        win_handle: crate::value::window::WIN_HANDLE,
        win_buf: crate::value::window::WIN_BUFFER,
        onebuf: crate::value::window::WIN_ONEBUF_OPTIONS,
        win_flags: crate::options::WINDOW_CURSORLINE_FLAGS,
        cul: WO_CUL_OFF,
        culopt: WO_CULOPT_OFF,
        cuc: WO_CUC_OFF,
        so: WO_SO_OFF,
        siso: WO_SISO_OFF,
        buf_handle: crate::value::window::BUF_NUMBER,
        info_count: crate::value::window::BUFFER_INFOS_SIZE,
        info_items: crate::value::window::BUFFER_INFOS_ITEMS,
        info_win: WI_WIN_OFF,
        info_valid: WI_OPTSET_OFF,
        info_opt: WI_OPT_OFF,
        tick: crate::value::window::BUFFER_TICK_VALUE,
        last_i: crate::value::window::BUFFER_LAST_INSERT_TICK,
        last: crate::value::window::BUFFER_LAST_TICK,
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
    })
}

pub use super::{
    reovim_terminal_buf as c_terminal_buf, reovim_terminal_notify_theme as c_terminal_notify_theme,
    reovim_terminal_running as c_terminal_running,
    reovim_terminal_set_streamed_paste as c_terminal_set_streamed_paste,
    reovim_terminal_suspended as c_terminal_suspended,
};
pub use cells::{
    reovim_terminal_get_line_attributes as c_terminal_get_line_attributes,
    reovim_terminal_on_scrollback_option_changed as c_on_scrollback_option_changed,
};
pub use owner::reovim_terminal_destroy as c_terminal_destroy;
pub use refresh::{
    reovim_terminal_check_refresh as c_terminal_check_refresh,
    reovim_terminal_check_size as c_terminal_check_size,
};

pub unsafe extern "C" fn c_terminal_alloc(buf: Terminal, opts: TerminalOptions) -> Terminal {
    // SAFETY: Caller supplies a valid buffer handle and initialized `TerminalOptions`.
    unsafe {
        owner::reovim_terminal_alloc(
            buf,
            (&raw const opts).cast_mut().cast(),
            opts.width,
            opts.height,
        )
    }
}

pub unsafe extern "C" fn c_terminal_close(termpp: *mut Terminal, status: i32) {
    // SAFETY: Caller passes a valid pointer to a `Terminal` handle on the main thread.
    unsafe {
        let mut save = [0u64; 48];
        #[cfg(feature = "exitfree")]
        let free_all = super::entered_free_all_mem.load(core::sync::atomic::Ordering::Acquire);
        #[cfg(not(feature = "exitfree"))]
        let free_all = false;
        owner::reovim_terminal_close(termpp, status, save.as_mut_ptr().cast(), free_all);
    }
}

pub unsafe extern "C" fn c_terminal_open(termpp: *mut Terminal, buf: Terminal) {
    // SAFETY: Caller passes valid `termpp` and `buf` handles on the main thread.
    unsafe {
        let mut aco = [0u64; 16];
        owner::reovim_terminal_open(termpp, buf, aco.as_mut_ptr().cast());
    }
}
