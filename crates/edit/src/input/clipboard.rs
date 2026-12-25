//! Clipboard provider conversion and deferred batch ownership compose Rust register/value kernels.
use super::register::{self, YankRegister};
use crate::value::expression::evaluator::retired::eval_call_provider as dn_eval_call_provider;
use crate::value::expression::evaluator::retired::eval_has_provider as dn_eval_has_provider;
use crate::{
    allocation::{self},
    decoration::ApiString,
    value::{self, List, Value},
};
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use core::{ffi::CStr, ptr};
use reovim_base::{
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

fn clipboard_provider(setting: bool, args: &mut List) -> Value {
    let method = if setting { c"set" } else { c"get" };
    // SAFETY: `args` is a valid mutable `List` ref; `"clipboard"` and `method` are static C strings.
    unsafe {
        dn_eval_call_provider(
            c"clipboard".as_ptr().cast_mut().cast(),
            method.as_ptr().cast_mut().cast(),
            (args as *mut List).cast(),
            setting,
        )
    }
}

#[allow(non_upper_case_globals)]
pub static reovim_clipboard_host: u8 = 0;

#[inline]
fn cb_flags() -> u32 {
    reovim_base::editor_globals::CB_FLAGS.get()
}

pub(crate) fn unnamed_clipboard_active() -> bool {
    cb_flags() & (UNNAMED | UNNAMED_PLUS) != 0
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
    // SAFETY: Single-threaded editor runtime; `"clipboard"` is a static NUL-terminated C string.
    let has_provider = unsafe { dn_eval_has_provider(c"clipboard".as_ptr().cast(), false) };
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
/// when the provider gave nothing usable, and the register is empty then.
pub(crate) fn clipboard_get(mut name: i32, quiet: bool) -> Option<(Slot, bool)> {
    let slot = clipboard_adjust(&mut name, quiet, false)?;
    registers::clear(slot);
    let motion = registers::get(slot).motion;
    let (register, success) = provided_register(name as u8, motion);
    registers::set(slot, register);
    Some((slot, success))
}

/// The answer of the provider for `name`. An empty register, whose type is `motion` unless the
/// answer had one, and false when it is not valid.
fn provided_register(name: u8, mut motion: i32) -> (YankRegister, bool) {
    // SAFETY: the lists are the editor's own values; `result` keeps those of the answer alive.
    unsafe {
        let args = value::reovim_tv_list_alloc(1);
        value::reovim_tv_list_append_string(args, &name, 1);
        let result = clipboard_provider(false, &mut *args);
        let mut show_error = true;
        let register = 'convert: {
            if result.kind != 4 {
                if result.as_number() == Some(0) {
                    show_error = false;
                }
                break 'convert None;
            }
            let list = result.list_ptr();
            let lines;
            let pair = list
                .as_ref()
                .filter(|list| list.len() == 2)
                .and_then(|list| list.front().zip(list.find(1)))
                .filter(|(first, _)| first.kind == 4);
            if let Some((first, kind)) = pair {
                lines = first.list_ptr();
                if kind.kind != 2 {
                    break 'convert None;
                }
                let text = kind.text_ptr();
                if text.is_null() || CStr::from_ptr(text.cast()).to_bytes().len() > 1 {
                    break 'convert None;
                }
                motion = match *text {
                    0 => MOTION_UNKNOWN,
                    b'v' | b'c' => MOTION_CHAR,
                    b'V' | b'l' => MOTION_LINE,
                    b'b' | 22 => MOTION_BLOCK,
                    _ => break 'convert None,
                };
            } else {
                lines = list;
                motion = MOTION_UNKNOWN;
            }
            let count = lines.as_ref().map_or(0, |lines| lines.items.len());
            let mut texts = Vec::with_capacity(count);
            // A list only this call holds (not the provider's cache) gives its
            // strings to the register instead of being copied line by line.
            let owned = !lines.is_null() && (*list).refs == 1 && (*lines).refs == 1;
            for index in 0..count {
                let Some(line) = (*lines).items.get_mut(index).filter(|line| line.kind == 2) else {
                    break 'convert None;
                };
                let text = line.text_ptr();
                texts.push(if text.is_null() {
                    RegisterLine::new(b"")
                } else if owned {
                    line.set_owned_string(ptr::null_mut());
                    register::owned_text(text).unwrap_or(RegisterLine::EMPTY)
                } else {
                    RegisterLine::new(CStr::from_ptr(text.cast()).to_bytes())
                });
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
}

/// Gives the text of `register` to the clipboard provider when `name` stands for the clipboard.
pub(crate) fn clipboard_set(mut name: i32, register: &YankRegister) {
    if clipboard_adjust(&mut name, false, true).is_none() {
        return;
    }
    let kind = match register.motion {
        MOTION_LINE => b"V",
        MOTION_CHAR => b"v",
        MOTION_BLOCK => b"b",
        _ => std::process::abort(),
    };
    let lines = register::controller::list_of_lines(register);
    if register.motion != MOTION_CHAR {
        lines.append_allocated_string(ptr::null_mut());
    }
    let Some(args) = List::alloc_new(3) else {
        std::process::abort();
    };
    args.append_list(lines);
    args.append_bytes(kind);
    args.append_bytes(&[name as u8]);
    clipboard_provider(true, args);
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
        clipboard_set(0, &registers::get(previous));
    }
}
pub fn reovim_clipboard_save() -> i32 {
    let saved = BATCH_CHANGE_COUNT.swap(0, Ordering::Relaxed);
    CLIPBOARD_DELAY_UPDATE.store(false, Ordering::Relaxed);
    if CLIPBOARD_NEEDS_UPDATE.swap(false, Ordering::Relaxed) {
        let previous = registers::previous().unwrap_or(Slot::NOTHING);
        clipboard_set(0, &registers::get(previous));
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
