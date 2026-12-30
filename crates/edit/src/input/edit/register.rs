//! Insert-register dispatch connects Rust register lookup, replay and undo boundaries.
use super::cursor;
use crate::input::{buffer, register};
use reovim_base::{registers, window_cursor::set_cursor};
/// `kOptBoFlagRegister`.
pub(crate) const BEEP_FLAGS: u32 = 32768;
pub(crate) use crate::value::normal_mode::reovim_end_visual_mode as end_visual;
/// Handle `<C-R>` register insertion in Insert mode.
pub fn reovim_ins_reg() {
    let mut redraw = false;
    let mut literal = 0;
    let visual = reovim_base::editor_globals::visual_active();
    super::with_edit_state(|s| s.put_char = super::PutCharState::None);
    if crate::input::edit::text::redrawing() && !buffer::reovim_char_avail() {
        super::redraw::reovim_ins_redraw(false);
        super::ui::reovim_edit_putchar(34, true);
        crate::input::edit::text::show_character(18);
    }
    let keys_as_typed = reovim_base::live_state::UnmappedKeys::enter();
    let mut name = crate::input::reader::language(buffer::reovim_plain_vgetc(), true);
    if matches!(name, 18 | 15 | 16) {
        literal = name;
        crate::input::edit::text::show_character(literal);
        name = crate::input::reader::language(buffer::reovim_plain_vgetc(), true);
    }
    drop(keys_as_typed);
    reovim_base::editor_globals::set_no_u_sync(reovim_base::editor_globals::no_u_sync() + 1);
    if name == 61 {
        let saved = cursor();
        reovim_base::editor_globals::set_u_sync_once(2);
        name = register::reovim_get_expr_register();
        set_cursor(saved);
        crate::input::edit::text::check_cursor(crate::cursor::curwin());
    }
    if name == 0 || !register::reovim_valid_yank_reg(name, false) {
        crate::input::edit::movement::beep(BEEP_FLAGS);
        redraw = true;
    } else {
        // The clipboard provider is asked once: a second answer can be another one, or none.
        let provided = register::provided_register(name).map(registers::get);
        let provided = provided.as_deref();
        let line_count = match provided {
            Some(register) => register.lines().len(),
            None => registers::shape(register::stored_register(name, 0)).lines,
        };
        if matches!(literal, 15 | 16) {
            buffer::reovim_append_char_to_redobuff(18);
            buffer::reovim_append_char_to_redobuff(literal);
            buffer::reovim_append_char_to_redobuff(name);
            register::put::do_put(name, provided, -1, 1, if literal == 16 { 3 } else { 2 });
        } else if line_count > 1 && matches!(name,42|43|48..=57|65..=90|97..=122) {
            buffer::reovim_append_char_to_redobuff(18);
            buffer::reovim_append_char_to_redobuff(name);
            register::put::do_put(name, provided, -1, 1, 2);
        } else if !register::insert_reg(name, provided, literal != 0) {
            crate::input::edit::movement::beep(BEEP_FLAGS);
            redraw = true;
        } else if reovim_base::editor_globals::stop_insert_mode() {
            redraw = true;
        }
    }
    reovim_base::editor_globals::set_no_u_sync(reovim_base::editor_globals::no_u_sync() - 1);
    if reovim_base::editor_globals::u_sync_once() == 1 {
        super::with_edit_state(|s| s.ins_need_undo = true);
    }
    reovim_base::editor_globals::set_u_sync_once(0);
    if redraw || buffer::reovim_stuff_empty() {
        super::ui::reovim_edit_unputchar();
    }
    crate::input::edit::text::clear_show();
    if !visual && reovim_base::editor_globals::visual_active() {
        end_visual();
    }
}
