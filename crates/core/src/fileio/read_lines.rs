//! Detection of file line endings and insertion of one decoded block into memline.
use super::read_support::ReadHost;
use crate::{
    codec::sha256::{Context, reovim_sha256_update},
    options::{reovim_default_fileformat, reovim_set_fileformat},
    storage::memline::reovim_ml_append_current,
};
use core::{ffi::c_void, slice};

pub(super) const UNIX: i32 = 0;
pub(super) const DOS: i32 = 1;
pub(super) const MAC: i32 = 2;
pub(super) const UNKNOWN: i32 = -1;
unsafe extern "C" {
    fn memchr(data: *const c_void, byte: i32, len: usize) -> *mut c_void;
}

/// The enabled formats are counts while guessing, and boolean options thereafter.
#[repr(C)]
pub(super) struct Formats {
    pub unix: i32,
    pub dos: i32,
    pub mac: i32,
}
impl Formats {
    pub(super) unsafe fn detect(
        &mut self,
        data: *const u8,
        size: usize,
        set: bool,
        h: &ReadHost,
    ) -> i32 {
        unsafe {
            let options = (*h.messages()).options;
            let bytes = slice::from_raw_parts(data, size);
            let mut format = UNKNOWN;
            if self.dos != 0 || self.unix != 0 {
                if self.mac != 0 {
                    self.mac = 1;
                }
                let mut before_cr = false;
                for (i, &byte) in bytes.iter().enumerate() {
                    if byte == b'\n' {
                        format = if self.unix == 0
                            || (self.dos != 0 && i > 0 && bytes[i - 1] == b'\r')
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
                    format = reovim_default_fileformat(options);
                }
            }
            if format == UNKNOWN {
                format = if self.mac != 0 {
                    MAC
                } else {
                    reovim_default_fileformat(options)
                };
            }
            if set {
                reovim_set_fileformat(format, 2, options);
            }
            format
        }
    }
}
#[repr(C)]
pub(super) struct LineBlock {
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
pub(super) struct LineInput {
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
pub(super) enum ScanResult {
    Continue = 0,
    Stop = 1,
    Retry = 2,
}
impl LineBlock {
    unsafe fn append(&mut self, input: &LineInput, h: &ReadHost) -> ScanResult {
        unsafe {
            if self.skip != 0 {
                self.skip -= 1;
                return ScanResult::Continue;
            }
            *self.cursor = 0;
            let mut len = self.cursor.offset_from(self.start) as i32 + 1;
            if self.format == DOS {
                if self.cursor > self.start && *self.cursor.sub(1) == b'\r' {
                    *self.cursor.sub(1) = 0;
                    len -= 1;
                } else if self.format_error != DOS {
                    if input.try_unix && !input.stdin && (input.buffer || (input.rewind)(input.fd))
                    {
                        self.format = UNIX;
                        if input.set_options {
                            reovim_set_fileformat(UNIX, 2, (*h.messages()).options);
                        }
                        return ScanResult::Retry;
                    }
                    self.format_error = DOS;
                }
            }
            if reovim_ml_append_current(
                self.line,
                self.start,
                len,
                i32::from(input.new_file),
                h.lines(),
            ) == 0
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

    pub(super) unsafe fn scan(&mut self, input: &LineInput, h: &ReadHost) -> ScanResult {
        unsafe {
            if self.format == MAC {
                while self.size > 0 {
                    self.size -= 1;
                    match *self.cursor {
                        0 => *self.cursor = b'\n',
                        b'\n' => *self.cursor = b'\r',
                        b'\r' => {
                            let result = self.append(input, h);
                            if !matches!(result, ScanResult::Continue) {
                                return result;
                            }
                            self.start = self.cursor.add(1);
                        }
                        _ => {}
                    }
                    self.cursor = self.cursor.add(1);
                }
                self.size = -1;
            } else {
                let end = self.cursor.offset(self.size);
                while self.cursor < end {
                    let nl = memchr(
                        self.cursor.cast(),
                        b'\n'.into(),
                        end.offset_from(self.cursor) as usize,
                    )
                    .cast::<u8>();
                    let limit = if nl.is_null() { end } else { nl };
                    let mut scan = self.cursor;
                    while scan < limit {
                        let nul =
                            memchr(scan.cast(), 0, limit.offset_from(scan) as usize).cast::<u8>();
                        if nul.is_null() {
                            break;
                        }
                        *nul = b'\n';
                        scan = nul.add(1);
                    }
                    self.cursor = limit;
                    if nl.is_null() {
                        break;
                    }
                    let result = self.append(input, h);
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
