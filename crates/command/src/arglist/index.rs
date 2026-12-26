//! Track which argument each window displays, including alternate names of one file.
use super::current_args;
use crate::paths::native::{full_compare, full_name_text, same_name};
use crate::value::window::host;
use core::ffi::c_void;
use reovim_base::arena::WindowId;
use reovim_base::arglist::{ArgList, Args};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, buf, win};

/// Whether the argument at `index` is the file of `buffer`, which can have another name.
pub(super) fn matches_buffer(list: &ArgList, index: i32, buffer: LiveBuffer<'_>) -> bool {
    let Some(number) = list.at(index, |argument| argument.number()) else {
        return false;
    };
    if buffer.number() == number {
        return true;
    }
    let Some(name) = buffer.read_cstr(buf::FULL_NAME) else {
        return false;
    };
    list.at(index, |argument| {
        full_compare(argument.shown_name(), name, true, true) & 1 != 0
    }) == Some(true)
}

fn is_editing_argument(window: LiveWindow<'_>, args: &Args) -> bool {
    window
        .buffer()
        .is_some_and(|buffer| matches_buffer(args, window.read(win::ARG_INDEX), buffer))
}

pub(crate) fn reovim_arglist_editing_index_default(window: LiveWindow<'_>) -> bool {
    window
        .args()
        .is_some_and(|args| is_editing_argument(window, &args))
}

pub(crate) fn reovim_arglist_check_index_default(window: *mut c_void) {
    if let Some(window) = LiveWindow::find(window) {
        check_index(window);
    }
}

fn check_index(window: LiveWindow<'_>) {
    let Some(args) = window.args() else {
        return;
    };
    let count = args.len();
    let index = window.read(win::ARG_INDEX);
    let invalid = count > 1 && !is_editing_argument(window, &args);
    if let Some(mut window) = window.id().and_then(WindowId::live_mut) {
        window.write(win::ARG_IDX_INVALID, i32::from(invalid));
    }
    if !args.is_global() {
        return;
    }
    let had_last = if invalid {
        index != count - 1
            && !reovim_base::editor_globals::arg_had_last()
            && index < count
            && window
                .buffer()
                .is_some_and(|buffer| matches_buffer(&args, count - 1, buffer))
    } else {
        index == count - 1
    };
    if had_last {
        reovim_base::editor_globals::set_arg_had_last(true);
    }
}

/// Checks the windows that use the list of the current one.
pub(super) fn check_indices() {
    let current = current_args();
    for window in reovim_base::live_state::all_windows() {
        if window.args() == current {
            check_index(window);
        }
    }
}

/// `:argdedupe`: keeps the first argument of each file.
pub(crate) fn reovim_ex_argdedupe(_e: &mut ExCommand<'_>) {
    let Some(args) = current_args() else {
        return;
    };
    let full_name = |index| {
        args.at(index, |argument| {
            full_name_text(argument.given_name(), false)
        })
    };
    let mut first = 0;
    while let Some(name) = full_name(first) {
        let mut other = first + 1;
        while let Some(other_name) = full_name(other) {
            if !same_name(&name, &other_name) {
                other += 1;
                continue;
            }
            args.remove(other as usize..other as usize + 1);
            if let Some(mut window) = host::curwin_live_mut() {
                let index = window.read(win::ARG_INDEX);
                if index == other {
                    window.write(win::ARG_INDEX, first);
                } else if index > other {
                    window.write(win::ARG_INDEX, index - 1);
                }
            }
        }
        first += 1;
    }
}
