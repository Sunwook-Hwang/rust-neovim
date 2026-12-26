//! Tag callback option and exit cleanup share existing Rust callback/stack owners.
use crate::{
    option_callbacks::{self, CallbackOwner, CallbackUse},
    options::OptionSet,
};
use core::ptr;
use reovim_base::buffer_store::BufferNumber;
pub(crate) fn reovim_tag_option_set(args: &mut OptionSet<'_>) -> *const u8 {
    let buffer = BufferNumber::of(args.buffer.as_ref());
    let local = args.flags & 2 != 0;
    let owner = if local {
        CallbackOwner::Buffer(buffer)
    } else {
        CallbackOwner::Global
    };
    if !option_callbacks::set_named(owner, CallbackUse::Tag, &args.text().read()) {
        return crate::options::host::invalid_argument();
    }
    if !local && args.flags & 1 == 0 {
        option_callbacks::use_global(buffer, CallbackUse::Tag);
    }
    ptr::null()
}
#[allow(dead_code)]
pub(crate) fn reovim_tag_free_all() {
    super::retired::clear_tag_fnames();
    if crate::value::window::host::curwin_live().is_some() {
        super::controller::free_cache();
    }
    super::files::reovim_tag_free_match();
    super::retired::with_preview_tag(|tag| tag.name = None);
}
