//! Parse 'diffopt' before committing changes to the editor's global diff state.
use super::diff_redraw;
use core::ffi::CStr;
use reovim_base::arena::TabpageId;
use reovim_base::diff_options::{CLOSE_OFF, FILLER, HIDDEN_OFF, HORIZONTAL, INTERNAL, parse};

/// Takes over `option` as 'diffopt'. The redraw at the end recomputes the folds, so every value it
/// reads is stored before it.
pub(super) fn reovim_diffopt_changed(option: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `'diffopt'` C string.
    let Some(values) = parse(unsafe { CStr::from_ptr(option.cast()) }.to_bytes()) else {
        return false;
    };
    if super::retired::diff_flags() != values.flags
        || super::retired::diff_algorithm() != values.algorithm
    {
        for tab in TabpageId::all() {
            tab.update_diff(|diff| diff.invalid.set(true));
        }
    }
    super::retired::set_diff_flags(values.flags);
    reovim_base::editor_globals::set_diff_context(values.context);
    reovim_base::editor_globals::set_diff_foldcolumn(values.foldcolumn);
    super::retired::set_linematch_lines(values.linematch);
    super::retired::set_diff_algorithm(values.algorithm);
    // SAFETY: Main-thread redraw of the diff windows; every diff option above is already stored.
    unsafe {
        diff_redraw(true);
        crate::upcalls_l5_input::reovim_upcall_l5i_nm_check_scrollbind(0, 0);
    }
    true
}

pub(super) extern "C" fn reovim_diffopt_horizontal(flags: i32) -> bool {
    flags & HORIZONTAL != 0
}
pub(super) extern "C" fn reovim_diffopt_hiddenoff(flags: i32) -> bool {
    flags & HIDDEN_OFF != 0
}
pub(super) extern "C" fn reovim_diffopt_closeoff(flags: i32) -> bool {
    flags & CLOSE_OFF != 0
}
pub(super) extern "C" fn reovim_diffopt_filler(flags: i32) -> bool {
    flags & FILLER != 0
}
pub(super) fn reovim_diff_internal(flags: i32, diffexpr: *const u8) -> bool {
    // SAFETY: `diffexpr` is a valid NUL-terminated `'diffexpr'` option string.
    flags & INTERNAL != 0 && unsafe { *diffexpr == 0 }
}
