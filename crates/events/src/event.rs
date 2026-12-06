//! Event modules owned by `reovim-events` (`channel`, `rpc_channel`), re-exporting
//! the remaining lower `reovim-state::event` modules for `super::*` resolution.
pub(crate) use reovim_state::event::{
    libuv_proc, loop_state, multiqueue, packer, proc, proc_host, rstream, rstream_host, server,
    socket, stream, stream_host, unpacker, wstream,
};

pub mod channel;
pub mod rpc_channel;
