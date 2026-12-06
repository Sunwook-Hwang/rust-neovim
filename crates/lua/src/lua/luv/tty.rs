//! Lua terminal handles and virtual-terminal state.

use super::{HandleKind, Method, context, error, handle, register_functions, result, stream};
use crate::{ffi::luajit as lua, lua::converter::State, runtime_rs::uv::luv_pipe_tty as uv};
use core::{ffi::CStr, ptr};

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

unsafe extern "C-unwind" fn new(l: *mut State) -> i32 {
    // SAFETY: Lua validates the args before creating aligned UV_TTY storage.
    unsafe {
        let ctx = context(l);
        let fd = lua::luaL_checkinteger(l, 1) as i32;
        lua::luaL_checktype(l, 2, 1); // LUA_TBOOLEAN
        let readable = lua::lua_toboolean(l, 2);
        let h = handle::alloc(l, KIND);
        let status = uv::tty_init((*ctx).loop_, h, fd, readable);
        if status < 0 {
            handle::discard_uninitialized(l, h);
            return error(l, status);
        }
        handle::setup(l, ctx, h, KIND);
        1
    }
}

unsafe extern "C-unwind" fn set_mode(l: *mut State) -> i32 {
    // SAFETY: Lua validates the handle and mode, and the option array ends in null.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let mode = if lua::lua_isnumber(l, 2) != 0 {
            let Some(mode) = UvTtyMode::from_i32(lua::lua_tonumber(l, 2) as i32) else {
                return lua::luaL_argerror(l, 2, c"Unknown tty mode value".as_ptr().cast());
            };
            mode as i32
        } else {
            let options = [
                c"normal".as_ptr().cast(),
                c"raw".as_ptr().cast(),
                c"io".as_ptr().cast(),
                c"raw_vt".as_ptr().cast(),
                ptr::null(),
            ];
            lua::luaL_checkoption(l, 2, ptr::null(), options.as_ptr())
        };
        result(l, uv::tty_set_mode(h, mode))
    }
}

unsafe extern "C-unwind" fn reset_mode(l: *mut State) -> i32 {
    // SAFETY: Lua supplies the live state receiving the native status.
    unsafe { result(l, uv::tty_reset_mode()) }
}

unsafe extern "C-unwind" fn get_winsize(l: *mut State) -> i32 {
    // SAFETY: The concrete TTY handle is validated before the native query.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        match uv::tty_winsize(h) {
            Ok((width, height)) => {
                lua::lua_pushinteger(l, width as isize);
                lua::lua_pushinteger(l, height as isize);
                2
            }
            Err(status) => error(l, status),
        }
    }
}

pub(super) unsafe extern "C-unwind" fn set_vterm_state(l: *mut State) -> i32 {
    // SAFETY: Lua checks the two native enumeration values in a null-terminated option array.
    unsafe {
        let options = [
            c"supported".as_ptr().cast(),
            c"unsupported".as_ptr().cast(),
            ptr::null(),
        ];
        uv::tty_set_vterm_state(lua::luaL_checkoption(l, 1, ptr::null(), options.as_ptr()));
        0
    }
}

pub(super) unsafe extern "C-unwind" fn get_vterm_state(l: *mut State) -> i32 {
    // SAFETY: Lua supplies the live state receiving either a static name or the error.
    unsafe {
        let name = match uv::tty_get_vterm_state() {
            Ok(value) => match UvVtermState::from_i32(value) {
                Some(state) => state.as_cstr(),
                None => {
                    return lua::luaL_error(
                        l,
                        c"unexpected uv_tty_vtermstate: %d".as_ptr().cast(),
                        value,
                    );
                }
            },
            Err(status) => return error(l, status),
        };
        lua::lua_pushstring(l, name.as_ptr().cast());
        1
    }
}

pub(super) unsafe fn register(l: *mut State) {
    const FUNCTIONS: &[Method] = &[
        (c"new_tty", new),
        (c"tty_set_mode", set_mode),
        (c"tty_reset_mode", reset_mode),
        (c"tty_get_winsize", get_winsize),
        (c"tty_set_vterm_state", set_vterm_state),
        (c"tty_get_vterm_state", get_vterm_state),
    ];
    // SAFETY: The caller initialized common handle and stream membership and left the module on top.
    unsafe {
        register_functions(l, FUNCTIONS);
        stream::register_metatable(
            l,
            KIND,
            &[(c"set_mode", set_mode), (c"get_winsize", get_winsize)],
        );
    }
}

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
