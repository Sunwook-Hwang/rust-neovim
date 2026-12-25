//! Buffered TCP and pipe streams on the main event loop.

pub use super::backend::libuv::handles::stream::{
    PipeId, StreamCompletion, StreamRequest, TcpId, parse_tcp_address, pipe_close, pipe_connect,
    pipe_is_closing, pipe_new, pipe_new_with_ipc, pipe_open, pipe_read_start, tcp_close,
    tcp_connect, tcp_connect_tracked, tcp_is_closing, tcp_new, tcp_read_start,
    tcp_shutdown_tracked, tcp_write_tracked,
};
