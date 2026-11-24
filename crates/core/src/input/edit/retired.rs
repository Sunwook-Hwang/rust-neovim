//! Retired `edit.c` (REOVIM_RUST_CORE): its C entry points, the seventeen insert-mode host
//! tables, the file-scope state they pointed at, the two `static` callbacks they named and
//! the `linetabsize_str` inline whose address one table took now live here (plus a shim
//! that reaches `check_timestamps` through the message host). Every scalar
//! host field is the value of the original C initializer and every pointer names the same
//! object or function, except the fields `tests/edit_retired_edit_verify.py` lists as
//! collapsed: another host the kernels reach already exposes those globals, so the tables
//! leave them NULL and the kernels read them through the accessors below instead of adding
//! extern statics.
#![allow(non_upper_case_globals)]
use super::{
    EditHost, arrow, controller, dispatch, escape, lifecycle, machine, motion, movement, redraw,
    text, ui,
};
use crate::startup::globals_retired as globals;
use crate::{decoration::ApiString, host_tables, value::mbyte::Position};
use core::{ffi::c_void, ptr};

// File-scope state of the retired file.
pub(crate) static mut compl_busy: bool = false;
pub(crate) static mut Insstart_textlen: i32 = 0;
pub(crate) static mut Insstart_blank_vcol: i32 = 0;
pub(crate) static mut update_Insstart_orig: bool = true;
static mut last_insert: ApiString = ApiString {
    data: ptr::null_mut(),
    size: 0,
};
static mut last_insert_skip: i32 = 0;
pub(crate) static mut new_insert_skip: i32 = 0;
pub(crate) static mut did_restart_edit: i32 = 0;
static mut can_cindent: bool = false;
pub(crate) static mut revins_on: bool = false;
pub(crate) static mut revins_chars: i32 = 0;
pub(crate) static mut revins_legal: i32 = 0;
pub(crate) static mut revins_scol: i32 = 0;
static mut ins_need_undo: bool = false;
/// `TriState dont_sync_undo = kFalse`.
pub(crate) static mut dont_sync_undo: i32 = 0;
pub(crate) static mut o_lnum: i32 = 0;
static mut replace_stack: crate::storage::updates::Vector<u8> = crate::storage::updates::Vector {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
pub(crate) static mut pc_status: i32 = 0;
pub(crate) static mut pc_schar: u32 = 0;
pub(crate) static mut pc_attr: i32 = 0;
pub(crate) static mut pc_row: i32 = 0;
pub(crate) static mut pc_col: i32 = 0;
pub(crate) static mut reovim_insert_escape_disabled: bool = false;
/// `e_noinstext` from errors.h (gettext keys on the text, not the address).
pub(crate) static E_NOINSTEXT: &core::ffi::CStr = c"E29: No inserted text yet";

/// `offsetof(buf_T, b_last_insert)`.
const B_LAST_INSERT: usize = 1504;
/// `offsetof(buf_T, b_marktree) + offsetof(MarkTree, meta_root) + kMTMetaInline * 4`.
const B_META_INLINE: usize = 12504 + 8;

// `static` C callbacks of the retired file, ported one to one.
/// `RESET_FMARK(&curbuf->b_last_insert, curwin->w_cursor, curbuf->b_fnum,
/// mark_view_make(curwin, curwin->w_cursor))`.
pub(super) unsafe extern "C" fn reovim_insert_exit_mark() {
    unsafe {
        let h = host_tables::mark();
        let m = &*h;
        let window = *m.current_win;
        let cursor = *window.cast::<u8>().add(m.win_cursor).cast::<Position>();
        let view = crate::value::marks::reovim_mark_view_make(window, cursor, h);
        let buffer = (*m.current_buf).cast::<u8>();
        let mark = buffer
            .add(B_LAST_INSERT)
            .cast::<crate::value::marks::Mark>();
        crate::value::marks::reovim_free_fmark(ptr::read(mark), h);
        let cursor = *window.cast::<u8>().add(m.win_cursor).cast::<Position>();
        ptr::write(
            mark,
            crate::value::marks::Mark {
                position: cursor,
                number: *buffer.add(m.buf_number).cast::<i32>(),
                timestamp: crate::os_time::reovim_os_time(),
                view,
                additional: ptr::null_mut(),
            },
        );
    }
}
/// `buf_meta_total(curbuf, kMTMetaInline) > 0`.
pub(super) unsafe extern "C" fn reovim_insert_inline_text() -> bool {
    unsafe {
        *(*(*host_tables::mark()).current_buf)
            .cast::<u8>()
            .add(B_META_INLINE)
            .cast::<u32>()
            > 0
    }
}

/// `linetabsize_str(s)`, the plines.h inline: `linetabsize_col(0, s)`.
pub(super) unsafe extern "C" fn reovim_insert_line_width(s: *mut u8) -> i32 {
    unsafe { crate::cursor::plines::retired::entry_linetabsize_col(0, s) }
}

/// `check_timestamps(focus)`, through the message host's pointer to the same C function.
pub(super) unsafe extern "C" fn reovim_insert_timestamps(focus: i32) -> i32 {
    unsafe { ((*message_core()).check_timestamps)(focus) }
}

#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: immutable list of function addresses.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for `tests/edit_retired_edit_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_edit_native_callbacks: [NativeCallback; 4] = [
    NativeCallback(reovim_insert_exit_mark as *const ()),
    NativeCallback(reovim_insert_inline_text as *const ()),
    NativeCallback(reovim_insert_line_width as *const ()),
    NativeCallback(reovim_insert_timestamps as *const ()),
];

fn message_core() -> *const crate::message::Host {
    crate::ui::retired::message_core_host()
}

// Globals another host already exposes; the collapsed host fields above read these.
pub(super) unsafe fn arrow_used() -> *mut bool {
    unsafe { (*host_tables::input_buffer()).arrow_used.cast_mut() }
}
pub(super) unsafe fn no_abbr() -> *const bool {
    unsafe { (*host_tables::option()).cmdline_no_abbreviation }
}
pub(super) unsafe fn km_startsel() -> *const bool {
    unsafe { (*host_tables::option()).keymodel_start }
}
pub(super) unsafe fn ins_at_eol() -> *mut bool {
    unsafe { (*host_tables::normal_mode()).ins_at_eol }
}
pub(super) unsafe fn p_sol() -> *const i32 {
    unsafe { (*host_tables::window()).start_of_line }
}
pub(super) unsafe fn did_cursorhold() -> *mut bool {
    unsafe { (*host_tables::os_input()).hold_triggered }
}
pub(super) unsafe fn test_disable_char_avail() -> *const bool {
    unsafe { (*host_tables::input_buffer()).disable_available }
}
pub(super) unsafe fn reg_recording() -> *const i32 {
    unsafe { (*host_tables::input_buffer()).recording_register }
}
pub(super) unsafe fn p_ch() -> *const i64 {
    unsafe { (*host_tables::window()).command_height }
}
pub(super) unsafe fn mapping_reader() -> *const crate::input::reader::MappingReaderHost {
    unsafe { (*(*host_tables::input_buffer()).reader).mapping }
}
pub(super) unsafe fn force_restart_edit() -> *mut bool {
    crate::command::ex_docmd_retired::reovim_normal_command_host.force_restart
}
pub(super) unsafe fn quit_host() -> *const crate::command::lifecycle::LifecycleHost {
    crate::command::ex_docmd_retired::reovim_normal_command_host.lifecycle
}
pub(super) unsafe fn p_ari() -> *const i32 {
    unsafe { (*host_tables::option()).cmdline_allow_reverse }
}
pub(super) unsafe fn cmdwin_type() -> *const i32 {
    unsafe { (*host_tables::window()).cmdwin_type }
}
pub(super) unsafe fn cmdwin_result() -> *mut i32 {
    unsafe { (*host_tables::window()).cmdwin_result }
}
pub(super) unsafe fn edit_submode_extra() -> *mut *mut u8 {
    crate::input::complete::retired::reovim_complete_host.extra_submode()
}
pub(super) unsafe fn p_sta() -> *const i32 {
    unsafe { (*host_tables::normal_mode()).smarttab }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime objects.
unsafe impl Sync for EditHost {}

#[unsafe(no_mangle)]
pub static reovim_edit_host: EditHost = EditHost {
    buffers: (&raw const crate::input::buffer::retired::reovim_input_buffer_host).cast(),
    mbyte: (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast(),
    byte_lengths: ptr::null(), // utf8len_tab, read through crate::utf8::lead_length
    allocation: (&raw const crate::foundations::memory_retired::reovim_allocation_host).cast(),
    stack: (&raw mut replace_stack).cast(),
    offset: (&raw const globals::replace_offset).cast(),
    last: (&raw mut last_insert).cast(),
    skip: (&raw mut last_insert_skip).cast(),
    cindent: (&raw mut can_cindent).cast(),
    need_undo: (&raw const ins_need_undo).cast(),
    prompt_text_offset: 11176,  // offsetof(buf_T,b_prompt_text)
    prompt_start_offset: 11224, // offsetof(buf_T,b_prompt_start)+offsetof(fmark_T,mark)
    byte_limit: 21,             // MB_MAXBYTES
    zero_key: -22783,           // K_ZERO
    changes: (&raw const crate::storage::change::retired::reovim_storage_change_host).cast(),
    keycodes: [128, 254, 88],
};
#[unsafe(no_mangle)]
pub static reovim_insert_arrow_host: arrow::ArrowHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_lifecycle_host: lifecycle::LifecycleHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_movement_host: movement::MovementHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_motion_host: motion::MotionHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_controller_host: controller::ControllerHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_text_host: text::InsertTextHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_ui_host: ui::InsertUiHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_escape_host: escape::EscapeHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_redraw_host: redraw::RedrawHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_entry_host: machine::EntryHost = 0;
#[unsafe(no_mangle)]
pub static reovim_insert_dispatch_host: dispatch::DispatchHost = 0;

const EDIT: *const EditHost = &raw const reovim_edit_host;
const ARROW: *const arrow::ArrowHost = &raw const reovim_insert_arrow_host;
const LIFECYCLE: *const lifecycle::LifecycleHost = &raw const reovim_insert_lifecycle_host;
const MOTION: *const motion::MotionHost = &raw const reovim_insert_motion_host;
const CONTROLLER: *const controller::ControllerHost = &raw const reovim_insert_controller_host;
const TEXT: *const text::InsertTextHost = &raw const reovim_insert_text_host;
const UI: *const ui::InsertUiHost = &raw const reovim_insert_ui_host;
const REDRAW: *const redraw::RedrawHost = &raw const reovim_insert_redraw_host;
const ENTRY: *const machine::EntryHost = &raw const reovim_insert_entry_host;

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `edit.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("edit",entry_edit,(cmdchar:i32,startln:bool,count:i32)->bool,machine::reovim_edit(cmdchar,startln,count,ENTRY));
entry!("ins_need_undo_get",entry_ins_need_undo_get,()->bool,super::reovim_ins_need_undo_get(EDIT));
entry!("ins_redraw",entry_ins_redraw,(ready:bool)->(),redraw::reovim_ins_redraw(ready,REDRAW));
entry!("edit_putchar",entry_edit_putchar,(c:i32,highlight:bool)->(),ui::reovim_edit_putchar(c,highlight,UI));
entry!("buf_prompt_text",entry_buf_prompt_text,(buf:*const c_void)->*mut u8,super::reovim_buf_prompt_text(buf,EDIT));
entry!("prompt_text",entry_prompt_text,()->*mut u8,super::reovim_prompt_text(EDIT));
entry!("prompt_curpos_editable",entry_prompt_curpos_editable,()->bool,super::reovim_prompt_curpos_editable(EDIT));
entry!("edit_unputchar",entry_edit_unputchar,()->(),ui::reovim_edit_unputchar(UI));
entry!("display_dollar",entry_display_dollar,(col:i32)->(),ui::reovim_display_dollar(col,UI));
entry!("undisplay_dollar",entry_undisplay_dollar,()->(),ui::reovim_undisplay_dollar(UI));
entry!("truncate_spaces",entry_truncate_spaces,(line:*mut u8,len:usize)->(),super::reovim_truncate_spaces(line,len,EDIT));
entry!("backspace_until_column",entry_backspace_until_column,(col:i32)->(),lifecycle::reovim_backspace_until_column(col,LIFECYCLE));
entry!("get_literal",entry_get_literal,(no_simplify:bool)->i32,super::reovim_get_literal(no_simplify,EDIT));
entry!("insertchar",entry_insertchar,(c:i32,flags:i32,second_indent:i32)->(),text::reovim_insertchar(c,flags,second_indent,TEXT));
entry!("start_arrow",entry_start_arrow,(end_insert_pos:*mut Position)->(),arrow::reovim_start_arrow(end_insert_pos,ARROW));
entry!("stop_arrow",entry_stop_arrow,()->i32,arrow::reovim_stop_arrow(ARROW));
entry!("set_last_insert",entry_set_last_insert,(c:i32)->(),super::reovim_set_last_insert(c,EDIT));
entry!("free_last_insert",entry_free_last_insert,()->(),super::reovim_free_last_insert(EDIT));
entry!("beginline",entry_beginline,(flags:i32)->(),motion::reovim_beginline(flags,MOTION));
entry!("oneright",entry_oneright,()->i32,motion::reovim_oneright(MOTION));
entry!("oneleft",entry_oneleft,()->i32,motion::reovim_oneleft(MOTION));
entry!("cursor_up_inner",entry_cursor_up_inner,(wp:*mut c_void,n:i32,skip_conceal:bool)->(),motion::reovim_cursor_up_inner(wp,n,skip_conceal,MOTION));
entry!("cursor_up",entry_cursor_up,(n:i32,upd_topline:bool)->i32,motion::reovim_cursor_up(n,upd_topline,MOTION));
entry!("cursor_down_inner",entry_cursor_down_inner,(wp:*mut c_void,n:i32,skip_conceal:bool)->(),motion::reovim_cursor_down_inner(wp,n,skip_conceal,MOTION));
entry!("cursor_down",entry_cursor_down,(n:i32,upd_topline:bool)->i32,motion::reovim_cursor_down(n,upd_topline,MOTION));
entry!("stuff_inserted",entry_stuff_inserted,(c:i32,count:i32,no_esc:i32)->i32,text::reovim_stuff_inserted(c,count,no_esc,TEXT));
entry!("get_last_insert",entry_get_last_insert,()->ApiString,super::reovim_get_last_insert(EDIT));
entry!("get_last_insert_save",entry_get_last_insert_save,()->*mut u8,super::reovim_get_last_insert_save(EDIT));
entry!("replace_push",entry_replace_push,(str:*mut u8,len:usize)->(),super::reovim_replace_push(str,len,EDIT));
entry!("replace_push_nul",entry_replace_push_nul,()->(),super::reovim_replace_push_nul(EDIT));
entry!("replace_join",entry_replace_join,(off:i32)->(),super::reovim_replace_join(off,EDIT));
entry!("ins_eol",entry_ins_eol,(c:i32)->bool,lifecycle::reovim_ins_eol(c,LIFECYCLE));
entry!("ins_copychar",entry_ins_copychar,(lnum:i32)->i32,text::reovim_ins_copychar(lnum,TEXT));
entry!("get_nolist_virtcol",entry_get_nolist_virtcol,()->i32,ui::reovim_get_nolist_virtcol(UI));
entry!("get_can_cindent",entry_get_can_cindent,()->bool,super::reovim_get_can_cindent(EDIT));
entry!("set_can_cindent",entry_set_can_cindent,(val:bool)->(),super::reovim_set_can_cindent(val,EDIT));
entry!("ins_apply_autocmds",entry_ins_apply_autocmds,(event:i32)->i32,controller::reovim_ins_apply_autocmds(event,CONTROLLER));
