//! Translate Neovim terminal-mode keys and mouse input into libvterm events.
use super::*;
use crate::{
    cursor::{
        mouse::{
            control::{Command, do_mousescroll},
            mouse_find_win_inner,
        },
        viewport::win_col_off,
    },
    input::buffer::{OperatorArguments, ins_char_typebuf, ungetchars},
    screen::redraw_later,
    value::operators::direct::clear_oparg,
};

const fn key(first: u8, second: u8) -> i32 {
    -(first as i32 + ((second as i32) << 8))
}
fn termcap(code: i32) -> (u8, u8) {
    let bytes = code.wrapping_neg() as u32;
    (bytes as u8, (bytes >> 8) as u8)
}
const K_LEFTDRAG: i32 = key(253, b'-');
const K_LEFTMOUSE: i32 = key(253, b',');
const K_LEFTRELEASE: i32 = key(253, b'.');
const K_MIDDLEDRAG: i32 = key(253, b'0');
const K_MIDDLEMOUSE: i32 = key(253, b'/');
const K_MIDDLERELEASE: i32 = key(253, b'1');
const K_RIGHTDRAG: i32 = key(253, b'3');
const K_RIGHTMOUSE: i32 = key(253, b'2');
const K_RIGHTRELEASE: i32 = key(253, b'4');
const K_X1DRAG: i32 = key(253, b'Z');
const K_X1MOUSE: i32 = key(253, b'Y');
const K_X1RELEASE: i32 = key(253, b'[');
const K_X2DRAG: i32 = key(253, b']');
const K_X2MOUSE: i32 = key(253, b'\\');
const K_X2RELEASE: i32 = key(253, b'^');
const K_MOUSEDOWN: i32 = key(253, b'K');
const K_MOUSEUP: i32 = key(253, b'L');
const K_MOUSELEFT: i32 = key(253, b'M');
const K_MOUSERIGHT: i32 = key(253, b'N');
const K_MOUSEMOVE: i32 = key(253, b'd');
const K_ZERO: i32 = key(255, b'X');
use super::vterm::keyboard::{
    KEY_BACKSPACE, KEY_DEL, KEY_DOWN, KEY_END, KEY_ENTER, KEY_ESCAPE, KEY_FUNCTION_0, KEY_HOME,
    KEY_INS, KEY_KP_0, KEY_KP_1, KEY_KP_2, KEY_KP_3, KEY_KP_4, KEY_KP_5, KEY_KP_6, KEY_KP_7,
    KEY_KP_8, KEY_KP_9, KEY_KP_DIVIDE, KEY_KP_ENTER, KEY_KP_MINUS, KEY_KP_MULT, KEY_KP_PERIOD,
    KEY_KP_PLUS, KEY_LEFT, KEY_NONE, KEY_PAGEDOWN, KEY_PAGEUP, KEY_RIGHT, KEY_TAB, KEY_UP,
};

const fn empty_operator_args() -> OperatorArguments {
    let zero_pos = reovim_base::Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    OperatorArguments {
        operation: 0,
        register: 0,
        motion: 0,
        force: 0,
        use_register_one: false,
        inclusive: false,
        end_adjusted: false,
        start: zero_pos,
        end: zero_pos,
        cursor_start: zero_pos,
        line_count: 0,
        empty: false,
        visual: false,
        start_column: 0,
        end_column: 0,
        previous_operator_count: 0,
        previous_count: 0,
        exclude_whitespace: false,
    }
}

const fn empty_mouse_command(
    operator: *mut OperatorArguments,
    character: i32,
    argument: i32,
) -> Command {
    Command {
        operator,
        prefix: 0,
        character,
        next: 0,
        composing: [0u8; 32],
        composing_length: 0,
        extra: 0,
        operator_count: 0,
        count: 0,
        count_one: 0,
        argument,
        result: 0,
        search: core::ptr::null_mut(),
    }
}

/// Inverse of `simplify_key`: a modified special key such as `<S-Del>` becomes the plain
/// key plus its `MOD_MASK_*` bit, from the `modifier_keys_table` rows
/// (modifier, key bytes, plain key bytes). Neovim 5eb59f083b.
fn unsimplify_key(key: i32, mask: &mut i32) -> i32 {
    if key >= 0 {
        return key;
    }
    let code = termcap(key);
    crate::keycodes::retired::MODIFIER_KEYS
        .as_chunks::<5>()
        .0
        .iter()
        .take_while(|row| row[0] != 0)
        .find(|row| (row[1], row[2]) == code)
        .map_or(key, |row| {
            *mask |= i32::from(row[0]);
            self::key(row[3], row[4])
        })
}
fn convert_modifiers(key: &mut i32, mask: i32, modifiers: &mut i32) {
    if mask & 2 != 0 {
        *modifiers |= 1;
    }
    if mask & 4 != 0 {
        *modifiers |= 4;
        if mask & 2 == 0 && (65..=90).contains(key) {
            *key += 32;
        }
    }
    if mask & 8 != 0 {
        *modifiers |= 2;
    }
}
unsafe extern "C" fn reovim_terminal_convert_key(key: *mut i32, modifiers: *mut i32) -> u32 {
    unsafe {
        let mut mask = reovim_base::editor_globals::mod_mask();
        *key = unsimplify_key(*key, &mut mask);
        convert_modifiers(&mut *key, mask, &mut *modifiers);
        if *key >= 0 {
            return match *key {
                9 => KEY_TAB,
                13 => KEY_ENTER,
                27 => KEY_ESCAPE,
                _ => KEY_NONE,
            };
        }
        match termcap(*key) {
            (b'k', b'b') => KEY_BACKSPACE,
            (253, b'6') => KEY_TAB,
            (b'k', b'u') => KEY_UP,
            (b'k', b'd') => KEY_DOWN,
            (b'k', b'l') => KEY_LEFT,
            (b'k', b'r') => KEY_RIGHT,
            (b'k', b'I') => KEY_INS,
            (b'k', b'D') => KEY_DEL,
            (b'k', b'h') => KEY_HOME,
            (b'@', b'7') => KEY_END,
            (b'k', b'P') => KEY_PAGEUP,
            (b'k', b'N') => KEY_PAGEDOWN,
            (b'K', b'C') | (253, b'O') => KEY_KP_0,
            (b'K', b'D') | (b'K', b'4') => KEY_KP_1,
            (b'K', b'E') | (b'K', b'd') => KEY_KP_2,
            (b'K', b'F') | (b'K', b'5') => KEY_KP_3,
            (b'K', b'G') | (b'K', b'l') => KEY_KP_4,
            (b'K', b'H') | (b'K', b'2') => KEY_KP_5,
            (b'K', b'I') | (b'K', b'r') => KEY_KP_6,
            (b'K', b'J') | (b'K', b'1') => KEY_KP_7,
            (b'K', b'K') | (b'K', b'u') => KEY_KP_8,
            (b'K', b'L') | (b'K', b'3') => KEY_KP_9,
            (253, b'P') | (b'K', b'B') => KEY_KP_PERIOD,
            (b'K', b'A') => KEY_KP_ENTER,
            (b'K', b'6') => KEY_KP_PLUS,
            (b'K', b'7') => KEY_KP_MINUS,
            (b'K', b'9') => KEY_KP_MULT,
            (b'K', b'8') => KEY_KP_DIVIDE,
            (b'k', n @ b'1'..=b'9') => KEY_FUNCTION_0 + 1 + u32::from(n - b'1'),
            (b'F', n @ b'1'..=b'9') => KEY_FUNCTION_0 + 11 + u32::from(n - b'1'),
            (b'F', n @ b'A'..=b'Z') => KEY_FUNCTION_0 + 20 + u32::from(n - b'A'),
            (b'F', n @ b'a'..=b'r') => KEY_FUNCTION_0 + 46 + u32::from(n - b'a'),
            (b'k', b';') => KEY_FUNCTION_0 + 10,
            _ => KEY_NONE,
        }
    }
}
#[repr(C)]
pub(super) struct Mouse {
    pub(super) buffer: usize,
    pub(super) height: usize,
    pub(super) width: usize,
    pub(super) winbar: usize,
    pub(super) redraw: usize,
    pub(super) forward: usize,
    pub(super) invalid: i32,
    pub(super) scroll_up: i32,
    pub(super) scroll_down: i32,
    pub(super) scroll_left: i32,
    pub(super) scroll_right: i32,
    pub(super) invalidate: unsafe extern "C" fn(Terminal, i32, i32),
}

pub(super) unsafe extern "C" fn reovim_terminal_send_key(term: Terminal, mut c: i32) {
    unsafe {
        if c == K_ZERO {
            c = 0;
        }
        let mut modifiers = 0;
        let key = reovim_terminal_convert_key(&raw mut c, &raw mut modifiers);
        emulator::with(term, |vt, host| {
            vt.with_dispatch(host, |st, d| {
                if key != KEY_NONE {
                    st.keyboard_key(key, modifiers as u32, d);
                } else if c >= 0 {
                    st.keyboard_unichar(c as u32, modifiers as u32, d);
                }
            });
        });
    }
}
unsafe extern "C" fn reovim_terminal_mouse_action(
    term: Terminal,
    button: i32,
    row: i32,
    col: i32,
    pressed: bool,
    modifiers: i32,
) {
    unsafe {
        emulator::with(term, |vt, host| {
            vt.with_dispatch(host, |st, d| {
                st.mouse_move(row, col, modifiers as u32, d);
                if button != 0 {
                    st.mouse_button(button, pressed, modifiers as u32, d);
                }
            });
        });
    }
}
pub(super) fn button(c: i32) -> Option<(i32, bool)> {
    Some(match c {
        K_LEFTDRAG | K_LEFTMOUSE => (1, true),
        K_LEFTRELEASE => (1, false),
        K_MIDDLEDRAG | K_MIDDLEMOUSE => (2, true),
        K_MIDDLERELEASE => (2, false),
        K_RIGHTDRAG | K_RIGHTMOUSE => (3, true),
        K_RIGHTRELEASE => (3, false),
        K_X1DRAG | K_X1MOUSE => (8, true),
        K_X1RELEASE => (8, false),
        K_X2DRAG | K_X2MOUSE => (9, true),
        K_X2RELEASE => (9, false),
        K_MOUSEDOWN => (4, true),
        K_MOUSEUP => (5, true),
        K_MOUSELEFT => (7, true),
        K_MOUSERIGHT => (6, true),
        K_MOUSEMOVE => (0, false),
        _ => return None,
    })
}
pub(super) unsafe extern "C" fn reovim_terminal_send_mouse_event(
    term: Terminal,
    mut c: i32,
) -> bool {
    unsafe {
        let h = retired::mouse();
        let (mut grid, mut row, mut col) = (
            reovim_base::editor_globals::mouse_grid(),
            reovim_base::editor_globals::mouse_row(),
            reovim_base::editor_globals::mouse_col(),
        );
        let win = mouse_find_win_inner(&raw mut grid, &raw mut row, &raw mut col);
        if !win.is_null() {
            let win_buf: Terminal = read(win, h.buffer);
            let own = read::<Terminal>(win_buf, retired::transport().buf_term) == term;
            if !reovim_terminal_suspended(term)
                && reovim_terminal_running(term)
                && read::<bool>(term, h.forward)
                && own
                && row >= 0
                && (grid > 1 || row + read::<i32>(win, h.winbar) < read::<i32>(win, h.height))
            {
                let offset = win_col_off(win);
                if col >= offset && (grid > 1 || col < read::<i32>(win, h.width)) {
                    if let Some((button, pressed)) = button(c) {
                        let mut modifiers = 0;
                        convert_modifiers(
                            &mut c,
                            reovim_base::editor_globals::mod_mask(),
                            &mut modifiers,
                        );
                        reovim_terminal_mouse_action(
                            term,
                            button,
                            row,
                            col - offset,
                            pressed,
                            modifiers,
                        );
                    }
                    return false;
                }
            }
            let scroll = match c {
                K_MOUSEUP => Some(h.scroll_up),
                K_MOUSEDOWN => Some(h.scroll_down),
                K_MOUSELEFT => Some(h.scroll_left),
                K_MOUSERIGHT => Some(h.scroll_right),
                _ => None,
            };
            if let Some(dir) = scroll {
                let save = *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>();
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>() = win;
                *CURBUF = win_buf;
                let mut op = empty_operator_args();
                clear_oparg((&raw mut op).cast());
                let mut cmd = empty_mouse_command(&raw mut op, c, dir);
                do_mousescroll(&raw mut cmd);
                write(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<Terminal>(),
                    h.redraw,
                    true,
                );
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>() = save;
                *CURBUF = read(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<Terminal>(),
                    h.buffer,
                );
                redraw_later(win, h.invalid);
                (h.invalidate)(term, -1, -1);
                return win
                    == *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<Terminal>();
            }
            if c == K_LEFTRELEASE && own {
                return false;
            }
        }
        if c == K_MOUSEMOVE {
            return false;
        }
        let len = ins_char_typebuf(
            reovim_base::editor_globals::vgetc_char(),
            reovim_base::editor_globals::vgetc_mod_mask(),
            true,
        );
        if *crate::startup::globals_retired::KeyTyped
            .get()
            .cast::<bool>()
        {
            ungetchars(len);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_operator_args_and_mouse_command_without_unsafe() {
        let mut op = empty_operator_args();
        assert_eq!(op.operation, 0);
        assert_eq!(op.start.line, 0);
        assert!(!op.inclusive && !op.visual);

        let cmd = empty_mouse_command(&raw mut op, K_MOUSEUP, 7);
        assert_eq!(cmd.character, K_MOUSEUP);
        assert_eq!(cmd.argument, 7);
        assert!(cmd.search.is_null());
        assert_eq!(cmd.composing_length, 0);
    }
}
