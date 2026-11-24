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
const KEY_NONE: i32 = 0;
const KEY_ENTER: i32 = 1;
const KEY_TAB: i32 = 2;
const KEY_BACKSPACE: i32 = 3;
const KEY_ESCAPE: i32 = 4;
const KEY_UP: i32 = 5;
const KEY_DOWN: i32 = 6;
const KEY_LEFT: i32 = 7;
const KEY_RIGHT: i32 = 8;
const KEY_INS: i32 = 9;
const KEY_DEL: i32 = 10;
const KEY_HOME: i32 = 11;
const KEY_END: i32 = 12;
const KEY_PAGEUP: i32 = 13;
const KEY_PAGEDOWN: i32 = 14;
const KEY_FUNCTION_0: i32 = 256;
const KEY_KP_0: i32 = 512;
const KEY_KP_1: i32 = 513;
const KEY_KP_2: i32 = 514;
const KEY_KP_3: i32 = 515;
const KEY_KP_4: i32 = 516;
const KEY_KP_5: i32 = 517;
const KEY_KP_6: i32 = 518;
const KEY_KP_7: i32 = 519;
const KEY_KP_8: i32 = 520;
const KEY_KP_9: i32 = 521;
const KEY_KP_MULT: i32 = 522;
const KEY_KP_PLUS: i32 = 523;
const KEY_KP_MINUS: i32 = 525;
const KEY_KP_PERIOD: i32 = 526;
const KEY_KP_DIVIDE: i32 = 527;
const KEY_KP_ENTER: i32 = 528;

unsafe extern "C" fn reovim_terminal_convert_modifiers(key: *mut i32, modifiers: *mut i32) {
    unsafe {
        if *(&raw mut crate::startup::globals_retired::mod_mask).cast::<i32>() & 2 != 0 {
            *modifiers |= 1;
        }
        if *(&raw mut crate::startup::globals_retired::mod_mask).cast::<i32>() & 4 != 0 {
            *modifiers |= 4;
            if *(&raw mut crate::startup::globals_retired::mod_mask).cast::<i32>() & 2 == 0
                && (65..=90).contains(&*key)
            {
                *key += 32;
            }
        }
        if *(&raw mut crate::startup::globals_retired::mod_mask).cast::<i32>() & 8 != 0 {
            *modifiers |= 2;
        }
        if *key < 0 {
            *modifiers |= match termcap(*key) {
                (b'k', b'B')
                | (253, 4)
                | (253, 5)
                | (b'#', b'4')
                | (b'%', b'i')
                | (b'#', b'2')
                | (b'*', b'7')
                | (253, 6..=17) => 1,
                (253, b'U') | (253, b'V') | (253, b'W') | (253, b'X') => 4,
                _ => 0,
            };
        }
    }
}
unsafe extern "C" fn reovim_terminal_convert_key(key: *mut i32, modifiers: *mut i32) -> i32 {
    unsafe {
        reovim_terminal_convert_modifiers(key, modifiers);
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
            (b'k', b'B') => KEY_TAB,
            (253, 4) | (b'k', b'u') => KEY_UP,
            (253, 5) | (b'k', b'd') => KEY_DOWN,
            (b'#', b'4') | (253, b'U') | (b'k', b'l') => KEY_LEFT,
            (b'%', b'i') | (253, b'V') | (b'k', b'r') => KEY_RIGHT,
            (b'k', b'I') => KEY_INS,
            (b'k', b'D') => KEY_DEL,
            (b'#', b'2') | (253, b'W') | (b'k', b'h') => KEY_HOME,
            (b'*', b'7') | (253, b'X') | (b'@', b'7') => KEY_END,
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
            (b'k', n @ b'1'..=b'9') => KEY_FUNCTION_0 + 1 + i32::from(n - b'1'),
            (b'F', n @ b'1'..=b'9') => KEY_FUNCTION_0 + 11 + i32::from(n - b'1'),
            (b'F', n @ b'A'..=b'Z') => KEY_FUNCTION_0 + 20 + i32::from(n - b'A'),
            (b'F', n @ b'a'..=b'r') => KEY_FUNCTION_0 + 46 + i32::from(n - b'a'),
            (b'k', b';') => KEY_FUNCTION_0 + 10,
            (253, n @ 6..=17) => KEY_FUNCTION_0 + 1 + i32::from(n - 6),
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
use crate::ffi::vterm::{
    vterm_keyboard_key, vterm_keyboard_unichar, vterm_mouse_button, vterm_mouse_move,
};

pub(super) unsafe extern "C" fn reovim_terminal_send_key(term: Terminal, mut c: i32) {
    unsafe {
        if c == K_ZERO {
            c = 0;
        }
        let mut modifiers = 0;
        let key = reovim_terminal_convert_key(&raw mut c, &raw mut modifiers);
        if key != KEY_NONE {
            vterm_keyboard_key(vt(term), key, modifiers);
        } else if c >= 0 {
            vterm_keyboard_unichar(vt(term), c as u32, modifiers);
        }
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
        vterm_mouse_move(vt(term), row, col, modifiers);
        if button != 0 {
            vterm_mouse_button(vt(term), button, pressed, modifiers);
        }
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
            *(&raw mut crate::startup::globals_retired::mouse_grid).cast::<i32>(),
            *(&raw mut crate::startup::globals_retired::mouse_row).cast::<i32>(),
            *(&raw mut crate::startup::globals_retired::mouse_col).cast::<i32>(),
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
                        reovim_terminal_convert_modifiers(&raw mut c, &raw mut modifiers);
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
                let save = *(&raw mut crate::startup::globals_retired::curwin).cast::<Terminal>();
                *(&raw mut crate::startup::globals_retired::curwin).cast::<Terminal>() = win;
                *CURBUF = win_buf;
                let mut op: OperatorArguments = core::mem::zeroed();
                let mut cmd: Command = core::mem::zeroed();
                clear_oparg((&raw mut op).cast());
                cmd.operator = &raw mut op;
                cmd.character = c;
                cmd.argument = dir;
                do_mousescroll(&raw mut cmd);
                write(
                    *(&raw mut crate::startup::globals_retired::curwin).cast::<Terminal>(),
                    h.redraw,
                    true,
                );
                *(&raw mut crate::startup::globals_retired::curwin).cast::<Terminal>() = save;
                *CURBUF = read(
                    *(&raw mut crate::startup::globals_retired::curwin).cast::<Terminal>(),
                    h.buffer,
                );
                redraw_later(win, h.invalid);
                (h.invalidate)(term, -1, -1);
                return win
                    == *(&raw mut crate::startup::globals_retired::curwin).cast::<Terminal>();
            }
            if c == K_LEFTRELEASE && own {
                return false;
            }
        }
        if c == K_MOUSEMOVE {
            return false;
        }
        let len = ins_char_typebuf(
            *(&raw mut crate::startup::globals_retired::vgetc_char).cast::<i32>(),
            *(&raw mut crate::startup::globals_retired::vgetc_mod_mask).cast::<i32>(),
            true,
        );
        if *(&raw mut crate::startup::globals_retired::KeyTyped).cast::<bool>() {
            ungetchars(len);
        }
        true
    }
}
