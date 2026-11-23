//! Change directories and publish the matching DirChanged event payload.
use super::{Context, StateHost, state::reovim_file_search_cleanup};
use crate::allocation::reovim_xfree;
use crate::paths::{Alpha, reovim_path_tail_sep, wildcard::reovim_path_adjust_slashes};
use crate::text::{length, reovim_text_strlcpy};
use crate::value::expression::evaluator::{
    EvaluatorHost,
    parser::{SavedEvent, reovim_get_v_event, reovim_restore_v_event},
};
use crate::value::{
    ValueHost, reovim_tv_dict_add_bool, reovim_tv_dict_add_str_len,
    reovim_tv_dict_set_keys_readonly,
};
use core::{
    ffi::c_char,
    mem::MaybeUninit,
    ptr, slice,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[repr(C)]
pub(super) struct CdCfg {
    pub(super) state: *const StateHost,
    pub(super) values: *const ValueHost,
    pub(super) evaluator: *const EvaluatorHost,
    pub(super) namebuf: *mut u8,
    pub(super) namecap: usize,
    pub(super) alpha: Alpha,
    pub(super) current_file: unsafe extern "C" fn() -> *mut u8,
    pub(super) find: unsafe extern "C-unwind" fn(
        *mut u8,
        usize,
        i32,
        *mut u8,
        *mut *mut u8,
        *mut *mut Context,
    ) -> *mut u8,
    pub(super) cwd: unsafe extern "C" fn(*mut u8, usize) -> i32,
    pub(super) cd: unsafe extern "C" fn(*const u8) -> i32,
    pub(super) compare: unsafe extern "C" fn(*const u8, *const u8, i32) -> i32,
    pub(super) normal: *const c_char,
    pub(super) opposite: *const c_char,
    pub(super) pre: i32,
    pub(super) post: i32,
    pub(super) has: unsafe extern "C" fn(i32) -> bool,
    pub(super) apply: unsafe extern "C-unwind" fn(i32, *mut u8, *mut u8),
}

static CHANGING: AtomicBool = AtomicBool::new(false);

pub(super) unsafe fn reovim_file_search_cd_event(
    mut dir: *mut u8,
    scope: i32,
    cause: i32,
    pre: bool,
    h: &CdCfg,
) {
    unsafe {
        let event = if pre { h.pre } else { h.post };
        if CHANGING.load(Relaxed) || !(h.has)(event) {
            return;
        }
        CHANGING.store(true, Relaxed);
        let mut saved = MaybeUninit::<SavedEvent>::uninit();
        let dict = reovim_get_v_event(h.evaluator, saved.as_mut_ptr());
        let scope = match scope {
            0 => c"window",
            1 => c"tabpage",
            2 => c"global",
            _ => std::process::abort(),
        };
        let mut adjusted;
        if !h.opposite.is_null() {
            adjusted = slice::from_raw_parts(dir, length(dir) + 1).to_vec();
            dir = adjusted.as_mut_ptr();
            reovim_path_adjust_slashes(dir, *h.normal, *h.opposite);
        }
        let key = if pre { c"directory" } else { c"cwd" };
        reovim_tv_dict_add_str_len(
            h.values,
            dict,
            key.as_ptr().cast(),
            key.count_bytes(),
            dir,
            -1,
        );
        reovim_tv_dict_add_str_len(
            h.values,
            dict,
            c"scope".as_ptr().cast(),
            5,
            scope.as_ptr().cast(),
            -1,
        );
        reovim_tv_dict_add_bool(
            h.values,
            dict,
            c"changed_window".as_ptr().cast(),
            14,
            i32::from(cause == 1),
        );
        reovim_tv_dict_set_keys_readonly(h.values, dict);
        let matcher = match cause {
            0 | 1 => scope,
            2 => c"auto",
            _ => std::process::abort(),
        };
        let mut pattern = [0u8; 8];
        pattern[..matcher.count_bytes()].copy_from_slice(matcher.to_bytes());
        (h.apply)(event, pattern.as_mut_ptr(), dir);
        reovim_restore_v_event(h.evaluator, dict, saved.as_mut_ptr());
        CHANGING.store(false, Relaxed);
    }
}

pub(super) unsafe fn reovim_file_search_cd_file(
    file: *const u8,
    cause: i32,
    platform: u32,
    h: &CdCfg,
) -> i32 {
    unsafe {
        let mut buf = vec![0u8; (*h.state).maxpath];
        let dir = buf.as_mut_ptr();
        reovim_text_strlcpy(dir, file, buf.len());
        *reovim_path_tail_sep(dir, platform, h.alpha) = 0;
        if (h.cwd)(h.namebuf, h.namecap) == 0 {
            *h.namebuf = 0;
        }
        if (h.compare)(dir, h.namebuf, -1) == 0 {
            return 1;
        }
        if cause != -1 {
            reovim_file_search_cd_event(dir, 0, cause, true, h);
        }
        if (h.cd)(dir) != 0 {
            return 0;
        }
        if cause != -1 {
            reovim_file_search_cd_event(dir, 0, cause, false, h);
        }
        1
    }
}
pub(super) unsafe fn reovim_file_search_cd(name: *mut u8, h: &CdCfg) -> i32 {
    unsafe {
        let state = &*h.state;
        let (mut searched, mut ctx) = (ptr::null_mut(), ptr::null_mut());
        let dir = (h.find)(
            name,
            length(name),
            1,
            (h.current_file)(),
            &mut searched,
            &mut ctx,
        );
        reovim_xfree(searched.cast(), state.alloc);
        reovim_file_search_cleanup(ctx, state);
        if dir.is_null() {
            return -1;
        }
        let result = (h.cd)(dir);
        reovim_xfree(dir.cast(), state.alloc);
        result
    }
}
