//! Names that generic command-line completion takes from crates above `reovim-features`.
//!
//! The completion looks its getters up by context. It cannot name the ones of the crates that are
//! built on it, so the editor, which knows every crate, hands them over at startup.
use reovim_base::expand;
use reovim_features::completion::{GenericCompletion, retired::set_outer_completions};
use reovim_state::{
    upcalls_events::{
        reovim_upcall_ev_ac_expand_get_augroup_name as augroup_name,
        reovim_upcall_ev_ac_expand_get_event_name as event_name,
    },
    upcalls_l4_display::reovim_upcall_l4d_hg_get_name as highlight_name,
    upcalls_l4_eval::{
        reovim_upcall_l4e_cmd_get_arglist_name as arglist_name,
        reovim_upcall_l4e_cmd_get_command_name as command_name,
        reovim_upcall_l4e_x_get_expr_name as expression_name,
        reovim_upcall_l4e_x_get_function_name as function_name,
        reovim_upcall_l4e_x_get_user_func_name as user_function_name,
        reovim_upcall_l4e_x_get_user_var_name as user_variable_name,
    },
    upcalls_l5_input::reovim_upcall_l5i_h_get_history_arg as history_name,
    upcalls_l6_ui::{
        reovim_upcall_l6u_menu_get_name as menu_name,
        reovim_upcall_l6u_menu_get_names as menu_names,
        reovim_upcall_l6u_sign_get_name as sign_argument,
        reovim_upcall_l6u_syn_get_syntax_name as syntax_argument,
        reovim_upcall_l6u_syn_get_syntime_arg as syntime_argument,
    },
};

static NAMES: [GenericCompletion; 15] = [
    GenericCompletion::new(expand::COMMANDS, command_name, false, true),
    GenericCompletion::new(expand::HISTORY, history_name, true, true),
    GenericCompletion::new(expand::USER_VARS, user_variable_name, false, true),
    GenericCompletion::new(expand::FUNCTIONS, function_name, false, true),
    GenericCompletion::new(expand::USER_FUNC, user_function_name, false, true),
    GenericCompletion::new(expand::EXPRESSION, expression_name, false, true),
    GenericCompletion::new(expand::MENUS, menu_name, false, true),
    GenericCompletion::new(expand::MENUNAMES, menu_names, false, true),
    GenericCompletion::new(expand::SYNTAX, syntax_argument, true, true),
    GenericCompletion::new(expand::SYNTIME, syntime_argument, true, true),
    GenericCompletion::new(expand::HIGHLIGHT, highlight_name, true, false),
    GenericCompletion::new(expand::EVENTS, event_name, true, false),
    GenericCompletion::new(expand::AUGROUP, augroup_name, true, false),
    GenericCompletion::new(expand::SIGN, sign_argument, true, true),
    GenericCompletion::new(expand::ARGLIST, arglist_name, true, false),
];

/// Lets command-line completion find the names of every crate.
#[unsafe(no_mangle)]
pub(crate) extern "Rust" fn reovim_upcall_core_install_completion_names() {
    set_outer_completions(&NAMES);
}
