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
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 normal_mode/state ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) {
            // SAFETY: Caller obeys target L5 marks/tui ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
}
e!(safe reovim_upcall_l5i_nm_op_pending, () -> B, nmr::entry_op_pending());
e!(
    reovim_upcall_l5i_st_virtual_active,
    (a: V) -> B,
    crate::foundations::state_retired::entry_virtual_active(a)
);
e!(
    reovim_upcall_l5i_st_get_mode,
    (a: *mut u8),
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
    (xp: &reovim_base::expand::Expand, index: N) -> *mut u8,
    crate::input::history::reovim_get_history_arg(xp, index)
);
e!(
    reovim_upcall_l5i_tui_input_timeout,
    (a: V),
    crate::input::tui::stream::controller::handle_tui_input_timeout(
        crate::input::tui::stream::InputRef::from_raw(
            crate::input::tui::stream::controller::timer_input_data(a),
        )
    )
);
e!(
    reovim_upcall_l5i_tui_bg_query_timeout,
    (a: V),
    crate::input::tui::stream::replies::handle_tui_bg_query_timeout(
        crate::input::tui::stream::InputRef::from_raw(
            crate::input::tui::stream::controller::timer_input_data(a),
        )
    )
);
e!(
    reovim_upcall_l5e_m_get_global_marks,
    (a: V),
    m::reovim_get_global_marks(a.cast())
);
e!(
    reovim_upcall_l5e_m_get_buf_local_marks,
    (a: V, b: V),
    m::reovim_get_buf_local_marks(a, b.cast())
);

// Callbacks named by the tables `reovim-state` generates (`options_table.rs`).
// The generator cannot see this crate, so it declares them `extern "C"` by their C names.
use crate::options::OptionSet;
use crate::value::Value;
use crate::value::expression::evaluator::funcs_retired::Data;
macro_rules! table_callback {
    (@emit [$($uns:tt)*] $n:ident, ($($a:ident : $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub $($uns)* extern "C" fn $n($($a: $t),*) $(-> $r)? {
            $body
        }
    };
    (safe $n:ident, ($($a:ident : $t:ty),*) $(-> $r:ty)?, $target:path) => {
        table_callback!(@emit [] $n, ($($a: $t),*) $(-> $r)?, $target($($a),*));
    };
    ($n:ident, ($($a:ident : $t:ty),*) $(-> $r:ty)?, $target:path) => {
        table_callback!(@emit [unsafe] $n, ($($a: $t),*) $(-> $r)?, {
            // SAFETY: Same C contract as the table slot; the arguments pass through unchanged.
            unsafe { $target($($a),*) }
        });
    };
}
table_callback!(safe did_set_completefunc, (args: &mut OptionSet<'_>) -> *const u8, crate::input::complete::retired::did_set_completefunc);
table_callback!(safe did_set_omnifunc, (args: &mut OptionSet<'_>) -> *const u8, crate::input::complete::retired::did_set_omnifunc);
table_callback!(safe did_set_thesaurusfunc, (args: &mut OptionSet<'_>) -> *const u8, crate::input::complete::retired::did_set_thesaurusfunc);
table_callback!(safe did_set_operatorfunc, (args: &mut OptionSet<'_>) -> *const u8, crate::value::operators::retired::did_set_operatorfunc);
table_callback!(f_cindent, (args: *mut Value, ret: *mut Value, data: Data), crate::value::cindent::retired::f_cindent);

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
