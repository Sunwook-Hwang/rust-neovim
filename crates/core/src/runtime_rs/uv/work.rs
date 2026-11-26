//! Execute native Send work in libuv and complete on the editor thread.

pub(crate) use super::backend::libuv::handles::work::queue_work;

pub(crate) mod flash;
