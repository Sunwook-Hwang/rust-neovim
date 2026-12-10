//! Ex exception state and message ownership on Native storage.
use crate::value::{Value, reovim_tv_free};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Message {
    pub next: *mut Message,
    pub message: *mut u8,
    pub throw_message: *mut u8,
    pub source: *mut u8,
    pub source_line: i32,
    pub multiline: bool,
}
#[repr(C)]
pub struct ExceptionState {
    pub current: *mut c_void,
    pub thrown: bool,
    pub rethrow: bool,
    pub try_level: i32,
    pub errors: i32,
}
macro_rules! export_safe {
    ($vis:vis $name:ident,($($argument:ident:$typ:ty),*)->$ret:ty,$body:block)=> {
        $vis extern "C-unwind" fn $name($($argument:$typ),*)->$ret {
            #[allow(unused_imports)]
            use self::retired::exc;
            // SAFETY: Editor-thread exception globals are valid for the editor lifetime.
            unsafe { $body }
        }
    };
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
export_safe!(pub(crate) reovim_discard_pending_return,(value:*mut Value)->(),{reovim_tv_free(value);});
export_safe!(pub(crate) reovim_free_msglist,(messages:*mut Message)->(),{
    let mut messages = messages;
    while !messages.is_null() {
        let next=(*messages).next;
        reovim_base::allocation::ops::free((*messages).message.cast());
        reovim_base::allocation::ops::free((*messages).source.cast());
        reovim_base::allocation::ops::free(messages.cast());
        messages=next;
    }
});
export_safe!(pub reovim_free_global_msglist,()->(),{
    reovim_free_msglist(**exc::messages());
    **exc::messages()=ptr::null_mut();
});
export_safe!(pub(crate) reovim_exception_state_save,(state:*mut ExceptionState)->(),{
    (*state).current= *exc::current();
    (*state).thrown= reovim_base::editor_globals::did_throw();
    (*state).rethrow= reovim_base::editor_globals::need_rethrow();
    (*state).try_level= reovim_base::editor_globals::trylevel();
    (*state).errors= reovim_base::editor_globals::did_emsg();
});
export_safe!(pub(crate) reovim_exception_state_restore,(state:*const ExceptionState)->(),{
    if reovim_base::editor_globals::did_throw() {(exc::handle_throw())();}
    *exc::current()=(*state).current;
    reovim_base::editor_globals::set_did_throw((*state).thrown);
    reovim_base::editor_globals::set_need_rethrow((*state).rethrow);
    reovim_base::editor_globals::set_trylevel((*state).try_level);
    reovim_base::editor_globals::set_did_emsg((*state).errors);
});
export_safe!(pub reovim_exception_state_clear,()->(),{
    *exc::current()=ptr::null_mut();reovim_base::editor_globals::set_did_throw(false);reovim_base::editor_globals::set_need_rethrow(false);reovim_base::editor_globals::set_trylevel(0);reovim_base::editor_globals::set_did_emsg(0);
});
/// Which nesting counter `rewind_conditionals` decrements while popping `ConditionalStack`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewindTarget {
    /// Pop `:while`/`:for` flags (`8 | 16 = 24`) and decrement `stack.loop_level`.
    Loop,
    /// Pop `:try` flags (`256`) and decrement `stack.try_level`.
    Try,
}

pub fn rewind_conditionals(
    stack: &mut cleanup::ConditionalStack,
    index: i32,
    target: RewindTarget,
) {
    let kind = match target {
        RewindTarget::Loop => 24,
        RewindTarget::Try => 256,
    };
    while stack.index > index {
        let position = stack.index as usize;
        if stack.flags[position] & kind != 0 {
            match target {
                RewindTarget::Loop => stack.loop_level -= 1,
                RewindTarget::Try => stack.try_level -= 1,
            }
        }
        if stack.flags[position] & 16 != 0 {
            // SAFETY: `for_info[position]` is a live `:for` info pointer when flag 16 is set.
            unsafe { (retired::exc::free_for())(stack.for_info[position]) };
        }
        stack.index -= 1;
    }
}

pub(crate) fn get_end_emsg(stack: &cleanup::ConditionalStack) -> *const u8 {
    let flags = stack.flags[stack.index as usize];
    (retired::exc::end_error())(if flags & 8 != 0 {
        0
    } else if flags & 16 != 0 {
        1
    } else {
        2
    })
}

/// Pure Safe Rust check for whether an Ex command line begins with `:while` or `:for`
/// after optional whitespace, leading colons, and command modifiers.
pub fn has_loop_cmd(mut text: &[u8]) -> bool {
    loop {
        while let Some(&b) = text.first() {
            if matches!(b, b' ' | b'\t' | b':') {
                text = &text[1..];
            } else {
                break;
            }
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
