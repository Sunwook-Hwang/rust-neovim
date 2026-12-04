//! Decoded-block storage shared by refill, encoding conversion and line insertion.
#[derive(Default)]
pub struct Block {
    pub buffer: *mut u8,
    pub cursor: *mut u8,
    pub start: *mut u8,
    pub size: isize,
    pub capacity: i32,
    pub linerest: isize,
    pub carry: [u8; 30],
    pub carry_len: i32,
    pub conv_error: i32,
    pub illegal: i32,
}
