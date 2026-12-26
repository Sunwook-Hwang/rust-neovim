//! Ex exception state and message ownership on Native storage.
use crate::value::{Value, reovim_tv_free};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
#[repr(C)]
pub struct Message {
    pub next: *mut Message,
    pub message: *mut u8,
    pub throw_message: *mut u8,
    pub source: *mut u8,
    pub source_line: i32,
    pub multiline: bool,
}
/// The exception and error state of the commands that run.
pub struct ExceptionState {
    current: *mut lifecycle::Exception,
    thrown: bool,
    rethrow: bool,
    try_level: i32,
    errors: i32,
}
pub extern "C-unwind" fn reovim_aborting() -> bool {
    (reovim_base::editor_globals::did_emsg() != 0 && reovim_base::editor_globals::force_abort())
        || reovim_base::editor_globals::got_int()
        || reovim_base::editor_globals::did_throw()
}
pub extern "C-unwind" fn reovim_update_force_abort() {
    if retired::exc::get_cause_abort() {
        reovim_base::editor_globals::set_force_abort(true);
    }
}
pub extern "C-unwind" fn reovim_should_abort(result: i32) -> bool {
    (result == 0
        && reovim_base::editor_globals::trylevel() != 0
        && reovim_base::editor_globals::emsg_silent() == 0)
        || reovim_aborting()
}
pub extern "C-unwind" fn reovim_aborted_in_try() -> bool {
    reovim_base::editor_globals::force_abort()
}
/// Frees the value of a `:return` that does not go on; null does nothing.
pub(crate) fn reovim_discard_pending_return(value: Option<Value>) {
    if let Some(mut value) = value {
        crate::safe_facade::TypvalMut::from_mut(&mut value).clear();
    }
}
/// Frees a list of messages; null is the empty one.
pub(crate) fn reovim_free_msglist(mut messages: *mut Message) {
    while !messages.is_null() {
        // SAFETY: Each entry and its texts have this one owner, and `next` is read before the free.
        unsafe {
            let next = (*messages).next;
            reovim_base::allocation::ops::free((*messages).message.cast());
            reovim_base::allocation::ops::free((*messages).source.cast());
            reovim_base::allocation::ops::free(messages.cast());
            messages = next;
        }
    }
}
pub fn reovim_free_global_msglist() {
    // SAFETY: The global names the message slot of the command loop that runs.
    let slot = unsafe { &mut **retired::exc::messages() };
    reovim_free_msglist(core::mem::replace(slot, ptr::null_mut()));
}
impl ExceptionState {
    /// Takes the state of the commands that run now, so that others start without one.
    pub fn set_aside() -> Self {
        let state = Self {
            current: current_exception(),
            thrown: reovim_base::editor_globals::did_throw(),
            rethrow: reovim_base::editor_globals::need_rethrow(),
            try_level: reovim_base::editor_globals::trylevel(),
            errors: reovim_base::editor_globals::did_emsg(),
        };
        set_current_exception(ptr::null_mut());
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_need_rethrow(false);
        reovim_base::editor_globals::set_trylevel(0);
        reovim_base::editor_globals::set_did_emsg(0);
        state
    }

    /// Goes on with this state. An exception that the other commands left is reported.
    pub fn restore(self) {
        if reovim_base::editor_globals::did_throw() {
            retired::handle_did_throw();
        }
        set_current_exception(self.current);
        reovim_base::editor_globals::set_did_throw(self.thrown);
        reovim_base::editor_globals::set_need_rethrow(self.rethrow);
        reovim_base::editor_globals::set_trylevel(self.try_level);
        reovim_base::editor_globals::set_did_emsg(self.errors);
    }
}
/// Which nesting counter `rewind_conditionals` decrements while popping `ConditionalStack`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewindTarget {
    /// Pop `:while`/`:for` flags (`8 | 16 = 24`) and decrement `stack.loop_level`.
    Loop,
    /// Pop `:try` flags (`256`) and decrement `stack.try_level`.
    Try,
}

/// Closes the conditionals inside the outermost `keep` ones.
pub fn rewind_conditionals(
    stack: &mut conditionals::ConditionalStack,
    keep: usize,
    target: RewindTarget,
) {
    while stack.len() > keep {
        let Some(level) = stack.pop() else { break };
        match target {
            RewindTarget::Loop if level.is(conditionals::flag::LOOP) => stack.loop_level -= 1,
            RewindTarget::Try if level.is(conditionals::flag::TRY) => stack.try_level -= 1,
            _ => {}
        }
    }
}

/// The error for a conditional that is still open where another one ends.
pub(crate) fn missing_end(open: &conditionals::Conditional) -> &'static core::ffi::CStr {
    if open.is(conditionals::flag::WHILE) {
        c"E170: Missing :endwhile"
    } else if open.is(conditionals::flag::FOR) {
        c"E170: Missing :endfor"
    } else {
        c"E171: Missing :endif"
    }
}

/// Lends the exception that is thrown now to `read`, which must not end it.
pub(crate) fn with_current_exception<R>(
    read: impl FnOnce(Option<&lifecycle::Exception>) -> R,
) -> R {
    // SAFETY: The current exception is null or live, and it stays so while `read` looks at it.
    read(unsafe { current_exception().as_ref() })
}

/// The exception that is thrown now, or null.
static CURRENT: AtomicPtr<lifecycle::Exception> = AtomicPtr::new(ptr::null_mut());

pub fn current_exception() -> *mut lifecycle::Exception {
    CURRENT.load(Ordering::Relaxed)
}

pub fn set_current_exception(exception: *mut lifecycle::Exception) {
    CURRENT.store(exception, Ordering::Relaxed);
}

/// Whether `text` starts with a command name that is no modifier, as most lines do. The other
/// answer only means that it takes a closer look.
#[inline(always)]
pub const fn is_no_modifier(text: &[u8]) -> bool {
    match text {
        [b'b' | b't', b'o', ..]
        | [b'a', b'b', b'o', ..]
        | [b'b', b'e', b'l', ..]
        | [b'b', b'r', b'o', ..]
        | [b'c', b'o', b'n', ..]
        | [b'f', b'i', b'l', ..]
        | [b'h', b'i', b'd', ..]
        | [b'h', b'o', b'r', ..]
        | [b'k', b'e', b'e', ..]
        | [b'l', b'e', b'f', ..]
        | [b'l', b'o', b'c', ..]
        | [b'n', b'o', b'a' | b's', ..]
        | [b'r', b'i', b'g', ..]
        | [b's', b'a', b'n', ..]
        | [b's', b'i', b'l', ..]
        | [b't', b'a', b'b', ..]
        | [b'u', b'n', b's', ..]
        | [b'v', b'e', b'r', ..] => false,
        [first, ..] => first.is_ascii_alphabetic(),
        [] => false,
    }
}

/// Pure Safe Rust check for whether an Ex command line begins with `:while` or `:for`
/// after optional whitespace, leading colons, and command modifiers.
///
/// Only lines outside of a loop are asked. Kept apart, it takes no register of the command loop.
#[inline(never)]
pub fn has_loop_cmd(mut text: &[u8]) -> bool {
    loop {
        while let Some(&b) = text.first() {
            if matches!(b, b' ' | b'\t' | b':') {
                text = &text[1..];
            } else {
                break;
            }
        }
        if is_no_modifier(text) {
            break;
        }
        let length = modifier_len(text);
        if length == 0 {
            break;
        }
        text = &text[length..];
    }
    text.starts_with(b"wh") || text.starts_with(b"for")
}

const MODIFIERS: &[(&[u8], usize, bool)] = &[
    (b"aboveleft", 3, false),
    (b"belowright", 3, false),
    (b"botright", 2, false),
    (b"browse", 3, false),
    (b"confirm", 4, false),
    (b"filter", 4, false),
    (b"hide", 3, false),
    (b"horizontal", 3, false),
    (b"keepalt", 5, false),
    (b"keepjumps", 5, false),
    (b"keepmarks", 3, false),
    (b"keeppatterns", 5, false),
    (b"leftabove", 5, false),
    (b"lockmarks", 3, false),
    (b"noautocmd", 3, false),
    (b"noswapfile", 3, false),
    (b"rightbelow", 6, false),
    (b"sandbox", 3, false),
    (b"silent", 3, false),
    (b"tab", 3, true),
    (b"topleft", 2, false),
    (b"unsilent", 3, false),
    (b"verbose", 4, true),
    (b"vertical", 4, false),
];

/// # Safety
/// Source is a valid Native NUL-terminated command string.
/// Returns the byte length of a leading Ex command modifier (with optional
/// leading count for count-accepting modifiers), or `0` if `source` does not
/// start with a valid modifier.
pub fn modifier_len(source: &[u8]) -> usize {
    let mut offset = 0usize;
    if source.first().is_some_and(u8::is_ascii_digit) {
        offset = source.iter().take_while(|b| b.is_ascii_digit()).count();
        offset += source[offset..]
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
    }
    let rest = &source[offset..];
    let Some(&first) = rest.first() else {
        return 0;
    };
    let candidates = match first {
        b'a' => 0..1,
        b'b' => 1..4,
        b'c' => 4..5,
        b'f' => 5..6,
        b'h' => 6..8,
        b'k' => 8..12,
        b'l' => 12..14,
        b'n' => 14..16,
        b'r' => 16..17,
        b's' => 17..19,
        b't' => 19..21,
        b'u' => 21..22,
        b'v' => 22..24,
        _ => return 0,
    };
    for &(name, minimum, has_count) in &MODIFIERS[candidates] {
        let matched = rest
            .iter()
            .zip(name.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let followed_by_alpha = rest.get(matched).is_some_and(u8::is_ascii_alphabetic);
        if matched >= minimum && !followed_by_alpha && (offset == 0 || has_count) {
            return offset + matched;
        }
    }
    0
}

pub extern "C" fn reovim_modifier_len(source: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated Ex command string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    modifier_len(bytes) as i32
}

pub mod lifecycle;

pub mod pending;

pub mod cleanup;
pub mod commands;
pub mod conditionals;
pub mod upcalls;

pub mod try_commands;

pub mod retired;

pub use reovim_aborting as aborting;

#[cfg(test)]
mod modifier_len_tests {
    use super::{has_loop_cmd, modifier_len};

    #[test]
    fn recognizes_abbreviations_and_rejects_short_or_trailing_alpha() {
        assert_eq!(modifier_len(b""), 0);
        assert_eq!(modifier_len(b"echo 1"), 0);
        assert_eq!(modifier_len(b"sil echo 1"), 3);
        assert_eq!(modifier_len(b"silent! echo 1"), 6);
        assert_eq!(modifier_len(b"si echo 1"), 0);
        assert_eq!(modifier_len(b"silentx echo 1"), 0);
        assert_eq!(modifier_len(b"vert split"), 4);
        assert_eq!(modifier_len(b"noautocmd w"), 9);
        assert_eq!(modifier_len(b"noa w"), 3);
    }

    #[test]
    fn enforces_count_prefix_rules() {
        assert_eq!(modifier_len(b"3tab split"), 4);
        assert_eq!(modifier_len(b"12 \t verbose echo"), 12);
        assert_eq!(modifier_len(b"2silent echo"), 0);
        assert_eq!(modifier_len(b"123"), 0);
    }

    #[test]
    fn has_loop_cmd_skips_modifiers_and_matches_while_or_for() {
        assert!(has_loop_cmd(b"while 1"));
        assert!(has_loop_cmd(b"  ::silent for x in [1]"));
        assert!(has_loop_cmd(b"noautocmd wh x"));
        assert!(!has_loop_cmd(b"echo 1"));
        assert!(!has_loop_cmd(b"fo"));
        assert!(!has_loop_cmd(b""));
    }
}
