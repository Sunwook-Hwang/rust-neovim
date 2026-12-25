//! Normal r command, including literal keys, composing text and virtual columns.
use super::*;
use crate::{
    cursor::{self, mouse::control::Command},
    input::edit,
    storage::change,
};

pub fn reovim_nv_replace(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; cursor/buffer/redo globals are initialized.
    unsafe {
        if checkclearop(&mut cap.operator) {
            return;
        }
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
            clearopbeep(&mut cap.operator);
            return;
        }
        let mut literal = 0;
        if matches!(cap.next, 22 | 17) {
            cap.next = crate::value::normal_mode::retired::callbacks::literal();
            if cap.next <= 127 {
                literal = CTRL_V;
            }
        }
        let c = cap.next;
        if c < 0 {
            clearopbeep(&mut cap.operator);
            return;
        }
        if reovim_base::editor_globals::visual_active() {
            reovim_base::editor_globals::set_got_int(false);
            if literal != 0 {
                cap.next = match c {
                    13 => -1,
                    10 => -2,
                    _ => c,
                };
            }
            nv_operator(cap);
            return;
        }
        let count = cap.count_one;
        if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            if !crate::value::normal_mode::retired::callbacks::save_cursor() {
                return;
            }
            let chr = crate::value::normal_mode::retired::gchar_cursor();
            if matches!(chr, 0 | 9) {
                let col = cursor::reovim_getviscol();
                cursor::reovim_coladvance_force(if chr == 0 { col + count } else { col });
                if chr == 0 {
                    update_cursor(|pos| pos.col -= count);
                }
            }
        }
        if (cursor::reovim_get_cursor_pos_len() as usize) < count as u32 as usize
            || crate::value::normal_mode::retired::mb_charlen(
                crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
            ) < count
        {
            clearopbeep(&mut cap.operator);
            return;
        }
        if literal == 0
            && c == 9
            && (reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::EXPANDTAB)
                != 0
                || reovim_base::option_values::SMARTTAB.get())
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
            change::reovim_change_delete_characters(count, 0);
            crate::value::normal_mode::retired::stuffcharReadbuff(13);
            crate::value::normal_mode::retired::stuffcharReadbuff(27);
            invoke_edit(cap, 1, i32::from(b'r'), 0);
        } else {
            prep_redo(
                cap.operator.register,
                count,
                0,
                i32::from(b'r'),
                0,
                literal,
                0,
            );
            const BUF_OP_START: reovim_state::typed_refs::FieldOffset<
                reovim_state::typed_refs::BufferTag,
                Position,
            > = reovim_state::typed_refs::FieldOffset::new(7704);
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_buf(),
            )
            .field(BUF_OP_START) = cursor();
            let state = *crate::value::normal_mode::host::state();
            if cap.composing_length > 0 {
                crate::value::normal_mode::retired::AppendToRedobuff(
                    (&raw const cap.composing).cast(),
                );
            } else {
                crate::value::normal_mode::retired::AppendCharToRedobuff(c);
            }
            for _ in 0..count {
                *crate::value::normal_mode::host::state() = 0x110; // MODE_REPLACE
                if matches!(c, 5 | 25) {
                    let other = cursor().line + if c == 25 { -1 } else { 1 };
                    let copied = edit::text::reovim_ins_copychar(other);
                    if copied != 0 {
                        change::reovim_change_insert_character(copied);
                    } else {
                        update_cursor(|pos| pos.col += 1);
                    }
                } else if cap.composing_length != 0 {
                    change::reovim_change_insert_character_bytes(
                        (&raw mut cap.composing).cast(),
                        cap.composing_length as usize,
                    );
                } else {
                    change::reovim_change_insert_character(c);
                }
                *crate::value::normal_mode::host::state() = state;
            }
            update_cursor(|pos| pos.col -= 1);
            crate::value::normal_mode::retired::mb_adjust_cursor();
            const BUF_OP_END: reovim_state::typed_refs::FieldOffset<
                reovim_state::typed_refs::BufferTag,
                Position,
            > = reovim_state::typed_refs::FieldOffset::new(7728);
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_buf(),
            )
            .field(BUF_OP_END) = cursor();
            set_curswant_later(true);
            edit::reovim_set_last_insert(c);
        }
        crate::value::normal_mode::retired::foldUpdateAfterInsert();
    }
}
pub(super) use reovim_nv_replace as nv_replace;
