//! Native backtrace capture, addr2line symbolization and stream cleanup.
use super::*;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
use std::process::{Command, Stdio};

unsafe extern "C" {
    fn fwrite(ptr: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
}

#[repr(C)]
pub struct Trace {
    pub(super) out: *mut c_void,
    pub(super) err: *mut c_void,
    pub(super) capture: unsafe extern "C" fn(*mut *mut c_void, i32) -> i32,
    pub(super) header: unsafe extern "C" fn(*mut c_void, *const c_char, i32),
    pub(super) chunk_size: usize,
}

/// # Safety
/// The path buffer holds `capacity` bytes. The stream is either a standard
/// stream or an owned log file which this routine closes after writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_log_callstack_to_file(
    file: *mut c_void,
    function: *const c_char,
    line: i32,
    exe: *mut c_char,
    mut capacity: usize,
    host: &Trace,
) {
    unsafe {
        let mut frames = [ptr::null_mut(); 100];
        let count = (host.capture)(frames.as_mut_ptr(), frames.len() as i32);
        if crate::filesystem::operations::reovim_os_exepath(exe.cast(), &mut capacity) != 0 {
            std::process::abort();
        }
        let bytes = CStr::from_ptr(exe).to_bytes();
        #[cfg(unix)]
        let path = OsStr::from_bytes(bytes);
        // libuv returns UTF-8 executable paths on Windows.
        #[cfg(not(unix))]
        let decoded = String::from_utf8_lossy(bytes);
        #[cfg(not(unix))]
        let path = OsStr::new(decoded.as_ref());
        let mut command = Command::new("addr2line");
        command.arg("-e").arg(path).arg("-f").arg("-p");
        for address in frames.iter().take(count.max(0) as usize).skip(1) {
            command.arg(format!("{:p}", *address));
        }
        (host.header)(file, function, line);
        match command.stdout(Stdio::piped()).spawn() {
            Ok(mut child) => {
                let mut output = BufReader::new(child.stdout.take().unwrap());
                let mut bytes = Vec::new();
                // The C path used fgets(buffer, IOSIZE - 1), which starts another
                // indented chunk after IOSIZE - 2 bytes even on a very long line.
                loop {
                    bytes.clear();
                    let mut bounded = std::io::Read::take(&mut output, host.chunk_size as u64);
                    match bounded.read_until(b'\n', &mut bytes) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            fwrite(c"  ".as_ptr().cast(), 1, 2, file);
                            let shown = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                            fwrite(bytes.as_ptr().cast(), 1, shown, file);
                        }
                    }
                }
                drop(output);
                let _ = child.wait();
            }
            Err(error) => {
                let _ = writeln!(std::io::stderr().lock(), "addr2line: {error}");
            }
        }
        if file != host.out && file != host.err {
            fclose(file);
        }
    }
}

/// # Safety
/// The opener and trace writer use the active editor's log path and stream.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_log_callstack(
    function: *const c_char,
    line: i32,
    open: unsafe extern "C" fn() -> *mut c_void,
    write: unsafe extern "C" fn(*mut c_void, *const c_char, i32),
) {
    unsafe {
        super::records::reovim_log_lock();
        write(open(), function, line);
        super::records::reovim_log_unlock();
    }
}
