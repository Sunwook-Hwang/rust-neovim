//! Session/view/config file writer preserves Native filesystem and event ordering.
use super::{
    SessionFile,
    opens::makeopens,
    path::get_view_file,
    view::{ViewOptions, put_view},
};
use crate::value::abi_types::Exarg;
use core::{ffi::c_void, ptr};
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

/// # Safety
/// `argument`, editor options, and host tables follow Native `ex_mkrc` contracts.
pub(super) unsafe fn ex_mkrc(argument: *mut c_void) {
    // SAFETY: Caller guarantees `argument`, editor globals, and filesystem services are valid.
    unsafe {
        let view_dir = crate::startup::globals_retired::p_vdir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let view_flags = crate::startup::globals_retired::vop_flags
            .get()
            .cast_const()
            .cast::<u32>();
        let ssop_ptr = super::retired::ssop_flags_ptr();
        let global_directory = crate::startup::globals_retired::globaldir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let exarg = argument.cast::<Exarg>();
        let highlight_search = crate::startup::globals_retired::p_hls
            .get()
            .cast_const()
            .cast::<i32>();
        let no_highlight_search = reovim_base::editor_globals::no_hlsearch();
        let command = WriteCommand::from_cmdidx((*exarg).cmdidx);
        let view_session = command.is_view_or_session();
        super::retired::set_did_lcd(false);
        let text = (*exarg).arg;
        let mut owned: Option<CString> = None;
        let mut using_directory = false;
        let filename: *const u8 = if command == WriteCommand::View
            && (*text == 0 || (*text).is_ascii_digit() && *text.add(1) == 0)
        {
            (*exarg).forceit = 1;
            let Some(name) = get_view_file(*text) else {
                return;
            };
            let ptr = name.as_ptr().cast::<u8>();
            owned = Some(name);
            using_directory = true;
            ptr
        } else if *text != 0 {
            text.cast_const()
        } else {
            command.default_filename().as_ptr().cast()
        };
        if using_directory && !super::retired::os_isdir(*view_dir) {
            super::retired::vim_mkdir_emsg(*view_dir, 0o755);
        }
        let raw_file = super::retired::open_exfile(
            filename.cast_mut(),
            (*exarg).forceit,
            c"wb".as_ptr().cast_mut().cast(),
        );
        if let Some(mut out) = SessionFile::from_raw(raw_file) {
            let mut failed = false;
            let flags = if command == WriteCommand::View {
                *view_flags
            } else {
                *ssop_ptr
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
                    if super::retired::os_dirname(dir_buf.as_mut_ptr(), super::path::MAXPATHL) == 0
                        || super::retired::os_chdir(dir_buf.as_ptr()) != 0
                    {
                        dir_buf[0] = 0;
                    }
                    if dir_buf[0] != 0 && *ssop_ptr & 2048 != 0 {
                        if super::retired::vim_chdirfile(
                            filename.cast(),
                            super::retired::CD_CAUSE_OTHER,
                        ) == 1
                        {
                            super::retired::shorten_fnames(1);
                        }
                    } else if dir_buf[0] != 0
                        && *ssop_ptr & 4096 != 0
                        && !(*global_directory).is_null()
                        && super::retired::os_chdir(*global_directory) == 0
                    {
                        super::retired::shorten_fnames(1);
                    }
                    failed |= !makeopens(&mut out, dir_buf.as_ptr());
                    if dir_buf[0] != 0
                        && (*ssop_ptr & 2048 != 0
                            || *ssop_ptr & 4096 != 0 && !(*global_directory).is_null())
                    {
                        if super::retired::os_chdir(dir_buf.as_ptr()) != 0 {
                            let _ = super::retired::emsg(
                                c"E459: Cannot go back to previous directory"
                                    .as_ptr()
                                    .cast(),
                            );
                        }
                        super::retired::shorten_fnames(1);
                    }
                } else {
                    failed |= match (
                        crate::value::window::host::curwin_live(),
                        crate::value::window::host::curtab_live(),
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
                if *highlight_search != 0 && !out.put_line("set hlsearch") {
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
                let _ = super::retired::emsg(c"E80: Error while writing".as_ptr().cast());
            } else if command == WriteCommand::Session {
                let mut full_buf = [0u8; super::path::MAXPATHL];
                if super::retired::vim_FullName(
                    filename,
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
    use super::WriteCommand;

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
