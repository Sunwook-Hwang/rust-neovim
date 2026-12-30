//! Buffered TCP streams on the main event loop.

pub use super::backend::libuv::handles::stream::{
    TcpId, parse_tcp_address, tcp_close, tcp_connect, tcp_new,
};
