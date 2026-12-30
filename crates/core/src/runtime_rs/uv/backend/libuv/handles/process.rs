use super::{
    EventCallback, HandleKind, callback_boundary, close_handle, close_handle_then,
    ffi::{self, Native, OpenHandle, Process},
    handle_id, register_handle, status, with_active, with_active_native,
};
use crate::event::stream::StreamId;
use crate::runtime_rs::uv::{
    backend::libuv::process::{Options, Stdio, StdioData},
    error::UvResult,
    registry::HandleId,
};
use core::{ffi::CStr, marker::PhantomData, ptr};
use reovim_base::cstr_arg::CStrArray;
use std::ffi::CString;

const KIND: HandleKind = HandleKind::Process;

/// The libuv handle of a child process, which `close` ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessHandle(HandleId);

/// What a descriptor of the new process is.
#[derive(Clone, Copy)]
pub enum ChildIo {
    Ignored,
    /// The descriptor of the editor with this number.
    Inherited(i32),
    /// The other end of a stream, which libuv makes with these flags.
    Piped(StreamId, u32),
}

impl ChildIo {
    fn native(self) -> Stdio {
        match self {
            Self::Ignored => Stdio::ignored(),
            Self::Inherited(fd) => Stdio::inherited_fd(fd),
            Self::Piped(stream, flags) => match stream.as_raw() {
                stream if stream.is_null() => Stdio::ignored(),
                stream => Stdio {
                    flags,
                    data: StdioData { stream },
                },
            },
        }
    }
}

pub struct Command<'a> {
    pub file: &'a CStr,
    pub args: &'a [CString],
    /// `None` is the environment of the editor.
    pub env: Option<&'a [CString]>,
    pub cwd: Option<&'a CStr>,
    pub flags: u32,
    pub stdio: &'a [ChildIo],
}

fn text_array(texts: &[CString]) -> CStrArray<'_> {
    CStrArray::new(texts.iter().map(CString::as_c_str))
}

/// What `uv_spawn` reads, with all that it names alive for `'a`. libuv keeps nothing of it.
#[repr(transparent)]
pub(crate) struct SpawnOptions<'a>(
    Options<extern "C" fn(Native<'_, Process>, i64, i32)>,
    PhantomData<&'a CStr>,
);

impl<'a> SpawnOptions<'a> {
    fn new(
        command: &Command<'a>,
        args: &'a CStrArray<'_>,
        env: Option<&'a CStrArray<'_>>,
        stdio: &'a mut [Stdio],
    ) -> Self {
        let options = Options::<extern "C" fn(Native<'_, Process>, i64, i32)> {
            exit: process_exited,
            file: command.file.as_ptr(),
            args: args.as_arg().as_ptr(),
            env: env.map_or(ptr::null(), |env| env.as_arg().as_ptr()),
            cwd: command.cwd.map_or(ptr::null(), CStr::as_ptr),
            flags: command.flags,
            stdio_count: stdio.len() as i32,
            stdio: stdio.as_mut_ptr(),
            uid: 0,
            gid: 0,
        };
        Self(options, PhantomData)
    }
}

impl ProcessHandle {
    /// Starts a process and gives its number too. `exited` runs once, from the loop, with status and signal.
    pub fn spawn(
        command: &Command<'_>,
        exited: impl FnOnce(i64, i32) + 'static,
    ) -> UvResult<(Self, i32)> {
        let args = text_array(command.args);
        let env = command.env.map(text_array);
        let mut stdio: Vec<Stdio> = command.stdio.iter().map(|io| io.native()).collect();
        let options = SpawnOptions::new(command, &args, env.as_ref(), &mut stdio);
        let mut spawned = 0;
        // libuv has the handle in its loop also when the process does not start, so it is registered in both
        // cases and closed.
        let id = register_handle::<Process>(|loop_| {
            let (handle, code) = OpenHandle::spawn(loop_, &options);
            spawned = code;
            Ok(handle)
        })?;
        if let Err(error) = status(spawned) {
            close_handle(id, KIND);
            return Err(error);
        }
        let exited = EventCallback::Exit(Box::new(exited));
        with_active(id, KIND, |entry| entry.event.replace(Some(exited)))?;
        let pid = with_active_native::<Process, _>(id, |handle| ffi::uv_process_get_pid(handle))?;
        Ok((Self(id), pid))
    }

    /// The loop does not wait for the process any more.
    pub fn unref(self) {
        let _ = with_active_native::<Process, _>(self.0, |handle| ffi::uv_unref(handle.any()));
    }

    pub fn close(self, closed: impl FnOnce() + 'static) {
        close_handle_then(self.0, KIND, Box::new(closed));
    }
}

extern "C" fn process_exited(handle: Native<'_, Process>, status: i64, signal: i32) {
    callback_boundary(|| {
        let Some(id) = handle_id(handle.any()) else {
            return;
        };
        let exited = with_active(id, KIND, |entry| entry.event.take());
        if let Ok(Some((_, EventCallback::Exit(exited)))) = exited {
            exited(status, signal);
        }
    });
}
