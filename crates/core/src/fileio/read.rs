//! Open file and buffer input, bracket the read with autocommands, and preserve swap state.
use super::{
    encoding, messages as file_messages, names,
    read_lines::Formats,
    read_stream::{Input, Stream},
    read_support,
    retired::{self, FileInputKind, FileInputMsg, FileReadEvent},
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
    options::reovim_shortmess,
    storage::{
        change::reovim_change_save_format, memfile::MemFile,
        memline::lifecycle::reovim_storage_check_swap,
    },
    text::length,
    upcalls_features::reovim_upcall_feat_ex_aborting,
    value::abi_types::Exarg,
    value::window::reovim_bt_dontwrite,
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
    pub(super) kind: FileInputKind,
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
    fn changed(&self) -> bool {
        use reovim_base::typed_refs::{LiveBuffer, buf};
        // SAFETY: Called on the editor main thread while `curbuf` is valid.
        unsafe {
            let b = *crate::value::window::host::current_buf();
            if b != self.buf {
                return true;
            }
            LiveBuffer::from_raw(b).is_none_or(|lb| {
                (self.uses_full && self.full != lb.read(buf::FULL_NAME))
                    || (self.uses_short && self.short != lb.read(buf::FNAME))
            })
        }
    }
}
impl Reader {
    pub(super) fn event(
        &self,
        ev: FileReadEvent,
        name: Option<&CStr>,
        buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> bool {
        let name_ptr = name.map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast());
        let buf_ptr = buf.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
        // SAFETY: Runs on the editor main thread with valid `self.i.cmd`, optional CStr `name`, and live `buf`.
        unsafe {
            reovim_autocmd_apply_exarg(
                ev.event_id(),
                name_ptr,
                self.short,
                false,
                buf_ptr,
                self.i.cmd.cast(),
            )
        }
    }
    pub(super) fn message(&self, name: Option<&CStr>, msg: FileInputMsg) {
        file_messages::message(
            crate::value::window::host::curbuf_live(),
            name,
            msg.as_cstr(),
        );
    }
    pub(super) fn end(&self, status: i32) -> i32 {
        use reovim_base::typed_refs::{LiveBuffer, buf};
        // SAFETY: Called on the editor main thread while `curbuf` is valid.
        unsafe {
            let mf = LiveBuffer::from_raw(*crate::value::window::host::current_buf())
                .map_or(ptr::null_mut(), |b| b.read(buf::MEMFILE).cast::<MemFile>());
            if !mf.is_null() && (*mf).dirty == crate::value::window::MEMFILE_DIRTY_NOSYNC {
                (*mf).dirty = crate::value::window::MEMFILE_DIRTY_YES;
            }
            status
        }
    }
    fn read_formats(&self) -> Formats {
        // SAFETY: `'fileformats'` global option string is initialized and NUL-terminated on the main thread.
        let f = unsafe {
            CStr::from_ptr(
                reovim_base::option_values::FILEFORMATS
                    .as_ptr()
                    .read()
                    .cast(),
            )
            .to_bytes()
        };
        Formats {
            unix: i32::from(f.contains(&b'x')),
            dos: i32::from(f.contains(&b'd')),
            mac: i32::from(f.contains(&b'm')),
        }
    }
    fn prepare(&mut self) -> Result<(), i32> {
        use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};
        // SAFETY: Called on the editor main thread with initialized `Reader` and live `curbuf`.
        unsafe {
            let b = *crate::value::window::host::current_buf();
            if let Some(mut lb) = LiveBufferMut::from_raw(b) {
                lb.write(buf::AU_DID_FILETYPE, false);
                lb.write(buf::NOEOL_LINE, 0);
                if lb.read(buf::FULL_NAME).is_null()
                    && !self.i.filter()
                    && !self.i.name.is_null()
                    && reovim_base::option_values::CPOPTIONS.has_flag(b'f')
                    && self.i.flags & 0x10 == 0
                    && !read_support::set_name(
                        Some(CStr::from_ptr(self.i.name.cast())),
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                    )
                {
                    return Err(0);
                }
            }
            let b = *crate::value::window::host::current_buf();
            let (full, short) = LiveBuffer::from_raw(b)
                .map_or((ptr::null_mut(), ptr::null_mut()), |lb| {
                    (lb.read(buf::FULL_NAME), lb.read(buf::FNAME))
                });
            let names = Names {
                buf: b,
                full,
                short,
                uses_full: self.i.name == full || self.short == full,
                uses_short: self.i.name == short || self.short == short,
            };
            reovim_base::editor_globals::set_ex_no_reprint(true);
            reovim_base::editor_globals::set_need_fileinfo(false);
            if self.short.is_null() {
                self.short = self.i.name;
            }
            if cfg!(unix) {
                self.i.name = self.short;
            }
            let set_start = |b| {
                let mut old = reovim_base::Position {
                    line: 1,
                    col: 0,
                    extra: 0,
                };
                if let Some(mut lb) = LiveBufferMut::from_raw(b) {
                    old = lb.read(buf::OP_START);
                    let mut next = old;
                    next.line = if self.i.from == 0 { 1 } else { self.i.from };
                    next.col = 0;
                    lb.write(buf::OP_START, next);
                }
                old
            };
            if !self.i.filter() && !self.i.stdin() && !self.i.buffer() {
                let old = set_start(b);
                let intercepted = if self.i.newfile() {
                    self.event(FileReadEvent::BufReadCmd, None, LiveBuffer::from_raw(b))
                } else {
                    self.event(
                        FileReadEvent::FileReadCmd,
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                        None,
                    )
                };
                if intercepted {
                    let ok = !reovim_upcall_feat_ex_aborting();
                    if ok
                        && self.i.newfile()
                        && let Some(mut cur) =
                            LiveBufferMut::from_raw(*crate::value::window::host::current_buf())
                    {
                        let flags = cur.read(buf::FLAGS);
                        cur.write(buf::FLAGS, flags & !super::retired::BF_NOTEDITED);
                    }
                    return Err(i32::from(ok));
                }
                if let Some(mut cur) =
                    LiveBufferMut::from_raw(*crate::value::window::host::current_buf())
                {
                    cur.write(buf::OP_START, old);
                }
                if self.i.flags & crate::value::window::BUFFER_READ_NOFILE != 0 {
                    return Err(2);
                }
            }
            reovim_base::editor_globals::set_msg_scroll(i32::from(
                !((reovim_shortmess(b'o'.into()) && retired::msg_listdo_overwrite() == 0
                    || LiveBuffer::from_raw(*crate::value::window::host::current_buf())
                        .is_some_and(|lb| lb.read(buf::HELP)))
                    && reovim_base::option_values::VERBOSE.get() == 0),
            ));
            let name = self.i.name;
            let reject = |msg: FileInputMsg, status| {
                if msg != FileInputMsg::IsDirectory || !self.silent {
                    self.message((!name.is_null()).then(|| CStr::from_ptr(name.cast())), msg);
                }
                reovim_msg_end();
                reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
                Err(status)
            };
            if !name.is_null() && *name != 0 {
                let len = length(name);
                if len >= super::retired::MAXPATHL {
                    return reject(FileInputMsg::IllegalFileName, 0);
                }
                if crate::paths::native::after_separator(name, name.add(len)) {
                    return reject(FileInputMsg::IsDirectory, 2);
                }
            }
            let perm = if self.i.stdin() || name.is_null() {
                0
            } else {
                reovim_os_getperm(name)
            };
            let kind = FileInputKind::from_perm(perm);
            if !self.i.stdin()
                && !self.i.buffer()
                && !self.i.fifo()
                && perm >= 0
                && !kind.is_readable_directly()
                && !(kind == FileInputKind::CharSpecial
                    && !name.is_null()
                    && names::reovim_fileio_is_dev_fd(CStr::from_ptr(name.cast())))
            {
                return if kind == FileInputKind::Directory {
                    reject(FileInputMsg::IsDirectory, 2)
                } else {
                    reject(FileInputMsg::IsNotFile, 0)
                };
            }
            self.kind = if cfg!(unix) {
                kind
            } else {
                FileInputKind::Regular
            };
            encoding::reovim_fileio_set_options(self.i.set_options, self.i.cmd.cast());
            let b = *crate::value::window::host::current_buf();
            let Some(mut live_b) = LiveBufferMut::from_raw(b) else {
                return Err(0);
            };
            let check_ro = self.i.newfile()
                && live_b.read(buf::FLAGS) & crate::value::window::BUFFER_CHECK_READONLY_FLAG != 0;
            if check_ro && !reovim_base::editor_globals::readonlymode() {
                live_b.write(buf::READONLY, 0);
            }
            let mut info = Stat::default();
            #[cfg(unix)]
            let mut swap_mode = -1;
            if self.i.newfile() && !self.i.stdin() && !self.i.buffer() && !self.i.fifo() {
                reovim_os_fileinfo(name, &mut info);
                let (sec, ns) = info.modified_time();
                super::store_buffer_metadata(&mut live_b, sec, ns, info.size, info.mode);
                live_b.write(buf::MTIME_READ, sec);
                live_b.write(buf::MTIME_READ_NS, ns);
                #[cfg(unix)]
                if info.mode != 0 {
                    swap_mode = (info.mode as i32 & 0o644) | 0o600;
                }
                let flags = live_b.read(buf::FLAGS);
                live_b.write(
                    buf::FLAGS,
                    flags & !(crate::value::window::BUFFER_NEW_FLAG | 0x20),
                );
            }
            let mut file_ro = false;
            if !self.i.buffer() && !self.i.stdin() {
                file_ro = !self.i.newfile()
                    || reovim_base::editor_globals::readonlymode()
                    || perm & 0o222 == 0
                    || reovim_os_file_is_writable(name) == 0;
                self.i.fd = reovim_os_open(name, super::retired::O_RDONLY, 0);
            }
            if self.i.fd < 0 {
                reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
                if !self.i.newfile() {
                    return Err(0);
                }
                if perm != super::retired::UV_ENOENT {
                    let big = self.i.fd == super::retired::UV_EFBIG
                        || self.i.fd == super::retired::UV_EOVERFLOW;
                    self.message(
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                        if big {
                            FileInputMsg::FileTooBig
                        } else {
                            FileInputMsg::PermissionDenied
                        },
                    );
                    if let Some(mut cur) =
                        LiveBufferMut::from_raw(*crate::value::window::host::current_buf())
                    {
                        cur.write(buf::READONLY, 1);
                    }
                    return Err(0);
                }
                let flags = live_b.read(buf::FLAGS);
                live_b.write(buf::FLAGS, flags | crate::value::window::BUFFER_NEW_FLAG);
                if !reovim_bt_dontwrite(b) {
                    reovim_storage_check_swap(true);
                    if names.changed() {
                        super::retired::read_changed_error();
                        return Err(0);
                    }
                }
                if !self.silent {
                    self.message(
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                        if crate::paths::native::directory_exists(name) {
                            FileInputMsg::New
                        } else {
                            FileInputMsg::NewDirectory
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
                self.event(
                    FileReadEvent::BufNewFile,
                    (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                    crate::value::window::host::curbuf_live(),
                );
                reovim_change_save_format(*crate::value::window::host::current_buf());
                return Err(i32::from(!reovim_upcall_feat_ex_aborting()));
            }
            if check_ro && file_ro || live_b.read(buf::HELP) {
                live_b.write(buf::READONLY, 1);
            }
            if self.i.set_options {
                if !self.i.buffer() {
                    live_b.write(buf::EOF, 0);
                    live_b.write(buf::START_EOF, 0);
                    live_b.write(buf::EOL, 1);
                    live_b.write(buf::START_EOL, 1);
                }
                live_b.write(buf::BOM, 0);
                live_b.write(buf::START_BOM, 0);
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
                    let mf = LiveBuffer::from_raw(*crate::value::window::host::current_buf())
                        .map_or(ptr::null_mut(), |lb| {
                            lb.read(buf::MEMFILE).cast::<MemFile>()
                        });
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
            if reovim_base::editor_globals::swap_exists_action() == crate::value::window::SWAP_QUIT
            {
                if !self.i.buffer() && !self.i.stdin() {
                    close(self.i.fd);
                }
                return Err(0);
            }
            reovim_base::editor_globals::adjust_no_wait_return(1);
            let old = set_start(*crate::value::window::host::current_buf());
            self.i.formats = self.read_formats();
            if !self.i.buffer() {
                let saved = reovim_base::editor_globals::msg_scroll();
                let n = reovim_base::editor_globals::msg_scrolled();
                if !self.i.stdin() {
                    close(self.i.fd);
                }
                reovim_base::editor_globals::set_msg_scroll(1);
                if self.i.filter() {
                    self.event(
                        FileReadEvent::FilterReadPre,
                        None,
                        crate::value::window::host::curbuf_live(),
                    );
                } else if self.i.stdin() {
                    self.event(
                        FileReadEvent::StdinReadPre,
                        None,
                        crate::value::window::host::curbuf_live(),
                    );
                } else if self.i.newfile() {
                    self.event(
                        FileReadEvent::BufReadPre,
                        None,
                        crate::value::window::host::curbuf_live(),
                    );
                } else {
                    self.event(
                        FileReadEvent::FileReadPre,
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                        None,
                    );
                }
                self.i.formats = self.read_formats();
                if let Some(mut cur) =
                    LiveBufferMut::from_raw(*crate::value::window::host::current_buf())
                {
                    cur.write(buf::OP_START, old);
                }
                if reovim_base::editor_globals::msg_scrolled() == n {
                    reovim_base::editor_globals::set_msg_scroll(saved);
                }
                if reovim_upcall_feat_ex_aborting() {
                    reovim_base::editor_globals::adjust_no_wait_return(-1);
                    reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
                    if let Some(mut cur) =
                        LiveBufferMut::from_raw(*crate::value::window::host::current_buf())
                    {
                        cur.write(buf::READONLY, 1);
                    }
                    return Err(0);
                }
                if !self.i.stdin() {
                    let changed = names.changed();
                    if !changed {
                        self.i.fd = reovim_os_open(name, super::retired::O_RDONLY, 0);
                    }
                    if changed || self.i.fd < 0 {
                        reovim_base::editor_globals::adjust_no_wait_return(-1);
                        reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
                        reovim_emsg(
                            if self.i.fd < 0 {
                                FileInputMsg::ReadPreUnreadable
                            } else {
                                FileInputMsg::ReadPreChangedBuf
                            }
                            .as_cstr()
                            .as_ptr()
                            .cast(),
                        );
                        if let Some(mut cur) =
                            LiveBufferMut::from_raw(*crate::value::window::host::current_buf())
                        {
                            cur.write(buf::READONLY, 1);
                        }
                        return Err(0);
                    }
                }
            }
            let cur_ro = LiveBuffer::from_raw(*crate::value::window::host::current_buf());
            self.was_empty = cur_ro
                .is_some_and(|lb| lb.read(buf::MLFLAGS) & crate::value::window::EMPTY_ML_FLAG != 0);
            if !reovim_base::editor_globals::recoverymode()
                && !self.i.filter()
                && self.i.flags & 0x10 == 0
                && !self.silent
                && !self.i.stdin()
                && !self.i.buffer()
            {
                self.message(
                    (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                    FileInputMsg::Empty,
                );
            }
            reovim_base::editor_globals::set_msg_scroll(0);
            self.i.lines_before = cur_ro.map_or(0, |lb| lb.read(buf::LINES));
            Ok(())
        }
    }
}
pub unsafe extern "C-unwind" fn reovim_fileio_read(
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
            saved_scroll: reovim_base::editor_globals::msg_scroll(),
            kind: FileInputKind::Regular,
            was_empty: false,
        };
        if let Err(status) = r.prepare() {
            return r.end(status);
        }
        let out = Stream::new(&mut r.i).run();
        r.finish(out)
    }
}

pub use reovim_fileio_read as readfile;
