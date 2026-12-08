//! Swap information and attention report formatting in Safe Rust.
use super::{native, *};
use core::{ffi::CStr, fmt::Write as _};

/// Safe Rust byte buffer builder for swapfile discovery and `E325: ATTENTION` reports.
pub(super) struct SwapReport<'a> {
    out: &'a mut Vec<u8>,
}

impl<'a> SwapReport<'a> {
    #[inline]
    pub(super) fn new(out: &'a mut Vec<u8>) -> Self {
        Self { out }
    }

    #[inline]
    fn push_str(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
    }

    #[inline]
    fn push_bytes(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    #[inline]
    fn push_i32(&mut self, number: i32) {
        let mut num_buf = String::with_capacity(16);
        let _ = write!(&mut num_buf, "{number}");
        self.push_str(&num_buf);
    }

    fn append_owner_and_date(&mut self, owner: Option<&[u8]>, date: &[u8]) {
        if let Some(user) = owner {
            self.push_str("          owned by: ");
            self.push_bytes(user);
            self.push_str("   dated: ");
        } else {
            self.push_str("             dated: ");
        }
        self.push_bytes(date);
    }

    fn append_zero_block_details(&mut self, details: ZeroBlockSummary<'_>) {
        match details {
            ZeroBlockSummary::Vim30 => {
                self.push_str("         [from Vim version 3.0]");
            }
            ZeroBlockSummary::InvalidId => {
                self.push_str("         [does not look like a Nvim swap file]");
            }
            ZeroBlockSummary::GarbledStrings => {
                self.push_str("         [garbled strings (not nul terminated)]");
            }
            ZeroBlockSummary::Valid {
                filename,
                modified,
                user,
                hostname,
                pid,
                running,
                magic_wrong,
            } => {
                self.push_str("         file name: ");
                if filename.is_empty() {
                    self.push_str("[No Name]");
                } else {
                    self.push_bytes(filename);
                }
                self.push_str("\n          modified: ");
                self.push_str(if modified { "YES" } else { "no" });
                if !user.is_empty() {
                    self.push_str("\n         user name: ");
                    self.push_bytes(user);
                }
                if !hostname.is_empty() {
                    self.push_str(if !user.is_empty() {
                        "   host name: "
                    } else {
                        "\n         host name: "
                    });
                    self.push_bytes(hostname);
                }
                if pid != 0 {
                    self.push_str("\n        process ID: ");
                    self.push_i32(pid);
                    if running {
                        self.push_str(" (STILL RUNNING)");
                    }
                }
                if magic_wrong {
                    self.push_str("\n         [not usable on this computer]");
                }
            }
        }
    }

    fn append_attention_file_status(&mut self, fname: &[u8], file_date: Option<(&[u8], bool)>) {
        self.push_str("While opening file \"");
        self.push_bytes(fname);
        self.push_str("\"\n");
        match file_date {
            None => self.push_str("      CANNOT BE FOUND"),
            Some((date, newer_than_swap)) => {
                self.push_str("             dated: ");
                self.push_bytes(date);
                if newer_than_swap {
                    self.push_str("      NEWER than swap file!\n");
                }
            }
        }
    }

    fn append_attention_guidance(&mut self, fname: &[u8], swap_name: &[u8]) {
        self.push_str(
            "\n(1) Another program may be editing the same file.  If this is the case,\n    \
             be careful not to end up with two different instances of the same\n    \
             file when making changes.  Quit, or continue with caution.\n",
        );
        self.push_str("(2) An edit session for this file crashed.\n");
        self.push_str("    If this is the case, use \":recover\" or \"nvim -r ");
        self.push_bytes(fname);
        self.push_str("\"\n    to recover the changes (see \":help recovery\").\n");
        self.push_str("    If you did this already, delete the swap file \"");
        self.push_bytes(swap_name);
        self.push_str("\"\n    to avoid this message.\n");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZeroBlockSummary<'a> {
    Vim30,
    InvalidId,
    GarbledStrings,
    Valid {
        filename: &'a [u8],
        modified: bool,
        user: &'a [u8],
        hostname: &'a [u8],
        pid: i32,
        running: bool,
        magic_wrong: bool,
    },
}

#[inline]
fn nul_terminated_prefix(buf: &[u8]) -> &[u8] {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..len]
}

/// Appends the `Swap file "<name>" already exists!` dialog footer to `out`.
pub(super) fn append_dialog_tail(out: &mut Vec<u8>, display_name: &[u8]) {
    let mut report = SwapReport::new(out);
    report.push_str("Swap file \"");
    report.push_bytes(display_name);
    report.push_str("\" already exists!");
}

/// # Safety
/// `name` is a valid NUL-terminated path C string on the main thread.
pub unsafe fn swap_info(name: *mut u8, out: &mut Vec<u8>) -> i64 {
    assert!(!name.is_null());
    let mut report = SwapReport::new(out);
    let mut time = 0i64;
    // SAFETY: Caller passes a valid NUL-terminated swapfile path on the main thread.
    unsafe {
        if let Some((stamp, uid)) = native::report_stat_pair(CStr::from_ptr(name.cast())) {
            let mut user = [0u8; 40];
            let owner = if cfg!(unix) && native::report_username(uid, &mut user) == 1 {
                Some(nul_terminated_prefix(&user))
            } else {
                None
            };
            time = stamp;
            let mut date = [0u8; 100];
            let date_ptr =
                native::os_ctime_r((&time as *const i64).cast(), date.as_mut_ptr(), 100, true);
            let date_bytes = if date_ptr.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(date_ptr.cast()).to_bytes()
            };
            report.append_owner_and_date(owner, date_bytes);
        }
        let fd = native::os_open(name, 0i32, 0);
        if fd >= 0 {
            let mut block = super::empty_zero_block();
            if native::read_eintr(fd, (&raw mut block).cast(), mem::size_of::<ZeroBlock>())
                == mem::size_of::<ZeroBlock>() as isize
            {
                let z = &block;
                let z_ptr = core::ptr::from_ref(z);
                let summary = if z.version[..7] == *b"VIM 3.0" {
                    ZeroBlockSummary::Vim30
                } else if !reovim_ml_check_id(z_ptr) {
                    ZeroBlockSummary::InvalidId
                } else if !reovim_ml_check_strings(z_ptr) {
                    ZeroBlockSummary::GarbledStrings
                } else {
                    let pid = reovim_ml_bytes_to_long(z.pid.as_ptr());
                    let running = if pid != 0 {
                        let r = lifecycle::reovim_storage_process_running(z_ptr, name);
                        native::set_proc_running(r);
                        r != 0
                    } else {
                        false
                    };
                    ZeroBlockSummary::Valid {
                        filename: nul_terminated_prefix(&z.filename),
                        modified: z.filename[899] != 0,
                        user: nul_terminated_prefix(&z.user),
                        hostname: nul_terminated_prefix(&z.hostname),
                        pid: pid as i32,
                        running,
                        magic_wrong: reovim_ml_magic_wrong(z_ptr) != 0,
                    }
                };
                report.append_zero_block_details(summary);
            } else {
                report.push_str("         [cannot be read]");
            }
            native::close(fd);
        } else {
            report.push_str("         [cannot be opened]");
        }
        report.push_str("\n");
    }
    time
}

/// # Safety
/// `buffer` is a live `buf_T`, and `name`/`display` are valid NUL-terminated path C strings.
pub unsafe fn attention(buffer: *mut c_void, name: *mut u8, display: *mut u8, out: &mut Vec<u8>) {
    // SAFETY: Caller passes a live `buf_T` and valid NUL-terminated path strings on the main thread.
    unsafe {
        let buf_ref = reovim_base::typed_refs::LiveBuffer::from_raw(buffer).expect("live buffer");
        let fname = buf_ref.read(reovim_base::typed_refs::buf::FNAME);
        assert!(!fname.is_null());
        let fname_bytes = CStr::from_ptr(fname.cast()).to_bytes();
        let display_bytes = if display.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(display.cast()).to_bytes()
        };
        let name_bytes = if name.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(name.cast()).to_bytes()
        };
        native::attention_error();
        {
            let mut report = SwapReport::new(out);
            report.push_str("Found a swap file by the name \"");
            report.push_bytes(display_bytes);
            report.push_str("\"\n");
        }
        let swap_time = swap_info(name, out);
        let mut date = [0u8; 50];
        let file_date = if !fname.is_null()
            && let Some((time, _uid)) = native::report_stat_pair(CStr::from_ptr(fname.cast()))
        {
            let date_ptr =
                native::os_ctime_r((&time as *const i64).cast(), date.as_mut_ptr(), 50, true);
            let date_bytes = if date_ptr.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(date_ptr.cast()).to_bytes()
            };
            Some((date_bytes, swap_time != 0 && time > swap_time))
        } else {
            None
        };
        let mut report = SwapReport::new(out);
        report.append_attention_file_status(fname_bytes, file_date);
        report.append_attention_guidance(fname_bytes, name_bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_report_formats_owner_zero_block_and_attention_guidance() {
        let mut out = Vec::new();
        {
            let mut r = SwapReport::new(&mut out);
            r.append_owner_and_date(Some(b"alice"), b"Mon Dec  8 17:00:00 2026\n");
            r.append_zero_block_details(ZeroBlockSummary::Valid {
                filename: b"/tmp/demo.rs",
                modified: true,
                user: b"alice",
                hostname: b"mini",
                pid: 4242,
                running: true,
                magic_wrong: false,
            });
        }
        let rendered = core::str::from_utf8(&out).expect("utf8");
        assert!(rendered.contains("owned by: alice   dated: Mon Dec  8 17:00:00 2026\n"));
        assert!(rendered.contains("file name: /tmp/demo.rs"));
        assert!(rendered.contains("modified: YES"));
        assert!(rendered.contains("user name: alice   host name: mini"));
        assert!(rendered.contains("process ID: 4242 (STILL RUNNING)"));

        let mut attn = Vec::new();
        {
            let mut r = SwapReport::new(&mut attn);
            r.append_attention_file_status(b"demo.rs", Some((b"Tue Dec  9\n", true)));
            r.append_attention_guidance(b"demo.rs", b".demo.rs.swp");
        }
        append_dialog_tail(&mut attn, b"~/.local/.demo.rs.swp");
        let attn_str = core::str::from_utf8(&attn).expect("utf8");
        assert!(attn_str.contains("While opening file \"demo.rs\"\n"));
        assert!(attn_str.contains("NEWER than swap file!\n"));
        assert!(attn_str.contains("nvim -r demo.rs"));
        assert!(attn_str.contains("delete the swap file \".demo.rs.swp\""));
        assert!(attn_str.ends_with("Swap file \"~/.local/.demo.rs.swp\" already exists!"));
    }

    #[test]
    fn swap_report_formats_error_variants_and_unnamed_file() {
        let mut out = Vec::new();
        {
            let mut r = SwapReport::new(&mut out);
            r.append_owner_and_date(None, b"date\n");
            r.append_zero_block_details(ZeroBlockSummary::Vim30);
            r.append_zero_block_details(ZeroBlockSummary::InvalidId);
            r.append_zero_block_details(ZeroBlockSummary::GarbledStrings);
            r.append_zero_block_details(ZeroBlockSummary::Valid {
                filename: b"",
                modified: false,
                user: b"",
                hostname: b"hostonly",
                pid: 0,
                running: false,
                magic_wrong: true,
            });
            r.append_attention_file_status(b"missing.rs", None);
        }
        let s = core::str::from_utf8(&out).expect("utf8");
        assert!(s.contains("             dated: date\n"));
        assert!(s.contains("[from Vim version 3.0]"));
        assert!(s.contains("[does not look like a Nvim swap file]"));
        assert!(s.contains("[garbled strings (not nul terminated)]"));
        assert!(s.contains("file name: [No Name]"));
        assert!(s.contains("modified: no"));
        assert!(s.contains("\n         host name: hostonly"));
        assert!(s.contains("[not usable on this computer]"));
        assert!(s.contains("CANNOT BE FOUND"));
    }
}
