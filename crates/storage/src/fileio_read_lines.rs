//! Detection of file line endings and insertion of one decoded block into memline.
use crate::upcalls::{
    reovim_upcall_l2_fileio_ml_append_current as reovim_ml_append_current,
    reovim_upcall_opt_reovim_default_fileformat as reovim_default_fileformat,
    reovim_upcall_opt_reovim_set_fileformat as reovim_set_fileformat,
};
use core::slice;
use reovim_base::sha256::{Context, reovim_sha256_update};

pub const UNIX: i32 = 0;
pub const DOS: i32 = 1;
pub const MAC: i32 = 2;
pub const UNKNOWN: i32 = -1;

/// Replaces every embedded NUL byte in `line` with `b'\n'` (Neovim's in-memory representation).
fn replace_nuls_with_newlines(line: &mut [u8]) {
    let mut offset = 0;
    while let Some(pos) = memchr::memchr(0, &line[offset..]) {
        line[offset + pos] = b'\n';
        offset += pos + 1;
    }
}

/// Translates embedded NUL (`0 -> b'\n'`) and LF (`b'\n' -> b'\r'`) in `rem` up to the first
/// CR (`b'\r'`), returning the index of that CR if found.
fn scan_mac_segment(rem: &mut [u8]) -> Option<usize> {
    for (idx, byte) in rem.iter_mut().enumerate() {
        match *byte {
            0 => *byte = b'\n',
            b'\n' => *byte = b'\r',
            b'\r' => return Some(idx),
            _ => {}
        }
    }
    None
}

/// If `line` ends with `b'\r'`, replaces it with NUL and returns `true`.
#[inline]
fn strip_dos_cr(line: &mut [u8]) -> bool {
    if let Some(last) = line.last_mut()
        && *last == b'\r'
    {
        *last = 0;
        true
    } else {
        false
    }
}

/// The enabled formats are counts while guessing, and boolean options thereafter.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Formats {
    pub unix: i32,
    pub dos: i32,
    pub mac: i32,
}
impl Formats {
    /// Detects the line-ending format from `bytes`, returning `None` when the editor default
    /// fileformat should be used.
    pub fn detect_bytes(&mut self, bytes: &[u8]) -> Option<i32> {
        let mut format = UNKNOWN;
        if self.dos != 0 || self.unix != 0 {
            if self.mac != 0 {
                self.mac = 1;
            }
            let mut before_cr = false;
            for (i, &byte) in bytes.iter().enumerate() {
                if byte == b'\n' {
                    format = if self.unix == 0 || (self.dos != 0 && i > 0 && bytes[i - 1] == b'\r')
                    {
                        DOS
                    } else {
                        UNIX
                    };
                    break;
                }
                if byte == b'\r' && self.mac != 0 {
                    self.mac += 1;
                    before_cr = true;
                }
            }
            if format == UNIX && self.mac != 0 {
                self.unix = 1;
                self.mac = 1;
                if before_cr {
                    for &byte in bytes {
                        match byte {
                            b'\n' => self.unix += 1,
                            b'\r' => self.mac += 1,
                            _ => {}
                        }
                    }
                    if self.mac > self.unix {
                        format = MAC;
                    }
                }
            } else if format == UNKNOWN && self.mac == 1 {
                return None;
            }
        }
        if format == UNKNOWN {
            if self.mac != 0 {
                return Some(MAC);
            }
            return None;
        }
        Some(format)
    }

    pub unsafe fn detect(&mut self, data: *const u8, size: usize, set: bool) -> i32 {
        // SAFETY: Caller provides `data[..size]` readable and valid editor state for upcalls.
        unsafe {
            let bytes = slice::from_raw_parts(data, size);
            let format = self
                .detect_bytes(bytes)
                .unwrap_or_else(|| reovim_default_fileformat());
            if set {
                reovim_set_fileformat(format, 2);
            }
            format
        }
    }
}
#[repr(C)]
pub struct LineBlock {
    pub cursor: *mut u8,
    pub start: *mut u8,
    pub size: isize,
    pub line: i32,
    pub skip: i32,
    pub remaining: i32,
    pub format: i32,
    pub format_error: i32,
}
#[repr(C)]
pub struct LineInput {
    pub new_file: bool,
    pub try_unix: bool,
    pub stdin: bool,
    pub buffer: bool,
    pub set_options: bool,
    pub fd: i32,
    pub hash: *mut Context,
    pub rewind: unsafe extern "C" fn(i32) -> bool,
}
#[repr(i32)]
pub enum ScanResult {
    Continue = 0,
    Stop = 1,
    Retry = 2,
}
impl LineBlock {
    unsafe fn append(&mut self, input: &LineInput) -> ScanResult {
        // SAFETY: Caller ensures `start..=cursor` lies within the live decoded block buffer and `input` callbacks/hash are valid.
        unsafe {
            if self.skip != 0 {
                self.skip -= 1;
                return ScanResult::Continue;
            }
            *self.cursor = 0;
            let line_len = self.cursor.offset_from(self.start) as usize;
            let mut len = line_len as i32 + 1;
            if self.format == DOS {
                if strip_dos_cr(slice::from_raw_parts_mut(self.start, line_len)) {
                    len -= 1;
                } else if self.format_error != DOS {
                    if input.try_unix && !input.stdin && (input.buffer || (input.rewind)(input.fd))
                    {
                        self.format = UNIX;
                        if input.set_options {
                            reovim_set_fileformat(UNIX, 2);
                        }
                        return ScanResult::Retry;
                    }
                    self.format_error = DOS;
                }
            }
            if reovim_ml_append_current(self.line, self.start, len, i32::from(input.new_file)) == 0
            {
                return ScanResult::Stop;
            }
            if !input.hash.is_null() {
                reovim_sha256_update(input.hash, self.start, len as usize);
            }
            self.line += 1;
            self.remaining -= 1;
            if self.remaining == 0 {
                self.start = self.cursor;
                return ScanResult::Stop;
            }
            ScanResult::Continue
        }
    }

    pub unsafe fn scan(&mut self, input: &LineInput) -> ScanResult {
        // SAFETY: Caller ensures `cursor..cursor + size` is a valid writable byte range inside the block buffer.
        unsafe {
            if self.format == MAC {
                while self.size > 0 {
                    let rem_len = self.size as usize;
                    let rem_slice = slice::from_raw_parts_mut(self.cursor, rem_len);
                    let cr_pos = scan_mac_segment(rem_slice);
                    let advance = cr_pos.unwrap_or(rem_len);
                    self.cursor = self.cursor.add(advance);
                    self.size -= advance as isize;
                    if cr_pos.is_none() {
                        break;
                    }
                    self.size -= 1;
                    let result = self.append(input);
                    if !matches!(result, ScanResult::Continue) {
                        return result;
                    }
                    self.cursor = self.cursor.add(1);
                    self.start = self.cursor;
                }
                self.size = -1;
            } else {
                let end = self.cursor.offset(self.size);
                while self.cursor < end {
                    let rem_len = end.offset_from(self.cursor) as usize;
                    let rem_slice = slice::from_raw_parts_mut(self.cursor, rem_len);
                    let nl_pos = memchr::memchr(b'\n', rem_slice);
                    let scan_len = nl_pos.unwrap_or(rem_len);
                    replace_nuls_with_newlines(&mut rem_slice[..scan_len]);
                    self.cursor = self.cursor.add(scan_len);
                    if nl_pos.is_none() {
                        break;
                    }
                    let result = self.append(input);
                    if !matches!(result, ScanResult::Continue) {
                        if matches!(result, ScanResult::Stop) {
                            self.size = -1;
                        }
                        return result;
                    }
                    self.cursor = self.cursor.add(1);
                    self.start = self.cursor;
                }
                self.size = -1;
            }
            ScanResult::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_bytes_identifies_unix_dos_mac_and_default() {
        let mut f = Formats {
            unix: 1,
            dos: 1,
            mac: 1,
        };
        assert_eq!(f.detect_bytes(b"hello\r\nworld\r\n"), Some(DOS));

        let mut f = Formats {
            unix: 1,
            dos: 1,
            mac: 1,
        };
        assert_eq!(f.detect_bytes(b"hello\nworld\n"), Some(UNIX));

        let mut f = Formats {
            unix: 1,
            dos: 1,
            mac: 1,
        };
        assert_eq!(f.detect_bytes(b"a\rb\rc\n"), Some(MAC));

        let mut f = Formats {
            unix: 1,
            dos: 1,
            mac: 1,
        };
        assert_eq!(f.detect_bytes(b"no-eol-here"), None);
    }

    #[test]
    fn replace_nuls_converts_all_embedded_nuls() {
        let mut buf = *b"a\0b\0\0c";
        replace_nuls_with_newlines(&mut buf);
        assert_eq!(&buf, b"a\nb\n\nc");
    }

    #[test]
    fn scan_mac_segment_translates_nul_and_lf_up_to_cr() {
        let mut buf = *b"a\0b\nc\rd\0";
        assert_eq!(scan_mac_segment(&mut buf), Some(5));
        assert_eq!(&buf, b"a\nb\rc\rd\0");

        let mut no_cr = *b"x\0y\nz";
        assert_eq!(scan_mac_segment(&mut no_cr), None);
        assert_eq!(&no_cr, b"x\ny\rz");
    }

    #[test]
    fn strip_dos_cr_trims_trailing_cr_only() {
        let mut with_cr = *b"hello\r";
        assert!(strip_dos_cr(&mut with_cr));
        assert_eq!(&with_cr, b"hello\0");

        let mut without_cr = *b"hello";
        assert!(!strip_dos_cr(&mut without_cr));
        assert_eq!(&without_cr, b"hello");

        let mut empty = [];
        assert!(!strip_dos_cr(&mut empty));
    }

    #[test]
    fn detect_bytes_handles_single_format_and_empty_inputs() {
        let mut dos_only = Formats {
            unix: 0,
            dos: 1,
            mac: 0,
        };
        assert_eq!(dos_only.detect_bytes(b"line\n"), Some(DOS));

        let mut mac_only = Formats {
            unix: 0,
            dos: 0,
            mac: 1,
        };
        assert_eq!(mac_only.detect_bytes(b"plain"), Some(MAC));

        let mut none_enabled = Formats {
            unix: 0,
            dos: 0,
            mac: 0,
        };
        assert_eq!(none_enabled.detect_bytes(b"hello\n"), None);
    }
}
