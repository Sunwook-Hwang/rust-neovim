//! The C entry points of the retired `terminal.c` and its constants.
use super::{Terminal, cells, owner, record, refresh};
use core::ptr;
use reovim_base::typed_refs::LiveBufferMut;

pub(super) const UPD_NOT_VALID: i32 = 40;
pub(super) const UPD_VALID: i32 = 10;
pub(super) const UPD_SOME_VALID: i32 = 35;
pub(super) const MSCR_UP: i32 = 1;
pub(super) const MSCR_DOWN: i32 = 0;
pub(super) const MSCR_LEFT: i32 = -1;
pub(super) const MSCR_RIGHT: i32 = -2;
pub(super) const K_OPT_BO_FLAG_TERM: u32 = 262_144;
pub(super) const OPT_LOCAL: i32 = 2;
pub(super) const K_OPT_VAL_TYPE_STRING: i32 = 2;
pub(super) const K_CULOPT_FLAG_NUMBER: u8 = 4;
pub(super) const SB_MAX: i64 = 1_000_000;
pub(super) const TERM_ATTRS_MAX: i32 = 1024;
pub(super) const K_MARK_ADJUST_TERM: i32 = 2;
pub(super) const K_EXTMARK_UNDO: i32 = 1;
pub(super) const EVENT_TERMREQUEST: i32 = 122;
pub(super) const EVENT_TERMOPEN: i32 = 121;
pub(super) const EVENT_TERMCLOSE: i32 = 118;
pub(super) const EVENT_TERMENTER: i32 = 119;
pub(super) const EVENT_TERMLEAVE: i32 = 120;
pub(super) const EVENT_TEXTCHANGEDT: i32 = 127;
pub(super) const VV_TERMREQUEST: i32 = 10;
pub(super) const AUGROUP_ALL: i32 = -3;
pub(super) const VTERM_SELECTION_PRIMARY: i32 = 2;
pub(super) const SHAPE_IDX_TERM: usize = 17;
pub(super) const SHAPE_BLOCK: i32 = 0;
pub(super) const SHAPE_HOR: i32 = 1;
pub(super) const SHAPE_VER: i32 = 2;
pub(super) const SHAPE_CURSOR: i32 = 2;
pub(super) const DOBUF_WIPE: i32 = 4;
pub(super) const DOBUF_FIRST: i32 = 1;
pub(super) const FORWARD: i32 = 1;
pub(super) const K_PASTE_START: i32 = -21328;
pub(super) const K_EVENT: i32 = -26365;
pub(super) const K_COMMAND: i32 = -26877;
pub(super) const K_LUA: i32 = -26621;
pub(super) const K_IGNORE: i32 = -13821;
pub(super) const K_NOP: i32 = -25085;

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
pub use refresh::{
    reovim_terminal_check_refresh as c_terminal_check_refresh,
    reovim_terminal_check_size as c_terminal_check_size,
};

pub use crate::value::abi_types::TerminalOptions;

/// Makes `buf` a terminal and returns the handle of its terminal.
///
/// # Safety
/// `buf` is a live buffer, and `opts` holds the callbacks of a job with their `data`.
pub unsafe extern "C" fn c_terminal_alloc(buf: Terminal, opts: TerminalOptions) -> Terminal {
    // SAFETY: both types are the C `TerminalOptions`; one names its callbacks as untyped pointers.
    let job = unsafe {
        core::mem::transmute::<TerminalOptions, crate::event::channel::TerminalOptions>(opts)
    };
    // SAFETY: the caller's contract.
    let buffer = unsafe { LiveBufferMut::from_raw(buf) }.expect("a live buffer");
    owner::alloc(buffer, job)
}

/// # Safety
/// `slot` holds the handle of a terminal.
pub unsafe extern "C" fn c_terminal_close(slot: *mut Terminal, status: i32) {
    // SAFETY: the caller's contract.
    if let Some(term) = record::find(unsafe { *slot }) {
        owner::close(&term, status);
    }
}

/// Destroys the terminal and empties `slot`, unless an autocommand still holds the terminal.
///
/// # Safety
/// `slot` holds the handle of a terminal.
pub unsafe extern "C" fn c_terminal_destroy(slot: *mut Terminal) {
    // SAFETY: the caller's contract.
    if let Some(term) = record::find(unsafe { *slot })
        && owner::destroy(&term)
    {
        // SAFETY: as above.
        unsafe { *slot = ptr::null_mut() };
    }
}

/// # Safety
/// `slot` holds the handle of a terminal.
pub unsafe extern "C" fn c_terminal_open(slot: *mut Terminal, _buf: Terminal) {
    // SAFETY: the caller's contract.
    if let Some(term) = record::find(unsafe { *slot }) {
        owner::open(&term);
    }
}
