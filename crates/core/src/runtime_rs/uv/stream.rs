//! Buffered TCP and pipe streams on the main event loop.

pub use super::backend::libuv::handles::stream::{
    StreamCompletion, StreamRequest, TcpId, parse_tcp_address, tcp_close, tcp_connect,
    tcp_connect_tracked, tcp_is_closing, tcp_new, tcp_read_start, tcp_shutdown_tracked,
    tcp_write_tracked,
};
