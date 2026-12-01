//! Rust interfaces to the editor UV backend.

#![allow(
    dead_code,
    unused_imports,
    reason = "Rust runtime APIs are shared with the Steel and LSP workstreams"
)]

pub mod backend;
mod connect;
pub mod error;
pub mod fs;
pub mod fs_event;
pub use reovim_base::uv_native as native;
pub mod os;
pub mod process;
use reovim_base::uv_registry as registry;
pub mod signal;
pub mod stream;
pub mod timer;
pub mod work;

pub use backend::libuv::dispatch::{discard_scheduled, ensure_main_loop, poll_main, schedule};
pub use backend::libuv::handles::{attach_if_main, close_if_main};
pub use backend::libuv::legacy;
pub(crate) use backend::libuv::process::teardown as teardown_processes;
pub use backend::libuv::raw_main_loop;
pub use backend::libuv::{
    luv_fs, luv_handle, luv_loop, luv_pipe_tty, luv_process, luv_req, luv_stream, luv_watch,
};
pub use connect::tcp_connect_host;
pub use timer::timer_once;
