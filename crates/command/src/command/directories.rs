//! Current/previous directory ownership and scoped change notifications.
use super::ex_docmd_retired::directory_native as native;
use crate::{
    allocation::reovim_xfree,
    environment::expand::expand_env_owned,
    message::{emsg_cstr, smsg_bytes},
    runtime_rs::uv,
    value::{duplicate_bytes, window::host},
};
use core::{ffi::CStr, ptr};
use reovim_base::{
    editor_globals::{GLOBALDIR, PREVIOUS_GLOBALDIR},
    typed_refs::{FieldOffset, LiveWindow, WindowTag, win},
};
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;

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

    /// Where `:cd -`, `:tcd -` or `:lcd -` goes.
    fn previous(self) -> Option<CString> {
        match self {
            Self::Window => {
                let window = host::curwin_live()?;
                CString::new(window_dir(window, win::PREVDIR)?).ok()
            }
            Self::Tabpage => reovim_base::live_state::current_tab()?.previous_dir(),
            Self::Global => PREVIOUS_GLOBALDIR.get(),
        }
    }

    fn set_previous(self, dir: Option<CString>) {
        match self {
            Self::Window => replace_window_dir(win::PREVDIR, dir.as_deref()),
            Self::Tabpage => {
                if let Some(tab) = reovim_base::live_state::current_tab() {
                    tab.set_previous_dir(dir);
                }
            }
            Self::Global => {
                PREVIOUS_GLOBALDIR.replace(dir);
            }
        }
    }
}

type WindowDir = FieldOffset<WindowTag, *mut u8>;

fn window_dir(window: LiveWindow<'_>, field: WindowDir) -> Option<&[u8]> {
    if window.read(field).is_null() {
        return None;
    }
    Some(window.read_cstr_bytes(field))
}

/// Replaces a directory of the current window.
fn replace_window_dir(field: WindowDir, dir: Option<&CStr>) {
    let Some(mut window) = host::curwin_live_mut() else {
        return;
    };
    let old = window.read(field);
    let new = dir.map_or(ptr::null_mut(), |dir| duplicate_bytes(dir.to_bytes()));
    window.write(field, new);
    // SAFETY: the window owned `old`, an `xmalloc` string, and no longer refers to it.
    unsafe { reovim_xfree(old.cast()) };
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

pub fn reovim_cmd_free_directories() {
    PREVIOUS_GLOBALDIR.take();
    GLOBALDIR.take();
}

fn working_directory() -> Option<CString> {
    let cwd = uv::os::cwd().ok()?;
    CString::new(cwd)
        .ok()
        .filter(|cwd| cwd.count_bytes() < native::CAPACITY)
}

pub(crate) fn reovim_ex_pwd(_e: &mut ExCommand<'_>) {
    print_working_directory();
}

fn print_working_directory() {
    let Some(cwd) = working_directory() else {
        emsg_cstr(c"E187: Unknown");
        return;
    };
    let mut cwd = cwd.into_bytes_with_nul();
    if cfg!(windows) {
        crate::paths::native::adjust_slashes(cwd.as_mut_ptr());
    }
    cwd.pop();
    if reovim_base::option_values::VERBOSE.get() > 0 {
        let reason = reovim_base::editor_globals::last_chdir_reason().unwrap_or_else(|| {
            pwd_scope_label(
                host::curwin_live().is_some_and(|w| window_dir(w, win::LOCALDIR).is_some()),
                reovim_base::live_state::current_tab().is_some_and(|tab| tab.has_local_dir()),
            )
        });
        smsg_bytes(0, &[b"[", reason.to_bytes(), b"] ", &cwd].concat());
    } else {
        smsg_bytes(0, &cwd);
    }
}

/// Records the working directory as the local one of `scope` (nvim's `post_chdir`).
fn post_chdir(scope: DirScope, trigger: bool) {
    replace_window_dir(win::LOCALDIR, None);
    if scope != DirScope::Window
        && let Some(tab) = reovim_base::live_state::current_tab()
    {
        tab.replace_local_dir(None);
    }
    if scope != DirScope::Global && !GLOBALDIR.is_set() {
        // Leaving the local directory goes back to where the scope came from.
        if let Some(previous) = scope.previous() {
            GLOBALDIR.replace(Some(previous));
        }
    }
    let Some(cwd) = working_directory() else {
        return;
    };
    match scope {
        DirScope::Global => {
            GLOBALDIR.take();
        }
        DirScope::Tabpage => {
            if let Some(tab) = reovim_base::live_state::current_tab() {
                tab.replace_local_dir(Some(cwd.clone()));
            }
        }
        DirScope::Window => replace_window_dir(win::LOCALDIR, Some(&cwd)),
    }
    reovim_base::editor_globals::set_chdir_by_autochdir(false);
    let symlink = cpoptions_allows_symlinks(
        reovim_base::option_values::CPOPTIONS.read().to_bytes(),
        native::NO_SYMLINKS,
    );
    native::shorten(i32::from(symlink));
    if trigger {
        native::dirchanged(&cwd, scope.as_raw(), false);
    }
}

/// Changes the working directory of `scope`; `-` goes to its previous one (nvim's
/// `changedir_func`). Returns `false` after an error message or when it is not allowed now.
fn change_directory(new_dir: &[u8], scope: DirScope) -> bool {
    if super::ex_docmd_retired::allbuf_locked() {
        return false;
    }
    let mut new_dir = if is_previous_dir_arg(new_dir) {
        let Some(previous) = scope.previous() else {
            emsg_cstr(c"E186: No previous directory");
            return false;
        };
        previous
    } else {
        CString::new(new_dir).unwrap_or_default()
    };
    let previous = working_directory();
    if should_expand_home(new_dir.to_bytes(), reovim_base::option_values::CDHOME.get()) {
        new_dir = CString::new(expand_env_owned(c"$HOME")).unwrap_or_default();
    }
    let differs = previous
        .as_deref()
        .is_none_or(|previous| native::paths_differ(previous, &new_dir));
    if differs {
        native::dirchanged(&new_dir, scope.as_raw(), true);
        if native::chdir(&new_dir) != 0 {
            emsg_cstr(c"E472: Command failed");
            return false;
        }
    }
    scope.set_previous(previous);
    post_chdir(scope, differs);
    true
}

/// `changedir_func` for callers that hold a C string; a null `new_dir` fails.
///
/// # Safety
/// A non-null `new_dir` is NUL-terminated.
pub unsafe extern "C-unwind" fn reovim_cmd_change_directory(new_dir: *mut u8, scope: i32) -> bool {
    // SAFETY: a name that is not null has its NUL, as the caller guarantees.
    !new_dir.is_null()
        && change_directory_to(unsafe { CStr::from_ptr(new_dir.cast()) }.to_bytes(), scope)
}

/// `changedir_func`: makes `new_dir` the working directory of `scope`.
pub fn change_directory_to(new_dir: &[u8], scope: i32) -> bool {
    DirScope::from_raw(scope).is_some_and(|scope| change_directory(new_dir, scope))
}

pub(crate) fn reovim_ex_cd(e: &mut ExCommand<'_>) {
    let new_dir = e.arg();
    if new_dir.is_empty() && !reovim_base::option_values::CDHOME.get() {
        print_working_directory();
        return;
    }
    let ids = core::array::from_fn(native::id);
    if change_directory(new_dir, DirScope::from_cmdidx(e.cmdidx, ids))
        && (reovim_base::editor_globals::key_typed()
            || reovim_base::option_values::VERBOSE.get() >= 5)
    {
        print_working_directory();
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
