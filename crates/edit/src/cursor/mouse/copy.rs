//! Text that was selected by dragging the mouse goes to the clipboard of the screen when the button is let go. The
//! selection stays, and no register changes: `p` over a selection still puts what was yanked before.
#![forbid(unsafe_code)]

use crate::input::{clipboard, register};
use crate::value::Value;
use crate::value::expression::evaluator::{provider, region_builtins};
use crate::value::shared::{OwnedDict, OwnedList};
use core::cell::Cell;
use reovim_base::{
    Position,
    clipboard_screens::Selection,
    editor_globals,
    yank_register::{RegisterLine, YankRegister},
};
use std::rc::Rc;

/// The button of a key that only says where the mouse is.
const NO_BUTTON: i32 = 3;

thread_local! {
    /// The button is down and the mouse changed the selection since.
    static DRAGGED: Cell<bool> = const { Cell::new(false) };
}

/// Both ends of the selection and its mode, `v`, `V` or CTRL-V.
fn selection() -> Option<(Position, Position, i32)> {
    editor_globals::visual_active().then(|| {
        let start = editor_globals::VISUAL.get();
        let mode = editor_globals::visual_mode();
        (start, reovim_base::window_cursor::cursor(), mode)
    })
}

fn numbers((start, end, mode): (Position, Position, i32)) -> [i32; 7] {
    [
        start.line,
        start.col,
        start.extra,
        end.line,
        end.col,
        end.extra,
        mode,
    ]
}

/// Runs `act`, which does what the mouse key `key` means, and copies at the end of a drag.
pub(super) fn after<R>(key: i32, act: impl FnOnce() -> R) -> R {
    let before = selection();
    let result = act();
    let Some((button, click, drag)) =
        crate::keycodes::mouse_button((key.wrapping_neg() as u32 >> 8 & 255) as i32)
    else {
        return result;
    };
    let now = selection();
    if button == NO_BUTTON {
    } else if click {
        DRAGGED.set(false);
    } else if drag {
        if now.is_some() && now.map(numbers) != before.map(numbers) {
            DRAGGED.set(true);
        }
    } else if DRAGGED.replace(false)
        && let Some((start, end, mode)) = now
        && provider::screen_clipboard()
    {
        clipboard::screen::copy(Selection::Clipboard, Rc::new(selected(start, end, mode)));
    }
    result
}

/// The selected text, as `getregion()` gives it.
fn selected(start: Position, end: Position, mode: i32) -> YankRegister {
    let position = |at: Position| -> Value {
        let list = OwnedList::with_capacity(4);
        for number in [0, at.line, at.col + 1, at.extra] {
            list.append_number(number.into());
        }
        list.into()
    };
    let options = OwnedDict::new();
    options.add_bytes(b"type", &[mode as u8]);
    let mut lines = Value::unknown();
    region_builtins::reovim_region_strings(
        &mut [position(start), position(end), options.into()],
        &mut lines,
    );
    let lines: Vec<_> = lines.as_list().map_or_else(Vec::new, |lines| {
        let line =
            |line: &Value| RegisterLine::new(line.as_text().map_or(b"", core::ffi::CStr::to_bytes));
        lines.read().iter().map(line).collect()
    });
    let motion = match mode {
        86 => 1,
        22 => 2,
        _ => 0,
    };
    let mut register = YankRegister::new(motion, 0, 0, lines);
    register::widen_block(&mut register);
    register
}
