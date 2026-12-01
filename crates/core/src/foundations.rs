//! ABI metadata for the foundations migration, generated from the production layouts.
pub use reovim_base::layout;

pub(crate) use reovim_base::hashtab_retired;
pub(crate) mod map_retired;

pub use reovim_base::garray_retired;
pub use reovim_base::memory_retired;

pub(crate) mod cmdhist_retired;
pub(crate) mod state_retired;
