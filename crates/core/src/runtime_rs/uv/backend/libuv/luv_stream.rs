//! The buffer of a libuv stream operation.

pub const EOF: isize = super::UV_EOF as isize;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Buffer {
    #[cfg(windows)]
    len: u32,
    pub base: *mut u8,
    #[cfg(not(windows))]
    len: usize,
}

impl Buffer {
    pub fn new(base: *mut u8, len: usize) -> Self {
        Self {
            base,
            #[cfg(windows)]
            len: len as u32,
            #[cfg(not(windows))]
            len,
        }
    }

    pub const fn size(&self) -> usize {
        #[cfg(windows)]
        let size = self.len as usize;
        #[cfg(not(windows))]
        let size = self.len;
        size
    }
}

#[cfg(test)]
mod tests {
    use super::Buffer;
    use core::ptr;

    #[test]
    fn buffer_new_records_base_and_len() {
        let empty = Buffer::new(ptr::null_mut(), 0);
        assert!(empty.base.is_null());
        assert_eq!(empty.len, 0);

        let mut byte = 42u8;
        let ptr = ptr::from_mut(&mut byte);
        let filled = Buffer::new(ptr, 1);
        assert_eq!(filled.base, ptr);
        assert_eq!(filled.len, 1);
    }
}
