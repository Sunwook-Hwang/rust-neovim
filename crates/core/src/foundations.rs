//! ABI metadata for the foundations migration, generated from the production layouts.
pub(crate) use reovim_base::layout;

pub(crate) mod hashtab_retired;
pub(crate) mod map_retired;

pub(crate) mod garray_retired;
pub(crate) use reovim_base::memory_retired;

pub(crate) mod cmdhist_retired;
pub(crate) mod state_retired;
