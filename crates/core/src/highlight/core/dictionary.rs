//! Highlight key dictionaries retain Native optional-key masks and error ordering.
use super::*;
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KeyTerm {
    pub bold: bool,
    pub standout: bool,
    pub strikethrough: bool,
    pub underline: bool,
    pub undercurl: bool,
    pub underdouble: bool,
    pub underdotted: bool,
    pub underdashed: bool,
    pub italic: bool,
    pub reverse: bool,
    pub altfont: bool,
    pub dim: bool,
    pub blink: bool,
    pub conceal: bool,
    pub overline: bool,
    pub nocombine: bool,
}
#[repr(C)]
pub struct Host {
    pub masks: [u64; 32],
    pub convert_cterm: unsafe extern "C" fn(*mut KeyTerm, ApiDict, *mut ApiError) -> bool,
    pub error: unsafe extern "C" fn(*mut ApiError, i32, *const u8, *const u8),
}
const FLAG_NAMES: [&::core::ffi::CStr; 19] = [
    c"reverse",
    c"bold",
    c"italic",
    c"underline",
    c"undercurl",
    c"underdouble",
    c"underdotted",
    c"underdashed",
    c"standout",
    c"strikethrough",
    c"altfont",
    c"dim",
    c"blink",
    c"conceal",
    c"overline",
    c"fg_indexed",
    c"bg_indexed",
    c"nocombine",
    c"default",
];
const FLAGS: [i32; 19] = [
    1, 2, 4, 8, 16, 24, 32, 40, 64, 128, 256, 512, 0x8000, 0x10000, 0x20000, 0x1000, 0x800, 0x400,
    0x2000,
];
unsafe fn has(d: *const KeyHighlight, index: usize, h: &super::Host) -> bool {
    unsafe { (*d).present & (*h.dictionary).masks[index] != 0 }
}
/// # Safety
/// Object strings are NUL-terminated; error and group services follow Native contracts.
pub unsafe fn object_to_color(
    value: ApiObject,
    key: *const u8,
    rgb: bool,
    error: *mut ApiError,
    h: &super::Host,
) -> i32 {
    unsafe {
        match value.kind {
            2 => value.data.integer as i32,
            4 => {
                let text = value.data.string;
                if text.size == 0
                    || ((*(*h.groups).groups).compare)(text.data, c"NONE".as_ptr().cast()) == 0
                {
                    return -1;
                }
                let color = if rgb {
                    let mut dummy = 0;
                    highlight_group::reovim_name_to_color(text.data, &mut dummy, (*h.groups).groups)
                } else {
                    highlight_group::reovim_name_to_ctermcolor(text.data, (*h.groups).groups)
                };
                if color < 0 {
                    crate::api::incoming::reovim_api_indirect_reovim_hl_dictionary_error(
                        error,
                        0,
                        c"highlight color".as_ptr().cast(),
                        text.data,
                    );
                }
                color
            }
            _ => {
                crate::api::incoming::reovim_api_indirect_reovim_hl_dictionary_error(
                    error,
                    1,
                    key,
                    ptr::null(),
                );
                0
            }
        }
    }
}
/// # Safety
/// Key dictionary/base/error are Native-compatible and valid through conversion callbacks.
pub unsafe fn dict2hlattrs(
    d: *mut KeyHighlight,
    rgb: bool,
    link: *mut i32,
    base: *const HlAttrs,
    error: *mut ApiError,
    h: &super::Host,
) -> HlAttrs {
    unsafe {
        let empty = empty_attrs();
        let b = if base.is_null() { empty } else { *base };
        let (mut fg, mut bg, mut sp, mut blend) =
            (b.rgb_fg_color, b.rgb_bg_color, b.rgb_sp_color, b.hl_blend);
        let mut termfg = if b.cterm_fg_color == 0 {
            -1
        } else {
            b.cterm_fg_color as i32 - 1
        };
        let mut termbg = if b.cterm_bg_color == 0 {
            -1
        } else {
            b.cterm_bg_color as i32 - 1
        };
        let (mut mask, mut termmask) = (b.rgb_ae_attr, b.cterm_ae_attr);
        let values = [
            (*d).reverse,
            (*d).bold,
            (*d).italic,
            (*d).underline,
            (*d).undercurl,
            (*d).underdouble,
            (*d).underdotted,
            (*d).underdashed,
            (*d).standout,
            (*d).strikethrough,
            (*d).altfont,
            (*d).dim,
            (*d).blink,
            (*d).conceal,
            (*d).overline,
            (*d).fg_indexed,
            (*d).bg_indexed,
            (*d).nocombine,
            (*d).default,
        ];
        for i in 0..19 {
            if (!rgb && matches!(i, 15 | 16)) || !has(d, i, h) {
                continue;
            }
            let flag = FLAGS[i];
            let clear = if flag & 0x38 != 0 { 0x38 } else { flag };
            if values[i] {
                mask = (mask & !clear) | flag;
            } else if mask & clear == flag {
                mask &= !clear;
            }
        }
        for (short, long, target) in [(19, 20, &mut fg), (21, 22, &mut bg), (23, 24, &mut sp)] {
            let (value, key) = match short {
                19 => {
                    if has(d, short, h) {
                        ((*d).fg, c"fg")
                    } else {
                        ((*d).foreground, c"foreground")
                    }
                }
                21 => {
                    if has(d, short, h) {
                        ((*d).bg, c"bg")
                    } else {
                        ((*d).background, c"background")
                    }
                }
                _ => {
                    if has(d, short, h) {
                        ((*d).sp, c"sp")
                    } else {
                        ((*d).special, c"special")
                    }
                }
            };
            if has(d, short, h) || has(d, long, h) {
                *target = object_to_color(value, key.as_ptr().cast(), rgb || short == 23, error, h);
            }
            if (*error).kind != -1 {
                return empty;
            }
        }
        if has(d, 25, h) {
            if !(0..=100).contains(&(*d).blend) {
                crate::api::incoming::reovim_api_indirect_reovim_hl_dictionary_error(
                    error,
                    2,
                    c"blend".as_ptr().cast(),
                    ptr::null(),
                );
                return empty;
            }
            blend = (*d).blend as i32;
        }
        if has(d, 26, h) || has(d, 27, h) {
            if link.is_null() {
                let key = if has(d, 27, h) {
                    c"link_global"
                } else {
                    c"link"
                };
                crate::api::incoming::reovim_api_indirect_reovim_hl_dictionary_error(
                    error,
                    3,
                    key.as_ptr().cast(),
                    ptr::null(),
                );
                return empty;
            }
            if has(d, 27, h) {
                *link = (*d).link_global as i32;
                mask |= 0x4000;
            } else {
                *link = (*d).link as i32;
            }
            if (*error).kind != -1 {
                return empty;
            }
        }
        let provided = has(d, 28, h);
        if provided {
            let mut t: KeyTerm = mem::zeroed();
            if !((*h.dictionary).convert_cterm)(&mut t, (*d).cterm, error) {
                return empty;
            }
            termmask = 0;
            let values = [
                t.reverse,
                t.bold,
                t.italic,
                t.underline,
                t.undercurl,
                t.underdouble,
                t.underdotted,
                t.underdashed,
                t.standout,
                t.strikethrough,
                t.altfont,
                t.dim,
                t.blink,
                t.conceal,
                t.overline,
                t.nocombine,
            ];
            for (i, on) in values.into_iter().enumerate() {
                if on {
                    let flag = FLAGS[if i == 15 { 17 } else { i }];
                    if flag & 0x38 != 0 {
                        termmask &= !0x38;
                    }
                    termmask |= flag;
                }
            }
        }
        if has(d, 29, h) {
            termfg = object_to_color((*d).ctermfg, c"ctermfg".as_ptr().cast(), false, error, h);
            if (*error).kind != -1 {
                return empty;
            }
        }
        if has(d, 30, h) {
            termbg = object_to_color((*d).ctermbg, c"ctermbg".as_ptr().cast(), false, error, h);
            if (*error).kind != -1 {
                return empty;
            }
        }
        let mut result = empty;
        if rgb {
            if !provided {
                termmask = mask;
            }
            result.rgb_ae_attr = mask;
            result.rgb_bg_color = bg;
            result.rgb_fg_color = fg;
            result.rgb_sp_color = sp;
            result.hl_blend = blend;
            result.cterm_bg_color = if termbg == -1 {
                0
            } else {
                termbg.wrapping_add(1) as i16
            };
            result.cterm_fg_color = if termfg == -1 {
                0
            } else {
                termfg.wrapping_add(1) as i16
            };
            result.cterm_ae_attr = termmask;
        } else {
            result.cterm_bg_color = if bg == -1 {
                0
            } else {
                bg.wrapping_add(1) as i16
            };
            result.cterm_fg_color = if fg == -1 {
                0
            } else {
                fg.wrapping_add(1) as i16
            };
            result.cterm_ae_attr = mask;
        }
        result
    }
}
/// # Safety
/// Dictionaries provide Native capacity24; output keys borrow static text.
pub unsafe fn hlattrs2dict(
    dict: *mut ApiDict,
    attrs: *mut ApiDict,
    value: HlAttrs,
    rgb: bool,
    short: bool,
    _h: &super::Host,
) {
    unsafe { write_hlattrs_dict(dict, attrs, value, rgb, short) }
}

unsafe fn write_hlattrs_dict(
    dict: *mut ApiDict,
    attrs: *mut ApiDict,
    value: HlAttrs,
    rgb: bool,
    short: bool,
) {
    unsafe {
        let attrs = if attrs.is_null() { dict } else { attrs };
        debug_assert!((*dict).capacity >= 24 && (*attrs).capacity >= 24);
        let mask = if rgb {
            value.rgb_ae_attr
        } else {
            value.cterm_ae_attr
        };
        for i in 0..15 {
            let flag = FLAGS[i];
            let selected = if matches!(i, 3..=7) {
                mask & 0x38 == flag
            } else {
                mask & flag != 0
            };
            if selected {
                put(attrs, FLAG_NAMES[i].as_ptr().cast(), boolean(true));
            }
        }
        if mask & 0x400 != 0 {
            put(attrs, c"nocombine".as_ptr().cast(), boolean(true));
        }
        if rgb {
            for (color, small, long) in [
                (value.rgb_fg_color, c"fg", c"foreground"),
                (value.rgb_bg_color, c"bg", c"background"),
                (value.rgb_sp_color, c"sp", c"special"),
            ] {
                if color != -1 {
                    put(
                        dict,
                        if short { small } else { long }.as_ptr().cast(),
                        integer(color as i64),
                    );
                }
            }
            if mask & 0x1000 != 0 {
                put(dict, c"fg_indexed".as_ptr().cast(), boolean(true));
            }
            if mask & 0x800 != 0 {
                put(dict, c"bg_indexed".as_ptr().cast(), boolean(true));
            }
        } else {
            if value.cterm_fg_color != 0 {
                put(
                    dict,
                    if short { c"ctermfg" } else { c"foreground" }
                        .as_ptr()
                        .cast(),
                    integer(value.cterm_fg_color as i64 - 1),
                );
            }
            if value.cterm_bg_color != 0 {
                put(
                    dict,
                    if short { c"ctermbg" } else { c"background" }
                        .as_ptr()
                        .cast(),
                    integer(value.cterm_bg_color as i64 - 1),
                );
            }
        }
        if value.hl_blend > -1 && (rgb || !short) {
            put(
                dict,
                c"blend".as_ptr().cast(),
                integer(value.hl_blend as i64),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hlattrs2dict_emits_expected_rgb_and_cterm_entries() {
        unsafe {
            let mut items = [ApiPair {
                key: ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                },
                value: ApiObject {
                    kind: 0,
                    data: ApiData { integer: 0 },
                },
            }; 24];
            let mut dict = ApiDict {
                size: 0,
                capacity: 24,
                items: items.as_mut_ptr(),
            };
            let mut attrs = empty_attrs();
            attrs.rgb_ae_attr = FLAGS[1]; // bold
            attrs.rgb_fg_color = 0x112233;
            attrs.hl_blend = 25;
            write_hlattrs_dict(&mut dict, ptr::null_mut(), attrs, true, true);
            assert_eq!(dict.size, 3);
            assert_eq!(
                ::core::ffi::CStr::from_ptr(items[0].key.data.cast()).to_bytes(),
                b"bold"
            );
            assert!(items[0].value.data.boolean);
            assert_eq!(
                ::core::ffi::CStr::from_ptr(items[1].key.data.cast()).to_bytes(),
                b"fg"
            );
            assert_eq!(items[1].value.data.integer, 0x112233);
            assert_eq!(
                ::core::ffi::CStr::from_ptr(items[2].key.data.cast()).to_bytes(),
                b"blend"
            );
            assert_eq!(items[2].value.data.integer, 25);
        }
    }
}
