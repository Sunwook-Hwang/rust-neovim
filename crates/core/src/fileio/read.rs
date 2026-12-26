//! Open file and buffer input, bracket the read with autocommands, and preserve swap state.
use super::{
    encoding, messages as file_messages, names,
    read_lines::Formats,
    read_stream::{ForcedReading, Input, Stream},
    read_support,
    retired::{self, FileInputKind, FileInputMsg, FileReadEvent},
};
#[cfg(windows)]
pub(super) use crate::ffi::libc_ext::_close as close;
#[cfg(not(windows))]
pub(super) use crate::ffi::libc_ext::close;
use crate::{
    filesystem::{Stat, file_is_writable, fileinfo, os_getperm, reovim_os_open},
    message::{emsg_cstr, reovim_msg_end},
    storage::{change::change_save_format, memline, memline::lifecycle::reovim_storage_check_swap},
    upcalls_features::reovim_upcall_feat_ex_aborting,
    value::abi_types::Exarg,
    value::window::bt_dontwrite,
};
use core::{ffi::CStr, ptr};
use reovim_base::buffer_store::BufferNumber;

pub(super) use crate::upcalls_l8_l9::reovim_upcall_l8_shada_check_marks_read as check_marks_read;
pub(super) struct Reader {
    pub(super) i: Input,
    pub(super) short: *mut u8,
    /// Where the caller has the names. Only to be compared: the prompt about a swap file and the
    /// autocommands can free them, the names to use are copies.
    given: [*mut u8; 2],
    pub(super) silent: bool,
    pub(super) saved_scroll: i32,
    pub(super) kind: FileInputKind,
    pub(super) was_empty: bool,
}
/// What the names of the current buffer were before the autocommands. The pointers are only compared.
struct Names {
    buffer: BufferNumber,
    full: *mut u8,
    short: *mut u8,
    uses_full: bool,
    uses_short: bool,
}
impl Names {
    fn changed(&self) -> bool {
        use reovim_base::typed_refs::buf;
        crate::value::window::host::curbuf_live().is_none_or(|lb| {
            BufferNumber::of(lb) != self.buffer
                || (self.uses_full && self.full != lb.read(buf::FULL_NAME))
                || (self.uses_short && self.short != lb.read(buf::FNAME))
        })
    }
}
impl Reader {
    pub(super) fn event(
        &self,
        ev: FileReadEvent,
        name: Option<&CStr>,
        buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> bool {
        // SAFETY: `self.short` is null or the NUL-terminated short name, `self.i.cmd` null or the
        // command that reads the file; both outlive the read.
        let (short, command) = unsafe {
            (
                (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                self.i.cmd.cast::<crate::value::abi_types::Exarg>().as_ref(),
            )
        };
        crate::autocmd::fire_command(
            crate::autocmd::AutoEvent::new(ev.event_id(), BufferNumber::of_opt(buf))
                .named(name)
                .file(short),
            command,
        )
    }
    pub(super) fn message(&self, name: Option<&CStr>, msg: FileInputMsg) {
        file_messages::message(
            crate::value::window::host::curbuf_live(),
            name,
            msg.as_cstr(),
        );
    }
    pub(super) fn end(&self, status: i32) -> i32 {
        if let Some(mut buffer) = crate::value::window::host::curbuf_live_mut() {
            memline::allow_sync(&mut buffer);
        }
        status
    }
    fn read_formats(&self) -> Formats {
        let formats = reovim_base::option_values::FILEFORMATS.read();
        let bytes = formats.to_bytes();
        Formats {
            unix: i32::from(bytes.contains(&b'x')),
            dos: i32::from(bytes.contains(&b'd')),
            mac: i32::from(bytes.contains(&b'm')),
        }
    }
    fn prepare(&mut self) -> Result<(), i32> {
        use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};
        // SAFETY: Called on the editor main thread with initialized `Reader` and live `curbuf`.
        unsafe {
            let b = reovim_base::live_state::current_buffer_ptr();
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
            let b = reovim_base::live_state::current_buffer_ptr();
            let current = LiveBuffer::from_raw(b);
            let (full, short) = current.map_or((ptr::null_mut(), ptr::null_mut()), |lb| {
                (lb.read(buf::FULL_NAME), lb.read(buf::FNAME))
            });
            let names = Names {
                buffer: BufferNumber::of_opt(current),
                full,
                short,
                uses_full: self.given.contains(&full),
                uses_short: self.given.contains(&short),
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
                            LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                    {
                        let flags = cur.read(buf::FLAGS);
                        cur.write(buf::FLAGS, flags & !super::retired::BF_NOTEDITED);
                    }
                    return Err(i32::from(ok));
                }
                if let Some(mut cur) =
                    LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                {
                    cur.write(buf::OP_START, old);
                }
                if self.i.flags & crate::value::window::BUFFER_READ_NOFILE != 0 {
                    return Err(2);
                }
            }
            reovim_base::editor_globals::set_msg_scroll(i32::from(
                !((reovim_base::option_values::shortmess(b'o')
                    && retired::msg_listdo_overwrite() == 0
                    || LiveBuffer::from_raw(reovim_base::live_state::current_buffer_ptr())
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
            if !name.is_null() {
                let bytes = CStr::from_ptr(name.cast()).to_bytes();
                if !bytes.is_empty() {
                    if bytes.len() >= super::retired::MAXPATHL {
                        return reject(FileInputMsg::IllegalFileName, 0);
                    }
                    if crate::paths::native::is_after_pathsep_slice(bytes, bytes.len()) {
                        return reject(FileInputMsg::IsDirectory, 2);
                    }
                }
            }
            let perm = if self.i.stdin() || name.is_null() {
                0
            } else {
                os_getperm(CStr::from_ptr(name.cast()))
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
            encoding::reovim_fileio_set_options(
                self.i.set_options,
                self.i.cmd.cast::<Exarg>().as_ref(),
            );
            let b = reovim_base::live_state::current_buffer_ptr();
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
                if !name.is_null() {
                    info = fileinfo(CStr::from_ptr(name.cast())).unwrap_or_default();
                }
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
                    || !file_is_writable(CStr::from_ptr(name.cast()));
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
                        LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                    {
                        cur.write(buf::READONLY, 1);
                    }
                    return Err(0);
                }
                let flags = live_b.read(buf::FLAGS);
                live_b.write(buf::FLAGS, flags | crate::value::window::BUFFER_NEW_FLAG);
                if !bt_dontwrite(LiveBuffer::from_raw(b)) {
                    reovim_storage_check_swap(true);
                    if names.changed() {
                        super::retired::read_changed_error();
                        return Err(0);
                    }
                }
                if !self.silent {
                    self.message(
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                        if crate::paths::native::directory_exists(CStr::from_ptr(name.cast())) {
                            FileInputMsg::New
                        } else {
                            FileInputMsg::NewDirectory
                        },
                    );
                }
                check_marks_read();
                if let Some(command) = self.i.cmd.cast::<Exarg>().as_ref() {
                    encoding::reovim_fileio_set_encoding(
                        command,
                        super::retired::K_OPT_FILEENCODING,
                    );
                }
                self.event(
                    FileReadEvent::BufNewFile,
                    (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                    crate::value::window::host::curbuf_live(),
                );
                if let Some(mut buffer) = reovim_base::live_state::current_buffer_mut() {
                    change_save_format(&mut buffer);
                }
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
            if !bt_dontwrite(LiveBuffer::from_raw(b)) {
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
                    let buffer = crate::value::window::host::curbuf_live();
                    if let Some(file) = buffer.as_ref().and_then(memline::buffer_file)
                        && let Some(name) = file.name()
                    {
                        if swap_mode & 0o44 == 0o40
                            && fileinfo(name).is_some_and(|swap| info.gid != swap.gid)
                            && file.set_group(info.gid as u32).is_err()
                        {
                            swap_mode &= 0o600;
                        }
                        let _ = crate::runtime_rs::uv::fs::chmod(name, swap_mode);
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
            let old = set_start(reovim_base::live_state::current_buffer_ptr());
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
                    LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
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
                        LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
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
                        emsg_cstr(
                            if self.i.fd < 0 {
                                FileInputMsg::ReadPreUnreadable
                            } else {
                                FileInputMsg::ReadPreChangedBuf
                            }
                            .as_cstr(),
                        );
                        if let Some(mut cur) =
                            LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                        {
                            cur.write(buf::READONLY, 1);
                        }
                        return Err(0);
                    }
                }
            }
            self.was_empty = LiveBuffer::from_raw(reovim_base::live_state::current_buffer_ptr())
                .is_some_and(|lb| lb.has_no_lines());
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
            // The message runs Progress autocommands, which may go to another buffer: that one gets
            // the lines.
            self.i.lines_before =
                LiveBuffer::from_raw(reovim_base::live_state::current_buffer_ptr())
                    .map_or(0, |lb| lb.read(buf::LINES));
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
        let given = [name, short];
        let copies =
            given.map(|name| (!name.is_null()).then(|| CStr::from_ptr(name.cast()).to_owned()));
        let [name, short] = copies.each_ref().map(|copy| {
            copy.as_ref()
                .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
        });
        let i = Input {
            name,
            cmd: cmd.cast(),
            forced: cmd
                .as_ref()
                .map_or_else(ForcedReading::default, |cmd| ForcedReading {
                    bad_char: cmd.bad_char,
                    format: cmd.force_ff,
                    encoding: cmd.forced_encoding().map(CStr::to_owned),
                }),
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
            given,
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
