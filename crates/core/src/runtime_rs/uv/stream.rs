//! Buffered TCP and pipe streams on the main event loop.

pub(crate) use super::backend::libuv::handles::stream::{
    PipeId, StreamCompletion, TcpId, pipe_close, pipe_connect, pipe_is_closing, pipe_new,
    pipe_open, pipe_read_start, pipe_read_stop, pipe_shutdown, pipe_write, tcp_accept, tcp_bind,
    tcp_close, tcp_connect, tcp_getsockname, tcp_is_closing, tcp_listen, tcp_new, tcp_read_start,
    tcp_read_stop, tcp_shutdown, tcp_write,
};
