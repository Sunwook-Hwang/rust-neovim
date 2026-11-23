//! Binary codecs retain native allocation ownership and exact byte contracts.
pub mod sha256;
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct CodecHost {
    pub allocate: unsafe extern "C" fn(usize) -> *mut c_void,
    pub free: unsafe extern "C" fn(*mut c_void),
}
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const fn decode_table() -> [u8; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 64 {
        table[ALPHABET[i] as usize] = i as u8 + 1;
        i += 1;
    }
    table
}
const DECODE: [u8; 256] = decode_table();

pub extern "C" fn reovim_vim_htobe64(value: u64) -> u64 {
    value.to_be()
}
pub extern "C" fn reovim_vim_htobe32(value: u32) -> u32 {
    value.to_be()
}

/// # Safety
/// Source is readable for `length` bytes. Host allocation sizes follow native limits.
pub unsafe extern "C" fn reovim_base64_encode(
    source: *const u8,
    length: usize,
    host: *const CodecHost,
) -> *mut u8 {
    unsafe {
        debug_assert!(!source.is_null());
        let h = &*host;
        let output_length = length.div_ceil(3) * 4;
        let destination = (h.allocate)(output_length + 1).cast::<u8>();
        let mut read = 0;
        let mut write = 0;
        while read + 7 < length {
            let bits = ptr::read_unaligned(source.add(read).cast::<u64>()).to_be();
            for (offset, shift) in [58, 52, 46, 40, 34, 28, 22, 16].into_iter().enumerate() {
                *destination.add(write + offset) = ALPHABET[((bits >> shift) & 63) as usize];
            }
            read += 6;
            write += 8;
        }
        while read + 3 < length {
            let bits = ptr::read_unaligned(source.add(read).cast::<u32>()).to_be();
            for (offset, shift) in [26, 20, 14, 8].into_iter().enumerate() {
                *destination.add(write + offset) = ALPHABET[((bits >> shift) & 63) as usize];
            }
            read += 3;
            write += 4;
        }
        if read < length {
            let a = *source.add(read);
            *destination.add(write) = ALPHABET[(a >> 2) as usize];
            write += 1;
            if read + 1 < length {
                let b = *source.add(read + 1);
                *destination.add(write) = ALPHABET[(((a & 3) << 4) | (b >> 4)) as usize];
                write += 1;
                if read + 2 < length {
                    let c = *source.add(read + 2);
                    *destination.add(write) = ALPHABET[(((b & 15) << 2) | (c >> 6)) as usize];
                    *destination.add(write + 1) = ALPHABET[(c & 63) as usize];
                    write += 2;
                } else {
                    *destination.add(write) = ALPHABET[((b & 15) << 2) as usize];
                    write += 1;
                }
            } else {
                *destination.add(write) = ALPHABET[((a & 3) << 4) as usize];
                write += 1;
            }
        }
        while write < output_length {
            *destination.add(write) = b'=';
            write += 1;
        }
        *destination.add(output_length) = 0;
        destination
    }
}

/// # Safety
/// Source is readable for `length` bytes, output length is writable, and native
/// allocation/index sizes are representable. Returned storage remains native-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_base64_decode(
    source: *const u8,
    length: usize,
    output_length: *mut usize,
    host: *const CodecHost,
) -> *mut u8 {
    unsafe {
        debug_assert!(!source.is_null() && !output_length.is_null());
        let h = &*host;
        if !length.is_multiple_of(4) {
            *output_length = 0;
            return ptr::null_mut();
        }
        let mut size = (length / 4) * 3;
        if length >= 1 && *source.add(length - 1) == b'=' {
            size -= 1;
        }
        if length >= 2 && *source.add(length - 2) == b'=' {
            size -= 1;
        }
        let destination = (h.allocate)(size).cast::<u8>();
        let mut accumulator = 0u32;
        let mut bits = 0;
        let mut write = 0;
        let mut read = 0;
        let mut leftover = -1i32;
        // Complete alphabet-only quartets need no per-byte bit-count state.
        // Padding/invalid input stays on the scalar path, including the bytes
        // already written before the native free callback observes a failure.
        while length - read >= 4 {
            let quartet = ptr::read_unaligned(source.add(read).cast::<[u8; 4]>());
            let digits = quartet.map(|byte| DECODE[byte as usize]);
            if digits.contains(&0) {
                break;
            }
            let [a, b, c, d] = digits.map(|digit| digit - 1);
            *destination.add(write) = (a << 2) | (b >> 4);
            *destination.add(write + 1) = (b << 4) | (c >> 2);
            *destination.add(write + 2) = (c << 6) | d;
            accumulator = (u32::from(c) << 6) | u32::from(d);
            read += 4;
            write += 3;
        }
        while read < length {
            let byte = *source.add(read);
            let digit = DECODE[byte as usize];
            if digit == 0 {
                if byte == b'=' {
                    leftover = read as i32;
                    break;
                }
                (h.free)(destination.cast());
                *output_length = 0;
                return ptr::null_mut();
            }
            accumulator = ((accumulator << 6) & 0xfff) + u32::from(digit - 1);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                *destination.add(write) = (accumulator >> bits) as u8;
                write += 1;
            }
            read += 1;
        }
        let mut valid = bits <= 4 && accumulator & ((1 << bits) - 1) == 0;
        if valid && leftover > -1 {
            let mut padding = 0;
            while (leftover as usize) < length {
                if *source.add(leftover as usize) != b'=' {
                    valid = false;
                    break;
                }
                padding += 1;
                leftover += 1;
            }
            if padding != bits / 2 {
                valid = false;
            }
        }
        if !valid {
            (h.free)(destination.cast());
            *output_length = 0;
            return ptr::null_mut();
        }
        *output_length = size;
        destination
    }
}

unsafe extern "C" fn codec_xmalloc(size: usize) -> *mut c_void {
    unsafe { crate::allocation::xmalloc(size) }
}

unsafe extern "C" fn codec_xfree(ptr: *mut c_void) {
    unsafe { crate::allocation::xfree(ptr) }
}

#[unsafe(export_name = "reovim_binary_codec_host")]
pub static REOVIM_BINARY_CODEC_HOST: CodecHost = CodecHost {
    allocate: codec_xmalloc,
    free: codec_xfree,
};

/// # Safety
/// Retains Neovim's `base64_encode` C entry point contract.
#[unsafe(export_name = "base64_encode")]
pub unsafe extern "C" fn entry_base64_encode(source: *const u8, length: usize) -> *mut u8 {
    unsafe { reovim_base64_encode(source, length, &REOVIM_BINARY_CODEC_HOST) }
}

/// # Safety
/// Retains Neovim's `base64_decode` C entry point contract.
#[unsafe(export_name = "base64_decode")]
pub unsafe extern "C" fn entry_base64_decode(
    source: *const u8,
    length: usize,
    output_length: *mut usize,
) -> *mut u8 {
    unsafe { reovim_base64_decode(source, length, output_length, &REOVIM_BINARY_CODEC_HOST) }
}

crate::foundations::layout!(
    reovim_foundations_codec_layout,
    CodecHost { allocate, free }
);
