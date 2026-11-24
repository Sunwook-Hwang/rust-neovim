//! Insert-register dispatch connects Rust register lookup, replay and undo boundaries.
use super::cursor;
use crate::input::{buffer, register};
use core::ptr;
/// `kOptBoFlagRegister`.
pub(crate) const BEEP_FLAGS: u32 = 32768;
#[inline]
pub(crate) unsafe fn end_visual() {
    unsafe { crate::value::normal_mode::reovim_end_visual_mode(crate::host_tables::normal_mode()) }
}
/// # Safety
/// Insert/register state and callbacks obey Native ownership, undo and reentry ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_reg(_host: *const core::ffi::c_void) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*e.buffers;
        let mut redraw = false;
        let mut literal = 0;
        let visual = *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>();
        *(&raw mut crate::input::edit::retired::pc_status).cast::<i32>() = 0;
        if crate::input::edit::text::redrawing() && !buffer::reovim_char_avail(b) {
            super::redraw::reovim_ins_redraw(
                false,
                (&raw const crate::input::edit::retired::reovim_insert_redraw_host),
            );
            super::ui::reovim_edit_putchar(
                34,
                true,
                (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                    .cast::<crate::input::edit::ui::InsertUiHost>(),
            );
            crate::input::edit::text::show_character(18);
        }
        *b.no_mapping += 1;
        *b.allow_keys += 1;
        let mut name = crate::input::reader::language(
            buffer::reovim_plain_vgetc(b),
            true,
            &*super::retired::mapping_reader(),
        );
        if matches!(name, 18 | 15 | 16) {
            literal = name;
            crate::input::edit::text::show_character(literal);
            name = crate::input::reader::language(
                buffer::reovim_plain_vgetc(b),
                true,
                &*super::retired::mapping_reader(),
            );
        }
        *b.no_mapping -= 1;
        *b.allow_keys -= 1;
        *(&raw mut crate::startup::globals_retired::no_u_sync).cast::<i32>() += 1;
        if name == 61 {
            let saved = *cursor(e);
            *(&raw mut crate::startup::globals_retired::u_sync_once).cast::<i32>() = 2;
            name = register::reovim_get_expr_register(
                (&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>(),
            );
            *cursor(e) = saved;
            crate::input::edit::text::check_cursor(*b.current_window);
        }
        if name == 0
            || !register::reovim_valid_yank_reg(
                name,
                false,
                (&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>(),
            )
        {
            crate::input::edit::movement::beep(BEEP_FLAGS);
            redraw = true;
        } else {
            let source = register::reovim_get_yank_register(
                name,
                0,
                (&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>(),
            );
            if matches!(literal, 15 | 16) {
                buffer::reovim_AppendCharToRedobuff(18, b);
                buffer::reovim_AppendCharToRedobuff(literal, b);
                buffer::reovim_AppendCharToRedobuff(name, b);
                register::put::reovim_do_put(
                    name,
                    ptr::null_mut(),
                    -1,
                    1,
                    if literal == 16 { 3 } else { 2 },
                    (*(&raw const crate::input::register::retired::reovim_register_host)
                        .cast::<crate::input::register::RegisterHost>())
                    .put_host,
                );
            } else if (*source).count > 1 && matches!(name,42|43|48..=57|65..=90|97..=122) {
                buffer::reovim_AppendCharToRedobuff(18, b);
                buffer::reovim_AppendCharToRedobuff(name, b);
                register::put::reovim_do_put(
                    name,
                    ptr::null_mut(),
                    -1,
                    1,
                    2,
                    (*(&raw const crate::input::register::retired::reovim_register_host)
                        .cast::<crate::input::register::RegisterHost>())
                    .put_host,
                );
            } else if register::reovim_insert_reg(
                name,
                ptr::null_mut(),
                literal != 0,
                (&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>(),
            ) == 0
            {
                crate::input::edit::movement::beep(BEEP_FLAGS);
                redraw = true;
            } else if *(&raw const crate::startup::globals_retired::stop_insert_mode).cast::<bool>()
            {
                redraw = true;
            }
        }
        *(&raw mut crate::startup::globals_retired::no_u_sync).cast::<i32>() -= 1;
        if *(&raw mut crate::startup::globals_retired::u_sync_once).cast::<i32>() == 1 {
            *e.need_undo.cast_mut() = true;
        }
        *(&raw mut crate::startup::globals_retired::u_sync_once).cast::<i32>() = 0;
        if redraw || buffer::reovim_stuff_empty(b) {
            super::ui::reovim_edit_unputchar(
                (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                    .cast::<crate::input::edit::ui::InsertUiHost>(),
            );
        }
        crate::input::edit::text::clear_show();
        if !visual && *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>() {
            end_visual();
        }
    }
}
