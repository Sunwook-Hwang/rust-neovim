//! Lua terminal handles and virtual-terminal state.

use super::{HandleKind, LuvStack, SafeMethod, context, handle};
use crate::runtime_rs::uv::luv_pipe_tty as uv;
use core::ffi::CStr;

const KIND: HandleKind = HandleKind::Tty;

/// Pure Safe Rust domain enum for `uv_tty_mode_t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum UvTtyMode {
    Normal = 0,
    Raw = 1,
    Io = 2,
    RawVt = 3,
}

impl UvTtyMode {
    /// Validates a numeric `uv_tty_mode_t` value (`0..=3`).
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Normal),
            1 => Some(Self::Raw),
            2 => Some(Self::Io),
            3 => Some(Self::RawVt),
            _ => None,
        }
    }
}

/// Pure Safe Rust domain enum for `uv_tty_vtermstate_t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum UvVtermState {
    Supported = 0,
    Unsupported = 1,
}

impl UvVtermState {
    /// Converts a libuv `uv_tty_vtermstate_t` discriminant into its domain variant.
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Supported),
            1 => Some(Self::Unsupported),
            _ => None,
        }
    }

    /// Returns the Lua string name for this virtual-terminal state.
    pub const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Supported => c"supported",
            Self::Unsupported => c"unsupported",
        }
    }
}

fn new(s: LuvStack) -> i32 {
    let fd = s.check_integer(1) as i32;
    s.check_type(2, 1); // LUA_TBOOLEAN
    let readable = i32::from(s.to_bool(2));
    // SAFETY: Lua validates the args before creating aligned UV_TTY storage.
    unsafe {
        let ctx = context(s.raw());
        let h = handle::alloc(s.raw(), KIND);
        let status = uv::tty_init((*ctx).loop_, h, fd, readable);
        if status < 0 {
            handle::discard_uninitialized(s.raw(), h);
            return s.push_error(status);
        }
        handle::setup(s.raw(), ctx, h, KIND);
    }
    1
}

fn parse_tty_mode(s: LuvStack, idx: i32) -> i32 {
    if s.is_number(idx) {
        let Some(mode) = UvTtyMode::from_i32(s.to_number(idx) as i32) else {
            s.arg_error(idx, c"Unknown tty mode value");
        };
        mode as i32
    } else {
        s.check_option(idx, &[c"normal", c"raw", c"io", c"raw_vt"])
    }
}

fn set_mode(s: LuvStack) -> i32 {
    let mode = parse_tty_mode(s, 2);
    // SAFETY: `handle::check_kind` validates the live `uv_tty_t` handle.
    let status = unsafe { uv::tty_set_mode(handle::check_kind(s.raw(), 1, KIND), mode) };
    s.push_result(status)
}

fn reset_mode(s: LuvStack) -> i32 {
    s.push_result(uv::tty_reset_mode())
}

fn get_winsize(s: LuvStack) -> i32 {
    // SAFETY: The concrete TTY handle is validated before the native query.
    match unsafe { uv::tty_winsize(handle::check_kind(s.raw(), 1, KIND)) } {
        Ok((width, height)) => {
            s.push_integer(width as isize);
            s.push_integer(height as isize);
            2
        }
        Err(status) => s.push_error(status),
    }
}

pub(super) fn set_vterm_state(s: LuvStack) -> i32 {
    let state = s.check_option(1, &[c"supported", c"unsupported"]);
    uv::tty_set_vterm_state(state);
    0
}

pub(super) fn get_vterm_state(s: LuvStack) -> i32 {
    let value = match uv::tty_get_vterm_state() {
        Ok(value) => value,
        Err(status) => return s.push_error(status),
    };
    let Some(state) = UvVtermState::from_i32(value) else {
        s.raise_error(&format!("unexpected uv_tty_vtermstate: {value}"));
    };
    s.push_cstr(state.as_cstr());
    1
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_tty", new),
    (c"tty_set_mode", set_mode),
    (c"tty_reset_mode", reset_mode),
    (c"tty_get_winsize", get_winsize),
    (c"tty_set_vterm_state", set_vterm_state),
    (c"tty_get_vterm_state", get_vterm_state),
];
pub(super) const METHODS: &[SafeMethod] = &[(c"set_mode", set_mode), (c"get_winsize", get_winsize)];

#[cfg(test)]
mod tty_safe_tests {
    use super::{UvTtyMode, UvVtermState};

    #[test]
    fn tty_mode_and_vterm_state_validate_discriminants() {
        assert_eq!(UvTtyMode::from_i32(0), Some(UvTtyMode::Normal));
        assert_eq!(UvTtyMode::from_i32(1), Some(UvTtyMode::Raw));
        assert_eq!(UvTtyMode::from_i32(2), Some(UvTtyMode::Io));
        assert_eq!(UvTtyMode::from_i32(3), Some(UvTtyMode::RawVt));
        assert_eq!(UvTtyMode::from_i32(-1), None);
        assert_eq!(UvTtyMode::from_i32(4), None);

        assert_eq!(UvVtermState::from_i32(0), Some(UvVtermState::Supported));
        assert_eq!(UvVtermState::from_i32(1), Some(UvVtermState::Unsupported));
        assert_eq!(UvVtermState::Supported.as_cstr(), c"supported");
        assert_eq!(UvVtermState::Unsupported.as_cstr(), c"unsupported");
        assert_eq!(UvVtermState::from_i32(2), None);
    }
}
