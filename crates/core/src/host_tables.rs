//! Centralized accessors for globally exported Neovim C host tables.
//!
//! Every root table is named by its Rust definition (`crate::` path); nested host
//! tables are resolved via typed pointers inside those root tables.

// Direct root host table pointers.

// Nested host table pointers resolved through existing root tables.
