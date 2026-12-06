//! Open file and buffer input, bracket the read with autocommands, and preserve swap state.
use super::{
    encoding, messages as file_messages, names,
    read_lines::Formats,
    read_stream::{Input, Stream},
    read_support, retired,
};
#[cfg(windows)]
pub(super) use crate::ffi::libc_ext::_close as close;
#[cfg(not(windows))]
pub(super) use crate::ffi::libc_ext::close;
use crate::{
    autocmd::dispatch::reovim_autocmd_apply_exarg,
    filesystem::{
        Stat, reovim_os_file_is_writable, reovim_os_fileinfo, reovim_os_getperm, reovim_os_open,
    },
    message::{reovim_emsg, reovim_msg_end},
    options::{field, reovim_shortmess},
    storage::{
        change::reovim_change_save_format, memfile::MemFile,
        memline::lifecycle::reovim_storage_check_swap,
    },
    text::length,
    upcalls_l4_eval::reovim_upcall_l4e_aborting,
    value::abi_types::Exarg,
    value::{mbyte::Position, window::reovim_bt_dontwrite},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

pub(super) use crate::upcalls_l8_l9::reovim_upcall_l8_shada_check_marks_read as check_marks_read;
pub(super) struct Reader {
    pub(super) i: Input,
    pub(super) short: *mut u8,
    pub(super) silent: bool,
    pub(super) saved_scroll: i32,
    pub(super) kind: i32,
    pub(super) was_empty: bool,
}
struct Names {
    buf: *mut c_void,
    full: *mut u8,
    short: *mut u8,
    uses_full: bool,
    uses_short: bool,
}
impl Names {
    unsafe fn changed(&self) -> bool {
        unsafe {
            let b = *crate::value::window::host::current_buf();
            b != self.buf
                || (self.uses_full
                    && self.full != *field::<*mut u8>(b, crate::value::window::BUFFER_FULL_NAME))
                || (self.uses_short
                    && self.short != *field::<*mut u8>(b, crate::value::window::BUF_FNAME))
        }
    }
}
impl Reader {
    pub(super) unsafe fn event(&self, n: usize, name: *mut u8, buf: *mut c_void) -> bool {
        unsafe {
            reovim_autocmd_apply_exarg(
                retired::INPUT_EVENTS[n],
                name,
                self.short,
                false,
                buf,
                self.i.cmd.cast(),
            )
        }
    }
    pub(super) unsafe fn message(&self, name: *mut u8, id: i32) {
        unsafe {
            file_messages::message(
                *crate::value::window::host::current_buf(),
                name,
                retired::file_input_translation(id),
            );
        }
    }
    pub(super) unsafe fn end(&self, status: i32) -> i32 {
        unsafe {
            let mf = *field::<*mut MemFile>(
                *crate::value::window::host::current_buf(),
                crate::value::window::BUFFER_MEMFILE,
            );
            if !mf.is_null() && (*mf).dirty == crate::value::window::MEMFILE_DIRTY_NOSYNC {
                (*mf).dirty = crate::value::window::MEMFILE_DIRTY_YES;
            }
            status
        }
    }
    unsafe fn read_formats(&self) -> Formats {
        unsafe {
            let f = CStr::from_ptr(crate::options::host::fileformats().read().cast()).to_bytes();
            Formats {
                unix: i32::from(f.contains(&b'x')),
                dos: i32::from(f.contains(&b'd')),
                mac: i32::from(f.contains(&b'm')),
            }
        }
    }
    unsafe fn prepare(&mut self) -> Result<(), i32> {
        unsafe {
            let b = *crate::value::window::host::current_buf();
            *read_support::autocmd_did_filetype(b) = false;
            *field::<i32>(b, crate::value::window::BUFFER_NOEOL_LINE) = 0;
            if (*field::<*mut u8>(b, crate::value::window::BUFFER_FULL_NAME)).is_null()
                && !self.i.filter()
                && !self.i.name.is_null()
                && CStr::from_ptr((*crate::value::window::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'f')
                && self.i.flags & 0x10 == 0
                && read_support::set_name(self.i.name, self.short) == 0
            {
                return Err(0);
            }
            let b = *crate::value::window::host::current_buf();
            let full = *field::<*mut u8>(b, crate::value::window::BUFFER_FULL_NAME);
            let short = *field::<*mut u8>(b, crate::value::window::BUF_FNAME);
            let names = Names {
                buf: b,
                full,
                short,
                uses_full: self.i.name == full || self.short == full,
                uses_short: self.i.name == short || self.short == short,
            };
            *crate::value::window::host::ex_no_reprint() = true;
            *crate::value::window::host::need_fileinfo() = false;
            if self.short.is_null() {
                self.short = self.i.name;
            }
            if cfg!(unix) {
                self.i.name = self.short;
            }
            let set_start = |b| {
                let p = field::<Position>(b, crate::value::window::BUFFER_OPERATION_START);
                let old = *p;
                (*p).line = if self.i.from == 0 { 1 } else { self.i.from };
                (*p).col = 0;
                old
            };
            if !self.i.filter() && !self.i.stdin() && !self.i.buffer() {
                let old = set_start(b);
                let intercepted = if self.i.newfile() {
                    self.event(0, ptr::null_mut(), b)
                } else {
                    self.event(1, self.short, ptr::null_mut())
                };
                if intercepted {
                    let ok = !reovim_upcall_l4e_aborting();
                    if ok && self.i.newfile() {
                        *field::<i32>(
                            *crate::value::window::host::current_buf(),
                            crate::value::window::BUFFER_FLAGS,
                        ) &= !super::retired::BF_NOTEDITED;
                    }
                    return Err(i32::from(ok));
                }
                *field::<Position>(
                    *crate::value::window::host::current_buf(),
                    crate::value::window::BUFFER_OPERATION_START,
                ) = old;
                if self.i.flags & crate::value::window::BUFFER_READ_NOFILE != 0 {
                    return Err(2);
                }
            }
            *crate::message::host::scroll() = i32::from(
                !((reovim_shortmess(b'o'.into()) && retired::msg_listdo_overwrite() == 0
                    || *field::<bool>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_HELP,
                    ))
                    && *crate::message::host::verbose_level() == 0),
            );
            let name = self.i.name;
            let reject = |msg, status| {
                if msg != 2 || !self.silent {
                    self.message(name, msg);
                }
                reovim_msg_end();
                *crate::message::host::scroll() = self.saved_scroll;
                Err(status)
            };
            if !name.is_null() && *name != 0 {
                let len = length(name);
                if len >= super::retired::MAXPATHL {
                    return reject(1, 0);
                }
                if crate::paths::native::after_separator(name, name.add(len)) {
                    return reject(2, 2);
                }
            }
            let perm = if self.i.stdin() || name.is_null() {
                0
            } else {
                reovim_os_getperm(name)
            };
            let kind = super::retired::file_input_kind(perm);
            if !self.i.stdin()
                && !self.i.buffer()
                && !self.i.fifo()
                && perm >= 0
                && !matches!(kind, 0..=2)
                && !(kind == 3 && !name.is_null() && names::reovim_fileio_is_dev_fd(name))
            {
                return if kind == 4 {
                    reject(2, 2)
                } else {
                    reject(3, 0)
                };
            }
            self.kind = if cfg!(unix) { kind } else { 0 };
            encoding::reovim_fileio_set_options(self.i.set_options, self.i.cmd.cast());
            let b = *crate::value::window::host::current_buf();
            let check_ro = self.i.newfile()
                && *field::<i32>(b, crate::value::window::BUFFER_FLAGS)
                    & crate::value::window::BUFFER_CHECK_READONLY_FLAG
                    != 0;
            if check_ro && !*crate::value::window::host::readonly_mode() {
                *field::<i32>(b, crate::value::window::BUFFER_READONLY) = 0;
            }
            let mut info = Stat::default();
            #[cfg(unix)]
            let mut swap_mode = -1;
            if self.i.newfile() && !self.i.stdin() && !self.i.buffer() && !self.i.fifo() {
                reovim_os_fileinfo(name, &mut info);
                let (sec, ns) = info.modified_time();
                super::reovim_fileio_store_metadata(
                    field(b, crate::value::window::BUFFER_MODIFIED_SECONDS),
                    field(b, crate::value::window::BUFFER_MODIFIED_NANOSECONDS),
                    field(b, crate::value::window::READ_MTIME_NS + 8),
                    field(b, super::retired::orig_mode_offset()),
                    sec,
                    ns,
                    info.size,
                    info.mode,
                );
                *field::<i64>(b, crate::value::window::READ_MTIME) = sec;
                *field::<i64>(b, crate::value::window::READ_MTIME_NS) = ns;
                #[cfg(unix)]
                if info.mode != 0 {
                    swap_mode = (info.mode as i32 & 0o644) | 0o600;
                }
                *field::<i32>(b, crate::value::window::BUFFER_FLAGS) &=
                    !(crate::value::window::BUFFER_NEW_FLAG | 0x20);
            }
            let mut file_ro = false;
            if !self.i.buffer() && !self.i.stdin() {
                file_ro = !self.i.newfile()
                    || *crate::value::window::host::readonly_mode()
                    || perm & 0o222 == 0
                    || reovim_os_file_is_writable(name) == 0;
                self.i.fd = reovim_os_open(name, super::retired::O_RDONLY, 0);
            }
            if self.i.fd < 0 {
                *crate::message::host::scroll() = self.saved_scroll;
                if !self.i.newfile() {
                    return Err(0);
                }
                if perm != super::retired::UV_ENOENT {
                    let big = self.i.fd == super::retired::UV_EFBIG
                        || self.i.fd == super::retired::UV_EOVERFLOW;
                    self.message(self.short, if big { 6 } else { 7 });
                    *field::<i32>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_READONLY,
                    ) = 1;
                    return Err(0);
                }
                *field::<i32>(b, crate::value::window::BUFFER_FLAGS) |=
                    crate::value::window::BUFFER_NEW_FLAG;
                if !reovim_bt_dontwrite(b) {
                    reovim_storage_check_swap(true);
                    if names.changed() {
                        super::retired::read_changed_error();
                        return Err(0);
                    }
                }
                if !self.silent {
                    self.message(
                        self.short,
                        if crate::paths::native::directory_exists(name) {
                            4
                        } else {
                            5
                        },
                    );
                }
                check_marks_read();
                if !self.i.cmd.is_null() {
                    encoding::reovim_fileio_set_encoding(
                        self.i.cmd.cast(),
                        super::retired::K_OPT_FILEENCODING,
                    );
                }
                self.event(2, self.short, *crate::value::window::host::current_buf());
                reovim_change_save_format(*crate::value::window::host::current_buf());
                return Err(i32::from(!reovim_upcall_l4e_aborting()));
            }
            if check_ro && file_ro || *field::<bool>(b, crate::value::window::BUFFER_HELP) {
                *field::<i32>(b, crate::value::window::BUFFER_READONLY) = 1;
            }
            if self.i.set_options {
                if !self.i.buffer() {
                    *field::<i32>(b, crate::value::window::BUFFER_EOF) = 0;
                    *field::<i32>(b, crate::value::window::BUFFER_START_EOF) = 0;
                    *field::<i32>(b, crate::value::window::BUFFER_EOL) = 1;
                    *field::<i32>(b, crate::value::window::BUFFER_START_EOL) = 1;
                }
                *field::<i32>(b, crate::value::window::BUFFER_BOM) = 0;
                *field::<i32>(b, crate::value::window::BUFFER_START_BOM) = 0;
            }
            if !reovim_bt_dontwrite(b) {
                reovim_storage_check_swap(self.i.newfile());
                if !self.i.stdin() && names.changed() {
                    super::retired::read_changed_error();
                    if !self.i.buffer() {
                        close(self.i.fd);
                    }
                    return Err(0);
                }
                #[cfg(unix)]
                if swap_mode > 0 {
                    let mf = *field::<*mut MemFile>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_MEMFILE,
                    );
                    if !mf.is_null() && !(*mf).name.is_null() {
                        let mut swap = Stat::default();
                        if swap_mode & 0o44 == 0o40
                            && reovim_os_fileinfo((*mf).name, &mut swap)
                            && info.gid != swap.gid
                            && crate::filesystem::operations::reovim_os_fchown(
                                (*mf).fd,
                                u32::MAX,
                                info.gid as u32,
                            ) == -1
                        {
                            swap_mode &= 0o600;
                        }
                        crate::filesystem::operations::reovim_os_setperm((*mf).name, swap_mode);
                    }
                }
            }
            if *crate::value::window::host::swap_action() == crate::value::window::SWAP_QUIT {
                if !self.i.buffer() && !self.i.stdin() {
                    close(self.i.fd);
                }
                return Err(0);
            }
            *crate::value::window::host::no_wait_return() += 1;
            let old = set_start(*crate::value::window::host::current_buf());
            self.i.formats = self.read_formats();
            if !self.i.buffer() {
                let saved = *crate::message::host::scroll();
                let n = *crate::message::host::scrolled();
                if !self.i.stdin() {
                    close(self.i.fd);
                }
                *crate::message::host::scroll() = 1;
                if self.i.filter() {
                    self.event(
                        3,
                        ptr::null_mut(),
                        *crate::value::window::host::current_buf(),
                    );
                } else if self.i.stdin() {
                    self.event(
                        4,
                        ptr::null_mut(),
                        *crate::value::window::host::current_buf(),
                    );
                } else if self.i.newfile() {
                    self.event(
                        5,
                        ptr::null_mut(),
                        *crate::value::window::host::current_buf(),
                    );
                } else {
                    self.event(6, self.short, ptr::null_mut());
                }
                self.i.formats = self.read_formats();
                *field::<Position>(
                    *crate::value::window::host::current_buf(),
                    crate::value::window::BUFFER_OPERATION_START,
                ) = old;
                if *crate::message::host::scrolled() == n {
                    *crate::message::host::scroll() = saved;
                }
                if reovim_upcall_l4e_aborting() {
                    *crate::value::window::host::no_wait_return() -= 1;
                    *crate::message::host::scroll() = self.saved_scroll;
                    *field::<i32>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_READONLY,
                    ) = 1;
                    return Err(0);
                }
                if !self.i.stdin() {
                    let changed = names.changed();
                    if !changed {
                        self.i.fd = reovim_os_open(name, super::retired::O_RDONLY, 0);
                    }
                    if changed || self.i.fd < 0 {
                        *crate::value::window::host::no_wait_return() -= 1;
                        *crate::message::host::scroll() = self.saved_scroll;
                        reovim_emsg(super::retired::file_input_translation(if self.i.fd < 0 {
                            8
                        } else {
                            9
                        }));
                        *field::<i32>(
                            *crate::value::window::host::current_buf(),
                            crate::value::window::BUFFER_READONLY,
                        ) = 1;
                        return Err(0);
                    }
                }
            }
            self.was_empty = *field::<i32>(
                *crate::value::window::host::current_buf(),
                crate::value::window::BUFFER_MLFLAGS,
            ) & crate::value::window::EMPTY_ML_FLAG
                != 0;
            if !retired::recoverymode()
                && !self.i.filter()
                && self.i.flags & 0x10 == 0
                && !self.silent
                && !self.i.stdin()
                && !self.i.buffer()
            {
                self.message(self.short, 0);
            }
            *crate::message::host::scroll() = 0;
            self.i.lines_before = *field::<i32>(
                *crate::value::window::host::current_buf(),
                crate::value::window::BUF_LINES,
            );
            Ok(())
        }
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_fileio_read(
    name: *mut u8,
    short: *mut u8,
    from: i32,
    skip: i32,
    count: i32,
    cmd: *mut Exarg,
    flags: i32,
    silent: bool,
) -> i32 {
    unsafe {
        let i = Input {
            name,
            cmd: cmd.cast(),
            from,
            skip,
            count,
            flags,
            fd: retired::stdin_fd().max(0),
            lines_before: 0,
            formats: Formats {
                unix: 0,
                dos: 0,
                mac: 0,
            },
            set_options: flags & 9 != 0 || (!cmd.is_null() && (*cmd).read_edit != 0),
        };
        let mut r = Reader {
            i,
            short,
            silent,
            saved_scroll: *crate::message::host::scroll(),
            kind: 0,
            was_empty: false,
        };
        if let Err(status) = r.prepare() {
            return r.end(status);
        }
        let out = Stream::new(&mut r.i).run();
        r.finish(out)
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn readfile(
    name: *mut u8,
    short: *mut u8,
    from: i32,
    skip: i32,
    count: i32,
    eap: *mut Exarg,
    flags: i32,
    silent: bool,
) -> i32 {
    unsafe { reovim_fileio_read(name, short, from, skip, count, eap, flags, silent) }
}
