//! Neovim `String` (`ApiString`) ABI slice shared by L0+ crates (`R1a`).

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiString {
    pub data: *mut u8,
    pub size: usize,
}

/// The empty string.
impl Default for ApiString {
    fn default() -> Self {
        Self {
            data: core::ptr::null_mut(),
            size: 0,
        }
    }
}
