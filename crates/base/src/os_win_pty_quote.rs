//! CreateProcessW command-line quoting, including runs of backslashes before quotes.
use core::ffi::CStr;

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
fn quote_command<'a>(args: impl IntoIterator<Item = &'a [u8]>, cmdexe: bool) -> Vec<u8> {
    let mut line = Vec::new();
    let mut first = true;
    for arg in args {
        if !first {
            line.push(b' ');
        }
        first = false;
        append(&mut line, arg, cmdexe);
    }
    line.push(0);
    line
}

/// # Safety
/// `argv` must point to a non-null, NUL-terminated array of valid NUL-terminated C strings.
pub unsafe fn command(mut argv: *mut *mut u8, cmdexe: bool) -> Vec<u8> {
    let mut args = Vec::new();
    // SAFETY: `argv` is a non-null, NULL-terminated array of valid NUL-terminated C strings.
    unsafe {
        while !(*argv).is_null() {
            args.push(CStr::from_ptr((*argv).cast()).to_bytes());
            argv = argv.add(1);
        }
    }
    quote_command(args, cmdexe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_command_handles_spaces_quotes_backslashes_and_cmdexe() {
        assert_eq!(
            quote_command(
                [&b"prog"[..], &b"a b"[..], &b"c\\\"d\\"[..], &b""[..]],
                false
            ),
            b"prog \"a b\" \"c\\\\\\\"d\\\\\" \"\"\0"
        );
        assert_eq!(
            quote_command([&b"cmd"[..], &b"/c"[..], &b"echo a b"[..]], true),
            b"cmd /c echo a b\0"
        );
    }
}
