//! Retired `msgpack_rpc/channel.c` (`REOVIM_RUST_CORE`): verified layout offsets,
//! static global addresses, and libuv error constants used by `rpc_channel`.
#![allow(non_upper_case_globals, non_snake_case)]

/// Verified `RemoteUI` field offset and libuv error code.
pub(crate) const REMOTE_UI_INCOMPLETE: usize = 177;
pub(crate) const UV_EPIPE: i32 = -32;
