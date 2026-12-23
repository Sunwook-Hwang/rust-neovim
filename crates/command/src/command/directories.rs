//! Current/previous directory ownership and scoped change notifications.
use super::{ex_docmd_retired::directory_native as native, ranges::Exarg};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    environment::expand::expand_env,
    message::{FormatArg, emsg, smsg_bytes, smsg_fmt},
};
use core::{ffi::CStr, ptr};
use reovim_features::ex_command::ExCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirScope {
    Window,
    Tabpage,
    Global,
}

impl DirScope {
    fn from_raw(scope: i32) -> Option<Self> {
        match scope {
            0 => Some(Self::Window),
            1 => Some(Self::Tabpage),
            2 => Some(Self::Global),
            _ => None,
        }
    }

    fn from_cmdidx(cmdidx: i32, ids: [i32; 4]) -> Self {
        if cmdidx == ids[0] || cmdidx == ids[1] {
            Self::Tabpage
        } else if cmdidx == ids[2] || cmdidx == ids[3] {
            Self::Window
        } else {
            Self::Global
        }
    }

    fn as_raw(self) -> i32 {
        match self {
            Self::Window => 0,
            Self::Tabpage => 1,
            Self::Global => 2,
        }
    }
}

fn pwd_scope_label(has_win_dir: bool, has_tab_dir: bool) -> &'static CStr {
    if has_win_dir {
        c"window"
    } else if has_tab_dir {
        c"tabpage"
    } else {
        c"global"
    }
}

fn cpoptions_allows_symlinks(cpo: &[u8], no_symlinks_flag: u8) -> bool {
    !cpo.contains(&no_symlinks_flag)
}

fn is_previous_dir_arg(arg: &[u8]) -> bool {
    arg == b"-"
}

fn should_expand_home(arg: &[u8], home_nonempty: bool) -> bool {
    arg.is_empty() && home_nonempty
}
#[derive(Clone, Copy)]
enum DirSlot {
    WinPrev,
    TabPrev,
    WinLocal,
    TabLocal,
}

fn dir_slot(kind: DirSlot) -> *mut *mut u8 {
    use reovim_state::typed_refs::{TabpageRef, WindowRef, tab, win};
    // SAFETY: Main-thread `curtab`/`curwin` globals are initialized.
    unsafe {
        match kind {
            DirSlot::WinPrev => {
                WindowRef::from_raw_unchecked(super::ranges::cur_window()).field(win::PREVDIR)
            }
            DirSlot::TabPrev => {
                TabpageRef::from_raw_unchecked(*super::ranges::tab()).field(tab::PREVDIR)
            }
            DirSlot::WinLocal => {
                WindowRef::from_raw_unchecked(super::ranges::cur_window()).field(win::LOCALDIR)
            }
            DirSlot::TabLocal => {
                TabpageRef::from_raw_unchecked(*super::ranges::tab()).field(tab::LOCALDIR)
            }
        }
    }
}
use native::id;
/// # Safety
/// Returned directory is borrowed from current scope storage until the next callback.
pub fn reovim_cmd_previous_directory(scope: i32) -> *mut u8 {
    // SAFETY: Main-thread directory slots are initialized.
    unsafe {
        match scope {
            1 => *dir_slot(DirSlot::TabPrev),
            0 => *dir_slot(DirSlot::WinPrev),
            _ => *native::previous(),
        }
    }
}
/// # Safety
/// Global directory allocations belong to the Native allocator.
pub extern "C" fn reovim_cmd_free_directories() {
    unsafe {
        reovim_xfree((*native::previous()).cast());
        *native::previous() = ptr::null_mut();
    }
    reovim_base::editor_globals::GLOBALDIR.take();
}
pub(crate) fn reovim_ex_pwd(_e: &mut ExCommand<'_>) {
    print_working_directory();
}
fn print_working_directory() {
    // SAFETY: `native::name()` has `native::CAPACITY` bytes and scope slots remain valid during formatting.
    unsafe {
        if super::ex_docmd_retired::os_dirname(native::name(), native::CAPACITY) == 1 {
            if cfg!(windows) {
                crate::paths::native::adjust_slashes(native::name());
            }
            if reovim_base::option_values::VERBOSE.get() > 0 {
                let context = reovim_base::editor_globals::last_chdir_reason()
                    .unwrap_or_else(|| {
                        pwd_scope_label(
                            !(*dir_slot(DirSlot::WinLocal)).is_null(),
                            !(*dir_slot(DirSlot::TabLocal)).is_null(),
                        )
                    })
                    .as_ptr()
                    .cast_mut()
                    .cast();
                smsg_fmt(
                    0,
                    c"[%s] %s".as_ptr().cast(),
                    &[FormatArg::Str(context), FormatArg::Str(native::name())],
                );
            } else {
                smsg_bytes(0, CStr::from_ptr(native::name().cast()).to_bytes());
            }
        } else {
            emsg(c"E187: Unknown".as_ptr().cast());
        }
    }
}
/// # Safety
/// Scope directory allocations and callback mutation follow Native post-chdir contracts.
pub fn reovim_cmd_post_chdir(scope: i32, trigger: bool) {
    // SAFETY: Directory scope slots, `cpoptions`, and OS dirname buffers are valid for the duration of post-chdir.
    unsafe {
        reovim_xfree((*dir_slot(DirSlot::WinLocal)).cast());
        *dir_slot(DirSlot::WinLocal) = ptr::null_mut();
        if scope >= 1 {
            reovim_xfree((*dir_slot(DirSlot::TabLocal)).cast());
            *dir_slot(DirSlot::TabLocal) = ptr::null_mut();
        }
        if scope < 2 {
            let previous = reovim_cmd_previous_directory(scope);
            if !reovim_base::editor_globals::GLOBALDIR.is_set() && !previous.is_null() {
                reovim_base::editor_globals::GLOBALDIR
                    .replace(Some(CStr::from_ptr(previous.cast()).to_owned()));
            }
        }
        let mut cwd = [0u8; 4096];
        assert!(native::CAPACITY <= cwd.len());
        if super::ex_docmd_retired::os_dirname(cwd.as_mut_ptr(), native::CAPACITY) != 1 {
            return;
        }
        match DirScope::from_raw(scope) {
            Some(DirScope::Global) => {
                reovim_base::editor_globals::GLOBALDIR.take();
            }
            Some(DirScope::Tabpage) => {
                let value = reovim_xstrdup(cwd.as_ptr());
                *dir_slot(DirSlot::TabLocal) = value;
            }
            Some(DirScope::Window) => {
                let value = reovim_xstrdup(cwd.as_ptr());
                *dir_slot(DirSlot::WinLocal) = value;
            }
            None => {
                std::process::abort();
            }
        }
        reovim_base::editor_globals::set_chdir_by_autochdir(false);
        let cpo = CStr::from_ptr((*native::cpoptions()).cast()).to_bytes();
        let symlink = cpoptions_allows_symlinks(cpo, native::NO_SYMLINKS);
        native::shorten(i32::from(symlink));
        if trigger {
            super::ex_docmd_retired::do_autocmd_dirchanged(cwd.as_mut_ptr(), scope, id(4), false);
        }
    }
}
/// # Safety
/// new_dir is terminated; previous/current directories are owned by Native allocation services.
pub unsafe extern "C-unwind" fn reovim_cmd_change_directory(
    mut new_dir: *mut u8,
    scope: i32,
) -> bool {
    // SAFETY: `new_dir` (when non-null) is NUL-terminated; directory globals remain valid across OS calls.
    unsafe {
        if new_dir.is_null() || super::ex_docmd_retired::allbuf_locked() {
            return false;
        }
        if is_previous_dir_arg(CStr::from_ptr(new_dir.cast()).to_bytes()) {
            new_dir = reovim_cmd_previous_directory(scope);
            if new_dir.is_null() {
                emsg(c"E186: No previous directory".as_ptr().cast());
                return false;
            }
        }
        let previous = if super::ex_docmd_retired::os_dirname(native::name(), native::CAPACITY) == 1
        {
            reovim_xstrdup(native::name())
        } else {
            ptr::null_mut()
        };
        if should_expand_home(
            CStr::from_ptr(new_dir.cast()).to_bytes(),
            reovim_base::option_values::CDHOME.get(),
        ) {
            expand_env(
                c"$HOME".as_ptr().cast(),
                native::name(),
                native::CAPACITY as i32,
            );
            new_dir = native::name();
        }
        let differs =
            previous.is_null() || super::ex_docmd_retired::pathcmp(previous, new_dir, -1) != 0;
        if differs {
            super::ex_docmd_retired::do_autocmd_dirchanged(new_dir, scope, id(4), true);
            if native::chdir(new_dir) != 0 {
                emsg(c"E472: Command failed".as_ptr().cast());
                reovim_xfree(previous.cast());
                return false;
            }
        }
        let target = match scope {
            1 => dir_slot(DirSlot::TabPrev),
            0 => dir_slot(DirSlot::WinPrev),
            _ => native::previous(),
        };
        reovim_xfree((*target).cast());
        *target = previous;
        reovim_cmd_post_chdir(scope, differs);
        true
    }
}
pub(crate) fn reovim_ex_cd(e: &mut ExCommand<'_>) {
    // SAFETY: `e` and `e.arg` are valid NUL-terminated Exarg pointers; directory globals remain live.
    unsafe {
        let new_dir = e.arg;
        if *new_dir == 0 && !reovim_base::option_values::CDHOME.get() {
            print_working_directory();
            return;
        }
        let scope = DirScope::from_cmdidx(e.cmdidx, [id(0), id(1), id(2), id(3)]).as_raw();
        if reovim_cmd_change_directory(new_dir, scope)
            && (reovim_base::editor_globals::key_typed()
                || reovim_base::option_values::VERBOSE.get() >= 5)
        {
            print_working_directory();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_scope_roundtrips_raw_values_and_maps_cmdidx() {
        assert_eq!(DirScope::from_raw(0), Some(DirScope::Window));
        assert_eq!(DirScope::from_raw(1), Some(DirScope::Tabpage));
        assert_eq!(DirScope::from_raw(2), Some(DirScope::Global));
        assert_eq!(DirScope::from_raw(3), None);
        assert_eq!(DirScope::from_raw(-1), None);

        let ids = [10, 11, 20, 21];
        assert_eq!(DirScope::from_cmdidx(10, ids).as_raw(), 1);
        assert_eq!(DirScope::from_cmdidx(11, ids).as_raw(), 1);
        assert_eq!(DirScope::from_cmdidx(20, ids).as_raw(), 0);
        assert_eq!(DirScope::from_cmdidx(21, ids).as_raw(), 0);
        assert_eq!(DirScope::from_cmdidx(99, ids).as_raw(), 2);
    }

    #[test]
    fn pwd_scope_label_prefers_window_then_tabpage_then_global() {
        assert_eq!(pwd_scope_label(true, true), c"window");
        assert_eq!(pwd_scope_label(true, false), c"window");
        assert_eq!(pwd_scope_label(false, true), c"tabpage");
        assert_eq!(pwd_scope_label(false, false), c"global");
    }

    #[test]
    fn cpoptions_allows_symlinks_checks_flag_byte() {
        assert!(cpoptions_allows_symlinks(b"aABceFs_", b'd'));
        assert!(!cpoptions_allows_symlinks(b"aABcdeFs_", b'd'));
        assert!(cpoptions_allows_symlinks(b"", b'd'));
    }

    #[test]
    fn directory_arg_predicates_match_previous_and_home() {
        assert!(is_previous_dir_arg(b"-"));
        assert!(!is_previous_dir_arg(b"--"));
        assert!(!is_previous_dir_arg(b""));
        assert!(should_expand_home(b"", true));
        assert!(!should_expand_home(b"", false));
        assert!(!should_expand_home(b"/tmp", true));
    }
}
