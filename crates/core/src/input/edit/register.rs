//! Insert-register dispatch connects Rust register lookup, replay and undo boundaries.
use super::{cursor, text::InsertTextHost};
use crate::input::{buffer, register};
use core::ptr;
#[repr(C)]
pub struct RegisterInsertHost {
    pub text: *const InsertTextHost,
    pub registers: *const register::RegisterHost,
    pub no_sync: *mut i32,
    pub sync_once: *mut i32,
    pub stop: *const bool,
    pub beep_flags: u32,
    pub mapping_reader: *const crate::input::reader::MappingReaderHost,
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
        let t = &*h.text;
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        let mut redraw = false;
        let mut literal = 0;
        let visual = *l.visual;
        *t.put_status = 0;
        if t.redrawing() && !buffer::reovim_char_avail(b) {
            super::redraw::reovim_ins_redraw(false, t.redraw);
            super::ui::reovim_edit_putchar(34, true, t.ui);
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
        *h.no_sync += 1;
        if name == 61 {
            let saved = *cursor(e);
            *h.sync_once = 2;
            name = register::reovim_get_expr_register(h.registers);
            *cursor(e) = saved;
            t.check_cursor(*b.current_window);
        }
        if name == 0 || !register::reovim_valid_yank_reg(name, false, h.registers) {
            m.beep(h.beep_flags);
            redraw = true;
        } else {
            let source = register::reovim_get_yank_register(name, 0, h.registers);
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
                    (*h.registers).put_host,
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
                    (*h.registers).put_host,
                );
            } else if register::reovim_insert_reg(name, ptr::null_mut(), literal != 0, h.registers)
                == 0
            {
                m.beep(h.beep_flags);
                redraw = true;
            } else if *h.stop {
                redraw = true;
            }
        }
        *h.no_sync -= 1;
        if *h.sync_once == 1 {
            *e.need_undo.cast_mut() = true;
        }
        *h.sync_once = 0;
        if redraw || buffer::reovim_stuff_empty(b) {
            super::ui::reovim_edit_unputchar(t.ui);
        }
        t.clear_show();
        if !visual && *l.visual {
            h.end_visual();
        }
    }
}
