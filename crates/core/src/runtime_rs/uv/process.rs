//! Native child processes on the editor loop.

pub use super::backend::libuv::process::{close, is_closing, kill, spawn};

use super::{
    registry::HandleId,
    stream::{PipeId, TcpId},
};
use crate::filesystem::operations::Owner;
use std::ffi::{CStr, CString};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ProcessId(pub HandleId);

#[derive(Clone, Copy, Debug, Default)]
pub enum StdioSpec {
    #[default]
    Ignore,
    InheritFd(i32),
    ChildReads(PipeId),
    ChildWrites(PipeId),
    Pipe(PipeId),
    Tcp(TcpId),
}

#[derive(Default)]
pub struct SpawnOptions<'a> {
    pub argv: &'a [CString],
    pub cwd: Option<&'a CStr>,
    /// Complete environment. None inherits the current process environment.
    pub env: Option<&'a [CString]>,
    pub stdio: &'a [StdioSpec],
    pub uid: Option<Owner>,
    pub gid: Option<Owner>,
    pub verbatim: bool,
    pub detach: bool,
    pub hide: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExitStatus {
    pub code: i64,
    pub signal: i32,
}
