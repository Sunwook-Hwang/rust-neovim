//! Lines for the editor log.
use core::ffi::CStr;
use reovim_base::logging_records::Record;

pub(crate) mod file;

struct StackLogWriter {
    buf: [u8; 1024],
    len: usize,
    overflow: Option<Vec<u8>>,
}

impl StackLogWriter {
    fn new() -> Self {
        Self {
            buf: [0; 1024],
            len: 0,
            overflow: None,
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        if let Some(vec) = &mut self.overflow {
            vec.extend_from_slice(bytes);
            return;
        }
        if self.len + bytes.len() <= self.buf.len() {
            self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
            self.len += bytes.len();
        } else {
            let mut vec = Vec::with_capacity(self.len + bytes.len());
            vec.extend_from_slice(&self.buf[..self.len]);
            vec.extend_from_slice(bytes);
            self.overflow = Some(vec);
        }
    }

    /// The text up to its first NUL, as C's `%s` would print it.
    fn text(&self) -> &[u8] {
        let text = self.overflow.as_deref().unwrap_or(&self.buf[..self.len]);
        text.split(|&byte| byte == 0).next().unwrap_or_default()
    }
}

impl core::fmt::Write for StackLogWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_bytes(s.as_bytes());
        Ok(())
    }
}

pub unsafe fn cstr_lossy<'a>(ptr: *const u8) -> std::borrow::Cow<'a, str> {
    if ptr.is_null() {
        std::borrow::Cow::Borrowed("(null)")
    } else {
        unsafe { CStr::from_ptr(ptr.cast()).to_string_lossy() }
    }
}

/// Write one line to the editor log; `function` and `line` say who logs.
pub fn log_line(
    level: i32,
    function: &CStr,
    line: u32,
    eol: bool,
    args: core::fmt::Arguments<'_>,
) -> bool {
    use core::fmt::Write as _;
    if file::below_minimum(level) {
        return false;
    }
    let mut writer = StackLogWriter::new();
    let _ = writer.write_fmt(args);
    file::log(&Record {
        level,
        context: None,
        function: Some(function),
        line: line as i32,
        newline: eol,
        text: writer.text(),
    })
}

/// Write `text`, which may be any bytes, to the editor log as one line.
pub fn log_bytes(level: i32, function: &CStr, line: u32, text: &[u8]) -> bool {
    file::log(&Record {
        level,
        context: None,
        function: Some(function),
        line: line as i32,
        newline: true,
        text,
    })
}

/// Write one line to the editor log that starts with `context` in place of a function.
pub fn log_in_context(level: i32, context: &CStr, args: core::fmt::Arguments<'_>) -> bool {
    use core::fmt::Write as _;
    let mut writer = StackLogWriter::new();
    let _ = writer.write_fmt(args);
    file::log(&Record {
        level,
        context: Some(context),
        function: None,
        line: -1,
        newline: true,
        text: writer.text(),
    })
}

#[cfg(test)]
mod tests {
    use super::StackLogWriter;

    fn logged(parts: &[&str]) -> Vec<u8> {
        let mut writer = StackLogWriter::new();
        for part in parts {
            writer.push_bytes(part.as_bytes());
        }
        writer.text().to_vec()
    }

    #[test]
    fn log_text_ends_at_its_first_nul_on_the_stack_and_on_the_heap() {
        assert_eq!(logged(&[]), b"");
        assert_eq!(logged(&["ab", "c\0d"]), b"abc");
        for len in [1022, 1023, 1024, 5000] {
            let long = "x".repeat(len);
            assert_eq!(logged(&[&long]).len(), len);
            assert_eq!(logged(&[&long, "\0tail"]).len(), len);
        }
    }
}
