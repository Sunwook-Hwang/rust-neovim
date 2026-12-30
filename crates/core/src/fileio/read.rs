//! Open file and buffer input, bracket the read with autocommands, and preserve swap state.
use super::{
    encoding, messages as file_messages, names,
    read_lines::Formats,
    read_stream::{ForcedReading, Input, Stream},
    read_support,
    retired::{self, FileInputKind, FileInputMsg, FileReadEvent},
};
use crate::{
    filesystem::{
        Stat,
        descriptors::{open_stdin, open_to_read},
        file_is_writable, fileinfo, os_getperm,
    },
    message::{emsg_cstr, reovim_msg_end},
    storage::{change::change_save_format, memline, memline::lifecycle::reovim_storage_check_swap},
    upcalls_features::reovim_upcall_feat_ex_aborting,
    upcalls_l6_api::reovim_upcall_l6a_live_files,
    value::abi_types::{Exarg, LinesToRead},
    value::window::bt_dontwrite,
};
use core::{ffi::CStr, ptr};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::heap_text::HeapText;
use reovim_base::live_files;

pub(super) use crate::upcalls_l8_l9::reovim_upcall_l8_shada_check_marks_read as check_marks_read;
pub(super) struct Reader<'a> {
    pub(super) i: Input<'a>,
    pub(super) short: Option<&'a CStr>,
    pub(super) command: Option<&'a Exarg>,
    /// Where the caller has the names. Only to be compared, with those of the buffer.
    given: [*const u8; 2],
    pub(super) silent: bool,
    pub(super) saved_scroll: i32,
    pub(super) kind: FileInputKind,
    pub(super) was_empty: bool,
}
/// The names of the current buffer before the autocommands, as far as it is them that are read.
struct Names {
    buffer: BufferNumber,
    full: Option<HeapText>,
    short: Option<HeapText>,
}
impl Names {
    fn changed(&self) -> bool {
        use reovim_base::typed_refs::buf;
        crate::value::window::host::curbuf_live().is_none_or(|lb| {
            // A name that is set again is another one, even if it reads the same.
            let other = |name: &Option<HeapText>, now: Option<HeapText>| {
                (name.as_ref()).is_some_and(|name| !now.is_some_and(|now| now.same(name)))
            };
            BufferNumber::of(lb) != self.buffer
                || other(&self.full, lb.shared_text(buf::FULL_NAME))
                || other(&self.short, lb.shared_text(buf::FNAME))
        })
    }
}
impl Reader<'_> {
    pub(super) fn event(
        &self,
        ev: FileReadEvent,
        name: Option<&CStr>,
        buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> bool {
        crate::autocmd::fire_command(
            crate::autocmd::AutoEvent::new(ev.event_id(), BufferNumber::of_opt(buf))
                .named(name)
                .file(self.short),
            self.command,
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
        let b = reovim_base::live_state::current_buffer_ptr();
        if let Some(mut lb) = LiveBufferMut::find(b) {
            lb.write(buf::AU_DID_FILETYPE, false);
            lb.write(buf::NOEOL_LINE, 0);
            if !lb.has_text(buf::FULL_NAME)
                && !self.i.filter()
                && self.i.name.is_some()
                && reovim_base::option_values::CPOPTIONS.has_flag(b'f')
                && self.i.flags & 0x10 == 0
                && !read_support::set_name(self.i.name, self.short)
            {
                return Err(0);
            }
        }
        let b = reovim_base::live_state::current_buffer_ptr();
        let current = LiveBuffer::find(b);
        let given = |name: &HeapText| self.given.contains(&name.as_ptr().cast());
        let names = Names {
            buffer: BufferNumber::of_opt(current),
            full: (current.and_then(|lb| lb.shared_text(buf::FULL_NAME))).filter(given),
            short: (current.and_then(|lb| lb.shared_text(buf::FNAME))).filter(given),
        };
        reovim_base::editor_globals::set_ex_no_reprint(true);
        reovim_base::editor_globals::set_need_fileinfo(false);
        self.short = self.short.or(self.i.name);
        if cfg!(unix) {
            self.i.name = self.short;
        }
        let set_start = |b| {
            let mut old = reovim_base::Position {
                line: 1,
                col: 0,
                extra: 0,
            };
            if let Some(mut lb) = LiveBufferMut::find(b) {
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
                self.event(FileReadEvent::BufReadCmd, None, LiveBuffer::find(b))
            } else {
                self.event(FileReadEvent::FileReadCmd, self.short, None)
            };
            if intercepted {
                let ok = !reovim_upcall_feat_ex_aborting();
                if ok
                    && self.i.newfile()
                    && let Some(mut cur) = reovim_base::live_state::current_buffer_mut()
                {
                    let flags = cur.read(buf::FLAGS);
                    cur.write(buf::FLAGS, flags & !super::retired::BF_NOTEDITED);
                }
                return Err(i32::from(ok));
            }
            if let Some(mut cur) = reovim_base::live_state::current_buffer_mut() {
                cur.write(buf::OP_START, old);
            }
            if self.i.flags & crate::value::window::BUFFER_READ_NOFILE != 0 {
                return Err(2);
            }
        }
        reovim_base::editor_globals::set_msg_scroll(i32::from(
            !((reovim_base::option_values::shortmess(b'o')
                && retired::msg_listdo_overwrite() == 0
                || reovim_base::live_state::current_buffer().is_some_and(|lb| lb.read(buf::HELP)))
                && reovim_base::option_values::VERBOSE.get() == 0),
        ));
        let name = self.i.name;
        let reject = |msg: FileInputMsg, status| {
            if msg != FileInputMsg::IsDirectory || !self.silent {
                self.message(name, msg);
            }
            reovim_msg_end();
            reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
            Err(status)
        };
        if let Some(name) = name {
            let bytes = name.to_bytes();
            if !bytes.is_empty() {
                if bytes.len() >= super::retired::MAXPATHL {
                    return reject(FileInputMsg::IllegalFileName, 0);
                }
                if crate::paths::native::is_after_pathsep_slice(bytes, bytes.len()) {
                    return reject(FileInputMsg::IsDirectory, 2);
                }
            }
        }
        let perm = name.filter(|_| !self.i.stdin()).map_or(0, os_getperm);
        let kind = FileInputKind::from_perm(perm);
        if !self.i.stdin()
            && !self.i.buffer()
            && !self.i.fifo()
            && perm >= 0
            && !kind.is_readable_directly()
            && !(kind == FileInputKind::CharSpecial
                && name.is_some_and(names::reovim_fileio_is_dev_fd))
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
        encoding::reovim_fileio_set_options(self.i.set_options, self.command);
        let b = reovim_base::live_state::current_buffer_ptr();
        let Some(mut live_b) = LiveBufferMut::find(b) else {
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
            info = name.and_then(fileinfo).unwrap_or_default();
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
        let file = name.unwrap_or_default();
        let mut file_ro = false;
        let mut open_error = 0;
        if !self.i.buffer() && !self.i.stdin() {
            file_ro = !self.i.newfile()
                || reovim_base::editor_globals::readonlymode()
                || perm & 0o222 == 0
                || !file_is_writable(file);
            match open_to_read(file) {
                Ok(opened) => self.i.file = Some(opened),
                Err(err) => {
                    self.i.file = None;
                    open_error = err;
                }
            }
        } else if self.i.stdin() {
            self.i.file = open_stdin().ok();
        }
        if !self.i.buffer() && !self.i.stdin() && self.i.file.is_none() {
            reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
            if !self.i.newfile() {
                return Err(0);
            }
            if perm != super::retired::UV_ENOENT {
                let big = open_error == super::retired::UV_EFBIG
                    || open_error == super::retired::UV_EOVERFLOW;
                self.message(
                    self.short,
                    if big {
                        FileInputMsg::FileTooBig
                    } else {
                        FileInputMsg::PermissionDenied
                    },
                );
                if let Some(mut cur) = reovim_base::live_state::current_buffer_mut() {
                    cur.write(buf::READONLY, 1);
                }
                return Err(0);
            }
            let flags = live_b.read(buf::FLAGS);
            live_b.write(buf::FLAGS, flags | crate::value::window::BUFFER_NEW_FLAG);
            if live_files::is_allowed() && self.i.flags & 0x10 == 0 {
                reovim_upcall_l6a_live_files(live_files::Event::NewFile(names.buffer));
            }
            if !bt_dontwrite(LiveBuffer::find(b)) {
                reovim_storage_check_swap(true);
                if names.changed() {
                    super::retired::read_changed_error();
                    return Err(0);
                }
            }
            if !self.silent {
                self.message(
                    self.short,
                    if crate::paths::native::directory_exists(file) {
                        FileInputMsg::New
                    } else {
                        FileInputMsg::NewDirectory
                    },
                );
            }
            check_marks_read();
            if let Some(command) = self.command {
                encoding::reovim_fileio_set_encoding(command, super::retired::K_OPT_FILEENCODING);
            }
            self.event(
                FileReadEvent::BufNewFile,
                self.short,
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
        if !bt_dontwrite(LiveBuffer::find(b)) {
            reovim_storage_check_swap(self.i.newfile());
            if !self.i.stdin() && names.changed() {
                super::retired::read_changed_error();
                self.i.file = None;
                return Err(0);
            }
            #[cfg(unix)]
            if swap_mode > 0 {
                let set_mode = |file: &mut crate::storage::memfile::MemFile| {
                    let Some(name) = file.name() else {
                        return;
                    };
                    if swap_mode & 0o44 == 0o40
                        && fileinfo(name).is_some_and(|swap| info.gid != swap.gid)
                        && file.set_group(info.gid as u32).is_err()
                    {
                        swap_mode &= 0o600;
                    }
                    let _ = crate::runtime_rs::uv::fs::chmod(name, swap_mode);
                };
                if let Some(buffer) = crate::value::window::host::curbuf_live() {
                    memline::with_buffer_file(buffer, set_mode);
                }
            }
        }
        if reovim_base::editor_globals::swap_exists_action() == crate::value::window::SWAP_QUIT {
            self.i.file = None;
            return Err(0);
        }
        reovim_base::editor_globals::adjust_no_wait_return(1);
        let old = set_start(reovim_base::live_state::current_buffer_ptr());
        self.i.formats = self.read_formats();
        if !self.i.buffer() {
            let saved = reovim_base::editor_globals::msg_scroll();
            let n = reovim_base::editor_globals::msg_scrolled();
            if !self.i.stdin() {
                self.i.file = None;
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
                self.event(FileReadEvent::FileReadPre, self.short, None);
            }
            self.i.formats = self.read_formats();
            if let Some(mut cur) = reovim_base::live_state::current_buffer_mut() {
                cur.write(buf::OP_START, old);
            }
            if reovim_base::editor_globals::msg_scrolled() == n {
                reovim_base::editor_globals::set_msg_scroll(saved);
            }
            if reovim_upcall_feat_ex_aborting() {
                reovim_base::editor_globals::adjust_no_wait_return(-1);
                reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
                if let Some(mut cur) = reovim_base::live_state::current_buffer_mut() {
                    cur.write(buf::READONLY, 1);
                }
                return Err(0);
            }
            if !self.i.stdin() {
                let changed = names.changed();
                if !changed {
                    self.i.file = open_to_read(file).ok();
                }
                if changed || self.i.file.is_none() {
                    reovim_base::editor_globals::adjust_no_wait_return(-1);
                    reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
                    emsg_cstr(
                        if !changed {
                            FileInputMsg::ReadPreUnreadable
                        } else {
                            FileInputMsg::ReadPreChangedBuf
                        }
                        .as_cstr(),
                    );
                    if let Some(mut cur) = reovim_base::live_state::current_buffer_mut() {
                        cur.write(buf::READONLY, 1);
                    }
                    return Err(0);
                }
            }
        }
        self.was_empty =
            reovim_base::live_state::current_buffer().is_some_and(|lb| lb.has_no_lines());
        if !reovim_base::editor_globals::recoverymode()
            && !self.i.filter()
            && self.i.flags & 0x10 == 0
            && !self.silent
            && !self.i.stdin()
            && !self.i.buffer()
        {
            self.message(self.short, FileInputMsg::Empty);
        }
        reovim_base::editor_globals::set_msg_scroll(0);
        // The message runs Progress autocommands, which may go to another buffer: that one gets
        // the lines.
        self.i.lines_before =
            reovim_base::live_state::current_buffer().map_or(0, |lb| lb.read(buf::LINES));
        Ok(())
    }
}
/// Reads `lines` of the file `name`, or of standard input or a buffer as `flags` say; 1 when that is
/// done. `short` is the name to show. For the names of the buffer give what `shared_text` returns, no
/// copies: an autocommand that changes them ends the read.
pub fn readfile(
    name: Option<&CStr>,
    short: Option<&CStr>,
    lines: LinesToRead,
    cmd: Option<&Exarg>,
    flags: i32,
    silent: bool,
) -> i32 {
    let i = Input {
        name,
        forced: cmd.map_or_else(ForcedReading::default, |command| ForcedReading {
            bad_char: command.bad_char,
            format: command.force_ff,
            encoding: command.forced_encoding().map(CStr::to_owned),
        }),
        from: lines.below,
        skip: lines.skip,
        count: lines.count,
        flags,
        file: None,
        lines_before: 0,
        formats: Formats {
            unix: 0,
            dos: 0,
            mac: 0,
        },
        set_options: flags & 9 != 0 || cmd.is_some_and(|command| command.read_edit != 0),
    };
    let mut reader = Reader {
        i,
        short,
        command: cmd,
        given: [name, short].map(|name| name.map_or(ptr::null(), |name| name.as_ptr().cast())),
        silent,
        saved_scroll: reovim_base::editor_globals::msg_scroll(),
        kind: FileInputKind::Regular,
        was_empty: false,
    };
    if let Err(status) = reader.prepare() {
        return reader.end(status);
    }
    let out = Stream::new(&mut reader.i).run();
    reader.finish(out)
}
