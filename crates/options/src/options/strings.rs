//! Remaining string option callbacks and completion entry bodies.
use super::*;
use crate::typed_refs::{BufferRef, WindowRef, buf, win};
// Batch 24 z2: former `StringHost` scalar fields, initialized in `options/retired.rs`.
/// `offsetof(win_T,w_p_cc)`
pub(crate) const COLORCOLUMN_OFFSET: usize = win::COLORCOLUMN.offset();
pub fn reovim_did_set_bufhidden(args: &mut OptionSet<'_>) -> Option<OptionError> {
    let value = args.buffer.read_cstr_bytes(buf::HIDDEN);
    if string_flags(&value, super::option_retired::table::OPT_BH_VALUES, false).is_some() {
        None
    } else {
        Some(crate::options::host::invalid_argument())
    }
}
pub fn reovim_did_set_cinoptions(args: &mut OptionSet<'_>) -> Option<OptionError> {
    crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(&mut args.buffer);
    None
}
pub fn reovim_did_set_colorcolumn(args: &mut OptionSet<'_>) -> Option<OptionError> {
    let local = sets_local_value(args);
    crate::value::window::check_colorcolumn(
        Some(args.text().read().to_bytes()),
        local.then_some(&mut args.window),
    )
    .map(Cow::Borrowed)
}
pub fn reovim_did_set_diffopt(args: &mut OptionSet<'_>) -> Option<OptionError> {
    let _ = args;
    if crate::upcalls_l2::reovim_upcall_l2_diffopt_changed() == 0 {
        Some(crate::options::host::invalid_argument())
    } else {
        None
    }
}
pub fn reovim_did_set_spellcapcheck(args: &mut OptionSet<'_>) -> Option<OptionError> {
    super::compile_spell_cap(args.window.as_ref())
}

pub fn reovim_did_set_concealcursor(args: &mut OptionSet<'_>) -> Option<OptionError> {
    check_flags(args, b"nvic")
}
pub(crate) fn reovim_expand_set_concealcursor(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_listflag(args, b"nvic")
}

pub fn reovim_did_set_cpoptions(args: &mut OptionSet<'_>) -> Option<OptionError> {
    check_flags(args, b"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_")
}
pub(crate) fn reovim_expand_set_cpoptions(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_listflag(args, b"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_")
}

pub fn reovim_did_set_formatoptions(args: &mut OptionSet<'_>) -> Option<OptionError> {
    check_flags(args, b"tcro/q2vlb1mMBn,aw]jp")
}
pub(crate) fn reovim_expand_set_formatoptions(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_listflag(args, b"tcro/q2vlb1mMBn,aw]jp")
}

pub fn reovim_did_set_mouse(args: &mut OptionSet<'_>) -> Option<OptionError> {
    check_flags(args, b"anvichr")
}
pub(crate) fn reovim_expand_set_mouse(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_listflag(args, b"anvichr")
}

pub fn reovim_did_set_shortmess(args: &mut OptionSet<'_>) -> Option<OptionError> {
    check_flags(args, super::retired::SHM_ALL)
}
pub(crate) fn reovim_expand_set_shortmess(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_listflag(args, super::retired::SHM_ALL)
}

pub fn reovim_did_set_whichwrap(args: &mut OptionSet<'_>) -> Option<OptionError> {
    check_flags(args, b"bshl<>[]~,")
}
// `whichwrap` has `P_COMMA`, so `,` is valid in values (`WW_ALL`) but omitted from flag completion.
pub(crate) fn reovim_expand_set_whichwrap(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_listflag(args, b"bshl<>[]~")
}

pub(crate) fn reovim_expand_set_encoding(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_generic(args, crate::value::mbyte::retired::get_encoding_name)
}
pub(crate) fn reovim_expand_set_winhighlight(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    reovim_expand_set_opt_generic(
        args,
        crate::upcalls_l4_display::reovim_upcall_l4d_hg_get_name,
    )
}
pub(crate) fn reovim_expand_set_eventignore(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    super::retired::WINDOW_EVENTS.set(args.index != ids::K_OPT_EVENTIGNORE);
    reovim_expand_set_opt_generic(args, super::retired::get_eventignore_name)
}
pub(crate) fn reovim_expand_set_str_generic(args: &mut OptionExpand<'_>) -> Option<FoundNames> {
    let option = super::lifecycle::reovim_get_option(super::values_option_index(args.index));
    reovim_expand_set_opt_string(args, option.values)
}
/// `get_fileformat_name`: the `index`th 'fileformat' value for command-line completion,
/// false past the end.
pub fn reovim_get_fileformat_name(
    context: &reovim_base::expand::Expand,
    index: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    let _ = context;
    usize::try_from(index)
        .ok()
        .and_then(|index| super::option_retired::table::OPT_FF_VALUES.get(index))
        .map(|name| take(name))
        .is_some()
}
/// Name of the `index`th field of 'fillchars' for command-line completion.
pub(crate) fn reovim_get_fillchars_name(
    _context: &reovim_base::expand::Expand,
    index: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    usize::try_from(index)
        .ok()
        .and_then(|index| reovim_base::char_options::FILL_FIELDS.get(index))
        .map(|field| take(field.name))
        .is_some()
}
/// Name of the `index`th field of 'listchars' for command-line completion.
pub(crate) fn reovim_get_listchars_name(
    _context: &reovim_base::expand::Expand,
    index: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    usize::try_from(index)
        .ok()
        .and_then(|index| reovim_base::char_options::LIST_NAMES.get(index))
        .map(|name| take(name))
        .is_some()
}
