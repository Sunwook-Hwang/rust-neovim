//! Buffered TCP and pipe streams on the main event loop.

pub(crate) use super::backend::libuv::handles::stream::{
    PipeId, StreamCompletion, StreamRequest, TcpId, parse_tcp_address, pipe_accept,
    pipe_accept_tcp, pipe_bind, pipe_bind2, pipe_chmod, pipe_close, pipe_connect,
    pipe_connect_tracked, pipe_connect2, pipe_get_write_queue_size, pipe_getpeername,
    pipe_getsockname, pipe_is_closing, pipe_listen, pipe_new, pipe_new_with_ipc, pipe_open,
    pipe_pending_count, pipe_pending_instances, pipe_pending_type, pipe_read_start, pipe_read_stop,
    pipe_set_blocking, pipe_shutdown, pipe_shutdown_tracked, pipe_write, pipe_write_tracked,
    tcp_accept, tcp_bind, tcp_close, tcp_close_reset, tcp_connect, tcp_connect_tracked,
    tcp_family_flag, tcp_get_write_queue_size, tcp_getpeername, tcp_getsockname, tcp_is_closing,
    tcp_keepalive, tcp_listen, tcp_new, tcp_new_with_flags, tcp_nodelay, tcp_open, tcp_read_start,
    tcp_read_stop, tcp_set_blocking, tcp_shutdown, tcp_shutdown_tracked, tcp_simultaneous_accepts,
    tcp_write, tcp_write_tracked,
};
