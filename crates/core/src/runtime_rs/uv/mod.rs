//! Rust interfaces to the editor UV backend.

#![allow(
    dead_code,
    unused_imports,
    reason = "Rust runtime APIs are shared with the Steel and LSP workstreams"
)]

mod backend;
mod connect;
pub(crate) mod error;
pub(crate) mod fs;
pub(crate) mod fs_event;
pub(crate) use reovim_base::uv_native as native;
pub(crate) mod os;
pub(crate) mod process;
use reovim_base::uv_registry as registry;
pub(crate) mod signal;
pub(crate) mod stream;
pub(crate) mod timer;
pub(crate) mod work;

pub(crate) use backend::libuv::dispatch::{
    discard_scheduled, ensure_main_loop, poll_main, schedule,
};
pub(crate) use backend::libuv::handles::{attach_if_main, close_if_main};
pub(crate) use backend::libuv::legacy;
pub(crate) use backend::libuv::process::teardown as teardown_processes;
pub(crate) use backend::libuv::raw_main_loop;
pub(crate) use backend::libuv::{
    luv_fs, luv_handle, luv_loop, luv_pipe_tty, luv_process, luv_req, luv_stream, luv_watch,
};
pub(crate) use connect::tcp_connect_host;
pub(crate) use timer::timer_once;

#[cfg(feature = "steel")]
pub(crate) mod steel;
