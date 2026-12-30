//! What the user sees of a conflict. `runtime/lua/vim/rvim/conflict.lua` draws it; it is loaded at the first one.
#![forbid(unsafe_code)]

use crate::script::{Call, Keep, api_own::OwnedError};
use crate::storage::live::state::Shown;
use reovim_base::buffer_store::BufferNumber;
use std::{cell::RefCell, collections::BTreeSet};

thread_local! {
    static SHOWN: RefCell<BTreeSet<i32>> = const { RefCell::new(BTreeSet::new()) };
}

pub fn name(shown: Shown) -> Option<&'static str> {
    match shown {
        Shown::Nothing => None,
        Shown::Conflict => Some("conflict"),
        Shown::Gone => Some("gone"),
    }
}

/// Shows that, and nothing else, for a buffer.
pub(super) fn update(number: BufferNumber, shown: Shown) {
    let number = i32::from(number);
    let was_shown = SHOWN.with_borrow_mut(|all| match shown {
        Shown::Nothing => all.remove(&number),
        _ => !all.insert(number),
    });
    if shown != Shown::Nothing || was_shown {
        run("update", number, name(shown).unwrap_or_default());
    }
}

/// Says it once, with a message.
pub(super) fn tell(number: BufferNumber, shown: Shown) {
    run("tell", number.into(), name(shown).unwrap_or_default());
}

fn run(function: &str, number: i32, shown: &str) {
    let code = format!("require('vim.rvim.conflict').{function}({number}, '{shown}')");
    let mut error = OwnedError::default();
    drop(Call::new(&[], Keep::First).chunk(code.as_bytes(), error.slot()));
    if error.has_error() {
        super::note(number.into(), "the display of a conflict failed");
    }
}
