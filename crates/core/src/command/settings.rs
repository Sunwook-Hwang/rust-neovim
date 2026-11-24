//! Ex filetype, colors, highlighting and unavailable-command controllers.
use super::ranges::{Exarg, RangeHost};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    completion::reovim_script_get,
    message::{FormatArg, semsg_fmt, smsg_fmt},
    options::OptionHost,
    text::reovim_text_skipwhite,
};
use core::ptr;
#[repr(C)]
pub struct SettingHost {
    pub range: *const RangeHost,
    pub options: *const OptionHost,
    pub did_filetype_offset: usize,
    pub detect: *mut i32,
    pub plugin: *mut i32,
    pub indent: *mut i32,
    pub files: *const *mut u8,
    pub runtime_flags: i32,
    pub source: unsafe extern "C-unwind" fn(*mut u8, i32) -> i32,
    pub autocmd: unsafe extern "C-unwind" fn(*mut u8, bool, *mut bool) -> i32,
    pub errors_off: *mut i32,
    pub evaluate: unsafe extern "C-unwind" fn(*mut u8, bool, bool) -> *mut u8,
    pub kind: unsafe extern "C" fn(*const u8),
    pub message: unsafe extern "C-unwind" fn(*const u8, i32) -> bool,
    pub load_colors: unsafe extern "C-unwind" fn(*mut u8) -> i32,
    pub highlight: unsafe extern "C-unwind" fn(*const u8, bool, bool),
    pub set_filetype: unsafe extern "C-unwind" fn(*const u8),
    pub no_search: *mut bool,
    pub search_highlight: *const i32,
    pub ids: *const i32,
}
unsafe fn allocation(h: &SettingHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*h.range).lookup).arguments).allocation }
}
unsafe fn did_filetype(h: &SettingHost) -> *mut bool {
    unsafe {
        (*(*h.range).buffer)
            .cast::<u8>()
            .add(h.did_filetype_offset)
            .cast()
    }
}
unsafe fn prefix(p: *const u8, bytes: &[u8]) -> bool {
    unsafe {
        for (i, b) in bytes.iter().enumerate() {
            if *p.add(i) != *b {
                return false;
            }
        }
        true
    }
}
unsafe fn equals(p: *const u8, bytes: &[u8]) -> bool {
    unsafe { prefix(p, bytes) && *p.add(bytes.len()) == 0 }
}
unsafe fn source(h: &SettingHost, i: usize) {
    unsafe {
        (h.source)(*h.files.add(i), h.runtime_flags);
    }
}
/// # Safety
/// Exarg and filetype globals remain live across runtime/autocommand callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_filetype(e: *mut Exarg, host: *const SettingHost) {
    unsafe {
        let h = &*host;
        if *(*e).arg == 0 {
            let on = c"ON".as_ptr().cast();
            let off = c"OFF".as_ptr().cast();
            let dormant = c"(on)".as_ptr().cast();
            smsg_fmt(
                0,
                c"filetype detection:%s  plugin:%s  indent:%s"
                    .as_ptr()
                    .cast(),
                &[
                    FormatArg::Str(if *h.detect == 1 { on } else { off }),
                    FormatArg::Str(if *h.plugin == 1 {
                        if *h.detect == 1 { on } else { dormant }
                    } else {
                        off
                    }),
                    FormatArg::Str(if *h.indent == 1 {
                        if *h.detect == 1 { on } else { dormant }
                    } else {
                        off
                    }),
                ],
            );
            return;
        }
        let mut arg = (*e).arg;
        let mut plugin = false;
        let mut indent = false;
        loop {
            if prefix(arg, b"plugin") {
                plugin = true;
                arg = reovim_text_skipwhite(arg.add(6));
                continue;
            }
            if prefix(arg, b"indent") {
                indent = true;
                arg = reovim_text_skipwhite(arg.add(6));
                continue;
            }
            break;
        }
        if equals(arg, b"on") || equals(arg, b"detect") {
            if *arg == b'o' || *h.detect != 1 {
                source(h, 0);
                *h.detect = 1;
                if plugin {
                    source(h, 1);
                    *h.plugin = 1;
                }
                if indent {
                    source(h, 2);
                    *h.indent = 1;
                }
            }
            if *arg == b'd' {
                (h.autocmd)(
                    c"filetypedetect BufRead".as_ptr().cast_mut().cast(),
                    true,
                    ptr::null_mut(),
                );
                crate::value::window::frame::direct::do_modelines(0);
            }
        } else if equals(arg, b"off") {
            if plugin || indent {
                if plugin {
                    source(h, 3);
                    *h.plugin = 0;
                }
                if indent {
                    source(h, 4);
                    *h.indent = 0;
                }
            } else {
                source(h, 5);
                *h.detect = 0;
            }
        } else {
            semsg_fmt(
                c"E475: Invalid argument: %s".as_ptr().cast(),
                &[FormatArg::Str(arg)],
            );
        }
    }
}
/// # Safety
/// Filetype state is mutable across runtime sourcing; writes retain original ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_filetype_maybe_enable(host: *const SettingHost) {
    unsafe {
        let h = &*host;
        if *h.detect == -1 {
            source(h, 0);
            *h.detect = 1;
        }
    }
}
/// # Safety
/// Plugin/indent state is reread after each runtime callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_filetype_plugin_enable(host: *const SettingHost) {
    unsafe {
        let h = &*host;
        if *h.plugin == -1 {
            source(h, 1);
            *h.plugin = 1;
        }
        if *h.indent == -1 {
            source(h, 2);
            *h.indent = 1;
        }
    }
}
/// # Safety
/// Evaluation returns Native-owned strings; error suppression and message services remain live.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_colorscheme(e: *mut Exarg, host: *const SettingHost) {
    unsafe {
        let h = &*host;
        if *(*e).arg == 0 {
            let expr = reovim_xstrdup(c"g:colors_name".as_ptr().cast(), allocation(h));
            *h.errors_off += 1;
            let p = (h.evaluate)(expr, false, false);
            *h.errors_off -= 1;
            reovim_xfree(expr.cast(), allocation(h));
            (h.kind)(c"list_cmd".as_ptr().cast());
            if !p.is_null() {
                (h.message)(p, 0);
                reovim_xfree(p.cast(), allocation(h));
            } else {
                (h.message)(c"default".as_ptr().cast(), 0);
            }
        } else if (h.load_colors)((*e).arg) == 0 {
            semsg_fmt(
                c"E185: Cannot find color scheme '%s'".as_ptr().cast(),
                &[FormatArg::Str((*e).arg)],
            );
        }
    }
}
/// # Safety
/// Exarg strings and Native highlight/message services follow original contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_highlight(e: *mut Exarg, host: *const SettingHost) {
    unsafe {
        let h = &*host;
        if *(*e).arg == 0 && *(*e).cmd.add(2) == b'!' {
            (h.message)(c"Greetings, Vim user!".as_ptr().cast(), 0);
        }
        (h.highlight)((*e).arg, (*e).forceit != 0, false);
    }
}
/// # Safety
/// Current buffer is reacquired after option callbacks; filetype flag is not retained across reentry.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_setfiletype(e: *mut Exarg, host: *const SettingHost) {
    unsafe {
        let h = &*host;
        if *did_filetype(h) {
            return;
        }
        let mut arg = (*e).arg;
        if prefix(arg, b"FALLBACK ") {
            arg = arg.add(9);
        }
        (h.set_filetype)(arg);
        if arg != (*e).arg {
            *did_filetype(h) = false;
        }
    }
}
/// # Safety
/// Native highlighting globals and Vim variable callback remain live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_no_hlsearch(flag: bool, host: *const SettingHost) {
    unsafe {
        let h = &*host;
        *h.no_search = flag;
        crate::value::expression::evaluator::vars::set_vim_var_nr(
            *h.ids,
            i64::from(!*h.no_search && *h.search_highlight != 0),
        );
    }
}
/// # Safety
/// Native highlighting and redraw services follow original contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_nohlsearch(_e: *mut Exarg, host: *const SettingHost) {
    unsafe {
        reovim_set_no_hlsearch(true, host);
        crate::screen::reovim_redraw_all_later(*(*host).ids.add(1), crate::host_tables::screen());
    }
}
/// # Safety
/// Exarg stores a borrowed translated error string when execution is not skipped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_ni(e: *mut Exarg, _host: *const SettingHost) {
    unsafe {
        if (*e).skip == 0 {
            (*e).errmsg = c"E319: The command is not available in this version"
                .as_ptr()
                .cast_mut()
                .cast();
        }
    }
}
/// # Safety
/// Script getter returns Native-owned storage; skipped-script cleanup preserves ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_script_ni(e: *mut Exarg, host: *const SettingHost) {
    unsafe {
        if (*e).skip == 0 {
            reovim_ex_ni(e, host);
        } else {
            let mut len = 0;
            let h = &*host;
            reovim_xfree(
                reovim_script_get(e.cast(), &raw mut len, h.options).cast(),
                allocation(h),
            );
        }
    }
}
/// # Safety
/// Exarg stores the Native borrowed translated invalid-command string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_wrongmodifier(e: *mut Exarg, _host: *const SettingHost) {
    unsafe {
        (*e).errmsg = c"E476: Invalid command".as_ptr().cast_mut().cast();
    }
}

crate::foundations::layout!(
    reovim_ex_settings_host_layout,
    SettingHost {
        range,
        options,
        did_filetype_offset,
        detect,
        plugin,
        indent,
        files,
        runtime_flags,
        source,
        autocmd,
        errors_off,
        evaluate,
        kind,
        message,
        load_colors,
        highlight,
        set_filetype,
        no_search,
        search_highlight,
        ids
    }
);

pub(crate) unsafe fn filetype_maybe_enable() {
    unsafe { reovim_filetype_maybe_enable(crate::host_tables::ex_setting()) }
}

pub(crate) unsafe fn filetype_plugin_enable() {
    unsafe { reovim_filetype_plugin_enable(crate::host_tables::ex_setting()) }
}

pub(crate) unsafe fn set_no_hlsearch(flag: bool) {
    unsafe { reovim_set_no_hlsearch(flag, crate::host_tables::ex_setting()) }
}
