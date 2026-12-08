//! Session/view/config file writer preserves Native filesystem and event ordering.
use super::{
    opens::reovim_makeopens, path::reovim_get_view_file, reovim_put_line, view::reovim_put_view,
};
use crate::allocation::reovim_xmalloc;
use crate::ffi::libc_ext::fputs;
use crate::value::abi_types::Exarg;
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::{LiveBuffer, LiveWindow};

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
/// Argument/options and host tables follow Native ex_mkrc contracts; services
/// preserve its borrowed filename lifetime and filesystem/event reentry rules.
pub unsafe extern "C-unwind" fn reovim_ex_mkrc(argument: *mut c_void) {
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
        *super::retired::did_lcd.get() = 0;
        let text = (*exarg).arg;
        let mut owned = ptr::null_mut();
        let mut using_directory = false;
        let filename =
            if command == WriteCommand::View
                && (*text == 0 || (*text).is_ascii_digit() && *text.add(1) == 0)
            {
                (*exarg).forceit = 1;
                let name = reovim_get_view_file(*text);
                if name.is_null() {
                    return;
                }
                owned = name;
                using_directory = true;
                name.cast_const()
            } else if *text != 0 {
                text
            } else {
                command.default_filename().as_ptr().cast()
            };
        if using_directory && !super::retired::os_isdir(*view_dir) {
            super::retired::vim_mkdir_emsg(*view_dir, 0o755);
        }
        let file = super::retired::open_exfile(
            filename.cast_mut(),
            (*exarg).forceit,
            c"wb".as_ptr().cast_mut().cast(),
        );
        if !file.is_null() {
            let mut failed = false;
            let flags = if command == WriteCommand::View {
                view_flags
            } else {
                ssop_ptr
            };
            if command == WriteCommand::Vimrc {
                reovim_put_line(file, c"version 6.0".as_ptr().cast());
            }
            if command == WriteCommand::Session
                && reovim_put_line(file, c"let SessionLoad = 1".as_ptr().cast()) == 0
            {
                failed = true;
            }
            if !view_session || command == WriteCommand::Session && *flags & 32 != 0 {
                let mut options = 1;
                if command == WriteCommand::Session && *flags & 131072 != 0 {
                    options |= 128;
                }
                failed |= super::retired::makemap(file, ptr::null_mut()) == 0
                    || crate::options::reovim_makeset(file, options, 0) == 0;
            }
            if !failed && view_session {
                if reovim_put_line(file,c"let s:so_save = &g:so | let s:siso_save = &g:siso | setg so=0 siso=0 | setl so=-1 siso=-1".as_ptr().cast())==0 {failed=true;}
                if command == WriteCommand::Session {
                    let directory = reovim_xmalloc(super::path::MAXPATHL).cast::<u8>();
                    if super::retired::os_dirname(directory, super::path::MAXPATHL) == 0
                        || super::retired::os_chdir(directory) != 0
                    {
                        *directory = 0;
                    }
                    if *directory != 0 && *ssop_ptr & 2048 != 0 {
                        if super::retired::vim_chdirfile(
                            filename.cast(),
                            super::retired::CD_CAUSE_OTHER,
                        ) == 1
                        {
                            super::retired::shorten_fnames(1);
                        }
                    } else if *directory != 0
                        && *ssop_ptr & 4096 != 0
                        && !(*global_directory).is_null()
                        && super::retired::os_chdir(*global_directory) == 0
                    {
                        super::retired::shorten_fnames(1);
                    }
                    failed |= reovim_makeopens(file, directory) == 0;
                    if *directory != 0
                        && (*ssop_ptr & 2048 != 0
                            || *ssop_ptr & 4096 != 0 && !(*global_directory).is_null())
                    {
                        if super::retired::os_chdir(directory) != 0 {
                            let _ = super::retired::emsg(
                                c"E459: Cannot go back to previous directory"
                                    .as_ptr()
                                    .cast(),
                            );
                        }
                        super::retired::shorten_fnames(1);
                    }
                    reovim_base::allocation::ops::free(directory.cast());
                } else {
                    failed |= reovim_put_view(
                        file,
                        crate::value::window::host::curwin_live()
                            .map_or(ptr::null_mut(), LiveWindow::as_ptr),
                        crate::value::window::host::curtab_live()
                            .map_or(ptr::null(), |tab| tab.as_ptr().cast_const()),
                        !using_directory,
                        flags,
                        -1,
                    ) == 0;
                }
                if fputs(
                    c"let &g:so = s:so_save | let &g:siso = s:siso_save\n"
                        .as_ptr()
                        .cast(),
                    file,
                ) < 0
                {
                    failed = true;
                }
                if *highlight_search != 0 && fputs(c"set hlsearch\n".as_ptr().cast(), file) < 0 {
                    failed = true;
                }
                if no_highlight_search && fputs(c"nohlsearch\n".as_ptr().cast(), file) < 0 {
                    failed = true;
                }
                if fputs(c"doautoall SessionLoadPost\n".as_ptr().cast(), file) < 0 {
                    failed = true;
                }
                if command == WriteCommand::Session
                    && fputs(c"unlet SessionLoad\n".as_ptr().cast(), file) < 0
                {
                    failed = true;
                }
            }
            if reovim_put_line(file, c"\" vim: set ft=vim :".as_ptr().cast()) == 0 {
                failed = true;
            }
            failed |= super::retired::fclose(file) != 0;
            if failed {
                let _ = super::retired::emsg(c"E80: Error while writing".as_ptr().cast());
            } else if command == WriteCommand::Session {
                let full = reovim_xmalloc(super::path::MAXPATHL).cast::<u8>();
                if super::retired::vim_FullName(filename, full, super::path::MAXPATHL, false) == 1 {
                    super::retired::set_vim_var_string(super::retired::VV_THIS_SESSION, full, -1);
                }
                reovim_base::allocation::ops::free(full.cast());
            }
        }
        reovim_base::allocation::ops::free(owned.cast());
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
