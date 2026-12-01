//! Bracket motions and Normal-mode spell word commands.
use super::*;
use crate::{cursor::mouse::control::Command, input::buffer, search::patterns, spell::navigation};

unsafe fn nv_bracket_block(h: &NormalHost, cap: *mut Command, old: *const Position) {
    unsafe {
        let oa = (*cap).operator;
        if (*cap).next == i32::from(b'*') {
            (*cap).next = i32::from(b'/');
        }
        let backward = (*cap).character == i32::from(b'[');
        let method = matches!(u8::try_from((*cap).next), Ok(b'm' | b'M'));
        let brace = if backward { b'{' } else { b'}' };
        let target = if method {
            i32::from(brace)
        } else {
            (*cap).next
        };
        let search = &raw const crate::search::patterns::retired::reovim_search_host;
        let find = || {
            let p = patterns::reovim_findmatchlimit(
                oa.cast(),
                target,
                if backward { 1 } else { 2 },
                0,
                search,
            );
            p.as_ref().copied()
        };
        let mut last = None;
        let mut previous = None;
        for _ in 0..if method { 9999 } else { (*cap).count_one } {
            let Some(pos) = find() else {
                if last.is_none() && !method {
                    clearopbeep(h, oa.cast());
                }
                break;
            };
            previous = last;
            last = Some(pos);
            *cursor(h) = pos;
        }
        *cursor(h) = *old;

        let mut destination = last;
        if method {
            // [m and ]M need one fewer search when already inside a method.
            let near = backward == ((*cap).next == i32::from(b'm'));
            let mut count = (*cap).count_one;
            destination = previous;
            if let Some(pos) = previous {
                *cursor(h) = pos;
                count -= i32::from(near);
            }
            while count > 0 {
                let stepped = if backward {
                    crate::value::textobject_retired::dec(cursor(h))
                } else {
                    crate::value::textobject_retired::inc(cursor(h))
                };
                if stepped < 0 {
                    if destination.is_none() {
                        clearopbeep(h, oa.cast());
                    }
                    break;
                }
                let c = crate::value::normal_mode::retired::gchar_cursor();
                if c != i32::from(b'{') && c != i32::from(b'}') {
                    continue;
                }
                if (c == target && near) || (count == 1 && !near) {
                    last = Some(*cursor(h));
                    destination = last;
                    break;
                }
                if last.is_none() {
                    last = Some(*cursor(h));
                    destination = last;
                } else {
                    destination = find();
                    let Some(pos) = destination else { break };
                    *cursor(h) = pos;
                }
                count -= 1;
            }
            *cursor(h) = *old;
            if destination.is_none() && last.is_some() {
                clearopbeep(h, oa.cast());
            }
        }
        if let Some(pos) = destination {
            crate::value::normal_mode::retired::setpcmark();
            *cursor(h) = pos;
            set_curswant_later(h, true);
            if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
                && (*oa).operation == OP_NOP
            {
                crate::value::normal_mode::retired::foldOpenCursor();
            }
        }
    }
}
export!(reovim_nv_bracket_block,nv_bracket_block,(cap:*mut Command,old:*const Position)->());

unsafe fn nv_brackets(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let oa = (*cap).operator;
        (*oa).motion = MT_CHAR_WISE;
        (*oa).inclusive = false;
        let old = *cursor(h);
        (*cursor(h)).extra = 0;
        let backwards = (*cap).character == i32::from(b'[');
        let direction = if backwards { BACKWARD } else { FORWARD };
        let code = (*cap).next;
        let key = u8::try_from(code).unwrap_or(0);
        let count = (*cap).count_one;
        match key {
            b'f' => ex_commands::nv_gotofile(h, cap),
            b'i' | b'I' | 9 | b'd' | b'D' | 4 => {
                let mut word = ptr::null_mut();
                let len = ident::find_ident_under_cursor(h, &mut word, 1, ptr::null_mut());
                if len == 0 {
                    clearop(h, oa.cast());
                } else {
                    // The path search can replace the buffer containing the identifier.
                    let mut pattern = core::slice::from_raw_parts(word, len).to_vec();
                    pattern.push(0);
                    let action = if key.is_ascii_uppercase() {
                        4
                    } else if key.is_ascii_lowercase() {
                        1
                    } else {
                        2
                    };
                    let start = if backwards { 1 } else { (*cursor(h)).line + 1 };
                    patterns::reovim_find_pattern_in_path(
                        pattern.as_mut_ptr(),
                        0,
                        len,
                        true,
                        (*cap).count == 0 && !key.is_ascii_uppercase(),
                        if key & 15 == 4 { 2 } else { 1 },
                        count,
                        action,
                        start,
                        i32::MAX,
                        false,
                        false,
                        h.path_search(),
                    );
                    set_curswant_later(h, true);
                }
            }
            b'{' | b'(' if backwards => nv_bracket_block(h, cap, &old),
            b'}' | b')' if !backwards => nv_bracket_block(h, cap, &old),
            b'*' | b'/' | b'#' | b'm' | b'M' => nv_bracket_block(h, cap, &old),
            b'[' | b']' => {
                let flag = if code == (*cap).character { b'{' } else { b'}' };
                set_curswant_later(h, true);
                let both = (*oa).operation != OP_NOP && (*cap).argument == FORWARD && flag == b'{';
                if !crate::value::textobject::reovim_findpar(
                    &raw mut (*oa).inclusive,
                    (*cap).argument,
                    count,
                    i32::from(flag),
                    both,
                ) {
                    clearopbeep(h, oa.cast());
                } else if (*oa).operation == OP_NOP {
                    crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
                    if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
                        && (*oa).operation == OP_NOP
                    {
                        crate::value::normal_mode::retired::foldOpenCursor();
                    }
                }
            }
            b'p' | b'P' => visual_commands::nv_put_opt(h, cap, true),
            b'\'' | b'`' => {
                use crate::value::marks;
                let marks = (*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>())
                .marks_host();
                let beginning = key == b'\'';
                let mut mark =
                    marks::reovim_pos_to_mark(*h.current_buf(), ptr::null_mut(), *cursor(h), marks);
                for _ in 0..count {
                    let next = marks::reovim_getnextmark(
                        &raw mut (*mark).position,
                        direction,
                        i32::from(beginning),
                        marks,
                    );
                    if next.is_null() {
                        break;
                    }
                    mark = next;
                }
                nv_mark_move_to(h, cap.cast(), 2 | i32::from(beginning), mark.cast());
            }
            b'z' | b'c' => {
                let moved = if key == b'z' {
                    crate::value::normal_mode::retired::foldMoveTo(false, direction, count)
                } else {
                    crate::value::normal_mode::retired::diff_move_to(direction, count)
                };
                if moved == 0 {
                    clearopbeep(h, oa.cast());
                }
            }
            b'r' | b's' | b'S' => {
                crate::value::normal_mode::retired::setpcmark();
                let kind = match key {
                    b's' => 0,
                    b'r' => 2,
                    _ => 1,
                };
                for _ in 0..count {
                    if navigation::reovim_spell_navigation_move(
                        *h.current_win(),
                        direction,
                        kind,
                        false,
                        ptr::null_mut(),
                        h.spell_navigation(),
                    ) == 0
                    {
                        clearopbeep(h, oa.cast());
                        break;
                    }
                    set_curswant_later(h, true);
                }
                if (*oa).operation == OP_NOP
                    && crate::value::normal_mode::retired::callbacks::fdo_has(
                        *h.fdo_ids().add(FDO_SEARCH),
                    )
                    && crate::value::normal_mode::retired::callbacks::key_typed()
                {
                    crate::value::normal_mode::retired::foldOpenCursor();
                }
            }
            _ if (super::RIGHT_RELEASE as i32..=super::LEFT_MOUSE as i32).contains(&code) => {
                crate::cursor::mouse::click::reovim_do_mouse(
                    oa,
                    code,
                    direction,
                    count,
                    true,
                    h.mouse_click(),
                );
            }
            _ => clearopbeep(h, oa.cast()),
        }
    }
}
export!(reovim_nv_brackets,nv_brackets,(cap:*mut Command)->());

pub(super) unsafe fn nv_zg_zw(h: &NormalHost, cap: *mut Command, mut key: i32) -> i32 {
    unsafe {
        let oa = (*cap).operator;
        let undo = key == i32::from(b'u');
        if undo {
            let b = &*crate::input::state::state_hf::buffers();
            *crate::input::buffer::buffer_hf::no_mapping() += 1;
            *crate::input::buffer::buffer_hf::allow_keys() += 1;
            key = crate::input::reader::language(
                buffer::reovim_plain_vgetc(b),
                true,
                &*crate::input::reader::rh_hf::mapping(),
            );
            *crate::input::buffer::buffer_hf::no_mapping() -= 1;
            *crate::input::buffer::buffer_hf::allow_keys() -= 1;
            showcmd::add_to_showcmd(h, key);
            if !matches!(u8::try_from(key), Ok(b'g' | b'G' | b'w' | b'W')) {
                clearopbeep(h, oa.cast());
                return 1;
            }
        }
        if checkclearop(h, oa.cast()) {
            return 1;
        }
        let mut word = ptr::null_mut();
        let mut len = 0;
        if *h.visual_active() && !visual_commands::get_visual_text(h, cap, &mut word, &mut len) {
            return 0;
        }
        if word.is_null() {
            let old = *cursor(h);
            let off = (*(*h.messages()).options()).completion_error_off();
            *off += 1;
            len = navigation::reovim_spell_navigation_move(
                *h.current_win(),
                FORWARD,
                0,
                true,
                ptr::null_mut(),
                h.spell_navigation(),
            );
            *off -= 1;
            if len != 0 && (*cursor(h)).col <= old.col {
                word = crate::value::normal_mode::retired::ml_get_pos(cursor(h));
            }
            *cursor(h) = old;
        }
        if word.is_null() {
            len = ident::find_ident_under_cursor(h, &mut word, 1, ptr::null_mut());
            if len == 0 {
                return 0;
            }
        }
        let bad = matches!(u8::try_from(key), Ok(b'w' | b'W'));
        let index = if matches!(u8::try_from(key), Ok(b'G' | b'W')) {
            0
        } else {
            (*cap).count_one
        };
        crate::spell::wordlist::reovim_spell_wordlist_add(
            word,
            len as i32,
            i32::from(bad),
            index,
            undo,
        );
        1
    }
}
export!(reovim_nv_zg_zw,nv_zg_zw,(cap:*mut Command,key:i32)->i32);
