//! Pinned SHA-256 state, byte counters and static result lifetime.
use core::{cell::UnsafeCell, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct Context {
    pub total: [u32; 2],
    pub state: [u32; 8],
    pub buffer: [u8; 64],
}
#[repr(C)]
pub struct ShaHost {
    pub hex: *mut u8,
    pub tested: *mut bool,
    pub failures: *mut bool,
}
const INITIAL: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];
const ROUND: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];
const HEX: &[u8; 16] = b"0123456789abcdef";

/// # Safety
/// Context is writable; its buffer need not be initialized until update uses it.
pub unsafe extern "C" fn reovim_sha256_start(context: *mut Context) {
    unsafe {
        ptr::write(ptr::addr_of_mut!((*context).total), [0; 2]);
        ptr::write(ptr::addr_of_mut!((*context).state), INITIAL);
    }
}
/// # Safety
/// State is initialized and data contains a readable 64-byte block. Data may
/// point into the context buffer; raw pointers preserve that native alias contract.
pub unsafe extern "C" fn reovim_sha256_process(context: *mut Context, data: *const u8) {
    unsafe {
        let mut words = [0u32; 64];
        for (i, word) in words[..16].iter_mut().enumerate() {
            *word = ptr::read_unaligned(data.add(i * 4).cast::<u32>()).to_be();
        }
        let state = ptr::read(ptr::addr_of!((*context).state));
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        // Constant round indices let LLVM remove schedule bounds checks and
        // loop control, matching the pinned C compressor's unrolled rounds.
        macro_rules! step {
            ($i:expr) => {{
                let t1 = h
                    .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                    .wrapping_add(g ^ (e & (f ^ g)))
                    .wrapping_add(ROUND[$i])
                    .wrapping_add(words[$i]);
                let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
                    .wrapping_add((a & b) | (c & (a | b)));
                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(t1);
                d = c;
                c = b;
                b = a;
                a = t1.wrapping_add(t2);
            }};
        }
        macro_rules! extend {
            ($i:expr) => {{
                let first = words[$i - 15];
                let last = words[$i - 2];
                words[$i] = (last.rotate_right(17) ^ last.rotate_right(19) ^ (last >> 10))
                    .wrapping_add(words[$i - 7])
                    .wrapping_add(first.rotate_right(7) ^ first.rotate_right(18) ^ (first >> 3))
                    .wrapping_add(words[$i - 16]);
                step!($i);
            }};
        }
        step!(0);
        step!(1);
        step!(2);
        step!(3);
        step!(4);
        step!(5);
        step!(6);
        step!(7);
        step!(8);
        step!(9);
        step!(10);
        step!(11);
        step!(12);
        step!(13);
        step!(14);
        step!(15);
        extend!(16);
        extend!(17);
        extend!(18);
        extend!(19);
        extend!(20);
        extend!(21);
        extend!(22);
        extend!(23);
        extend!(24);
        extend!(25);
        extend!(26);
        extend!(27);
        extend!(28);
        extend!(29);
        extend!(30);
        extend!(31);
        extend!(32);
        extend!(33);
        extend!(34);
        extend!(35);
        extend!(36);
        extend!(37);
        extend!(38);
        extend!(39);
        extend!(40);
        extend!(41);
        extend!(42);
        extend!(43);
        extend!(44);
        extend!(45);
        extend!(46);
        extend!(47);
        extend!(48);
        extend!(49);
        extend!(50);
        extend!(51);
        extend!(52);
        extend!(53);
        extend!(54);
        extend!(55);
        extend!(56);
        extend!(57);
        extend!(58);
        extend!(59);
        extend!(60);
        extend!(61);
        extend!(62);
        extend!(63);
        let output = [a, b, c, d, e, f, g, h];
        for i in 0..8 {
            (*context).state[i] = state[i].wrapping_add(output[i]);
        }
    }
}
/// # Safety
/// Context state and its buffered prefix are initialized; input is readable for
/// length bytes. Native input/context non-overlap for memcpy is preserved.
pub unsafe extern "C" fn reovim_sha256_update(
    context: *mut Context,
    mut input: *const u8,
    mut length: usize,
) {
    unsafe {
        if length == 0 {
            return;
        }
        let mut left = (*context).total[0] as usize & 63;
        (*context).total[0] = (*context).total[0].wrapping_add(length as u32);
        // The C comparison promotes to size_t; keep it for updates larger than u32.
        if ((*context).total[0] as usize) < length {
            (*context).total[1] = (*context).total[1].wrapping_add(1);
        }
        let fill = 64 - left;
        if left != 0 && length >= fill {
            let buffer = ptr::addr_of_mut!((*context).buffer).cast::<u8>();
            ptr::copy_nonoverlapping(input, buffer.add(left), fill);
            reovim_sha256_process(context, buffer);
            length -= fill;
            input = input.add(fill);
            left = 0;
        }
        while length >= 64 {
            reovim_sha256_process(context, input);
            length -= 64;
            input = input.add(64);
        }
        if length != 0 {
            ptr::copy_nonoverlapping(
                input,
                ptr::addr_of_mut!((*context).buffer).cast::<u8>().add(left),
                length,
            );
        }
    }
}
/// # Safety
/// Context is initialized by start/update, and digest is writable for 32 bytes.
pub unsafe extern "C" fn reovim_sha256_finish(context: *mut Context, digest: *mut u8) {
    unsafe {
        let high = ((*context).total[0] >> 29) | ((*context).total[1] << 3);
        let low = (*context).total[0] << 3;
        let mut length = [0u8; 8];
        length[..4].copy_from_slice(&high.to_be_bytes());
        length[4..].copy_from_slice(&low.to_be_bytes());
        let last = (*context).total[0] as usize & 63;
        let count = if last < 56 { 56 - last } else { 120 - last };
        let mut padding = [0u8; 64];
        padding[0] = 128;
        reovim_sha256_update(context, padding.as_ptr(), count);
        reovim_sha256_update(context, length.as_ptr(), 8);
        for i in 0..8 {
            ptr::copy_nonoverlapping(
                (*context).state[i].to_be_bytes().as_ptr(),
                digest.add(i * 4),
                4,
            );
        }
    }
}
unsafe fn write_hex(bytes: *const u8, output: *mut u8) {
    unsafe {
        for i in 0..32 {
            let byte = *bytes.add(i);
            *output.add(i * 2) = HEX[(byte >> 4) as usize];
            *output.add(i * 2 + 1) = HEX[(byte & 15) as usize];
        }
        *output.add(64) = 0;
    }
}
/// # Safety
/// Buffer and optional salt are readable for their lengths, host state is live
/// and exclusively accessed on the native main thread. Return uses native static storage.
pub unsafe extern "C" fn reovim_sha256_bytes(
    buffer: *const u8,
    length: usize,
    salt: *const u8,
    salt_length: usize,
    host: *const ShaHost,
) -> *const u8 {
    unsafe {
        reovim_sha256_self_test(host);
        let mut context = MaybeUninit::<Context>::uninit();
        let context = context.as_mut_ptr();
        reovim_sha256_start(context);
        reovim_sha256_update(context, buffer, length);
        if !salt.is_null() {
            reovim_sha256_update(context, salt, salt_length);
        }
        let mut digest = [0u8; 32];
        reovim_sha256_finish(context, digest.as_mut_ptr());
        write_hex(digest.as_ptr(), (*host).hex);
        (*host).hex
    }
}
/// # Safety
/// Host flags/result buffer are writable and match native single-thread ownership.
pub unsafe extern "C" fn reovim_sha256_self_test(host: *const ShaHost) -> bool {
    unsafe {
        let h = &*host;
        if *h.tested {
            return !*h.failures;
        }
        *h.tested = true;
        let messages: [&[u8]; 2] = [
            b"abc",
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
        ];
        let vectors: [&[u8; 64]; 3] = [
            b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            b"248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            b"cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
        ];
        let mut output = [0u8; 65];
        for i in 0..3 {
            if i < 2 {
                let hex = reovim_sha256_bytes(
                    messages[i].as_ptr(),
                    messages[i].len(),
                    ptr::null(),
                    0,
                    host,
                );
                ptr::copy_nonoverlapping(hex, output.as_mut_ptr(), 65);
            } else {
                let mut context = MaybeUninit::<Context>::uninit();
                let context = context.as_mut_ptr();
                reovim_sha256_start(context);
                let input = [b'a'; 1000];
                for _ in 0..1000 {
                    reovim_sha256_update(context, input.as_ptr(), 1000);
                }
                let mut digest = [0u8; 32];
                reovim_sha256_finish(context, digest.as_mut_ptr());
                write_hex(digest.as_ptr(), output.as_mut_ptr());
            }
            if output[..64] != vectors[i][..] {
                *h.failures = true;
                output[64] = 0;
            }
        }
        !*h.failures
    }
}

struct ShaStorage {
    hex: UnsafeCell<[u8; 65]>,
    tested: UnsafeCell<bool>,
    failures: UnsafeCell<bool>,
}
unsafe impl Sync for ShaStorage {}

static SHA_STORAGE: ShaStorage = ShaStorage {
    hex: UnsafeCell::new([0; 65]),
    tested: UnsafeCell::new(false),
    failures: UnsafeCell::new(false),
};

#[repr(transparent)]
pub struct SyncShaHost(pub ShaHost);
unsafe impl Sync for SyncShaHost {}

#[unsafe(export_name = "reovim_sha_host")]
pub static REOVIM_SHA_HOST: SyncShaHost = SyncShaHost(ShaHost {
    hex: SHA_STORAGE.hex.get().cast(),
    tested: SHA_STORAGE.tested.get(),
    failures: SHA_STORAGE.failures.get(),
});

/// # Safety
/// Retains Neovim's `sha256_start` C entry point contract.
#[unsafe(export_name = "sha256_start")]
pub unsafe extern "C" fn entry_sha256_start(context: *mut Context) {
    unsafe { reovim_sha256_start(context) }
}

/// # Safety
/// Retains Neovim's `sha256_update` C entry point contract.
#[unsafe(export_name = "sha256_update")]
pub unsafe extern "C" fn entry_sha256_update(
    context: *mut Context,
    input: *const u8,
    length: usize,
) {
    unsafe { reovim_sha256_update(context, input, length) }
}

/// # Safety
/// Retains Neovim's `sha256_finish` C entry point contract.
#[unsafe(export_name = "sha256_finish")]
pub unsafe extern "C" fn entry_sha256_finish(context: *mut Context, digest: *mut u8) {
    unsafe { reovim_sha256_finish(context, digest) }
}

/// # Safety
/// Retains Neovim's `sha256_bytes` C entry point contract.
#[unsafe(export_name = "sha256_bytes")]
pub unsafe extern "C" fn entry_sha256_bytes(
    buffer: *const u8,
    length: usize,
    salt: *const u8,
    salt_length: usize,
) -> *const u8 {
    unsafe { reovim_sha256_bytes(buffer, length, salt, salt_length, &REOVIM_SHA_HOST.0) }
}

/// # Safety
/// Retains Neovim's `sha256_self_test` C entry point contract.
#[unsafe(export_name = "sha256_self_test")]
pub unsafe extern "C" fn entry_sha256_self_test() -> bool {
    unsafe { reovim_sha256_self_test(&REOVIM_SHA_HOST.0) }
}

crate::foundations::layout!(
    reovim_foundations_codec_sha256_layout,
    Context {
        total,
        state,
        buffer
    },
    ShaHost {
        hex,
        tested,
        failures
    }
);
