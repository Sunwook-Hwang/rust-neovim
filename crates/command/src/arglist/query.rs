//! Vimscript queries over global, local and shared argument lists.
use super::current_args;
use crate::value::window::{
    find_tabpage, find_win_by_nr_live_view, find_win_by_nr_or_id_live, host,
};
use crate::value::{EvalArgs, NUMBER, Value, ValueMut, ValueRef, duplicate_bytes};
use reovim_base::arglist::{ArgList, Args};
use reovim_state::typed_refs::{LiveWindow, win};

/// Pure Safe Rust formatter joining argument-list file names with spaces and escaping
/// spaces, backticks, and (on Unix) backslashes.
pub(crate) fn format_arglist_escaped(names: &[&[u8]], escape_backslash: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for &name in names {
        if !out.is_empty() {
            out.push(b' ');
        }
        for &byte in name {
            if matches!(byte, b' ' | b'`') || (escape_backslash && byte == b'\\') {
                out.push(b'\\');
            }
            out.push(byte);
        }
    }
    out
}

/// The list that a window argument names: that of the current window without one, the global one for -1.
fn selected_args(window: Option<ValueRef<'_>>) -> Option<Args> {
    match window {
        None => current_args(),
        Some(window) if window.kind() == NUMBER && window.number_or_zero() == -1 => {
            Some(Args::global())
        }
        window => find_win_by_nr_or_id_live(window)?.args(),
    }
}

/// argc()
pub fn f_argc(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let count = selected_args(args.get(0)).map_or(-1, |args| args.len());
    ret.set_number(i64::from(count));
}

/// argidx()
pub fn f_argidx(ret: &mut Value) {
    let index = host::curwin_live().map_or(0, |window| window.read(win::ARG_INDEX));
    ret.set_number(i64::from(index));
}

/// The window for the arguments `{winnr}` and `{tabnr}`.
fn window_of_tab<'a>(args: EvalArgs<'_>) -> Option<LiveWindow<'a>> {
    let Some(window) = args.get(0) else {
        return host::curwin_live();
    };
    let tab = match args.get(1) {
        Some(tab) => Some(find_tabpage(tab.number_or_zero() as i32)?),
        None => None,
    };
    find_win_by_nr_live_view(window.number_or_minus_one() as i32, tab)
}

/// arglistid()
pub fn f_arglistid(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let id = window_of_tab(args)
        .and_then(LiveWindow::args)
        .map_or(-1, |args| args.id());
    ret.set_number(i64::from(id));
}

fn return_names(list: Option<&ArgList>, ret: &mut ValueMut<'_>) {
    let Some(mut names) = ret.alloc_list(list.map_or(0, ArgList::len) as isize) else {
        return;
    };
    if let Some(list) = list {
        for argument in list.arguments().iter() {
            names.append_bytes(argument.shown_name().to_bytes());
        }
    }
}

/// argv()
pub fn f_argv(args: EvalArgs<'_>, ret: &mut ValueMut<'_>) {
    let Some(which) = args.get(0) else {
        return return_names(current_args().as_deref(), ret);
    };
    let list = selected_args(args.get(1));
    ret.set_empty_string();
    match which.number_or_minus_one() as i32 {
        -1 => return_names(list.as_deref(), ret),
        index => {
            if let Some(list) = list {
                list.at(index, |argument| {
                    ret.set_bytes(argument.shown_name().to_bytes());
                });
            }
        }
    }
}

/// The names of the argument list as `##` gives them.
pub(crate) fn all_arguments() -> Vec<u8> {
    let formatted = current_args().map(|args| {
        let arguments = args.arguments();
        let shown: Vec<_> = arguments
            .iter()
            .map(|argument| argument.shown_name())
            .collect();
        let names: Vec<&[u8]> = shown.iter().map(|name| name.to_bytes()).collect();
        format_arglist_escaped(&names, cfg!(not(windows)))
    });
    formatted.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_arglist_escaped_handles_spaces_backticks_and_backslashes() {
        assert_eq!(format_arglist_escaped(&[], true), b"");
        assert_eq!(
            format_arglist_escaped(&[b"a.rs", b"my file.rs", b"x`y\\z"], true),
            b"a.rs my\\ file.rs x\\`y\\\\z"
        );
        // Windows mode (escape_backslash = false) keeps backslashes unescaped.
        assert_eq!(
            format_arglist_escaped(&[b"C:\\dir\\a b.rs"], false),
            b"C:\\dir\\a\\ b.rs"
        );
    }
}
