//! Ex autocmd, fold, digraph, tag and path-search controllers.
use super::{
    arguments::reovim_cmd_check_nextcmd, navigation::NavigationHost, ranges::Exarg,
    settings::SettingHost,
};
use crate::{
    completion::user::reovim_ends_excmd,
    text::reovim_text_skipwhite,
    value::{expression::text::reovim_getdigits_int, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct FeatureHost {
    pub settings: *const SettingHost,
    pub navigation: *const NavigationHost,
    pub ids: *const i32,
    pub secure: *mut i32,
    pub split_tab: *const i32,
    pub postponed: *mut i32,
    pub postponed_flags: *mut i32,
    pub postponed_tab: *mut i32,
    pub autocmd: unsafe extern "C-unwind" fn(*mut Exarg, *mut u8, i32),
    pub find: unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        usize,
        bool,
        bool,
        i32,
        i32,
        i32,
        i32,
        i32,
        bool,
        bool,
    ),
}
unsafe fn id(h: &FeatureHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn window(h: &FeatureHost) -> *mut c_void {
    unsafe { *(*(*h.settings).range).window }
}
unsafe fn name(e: *mut Exarg, h: &FeatureHost) -> *mut u8 {
    unsafe {
        (*(*(*(*h.settings).range).lookup)
            .commands
            .add((*e).cmdidx as usize))
        .name
    }
}
/// # Safety
/// Exarg and secure/autocmd state preserve Native dispatch/reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_autocmd(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        if *h.secure != 0 {
            *h.secure = 2;
            (*e).errmsg = c"E12: Command not allowed in secure mode in current dir or tag search"
                .as_ptr()
                .cast_mut()
                .cast();
        } else if (*e).cmdidx == id(h, 0) {
            (h.autocmd)(e, (*e).arg, (*e).forceit);
        } else {
            super::ex_docmd_retired::do_augroup((*e).arg, (*e).forceit != 0);
        }
    }
}
/// # Safety
/// Autocmd result and modeline services retain Native ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_doautocmd(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        let mut arg = (*e).arg;
        let modeline = super::ex_docmd_retired::check_nomodeline(&raw mut arg);
        let mut did = false;
        ((*h.settings).autocmd)(arg, false, &raw mut did);
        if modeline && did {
            crate::value::window::frame::direct::do_modelines(0);
        }
    }
}
/// # Safety
/// Current window is reacquired after the manual-fold permission callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_fold(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        if super::ex_docmd_retired::foldManualAllowed(true) != 0 {
            let first = Position {
                line: (*e).line1,
                col: 1,
                extra: 0,
            };
            let last = Position {
                line: (*e).line2,
                col: 1,
                extra: 0,
            };
            super::ex_docmd_retired::foldCreate(window(h), first, last);
        }
    }
}
/// # Safety
/// Exarg ranges and fold services preserve Native argument types.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_foldopen(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        let first = Position {
            line: (*e).line1,
            col: 1,
            extra: 0,
        };
        let last = Position {
            line: (*e).line2,
            col: 1,
            extra: 0,
        };
        super::ex_docmd_retired::opFoldRange(
            first,
            last,
            i32::from((*e).cmdidx == id(h, 1)),
            (*e).forceit,
            false,
        );
    }
}
/// # Safety
/// Current window/exarg values are reread after fold/mark callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_folddo(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        let mut line = (*e).line1;
        while line <= (*e).line2 {
            if super::ex_docmd_retired::hasFolding(
                window(h),
                line,
                ptr::null_mut(),
                ptr::null_mut(),
            ) == ((*e).cmdidx == id(h, 2))
            {
                super::ex_docmd_retired::ml_setmarked(line);
            }
            line += 1;
        }
        super::ex_docmd_retired::global_exe((*e).arg);
        super::ex_docmd_retired::ml_clearmarked();
    }
}
/// # Safety
/// Digraph input strings remain borrowed through Native services.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_digraphs(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let _h = &*host;
        if *(*e).arg != 0 {
            super::ex_docmd_retired::putdigraph((*e).arg);
        } else {
            super::ex_docmd_retired::listdigraphs((*e).forceit != 0);
        }
    }
}
/// # Safety
/// Name is a Native command name with at least two readable bytes.
pub unsafe extern "C-unwind" fn reovim_ex_tag_command(
    e: *mut Exarg,
    name: *const u8,
    host: *const FeatureHost,
) {
    unsafe {
        let _h = &*host;
        let mut command = match *name.add(1) {
            b'j' => 9,
            b's' => 7,
            b'p' | b'N' => 4,
            b'n' => 3,
            b'o' => 2,
            b'f' | b'r' => 5,
            b'l' => 6,
            _ => 1,
        };
        if *name == b'l' {
            command = 11;
        }
        super::ex_docmd_retired::do_tag(
            (*e).arg,
            command,
            if (*e).addr_count > 0 { (*e).line2 } else { 1 },
            (*e).forceit,
            true,
        );
    }
}
/// # Safety
/// Exarg command index addresses the Native table and tag services remain live.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_tag(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        reovim_ex_tag_command(e, name(e, &*host), host);
    }
}
/// # Safety
/// Split flags and tab state are restored after the Native tag callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_stag(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        *h.postponed = -1;
        *h.postponed_flags = *(*h.navigation).split;
        *h.postponed_tab = *h.split_tab;
        reovim_ex_tag_command(e, name(e, h).add(1), host);
        *h.postponed_flags = 0;
        *h.postponed_tab = 0;
    }
}
/// # Safety
/// Preview height and tag command services retain Native state ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_ptag(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        *(*h.navigation).tag_preview = *(*h.navigation).preview_height as i32;
        reovim_ex_tag_command(e, name(e, h).add(1), host);
    }
}
/// # Safety
/// Writable pattern/exarg storage and regexp/path callbacks follow Native contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_findpat(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        let mut whole = true;
        let command = name(e, h);
        let action = match *command.add(2) {
            b'e' => {
                if *command == b'p' {
                    2
                } else {
                    1
                }
            }
            b'i' => 4,
            b'u' => 2,
            _ => 3,
        };
        let mut count = 1;
        if (*(*e).arg).is_ascii_digit() {
            count = reovim_getdigits_int((*(*h.settings).range).text, &raw mut (*e).arg, false, 0);
            (*e).arg = reovim_text_skipwhite((*e).arg);
        }
        if *(*e).arg == b'/' {
            whole = false;
            (*e).arg = (*e).arg.add(1);
            let mut p = super::ex_docmd_retired::skip_regexp(
                (*e).arg,
                i32::from(b'/'),
                i32::from(crate::options::magic_isset()),
            );
            if *p != 0 {
                *p = 0;
                p = reovim_text_skipwhite(p.add(1));
                if reovim_ends_excmd(i32::from(*p as i8)) == 0 {
                    (*e).errmsg = super::services::reovim_ex_errmsg(
                        c"E488: Trailing characters: %s".as_ptr().cast(),
                        p,
                        crate::host_tables::ex_service(),
                    );
                } else {
                    (*e).nextcmd = reovim_cmd_check_nextcmd(p);
                }
            }
        }
        if (*e).skip == 0 {
            (h.find)(
                (*e).arg,
                0,
                CStr::from_ptr((*e).arg.cast()).count_bytes(),
                whole,
                (*e).forceit == 0,
                if *(*e).cmd == b'd' { 2 } else { 1 },
                count,
                action,
                (*e).line1,
                (*e).line2,
                (*e).forceit != 0,
                false,
            );
        }
    }
}
/// # Safety
/// Preview state is cleared after Native pattern search services.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_psearch(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        let h = &*host;
        *(*h.navigation).tag_preview = *(*h.navigation).preview_height as i32;
        reovim_ex_findpat(e, host);
        *(*h.navigation).tag_preview = 0;
    }
}
/// # Safety
/// Exarg flags and Native include-path search callbacks retain original contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_checkpath(e: *mut Exarg, host: *const FeatureHost) {
    unsafe {
        ((*host).find)(
            ptr::null_mut(),
            0,
            0,
            false,
            false,
            3,
            1,
            if (*e).forceit != 0 { 4 } else { 1 },
            1,
            i32::MAX,
            (*e).forceit != 0,
            false,
        );
    }
}

crate::foundations::layout!(
    reovim_ex_features_host_layout,
    FeatureHost {
        settings,
        navigation,
        ids,
        secure,
        split_tab,
        postponed,
        postponed_flags,
        postponed_tab,
        autocmd,
        find
    }
);
