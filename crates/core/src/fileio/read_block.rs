//! Decoded-block storage shared by refill, encoding conversion and line insertion.
#[derive(Default)]
pub(super) struct Block {
    pub(super) buffer: *mut u8,
    pub(super) cursor: *mut u8,
    pub(super) start: *mut u8,
    pub(super) size: isize,
    pub(super) capacity: i32,
    pub(super) linerest: isize,
    pub(super) carry: [u8; 30],
    pub(super) carry_len: i32,
    pub(super) conv_error: i32,
    pub(super) illegal: i32,
}
