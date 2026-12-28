//! Retired `keycodes.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_key_host` live here.
#![allow(non_upper_case_globals)]
use super::*;

use crate::cstr_arg::CStrArg;
use crate::heap_text::HeapText;
use crate::upcalls::{reovim_upcall_l4e_v_get_var_value as get_var_value, vim_isprintc};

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
        name: b"k0",
    },
    Name {
        key: -12651,
        alt: false,
        name: b"F1",
    },
    Name {
        key: -17483,
        alt: false,
        name: b"k1",
    },
    Name {
        key: -12907,
        alt: false,
        name: b"F2",
    },
    Name {
        key: -17739,
        alt: false,
        name: b"k2",
    },
    Name {
        key: -13163,
        alt: false,
        name: b"F3",
    },
    Name {
        key: -17995,
        alt: false,
        name: b"k3",
    },
    Name {
        key: -13419,
        alt: false,
        name: b"F4",
    },
    Name {
        key: -18251,
        alt: false,
        name: b"k4",
    },
    Name {
        key: -13675,
        alt: false,
        name: b"F5",
    },
    Name {
        key: -18507,
        alt: false,
        name: b"k5",
    },
    Name {
        key: -13931,
        alt: false,
        name: b"F6",
    },
    Name {
        key: -18763,
        alt: false,
        name: b"k6",
    },
    Name {
        key: -14187,
        alt: false,
        name: b"F7",
    },
    Name {
        key: -19019,
        alt: false,
        name: b"k7",
    },
    Name {
        key: -14443,
        alt: false,
        name: b"F8",
    },
    Name {
        key: -19275,
        alt: false,
        name: b"k8",
    },
    Name {
        key: -14699,
        alt: false,
        name: b"F9",
    },
    Name {
        key: -19531,
        alt: false,
        name: b"k9",
    },
    Name {
        key: 10,
        alt: true,
        name: b"LF",
    },
    Name {
        key: 10,
        alt: false,
        name: b"NL",
    },
    Name {
        key: -30059,
        alt: false,
        name: b"Up",
    },
    Name {
        key: 13,
        alt: false,
        name: b"CR",
    },
    Name {
        key: -25195,
        alt: false,
        name: b"BS",
    },
    Name {
        key: 60,
        alt: false,
        name: b"lt",
    },
    Name {
        key: -15211,
        alt: false,
        name: b"F10",
    },
    Name {
        key: -16710,
        alt: false,
        name: b"F20",
    },
    Name {
        key: -19270,
        alt: false,
        name: b"F30",
    },
    Name {
        key: -21830,
        alt: false,
        name: b"F40",
    },
    Name {
        key: -25926,
        alt: false,
        name: b"F50",
    },
    Name {
        key: -28486,
        alt: false,
        name: b"F60",
    },
    Name {
        key: -20477,
        alt: true,
        name: b"KP0",
    },
    Name {
        key: -12614,
        alt: false,
        name: b"F11",
    },
    Name {
        key: -16966,
        alt: false,
        name: b"F21",
    },
    Name {
        key: -19526,
        alt: false,
        name: b"F31",
    },
    Name {
        key: -22086,
        alt: false,
        name: b"F41",
    },
    Name {
        key: -26182,
        alt: false,
        name: b"F51",
    },
    Name {
        key: -28742,
        alt: false,
        name: b"F61",
    },
    Name {
        key: -13387,
        alt: true,
        name: b"KP1",
    },
    Name {
        key: -14845,
        alt: false,
        name: b"xF1",
    },
    Name {
        key: -12870,
        alt: false,
        name: b"F12",
    },
    Name {
        key: -17222,
        alt: false,
        name: b"F22",
    },
    Name {
        key: -19782,
        alt: false,
        name: b"F32",
    },
    Name {
        key: -22342,
        alt: false,
        name: b"F42",
    },
    Name {
        key: -26438,
        alt: false,
        name: b"F52",
    },
    Name {
        key: -28998,
        alt: false,
        name: b"F62",
    },
    Name {
        key: -25675,
        alt: true,
        name: b"KP2",
    },
    Name {
        key: -15101,
        alt: false,
        name: b"xF2",
    },
    Name {
        key: -13126,
        alt: false,
        name: b"F13",
    },
    Name {
        key: -17478,
        alt: false,
        name: b"F23",
    },
    Name {
        key: -20038,
        alt: false,
        name: b"F33",
    },
    Name {
        key: -22598,
        alt: false,
        name: b"F43",
    },
    Name {
        key: -26694,
        alt: false,
        name: b"F53",
    },
    Name {
        key: -29254,
        alt: false,
        name: b"F63",
    },
    Name {
        key: -13643,
        alt: true,
        name: b"KP3",
    },
    Name {
        key: -15357,
        alt: false,
        name: b"xF3",
    },
    Name {
        key: -13382,
        alt: false,
        name: b"F14",
    },
    Name {
        key: -17734,
        alt: false,
        name: b"F24",
    },
    Name {
        key: -20294,
        alt: false,
        name: b"F34",
    },
    Name {
        key: -22854,
        alt: false,
        name: b"F44",
    },
    Name {
        key: -26950,
        alt: false,
        name: b"F54",
    },
    Name {
        key: -27723,
        alt: true,
        name: b"KP4",
    },
    Name {
        key: -15613,
        alt: false,
        name: b"xF4",
    },
    Name {
        key: -13638,
        alt: false,
        name: b"F15",
    },
    Name {
        key: -17990,
        alt: false,
        name: b"F25",
    },
    Name {
        key: -20550,
        alt: false,
        name: b"F35",
    },
    Name {
        key: -23110,
        alt: false,
        name: b"F45",
    },
    Name {
        key: -27206,
        alt: false,
        name: b"F55",
    },
    Name {
        key: -12875,
        alt: true,
        name: b"KP5",
    },
    Name {
        key: -13894,
        alt: false,
        name: b"F16",
    },
    Name {
        key: -18246,
        alt: false,
        name: b"F26",
    },
    Name {
        key: -20806,
        alt: false,
        name: b"F36",
    },
    Name {
        key: -24902,
        alt: false,
        name: b"F46",
    },
    Name {
        key: -27462,
        alt: false,
        name: b"F56",
    },
    Name {
        key: -29259,
        alt: true,
        name: b"KP6",
    },
    Name {
        key: -14150,
        alt: false,
        name: b"F17",
    },
    Name {
        key: -18502,
        alt: false,
        name: b"F27",
    },
    Name {
        key: -21062,
        alt: false,
        name: b"F37",
    },
    Name {
        key: -25158,
        alt: false,
        name: b"F47",
    },
    Name {
        key: -27718,
        alt: false,
        name: b"F57",
    },
    Name {
        key: -12619,
        alt: true,
        name: b"KP7",
    },
    Name {
        key: -14406,
        alt: false,
        name: b"F18",
    },
    Name {
        key: -18758,
        alt: false,
        name: b"F28",
    },
    Name {
        key: -21318,
        alt: false,
        name: b"F38",
    },
    Name {
        key: -25414,
        alt: false,
        name: b"F48",
    },
    Name {
        key: -27974,
        alt: false,
        name: b"F58",
    },
    Name {
        key: -30027,
        alt: true,
        name: b"KP8",
    },
    Name {
        key: -14662,
        alt: false,
        name: b"F19",
    },
    Name {
        key: -19014,
        alt: false,
        name: b"F29",
    },
    Name {
        key: -21574,
        alt: false,
        name: b"F39",
    },
    Name {
        key: -25670,
        alt: false,
        name: b"F49",
    },
    Name {
        key: -28230,
        alt: false,
        name: b"F59",
    },
    Name {
        key: -13131,
        alt: true,
        name: b"KP9",
    },
    Name {
        key: 9,
        alt: false,
        name: b"Tab",
    },
    Name {
        key: -14077,
        alt: false,
        name: b"Tab",
    },
    Name {
        key: 27,
        alt: false,
        name: b"Esc",
    },
    Name {
        key: -26877,
        alt: false,
        name: b"Cmd",
    },
    Name {
        key: -14144,
        alt: false,
        name: b"End",
    },
    Name {
        key: 155,
        alt: false,
        name: b"CSI",
    },
    Name {
        key: -17515,
        alt: false,
        name: b"Del",
    },
    Name {
        key: -22783,
        alt: false,
        name: b"Nul",
    },
    Name {
        key: -30027,
        alt: false,
        name: b"kUp",
    },
    Name {
        key: -16893,
        alt: false,
        name: b"xUp",
    },
    Name {
        key: 124,
        alt: false,
        name: b"Bar",
    },
    Name {
        key: -21245,
        alt: false,
        name: b"SNR",
    },
    Name {
        key: -18795,
        alt: true,
        name: b"Ins",
    },
    Name {
        key: -25707,
        alt: false,
        name: b"Down",
    },
    Name {
        key: -24573,
        alt: false,
        name: b"Drop",
    },
    Name {
        key: -12352,
        alt: false,
        name: b"Find",
    },
    Name {
        key: -12581,
        alt: false,
        name: b"Help",
    },
    Name {
        key: -26731,
        alt: false,
        name: b"Home",
    },
    Name {
        key: -20733,
        alt: false,
        name: b"kDel",
    },
    Name {
        key: -13387,
        alt: false,
        name: b"kEnd",
    },
    Name {
        key: -27755,
        alt: false,
        name: b"Left",
    },
    Name {
        key: -21501,
        alt: false,
        name: b"Plug",
    },
    Name {
        key: -14374,
        alt: false,
        name: b"Undo",
    },
    Name {
        key: -15869,
        alt: false,
        name: b"xEnd",
    },
    Name {
        key: -16125,
        alt: false,
        name: b"zEnd",
    },
    Name {
        key: -25675,
        alt: false,
        name: b"kDown",
    },
    Name {
        key: -17149,
        alt: false,
        name: b"xDown",
    },
    Name {
        key: -12619,
        alt: false,
        name: b"kHome",
    },
    Name {
        key: -16381,
        alt: false,
        name: b"xHome",
    },
    Name {
        key: -16637,
        alt: false,
        name: b"zHome",
    },
    Name {
        key: -29291,
        alt: false,
        name: b"Right",
    },
    Name {
        key: -27723,
        alt: false,
        name: b"kLeft",
    },
    Name {
        key: -17405,
        alt: false,
        name: b"xLeft",
    },
    Name {
        key: 13,
        alt: true,
        name: b"Enter",
    },
    Name {
        key: -22779,
        alt: false,
        name: b"Mouse",
    },
    Name {
        key: -14411,
        alt: true,
        name: b"KPDiv",
    },
    Name {
        key: -13899,
        alt: false,
        name: b"kPlus",
    },
    Name {
        key: 32,
        alt: false,
        name: b"Space",
    },
    Name {
        key: 27,
        alt: true,
        name: b"Escape",
    },
    Name {
        key: -23293,
        alt: false,
        name: b"X1Drag",
    },
    Name {
        key: -24061,
        alt: false,
        name: b"X2Drag",
    },
    Name {
        key: -20587,
        alt: false,
        name: b"PageUp",
    },
    Name {
        key: -14155,
        alt: false,
        name: b"kMinus",
    },
    Name {
        key: -29259,
        alt: false,
        name: b"kRight",
    },
    Name {
        key: -17661,
        alt: false,
        name: b"xRight",
    },
    Name {
        key: 92,
        alt: false,
        name: b"Bslash",
    },
    Name {
        key: -17515,
        alt: true,
        name: b"Delete",
    },
    Name {
        key: -13866,
        alt: false,
        name: b"Select",
    },
    Name {
        key: -14667,
        alt: true,
        name: b"KPMult",
    },
    Name {
        key: -13821,
        alt: false,
        name: b"Ignore",
    },
    Name {
        key: -16715,
        alt: false,
        name: b"kEnter",
    },
    Name {
        key: -19787,
        alt: false,
        name: b"kComma",
    },
    Name {
        key: -16971,
        alt: false,
        name: b"kPoint",
    },
    Name {
        key: -13899,
        alt: true,
        name: b"KPPlus",
    },
    Name {
        key: -20043,
        alt: false,
        name: b"kEqual",
    },
    Name {
        key: -18795,
        alt: false,
        name: b"Insert",
    },
    Name {
        key: 13,
        alt: true,
        name: b"Return",
    },
    Name {
        key: -13131,
        alt: false,
        name: b"kPageUp",
    },
    Name {
        key: -19787,
        alt: true,
        name: b"KPComma",
    },
    Name {
        key: -16715,
        alt: true,
        name: b"KPEnter",
    },
    Name {
        key: -14411,
        alt: false,
        name: b"kDivide",
    },
    Name {
        key: -14155,
        alt: true,
        name: b"KPMinus",
    },
    Name {
        key: -23037,
        alt: false,
        name: b"X1Mouse",
    },
    Name {
        key: -23805,
        alt: false,
        name: b"X2Mouse",
    },
    Name {
        key: -20477,
        alt: false,
        name: b"kInsert",
    },
    Name {
        key: -12875,
        alt: false,
        name: b"kOrigin",
    },
    Name {
        key: -19709,
        alt: true,
        name: b"MouseUp",
    },
    Name {
        key: 10,
        alt: true,
        name: b"NewLine",
    },
    Name {
        key: -20043,
        alt: true,
        name: b"KPEquals",
    },
    Name {
        key: -11773,
        alt: false,
        name: b"LeftDrag",
    },
    Name {
        key: -20075,
        alt: false,
        name: b"PageDown",
    },
    Name {
        key: 10,
        alt: true,
        name: b"LineFeed",
    },
    Name {
        key: -20733,
        alt: true,
        name: b"KPPeriod",
    },
    Name {
        key: -25195,
        alt: true,
        name: b"BackSpace",
    },
    Name {
        key: -14667,
        alt: false,
        name: b"kMultiply",
    },
    Name {
        key: -13643,
        alt: false,
        name: b"kPageDown",
    },
    Name {
        key: -11517,
        alt: false,
        name: b"LeftMouse",
    },
    Name {
        key: -19453,
        alt: true,
        name: b"MouseDown",
    },
    Name {
        key: -25853,
        alt: false,
        name: b"MouseMove",
    },
    Name {
        key: -13309,
        alt: false,
        name: b"RightDrag",
    },
    Name {
        key: -23549,
        alt: false,
        name: b"X1Release",
    },
    Name {
        key: -24317,
        alt: false,
        name: b"X2Release",
    },
    Name {
        key: -12541,
        alt: false,
        name: b"MiddleDrag",
    },
    Name {
        key: -13053,
        alt: false,
        name: b"RightMouse",
    },
    Name {
        key: -12285,
        alt: false,
        name: b"MiddleMouse",
    },
    Name {
        key: -17917,
        alt: false,
        name: b"LeftMouseNM",
    },
    Name {
        key: -12029,
        alt: false,
        name: b"LeftRelease",
    },
    Name {
        key: -13565,
        alt: false,
        name: b"RightRelease",
    },
    Name {
        key: -18173,
        alt: false,
        name: b"LeftReleaseNM",
    },
    Name {
        key: -12797,
        alt: false,
        name: b"MiddleRelease",
    },
    Name {
        key: -19453,
        alt: false,
        name: b"ScrollWheelUp",
    },
    Name {
        key: -19709,
        alt: false,
        name: b"ScrollWheelDown",
    },
    Name {
        key: -20221,
        alt: false,
        name: b"ScrollWheelLeft",
    },
    Name {
        key: -19965,
        alt: false,
        name: b"ScrollWheelRight",
    },
];
/// Orders rows by the number in front of their index, the first row first among equals.
const fn sorted_rows<const N: usize>(mut rows: [u64; N]) -> [u64; N] {
    let mut i = 1;
    while i < N {
        let row = rows[i];
        let mut at = i;
        while at > 0 && rows[at - 1] > row {
            rows[at] = rows[at - 1];
            at -= 1;
        }
        rows[at] = row;
        i += 1;
    }
    rows
}

/// The index of the first row of `rows` with the number `wanted` in front, and of those after it.
fn rows_of(rows: &'static [u64], wanted: u64) -> impl Iterator<Item = usize> {
    let from = rows.partition_point(|&row| row >> 16 < wanted);
    let same = rows[from..]
        .iter()
        .take_while(move |&&row| row >> 16 == wanted);
    same.map(|&row| (row & 0xffff) as usize)
}

/// Rows of `KEY_NAMES` that give a key its name, by key code.
static ROWS_BY_KEY: [u64; KEY_NAMES.len()] = {
    let mut rows = [u64::MAX; KEY_NAMES.len()];
    let mut i = 0;
    while i < rows.len() {
        if !KEY_NAMES[i].alt {
            rows[i] = (KEY_NAMES[i].key as u32 as u64) << 16 | i as u64;
        }
        i += 1;
    }
    sorted_rows(rows)
};

/// Rows of `KEY_NAMES` by the length and the first letter of the name.
static ROWS_BY_NAME: [u64; KEY_NAMES.len()] = {
    let mut rows = [0; KEY_NAMES.len()];
    let mut i = 0;
    while i < rows.len() {
        rows[i] = name_group(KEY_NAMES[i].name) << 16 | i as u64;
        i += 1;
    }
    sorted_rows(rows)
};

const fn name_group(name: &[u8]) -> u64 {
    (name.len() as u64) << 8 | name[0].to_ascii_lowercase() as u64
}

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
    static KEY_OUTPUT: core::cell::Cell<[u8; 33]> = const { core::cell::Cell::new([0; 33]) };
}

pub(crate) mod host {
    use super::*;
    #[inline(always)]
    pub(crate) fn modifiers_slice() -> &'static [Modifier] {
        &MOD_MASK_TABLE
    }
    #[inline(always)]
    pub(crate) fn modifier_keys_slice() -> &'static [u8] {
        &MODIFIER_KEYS
    }
    #[inline(always)]
    pub(crate) fn names_slice() -> &'static [Name] {
        &KEY_NAMES
    }
    #[inline(always)]
    pub(crate) fn mice_slice() -> &'static [Mouse] {
        &MICE
    }
    #[inline(always)]
    pub(crate) fn xkeys_slice() -> &'static [[i32; 2]] {
        &XKEYS
    }
    #[inline(always)]
    pub(crate) fn keys_slice() -> &'static [i32] {
        &KEYS
    }
    #[inline(always)]
    pub(crate) fn output(name: [u8; 33]) -> *mut u8 {
        KEY_OUTPUT.with(|buf| {
            buf.set(name);
            buf.as_ptr().cast()
        })
    }
    pub(crate) fn row_of_key(c: i32) -> Option<usize> {
        rows_of(&ROWS_BY_KEY, u64::from(c as u32)).next()
    }
    #[inline(always)]
    pub(crate) fn lookup_key_name(input: &[u8]) -> Option<usize> {
        if !(2..=16).contains(&input.len()) {
            return None;
        }
        rows_of(&ROWS_BY_NAME, name_group(input))
            .find(|&row| input.eq_ignore_ascii_case(KEY_NAMES[row].name))
    }
    #[inline(always)]
    pub(crate) fn print(c: i32) -> bool {
        vim_isprintc(c)
    }
    #[inline(always)]
    pub(crate) fn variable(name: &core::ffi::CStr) -> Option<std::ffi::CString> {
        // SAFETY: `name` is a NUL-terminated variable name; the value is null or NUL-terminated.
        unsafe {
            let value = get_var_value(name.as_ptr().cast());
            (!value.is_null()).then(|| core::ffi::CStr::from_ptr(value.cast()).to_owned())
        }
    }
    #[inline(always)]
    pub(crate) fn sid() -> i32 {
        crate::editor_globals::CURRENT_SCRIPT.id()
    }
    #[inline(always)]
    pub(crate) fn message(msg: &core::ffi::CStr) {
        crate::upcalls::emsg_cstr(msg);
    }
}

macro_rules! entry_safe {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// Retains the C entry point of the retired `keycodes.c`; same contract as the C function.
        /// Arguments are scalars or typed FFI wrappers (`CStrArg`, `Option<&mut bool>`) upheld by
        /// the C ABI contract, and `$body` is pure safe Rust.
        #[unsafe(export_name = $c)]
        pub extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}

entry_safe!("name_to_mod_mask", entry_name_to_mod_mask, (c: i32) -> i32,
    name_to_mod_mask(c));
entry_safe!("simplify_key", entry_simplify_key, (key: i32, modifiers: &mut i32) -> i32,
    simplify_key_safe(key, modifiers));
entry_safe!("handle_x_keys", entry_handle_x_keys, (key: i32) -> i32,
    handle_x_keys(key));
entry_safe!("get_special_key_name", entry_get_special_key_name, (c: i32, modifiers: i32) -> *mut u8,
    reovim_get_special_key_name(c, modifiers));

/// # Safety
/// Retains the C entry point of the retired `keycodes.c`; when `src_len > 0`, `*srcp` must be
/// readable for `src_len` bytes, and `dst` must have room for the encoded key sequence (up to 19
/// bytes).
#[unsafe(export_name = "trans_special")]
pub unsafe extern "C" fn entry_trans_special(
    srcp: &mut *const u8,
    src_len: usize,
    dst: *mut u8,
    flags: i32,
    escape_ks: bool,
    did_simplify: Option<&mut bool>,
) -> u32 {
    if src_len == 0 {
        return 0;
    }
    let base = *srcp;
    // SAFETY: caller guarantees `*srcp` is readable for `src_len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(base, src_len) };
    let Some((c, mods, after, simplified)) = find_special_key_default(bytes, flags) else {
        return 0;
    };
    let (buf, n) = special_to_buf_array(c, mods, escape_ks);
    if simplified && let Some(slot) = did_simplify {
        *slot = true;
    }
    // SAFETY: `after <= src_len` stays within the caller's source buffer, and `dst` has room for `n` bytes.
    unsafe {
        *srcp = base.add(after);
        core::slice::from_raw_parts_mut(dst, n).copy_from_slice(&buf[..n]);
    }
    n as u32
}

/// # Safety
/// Retains the C entry point of the retired `keycodes.c`; `dst` must have room for the encoded
/// key sequence (up to 19 bytes).
#[unsafe(export_name = "special_to_buf")]
pub unsafe extern "C" fn entry_special_to_buf(
    key: i32,
    modifiers: i32,
    escape_ks: bool,
    dst: *mut u8,
) -> u32 {
    let (buf, n) = special_to_buf_array(key, modifiers, escape_ks);
    // SAFETY: caller guarantees `dst` has room for at least `n` writable bytes.
    unsafe { core::slice::from_raw_parts_mut(dst, n).copy_from_slice(&buf[..n]) };
    n as u32
}

/// # Safety
/// Retains the C entry point of the retired `keycodes.c`; when `src_len > 0`, `*srcp` must be
/// readable for `src_len` bytes.
#[unsafe(export_name = "find_special_key")]
pub unsafe extern "C" fn entry_find_special_key(
    srcp: &mut *const u8,
    src_len: usize,
    modp: &mut i32,
    flags: i32,
    did_simplify: Option<&mut bool>,
) -> i32 {
    if src_len == 0 {
        return 0;
    }
    let base = *srcp;
    // SAFETY: caller guarantees `*srcp` is readable for `src_len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(base, src_len) };
    let Some((c, mods, after, simplified)) = find_special_key_default(bytes, flags) else {
        return 0;
    };
    if simplified && let Some(slot) = did_simplify {
        *slot = true;
    }
    *modp = mods;
    // SAFETY: `after <= src_len` stays within the caller's source buffer.
    *srcp = unsafe { base.add(after) };
    c
}
entry_safe!("find_special_key_in_table", entry_find_special_key_in_table, (c: i32) -> i32,
    find_special_key_in_table(c));
entry_safe!("get_special_key_code", entry_get_special_key_code, (name: CStrArg<'_>) -> i32,
    get_special_key_code(name.text().to_bytes()));
entry_safe!("get_mouse_button", entry_get_mouse_button,
(code: i32, is_click: Option<&mut bool>, is_drag: Option<&mut bool>) -> i32,
match mouse_button(code) {
    Some((button, click, drag)) => {
        if let Some(slot) = is_click {
            *slot = click;
        }
        if let Some(slot) = is_drag {
            *slot = drag;
        }
        button
    }
    None => 0,
});
/// # Safety
/// Retains the C entry point of the retired `keycodes.c`; same contract as the C function.
/// When `from_len > 0`, `from` must be readable for `from_len` bytes; when `*bufp` is non-null,
/// it must point to a writable buffer of at least 128 bytes.
#[unsafe(export_name = "replace_termcodes")]
pub unsafe extern "C" fn entry_replace_termcodes(
    from: *const u8,
    from_len: usize,
    bufp: &mut *mut u8,
    sid_arg: i32,
    flags: i32,
    did_simplify: Option<&mut bool>,
    cpo_val: CStrArg<'_>,
) -> *mut u8 {
    let src = if from_len == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees `from` is readable for `from_len` bytes.
        unsafe { core::slice::from_raw_parts(from, from_len) }
    };
    let cpo = cpo_val.text().to_bytes();
    if bufp.is_null() {
        let text = replace_termcodes(src, sid_arg, flags, did_simplify, cpo);
        *bufp = HeapText::copy_of(&text).into_raw();
        return *bufp;
    }
    // SAFETY: caller guarantees non-null `*bufp` points to at least 128 writable bytes.
    let out = unsafe { core::slice::from_raw_parts_mut(*bufp, 128) };
    match replace_termcodes_inner::<false>(src, out, true, sid_arg, flags, did_simplify, cpo) {
        Some(_) => *bufp,
        None => ptr::null_mut(),
    }
}

/// # Safety
/// Retains the C entry point of the retired `keycodes.c`; `s` must have room for the escaped
/// UTF-8 encoding of `c` (up to 18 bytes).
#[unsafe(export_name = "add_char2buf")]
pub unsafe extern "C" fn entry_add_char2buf(c: i32, s: *mut u8) -> *mut u8 {
    let mut buf = [0u8; 18];
    let n = text_unicode::add_keychar_into(c, &mut buf, 128, 254, 88);
    // SAFETY: caller guarantees `s` has room for at least `n` writable bytes.
    unsafe {
        core::slice::from_raw_parts_mut(s, n).copy_from_slice(&buf[..n]);
        s.add(n)
    }
}
entry_safe!("vim_strsave_escape_ks", entry_vim_strsave_escape_ks, (p: CStrArg<'_>) -> *mut u8, {
    let src = p.text().to_bytes();
    let mut out = vec![0u8; src.len() * 4 + 1];
    let len = text_unicode::escape_keys_into(src, &mut out, 128, 254, 88);
    HeapText::copy_of(&out[..len]).into_raw()
});

/// # Safety
/// Retains the C entry point of the retired `keycodes.c`; `p` must be a writable NUL-terminated
/// byte buffer.
#[unsafe(export_name = "vim_unescape_ks")]
pub unsafe extern "C" fn entry_vim_unescape_ks(p: *mut u8) {
    // SAFETY: caller guarantees `p` is a writable NUL-terminated string.
    let len = unsafe { crate::text::length(p) };
    // SAFETY: `p` is writable for `len + 1` bytes including its trailing NUL.
    let buf = unsafe { core::slice::from_raw_parts_mut(p, len + 1) };
    if let Some(pos) = buf[..len].iter().position(|&b| b == 128) {
        let new_len = text_unicode::unescape_keys_bytes(&mut buf[pos..len], 128, 254, 88);
        buf[pos + new_len] = 0;
    }
}
