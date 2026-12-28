//! The builtin functions that read and change the command line and its completion.
use super::user_context::usercmd_retired::{cmdcomplete_str_to_type, cmdcomplete_type_to_str};
use super::{
    ArgumentParser, active_completion_context, command_line, command_line_c_string, completed_line,
    cstr_tail, ex_getln_retired::set_new_position, expand_one, published_expansion,
    reovim_cmdline_fuzzy_completion_supported, reovim_cmdline_pum_active, reovim_get_cmdline_type,
    retired::set_completion_selector, set_cmdline_text, set_context_for_wildcard_arg,
    set_text_context, star_pattern, starred, with_active_line, with_matches,
};
use crate::options::host;
use crate::value::arg_check::ArgType;
use crate::value::{EvalArgs, Value, ValueMut, ValueRef};
use core::{ffi::CStr, ptr};
use reovim_base::editor_globals;
use reovim_base::expand::{self, Expand};

/// The key that starts wildcard expansion: `K_SPECIAL`, `KS_EXTRA`, `KE_WILD`.
const TRIGGER_KEY: [u8; 3] = [128, 253, 108];
/// `EXPAND_RUNTIME`
const RUNTIME: i32 = 51;
/// `EXPAND_LUA`
const LUA: i32 = 63;

/// The completion of the command line that is being entered, unless its text is secret or
/// nothing can be completed.
fn shown_completion() -> Option<(std::rc::Rc<Expand>, i32)> {
    if editor_globals::cmdline_star() > 0 {
        return None;
    }
    active_completion_context().filter(|&(_, context)| context != expand::UNSUCCESSFUL)
}

/// `getcmdcomplpat()`
pub fn getcmdcomplpat(ret: &mut Value) {
    ret.set_empty_string();
    if let Some(start) = shown_completion().and_then(|(xp, _)| xp.start()) {
        // The line as it is now: a match may have replaced the text that was completed.
        with_active_line(|line| {
            if let Some(pattern) = line.text().get(start..) {
                ret.set_bytes(pattern);
            }
        });
    }
}

/// Gives the kind of a completion as `-complete=` takes it; a null string when it has no name.
fn set_completion_type(ret: &mut Value, shown: Option<(&Expand, i32)>) {
    let kind = shown.and_then(|(xp, context)| {
        cmdcomplete_type_to_str(context, xp.argument().as_deref().unwrap_or(c""))
    });
    match kind {
        Some(kind) => ret.set_bytes(&kind),
        None => ret.set_owned_string(ptr::null_mut()),
    }
}

/// `getcmdcompltype()`
pub fn getcmdcompltype(ret: &mut Value) {
    let shown = shown_completion();
    set_completion_type(ret, shown.as_ref().map(|(xp, ctx)| (xp.as_ref(), *ctx)));
}

/// `getcmdline()`
pub fn getcmdline(ret: &mut Value) {
    ret.set_owned_string(command_line_c_string());
}

/// `getcmdpos()`
pub fn getcmdpos(ret: &mut Value) {
    let position = with_active_line(|line| i64::from(line.position.get().wrapping_add(1)));
    ret.set_number(position.unwrap_or(0));
}

/// `getcmdprompt()`
pub fn getcmdprompt(ret: &mut Value) {
    ret.set_empty_string();
    with_active_line(|line| {
        if let Some(prompt) = line.prompt.borrow().as_deref() {
            ret.set_bytes(prompt.to_bytes());
        }
    });
}

/// `getcmdscreenpos()`
pub fn getcmdscreenpos(ret: &mut Value) {
    let column = with_active_line(|line| i64::from(line.screen_column.get().wrapping_add(1)));
    ret.set_number(column.unwrap_or(0));
}

/// `getcmdtype()`
pub fn getcmdtype(ret: &mut Value) {
    ret.set_bytes(&[reovim_get_cmdline_type() as u8]);
}

/// `setcmdline()`
pub fn setcmdline(args: &[Value], ret: &mut Value) {
    if !ArgType::String.check(&args[0], 0) {
        return;
    }
    let mut position = None;
    if let Some(argument) = args.get(1) {
        if !ArgType::Number.check(argument, 1) {
            return;
        }
        let Some(number) = ValueRef::from_value(argument).number_checked() else {
            return;
        };
        let Ok(offset) = usize::try_from((number as i32).saturating_sub(1)) else {
            crate::message::emsg_cstr(c"E487: Argument must be positive");
            return;
        };
        position = Some(offset);
    }
    let text = args[0].as_text().unwrap_or_default().to_bytes();
    ret.set_number(i64::from(!set_cmdline_text(text, position)));
}

/// `setcmdpos()`
pub fn setcmdpos(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let position = (args.number_or_zero(0) as i32).saturating_sub(1);
    if position < 0 {
        return;
    }
    let active = with_active_line(|_| set_new_position(position)).is_some();
    ret.set_number(i64::from(!active));
}

/// `wildtrigger()`
pub fn wildtrigger(_: &mut Value) {
    if reovim_base::live_state::mode_state() & crate::options::COMMAND_MODE == 0
        || host::completion_character_available()
        || editor_globals::wild_menu_showing() != 0
        || reovim_cmdline_pum_active()
    {
        return;
    }
    if matches!(
        u8::try_from(reovim_get_cmdline_type()),
        Ok(b':' | b'/' | b'?')
    ) {
        crate::upcalls_l5_input::reovim_upcall_l5i_buf_insert_typeahead(
            &TRIGGER_KEY,
            crate::options::CMDLINE_REMAP_NONE,
            0,
            true,
            false,
        );
    }
}

/// Finds out what `text` is, for a completion of the type `kind`. False after an error message.
fn set_context(xp: &Expand, text: &CStr, kind: &CStr) -> bool {
    if kind == c"cmdline" {
        set_text_context(xp, text, text.count_bytes());
        return true;
    }
    xp.reset();
    xp.begin(text.to_bytes(), text.count_bytes());
    xp.set_start(0);
    let context = cmdcomplete_str_to_type(kind);
    xp.context.set(context);
    let function = match context {
        expand::USER_DEFINED => Some(&b"custom,"[..]),
        expand::USER_LIST => Some(&b"customlist,"[..]),
        _ => None,
    };
    if context == expand::NOTHING || function.is_some_and(|p| !kind.to_bytes().starts_with(p)) {
        crate::message::semsg_fmt(
            c"E475: Invalid argument: %s",
            &[crate::message::FormatArg::Str(kind)],
        );
        return false;
    }
    if let Some(prefix) = function {
        xp.set_argument(Some(cstr_tail(kind, prefix.len())));
    }
    match context {
        expand::MENUS => {
            let command = c"menu";
            let force = false;
            ArgumentParser::Menu { command, force }.run(xp, text);
        }
        expand::SIGN => {
            ArgumentParser::Sign.run(xp, text);
        }
        RUNTIME => {
            ArgumentParser::Runtime.run(xp, text);
        }
        expand::SHELLCMDLINE => {
            set_context_for_wildcard_arg(xp, text, false, &mut { expand::SHELLCMDLINE });
        }
        expand::FILETYPECMD => set_completion_selector(0, 0),
        _ => {}
    }
    true
}

/// `getcompletion()`
pub fn getcompletion(args: &[Value], ret: &mut Value) {
    let (pattern, kind) = (&args[0], &args[1]);
    if !ArgType::String.check(kind, 1) {
        return;
    }
    let filtered = args.get(2).is_some_and(|value| value.get_number(None) != 0);
    // WILD_ADD_SLASH, WILD_NO_BEEP, WILD_HOME_REPLACE, WILD_USE_NL, WILD_SILENT
    let mut options = 0x40 | 0x04 | 0x10 | 0x08 | 0x02;
    if reovim_base::option_values::WILDIGNORECASE.get() {
        options |= 0x100;
    }
    if !filtered {
        options |= 0x20;
    }
    if pattern.kind != crate::value::STRING {
        crate::message::emsg_cstr(c"E474: Invalid argument");
        return;
    }
    let xp = &Expand::empty();
    let text = pattern.as_text().unwrap_or_default();
    if !set_context(xp, text, kind.as_text().unwrap_or_default()) {
        return;
    }
    if xp.context.get() == LUA {
        xp.column.set(text.count_bytes() as i32);
        crate::upcalls::reovim_lua_expand_pat(xp);
    }
    let Some(pattern) = xp.pattern() else {
        return;
    };
    xp.pattern_length.set(pattern.count_bytes());
    let pattern = if reovim_cmdline_fuzzy_completion_supported(xp) {
        std::ffi::CString::from(&*pattern)
    } else {
        starred(pattern.to_bytes(), xp.context.get())
    };
    // WILD_ALL_KEEP
    expand_one(xp, &pattern, None, options, 8);
    with_matches(xp, |matches| {
        if let Some(mut list) = ret.alloc_list(matches.len() as isize) {
            matches.for_each(|name| list.append_bytes(name));
        }
    });
}

/// `getcompletiontype()`
pub fn getcompletiontype(args: &[Value], ret: &mut Value) {
    ret.set_empty_string();
    if !ArgType::String.check(&args[0], 0) {
        return;
    }
    let xp = &Expand::empty();
    let text = args[0].as_text().unwrap_or_default();
    set_text_context(xp, text, text.count_bytes());
    set_completion_type(ret, Some((xp, xp.context.get())));
}

/// `cmdcomplete_info()`
pub fn cmdcomplete_info(ret: &mut Value) {
    let line = command_line::current();
    let Some(mut info) = ret.alloc_dict() else {
        return;
    };
    let Some(xp) = published_expansion(&line).filter(|xp| xp.found_names()) else {
        return;
    };
    info.add_string(b"cmdline_orig", completed_line().to_bytes());
    info.add_number(b"pum_visible", i64::from(host::popup_visible()));
    info.add_number(b"selected", i64::from(xp.selected.get()));
    with_matches(&xp, |matches| {
        info.add_new_list(b"matches", matches.len() as isize, |list| {
            matches.for_each(|name| list.append_bytes(name));
        });
    });
}
