//! Retired `keycodes.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_key_host` live here.
#![allow(non_upper_case_globals)]
use super::*;

use crate::upcalls::{reovim_upcall_l0_get_var_value as get_var_value, vim_isprintc};

unsafe extern "C" fn utf_composinglike(p1: *const u8, p2: *const u8, state: *mut i32) -> bool {
    // SAFETY: link-time upcall into `reovim-core` `utf_composinglike`.
    unsafe { crate::upcalls::reovim_upcall_l0_utf_composinglike(p1, p2, state) }
}
#[inline]
unsafe extern "C" fn xmalloc(size: usize) -> *mut c_void {
    // SAFETY: caller upholds Neovim `xmalloc` contract.
    unsafe { crate::allocation::xmalloc(size) }
}
#[inline]
unsafe extern "C" fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: caller upholds Neovim `xrealloc` contract.
    unsafe { crate::allocation::xrealloc(ptr, size) }
}

#[inline]
unsafe extern "C" fn transchar(c: i32) -> *const u8 {
    // SAFETY: link-time upcall into `reovim-core` `transchar`.
    unsafe { crate::upcalls::reovim_upcall_l0_transchar(c) }
}

// SAFETY: `Name` and `KeyHost` hold immutable static table pointers and function pointers.
unsafe impl Sync for Name {}
unsafe impl Sync for KeyHost {}

static MOD_MASK_TABLE: [Modifier; 10] = [
    Modifier {
        mask: 8,
        flag: 8,
        name: b'M',
    },
    Modifier {
        mask: 16,
        flag: 16,
        name: b'T',
    },
    Modifier {
        mask: 4,
        flag: 4,
        name: b'C',
    },
    Modifier {
        mask: 2,
        flag: 2,
        name: b'S',
    },
    Modifier {
        mask: 96,
        flag: 32,
        name: b'2',
    },
    Modifier {
        mask: 96,
        flag: 64,
        name: b'3',
    },
    Modifier {
        mask: 96,
        flag: 96,
        name: b'4',
    },
    Modifier {
        mask: 128,
        flag: 128,
        name: b'D',
    },
    Modifier {
        mask: 8,
        flag: 8,
        name: b'A',
    },
    Modifier {
        mask: 0,
        flag: 0,
        name: 0,
    },
];

pub static MODIFIER_KEYS: [u8; 376] = [
    2, 38, 57, 64, 49, 2, 38, 48, 64, 50, 2, 42, 49, 64, 52, 2, 42, 50, 64, 53, 2, 42, 51, 64, 54,
    2, 42, 52, 107, 68, 2, 42, 53, 107, 76, 2, 42, 55, 64, 55, 4, 253, 88, 64, 55, 2, 42, 57, 64,
    57, 2, 42, 48, 64, 48, 2, 35, 49, 37, 49, 2, 35, 50, 107, 104, 4, 253, 87, 107, 104, 2, 35, 51,
    107, 73, 2, 35, 52, 107, 108, 4, 253, 85, 107, 108, 2, 37, 97, 37, 51, 2, 37, 98, 37, 52, 2,
    37, 99, 37, 53, 2, 37, 100, 37, 55, 2, 37, 101, 37, 56, 2, 37, 102, 37, 57, 2, 37, 103, 37, 48,
    2, 37, 104, 38, 51, 2, 37, 105, 107, 114, 4, 253, 86, 107, 114, 2, 37, 106, 38, 53, 2, 33, 49,
    38, 54, 2, 33, 50, 38, 55, 2, 33, 51, 38, 56, 2, 253, 4, 107, 117, 2, 253, 5, 107, 100, 2, 253,
    71, 253, 57, 2, 253, 72, 253, 58, 2, 253, 73, 253, 59, 2, 253, 74, 253, 60, 2, 253, 6, 107, 49,
    2, 253, 7, 107, 50, 2, 253, 8, 107, 51, 2, 253, 9, 107, 52, 2, 253, 10, 107, 53, 2, 253, 11,
    107, 54, 2, 253, 12, 107, 55, 2, 253, 13, 107, 56, 2, 253, 14, 107, 57, 2, 253, 15, 107, 59, 2,
    253, 16, 70, 49, 2, 253, 17, 70, 50, 2, 253, 18, 70, 51, 2, 253, 19, 70, 52, 2, 253, 20, 70,
    53, 2, 253, 21, 70, 54, 2, 253, 22, 70, 55, 2, 253, 23, 70, 56, 2, 253, 24, 70, 57, 2, 253, 25,
    70, 65, 2, 253, 26, 70, 66, 2, 253, 27, 70, 67, 2, 253, 28, 70, 68, 2, 253, 29, 70, 69, 2, 253,
    30, 70, 70, 2, 253, 31, 70, 71, 2, 253, 32, 70, 72, 2, 253, 33, 70, 73, 2, 253, 34, 70, 74, 2,
    253, 35, 70, 75, 2, 253, 36, 70, 76, 2, 253, 37, 70, 77, 2, 253, 38, 70, 78, 2, 253, 39, 70,
    79, 2, 253, 40, 70, 80, 2, 253, 41, 70, 81, 2, 253, 42, 70, 82, 2, 107, 66, 253, 54, 0,
];

static KEY_NAMES: [Name; 187] = [
    Name {
        key: -17227,
        alt: false,
        data: c"k0".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -12651,
        alt: false,
        data: c"F1".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -17483,
        alt: false,
        data: c"k1".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -12907,
        alt: false,
        data: c"F2".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -17739,
        alt: false,
        data: c"k2".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -13163,
        alt: false,
        data: c"F3".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -17995,
        alt: false,
        data: c"k3".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -13419,
        alt: false,
        data: c"F4".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -18251,
        alt: false,
        data: c"k4".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -13675,
        alt: false,
        data: c"F5".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -18507,
        alt: false,
        data: c"k5".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -13931,
        alt: false,
        data: c"F6".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -18763,
        alt: false,
        data: c"k6".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -14187,
        alt: false,
        data: c"F7".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -19019,
        alt: false,
        data: c"k7".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -14443,
        alt: false,
        data: c"F8".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -19275,
        alt: false,
        data: c"k8".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -14699,
        alt: false,
        data: c"F9".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -19531,
        alt: false,
        data: c"k9".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: 10,
        alt: true,
        data: c"LF".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: 10,
        alt: false,
        data: c"NL".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -30059,
        alt: false,
        data: c"Up".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: 13,
        alt: false,
        data: c"CR".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -25195,
        alt: false,
        data: c"BS".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: 60,
        alt: false,
        data: c"lt".as_ptr().cast(),
        len: 2,
    },
    Name {
        key: -15211,
        alt: false,
        data: c"F10".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -16710,
        alt: false,
        data: c"F20".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -19270,
        alt: false,
        data: c"F30".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -21830,
        alt: false,
        data: c"F40".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -25926,
        alt: false,
        data: c"F50".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -28486,
        alt: false,
        data: c"F60".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -20477,
        alt: true,
        data: c"KP0".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -12614,
        alt: false,
        data: c"F11".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -16966,
        alt: false,
        data: c"F21".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -19526,
        alt: false,
        data: c"F31".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -22086,
        alt: false,
        data: c"F41".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -26182,
        alt: false,
        data: c"F51".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -28742,
        alt: false,
        data: c"F61".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -13387,
        alt: true,
        data: c"KP1".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -14845,
        alt: false,
        data: c"xF1".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -12870,
        alt: false,
        data: c"F12".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -17222,
        alt: false,
        data: c"F22".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -19782,
        alt: false,
        data: c"F32".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -22342,
        alt: false,
        data: c"F42".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -26438,
        alt: false,
        data: c"F52".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -28998,
        alt: false,
        data: c"F62".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -25675,
        alt: true,
        data: c"KP2".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -15101,
        alt: false,
        data: c"xF2".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -13126,
        alt: false,
        data: c"F13".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -17478,
        alt: false,
        data: c"F23".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -20038,
        alt: false,
        data: c"F33".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -22598,
        alt: false,
        data: c"F43".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -26694,
        alt: false,
        data: c"F53".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -29254,
        alt: false,
        data: c"F63".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -13643,
        alt: true,
        data: c"KP3".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -15357,
        alt: false,
        data: c"xF3".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -13382,
        alt: false,
        data: c"F14".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -17734,
        alt: false,
        data: c"F24".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -20294,
        alt: false,
        data: c"F34".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -22854,
        alt: false,
        data: c"F44".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -26950,
        alt: false,
        data: c"F54".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -27723,
        alt: true,
        data: c"KP4".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -15613,
        alt: false,
        data: c"xF4".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -13638,
        alt: false,
        data: c"F15".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -17990,
        alt: false,
        data: c"F25".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -20550,
        alt: false,
        data: c"F35".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -23110,
        alt: false,
        data: c"F45".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -27206,
        alt: false,
        data: c"F55".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -12875,
        alt: true,
        data: c"KP5".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -13894,
        alt: false,
        data: c"F16".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -18246,
        alt: false,
        data: c"F26".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -20806,
        alt: false,
        data: c"F36".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -24902,
        alt: false,
        data: c"F46".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -27462,
        alt: false,
        data: c"F56".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -29259,
        alt: true,
        data: c"KP6".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -14150,
        alt: false,
        data: c"F17".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -18502,
        alt: false,
        data: c"F27".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -21062,
        alt: false,
        data: c"F37".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -25158,
        alt: false,
        data: c"F47".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -27718,
        alt: false,
        data: c"F57".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -12619,
        alt: true,
        data: c"KP7".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -14406,
        alt: false,
        data: c"F18".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -18758,
        alt: false,
        data: c"F28".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -21318,
        alt: false,
        data: c"F38".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -25414,
        alt: false,
        data: c"F48".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -27974,
        alt: false,
        data: c"F58".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -30027,
        alt: true,
        data: c"KP8".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -14662,
        alt: false,
        data: c"F19".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -19014,
        alt: false,
        data: c"F29".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -21574,
        alt: false,
        data: c"F39".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -25670,
        alt: false,
        data: c"F49".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -28230,
        alt: false,
        data: c"F59".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -13131,
        alt: true,
        data: c"KP9".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: 9,
        alt: false,
        data: c"Tab".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -14077,
        alt: false,
        data: c"Tab".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: 27,
        alt: false,
        data: c"Esc".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -26877,
        alt: false,
        data: c"Cmd".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -14144,
        alt: false,
        data: c"End".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: 155,
        alt: false,
        data: c"CSI".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -17515,
        alt: false,
        data: c"Del".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -22783,
        alt: false,
        data: c"Nul".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -30027,
        alt: false,
        data: c"kUp".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -16893,
        alt: false,
        data: c"xUp".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: 124,
        alt: false,
        data: c"Bar".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -21245,
        alt: false,
        data: c"SNR".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -18795,
        alt: true,
        data: c"Ins".as_ptr().cast(),
        len: 3,
    },
    Name {
        key: -25707,
        alt: false,
        data: c"Down".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -24573,
        alt: false,
        data: c"Drop".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -12352,
        alt: false,
        data: c"Find".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -12581,
        alt: false,
        data: c"Help".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -26731,
        alt: false,
        data: c"Home".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -20733,
        alt: false,
        data: c"kDel".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -13387,
        alt: false,
        data: c"kEnd".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -27755,
        alt: false,
        data: c"Left".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -21501,
        alt: false,
        data: c"Plug".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -14374,
        alt: false,
        data: c"Undo".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -15869,
        alt: false,
        data: c"xEnd".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -16125,
        alt: false,
        data: c"zEnd".as_ptr().cast(),
        len: 4,
    },
    Name {
        key: -25675,
        alt: false,
        data: c"kDown".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -17149,
        alt: false,
        data: c"xDown".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -12619,
        alt: false,
        data: c"kHome".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -16381,
        alt: false,
        data: c"xHome".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -16637,
        alt: false,
        data: c"zHome".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -29291,
        alt: false,
        data: c"Right".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -27723,
        alt: false,
        data: c"kLeft".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -17405,
        alt: false,
        data: c"xLeft".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: 13,
        alt: true,
        data: c"Enter".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -22779,
        alt: false,
        data: c"Mouse".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -14411,
        alt: true,
        data: c"KPDiv".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: -13899,
        alt: false,
        data: c"kPlus".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: 32,
        alt: false,
        data: c"Space".as_ptr().cast(),
        len: 5,
    },
    Name {
        key: 27,
        alt: true,
        data: c"Escape".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -23293,
        alt: false,
        data: c"X1Drag".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -24061,
        alt: false,
        data: c"X2Drag".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -20587,
        alt: false,
        data: c"PageUp".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -14155,
        alt: false,
        data: c"kMinus".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -29259,
        alt: false,
        data: c"kRight".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -17661,
        alt: false,
        data: c"xRight".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: 92,
        alt: false,
        data: c"Bslash".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -17515,
        alt: true,
        data: c"Delete".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -13866,
        alt: false,
        data: c"Select".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -14667,
        alt: true,
        data: c"KPMult".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -13821,
        alt: false,
        data: c"Ignore".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -16715,
        alt: false,
        data: c"kEnter".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -19787,
        alt: false,
        data: c"kComma".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -16971,
        alt: false,
        data: c"kPoint".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -13899,
        alt: true,
        data: c"KPPlus".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -20043,
        alt: false,
        data: c"kEqual".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -18795,
        alt: false,
        data: c"Insert".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: 13,
        alt: true,
        data: c"Return".as_ptr().cast(),
        len: 6,
    },
    Name {
        key: -13131,
        alt: false,
        data: c"kPageUp".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -19787,
        alt: true,
        data: c"KPComma".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -16715,
        alt: true,
        data: c"KPEnter".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -14411,
        alt: false,
        data: c"kDivide".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -14155,
        alt: true,
        data: c"KPMinus".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -23037,
        alt: false,
        data: c"X1Mouse".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -23805,
        alt: false,
        data: c"X2Mouse".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -20477,
        alt: false,
        data: c"kInsert".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -12875,
        alt: false,
        data: c"kOrigin".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -19709,
        alt: true,
        data: c"MouseUp".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: 10,
        alt: true,
        data: c"NewLine".as_ptr().cast(),
        len: 7,
    },
    Name {
        key: -20043,
        alt: true,
        data: c"KPEquals".as_ptr().cast(),
        len: 8,
    },
    Name {
        key: -11773,
        alt: false,
        data: c"LeftDrag".as_ptr().cast(),
        len: 8,
    },
    Name {
        key: -20075,
        alt: false,
        data: c"PageDown".as_ptr().cast(),
        len: 8,
    },
    Name {
        key: 10,
        alt: true,
        data: c"LineFeed".as_ptr().cast(),
        len: 8,
    },
    Name {
        key: -20733,
        alt: true,
        data: c"KPPeriod".as_ptr().cast(),
        len: 8,
    },
    Name {
        key: -25195,
        alt: true,
        data: c"BackSpace".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -14667,
        alt: false,
        data: c"kMultiply".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -13643,
        alt: false,
        data: c"kPageDown".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -11517,
        alt: false,
        data: c"LeftMouse".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -19453,
        alt: true,
        data: c"MouseDown".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -25853,
        alt: false,
        data: c"MouseMove".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -13309,
        alt: false,
        data: c"RightDrag".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -23549,
        alt: false,
        data: c"X1Release".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -24317,
        alt: false,
        data: c"X2Release".as_ptr().cast(),
        len: 9,
    },
    Name {
        key: -12541,
        alt: false,
        data: c"MiddleDrag".as_ptr().cast(),
        len: 10,
    },
    Name {
        key: -13053,
        alt: false,
        data: c"RightMouse".as_ptr().cast(),
        len: 10,
    },
    Name {
        key: -12285,
        alt: false,
        data: c"MiddleMouse".as_ptr().cast(),
        len: 11,
    },
    Name {
        key: -17917,
        alt: false,
        data: c"LeftMouseNM".as_ptr().cast(),
        len: 11,
    },
    Name {
        key: -12029,
        alt: false,
        data: c"LeftRelease".as_ptr().cast(),
        len: 11,
    },
    Name {
        key: -13565,
        alt: false,
        data: c"RightRelease".as_ptr().cast(),
        len: 12,
    },
    Name {
        key: -18173,
        alt: false,
        data: c"LeftReleaseNM".as_ptr().cast(),
        len: 13,
    },
    Name {
        key: -12797,
        alt: false,
        data: c"MiddleRelease".as_ptr().cast(),
        len: 13,
    },
    Name {
        key: -19453,
        alt: false,
        data: c"ScrollWheelUp".as_ptr().cast(),
        len: 13,
    },
    Name {
        key: -19709,
        alt: false,
        data: c"ScrollWheelDown".as_ptr().cast(),
        len: 15,
    },
    Name {
        key: -20221,
        alt: false,
        data: c"ScrollWheelLeft".as_ptr().cast(),
        len: 15,
    },
    Name {
        key: -19965,
        alt: false,
        data: c"ScrollWheelRight".as_ptr().cast(),
        len: 16,
    },
];

static MICE: [Mouse; 18] = [
    Mouse {
        code: 44,
        button: 0,
        click: true,
        drag: false,
    },
    Mouse {
        code: 45,
        button: 0,
        click: false,
        drag: true,
    },
    Mouse {
        code: 46,
        button: 0,
        click: false,
        drag: false,
    },
    Mouse {
        code: 47,
        button: 1,
        click: true,
        drag: false,
    },
    Mouse {
        code: 48,
        button: 1,
        click: false,
        drag: true,
    },
    Mouse {
        code: 49,
        button: 1,
        click: false,
        drag: false,
    },
    Mouse {
        code: 50,
        button: 2,
        click: true,
        drag: false,
    },
    Mouse {
        code: 51,
        button: 2,
        click: false,
        drag: true,
    },
    Mouse {
        code: 52,
        button: 2,
        click: false,
        drag: false,
    },
    Mouse {
        code: 89,
        button: 768,
        click: true,
        drag: false,
    },
    Mouse {
        code: 90,
        button: 768,
        click: false,
        drag: true,
    },
    Mouse {
        code: 91,
        button: 768,
        click: false,
        drag: false,
    },
    Mouse {
        code: 92,
        button: 1024,
        click: true,
        drag: false,
    },
    Mouse {
        code: 93,
        button: 1024,
        click: false,
        drag: true,
    },
    Mouse {
        code: 94,
        button: 1024,
        click: false,
        drag: false,
    },
    Mouse {
        code: 100,
        button: 3,
        click: false,
        drag: true,
    },
    Mouse {
        code: 53,
        button: 3,
        click: false,
        drag: false,
    },
    Mouse {
        code: 0,
        button: 0,
        click: false,
        drag: false,
    },
];

static XKEYS: [[i32; 2]; 16] = [
    [-16893, -30059],
    [-17149, -25707],
    [-17405, -27755],
    [-17661, -29291],
    [-16381, -26731],
    [-16637, -26731],
    [-15869, -14144],
    [-16125, -14144],
    [-14845, -12651],
    [-15101, -12907],
    [-15357, -13163],
    [-15613, -13419],
    [-18429, -1789],
    [-18685, -2045],
    [-18941, -2301],
    [-19197, -2557],
];

static KEYS: [i32; 6] = [-17003, -22783, -25195, -17515, -20733, 82];

thread_local! {
    static KEY_OUTPUT: core::cell::UnsafeCell<[u8; 33]> =
        const { core::cell::UnsafeCell::new([0; 33]) };
}

unsafe extern "C" fn key_hash(name: *const u8, len: usize) -> i32 {
    if name.is_null() || !(2..=16).contains(&len) {
        return -1;
    }
    let input = unsafe { core::slice::from_raw_parts(name, len) };
    for (i, entry) in KEY_NAMES.iter().enumerate() {
        if entry.len == len {
            let candidate = unsafe { core::slice::from_raw_parts(entry.data, entry.len) };
            if input.eq_ignore_ascii_case(candidate) {
                return i as i32;
            }
        }
    }
    -1
}

unsafe extern "C" fn key_message(message: *const u8) {
    // SAFETY: `message` is a NUL-terminated static error string; `emsg` is an exported C symbol.
    unsafe {
        crate::upcalls::emsg(message);
    }
}

#[unsafe(no_mangle)]
pub static reovim_key_host: KeyHost = KeyHost(0);

impl KeyHost {
    #[inline(always)]
    pub(crate) fn modifiers_slice(&self) -> &'static [Modifier] {
        &MOD_MASK_TABLE
    }
    #[inline(always)]
    pub(crate) fn modifier_keys_slice(&self) -> &'static [u8] {
        &MODIFIER_KEYS
    }
    #[inline(always)]
    pub(crate) fn names_slice(&self) -> &'static [Name] {
        &KEY_NAMES
    }
    #[inline(always)]
    pub(crate) fn mice_slice(&self) -> &'static [Mouse] {
        &MICE
    }
    #[inline(always)]
    pub(crate) fn xkeys_slice(&self) -> &'static [[i32; 2]] {
        &XKEYS
    }
    #[inline(always)]
    pub(crate) fn keys_slice(&self) -> &'static [i32] {
        &KEYS
    }
    #[inline(always)]
    pub(crate) fn modifiers(&self) -> *const Modifier {
        MOD_MASK_TABLE.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn modifier_keys(&self) -> *const u8 {
        MODIFIER_KEYS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn names(&self) -> *const Name {
        KEY_NAMES.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn output(&self) -> *mut u8 {
        KEY_OUTPUT.with(|buf| buf.get().cast())
    }
    #[inline(always)]
    pub(crate) unsafe fn hash(&self, s: *const u8, len: usize) -> i32 {
        unsafe { key_hash(s, len) }
    }
    #[inline(always)]
    pub(crate) unsafe fn print(&self, c: i32) -> bool {
        unsafe { vim_isprintc(c) }
    }
    #[inline(always)]
    pub(crate) unsafe fn transchar(&self, c: i32) -> *const u8 {
        unsafe { transchar(c) }
    }
    #[inline(always)]
    pub(crate) fn compose_fn(
        &self,
    ) -> unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool {
        utf_composinglike
    }
    #[inline(always)]
    pub(crate) unsafe fn malloc(&self, size: usize) -> *mut c_void {
        unsafe { xmalloc(size) }
    }
    #[inline(always)]
    pub(crate) unsafe fn realloc(&self, ptr: *mut c_void, size: usize) -> *mut c_void {
        unsafe { xrealloc(ptr, size) }
    }
    #[inline(always)]
    pub(crate) unsafe fn variable(&self, name: *const u8) -> *mut u8 {
        unsafe { get_var_value(name) }
    }
    #[inline(always)]
    pub(crate) fn sid(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::current_sctx).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) unsafe fn message(&self, msg: *const u8) {
        unsafe { key_message(msg) }
    }
}

const HOST: *const KeyHost = &raw const reovim_key_host;

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `keycodes.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $body }
        }
    };
}

entry!("name_to_mod_mask", entry_name_to_mod_mask, (c: i32) -> i32,
    reovim_name_to_mod_mask(c, HOST));
entry!("simplify_key", entry_simplify_key, (key: i32, modifiers: *mut i32) -> i32,
    reovim_simplify_key(key, modifiers, HOST));
entry!("handle_x_keys", entry_handle_x_keys, (key: i32) -> i32,
    reovim_handle_x_keys(key, HOST));
entry!("get_special_key_name", entry_get_special_key_name, (c: i32, modifiers: i32) -> *mut u8,
    reovim_get_special_key_name(c, modifiers, HOST));
entry!("trans_special", entry_trans_special,
    (srcp: *mut *const u8, src_len: usize, dst: *mut u8, flags: i32, escape_ks: bool, did_simplify: *mut bool) -> u32,
    reovim_trans_special(srcp, src_len, dst, flags, escape_ks, did_simplify, HOST));
entry!("special_to_buf", entry_special_to_buf,
    (key: i32, modifiers: i32, escape_ks: bool, dst: *mut u8) -> u32,
    reovim_special_to_buf(key, modifiers, escape_ks, dst, HOST));
entry!("find_special_key", entry_find_special_key,
    (srcp: *mut *const u8, src_len: usize, modp: *mut i32, flags: i32, did_simplify: *mut bool) -> i32,
    reovim_find_special_key(srcp, src_len, modp, flags, did_simplify, HOST));
entry!("find_special_key_in_table", entry_find_special_key_in_table, (c: i32) -> i32,
    reovim_find_special_key_in_table(c, HOST));
entry!("get_special_key_code", entry_get_special_key_code, (name: *const u8) -> i32,
    reovim_get_special_key_code(name, HOST));
entry!("get_mouse_button", entry_get_mouse_button,
    (code: i32, is_click: *mut bool, is_drag: *mut bool) -> i32,
    reovim_get_mouse_button(code, is_click, is_drag, HOST));
entry!("replace_termcodes", entry_replace_termcodes,
    (from: *const u8, from_len: usize, bufp: *mut *mut u8, sid_arg: i32, flags: i32, did_simplify: *mut bool, cpo_val: *const u8) -> *mut u8,
    reovim_replace_termcodes(from, from_len, bufp, sid_arg, flags, did_simplify, cpo_val, HOST));
entry!("add_char2buf", entry_add_char2buf, (c: i32, s: *mut u8) -> *mut u8,
    text_unicode::reovim_text_add_keychar(c, s, 128, 254, 88));
unsafe extern "C" fn alloc_u8(size: usize) -> *mut u8 {
    unsafe { xmalloc(size).cast() }
}

entry!("vim_strsave_escape_ks", entry_vim_strsave_escape_ks, (p: *mut u8) -> *mut u8,
    text_unicode::reovim_text_escape_keys(p, 128, 254, 88, alloc_u8));
entry!("vim_unescape_ks", entry_vim_unescape_ks, (p: *mut u8) -> (),
    text_unicode::reovim_text_unescape_keys(p, 128, 254, 88));
