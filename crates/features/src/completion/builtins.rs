//! The builtin functions that read and change the command line and its completion.
use super::user_context::usercmd_retired::{cmdcomplete_str_to_type, cmdcomplete_type_to_str};
use super::{
    ArgumentParser, active_completion_context, command_line, command_line_c_string, completed_line,
    cstr_tail, ex_getln_retired::set_new_position, published_expansion, reovim_ExpandCleanup,
    reovim_ExpandOne, reovim_cmdline_fuzzy_completion_supported, reovim_cmdline_pum_active,
    reovim_get_cmdline_type, reovim_set_cmd_context, retired::set_completion_selector,
    set_cmdline_text, set_context_for_wildcard_arg, star_pattern, text_to_complete,
    with_active_line, with_matches,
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
fn shown_completion<'a>() -> Option<(&'a Expand, i32)> {
    if editor_globals::cmdline_star() > 0 {
        return None;
    }
    active_completion_context().filter(|&(_, context)| context != expand::UNSUCCESSFUL)
}

/// `getcmdcomplpat()`
pub fn getcmdcomplpat(ret: &mut Value) {
    match shown_completion().and_then(|(xp, _)| text_to_complete(xp)) {
        Some(text) => ret.set_bytes(text.to_bytes()),
        None => ret.set_empty_string(),
    }
}

/// `getcmdcompltype()`
pub fn getcmdcompltype(ret: &mut Value) {
    ret.set_owned_string(shown_completion().map_or(ptr::null_mut(), |(xp, context)| {
        cmdcomplete_type_to_str(context, xp.argument.get())
    }));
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

/// Finds out what the end of the command line `text` is.
fn set_line_context(xp: &Expand, text: &CStr) {
    let length = text.count_bytes() as i32;
    let start = text.as_ptr().cast_mut().cast();
    reovim_set_cmd_context(xp, start, length, length, 0);
}

/// Finds out what `text` is, for a completion of the type `kind`. False after an error message.
fn set_context(xp: &Expand, text: &CStr, kind: &CStr) -> bool {
    if kind == c"cmdline" {
        set_line_context(xp, text);
        return true;
    }
    let start = text.as_ptr().cast();
    xp.reset();
    xp.pattern.set(start);
    xp.line.set(start);
    let context = cmdcomplete_str_to_type(kind.as_ptr().cast());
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
        let name = cstr_tail(kind, prefix.len());
        xp.argument.set(name.as_ptr().cast_mut().cast());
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
    let xp = &Expand::initial();
    let text = pattern.as_text().unwrap_or_default();
    if !set_context(xp, text, kind.as_text().unwrap_or_default()) {
        return;
    }
    if xp.context.get() == LUA {
        xp.column.set(text.count_bytes() as i32);
        // SAFETY: the main thread has the Lua state, and `xp` keeps its line while Lua reads it.
        unsafe { host::completion_lua_pattern(xp) };
    }
    let pattern = text_to_complete(xp).unwrap_or_default();
    xp.pattern_length.set(pattern.count_bytes());
    let mut pattern = if reovim_cmdline_fuzzy_completion_supported(xp) {
        pattern.to_bytes_with_nul().to_vec()
    } else {
        star_pattern(pattern.to_bytes(), xp.context.get())
    };
    // WILD_ALL_KEEP
    reovim_ExpandOne(xp, pattern.as_mut_ptr(), ptr::null_mut(), options, 8);
    with_matches(xp, |matches| {
        if let Some(mut list) = ret.alloc_list(matches.len() as isize) {
            matches.for_each(|name| list.append_bytes(name.to_bytes()));
        }
    });
    reovim_ExpandCleanup(xp);
}

/// `getcompletiontype()`
pub fn getcompletiontype(args: &[Value], ret: &mut Value) {
    ret.set_empty_string();
    if !ArgType::String.check(&args[0], 0) {
        return;
    }
    let xp = &Expand::initial();
    set_line_context(xp, args[0].as_text().unwrap_or_default());
    ret.set_owned_string(cmdcomplete_type_to_str(xp.context.get(), xp.argument.get()));
    reovim_ExpandCleanup(xp);
}

/// `cmdcomplete_info()`
pub fn cmdcomplete_info(ret: &mut Value) {
    let line = command_line::current();
    let Some(mut info) = ret.alloc_dict() else {
        return;
    };
    let Some(xp) = published_expansion(&line).filter(|xp| !xp.files.get().is_null()) else {
        return;
    };
    info.add_string(
        b"cmdline_orig",
        completed_line().unwrap_or_default().to_bytes(),
    );
    info.add_number(b"pum_visible", i64::from(host::popup_visible()));
    info.add_number(b"selected", i64::from(xp.selected.get()));
    with_matches(xp, |matches| {
        info.add_new_list(b"matches", matches.len() as isize, |list| {
            matches.for_each(|name| list.append_bytes(name.to_bytes()));
        });
    });
}
