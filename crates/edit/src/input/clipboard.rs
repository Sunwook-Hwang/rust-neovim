//! Clipboard provider conversion and deferred batch ownership compose Rust register/value kernels.
pub mod screen;

use super::register::{self, YankRegister};
use crate::value::expression::evaluator::provider;
use crate::value::shared::OwnedList;
use crate::{
    allocation::{self},
    decoration::ApiString,
    value::{self, List, Value},
};
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use core::{ffi::CStr, ptr};
use reovim_base::{
    clipboard_screens::Selection,
    registers::{self, Slot},
    yank_register::RegisterLine,
};

static BATCH_CHANGE_COUNT: AtomicI32 = AtomicI32::new(0);
static CLIPBOARD_DELAY_UPDATE: AtomicBool = AtomicBool::new(false);
static CLIPBOARD_NEEDS_UPDATE: AtomicBool = AtomicBool::new(false);
static CLIPBOARD_DIDWARN: AtomicBool = AtomicBool::new(false);

const UNNAMED: u32 = 1;
const UNNAMED_PLUS: u32 = 2;
const MOTION_UNKNOWN: i32 = -1;
const MOTION_CHAR: i32 = 0;
const MOTION_LINE: i32 = 1;
const MOTION_BLOCK: i32 = 2;

use crate::message::reovim_redirecting as redirecting;

#[derive(Clone, Copy)]
enum ClipboardMessage {
    NoProvider,
    InvalidData,
}

fn clipboard_message(kind: ClipboardMessage) {
    match kind {
        ClipboardMessage::NoProvider => {
            crate::message::msg_cstr(
                c"clipboard: No provider. Try \":checkhealth\" or \":h clipboard\".",
                0,
            );
        }
        ClipboardMessage::InvalidData => {
            crate::message::emsg_cstr(c"clipboard: provider returned invalid data");
        }
    }
}

fn clipboard_provider(setting: bool, args: &OwnedList) -> Value {
    let method = if setting { c"set" } else { c"get" };
    provider::provider_call(c"clipboard", Some(method), Some(args), setting)
}

#[allow(non_upper_case_globals)]
pub static reovim_clipboard_host: u8 = 0;

#[inline]
fn cb_flags() -> u32 {
    reovim_base::editor_globals::CB_FLAGS.get()
}

/// Whether `""` is a system register, as 'clipboard' says.
pub(crate) fn unnamed_clipboard_active() -> bool {
    cb_flags() & (UNNAMED | UNNAMED_PLUS) != 0
}

/// Whether a yank, a drag of the mouse and `p` use the clipboard of the screen without being told to. Only until
/// 'clipboard' is given a value: then that says what goes there, as in nvim, also an empty one.
pub(crate) fn shared_by_default() -> bool {
    !reovim_base::editor_globals::clipboard_given() && provider::screen_clipboard()
}

/// The system register that `name` means now, if there is a clipboard; `name` becomes the one that
/// the provider is asked for.
pub(crate) fn clipboard_adjust(name: &mut i32, quiet: bool, writing: bool) -> Option<Slot> {
    let explicit = matches!(*name, 42 | 43);
    let flags = cb_flags();
    let implicit = *name == 0 && flags & (UNNAMED | UNNAMED_PLUS) != 0;
    if !explicit && !implicit {
        return None;
    }
    let has_provider = provider::provider_has(b"clipboard", false);
    if !has_provider {
        let is_redirecting = redirecting() != 0;
        if BATCH_CHANGE_COUNT.load(Ordering::Relaxed) <= 1
            && !quiet
            && (!CLIPBOARD_DIDWARN.load(Ordering::Relaxed) || (explicit && !is_redirecting))
        {
            CLIPBOARD_DIDWARN.store(true, Ordering::Relaxed);
            clipboard_message(ClipboardMessage::NoProvider);
        }
        return None;
    }
    if explicit {
        let star = *name == 42;
        let target = if star {
            Slot::SELECTION
        } else {
            Slot::CLIPBOARD
        };
        if writing && flags & (if star { UNNAMED } else { UNNAMED_PLUS }) != 0 {
            CLIPBOARD_NEEDS_UPDATE.store(false, Ordering::Relaxed);
        }
        return Some(target);
    }
    if writing && CLIPBOARD_DELAY_UPDATE.load(Ordering::Relaxed) {
        CLIPBOARD_NEEDS_UPDATE.store(true, Ordering::Relaxed);
        return None;
    }
    if !writing && CLIPBOARD_NEEDS_UPDATE.load(Ordering::Relaxed) {
        return None;
    }
    if flags & UNNAMED_PLUS != 0 {
        *name = if flags & UNNAMED != 0 && writing {
            34
        } else {
            43
        };
        Some(Slot::CLIPBOARD)
    } else {
        *name = 42;
        Some(Slot::SELECTION)
    }
}

/// Reads the clipboard into its register. `None` when `name` is not a system register now; false
/// when nothing usable came. The register is empty then, but keeps what this editor copied last
/// when it is a screen that did not tell.
pub(crate) fn clipboard_get(mut name: i32, quiet: bool) -> Option<(Slot, bool)> {
    let named = name != 0;
    let slot = clipboard_adjust(&mut name, quiet, false)?;
    let (register, success) = match Selection::of_register(name) {
        Some(selection) if provider::screen_clipboard() => {
            let Some(register) = screen::paste(selection, named, quiet) else {
                return Some((slot, false));
            };
            (register, true)
        }
        _ => {
            registers::clear(slot);
            provided_register(name as u8, registers::shape(slot).motion)
        }
    };
    registers::set(slot, register);
    Some((slot, success))
}

/// The answer of the provider for `name`. An empty register, whose type is `motion` unless the
/// answer had one, and false when it is not valid.
fn provided_register(name: u8, mut motion: i32) -> (YankRegister, bool) {
    let args = OwnedList::with_capacity(1);
    args.append_bytes(&[name]);
    let result = clipboard_provider(false, &args);
    let mut show_error = true;
    let asked = motion;
    let register = 'convert: {
        if result.kind() != 4 {
            if result.as_number() == Some(0) {
                show_error = false;
            }
            break 'convert None;
        }
        // Without a list the answer has no lines.
        let pair = result
            .as_list()
            .filter(|list| list.len() == 2)
            .and_then(|list| list.front().zip(list.find(1)))
            .filter(|(first, _)| first.kind() == 4);
        motion = MOTION_UNKNOWN;
        if let Some((_, kind)) = &pair {
            motion = match kind
                .as_text()
                .filter(|_| kind.kind() == 2)
                .map(CStr::to_bytes)
            {
                Some([]) => MOTION_UNKNOWN,
                Some(b"v" | b"c") => MOTION_CHAR,
                Some(b"V" | b"l") => MOTION_LINE,
                Some(b"b" | [22]) => MOTION_BLOCK,
                _ => {
                    motion = asked;
                    break 'convert None;
                }
            };
        }
        // A list only this call holds (not the provider's cache) gives its
        // strings to the register instead of being copied line by line.
        let held_alone = result.as_list().is_some_and(|list| list.references() == 1);
        let answer = pair.map_or_else(
            || result.as_list().cloned(),
            |(first, _)| first.as_list().cloned(),
        );
        let mut texts = Vec::new();
        if let Some(lines) = answer {
            texts.reserve_exact(lines.items.len());
            let is_text = |line: &Value| line.kind() == 2;
            // The answer has the other reference.
            if held_alone && lines.references() == 2 {
                let mut lines = lines.items.remove_range(0, lines.items.len());
                if !lines.iter().all(is_text) {
                    break 'convert None;
                }
                for index in 0..lines.len() {
                    texts.extend(lines.get_mut(index).map(register::taken_text));
                }
            } else {
                let lines = lines.read();
                if !lines.iter().all(is_text) {
                    break 'convert None;
                }
                texts.extend(
                    lines
                        .iter()
                        .map(|line| RegisterLine::new(line.as_text().map_or(b"", CStr::to_bytes))),
                );
            }
        }
        let mut register = YankRegister::new(motion, 0, 0, texts);
        register::finish_register(&mut register, true);
        Some(register)
    };
    if let Some(register) = register {
        return (register, true);
    }
    if show_error {
        clipboard_message(ClipboardMessage::InvalidData);
    }
    let mut register = YankRegister::EMPTY;
    register.motion = motion;
    (register, false)
}

/// Gives the text of `register` to the clipboard provider when `name` stands for the clipboard.
pub(crate) fn clipboard_set(mut name: i32, slot: Slot) {
    if clipboard_adjust(&mut name, false, true).is_none() {
        return;
    }
    let register = registers::get(slot);
    if provider::screen_clipboard() {
        // `"` stands for both, with "unnamed,unnamedplus".
        for selection in [Selection::Clipboard, Selection::Primary] {
            if name == 34 || Selection::of_register(name) == Some(selection) {
                screen::copy(selection, register.clone());
            }
        }
        return;
    }
    let kind = match register.motion {
        MOTION_LINE => b"V",
        MOTION_CHAR => b"v",
        MOTION_BLOCK => b"b",
        // An answer of the provider that was not valid emptied it after it was written.
        _ => return,
    };
    let lines = register::controller::list_of_lines(&register);
    if register.motion != MOTION_CHAR {
        lines.append_owned_text(None);
    }
    let args = OwnedList::with_capacity(3);
    args.append_list(lines);
    args.append_bytes(kind);
    args.append_bytes(&[name as u8]);
    clipboard_provider(true, &args);
}

/// Every yank without a register goes to the clipboard of the screen.
pub(crate) fn yanked(slot: Slot) {
    if shared_by_default() {
        screen::copy(Selection::Clipboard, registers::get(slot));
    }
}

/// Nested batches defer provider writes until the outermost batch ends.
pub fn reovim_clipboard_start() {
    let count = BATCH_CHANGE_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if count <= 1 {
        CLIPBOARD_DELAY_UPDATE.store(true, Ordering::Relaxed);
    }
}
pub fn reovim_clipboard_end() {
    let count = BATCH_CHANGE_COUNT.fetch_sub(1, Ordering::Relaxed) - 1;
    if count > 0 {
        return;
    }
    CLIPBOARD_DELAY_UPDATE.store(false, Ordering::Relaxed);
    if CLIPBOARD_NEEDS_UPDATE.swap(false, Ordering::Relaxed) {
        let previous = registers::previous().unwrap_or(Slot::NOTHING);
        clipboard_set(0, previous);
    }
}
pub fn reovim_clipboard_save() -> i32 {
    let saved = BATCH_CHANGE_COUNT.swap(0, Ordering::Relaxed);
    CLIPBOARD_DELAY_UPDATE.store(false, Ordering::Relaxed);
    if CLIPBOARD_NEEDS_UPDATE.swap(false, Ordering::Relaxed) {
        let previous = registers::previous().unwrap_or(Slot::NOTHING);
        clipboard_set(0, previous);
    }
    saved
}
/// Restores batch count outside a batch.
pub fn reovim_clipboard_restore(saved: i32) {
    assert_eq!(BATCH_CHANGE_COUNT.load(Ordering::Relaxed), 0);
    BATCH_CHANGE_COUNT.store(saved, Ordering::Relaxed);
    if saved > 0 {
        CLIPBOARD_DELAY_UPDATE.store(true, Ordering::Relaxed);
    }
}

pub use reovim_clipboard_end as end_batch_changes;
pub use reovim_clipboard_start as start_batch_changes;
