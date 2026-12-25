//! Why a value, an item or a name is refused, and the messages that say so.

use core::ffi::CStr;

use super::DictItem;
use crate::message::{FormatArg, semsg_fmt};

/// The message for a value with this lock state that cannot change; `named` when it quotes a name.
#[inline]
pub fn lock_error(lock: i32, named: bool) -> Option<&'static CStr> {
    if lock == 0 {
        return None;
    }
    assert!(matches!(lock, 1 | 2));
    Some(match (lock == 1, named) {
        (true, false) => c"E741: Value is locked",
        (false, false) => c"E742: Cannot change value",
        (true, true) => c"E741: Value is locked: %.*s",
        (false, true) => c"E742: Cannot change value of %.*s",
    })
}

/// Why a variable with these item flags cannot be changed. Read-only goes before the sandbox.
#[inline]
pub fn read_only_error(flags: i32) -> Option<&'static CStr> {
    if flags & 1 != 0 {
        Some(c"E46: Cannot change read-only variable \"%.*s\"")
    } else if flags & 2 != 0 && reovim_base::editor_globals::sandbox() != 0 {
        Some(c"E794: Cannot set variable in the sandbox: \"%.*s\"")
    } else {
        None
    }
}

/// Why a variable with these item flags cannot be deleted.
#[inline]
pub fn fixed_error(flags: i32) -> Option<&'static CStr> {
    (flags & 4 != 0).then_some(c"E795: Cannot delete variable %.*s")
}

/// Reports `format`, whose `%.*s` is `name`: a part of a longer string, so its length counts and
/// no NUL need follow it.
pub fn report(format: &CStr, name: &[u8]) {
    semsg_fmt(
        format,
        &[FormatArg::Signed(name.len() as i64), FormatArg::Bytes(name)],
    );
}

/// Whether a value with this lock state may not change; says so with `name`.
#[inline]
pub fn refuse_locked(lock: i32, name: &[u8]) -> bool {
    lock_error(lock, true)
        .map(|format| report(format, name))
        .is_some()
}

impl DictItem {
    /// Whether the value may not be changed, for its lock or its flags; says so with `what`.
    #[inline]
    pub fn refuses_change(&self, what: &CStr) -> bool {
        let what = what.to_bytes();
        refuse_locked(self.value.lock, what)
            || read_only_error(i32::from(self.flags))
                .map(|format| report(format, what))
                .is_some()
    }

    /// Whether the item may not be taken out of its dictionary; says so with `what`.
    #[inline]
    pub fn refuses_removal(&self, what: &CStr) -> bool {
        let flags = i32::from(self.flags);
        fixed_error(flags)
            .or_else(|| read_only_error(flags))
            .map(|format| report(format, what.to_bytes()))
            .is_some()
    }
}

/// Whether a variable can have this name: no digit first, and only `[A-Za-z0-9_#]`.
#[inline]
pub fn is_variable_name(name: &[u8]) -> bool {
    !name.first().is_some_and(u8::is_ascii_digit)
        && name
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'#'))
}

/// Whether a variable cannot have this name; reports E461 then.
#[inline]
pub fn refuse_variable_name(name: &CStr) -> bool {
    let refused = !is_variable_name(name.to_bytes());
    if refused {
        semsg_fmt(
            reovim_base::errors::E_ILLVAR,
            &[FormatArg::from(Some(name))],
        );
    }
    refused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_messages() {
        assert_eq!(lock_error(0, false), None);
        assert_eq!(lock_error(1, false), Some(c"E741: Value is locked"));
        assert_eq!(
            lock_error(2, true),
            Some(c"E742: Cannot change value of %.*s")
        );
    }

    #[test]
    fn item_flags() {
        assert_eq!(fixed_error(1 | 2), None);
        assert!(fixed_error(4).is_some());
        assert_eq!(read_only_error(4 | 16), None);
        assert!(read_only_error(1).is_some());
    }

    #[test]
    fn variable_names() {
        assert!(is_variable_name(b"foo_1#bar"));
        assert!(is_variable_name(b"_x"));
        assert!(!is_variable_name(b"1abc"));
        assert!(!is_variable_name(b"foo-bar"));
    }
}
