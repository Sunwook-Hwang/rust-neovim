//! Writes bytes through libuv's synchronous filesystem requests.

use super::ffi;
use crate::runtime_rs::uv::error::{UvError, UvResult};

pub fn write(fd: i32, bytes: &[u8], offset: i64) -> UvResult<usize> {
    let buf = ffi::ReadSlice::try_new(bytes).ok_or(super::handles::INVALID)?;
    let (null, one) = (ffi::SYNC_NULL, ffi::ONE_BUF);
    let status = ffi::fs_call(
        |req| ffi::uv_fs_write_sync(null, req, fd, &buf, one, offset, null),
        |_, answer| ffi::uv_fs_get_result(answer),
    );
    usize::try_from(status).map_err(|_| UvError(status as i32))
}

/// Writes all of `bytes` to `fd`. A pipe that takes nothing at the moment is asked again, as Neovim's
/// `os_write()` does: what a blocking caller has to say is not lost when somebody else made the
/// descriptor non-blocking.
pub fn write_all(fd: i32, mut bytes: &[u8]) -> UvResult<()> {
    while !bytes.is_empty() {
        match write(fd, bytes, -1) {
            Ok(0) => return Err(UvError::UNKNOWN),
            Ok(count) => bytes = &bytes[count..],
            Err(UvError::TRY_AGAIN) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
