//! Neovim `String` (`ApiString`) ABI slice shared by L0+ crates (`R1a`).

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiString {
    pub data: *mut u8,
    pub size: usize,
}
