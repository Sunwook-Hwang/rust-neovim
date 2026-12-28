use super::{backend::libuv, native};
use core::ffi::CStr;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UvError(pub i32);

pub type UvResult<T> = Result<T, UvError>;

impl UvError {
    pub const INVALID: Self = Self(if cfg!(windows) { -4071 } else { -22 });
    pub const BUSY: Self = Self(if cfg!(windows) { -4082 } else { -16 });
    pub(crate) const NO_MEMORY: Self = Self(if cfg!(windows) { -4057 } else { -12 });
    pub const BROKEN_PIPE: Self = Self(if cfg!(windows) { -4047 } else { -32 });
    pub const TRY_AGAIN: Self = Self(if cfg!(windows) {
        -4088
    } else if cfg!(any(target_os = "linux", target_os = "android")) {
        -11
    } else {
        -35
    });
    pub const UNKNOWN: Self = Self(-4094);
    pub const NOT_FOUND: Self = Self(if cfg!(windows) { -4058 } else { -2 });
    pub const NO_BUFFER_SPACE: Self = Self(if cfg!(windows) {
        -4060
    } else if cfg!(target_os = "linux") {
        -105
    } else {
        -55
    });

    pub fn from_status(status: i32) -> UvResult<i32> {
        if status < 0 {
            Err(Self(status))
        } else {
            Ok(status)
        }
    }

    pub(crate) fn status(result: UvResult<i32>) -> i32 {
        result.unwrap_or_else(|error| error.0)
    }

    // Keep the legacy C string and its libuv-defined lifetime for editor diagnostics.
    pub fn message_ptr(self) -> *const u8 {
        self.text().as_ptr().cast()
    }

    /// What libuv says about this error.
    pub fn text(self) -> &'static CStr {
        native::error::strerror(self.0)
    }

    pub fn message(self) -> Cow<'static, str> {
        native::error::error_text(self.0).1
    }

    pub fn name(self) -> Cow<'static, str> {
        native::error::error_text(self.0).0
    }

    pub fn name_ptr(self) -> *const u8 {
        native::error::err_name(self.0).as_ptr().cast()
    }

    pub fn from_sys_error(error: i32) -> Self {
        Self(libuv::translate_sys_error(error))
    }
}
