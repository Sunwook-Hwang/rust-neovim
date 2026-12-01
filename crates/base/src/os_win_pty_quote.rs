//! CreateProcessW command-line quoting, including runs of backslashes before quotes.
use core::{ffi::CStr, ptr};

fn append(line: &mut Vec<u8>, arg: &[u8], cmdexe: bool) {
    if cmdexe || (!arg.is_empty() && !arg.iter().any(|&c| matches!(c, b' ' | b'\t' | b'"'))) {
        line.extend_from_slice(arg);
        return;
    }
    line.push(b'"');
    let mut slashes = 0;
    for &c in arg {
        if c == b'\\' {
            slashes += 1;
            continue;
        }
        if c == b'"' {
            line.extend(core::iter::repeat_n(b'\\', slashes + 1));
        }
        line.extend(core::iter::repeat_n(b'\\', slashes));
        slashes = 0;
        line.push(c);
    }
    line.extend(core::iter::repeat_n(b'\\', 2 * slashes));
    line.push(b'"');
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_quote_cmd_arg(dest: *mut u8, cap: usize, src: *const u8) {
    unsafe {
        if cap == 0 {
            return;
        }
        let mut line = Vec::new();
        append(&mut line, CStr::from_ptr(src.cast()).to_bytes(), false);
        let len = line.len().min(cap - 1);
        ptr::copy_nonoverlapping(line.as_ptr(), dest, len);
        *dest.add(len) = 0;
    }
}
/// # Safety
/// `argv` must point to a non-null, NUL-terminated array of valid NUL-terminated C strings.
pub unsafe fn command(mut argv: *mut *mut u8, cmdexe: bool) -> Vec<u8> {
    unsafe {
        let mut line = Vec::new();
        while !(*argv).is_null() {
            append(&mut line, CStr::from_ptr((*argv).cast()).to_bytes(), cmdexe);
            argv = argv.add(1);
            if !(*argv).is_null() {
                line.push(b' ');
            }
        }
        line.push(0);
        line
    }
}
