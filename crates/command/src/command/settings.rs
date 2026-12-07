//! Ex filetype, colors, highlighting and unavailable-command controllers.
use super::ex_docmd_retired::setting_native as sn;
use super::ranges::Exarg;
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    completion::reovim_script_get,
    garray::string_len,
    message::{FormatArg, semsg_fmt, smsg_fmt},
};
use core::{ptr, slice};

/// Parsed `:filetype` command arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FiletypeAction {
    Status,
    Enable {
        plugin: bool,
        indent: bool,
        detect_now: bool,
    },
    Disable {
        plugin: bool,
        indent: bool,
    },
    Invalid {
        offset: usize,
    },
}

/// Parse `:filetype [plugin] [indent] [on|detect|off]` from a byte slice.
pub(crate) fn parse_filetype_arg(arg: &[u8]) -> FiletypeAction {
    if arg.is_empty() {
        return FiletypeAction::Status;
    }
    let mut pos = 0usize;
    let mut plugin = false;
    let mut indent = false;
    loop {
        let rest = &arg[pos..];
        if rest.starts_with(b"plugin") {
            plugin = true;
            pos += 6;
            while pos < arg.len() && matches!(arg[pos], b' ' | b'\t') {
                pos += 1;
            }
            continue;
        }
        if rest.starts_with(b"indent") {
            indent = true;
            pos += 6;
            while pos < arg.len() && matches!(arg[pos], b' ' | b'\t') {
                pos += 1;
            }
            continue;
        }
        break;
    }
    match &arg[pos..] {
        b"on" => FiletypeAction::Enable {
            plugin,
            indent,
            detect_now: false,
        },
        b"detect" => FiletypeAction::Enable {
            plugin,
            indent,
            detect_now: true,
        },
        b"off" => FiletypeAction::Disable { plugin, indent },
        _ => FiletypeAction::Invalid { offset: pos },
    }
}

/// Detect a leading `"FALLBACK "` prefix in `:setfiletype`, returning `(is_fallback, arg_offset)`.
pub(crate) fn parse_setfiletype_fallback(arg: &[u8]) -> (bool, usize) {
    const FALLBACK: &[u8] = b"FALLBACK ";
    if arg.starts_with(FALLBACK) {
        (true, FALLBACK.len())
    } else {
        (false, 0)
    }
}

unsafe fn did_filetype() -> *mut bool {
    // SAFETY: Current buffer is live and `DID_FILETYPE_OFFSET` matches `buf_T.b_did_filetype`.
    unsafe {
        (*super::ranges::buffer())
            .cast::<u8>()
            .add(sn::DID_FILETYPE_OFFSET)
            .cast()
    }
}
unsafe fn source(i: usize) {
    // SAFETY: Caller passes a valid index into the static filetype runtime script table.
    unsafe {
        super::ex_docmd_retired::source_runtime_vim_lua(*sn::files().add(i), sn::RUNTIME_FLAGS);
    }
}
/// # Safety
/// Exarg and filetype globals remain live across runtime/autocommand callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_filetype(e: *mut Exarg) {
    // SAFETY: `e` is a valid `Exarg` with NUL-terminated `(*e).arg` on the editor thread.
    unsafe {
        let arg_ptr = (*e).arg;
        let arg_bytes = slice::from_raw_parts(arg_ptr, string_len(arg_ptr));
        match parse_filetype_arg(arg_bytes) {
            FiletypeAction::Status => {
                let on = c"ON".as_ptr().cast();
                let off = c"OFF".as_ptr().cast();
                let dormant = c"(on)".as_ptr().cast();
                smsg_fmt(
                    0,
                    c"filetype detection:%s  plugin:%s  indent:%s"
                        .as_ptr()
                        .cast(),
                    &[
                        FormatArg::Str(if *sn::detect() == 1 { on } else { off }),
                        FormatArg::Str(if *sn::plugin() == 1 {
                            if *sn::detect() == 1 { on } else { dormant }
                        } else {
                            off
                        }),
                        FormatArg::Str(if *sn::indent() == 1 {
                            if *sn::detect() == 1 { on } else { dormant }
                        } else {
                            off
                        }),
                    ],
                );
            }
            FiletypeAction::Enable {
                plugin,
                indent,
                detect_now,
            } => {
                if !detect_now || *sn::detect() != 1 {
                    source(0);
                    *sn::detect() = 1;
                    if plugin {
                        source(1);
                        *sn::plugin() = 1;
                    }
                    if indent {
                        source(2);
                        *sn::indent() = 1;
                    }
                }
                if detect_now {
                    super::ex_docmd_retired::do_doautocmd(
                        c"filetypedetect BufRead".as_ptr().cast_mut().cast(),
                        true,
                        ptr::null_mut(),
                    );
                    crate::value::window::frame::direct::do_modelines(0);
                }
            }
            FiletypeAction::Disable { plugin, indent } => {
                if plugin || indent {
                    if plugin {
                        source(3);
                        *sn::plugin() = 0;
                    }
                    if indent {
                        source(4);
                        *sn::indent() = 0;
                    }
                } else {
                    source(5);
                    *sn::detect() = 0;
                }
            }
            FiletypeAction::Invalid { offset } => {
                semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[FormatArg::Str(arg_ptr.add(offset))],
                );
            }
        }
    }
}
/// # Safety
/// Filetype state is mutable across runtime sourcing; writes retain original ordering.
pub unsafe extern "C-unwind" fn reovim_filetype_maybe_enable() {
    unsafe {
        if *sn::detect() == -1 {
            source(0);
            *sn::detect() = 1;
        }
    }
}
/// # Safety
/// Plugin/indent state is reread after each runtime callback.
pub unsafe extern "C-unwind" fn reovim_filetype_plugin_enable() {
    unsafe {
        if *sn::plugin() == -1 {
            source(1);
            *sn::plugin() = 1;
        }
        if *sn::indent() == -1 {
            source(2);
            *sn::indent() = 1;
        }
    }
}
/// # Safety
/// Evaluation returns Native-owned strings; error suppression and message services remain live.
pub unsafe extern "C-unwind" fn reovim_ex_colorscheme(e: *mut Exarg) {
    unsafe {
        if *(*e).arg == 0 {
            let expr = reovim_xstrdup(c"g:colors_name".as_ptr().cast());
            reovim_base::editor_globals::add_emsg_off(1);
            let p = super::ex_docmd_retired::eval_to_string(expr, false, false);
            reovim_base::editor_globals::add_emsg_off(-1);
            reovim_xfree(expr.cast());
            sn::kind(c"list_cmd".as_ptr().cast());
            if !p.is_null() {
                super::ex_docmd_retired::msg(p, 0);
                reovim_xfree(p.cast());
            } else {
                super::ex_docmd_retired::msg(c"default".as_ptr().cast(), 0);
            }
        } else if super::ex_docmd_retired::load_colors((*e).arg) == 0 {
            semsg_fmt(
                c"E185: Cannot find color scheme '%s'".as_ptr().cast(),
                &[FormatArg::Str((*e).arg)],
            );
        }
    }
}
/// # Safety
/// Exarg strings and Native highlight/message services follow original contracts.
pub unsafe extern "C-unwind" fn reovim_ex_highlight(e: *mut Exarg) {
    unsafe {
        if *(*e).arg == 0 && *(*e).cmd.add(2) == b'!' {
            super::ex_docmd_retired::msg(c"Greetings, Vim user!".as_ptr().cast(), 0);
        }
        super::ex_docmd_retired::do_highlight((*e).arg, (*e).forceit != 0, false);
    }
}
/// # Safety
/// Current buffer is reacquired after option callbacks; filetype flag is not retained across reentry.
pub unsafe extern "C-unwind" fn reovim_ex_setfiletype(e: *mut Exarg) {
    // SAFETY: `e` is a valid `Exarg` with NUL-terminated `(*e).arg` on the editor thread.
    unsafe {
        if *did_filetype() {
            return;
        }
        let arg_ptr = (*e).arg;
        let arg_bytes = slice::from_raw_parts(arg_ptr, string_len(arg_ptr));
        let (fallback, offset) = parse_setfiletype_fallback(arg_bytes);
        super::ex_docmd_retired::reovim_ex_setting_filetype(arg_ptr.add(offset));
        if fallback {
            *did_filetype() = false;
        }
    }
}
/// # Safety
/// Native highlighting globals and Vim variable callback remain live.
pub unsafe extern "C" fn reovim_set_no_hlsearch(flag: bool) {
    unsafe {
        reovim_base::editor_globals::set_no_hlsearch(flag);
        crate::value::expression::evaluator::vars::set_vim_var_nr(
            *sn::ids(),
            i64::from(!reovim_base::editor_globals::no_hlsearch() && *sn::search_highlight() != 0),
        );
    }
}
/// # Safety
/// Native highlighting and redraw services follow original contracts.
pub unsafe extern "C" fn reovim_ex_nohlsearch(_e: *mut Exarg) {
    unsafe {
        reovim_set_no_hlsearch(true);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(*sn::ids().add(1));
    }
}
/// # Safety
/// Exarg stores a borrowed translated error string when execution is not skipped.
pub unsafe extern "C" fn reovim_ex_ni(e: *mut Exarg) {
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
pub unsafe extern "C-unwind" fn reovim_ex_script_ni(e: *mut Exarg) {
    unsafe {
        if (*e).skip == 0 {
            reovim_ex_ni(e);
        } else {
            let mut len = 0;
            reovim_xfree(reovim_script_get(e.cast(), &raw mut len).cast());
        }
    }
}
/// # Safety
/// Exarg stores the Native borrowed translated invalid-command string.
pub unsafe extern "C" fn reovim_ex_wrongmodifier(e: *mut Exarg) {
    unsafe {
        (*e).errmsg = c"E476: Invalid command".as_ptr().cast_mut().cast();
    }
}

pub(crate) use reovim_filetype_maybe_enable as filetype_maybe_enable;
pub(crate) use reovim_filetype_plugin_enable as filetype_plugin_enable;
pub(crate) use reovim_set_no_hlsearch as set_no_hlsearch;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_filetype_arg_handles_status_enable_disable_and_invalid() {
        assert_eq!(parse_filetype_arg(b""), FiletypeAction::Status);
        assert_eq!(
            parse_filetype_arg(b"on"),
            FiletypeAction::Enable {
                plugin: false,
                indent: false,
                detect_now: false,
            }
        );
        assert_eq!(
            parse_filetype_arg(b"plugin indent on"),
            FiletypeAction::Enable {
                plugin: true,
                indent: true,
                detect_now: false,
            }
        );
        assert_eq!(
            parse_filetype_arg(b"indent\tplugin detect"),
            FiletypeAction::Enable {
                plugin: true,
                indent: true,
                detect_now: true,
            }
        );
        assert_eq!(
            parse_filetype_arg(b"plugin off"),
            FiletypeAction::Disable {
                plugin: true,
                indent: false,
            }
        );
        assert_eq!(
            parse_filetype_arg(b"off"),
            FiletypeAction::Disable {
                plugin: false,
                indent: false,
            }
        );
        assert_eq!(
            parse_filetype_arg(b"plugin bogus"),
            FiletypeAction::Invalid { offset: 7 }
        );
    }

    #[test]
    fn parse_setfiletype_fallback_recognizes_prefix() {
        assert_eq!(parse_setfiletype_fallback(b"FALLBACK rust"), (true, 9));
        assert_eq!(parse_setfiletype_fallback(b"FALLBACK"), (false, 0));
        assert_eq!(parse_setfiletype_fallback(b"rust"), (false, 0));
    }
}
