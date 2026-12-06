//! Native backtrace capture, addr2line symbolization and stream cleanup.
use core::ffi::{CStr, c_char, c_void};
use core::ptr;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
use std::process::{Command, Stdio};

use crate::libc_ext::{fclose, fwrite};

#[repr(C)]
pub struct Trace {
    pub out: *mut c_void,
    pub err: *mut c_void,
    pub capture: unsafe extern "C" fn(*mut *mut c_void, i32) -> i32,
    pub header: unsafe extern "C" fn(*mut c_void, *const c_char, i32),
    pub chunk_size: usize,
}

fn build_addr2line_command(exe_bytes: &[u8], frames: &[*mut c_void]) -> Command {
    #[cfg(unix)]
    let path = OsStr::from_bytes(exe_bytes);
    // libuv returns UTF-8 executable paths on Windows.
    #[cfg(not(unix))]
    let decoded = String::from_utf8_lossy(exe_bytes);
    #[cfg(not(unix))]
    let path = OsStr::new(decoded.as_ref());
    let mut command = Command::new("addr2line");
    command.arg("-e").arg(path).arg("-f").arg("-p");
    for address in frames.iter().skip(1) {
        command.arg(format!("{:p}", *address));
    }
    command
}

fn read_indented_chunks(mut reader: impl BufRead, chunk_size: usize, mut emit: impl FnMut(&[u8])) {
    let mut bytes = Vec::new();
    // The C path used fgets(buffer, IOSIZE - 1), which starts another
    // indented chunk after IOSIZE - 2 bytes even on a very long line.
    loop {
        bytes.clear();
        let mut bounded = std::io::Read::take(&mut reader, chunk_size as u64);
        match bounded.read_until(b'\n', &mut bytes) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let shown = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                emit(&bytes[..shown]);
            }
        }
    }
}

/// # Safety
/// The path buffer holds `capacity` bytes. The stream is either a standard
/// stream or an owned log file which this routine closes after writing.
pub unsafe fn reovim_log_callstack_to_file(
    file: *mut c_void,
    function: *const c_char,
    line: i32,
    exe: *mut c_char,
    mut capacity: usize,
    host: &Trace,
) {
    // SAFETY: `exe` holds `capacity` writable bytes; `file` and `host` callbacks obey the trace stream contract.
    unsafe {
        let mut frames = [ptr::null_mut(); 100];
        let count = (host.capture)(frames.as_mut_ptr(), frames.len() as i32);
        if crate::upcalls::reovim_upcall_l0_os_exepath(exe.cast(), &mut capacity) != 0 {
            std::process::abort();
        }
        let exe_bytes = CStr::from_ptr(exe).to_bytes();
        let mut command = build_addr2line_command(exe_bytes, &frames[..count.max(0) as usize]);
        (host.header)(file, function, line);
        match command.stdout(Stdio::piped()).spawn() {
            Ok(mut child) => {
                let output = BufReader::new(child.stdout.take().unwrap());
                read_indented_chunks(output, host.chunk_size, |chunk| {
                    fwrite(c"  ".as_ptr().cast(), 1, 2, file);
                    fwrite(chunk.as_ptr().cast(), 1, chunk.len(), file);
                });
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
pub unsafe fn reovim_log_callstack(
    function: *const c_char,
    line: i32,
    open: unsafe extern "C" fn() -> *mut c_void,
    write: unsafe extern "C" fn(*mut c_void, *const c_char, i32),
) {
    crate::logging_records::reovim_log_lock();
    // SAFETY: `open` returns a valid log stream and `write` accepts it with `function`/`line`.
    unsafe { write(open(), function, line) };
    crate::logging_records::reovim_log_unlock();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_indented_chunks_splits_by_chunk_size_and_nul() {
        let input = b"abcdef\nfoo\0bar\n";
        let mut chunks = Vec::new();
        read_indented_chunks(&input[..], 4, |c| chunks.push(c.to_vec()));
        assert_eq!(
            chunks,
            vec![
                b"abcd".to_vec(),
                b"ef\n".to_vec(),
                b"foo".to_vec(),
                b"bar\n".to_vec(),
            ]
        );
    }
}
