//! Highlight key dictionaries retain Native optional-key masks and error ordering.
use super::*;
pub use reovim_state::highlight::core::dictionary::KeyHighlight;
#[repr(C)]
#[derive(Clone, Copy, Default)]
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
pub(super) const fn empty_key_highlight() -> KeyHighlight {
    let empty_obj = ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    };
    KeyHighlight {
        present: 0,
        altfont: false,
        blink: false,
        bold: false,
        conceal: false,
        dim: false,
        italic: false,
        nocombine: false,
        overline: false,
        reverse: false,
        standout: false,
        strikethrough: false,
        undercurl: false,
        underdashed: false,
        underdotted: false,
        underdouble: false,
        underline: false,
        default: false,
        cterm: ApiDict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        },
        foreground: empty_obj,
        fg: empty_obj,
        background: empty_obj,
        bg: empty_obj,
        ctermfg: empty_obj,
        ctermbg: empty_obj,
        special: empty_obj,
        sp: empty_obj,
        link: 0,
        link_global: 0,
        fallback: false,
        blend: 0,
        fg_indexed: false,
        bg_indexed: false,
        force: false,
        update: false,
        url: ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
    }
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
#[inline]
fn is_none_color_name(bytes: &[u8]) -> bool {
    bytes.is_empty() || bytes.eq_ignore_ascii_case(b"NONE")
}

fn apply_highlight_flags(mut mask: i32, dict: &KeyHighlight, rgb: bool) -> i32 {
    let values = [
        dict.reverse,
        dict.bold,
        dict.italic,
        dict.underline,
        dict.undercurl,
        dict.underdouble,
        dict.underdotted,
        dict.underdashed,
        dict.standout,
        dict.strikethrough,
        dict.altfont,
        dict.dim,
        dict.blink,
        dict.conceal,
        dict.overline,
        dict.fg_indexed,
        dict.bg_indexed,
        dict.nocombine,
        dict.default,
    ];
    for (i, on) in values.into_iter().enumerate() {
        if (!rgb && matches!(i, 15 | 16)) || dict.present & super::retired::MASKS[i] == 0 {
            continue;
        }
        let flag = FLAGS[i];
        let clear = if flag & 0x38 != 0 { 0x38 } else { flag };
        if on {
            mask = (mask & !clear) | flag;
        } else if mask & clear == flag {
            mask &= !clear;
        }
    }
    mask
}

fn key_term_to_mask(t: &KeyTerm) -> i32 {
    let mut termmask = 0;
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
    termmask
}

unsafe fn has(d: *const KeyHighlight, index: usize) -> bool {
    // SAFETY: Caller passes a valid `KeyHighlight` pointer and `index < MASKS.len()`.
    unsafe { (*d).present & super::retired::MASKS[index] != 0 }
}
/// # Safety
/// Object strings are NUL-terminated; error and group services follow Native contracts.
pub unsafe extern "C" fn object_to_color(
    value: ApiObject,
    key: *const u8,
    rgb: bool,
    error: *mut ApiError,
) -> i32 {
    // SAFETY: Caller passes a valid `ApiObject`, NUL-terminated `key`, and writable `error`.
    unsafe {
        match value.kind {
            2 => value.data.integer as i32,
            4 => {
                let text = value.data.string;
                let text_bytes = if text.size == 0 || text.data.is_null() {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(text.data, text.size)
                };
                if is_none_color_name(text_bytes) {
                    return -1;
                }
                let color = if rgb {
                    let mut dummy = 0;
                    crate::highlight_group::retired::name_to_color(text.data, &mut dummy)
                } else {
                    crate::highlight_group::retired::name_to_ctermcolor(text.data)
                };
                if color < 0 {
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_hl_dictionary_error(
                        error,
                        0,
                        c"highlight color".as_ptr().cast(),
                        text.data,
                    );
                }
                color
            }
            _ => {
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_hl_dictionary_error(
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
pub unsafe extern "C" fn dict2hlattrs(
    d: *mut KeyHighlight,
    rgb: bool,
    link: *mut i32,
    base: *const HlAttrs,
    error: *mut ApiError,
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
        mask = apply_highlight_flags(mask, &*d, rgb);
        for (short, long, target) in [(19, 20, &mut fg), (21, 22, &mut bg), (23, 24, &mut sp)] {
            let (value, key) = match short {
                19 => {
                    if has(d, short) {
                        ((*d).fg, c"fg")
                    } else {
                        ((*d).foreground, c"foreground")
                    }
                }
                21 => {
                    if has(d, short) {
                        ((*d).bg, c"bg")
                    } else {
                        ((*d).background, c"background")
                    }
                }
                _ => {
                    if has(d, short) {
                        ((*d).sp, c"sp")
                    } else {
                        ((*d).special, c"special")
                    }
                }
            };
            if has(d, short) || has(d, long) {
                *target = object_to_color(value, key.as_ptr().cast(), rgb || short == 23, error);
            }
            if (*error).kind != -1 {
                return empty;
            }
        }
        if has(d, 25) {
            if !(0..=100).contains(&(*d).blend) {
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_hl_dictionary_error(
                    error,
                    2,
                    c"blend".as_ptr().cast(),
                    ptr::null(),
                );
                return empty;
            }
            blend = (*d).blend as i32;
        }
        if has(d, 26) || has(d, 27) {
            if link.is_null() {
                let key = if has(d, 27) { c"link_global" } else { c"link" };
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_hl_dictionary_error(
                    error,
                    3,
                    key.as_ptr().cast(),
                    ptr::null(),
                );
                return empty;
            }
            if has(d, 27) {
                *link = (*d).link_global as i32;
                mask |= 0x4000;
            } else {
                *link = (*d).link as i32;
            }
            if (*error).kind != -1 {
                return empty;
            }
        }
        let provided = has(d, 28);
        if provided {
            let mut t = KeyTerm::default();
            if !super::retired::reovim_hl_cterm_definition(&mut t, (*d).cterm, error) {
                return empty;
            }
            termmask = key_term_to_mask(&t);
        }
        if has(d, 29) {
            termfg = object_to_color((*d).ctermfg, c"ctermfg".as_ptr().cast(), false, error);
            if (*error).kind != -1 {
                return empty;
            }
        }
        if has(d, 30) {
            termbg = object_to_color((*d).ctermbg, c"ctermbg".as_ptr().cast(), false, error);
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
pub unsafe extern "C" fn hlattrs2dict(
    dict: *mut ApiDict,
    attrs: *mut ApiDict,
    value: HlAttrs,
    rgb: bool,
    short: bool,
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

    #[test]
    fn is_none_color_name_matches_empty_and_case_insensitive_none() {
        assert!(is_none_color_name(b""));
        assert!(is_none_color_name(b"NONE"));
        assert!(is_none_color_name(b"none"));
        assert!(is_none_color_name(b"NoNe"));
        assert!(!is_none_color_name(b"NONE1"));
        assert!(!is_none_color_name(b"#ff0000"));
    }

    #[test]
    fn key_term_to_mask_packs_flags_and_last_underline_style_wins() {
        let term = KeyTerm {
            bold: true,
            standout: false,
            strikethrough: true,
            underline: true,
            undercurl: false,
            underdouble: false,
            underdotted: true,
            underdashed: false,
            italic: true,
            reverse: false,
            altfont: false,
            dim: false,
            blink: false,
            conceal: false,
            overline: false,
            nocombine: true,
        };
        let mask = key_term_to_mask(&term);
        assert_ne!(mask & 2, 0); // bold
        assert_ne!(mask & 4, 0); // italic
        assert_ne!(mask & 128, 0); // strikethrough
        assert_ne!(mask & 0x400, 0); // nocombine
        assert_eq!(mask & 0x38, 32); // underdotted replaced underline
    }

    #[test]
    fn empty_key_highlight_key_term_default_and_recursive_guard_safe() {
        let kh = empty_key_highlight();
        assert_eq!(kh.present, 0);
        assert!(!kh.bold && !kh.fallback && !kh.default);
        assert_eq!((kh.link, kh.link_global, kh.blend), (0, 0, 0));
        assert!(kh.cterm.items.is_null());
        assert_eq!(kh.cterm.size, 0);
        assert!(kh.url.data.is_null());
        assert_eq!(kh.url.size, 0);

        let term = KeyTerm::default();
        assert_eq!(key_term_to_mask(&term), 0);

        let base = super::super::namespace_recursive_load();
        {
            let _g1 = super::super::NamespaceRecursiveGuard::enter();
            assert_eq!(super::super::namespace_recursive_load(), base + 1);
            {
                let _g2 = super::super::NamespaceRecursiveGuard::enter();
                assert_eq!(super::super::namespace_recursive_load(), base + 2);
            }
            assert_eq!(super::super::namespace_recursive_load(), base + 1);
        }
        assert_eq!(super::super::namespace_recursive_load(), base);
    }
}
