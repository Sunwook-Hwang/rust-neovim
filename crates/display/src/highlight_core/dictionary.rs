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

fn has(d: &KeyHighlight, index: usize) -> bool {
    d.present & super::retired::MASKS[index] != 0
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
                    // Like the C string, the name ends at its first NUL.
                    let name = text_bytes.split(|&b| b == 0).next().unwrap_or_default();
                    crate::highlight_group::retired::name_to_ctermcolor_bytes(name)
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
#[inline]
fn decode_cterm_color(color: i16) -> i32 {
    if color == 0 { -1 } else { i32::from(color) - 1 }
}

#[inline]
fn encode_cterm_color(color: i32) -> i16 {
    if color == -1 {
        0
    } else {
        color.wrapping_add(1) as i16
    }
}

#[derive(Clone, Copy)]
struct ParsedHighlightColors {
    rgb: bool,
    has_cterm_flags: bool,
    mask: i32,
    termmask: i32,
    fg: i32,
    bg: i32,
    sp: i32,
    blend: i32,
    termfg: i32,
    termbg: i32,
}

fn build_hlattrs(parsed: ParsedHighlightColors) -> HlAttrs {
    let mut result = empty_attrs();
    if parsed.rgb {
        result.rgb_ae_attr = parsed.mask;
        result.rgb_bg_color = parsed.bg;
        result.rgb_fg_color = parsed.fg;
        result.rgb_sp_color = parsed.sp;
        result.hl_blend = parsed.blend;
        result.cterm_bg_color = encode_cterm_color(parsed.termbg);
        result.cterm_fg_color = encode_cterm_color(parsed.termfg);
        result.cterm_ae_attr = if parsed.has_cterm_flags {
            parsed.termmask
        } else {
            parsed.mask
        };
    } else {
        result.cterm_bg_color = encode_cterm_color(parsed.bg);
        result.cterm_fg_color = encode_cterm_color(parsed.fg);
        result.cterm_ae_attr = parsed.mask;
    }
    result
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
    // SAFETY: Caller passes a valid `KeyHighlight` borrowed for this call, plus valid `link`/`base`/`error`.
    unsafe {
        let d: &KeyHighlight = &*d;
        let empty = empty_attrs();
        let b = if base.is_null() { empty } else { *base };
        let (mut fg, mut bg, mut sp, mut blend) =
            (b.rgb_fg_color, b.rgb_bg_color, b.rgb_sp_color, b.hl_blend);
        let mut termfg = decode_cterm_color(b.cterm_fg_color);
        let mut termbg = decode_cterm_color(b.cterm_bg_color);
        let (mut mask, mut termmask) = (b.rgb_ae_attr, b.cterm_ae_attr);
        mask = apply_highlight_flags(mask, d, rgb);
        for (short, long, target) in [(19, 20, &mut fg), (21, 22, &mut bg), (23, 24, &mut sp)] {
            let (value, key) = match short {
                19 => {
                    if has(d, short) {
                        (d.fg, c"fg")
                    } else {
                        (d.foreground, c"foreground")
                    }
                }
                21 => {
                    if has(d, short) {
                        (d.bg, c"bg")
                    } else {
                        (d.background, c"background")
                    }
                }
                _ => {
                    if has(d, short) {
                        (d.sp, c"sp")
                    } else {
                        (d.special, c"special")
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
            if !(0..=100).contains(&d.blend) {
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_hl_dictionary_error(
                    error,
                    2,
                    c"blend".as_ptr().cast(),
                    ptr::null(),
                );
                return empty;
            }
            blend = d.blend as i32;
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
                *link = d.link_global as i32;
                mask |= 0x4000;
            } else {
                *link = d.link as i32;
            }
            if (*error).kind != -1 {
                return empty;
            }
        }
        let provided = has(d, 28);
        if provided {
            let mut t = KeyTerm::default();
            if !super::retired::reovim_hl_cterm_definition(
                ptr::addr_of_mut!(t).cast(),
                d.cterm,
                error,
            ) {
                return empty;
            }
            termmask = key_term_to_mask(&t);
        }
        if has(d, 29) {
            termfg = object_to_color(d.ctermfg, c"ctermfg".as_ptr().cast(), false, error);
            if (*error).kind != -1 {
                return empty;
            }
        }
        if has(d, 30) {
            termbg = object_to_color(d.ctermbg, c"ctermbg".as_ptr().cast(), false, error);
            if (*error).kind != -1 {
                return empty;
            }
        }
        build_hlattrs(ParsedHighlightColors {
            rgb,
            has_cterm_flags: provided,
            mask,
            termmask,
            fg,
            bg,
            sp,
            blend,
            termfg,
            termbg,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HlDictValue {
    Bool(bool),
    Int(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HlDictEntry {
    to_attrs: bool,
    key: &'static ::core::ffi::CStr,
    value: HlDictValue,
}

struct HlDictEntries {
    items: [HlDictEntry; 24],
    len: usize,
}

impl HlDictEntries {
    fn new() -> Self {
        Self {
            items: [HlDictEntry {
                to_attrs: false,
                key: c"",
                value: HlDictValue::Bool(false),
            }; 24],
            len: 0,
        }
    }

    fn push(&mut self, to_attrs: bool, key: &'static ::core::ffi::CStr, value: HlDictValue) {
        debug_assert!(self.len < self.items.len());
        self.items[self.len] = HlDictEntry {
            to_attrs,
            key,
            value,
        };
        self.len += 1;
    }

    fn as_slice(&self) -> &[HlDictEntry] {
        &self.items[..self.len]
    }
}

/// Hands each `hlattrs2dict` entry of `value` to `add`, in the order of the dictionary.
#[inline(always)]
fn for_each_hlattrs_entry(
    value: HlAttrs,
    rgb: bool,
    short: bool,
    mut add: impl FnMut(bool, &'static ::core::ffi::CStr, HlDictValue),
) {
    let mask = if rgb {
        value.rgb_ae_attr
    } else {
        value.cterm_ae_attr
    };
    let names = if mask == 0 { 0 } else { 15 };
    for (i, (&flag, &name)) in FLAGS[..names].iter().zip(&FLAG_NAMES).enumerate() {
        let selected = if matches!(i, 3..=7) {
            mask & 0x38 == flag
        } else {
            mask & flag != 0
        };
        if selected {
            add(true, name, HlDictValue::Bool(true));
        }
    }
    if mask & 0x400 != 0 {
        add(true, c"nocombine", HlDictValue::Bool(true));
    }
    if rgb {
        for (color, small, long) in [
            (value.rgb_fg_color, c"fg", c"foreground"),
            (value.rgb_bg_color, c"bg", c"background"),
            (value.rgb_sp_color, c"sp", c"special"),
        ] {
            if color != -1 {
                add(
                    false,
                    if short { small } else { long },
                    HlDictValue::Int(i64::from(color)),
                );
            }
        }
        if mask & 0x1000 != 0 {
            add(false, c"fg_indexed", HlDictValue::Bool(true));
        }
        if mask & 0x800 != 0 {
            add(false, c"bg_indexed", HlDictValue::Bool(true));
        }
    } else {
        if value.cterm_fg_color != 0 {
            add(
                false,
                if short { c"ctermfg" } else { c"foreground" },
                HlDictValue::Int(i64::from(value.cterm_fg_color) - 1),
            );
        }
        if value.cterm_bg_color != 0 {
            add(
                false,
                if short { c"ctermbg" } else { c"background" },
                HlDictValue::Int(i64::from(value.cterm_bg_color) - 1),
            );
        }
    }
    if value.hl_blend > -1 && (rgb || !short) {
        add(false, c"blend", HlDictValue::Int(i64::from(value.hl_blend)));
    }
}

fn collect_hlattrs_entries(value: HlAttrs, rgb: bool, short: bool) -> HlDictEntries {
    let mut entries = HlDictEntries::new();
    for_each_hlattrs_entry(value, rgb, short, |to_attrs, key, value| {
        entries.push(to_attrs, key, value);
    });
    entries
}

impl HlDictValue {
    fn pair(self, key: &'static ::core::ffi::CStr) -> ApiPair {
        let value = match self {
            Self::Bool(b) => boolean(b),
            Self::Int(i) => integer(i),
        };
        pair(key, value)
    }
}

/// The `hlattrs2dict` pairs of `value` as one flat dictionary; keys borrow static text.
pub fn hlattrs_pairs(value: HlAttrs, rgb: bool, short: bool) -> impl Iterator<Item = ApiPair> {
    let entries = collect_hlattrs_entries(value, rgb, short);
    let len = entries.len;
    entries
        .items
        .into_iter()
        .take(len)
        .map(|e| e.value.pair(e.key))
}

/// Writes the entries of `value` straight into the slots of the dictionary, the flags into those of
/// `attrs_target` when there is one.
fn write_hlattrs_to_slices(
    value: HlAttrs,
    rgb: bool,
    short: bool,
    (dict_slots, dict_size): HlDictSlots<'_>,
    mut attrs_target: Option<HlDictSlots<'_>>,
) {
    for_each_hlattrs_entry(value, rgb, short, |to_attrs, key, value| {
        let (slots, size) = match &mut attrs_target {
            Some((slots, size)) if to_attrs => (&mut **slots, &mut **size),
            _ => (&mut *dict_slots, &mut *dict_size),
        };
        slots[*size].write(value.pair(key));
        *size += 1;
    });
}

/// The slots of a dictionary with room for the entries, and how many are taken.
type HlDictSlots<'a> = (&'a mut [mem::MaybeUninit<ApiPair>], &'a mut usize);

/// # Safety
/// Dictionaries provide Native capacity24; output keys borrow static text.
pub unsafe extern "C" fn hlattrs2dict(
    dict: *mut ApiDict,
    attrs: *mut ApiDict,
    value: HlAttrs,
    rgb: bool,
    short: bool,
) {
    // SAFETY: Caller passes live `ApiDict` pointers with capacity >= 24.
    unsafe {
        let dict_ref = &mut *dict;
        let dict_slots = if dict_ref.capacity == 0 || dict_ref.items.is_null() {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(
                dict_ref.items.cast::<mem::MaybeUninit<ApiPair>>(),
                dict_ref.capacity,
            )
        };
        let attrs_target = if attrs.is_null() || attrs == dict {
            None
        } else {
            let attrs_ref = &mut *attrs;
            let attrs_slots = if attrs_ref.capacity == 0 || attrs_ref.items.is_null() {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(
                    attrs_ref.items.cast::<mem::MaybeUninit<ApiPair>>(),
                    attrs_ref.capacity,
                )
            };
            Some((attrs_slots, &mut attrs_ref.size))
        };
        debug_assert!(
            dict_slots.len() >= 24 && attrs_target.as_ref().is_none_or(|(s, _)| s.len() >= 24)
        );
        write_hlattrs_to_slices(
            value,
            rgb,
            short,
            (dict_slots, &mut dict_ref.size),
            attrs_target,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hlattrs2dict_emits_expected_rgb_and_cterm_entries() {
        let mut attrs = empty_attrs();
        attrs.rgb_ae_attr = FLAGS[1]; // bold
        attrs.rgb_fg_color = 0x112233;
        attrs.hl_blend = 25;
        attrs.cterm_ae_attr = FLAGS[2]; // italic
        attrs.cterm_fg_color = 4; // color 3
        attrs.cterm_bg_color = 1; // color 0

        let rgb_entries = collect_hlattrs_entries(attrs, true, true);
        assert_eq!(
            rgb_entries.as_slice(),
            [
                HlDictEntry {
                    to_attrs: true,
                    key: c"bold",
                    value: HlDictValue::Bool(true),
                },
                HlDictEntry {
                    to_attrs: false,
                    key: c"fg",
                    value: HlDictValue::Int(0x112233),
                },
                HlDictEntry {
                    to_attrs: false,
                    key: c"blend",
                    value: HlDictValue::Int(25),
                },
            ]
        );

        let cterm_entries = collect_hlattrs_entries(attrs, false, true);
        assert_eq!(
            cterm_entries.as_slice(),
            [
                HlDictEntry {
                    to_attrs: true,
                    key: c"italic",
                    value: HlDictValue::Bool(true),
                },
                HlDictEntry {
                    to_attrs: false,
                    key: c"ctermfg",
                    value: HlDictValue::Int(3),
                },
                HlDictEntry {
                    to_attrs: false,
                    key: c"ctermbg",
                    value: HlDictValue::Int(0),
                },
            ]
        );
    }

    #[test]
    fn build_hlattrs_and_cterm_codecs_roundtrip() {
        assert_eq!(decode_cterm_color(0), -1);
        assert_eq!(decode_cterm_color(1), 0);
        assert_eq!(decode_cterm_color(256), 255);
        assert_eq!(encode_cterm_color(-1), 0);
        assert_eq!(encode_cterm_color(0), 1);
        assert_eq!(encode_cterm_color(255), 256);

        let rgb_attrs = build_hlattrs(ParsedHighlightColors {
            rgb: true,
            has_cterm_flags: false,
            mask: FLAGS[1],
            termmask: 0,
            fg: 0x010203,
            bg: -1,
            sp: 0x040506,
            blend: 15,
            termfg: 5,
            termbg: -1,
        });
        assert_eq!(rgb_attrs.rgb_ae_attr, FLAGS[1]);
        assert_eq!(rgb_attrs.cterm_ae_attr, FLAGS[1]);
        assert_eq!(rgb_attrs.rgb_fg_color, 0x010203);
        assert_eq!(rgb_attrs.rgb_bg_color, -1);
        assert_eq!(rgb_attrs.rgb_sp_color, 0x040506);
        assert_eq!(rgb_attrs.hl_blend, 15);
        assert_eq!(rgb_attrs.cterm_fg_color, 6);
        assert_eq!(rgb_attrs.cterm_bg_color, 0);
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

    #[test]
    fn write_hlattrs_to_slices_routes_flat_and_split_entries() {
        let mut attrs = empty_attrs();
        attrs.rgb_ae_attr = FLAGS[1] | FLAGS[2]; // bold + italic (2 attr entries)
        attrs.rgb_fg_color = 0x112233; // 1 color entry
        attrs.hl_blend = 25; // 1 blend entry

        let mut flat_slots = [const { mem::MaybeUninit::<ApiPair>::uninit() }; 24];
        let mut flat_size = 0;
        write_hlattrs_to_slices(attrs, true, true, (&mut flat_slots, &mut flat_size), None);
        assert_eq!(flat_size, 4);

        let mut dict_slots = [const { mem::MaybeUninit::<ApiPair>::uninit() }; 24];
        let mut dict_size = 0;
        let mut attr_slots = [const { mem::MaybeUninit::<ApiPair>::uninit() }; 24];
        let mut attr_size = 0;
        write_hlattrs_to_slices(
            attrs,
            true,
            true,
            (&mut dict_slots, &mut dict_size),
            Some((&mut attr_slots, &mut attr_size)),
        );
        assert_eq!(dict_size, 2);
        assert_eq!(attr_size, 2);
    }
}
