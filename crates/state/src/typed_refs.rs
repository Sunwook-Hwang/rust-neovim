//! Re-exports of typed editor handles (`BufferRef`, `WindowRef`, `TabpageRef`, `FieldOffset`,
//! `buf`, `win`, `tab`, list iterators) now owned by `reovim_base::typed_refs` so lower-layer
//! crates such as `reovim-storage` can use them without creating a crate-DAG cycle.
pub use reovim_base::typed_refs::*;
