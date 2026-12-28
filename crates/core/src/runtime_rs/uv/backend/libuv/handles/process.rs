use super::{
    EventCallback, HandleKind, callback_boundary, close_handle, close_handle_then, ffi, handle_id,
    handle_ptr, register_handle, status, with_active,
};
use crate::event::stream::StreamId;
use crate::runtime_rs::uv::{
    backend::libuv::process::{Options, Stdio, StdioData},
    error::UvResult,
    registry::HandleId,
};
use core::{
    ffi::{CStr, c_char, c_void},
    ptr,
};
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

/// The texts as C reads them: their addresses, and a null at the end.
pub fn text_addresses(texts: &[CString]) -> Vec<*const c_char> {
    let texts = texts.iter().map(|text| text.as_ptr());
    texts.chain([ptr::null()]).collect()
}

impl ProcessHandle {
    /// Starts a process and gives its number too. `exited` runs once, from the loop, with status and signal.
    pub fn spawn(
        command: &Command<'_>,
        exited: impl FnOnce(i64, i32) + 'static,
    ) -> UvResult<(Self, i32)> {
        let args = text_addresses(command.args);
        let env = command.env.map(text_addresses);
        let mut stdio: Vec<Stdio> = command.stdio.iter().map(|io| io.native()).collect();
        let options = Options {
            exit: process_exited as unsafe extern "C" fn(*mut c_void, i64, i32),
            file: command.file.as_ptr(),
            args: args.as_ptr(),
            env: env.as_ref().map_or(ptr::null(), Vec::as_ptr),
            cwd: command.cwd.map_or(ptr::null(), CStr::as_ptr),
            flags: command.flags,
            stdio_count: stdio.len() as i32,
            stdio: stdio.as_mut_ptr(),
            uid: 0,
            gid: 0,
        };
        let mut spawned = 0;
        // libuv has the handle in its loop also when the process does not start, so it is registered in both
        // cases and closed.
        let id = register_handle(KIND, |loop_, handle| {
            // SAFETY: register_handle gives a live loop and the storage of a process; the options and all that
            // they name live until this returns, and libuv keeps nothing of them.
            spawned = unsafe { ffi::uv_spawn(loop_, handle, (&raw const options).cast()) };
            0
        })?;
        if let Err(error) = status(spawned) {
            close_handle(id, KIND);
            return Err(error);
        }
        let exited = EventCallback::Exit(Box::new(exited));
        with_active(id, KIND, |entry| entry.event.replace(Some(exited)))?;
        let handle = handle_ptr(id, KIND)?;
        // SAFETY: the registry keeps the process that was just started.
        let pid = unsafe { ffi::uv_process_get_pid(handle) };
        Ok((Self(id), pid))
    }

    /// The loop does not wait for the process any more.
    pub fn unref(self) {
        if let Ok(handle) = handle_ptr(self.0, KIND) {
            // SAFETY: the registry keeps the handle.
            unsafe { ffi::uv_unref(handle) };
        }
    }

    pub fn close(self, closed: impl FnOnce() + 'static) {
        close_handle_then(self.0, KIND, Box::new(closed));
    }
}

unsafe extern "C" fn process_exited(handle: *mut c_void, status: i64, signal: i32) {
    callback_boundary(|| {
        // SAFETY: libuv passed our initialized handle and its stored ID.
        let Some(id) = (unsafe { handle_id(handle) }) else {
            return;
        };
        let exited = with_active(id, KIND, |entry| entry.event.take());
        if let Ok(Some((_, EventCallback::Exit(exited)))) = exited {
            exited(status, signal);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_texts_end_with_a_null() {
        let texts = [c"a".to_owned(), c"".to_owned()];
        let addresses = text_addresses(&texts);
        assert_eq!(addresses.len(), 3);
        assert_eq!(addresses[0], texts[0].as_ptr());
        assert!(addresses[2].is_null());
        assert!(text_addresses(&[])[0].is_null());
    }
}
