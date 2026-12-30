//! L5 (`value::normal_mode` and `input`) link-time downcall shims.
use crate::input as inp;
use crate::input::buffer as ib;
use crate::input::buffer::retired as ibr;
use crate::input::clipboard as icb;
use crate::input::os as ios;
use crate::input::os::retired as iosr;
use crate::input::state as ist;
use crate::value::abi_types::OperatorArguments;
use crate::value::normal_mode as nm;
use crate::value::normal_mode::retired as nmr;
use core::ffi::{CStr, c_char, c_void};
use reovim_base::typed_refs::LiveBuffer;
use reovim_base::typed_refs::{LiveWindow, LiveWindowMut};
type B = bool;
type N = i32;
use crate::event::multiqueue::Queue;
type V = *mut c_void;
macro_rules! e {
    // For a definition that is itself a safe `fn` over scalars: a caller has nothing to uphold.
    (safe $n:ident, ($($a:ident : $t:ty),* $(,)?) $(-> $r:ty)?, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $b
        }
    };
    (rust $n:ident, ($($a:ident : $t:ty),* $(,)?) $(-> $r:ty)?, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub fn $n($($a: $t),*) $(-> $r)? {
            $b
        }
    };
}
e!(
    safe reovim_upcall_l5i_nm_init_normal_cmds,
    (),
    nmr::entry_init_normal_cmds()
);
e!(safe reovim_upcall_l5i_nm_normal_enter, (a: B, b: B), nmr::entry_normal_enter(a, b));
e!(
    safe reovim_upcall_l5i_nm_end_visual_mode,
    (),
    nmr::entry_end_visual_mode()
);
e!(
    safe reovim_upcall_l5i_nm_reset_visual_and_resel,
    (),
    nmr::entry_reset_VIsual_and_resel()
);
e!(
    safe reovim_upcall_l5i_nm_reset_visual,
    (),
    nmr::entry_reset_VIsual()
);
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_nm_ident_under_cursor(flags: N) -> Option<(Vec<u8>, usize)> {
    nm::ident::ident_under_cursor(flags)
}
e!(rust reovim_upcall_l5i_nm_get_vtopline, (window: LiveWindow<'_>) -> N, nm::scrollbind::reovim_get_vtopline(window));
e!(safe reovim_upcall_l5i_nm_do_check_scrollbind, (a: B), nmr::entry_do_check_scrollbind(a));
e!(safe reovim_upcall_l5i_nm_check_scrollbind, (a: N, b: N), nm::scrollbind::direct::check_scrollbind(a, b));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_nm_find_decl(word: &[u8], local: B, this_block: B, flags: N) -> B {
    nm::ident::find_decl(word, local, this_block, flags)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_nm_get_visual_text() -> Option<(Vec<u8>, usize)> {
    crate::value::normal_mode::visual_commands::visual_text(None)
}
e!(safe reovim_upcall_l5i_nm_may_start_select, (a: N), nmr::entry_may_start_select(a));
e!(safe reovim_upcall_l5i_nm_unadjust_for_sel_inner, (a: &mut reovim_base::Position) -> B, nmr::entry_unadjust_for_sel_inner(a));
e!(
    safe reovim_upcall_l5i_nm_set_cursor_for_append,
    (),
    nmr::entry_set_cursor_for_append_to_line()
);
e!(rust reovim_upcall_l5i_nm_normal_cmd, (operator: &mut OperatorArguments, b: B), nm::state::reovim_normal_cmd(operator, b));
e!(
    safe reovim_upcall_l5i_nm_clear_showcmd,
    (),
    nm::showcmd::reovim_clear_showcmd()
);
e!(safe reovim_upcall_l5i_nm_add_to_showcmd, (a: N) -> B, nm::showcmd::reovim_add_to_showcmd(a));
e!(rust reovim_upcall_l5i_nm_check_text_or_curbuf_locked, (a: Option<&mut OperatorArguments>) -> B, nm::state::reovim_check_text_or_curbuf_locked(a));
e!(safe reovim_upcall_l5i_nm_do_nv_ident, (a: N, b: N), nm::ident::reovim_do_nv_ident(a, b));
e!(safe reovim_upcall_l5i_nm_cursor_line_len, () -> N, nmr::get_cursor_line_len());
e!(safe reovim_upcall_l5i_buf_beep_flush, (), ibr::beep_flush());
e!(safe reovim_upcall_l5i_buf_stuff_empty, () -> B, ibr::stuff_empty());
e!(safe reovim_upcall_l5i_buf_stuffchar_readbuff, (a: N), ib::reovim_stuff_char(a));
e!(safe reovim_upcall_l5i_buf_ins_char_typebuf, (a: N, b: N, c: B) -> N, ib::reovim_ins_char_typebuf(a, b, c));
e!(safe reovim_upcall_l5i_buf_typebuf_typed, () -> N, ibr::typebuf_typed());
e!(safe reovim_upcall_l5i_buf_vpeekc, () -> N, ibr::vpeekc());
e!(safe reovim_upcall_l5i_buf_vpeekc_any, () -> N, ib::reovim_vpeekc_any());
e!(safe reovim_upcall_l5i_buf_vungetc, (a: N), ib::reovim_vungetc(a));
e!(safe reovim_upcall_l5i_buf_vgetc, () -> N, ib::reovim_vgetc());
e!(safe reovim_upcall_l5i_buf_safe_vgetc, () -> N, ib::reovim_safe_vgetc());
e!(safe reovim_upcall_l5i_buf_plain_vgetc, () -> N, ib::plain_vgetc());
e!(safe reovim_upcall_l5i_buf_char_avail, () -> B, ib::reovim_char_avail());
e!(safe reovim_upcall_l5i_buf_flush_buffers, (a: N), ib::reovim_flush_buffers(a));
e!(safe reovim_upcall_l5i_buf_typeahead_noflush, (a: N), ib::reovim_typeahead_noflush(a));
e!(safe reovim_upcall_l5i_buf_map_execute_lua, (a: B, b: B) -> B, ib::reovim_map_execute_lua(a, b));
e!(safe reovim_upcall_l5i_os_breakcheck, (), ios::os_breakcheck());
e!(
    safe reovim_upcall_l5i_os_line_breakcheck,
    (),
    iosr::line_breakcheck()
);
e!(
    safe reovim_upcall_l5i_os_fast_breakcheck,
    (),
    iosr::fast_breakcheck()
);
e!(safe reovim_upcall_l5i_os_input_blocking, () -> B, iosr::input_blocking());
e!(safe reovim_upcall_l5i_os_input_available, () -> usize, ios::reovim_input_available());
e!(safe reovim_upcall_l5i_st_may_trigger_safestate, (a: B), ist::reovim_may_trigger_safestate(a));
e!(
    safe reovim_upcall_l5i_st_handle_k_event,
    (),
    ist::reovim_state_handle_k_event()
);
e!(
    safe reovim_upcall_l5i_st_may_trigger_modechanged,
    (),
    ist::reovim_may_trigger_modechanged()
);
e!(
    safe reovim_upcall_l5i_cb_start_batch,
    (),
    icb::start_batch_changes()
);
e!(safe reovim_upcall_l5i_cb_end_batch, (), icb::end_batch_changes());
e!(safe reovim_upcall_l5i_cb_save, () -> N, icb::reovim_clipboard_save());
e!(safe reovim_upcall_l5i_cb_restore, (a: N), icb::reovim_clipboard_restore(a));
e!(safe reovim_upcall_l5i_h_len, () -> N, inp::history::length() as N);
e!(safe reovim_upcall_l5i_h_newest, (a: N) -> N, inp::history::newest_index(a));
e!(safe reovim_upcall_l5i_h_init, (), inp::history::init());
e!(safe reovim_upcall_l5i_h_char2type, (a: N) -> N, inp::history::kind_of_character(a));
e!(safe reovim_upcall_l5i_os_input_ready, (a: Option<Queue>) -> B, ios::reovim_os_input_ready(a));
e!(
    safe reovim_upcall_l5i_os_veryfast_breakcheck,
    (),
    ios::reovim_veryfast_breakcheck()
);
e!(safe reovim_upcall_l5i_os_isatty, (a: N) -> B, iosr::os_isatty(a));
e!(safe reovim_upcall_l5i_os_char_avail, () -> B, iosr::os_char_avail());
e!(safe reovim_upcall_l5i_buf_using_script, () -> N, ibr::using_script());
e!(safe reovim_upcall_l5i_buf_typebuf_maplen, () -> N, ibr::typebuf_maplen());
e!(safe reovim_upcall_l5i_st_get_real_state, () -> N, ist::reovim_get_real_state());
e!(safe reovim_upcall_l5i_os_stop, (), ios::stop());
e!(
    safe reovim_upcall_l5i_buf_reset_redobuff,
    (),
    ib::reovim_reset_redobuff()
);
e!(safe reovim_upcall_l5i_buf_append_char_redobuff, (a: N), ib::reovim_append_char_to_redobuff(a));

use super::complete::{self as ic, retired as icr};
use super::digraph::{self as id, retired as idr};
use super::edit::{self as ie, retired as ier};
use super::mapping as im;
use super::prompt::{self as ip, retired as ipr};
use super::register::{self as ir, retired as irr};
e!(safe reovim_upcall_l5i_compl_active, () -> B, icr::ins_compl_active());
e!(safe reovim_upcall_l5i_compl_ctrl_x_mode, () -> N, ic::current_ctrl_x_mode());
e!(safe reovim_upcall_l5i_compl_set_cpt_callbacks, (flags: N) -> N, ic::reovim_set_cpt_callbacks(flags));
e!(safe reovim_upcall_l5i_compl_status_sol, () -> B, icr::compl_status_sol());
e!(safe reovim_upcall_l5i_compl_len, () -> N, icr::ins_compl_len());
e!(safe reovim_upcall_l5i_compl_status_adding, () -> B, icr::compl_status_adding());
e!(safe reovim_upcall_l5i_compl_interrupted, () -> B, icr::ins_compl_interrupted());
e!(safe reovim_upcall_l5i_compl_ctrl_x_not_default, () -> B, icr::ctrl_x_mode_not_default());
e!(safe reovim_upcall_l5i_compl_check_keys, (a: N, b: B), icr::ins_compl_check_keys(a, b));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_dig_get_for_char(character: N) -> Option<[u8; 2]> {
    super::digraph::digraph_of(character)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_dig_keymap_init() -> Option<&'static core::ffi::CStr> {
    super::digraph::reovim_keymap_init()
}
e!(safe reovim_upcall_l5i_dig_list, (a: B), idr::listdigraphs(a));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_dig_put(definitions: &[u8]) {
    crate::input::digraph::reovim_putdigraph(definitions);
}
e!(safe reovim_upcall_l5i_dig_do, (a: N) -> N, id::reovim_do_digraph(a));
e!(safe reovim_upcall_l5i_dig_get, (a: B) -> N, id::reovim_get_digraph(a));
#[unsafe(export_name = "reovim_upcall_l5i_st_enter")]
pub fn reovim_upcall_l5i_st_enter(mode: &mut dyn reovim_base::input_mode::InputMode) {
    ist::reovim_state_enter(mode);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_prompt_for_input(
    prompt: Option<&core::ffi::CStr>,
    highlight: N,
    one_key: B,
    mouse_used: Option<&mut B>,
) -> N {
    ip::prompt_for_input(prompt, highlight, one_key, mouse_used)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_prompt_ask_yesno(question: &CStr) -> N {
    crate::input::prompt::reovim_ask_yesno(question)
}
e!(safe reovim_upcall_l5i_prompt_get_keystroke, (a: Option<Queue>) -> N, ip::reovim_get_keystroke(a));
/// Sets what the argument of the mapping command `command` completes to.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_map_set_context(
    xp: &reovim_base::expand::Expand,
    command: &core::ffi::CStr,
    argument: &core::ffi::CStr,
    force: B,
    abbreviation: B,
    unmap: B,
    command_index: N,
) {
    inp::mapping::set_context_in_map_cmd(
        xp,
        command,
        argument,
        force,
        abbreviation,
        unmap,
        command_index,
    );
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_map_escape_for_script(text: &[u8], what: N) -> Vec<u8> {
    im::escaped_for_script(text, what)
}
pub use im::add_map as reovim_upcall_l5i_map_add;
pub use im::check_abbr as reovim_upcall_l5i_map_check_abbr;
pub use im::clear_buffer_mappings as reovim_upcall_l5i_map_clear_buffer;
pub use im::makemap as reovim_upcall_l5i_map_makemap;
pub use im::map_to_exists_mode as reovim_upcall_l5i_map_to_exists_mode;
pub use im::reovim_expand_mappings as reovim_upcall_l5i_map_expand;
e!(safe reovim_upcall_l5i_map_langmap_init, (), im::reovim_langmap_init());
e!(safe reovim_upcall_l5i_map_langmap_adjust_mb, (a: N) -> N, im::reovim_langmap_adjust_mb(a));
e!(safe reovim_upcall_l5i_reg_do_execreg, (a: N, b: N, c: N, d: N) -> N, irr::entry_do_execreg(a, b, c, d));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_do_put(name: N, direction: N, count: N, flags: N) {
    ir::put::do_put(name, None, direction, count, flags);
}
e!(rust reovim_upcall_l5i_reg_op_yank, (operator: &mut OperatorArguments, b: B) -> B, inp::register::op_yank(operator, b));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_set_expr_line(line: Option<&[u8]>) {
    ir::set_expression(line);
}
e!(safe reovim_upcall_l5i_reg_valid_yank, (a: N, b: B) -> B, irr::entry_valid_yank_reg(a, b));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_write_contents(register: N, text: &[u8], append: B) {
    ir::write_register(register, text, append, -1, -1);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_write_contents_ex(
    register: N,
    text: &[u8],
    append: B,
    motion: N,
    width: N,
) {
    ir::write_register(register, text, append, motion, width);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_write_contents_lst(
    register: N,
    lines: &[&[u8]],
    append: B,
    motion: N,
    width: N,
) {
    ir::write_register_lines(register, lines, append, motion, width);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_get_spec(
    regname: N,
    errmsg: B,
) -> Option<Option<reovim_base::yank_register::RegisterLine>> {
    match ir::special_register(regname, errmsg) {
        ir::SpecialRegister::Text(text) => Some(Some(text)),
        ir::SpecialRegister::Missing => Some(None),
        ir::SpecialRegister::NotSpecial => None,
    }
}
e!(safe reovim_upcall_l5i_reg_cmdline_paste, (a: N, b: B, c: B) -> B, irr::entry_cmdline_paste_reg(a, b, c));
e!(safe reovim_upcall_l5i_reg_get_expr, () -> N, irr::entry_get_expr_register());
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_get_expr_line() -> Option<reovim_base::yank_register::RegisterLine> {
    ir::expression_result()
}
e!(safe reovim_upcall_l5i_reg_default_name, () -> N, ir::get_default_register_name());
e!(
    safe reovim_upcall_l5i_reg_clear,
    (),
    ir::clear_registers()
);
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_get_contents(
    register: N,
    flags: N,
) -> reovim_state::upcalls_l5_input::RegisterContents {
    ir::register_contents(register, flags)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_get_type(register: N) -> Option<(N, Option<N>)> {
    ir::register_type(register)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_reg_get_info(
    register: N,
) -> Option<(reovim_state::value::shared::OwnedList, N, N)> {
    ir::register_info(register)
}
e!(safe reovim_upcall_l5i_reg_get_unname, () -> N, irr::entry_get_unname_register());
e!(safe reovim_upcall_l5i_reg_get_yank, (a: N, b: N), {
    crate::input::register::yank_register(a, b);
});
e!(safe reovim_upcall_l5i_reg_op_set_previous, (a: i8) -> B, irr::entry_op_reg_set_previous(a as c_char));
e!(safe reovim_upcall_l5i_edit_beginline, (a: N), crate::input::edit::motion::reovim_beginline(a));
e!(safe reovim_upcall_l5i_edit_get_literal, (a: B) -> N, ier::entry_get_literal(a));
e!(safe reovim_upcall_l5i_edit_has_event, (a: N) -> B, ie::text::has_event(a));
e!(safe
    reovim_upcall_l5i_edit_free_last_insert,
    (),
    ier::entry_free_last_insert()
);
#[unsafe(export_name = "reovim_upcall_l5i_edit_replace_push")]
pub extern "Rust" fn reovim_upcall_l5i_edit_replace_push(text: &[u8]) {
    crate::input::edit::reovim_replace_push(text);
}
e!(safe
    reovim_upcall_l5i_edit_replace_push_nul,
    (),
    ier::entry_replace_push_nul()
);
e!(rust reovim_upcall_l5i_edit_cursor_down_inner, (a: &mut LiveWindowMut<'_>, b: N, c: B), ie::motion::move_down(a, b, c));
e!(rust reovim_upcall_l5i_edit_cursor_up_inner, (a: &mut LiveWindowMut<'_>, b: N, c: B), ie::motion::move_up(a, b, c));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_buf_open_scriptin(name: &core::ffi::CStr) -> B {
    ib::reovim_open_scriptin(name)
}
e!(
    safe reovim_upcall_l5i_buf_close_all_scripts,
    (),
    ib::reovim_close_all_scripts()
);
e!(safe reovim_upcall_l5i_os_input_start, (), ios::input_start());
#[unsafe(export_name = "reovim_upcall_l5i_buf_command_key_line")]
pub fn reovim_upcall_l5i_buf_command_key_line() -> Option<reovim_base::line_source::SourceLine> {
    ib::command_key_line()
}
#[unsafe(export_name = "reovim_upcall_l5i_buf_insert_typeahead")]
pub fn reovim_upcall_l5i_buf_insert_typeahead(
    keys: &[u8],
    noremap: i32,
    offset: usize,
    not_typed: bool,
    silent: bool,
) -> bool {
    ib::insert_typeahead(keys, noremap, offset, not_typed, silent)
}
#[unsafe(export_name = "reovim_upcall_l5i_compl_find_word_start")]
pub fn reovim_upcall_l5i_compl_find_word_start(text: &[u8]) -> usize {
    ic::find_word_start_bytes(text)
}
#[unsafe(export_name = "reovim_upcall_l5i_compl_find_word_end")]
pub fn reovim_upcall_l5i_compl_find_word_end(text: &[u8]) -> usize {
    ic::find_word_end_bytes(text)
}
#[unsafe(export_name = "reovim_upcall_l5i_compl_add_infercase")]
pub fn reovim_upcall_l5i_compl_add_infercase(
    text: &[u8],
    len: usize,
    ignore_case: bool,
    filename: Option<&[u8]>,
    direction: i32,
    continuation: bool,
    score: i32,
) -> i32 {
    ic::ins_compl_add_infercase_bytes(
        text,
        len,
        ignore_case,
        filename,
        direction,
        continuation,
        score,
    )
}
