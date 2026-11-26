//! Native child processes on the editor loop.

pub(crate) use super::backend::libuv::process::{close, is_closing, kill, spawn};

use super::{registry::HandleId, stream::PipeId};
use std::ffi::{CStr, CString};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ProcessId(pub(super) HandleId);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum StdioSpec {
    #[default]
    Ignore,
    InheritFd(i32),
    ChildReads(PipeId),
    ChildWrites(PipeId),
}

pub(crate) struct SpawnOptions<'a> {
    pub(crate) argv: &'a [CString],
    pub(crate) cwd: Option<&'a CStr>,
    /// Complete environment. None inherits the current process environment.
    pub(crate) env: Option<&'a [CString]>,
    pub(crate) stdio: [StdioSpec; 3],
    pub(crate) detach: bool,
    pub(crate) hide: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ExitStatus {
    pub(crate) code: i64,
    pub(crate) signal: i32,
}
