use super::backend::libuv;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct UvError(pub(crate) i32);

pub(crate) type UvResult<T> = Result<T, UvError>;

impl UvError {
    pub(crate) const INVALID: Self = Self(if cfg!(windows) { -4071 } else { -22 });
    pub(crate) const BUSY: Self = Self(if cfg!(windows) { -4082 } else { -16 });
    pub(crate) const NO_MEMORY: Self = Self(if cfg!(windows) { -4057 } else { -12 });
    pub(crate) const BROKEN_PIPE: Self = Self(if cfg!(windows) { -4047 } else { -32 });

    pub(crate) fn from_status(status: i32) -> UvResult<i32> {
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
    pub(crate) fn message_ptr(self) -> *const u8 {
        libuv::error_message(self.0)
    }

    pub(crate) fn name_ptr(self) -> *const u8 {
        libuv::os::error_name(self.0)
    }

    pub(crate) fn from_sys_error(error: i32) -> Self {
        Self(libuv::translate_sys_error(error))
    }
}
