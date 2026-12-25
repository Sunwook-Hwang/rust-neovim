//! Buffered TCP and pipe streams on the main event loop.

pub use super::backend::libuv::handles::stream::{
    PipeId, StreamCompletion, StreamRequest, TcpId, parse_tcp_address, pipe_close, pipe_connect,
    pipe_is_closing, pipe_new, pipe_new_with_ipc, pipe_open, pipe_read_start, tcp_accept, tcp_bind,
    tcp_close, tcp_connect, tcp_connect_tracked, tcp_family_flag, tcp_get_write_queue_size,
    tcp_getpeername, tcp_getsockname, tcp_is_closing, tcp_listen, tcp_new, tcp_new_with_flags,
    tcp_read_start, tcp_shutdown_tracked, tcp_write_tracked,
};
