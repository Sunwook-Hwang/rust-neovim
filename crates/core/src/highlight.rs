//! Highlight composition and blending; C owns IDs, caches and UI events.
pub mod core {
    use super::HlAttrs;
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Entry {
        pub attr: HlAttrs,
        pub kind: i32,
        pub id1: i32,
        pub id2: i32,
        pub window: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct ColorKey {
        pub namespace: i32,
        pub group: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct ColorItem {
        pub attr: i32,
        pub link: i32,
        pub version: i32,
        pub default: bool,
        pub global: bool,
    }
    pub mod dictionary {
        use crate::script::api_object::{ApiDict, ApiObject, ApiString};
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct KeyHighlight {
            pub present: u64,
            pub altfont: bool,
            pub blink: bool,
            pub bold: bool,
            pub conceal: bool,
            pub dim: bool,
            pub italic: bool,
            pub nocombine: bool,
            pub overline: bool,
            pub reverse: bool,
            pub standout: bool,
            pub strikethrough: bool,
            pub undercurl: bool,
            pub underdashed: bool,
            pub underdotted: bool,
            pub underdouble: bool,
            pub underline: bool,
            pub default: bool,
            pub cterm: ApiDict,
            pub foreground: ApiObject,
            pub fg: ApiObject,
            pub background: ApiObject,
            pub bg: ApiObject,
            pub ctermfg: ApiObject,
            pub ctermbg: ApiObject,
            pub special: ApiObject,
            pub sp: ApiObject,
            pub link: i64,
            pub link_global: i64,
            pub fallback: bool,
            pub blend: i64,
            pub fg_indexed: bool,
            pub bg_indexed: bool,
            pub force: bool,
            pub update: bool,
            pub url: ApiString,
        }
    }
    pub mod retired {
        const KEYSET_OPTIDX: [u32; 32] = [
            14, 6, 12, 26, 25, 34, 33, 32, 23, 35, 16, 4, 10, 17, 22, 30, 28, 24, 15, 2, 29, 1, 27,
            3, 18, 8, 7, 31, 11, 19, 20, 21,
        ];
        const fn masks() -> [u64; 32] {
            let mut out = [0; 32];
            let mut i = 0;
            while i < 32 {
                out[i] = 1 << KEYSET_OPTIDX[i];
                i += 1;
            }
            out
        }
        pub const MASKS: [u64; 32] = masks();
    }
}
const UNDERLINE: i32 = 0x38;
const NOCOMBINE: i32 = 0x400;
const BG_INDEXED: i32 = 0x800;
const FG_INDEXED: i32 = 0x1000;

pub use crate::script::api_object::HlAttrs;

pub extern "C" fn reovim_hl_combine_ae(low: i32, high: i32) -> i32 {
    let underline = if high & UNDERLINE != 0 { high } else { low } & UNDERLINE;
    (low & !UNDERLINE) | (high & !UNDERLINE) | underline
}

pub fn combine(mut low: HlAttrs, high: HlAttrs) -> HlAttrs {
    low.cterm_ae_attr = if high.cterm_ae_attr & NOCOMBINE != 0 {
        high.cterm_ae_attr
    } else {
        reovim_hl_combine_ae(low.cterm_ae_attr, high.cterm_ae_attr)
    };
    low.rgb_ae_attr = if high.rgb_ae_attr & NOCOMBINE != 0 {
        high.rgb_ae_attr
    } else {
        reovim_hl_combine_ae(low.rgb_ae_attr, high.rgb_ae_attr)
    };
    for (present, bit) in [
        (high.cterm_fg_color > 0, FG_INDEXED),
        (high.cterm_bg_color > 0, BG_INDEXED),
        (high.rgb_fg_color >= 0, FG_INDEXED),
        (high.rgb_bg_color >= 0, BG_INDEXED),
    ] {
        if present {
            low.rgb_ae_attr &= !bit | (high.rgb_ae_attr & bit);
        }
    }
    if high.cterm_fg_color > 0 {
        low.cterm_fg_color = high.cterm_fg_color;
    }
    if high.cterm_bg_color > 0 {
        low.cterm_bg_color = high.cterm_bg_color;
    }
    if high.rgb_fg_color >= 0 {
        low.rgb_fg_color = high.rgb_fg_color;
    }
    if high.rgb_bg_color >= 0 {
        low.rgb_bg_color = high.rgb_bg_color;
    }
    if high.rgb_sp_color >= 0 {
        low.rgb_sp_color = high.rgb_sp_color;
    }
    if high.hl_blend >= 0 {
        low.hl_blend = high.hl_blend;
    }
    if low.url == -1 && high.url >= 0 {
        low.url = high.url;
    }
    low
}

/// # Safety
/// Inputs must point to initialized C HlAttrs; output must be writable.
pub unsafe extern "C" fn reovim_hl_combine(
    low: *const HlAttrs,
    high: *const HlAttrs,
    out: *mut HlAttrs,
) {
    // SAFETY: the caller supplies valid attributes and writable output.
    unsafe {
        *out = combine(*low, *high);
    }
}

/// # Safety
/// `attrs` must point to writable initialized C HlAttrs.
pub unsafe extern "C" fn reovim_hl_force_colors(
    attrs: *mut HlAttrs,
    normal_fg: i32,
    normal_bg: i32,
    normal_sp: i32,
    dark: bool,
) {
    // SAFETY: caller supplies a valid attribute.
    unsafe {
        let a = &mut *attrs;
        if a.rgb_fg_color == -1 {
            a.rgb_fg_color = normal_fg;
        }
        if a.rgb_bg_color == -1 {
            a.rgb_bg_color = normal_bg;
        }
        if a.rgb_sp_color == -1 {
            a.rgb_sp_color = normal_sp;
        }
        if a.rgb_fg_color == -1 {
            a.rgb_fg_color = if dark { 0xffffff } else { 0 };
        }
        if a.rgb_bg_color == -1 {
            a.rgb_bg_color = if dark { 0 } else { 0xffffff };
        }
        if a.rgb_sp_color == -1 {
            a.rgb_sp_color = 0xff0000;
        }
        if a.rgb_ae_attr & 1 != 0 {
            std::mem::swap(&mut a.rgb_fg_color, &mut a.rgb_bg_color);
            a.rgb_ae_attr &= !1;
        }
    }
}

pub extern "C" fn reovim_rgb_blend(ratio: i32, back: i32, front: i32) -> i32 {
    let channel =
        |shift| (ratio * ((back >> shift) & 255) + (100 - ratio) * ((front >> shift) & 255)) / 100;
    (channel(16) << 16) + (channel(8) << 8) + channel(0)
}

pub extern "C" fn reovim_rgb2cterm(rgb: i32) -> i32 {
    (((rgb >> 16) & 255) * 6 / 256) * 36
        + (((rgb >> 8) & 255) * 6 / 256) * 6
        + (rgb & 255) * 6 / 256
}

pub extern "C" fn reovim_cterm2rgb(nr: i32) -> i32 {
    const ANSI: [i32; 16] = [
        0, 0xe00000, 0x00e000, 0xe0e000, 0x0000e0, 0xe000e0, 0x00e0e0, 0xe0e0e0, 0x808080,
        0xff4040, 0x40ff40, 0xffff40, 0x4040ff, 0xff40ff, 0x40ffff, 0xffffff,
    ];
    const CUBE: [i32; 6] = [0, 95, 135, 175, 215, 255];
    if (0..16).contains(&nr) {
        ANSI[nr as usize]
    } else if (16..232).contains(&nr) {
        let n = (nr - 16) as usize;
        (CUBE[n / 36 % 6] << 16) + (CUBE[n / 6 % 6] << 8) + CUBE[n % 6]
    } else if (232..256).contains(&nr) {
        let grey = 8 + (nr - 232) * 10;
        (grey << 16) + (grey << 8) + grey
    } else {
        0
    }
}

pub extern "C" fn reovim_cterm_blend(ratio: i32, back: i16, front: i16) -> i32 {
    reovim_rgb2cterm(reovim_rgb_blend(
        ratio,
        reovim_cterm2rgb(back.into()),
        reovim_cterm2rgb(front.into()),
    ))
}

/// # Safety
/// All four inputs must point to initialized C HlAttrs and output must be writable.
pub unsafe extern "C" fn reovim_hl_blend(
    back_raw: *const HlAttrs,
    front_raw: *const HlAttrs,
    back: *const HlAttrs,
    front: *const HlAttrs,
    through: bool,
    out: *mut HlAttrs,
) {
    // SAFETY: caller supplies valid attributes and writable output.
    unsafe {
        let (b, f) = (*back, *front);
        let ratio = f.hl_blend;
        let mut a = if through { b } else { f };
        if through {
            a.rgb_fg_color = reovim_rgb_blend(ratio, b.rgb_fg_color, f.rgb_bg_color);
            a.rgb_sp_color = if a.rgb_ae_attr & UNDERLINE != 0 && (*back_raw).rgb_sp_color != -1 {
                reovim_rgb_blend(ratio, b.rgb_sp_color, f.rgb_bg_color)
            } else {
                -1
            };
            a.cterm_bg_color = f.cterm_bg_color;
            a.cterm_fg_color = reovim_cterm_blend(ratio, b.cterm_fg_color, f.cterm_bg_color) as i16;
        } else {
            a.rgb_fg_color = reovim_rgb_blend(ratio / 2, b.rgb_fg_color, f.rgb_fg_color);
            a.rgb_sp_color = if a.rgb_ae_attr & UNDERLINE != 0 {
                reovim_rgb_blend(ratio / 2, b.rgb_bg_color, f.rgb_sp_color)
            } else {
                -1
            };
        }
        a.rgb_ae_attr &= !(FG_INDEXED | BG_INDEXED);
        a.rgb_bg_color = if (*back_raw).rgb_bg_color == -1
            && (ratio == 100 || (*front_raw).rgb_bg_color == -1)
        {
            -1
        } else {
            reovim_rgb_blend(ratio, b.rgb_bg_color, f.rgb_bg_color)
        };
        a.hl_blend = -1;
        *out = a;
    }
}
