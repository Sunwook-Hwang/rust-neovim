//! Execute native Send work in libuv and complete on the editor thread.

pub use super::backend::libuv::handles::work::queue_work;

pub mod flash;
