//! B6 link-time downcall shims for the last L1-L4 -> L5 refs (`normal_mode`, `marks`,
//! `foundations::state_retired`, `input::tui`). Declared in `reovim_state::upcalls_l5_*`.
use crate::value::marks as m;
use crate::value::marks::retired as mr;
use crate::value::normal_mode::retired as nmr;
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
macro_rules! e {
    // For a definition that is itself a safe `fn` over scalars: a caller has nothing to uphold.
    (safe $n:ident, ($($a:ident : $t:ty),* $(,)?) $(-> $r:ty)?, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $b
        }
    };
    // For arguments that only Rust can pass.
    (rust $n:ident, ($($a:ident : $t:ty),* $(,)?) $(-> $r:ty)?, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub fn $n($($a: $t),*) $(-> $r)? {
            $b
        }
    };
}
e!(safe reovim_upcall_l5i_nm_op_pending, () -> B, nmr::entry_op_pending());
e!(
    safe reovim_upcall_l5i_st_virtual_active,
    (a: reovim_base::typed_refs::LiveWindow<'_>) -> B,
    crate::input::state::reovim_virtual_active(a)
);
e!(
    safe reovim_upcall_l5i_st_get_mode,
    (a: &mut [u8; 4]),
    crate::foundations::state_retired::entry_get_mode(a)
);
e!(safe
    reovim_upcall_l5i_st_get_was_safe_state,
    () -> B,
    crate::foundations::state_retired::entry_get_was_safe_state()
);
e!(
    rust
    reovim_upcall_l5i_h_add,
    (kind: N, text: &core::ffi::CStr,
    length: usize, in_mapping: B, separator: u8),
    crate::input::history::add(kind, text, length, in_mapping, separator)
);
e!(
    rust
    reovim_upcall_l5i_h_line,
    (kind: N, index: N) -> Option<(std::rc::Rc<core::ffi::CStr>, u8)>,
    crate::input::history::line_at(kind, index)
);
e!(
    rust
    reovim_upcall_l5i_h_step,
    (kind: N, current: N, start: N, prefix: Option<&[u8]>, next_match: B) -> N,
    crate::input::history::step(kind, current, start, prefix, next_match)
);
e!(
    rust
    reovim_upcall_l5i_h_get_history_arg,
    (
        xp: &reovim_base::expand::Expand,
        index: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool,
    crate::input::history::reovim_get_history_arg(xp, index, take)
);

// Callbacks named by the tables `reovim-state` generates (`options_table.rs`).
// The generator cannot see this crate, so it declares them by these link names; the names of nvim
// belong to the C functions in `c_callbacks.rs` of `reovim-options`.
use crate::options::{OptionError, OptionSet};
macro_rules! table_callback {
    ($n:ident, ($($a:ident : $t:ty),*) $(-> $r:ty)?, $target:path) => {
        #[unsafe(export_name = concat!("reovim_upcall_opt_", stringify!($n)))]
        pub fn $n($($a: $t),*) $(-> $r)? {
            $target($($a),*)
        }
    };
}
table_callback!(did_set_completefunc, (args: &mut OptionSet<'_>) -> Option<OptionError>, crate::input::complete::retired::did_set_completefunc);
table_callback!(did_set_omnifunc, (args: &mut OptionSet<'_>) -> Option<OptionError>, crate::input::complete::retired::did_set_omnifunc);
table_callback!(did_set_thesaurusfunc, (args: &mut OptionSet<'_>) -> Option<OptionError>, crate::input::complete::retired::did_set_thesaurusfunc);
table_callback!(did_set_operatorfunc, (args: &mut OptionSet<'_>) -> Option<OptionError>, crate::value::operators::retired::did_set_operatorfunc);

/// `reovim-command` declares these services as safe. A definition that is an `unsafe fn`, or that
/// has another signature, is not one of these function pointers.
mod safe_service_checks {
    use crate::cursor::upcall_exports::*;
    use crate::input::upcall_exports::*;
    use crate::value::marks::upcall_exports::*;

    macro_rules! check_definitions {
        ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?, $declared:ident;)*) => {
            $(const _: extern "C-unwind" fn($($ty),*) $(-> $ret)? = $name;)*
        };
    }
    reovim_command::safe_edit_services!(check_definitions);
}
