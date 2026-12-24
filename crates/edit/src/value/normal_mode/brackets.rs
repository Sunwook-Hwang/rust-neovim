//! Bracket motions and Normal-mode spell word commands.
use super::*;
use crate::{cursor::mouse::control::Command, input::buffer, search::patterns, spell::navigation};

fn nv_bracket_block(cap: &mut Command, old: Position) {
    // SAFETY: Single-threaded editor runtime; `curwin`/cursor/fold globals are initialized.
    unsafe {
        if cap.next == i32::from(b'*') {
            cap.next = i32::from(b'/');
        }
        let backward = cap.character == i32::from(b'[');
        let method = matches!(u8::try_from(cap.next), Ok(b'm' | b'M'));
        let brace = if backward { b'{' } else { b'}' };
        let target = if method { i32::from(brace) } else { cap.next };
        let find = |operator: &mut OperatorArguments| {
            patterns::find_match_limit(Some(operator), target, if backward { 1 } else { 2 }, 0)
        };
        let mut last = None;
        let mut previous = None;
        for _ in 0..if method { 9999 } else { cap.count_one } {
            let Some(pos) = find(&mut cap.operator) else {
                if last.is_none() && !method {
                    clearopbeep(&mut cap.operator);
                }
                break;
            };
            previous = last;
            last = Some(pos);
            *cursor() = pos;
        }
        *cursor() = old;

        let mut destination = last;
        if method {
            // [m and ]M need one fewer search when already inside a method.
            let near = backward == (cap.next == i32::from(b'm'));
            let mut count = cap.count_one;
            destination = previous;
            if let Some(pos) = previous {
                *cursor() = pos;
                count -= i32::from(near);
            }
            while count > 0 {
                let stepped = if backward {
                    crate::value::textobject_retired::dec(cursor())
                } else {
                    crate::value::textobject_retired::inc(cursor())
                };
                if stepped < 0 {
                    if destination.is_none() {
                        clearopbeep(&mut cap.operator);
                    }
                    break;
                }
                let c = crate::value::normal_mode::retired::gchar_cursor();
                if c != i32::from(b'{') && c != i32::from(b'}') {
                    continue;
                }
                if (c == target && near) || (count == 1 && !near) {
                    last = Some(*cursor());
                    destination = last;
                    break;
                }
                if last.is_none() {
                    last = Some(*cursor());
                    destination = last;
                } else {
                    destination = find(&mut cap.operator);
                    let Some(pos) = destination else { break };
                    *cursor() = pos;
                }
                count -= 1;
            }
            *cursor() = old;
            if destination.is_none() && last.is_some() {
                clearopbeep(&mut cap.operator);
            }
        }
        if let Some(pos) = destination {
            crate::value::normal_mode::retired::setpcmark();
            *cursor() = pos;
            set_curswant_later(true);
            if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
                && cap.operator.operation == OP_NOP
            {
                crate::value::normal_mode::retired::foldOpenCursor();
            }
        }
    }
}

pub fn reovim_nv_brackets(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; editor buffer/window/mark globals are initialized.
    unsafe {
        cap.operator.motion = MT_CHAR_WISE;
        cap.operator.inclusive = false;
        let old = *cursor();
        (*cursor()).extra = 0;
        let backwards = cap.character == i32::from(b'[');
        let direction = if backwards { BACKWARD } else { FORWARD };
        let code = cap.next;
        let key = u8::try_from(code).unwrap_or(0);
        let count = cap.count_one;
        match key {
            b'f' => ex_commands::nv_gotofile(cap),
            b'i' | b'I' | 9 | b'd' | b'D' | 4 => {
                let mut word = ptr::null_mut();
                let len = ident::find_ident_under_cursor(&mut word, 1, ptr::null_mut());
                if len == 0 {
                    clearop(&mut cap.operator);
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
                    let start = if backwards { 1 } else { (*cursor()).line + 1 };
                    patterns::reovim_find_pattern_in_path(
                        pattern.as_mut_ptr(),
                        0,
                        len,
                        true,
                        cap.count == 0 && !key.is_ascii_uppercase(),
                        if key & 15 == 4 { 2 } else { 1 },
                        count,
                        action,
                        start,
                        i32::MAX,
                        false,
                        false,
                    );
                    set_curswant_later(true);
                }
            }
            b'{' | b'(' if backwards => nv_bracket_block(cap, old),
            b'}' | b')' if !backwards => nv_bracket_block(cap, old),
            b'*' | b'/' | b'#' | b'm' | b'M' => nv_bracket_block(cap, old),
            b'[' | b']' => {
                let flag = if code == cap.character { b'{' } else { b'}' };
                set_curswant_later(true);
                let both =
                    cap.operator.operation != OP_NOP && cap.argument == FORWARD && flag == b'{';
                if !crate::value::textobject::reovim_findpar(
                    &raw mut cap.operator.inclusive,
                    cap.argument,
                    count,
                    i32::from(flag),
                    both,
                ) {
                    clearopbeep(&mut cap.operator);
                } else if cap.operator.operation == OP_NOP {
                    crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
                    if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
                        && cap.operator.operation == OP_NOP
                    {
                        crate::value::normal_mode::retired::foldOpenCursor();
                    }
                }
            }
            b'p' | b'P' => visual_commands::nv_put_opt(cap, true),
            b'\'' | b'`' => {
                use crate::value::marks;
                let beginning = key == b'\'';
                let mut mark = marks::reovim_pos_to_mark(
                    *crate::value::normal_mode::host::current_buf(),
                    ptr::null_mut(),
                    *cursor(),
                );
                for _ in 0..count {
                    let next = marks::reovim_getnextmark(
                        &raw mut (*mark).position,
                        direction,
                        i32::from(beginning),
                    );
                    if next.is_null() {
                        break;
                    }
                    mark = next;
                }
                nv_mark_move_to(cap, 2 | i32::from(beginning), Some(*mark));
            }
            b'z' | b'c' => {
                let moved = if key == b'z' {
                    crate::value::normal_mode::retired::foldMoveTo(false, direction, count)
                } else {
                    crate::value::normal_mode::retired::diff_move_to(direction, count)
                };
                if moved == 0 {
                    clearopbeep(&mut cap.operator);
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
                        *crate::value::normal_mode::host::current_win(),
                        direction,
                        kind,
                        false,
                        ptr::null_mut(),
                    ) == 0
                    {
                        clearopbeep(&mut cap.operator);
                        break;
                    }
                    set_curswant_later(true);
                }
                if cap.operator.operation == OP_NOP
                    && crate::value::normal_mode::retired::callbacks::fdo_has(
                        *crate::value::normal_mode::host::fdo_ids().add(FDO_SEARCH),
                    )
                    && reovim_base::editor_globals::key_typed()
                {
                    crate::value::normal_mode::retired::foldOpenCursor();
                }
            }
            _ if (super::RIGHT_RELEASE as i32..=super::LEFT_MOUSE as i32).contains(&code) => {
                crate::cursor::mouse::click::reovim_do_mouse(
                    Some(&mut cap.operator),
                    code,
                    direction,
                    count,
                    true,
                );
            }
            _ => clearopbeep(&mut cap.operator),
        }
    }
}

pub(super) fn nv_zg_zw(cap: &mut Command, mut key: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; spell/input globals are initialized.
    unsafe {
        let undo = key == i32::from(b'u');
        if undo {
            *crate::input::buffer::buffer_hf::no_mapping() += 1;
            reovim_base::editor_globals::adjust_allow_keys(1);
            key = crate::input::reader::language(buffer::reovim_plain_vgetc(), true);
            *crate::input::buffer::buffer_hf::no_mapping() -= 1;
            reovim_base::editor_globals::adjust_allow_keys(-1);
            showcmd::add_to_showcmd(key);
            if !matches!(u8::try_from(key), Ok(b'g' | b'G' | b'w' | b'W')) {
                clearopbeep(&mut cap.operator);
                return 1;
            }
        }
        if checkclearop(&mut cap.operator) {
            return 1;
        }
        let mut word = ptr::null_mut();
        let mut len = 0;
        if reovim_base::editor_globals::visual_active()
            && !visual_commands::get_visual_text(Some(cap), &mut word, &mut len)
        {
            return 0;
        }
        if word.is_null() {
            let old = *cursor();
            reovim_base::editor_globals::add_emsg_off(1);
            len = navigation::reovim_spell_navigation_move(
                *crate::value::normal_mode::host::current_win(),
                FORWARD,
                0,
                true,
                ptr::null_mut(),
            );
            reovim_base::editor_globals::add_emsg_off(-1);
            if len != 0 && (*cursor()).col <= old.col {
                word = crate::value::normal_mode::retired::ml_get_pos(cursor());
            }
            *cursor() = old;
        }
        if word.is_null() {
            len = ident::find_ident_under_cursor(&mut word, 1, ptr::null_mut());
            if len == 0 {
                return 0;
            }
        }
        let bad = matches!(u8::try_from(key), Ok(b'w' | b'W'));
        let index = if matches!(u8::try_from(key), Ok(b'G' | b'W')) {
            0
        } else {
            cap.count_one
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
