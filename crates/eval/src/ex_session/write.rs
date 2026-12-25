//! Session/view/config file writer preserves Native filesystem and event ordering.
use super::{
    SessionFile,
    opens::makeopens,
    path::get_view_file,
    view::{ViewOptions, put_view},
};
use core::{ffi::CStr, ptr};
use reovim_base::typed_refs::LiveBuffer;
use std::ffi::CString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteCommand {
    View,
    Session,
    Vimrc,
    Other,
}

impl WriteCommand {
    fn from_cmdidx(cmdidx: i32) -> Self {
        if cmdidx == super::retired::reovim_write_commands[0] {
            Self::View
        } else if cmdidx == super::retired::reovim_write_commands[1] {
            Self::Session
        } else if cmdidx == super::retired::reovim_write_commands[2] {
            Self::Vimrc
        } else {
            Self::Other
        }
    }

    const fn is_view_or_session(self) -> bool {
        matches!(self, Self::View | Self::Session)
    }

    const fn default_filename(self) -> &'static core::ffi::CStr {
        match self {
            Self::Vimrc => c".nvimrc",
            Self::Session => c"Session.vim",
            Self::View | Self::Other => c".exrc",
        }
    }
}

fn parse_view_arg(bytes: &[u8]) -> Option<u8> {
    match bytes {
        [] => Some(0),
        [b] if b.is_ascii_digit() => Some(*b),
        _ => None,
    }
}

pub(super) fn ex_mkrc(cmdidx: i32, arg: &CStr, forceit: &mut i32) {
    let no_highlight_search = reovim_base::editor_globals::no_hlsearch();
    let command = WriteCommand::from_cmdidx(cmdidx);
    let view_session = command.is_view_or_session();
    super::retired::set_did_lcd(false);
    let mut owned: Option<CString> = None;
    let mut using_directory = false;
    let filename: &CStr = if command == WriteCommand::View
        && let Some(view_char) = parse_view_arg(arg.to_bytes())
    {
        *forceit = 1;
        let Some(name) = get_view_file(view_char) else {
            return;
        };
        using_directory = true;
        owned.insert(name)
    } else if !arg.is_empty() {
        arg
    } else {
        command.default_filename()
    };
    let view_dir = reovim_base::option_values::VIEWDIR.read();
    // SAFETY: Editor globals, `filename`, and filesystem services are live on the main thread.
    unsafe {
        if using_directory && !super::retired::os_isdir(&view_dir) {
            super::retired::vim_mkdir_emsg(view_dir.as_ptr().cast(), 0o755);
        }
        let raw_file = super::retired::open_exfile(filename, *forceit != 0, c"wb");
        if let Some(mut out) = SessionFile::from_raw(raw_file) {
            let mut failed = false;
            let flags = if command == WriteCommand::View {
                reovim_base::editor_globals::VOP_FLAGS.get()
            } else {
                reovim_base::editor_globals::SSOP_FLAGS.get()
            };
            if command == WriteCommand::Vimrc {
                let _ = out.put_line("version 6.0");
            }
            if command == WriteCommand::Session && !out.put_line("let SessionLoad = 1") {
                failed = true;
            }
            if !view_session || command == WriteCommand::Session && flags & 32 != 0 {
                let mut options = 1;
                if command == WriteCommand::Session && flags & 131072 != 0 {
                    options |= 128;
                }
                failed |= super::retired::makemap(out.as_ptr(), ptr::null_mut()) == 0
                    || crate::options::reovim_makeset(out.as_ptr(), options, 0) == 0;
            }
            if !failed && view_session {
                if !out.put_line(
                    "let s:so_save = &g:so | let s:siso_save = &g:siso | setg so=0 siso=0 | setl so=-1 siso=-1",
                ) {
                    failed = true;
                }
                if command == WriteCommand::Session {
                    let mut dir_buf = [0u8; super::path::MAXPATHL];
                    let directory = crate::runtime_rs::uv::os::current_dir(&mut dir_buf)
                        .ok()
                        .filter(|dir| super::retired::os_chdir(dir).is_ok())
                        .unwrap_or(c"");
                    if !directory.is_empty()
                        && reovim_base::editor_globals::SSOP_FLAGS.intersects(2048)
                    {
                        if super::retired::vim_chdirfile(
                            filename.as_ptr().cast(),
                            super::retired::CD_CAUSE_OTHER,
                        ) == 1
                        {
                            super::retired::shorten_fnames(1);
                        }
                    } else if !directory.is_empty()
                        && reovim_base::editor_globals::SSOP_FLAGS.intersects(4096)
                        && reovim_base::editor_globals::GLOBALDIR
                            .get()
                            .is_some_and(|dir| super::retired::os_chdir(&dir).is_ok())
                    {
                        super::retired::shorten_fnames(1);
                    }
                    failed |= !makeopens(&mut out, directory);
                    if !directory.is_empty()
                        && (reovim_base::editor_globals::SSOP_FLAGS.intersects(2048)
                            || reovim_base::editor_globals::SSOP_FLAGS.intersects(4096)
                                && reovim_base::editor_globals::GLOBALDIR.is_set())
                    {
                        if super::retired::os_chdir(directory).is_err() {
                            let _ = super::retired::emsg_cstr(
                                c"E459: Cannot go back to previous directory",
                            );
                        }
                        super::retired::shorten_fnames(1);
                    }
                } else {
                    failed |= match (
                        crate::value::window::host::curwin_live(),
                        reovim_base::live_state::current_tab(),
                    ) {
                        (Some(win), Some(tab)) => !put_view(
                            &mut out,
                            win,
                            tab,
                            !using_directory,
                            ViewOptions::View(flags),
                            -1,
                        ),
                        _ => true,
                    };
                }
                if !out.put_line("let &g:so = s:so_save | let &g:siso = s:siso_save") {
                    failed = true;
                }
                if reovim_base::option_values::HLSEARCH.get() && !out.put_line("set hlsearch") {
                    failed = true;
                }
                if no_highlight_search && !out.put_line("nohlsearch") {
                    failed = true;
                }
                if !out.put_line("doautoall SessionLoadPost") {
                    failed = true;
                }
                if command == WriteCommand::Session && !out.put_line("unlet SessionLoad") {
                    failed = true;
                }
            }
            if !out.put_line("\" vim: set ft=vim :") {
                failed = true;
            }
            failed |= super::retired::fclose(out.as_ptr()) != 0;
            if failed {
                let _ = super::retired::emsg_cstr(c"E80: Error while writing");
            } else if command == WriteCommand::Session {
                let mut full_buf = [0u8; super::path::MAXPATHL];
                if super::retired::vim_FullName(
                    filename.as_ptr().cast(),
                    full_buf.as_mut_ptr(),
                    super::path::MAXPATHL,
                    false,
                ) == 1
                {
                    super::retired::set_vim_var_string(
                        super::retired::VV_THIS_SESSION,
                        full_buf.as_ptr(),
                        -1,
                    );
                }
            }
        }
        drop(owned);
        let _ = super::retired::apply_autocmds(
            super::retired::EVENT_SESSIONWRITEPOST,
            ptr::null(),
            ptr::null(),
            false,
            crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{WriteCommand, parse_view_arg};

    #[test]
    fn parse_view_arg_accepts_empty_or_single_ascii_digit() {
        assert_eq!(parse_view_arg(b""), Some(0));
        assert_eq!(parse_view_arg(b"0"), Some(b'0'));
        assert_eq!(parse_view_arg(b"9"), Some(b'9'));
        assert_eq!(parse_view_arg(b"12"), None);
        assert_eq!(parse_view_arg(b"a"), None);
        assert_eq!(parse_view_arg(b"foo.vim"), None);
    }

    #[test]
    fn write_command_maps_cmdidx_and_defaults() {
        assert_eq!(WriteCommand::from_cmdidx(286), WriteCommand::View);
        assert_eq!(WriteCommand::from_cmdidx(283), WriteCommand::Session);
        assert_eq!(WriteCommand::from_cmdidx(285), WriteCommand::Vimrc);
        assert_eq!(WriteCommand::from_cmdidx(0), WriteCommand::Other);

        assert!(WriteCommand::View.is_view_or_session());
        assert!(WriteCommand::Session.is_view_or_session());
        assert!(!WriteCommand::Vimrc.is_view_or_session());
        assert!(!WriteCommand::Other.is_view_or_session());

        assert_eq!(WriteCommand::Vimrc.default_filename(), c".nvimrc");
        assert_eq!(WriteCommand::Session.default_filename(), c"Session.vim");
        assert_eq!(WriteCommand::View.default_filename(), c".exrc");
        assert_eq!(WriteCommand::Other.default_filename(), c".exrc");
    }
}
