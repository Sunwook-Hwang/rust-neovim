//! Normal r command, including literal keys, composing text and virtual columns.
use super::*;
use crate::{
    cursor::{self, mouse::control::Command},
    input::edit,
    storage::change,
};

pub(super) unsafe fn nv_replace(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let oa = (*cap).operator;
        if checkclearop(h, oa.cast()) {
            return;
        }
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
            clearopbeep(h, oa.cast());
            return;
        }
        let mut literal = 0;
        if matches!((*cap).next, 22 | 17) {
            (*cap).next = crate::value::normal_mode::retired::callbacks::literal();
            if (*cap).next <= 127 {
                literal = CTRL_V;
            }
        }
        let c = (*cap).next;
        if c < 0 {
            clearopbeep(h, oa.cast());
            return;
        }
        if *h.visual_active() {
            *h.got_int() = false;
            if literal != 0 {
                (*cap).next = match c {
                    13 => -1,
                    10 => -2,
                    _ => c,
                };
            }
            nv_operator(h, cap.cast());
            return;
        }
        let count = (*cap).count_one;
        let _m = &*h.messages();
        let insert = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let edit = (&raw const crate::input::edit::retired::reovim_edit_host);
        let _view = &*(&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            if !crate::value::normal_mode::retired::callbacks::save_cursor() {
                return;
            }
            let chr = crate::value::normal_mode::retired::gchar_cursor();
            if matches!(chr, 0 | 9) {
                let mut context =
                    core::mem::MaybeUninit::<edit::text::CharacterSizeContext>::uninit();
                let col = cursor::reovim_getviscol(crate::host_tables::cursor());
                cursor::reovim_coladvance_force(
                    if chr == 0 { col + count } else { col },
                    context.as_mut_ptr().cast(),
                    crate::host_tables::cursor(),
                );
                if chr == 0 {
                    (*cursor(h)).col -= count;
                }
            }
        }
        if (cursor::reovim_get_cursor_pos_len(crate::host_tables::cursor()) as usize)
            < count as u32 as usize
            || crate::value::normal_mode::retired::mb_charlen(
                crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
            ) < count
        {
            clearopbeep(h, oa.cast());
            return;
        }
        if literal == 0
            && c == 9
            && (load::<i32>(*h.current_buf(), 10388_usize) != 0 || *h.smarttab() != 0)
        {
            crate::value::normal_mode::retired::stuffnumReadbuff(count);
            for key in [i32::from(b'R'), 9, 27] {
                crate::value::normal_mode::retired::stuffcharReadbuff(key);
            }
            return;
        }
        if !crate::value::normal_mode::retired::callbacks::save_cursor() {
            return;
        }
        if literal == 0 && matches!(c, 10 | 13) {
            change::reovim_change_delete_characters(
                count,
                0,
                (&raw const crate::storage::change::retired::reovim_storage_change_host),
            );
            crate::value::normal_mode::retired::stuffcharReadbuff(13);
            crate::value::normal_mode::retired::stuffcharReadbuff(27);
            invoke_edit(h, cap.cast(), 1, i32::from(b'r'), 0);
        } else {
            prep_redo(h, (*oa).register, count, 0, i32::from(b'r'), 0, literal, 0);
            *field::<Position>(*h.current_buf(), 7704_usize) = *cursor(h);
            let state = *h.state();
            if (*cap).composing_length > 0 {
                crate::value::normal_mode::retired::AppendToRedobuff(
                    (&raw const (*cap).composing).cast(),
                );
            } else {
                crate::value::normal_mode::retired::AppendCharToRedobuff(c);
            }
            for _ in 0..count {
                *h.state() = 0x110; // MODE_REPLACE
                if matches!(c, 5 | 25) {
                    let other = (*cursor(h)).line + if c == 25 { -1 } else { 1 };
                    let copied = edit::text::reovim_ins_copychar(other, insert);
                    if copied != 0 {
                        change::reovim_change_insert_character(copied, (&raw const crate::storage::change::retired::reovim_storage_change_host));
                    } else {
                        (*cursor(h)).col += 1;
                    }
                } else if (*cap).composing_length != 0 {
                    change::reovim_change_insert_character_bytes(
                        (&raw mut (*cap).composing).cast(),
                        (*cap).composing_length as usize,
                        (&raw const crate::storage::change::retired::reovim_storage_change_host),
                    );
                } else {
                    change::reovim_change_insert_character(
                        c,
                        (&raw const crate::storage::change::retired::reovim_storage_change_host),
                    );
                }
                *h.state() = state;
            }
            (*cursor(h)).col -= 1;
            crate::value::normal_mode::retired::mb_adjust_cursor();
            *field::<Position>(*h.current_buf(), 7728_usize) = *cursor(h);
            set_curswant_later(h, true);
            edit::reovim_set_last_insert(c, edit);
        }
        crate::value::normal_mode::retired::foldUpdateAfterInsert();
    }
}
export!(reovim_nv_replace,nv_replace,(cap:*mut Command)->());
