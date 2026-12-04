//! Event modules owned by `reovim-events` (`channel`, `rpc_channel`), re-exporting
//! the remaining lower `reovim-state::event` modules for `super::*` resolution.
pub(crate) use reovim_state::event::{
    libuv_proc, libuv_proc_host, loop_state, multiqueue, packer, packer_retired, proc, proc_host,
    rstream, rstream_host, runtime, server, socket, socket_host, stream, stream_host, unpacker,
    unpacker_retired, wstream,
};

pub mod channel;
pub mod rpc_channel;
