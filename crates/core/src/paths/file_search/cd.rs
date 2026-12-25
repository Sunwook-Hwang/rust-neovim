//! Change directories and publish the matching DirChanged event payload.
use super::{Context, StateCfg, state::reovim_file_search_cleanup};
use crate::allocation::reovim_xfree;
use crate::filesystem::executable::os_chdir;
use crate::paths::wildcard::reovim_path_adjust_slashes;
use crate::runtime_rs::uv::error::UvError;
use crate::text::length;
use crate::value::abi_types::SavedEvent;
use crate::value::{
    reovim_tv_dict_add_bool, reovim_tv_dict_add_str_len, reovim_tv_dict_set_keys_readonly,
};
use core::{
    ffi::{CStr, c_char},
    mem::MaybeUninit,
    ptr,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CdScope {
    Window,
    Tabpage,
    Global,
}

impl CdScope {
    fn from_raw(scope: i32) -> Option<Self> {
        match scope {
            0 => Some(Self::Window),
            1 => Some(Self::Tabpage),
            2 => Some(Self::Global),
            _ => None,
        }
    }

    fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Window => c"window",
            Self::Tabpage => c"tabpage",
            Self::Global => c"global",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CdCause {
    Command,
    WindowChange,
    Auto,
}

impl CdCause {
    fn from_raw(cause: i32) -> Option<Self> {
        match cause {
            0 => Some(Self::Command),
            1 => Some(Self::WindowChange),
            2 => Some(Self::Auto),
            _ => None,
        }
    }

    fn changed_window(self) -> bool {
        self == Self::WindowChange
    }

    fn matcher_cstr(self, scope: CdScope) -> &'static CStr {
        match self {
            Self::Command | Self::WindowChange => scope.as_cstr(),
            Self::Auto => c"auto",
        }
    }
}

fn cd_event_key(pre: bool) -> &'static CStr {
    if pre { c"directory" } else { c"cwd" }
}

fn build_matcher_pattern(matcher: &CStr) -> [u8; 8] {
    let mut pattern = [0u8; 8];
    let bytes = matcher.to_bytes();
    let len = bytes.len().min(pattern.len() - 1);
    pattern[..len].copy_from_slice(&bytes[..len]);
    pattern
}

pub(super) struct CdCfg {
    pub(super) state: &'static StateCfg,
    pub(super) current_file: extern "C" fn() -> *mut u8,
    pub(super) find: unsafe extern "C-unwind" fn(
        *mut u8,
        usize,
        i32,
        *mut u8,
        *mut *mut u8,
        *mut *mut Context,
    ) -> *mut u8,
    pub(super) compare: unsafe extern "C" fn(*const u8, *const u8, i32) -> i32,
    pub(super) normal: *const c_char,
    pub(super) opposite: *const c_char,
    pub(super) pre: i32,
    pub(super) post: i32,
    pub(super) has: unsafe extern "C-unwind" fn(i32) -> bool,
    pub(super) apply: unsafe extern "C-unwind" fn(i32, *mut u8, *mut u8),
}

static CHANGING: AtomicBool = AtomicBool::new(false);

struct ChangingGuard;

impl ChangingGuard {
    fn enter() -> Self {
        CHANGING.store(true, Relaxed);
        Self
    }
}

impl Drop for ChangingGuard {
    fn drop(&mut self) {
        CHANGING.store(false, Relaxed);
    }
}

pub(super) fn reovim_file_search_cd_event(dir: &CStr, scope: i32, cause: i32, pre: bool) {
    if CHANGING.load(Relaxed) {
        return;
    }
    let h = &super::CD_HOST;
    let event = if pre { h.pre } else { h.post };
    // SAFETY: `super::CD_HOST` callbacks/pointers and `dir` are valid on the editor main thread.
    unsafe {
        if !(h.has)(event) {
            return;
        }
        let _guard = ChangingGuard::enter();
        let mut saved = MaybeUninit::<SavedEvent>::uninit();
        let dict = crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event(saved.as_mut_ptr());
        let Some(scope) = CdScope::from_raw(scope) else {
            std::process::abort();
        };
        let Some(cause) = CdCause::from_raw(cause) else {
            std::process::abort();
        };
        let scope_cstr = scope.as_cstr();
        let mut dir_ptr = dir.as_ptr().cast_mut().cast::<u8>();
        let mut adjusted;
        if !h.opposite.is_null() {
            adjusted = dir.to_bytes_with_nul().to_vec();
            dir_ptr = adjusted.as_mut_ptr();
            reovim_path_adjust_slashes(dir_ptr, *h.normal, *h.opposite);
        }
        let key = cd_event_key(pre);
        reovim_tv_dict_add_str_len(dict, key.as_ptr().cast(), key.count_bytes(), dir_ptr, -1);
        reovim_tv_dict_add_str_len(
            dict,
            c"scope".as_ptr().cast(),
            5,
            scope_cstr.as_ptr().cast(),
            -1,
        );
        reovim_tv_dict_add_bool(
            dict,
            c"changed_window".as_ptr().cast(),
            14,
            i32::from(cause.changed_window()),
        );
        reovim_tv_dict_set_keys_readonly(dict);
        let mut pattern = build_matcher_pattern(cause.matcher_cstr(scope));
        (h.apply)(event, pattern.as_mut_ptr(), dir_ptr);
        crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event(dict, saved.as_mut_ptr());
    }
}

pub(super) fn reovim_file_search_cd_file(file: &CStr, cause: i32, platform: u32) -> i32 {
    let h = &super::CD_HOST;
    let maxpath = h.state.maxpath;
    let src = file.to_bytes();
    let copied = src.len().min(maxpath.saturating_sub(1));
    let tail_len =
        reovim_base::paths::tail_sep_bytes(&src[..copied], platform, |b| b.is_ascii_alphabetic())
            .len();
    let dir_len = copied - tail_len;
    let mut buf = Vec::with_capacity(dir_len + 1);
    buf.extend_from_slice(&src[..dir_len]);
    buf.push(0);
    let dir = CStr::from_bytes_with_nul(&buf).expect("dir bytes contain no interior NUL");
    let mut cwd_buf = vec![0u8; maxpath];
    let cwd = crate::runtime_rs::uv::os::current_dir(&mut cwd_buf).unwrap_or(c"");
    // SAFETY: `super::CD_HOST.compare` is valid and `dir`/`cwd` are valid NUL-terminated `CStr`s.
    if unsafe { (h.compare)(dir.as_ptr().cast(), cwd.as_ptr().cast(), -1) } == 0 {
        return 1;
    }
    if cause != -1 {
        reovim_file_search_cd_event(dir, 0, cause, true);
    }
    if os_chdir(dir).is_err() {
        return 0;
    }
    if cause != -1 {
        reovim_file_search_cd_event(dir, 0, cause, false);
    }
    1
}
pub(super) unsafe fn reovim_file_search_cd(name: *mut u8, h: &CdCfg) -> i32 {
    // SAFETY: Caller guarantees `name` is NUL-terminated and `h` points to live editor state/callbacks.
    unsafe {
        let state = h.state;
        let (mut searched, mut ctx) = (ptr::null_mut(), ptr::null_mut());
        let dir = (h.find)(
            name,
            length(name),
            1,
            (h.current_file)(),
            &mut searched,
            &mut ctx,
        );
        reovim_xfree(searched.cast());
        reovim_file_search_cleanup(ctx, state);
        if dir.is_null() {
            return -1;
        }
        let changed = os_chdir(CStr::from_ptr(dir.cast()));
        reovim_xfree(dir.cast());
        UvError::status(changed.map(|()| 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cd_scope_and_cause_decoding() {
        assert_eq!(CdScope::from_raw(0), Some(CdScope::Window));
        assert_eq!(CdScope::from_raw(1), Some(CdScope::Tabpage));
        assert_eq!(CdScope::from_raw(2), Some(CdScope::Global));
        assert_eq!(CdScope::from_raw(3), None);
        assert_eq!(CdScope::from_raw(-1), None);

        assert_eq!(CdCause::from_raw(0), Some(CdCause::Command));
        assert_eq!(CdCause::from_raw(1), Some(CdCause::WindowChange));
        assert_eq!(CdCause::from_raw(2), Some(CdCause::Auto));
        assert_eq!(CdCause::from_raw(99), None);

        assert!(!CdCause::Command.changed_window());
        assert!(CdCause::WindowChange.changed_window());
        assert!(!CdCause::Auto.changed_window());

        assert_eq!(CdCause::Command.matcher_cstr(CdScope::Tabpage), c"tabpage");
        assert_eq!(
            CdCause::WindowChange.matcher_cstr(CdScope::Global),
            c"global"
        );
        assert_eq!(CdCause::Auto.matcher_cstr(CdScope::Window), c"auto");
        assert_eq!(cd_event_key(true), c"directory");
        assert_eq!(cd_event_key(false), c"cwd");
        assert_eq!(&build_matcher_pattern(c"tabpage"), b"tabpage\0");
        assert_eq!(&build_matcher_pattern(c"auto"), b"auto\0\0\0\0");
    }

    #[test]
    fn changing_guard_resets_flag_on_drop() {
        assert!(!CHANGING.load(Relaxed));
        {
            let _guard = ChangingGuard::enter();
            assert!(CHANGING.load(Relaxed));
        }
        assert!(!CHANGING.load(Relaxed));
    }
}
