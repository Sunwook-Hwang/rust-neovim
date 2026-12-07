//! Match Native ABI exports preserve public signatures and use direct Rust controllers.
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::check_cur_search_hl as reovim_match_check_cur_search_hl;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::clear_matches as reovim_match_clear_matches;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::get_match as reovim_match_get_match;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::get_prevcol_hl_flag as reovim_match_get_prevcol_hl_flag;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::get_search_match_hl as reovim_match_get_search_match_hl;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::init_search_hl as reovim_match_init_search_hl;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::match_add as reovim_match_match_add;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::match_delete as reovim_match_match_delete;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use super::prepare_search_hl as reovim_match_prepare_search_hl;
use super::*;
use crate::value::Value;
use crate::value::abi_types::Exarg;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::ex_match as reovim_match_ex_match;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_clearmatches as reovim_match_f_clearmatches;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_getmatches as reovim_match_f_getmatches;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matchadd as reovim_match_f_matchadd;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matchaddpos as reovim_match_f_matchaddpos;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matcharg as reovim_match_f_matcharg;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_matchdelete as reovim_match_f_matchdelete;
/// # Safety
/// Arguments and host obey the corresponding Native match controller contract.
pub use builtins::f_setmatches as reovim_match_f_setmatches;
