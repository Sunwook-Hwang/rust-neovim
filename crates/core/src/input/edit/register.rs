//! Insert-register dispatch connects Rust register lookup, replay and undo boundaries.
use super::cursor;
use crate::input::{buffer, register};
use core::ptr;
#[repr(C)]
pub struct RegisterInsertHost {
    pub beep_flags: u32,
}
impl RegisterInsertHost {
    #[inline]
    pub(crate) unsafe fn end_visual(&self) {
        unsafe {
            crate::value::normal_mode::reovim_end_visual_mode(crate::host_tables::normal_mode())
        }
    }
}
/// # Safety
/// Insert/register state and callbacks obey Native ownership, undo and reentry ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_reg(host: *const RegisterInsertHost) {
    unsafe {
        let h = &*host;
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        let mut redraw = false;
        let mut literal = 0;
        let visual = *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>();
        *(&raw mut crate::input::edit::retired::pc_status).cast::<i32>() = 0;
        if t.redrawing() && !buffer::reovim_char_avail(b) {
            super::redraw::reovim_ins_redraw(false, t.redraw);
            super::ui::reovim_edit_putchar(
                34,
                true,
                (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                    .cast::<crate::input::edit::ui::InsertUiHost>(),
            );
            t.show_character(18);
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
            t.show_character(literal);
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
            t.check_cursor(*b.current_window);
        }
        if name == 0
            || !register::reovim_valid_yank_reg(
                name,
                false,
                (&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>(),
            )
        {
            m.beep(h.beep_flags);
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
                m.beep(h.beep_flags);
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
        t.clear_show();
        if !visual && *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>() {
            h.end_visual();
        }
    }
}
