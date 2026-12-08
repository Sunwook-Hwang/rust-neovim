//! Highlight groups borrow native arrays, maps and namespace callbacks.
pub mod boundary;
use reovim_storage::highlight_init_tables as init_tables;
pub mod retired;
use crate::garray::{self, GArray};
use crate::value::abi_types::ScriptContext;
use core::ffi::c_void;
use core::{mem, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Group {
    pub name: *mut u8,
    pub uppercase_name: *mut u8,
    pub cleared: bool,
    pub attr: i32,
    pub link: i32,
    pub default_link: i32,
    pub set: i32,
    pub default_context: ScriptContext,
    pub script_context: ScriptContext,
    pub cterm: i32,
    pub cterm_fg: i32,
    pub cterm_bg: i32,
    pub cterm_bold: bool,
    pub gui: i32,
    pub rgb_fg: i32,
    pub rgb_bg: i32,
    pub rgb_sp: i32,
    pub rgb_fg_index: i32,
    pub rgb_bg_index: i32,
    pub rgb_sp_index: i32,
    pub blend: i32,
    pub parent: i32,
}
impl Group {
    pub(crate) const fn zeroed() -> Self {
        let zero_ctx = ScriptContext {
            id: 0,
            sequence: 0,
            line: 0,
            channel: 0,
        };
        Self {
            name: ptr::null_mut(),
            uppercase_name: ptr::null_mut(),
            cleared: false,
            attr: 0,
            link: 0,
            default_link: 0,
            set: 0,
            default_context: zero_ctx,
            script_context: zero_ctx,
            cterm: 0,
            cterm_fg: 0,
            cterm_bg: 0,
            cterm_bold: false,
            gui: 0,
            rgb_fg: 0,
            rgb_bg: 0,
            rgb_sp: 0,
            rgb_fg_index: 0,
            rgb_bg_index: 0,
            rgb_sp_index: 0,
            blend: 0,
            parent: 0,
        }
    }

    pub(crate) fn same_fields(&self, other: &Self) -> bool {
        self.name == other.name
            && self.uppercase_name == other.uppercase_name
            && self.cleared == other.cleared
            && self.attr == other.attr
            && self.link == other.link
            && self.default_link == other.default_link
            && self.set == other.set
            && self.default_context.id == other.default_context.id
            && self.default_context.sequence == other.default_context.sequence
            && self.default_context.line == other.default_context.line
            && self.default_context.channel == other.default_context.channel
            && self.script_context.id == other.script_context.id
            && self.script_context.sequence == other.script_context.sequence
            && self.script_context.line == other.script_context.line
            && self.script_context.channel == other.script_context.channel
            && self.cterm == other.cterm
            && self.cterm_fg == other.cterm_fg
            && self.cterm_bg == other.cterm_bg
            && self.cterm_bold == other.cterm_bold
            && self.gui == other.gui
            && self.rgb_fg == other.rgb_fg
            && self.rgb_bg == other.rgb_bg
            && self.rgb_sp == other.rgb_sp
            && self.rgb_fg_index == other.rgb_fg_index
            && self.rgb_bg_index == other.rgb_bg_index
            && self.rgb_sp_index == other.rgb_sp_index
            && self.blend == other.blend
            && self.parent == other.parent
    }
}
#[repr(C)]
pub struct ColorName {
    pub name: *const u8,
    pub color: i32,
}
pub const COLORS_COUNT: usize = 708;
pub(crate) use host::*;
pub use host::{colors, inactive_attributes, include_default, normal_bg, user_attributes};
pub(crate) mod host {
    pub use super::retired::host_fns::*;
    use super::*;
    #[inline(always)]
    pub(crate) fn groups_len() -> i32 {
        retired::groups_len()
    }
    #[inline(always)]
    pub(crate) fn get_group(index: i32) -> Group {
        retired::get_group(index)
    }
    #[inline(always)]
    pub(crate) fn set_group(index: i32, value: Group) {
        retired::set_group(index, value);
    }
    #[inline(always)]
    pub(crate) fn update_group<R>(index: i32, f: impl FnOnce(&mut Group) -> R) -> R {
        retired::update_group(index, f)
    }
    #[inline(always)]
    pub(crate) fn push_group(value: Group) -> i32 {
        retired::push_group(value)
    }
    #[inline(always)]
    pub(crate) fn ensure_group_len(min_len: usize) {
        retired::ensure_group_len(min_len);
    }
    #[inline(always)]
    pub(crate) fn truncate_groups(len: usize) {
        retired::truncate_groups(len);
    }
    #[inline(always)]
    pub(crate) fn normal_fg() -> *const i32 {
        crate::startup::globals_retired::normal_fg
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn normal_bg() -> *const i32 {
        crate::startup::globals_retired::normal_bg
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn colors() -> *const ColorName {
        (&raw const retired::color_name_table).cast::<ColorName>()
    }
    #[inline(always)]
    pub fn include_default() -> *const i32 {
        crate::startup::globals_retired::include_default
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn background() -> *const *mut u8 {
        crate::startup::globals_retired::p_bg
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn user_attributes() -> *mut i32 {
        crate::startup::globals_retired::highlight_user.get().cast()
    }
    #[inline(always)]
    pub fn inactive_attributes() -> *mut i32 {
        crate::startup::globals_retired::highlight_stlnc
            .get()
            .cast()
    }
}
fn set_background(dark: bool) {
    let name = if dark { c"dark" } else { c"light" };
    let value = crate::options::OptionValue {
        kind: 2,
        data: crate::options::OptionData {
            string: crate::options::OptionString {
                data: name.as_ptr().cast_mut().cast(),
                size: name.to_bytes().len(),
            },
        },
    };
    // SAFETY: `name` is a static NUL-terminated string and `'background'` option is updated on the main thread.
    unsafe {
        crate::options::reovim_set_option_value_give_err(host::background_index(), value, 0);
    }
}
fn group_error(kind: i32) {
    if !(0..4).contains(&kind) {
        std::process::abort();
    }
    // SAFETY: `kind` is bounds-checked to `0..4`, matching `host::error_texts()`.
    unsafe {
        if kind == 1 {
            crate::message::reovim_msg_source(crate::message::host::warning_highlight());
        }
        let text = *host::error_texts().add(kind as usize);
        crate::message::reovim_emsg(text);
    }
}
fn command_error(kind: i32, text: Option<&core::ffi::CStr>) {
    if !(0..14).contains(&kind) {
        std::process::abort();
    }
    // SAFETY: `kind` is bounds-checked to `0..14`, matching `host::command_error_texts()`.
    unsafe {
        let format = *host::command_error_texts().add(kind as usize);
        if matches!(kind, 3 | 5 | 10 | 11) {
            crate::message::reovim_emsg(format);
        } else {
            let ptr = text.map_or(ptr::null(), |s| s.as_ptr().cast());
            crate::message::typed_error(format, ptr, false);
        }
    }
}
fn lookup_slice(name: &[u8]) -> i32 {
    if name.is_empty() || name.len() > 200 {
        return 0;
    }
    // Group names are almost always short: zero a 32-byte buffer instead of 201 bytes.
    let mut short = [0u8; 32];
    let mut long;
    let upper: &mut [u8] = if name.len() < short.len() {
        &mut short
    } else {
        long = [0u8; 201];
        &mut long
    };
    for (dst, &src) in upper.iter_mut().zip(name) {
        *dst = src.to_ascii_uppercase();
    }
    host::lookup_name(&upper[..name.len()])
}

pub unsafe extern "C" fn lookup(name: *const u8, len: usize) -> i32 {
    if len == 0 || len > 200 {
        return 0;
    }
    // SAFETY: Caller guarantees `name` has `len` readable bytes when `len` is in `1..=200`.
    let bytes = unsafe { core::slice::from_raw_parts(name, len) };
    lookup_slice(bytes)
}
/// # Safety
/// Name has len readable bytes, host points to the native highlight map.
pub use self::lookup as reovim_syn_name2id_len;
/// # Safety
/// Index names a live native highlight group.
pub unsafe extern "C" fn reovim_highlight_clear(index: i32) {
    host::update_group(index, |g| {
        g.cleared = true;
        g.attr = 0;
        g.cterm = 0;
        g.cterm_bold = false;
        g.cterm_fg = 0;
        g.cterm_bg = 0;
        g.gui = 0;
        g.rgb_fg = -1;
        g.rgb_bg = -1;
        g.rgb_sp = -1;
        g.rgb_fg_index = -1;
        g.rgb_bg_index = -1;
        g.rgb_sp_index = -1;
        g.blend = -1;
        g.link = g.default_link;
        g.script_context = g.default_context;
    });
}
pub unsafe extern "C" fn add_group(name: *const u8, len: usize) -> i32 {
    // SAFETY: Caller provides `name[..len]` readable bytes; highlight name arena is live.
    unsafe {
        let bytes = if len == 0 {
            b"".as_slice()
        } else {
            core::slice::from_raw_parts(name, len)
        };
        for &c in bytes {
            if !crate::unicode::reovim_isprint(
                c as i32,
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
            ) {
                group_error(0);
                return 0;
            } else if !c.is_ascii_alphanumeric() && !matches!(c, b'_' | b'.' | b'@' | b'-') {
                group_error(1);
                return 0;
            }
        }
        let mut parent = 0;
        if bytes.len() > 1
            && bytes[0] == b'@'
            && let Some(i) = bytes.iter().rposition(|&b| b == b'.')
        {
            parent = check_group(name, i);
        }
        if host::groups_len() >= 20000 {
            group_error(2);
            return 0;
        }
        let mut g = Group::zeroed();
        g.name = crate::allocation::reovim_arena_memdupz(host::name_arena(), name, len);
        g.rgb_fg = -1;
        g.rgb_bg = -1;
        g.rgb_sp = -1;
        g.rgb_fg_index = -1;
        g.rgb_bg_index = -1;
        g.rgb_sp_index = -1;
        g.blend = -1;
        g.uppercase_name = crate::allocation::reovim_arena_allocz(host::name_arena(), len);
        g.parent = parent;
        g.cleared = true;
        crate::text::reovim_text_upper(g.uppercase_name, name, len, false);
        let upper_bytes = core::slice::from_raw_parts(g.uppercase_name, len);
        let id = host::push_group(g);
        host::put_name(upper_bytes, id);
        id
    }
}
/// # Safety
/// Name has len readable bytes and host points to native highlight storage.
pub use self::add_group as reovim_syn_add_group;
pub unsafe extern "C" fn check_group(name: *const u8, len: usize) -> i32 {
    if len > 200 {
        group_error(3);
        return 0;
    }
    // SAFETY: Caller provides `name[..len]` readable bytes and live highlight tables.
    unsafe {
        let id = lookup(name, len);
        if id == 0 { add_group(name, len) } else { id }
    }
}
/// # Safety
/// Name has len readable bytes and host points to native highlight storage.
pub use self::check_group as reovim_syn_check_group;
pub unsafe extern "C" fn final_id(namespace: *mut i32, id: *mut i32) -> bool {
    // SAFETY: Caller supplies writable `namespace` and `id` pointers; namespace table is live.
    unsafe {
        let mut current = *id;
        let mut used = false;
        let total = host::groups_len();
        if current > total || current < 1 {
            *id = 0;
            return false;
        }
        for _ in 0..100 {
            let g = host::get_group(current - 1);
            let check =
                crate::highlight::core::namespace::ns_get_hl(namespace, current, true, g.set != 0);
            if check == 0 {
                *id = current;
                return true;
            } else if check > 0 {
                used = true;
                current = check;
                continue;
            }
            if g.link > 0 && g.link <= total {
                current = g.link;
            } else if g.cleared && g.parent > 0 {
                current = g.parent;
            } else {
                break;
            }
        }
        *id = current;
        used
    }
}
/// # Safety
/// Output pointers are writable; host references the active namespace state.
pub use self::final_id as reovim_syn_ns_get_final_id;
/// # Safety
/// ID resolves to a native group; optional and host reference live editor storage.
pub unsafe extern "C" fn reovim_syn_ns_id2attr(
    mut namespace: i32,
    mut id: i32,
    optional: *mut bool,
) -> i32 {
    // SAFETY: Caller provides writable `optional` pointer; `id` resolves to a valid group.
    unsafe {
        if final_id(&mut namespace, &mut id) {
            *optional = false;
        }
        let g = host::get_group(id - 1);
        let attr =
            crate::highlight::core::namespace::ns_get_hl(&mut namespace, id, false, g.set != 0);
        if attr >= 0 || (*optional && namespace > 0) {
            attr
        } else {
            g.attr
        }
    }
}
/// # Safety
/// Host references mutable native groups and normal colors.
pub unsafe extern "C" fn reovim_highlight_attr_set_all() {
    // SAFETY: Normal foreground/background pointers are initialized editor globals.
    unsafe {
        let normal_fg = *host::normal_fg();
        let normal_bg = *host::normal_bg();
        let mut index = 0;
        while index < host::groups_len() {
            host::update_group(index, |g| {
                if g.rgb_bg_index == -3 {
                    g.rgb_bg = normal_fg;
                } else if g.rgb_bg_index == -4 {
                    g.rgb_bg = normal_bg;
                }
                if g.rgb_fg_index == -3 {
                    g.rgb_fg = normal_fg;
                } else if g.rgb_fg_index == -4 {
                    g.rgb_fg = normal_bg;
                }
                if g.rgb_sp_index == -3 {
                    g.rgb_sp = normal_fg;
                } else if g.rgb_sp_index == -4 {
                    g.rgb_sp = normal_bg;
                }
            });
            set_attr(index);
            index += 1;
        }
    }
}
fn find_cterm_color_index(name: &[u8]) -> Option<usize> {
    retired::CTERM_COLOR_NAMES
        .iter()
        .rposition(|entry| entry.eq_ignore_ascii_case(name))
}

/// # Safety
/// Name is NUL-terminated; host references native color names and terminal lookup.
pub unsafe extern "C" fn reovim_name_to_ctermcolor(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated color name and `terminal_colors()` points to initialized `t_colors`.
    let (name_bytes, terminal_colors) = unsafe {
        (
            core::ffi::CStr::from_ptr(name.cast()).to_bytes(),
            *host::terminal_colors(),
        )
    };
    let Some(i) = find_cterm_color_index(name_bytes) else {
        return -1;
    };
    lookup_color_safe(i, false, terminal_colors).0
}
#[inline]
fn cmp_ascii_ignore_case(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
    for (&x, &y) in a.iter().zip(b.iter()) {
        let ord = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
        if ord != core::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

fn parse_hex_rgb(bytes: &[u8]) -> Option<i32> {
    let hex = bytes.strip_prefix(b"#")?;
    if hex.len() != 6 {
        return None;
    }
    let mut value = 0i32;
    for &c in hex {
        let digit = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => return None,
        };
        value = value * 16 + i32::from(digit);
    }
    Some(value)
}

fn resolve_special_or_hex_color(name: &[u8], normal_fg: i32, normal_bg: i32) -> Option<(i32, i32)> {
    if let Some(rgb) = parse_hex_rgb(name) {
        return Some((rgb, -2));
    }
    if name.eq_ignore_ascii_case(b"bg") || name.eq_ignore_ascii_case(b"background") {
        return Some((normal_bg, -4));
    }
    if name.eq_ignore_ascii_case(b"fg") || name.eq_ignore_ascii_case(b"foreground") {
        return Some((normal_fg, -3));
    }
    None
}

/// # Safety
/// Name is NUL-terminated, index is writable and host references native colors.
pub unsafe extern "C" fn reovim_name_to_color(name: *const u8, index: *mut i32) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated name, writable `index`, and live host globals.
    unsafe {
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        if let Some((color, color_idx)) =
            resolve_special_or_hex_color(name_bytes, *host::normal_fg(), *host::normal_bg())
        {
            *index = color_idx;
            return color;
        }
        let mut low = 0;
        let mut high = retired::color_name_table.len() - 1;
        while low < high {
            let mid = (low + high) / 2;
            let entry = &retired::color_name_table[mid];
            let table_name = core::ffi::CStr::from_ptr(entry.name.cast()).to_bytes();
            match cmp_ascii_ignore_case(name_bytes, table_name) {
                core::cmp::Ordering::Less => high = mid,
                core::cmp::Ordering::Greater => low = mid + 1,
                core::cmp::Ordering::Equal => {
                    *index = mid as i32;
                    return entry.color;
                }
            }
        }
        *index = -1;
        -1
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorIndexTarget {
    TableIndex(usize),
    None,
    Fg,
    Bg,
    Hex,
    Invalid,
}

fn classify_color_index(index: i32) -> ColorIndexTarget {
    if index >= 0 {
        ColorIndexTarget::TableIndex(index as usize)
    } else {
        match index {
            -1 => ColorIndexTarget::None,
            -2 => ColorIndexTarget::Hex,
            -3 => ColorIndexTarget::Fg,
            -4 => ColorIndexTarget::Bg,
            _ => ColorIndexTarget::Invalid,
        }
    }
}

/// # Safety
/// Hex buffer has eight writable bytes; nonnegative index names a native color.
pub unsafe extern "C" fn reovim_coloridx_to_name(
    index: i32,
    value: i32,
    hex: *mut u8,
) -> *const u8 {
    // SAFETY: Nonnegative `index` is within `host::colors()`; `hex` has 8 writable bytes for `-2`.
    unsafe {
        match classify_color_index(index) {
            ColorIndexTarget::TableIndex(i) => retired::color_name_table[i].name,
            ColorIndexTarget::None => ptr::null(),
            ColorIndexTarget::Fg => c"fg".as_ptr().cast(),
            ColorIndexTarget::Bg => c"bg".as_ptr().cast(),
            ColorIndexTarget::Hex => {
                let encoded = host::format_hex_bytes(value);
                ptr::copy_nonoverlapping(encoded.as_ptr(), hex, encoded.len());
                hex
            }
            ColorIndexTarget::Invalid => std::process::abort(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HighlightCompletionEntry {
    Group(i32),
    Cleared,
    Keyword(&'static core::ffi::CStr),
    End,
}

fn classify_highlight_completion_entry(
    index: i32,
    count: i32,
    skip_cleared: bool,
    group_cleared: bool,
    include_none: i32,
    include_default: i32,
    include_link: i32,
) -> HighlightCompletionEntry {
    if index < 0 {
        return HighlightCompletionEntry::End;
    }
    if index < count {
        return if skip_cleared && group_cleared {
            HighlightCompletionEntry::Cleared
        } else {
            HighlightCompletionEntry::Group(index)
        };
    }
    if index == count && include_none != 0 {
        HighlightCompletionEntry::Keyword(c"none")
    } else if index == count + include_none && include_default != 0 {
        HighlightCompletionEntry::Keyword(c"default")
    } else if index == count + include_none + include_default && include_link != 0 {
        HighlightCompletionEntry::Keyword(c"link")
    } else if index == count + include_none + include_default + 1 && include_link != 0 {
        HighlightCompletionEntry::Keyword(c"clear")
    } else {
        HighlightCompletionEntry::End
    }
}

/// # Safety
/// Host points to native completion state and the native highlight group array.
pub unsafe extern "C" fn reovim_get_highlight_name_ext(
    _expand: *mut c_void,
    index: i32,
    skip_cleared: bool,
) -> *const u8 {
    // SAFETY: Host globals and highlight group table are initialized.
    unsafe {
        let count = host::groups_len();
        let group_cleared = index >= 0 && index < count && host::get_group(index).cleared;
        match classify_highlight_completion_entry(
            index,
            count,
            skip_cleared,
            group_cleared,
            reovim_base::editor_globals::include_none(),
            *host::include_default(),
            reovim_base::editor_globals::include_link(),
        ) {
            HighlightCompletionEntry::Group(i) => host::get_group(i).name,
            HighlightCompletionEntry::Cleared => c"".as_ptr().cast(),
            HighlightCompletionEntry::Keyword(kw) => kw.as_ptr().cast(),
            HighlightCompletionEntry::End => ptr::null(),
        }
    }
}
fn lookup_color_safe(index: usize, foreground: bool, terminal_colors: i32) -> (i32, Option<i32>) {
    let Some(&base) = host::numbers_16().get(index) else {
        return (-1, None);
    };
    if base < 0 {
        return (-1, None);
    }
    let mut color = base;
    let mut bold = None;
    match terminal_colors {
        8 => {
            color = host::numbers_8().get(index).copied().unwrap_or(base);
            if foreground {
                bold = Some(i32::from(color & 8 != 0));
            }
            color &= 7;
        }
        16 => color = host::numbers_8().get(index).copied().unwrap_or(base),
        88 => color = host::numbers_88().get(index).copied().unwrap_or(base),
        colors if colors >= 256 => color = host::numbers_256().get(index).copied().unwrap_or(base),
        _ => (),
    }
    (color, bold)
}

/// # Safety
/// Index is within the native terminal color tables; bold is writable.
pub unsafe extern "C" fn reovim_lookup_color(index: i32, foreground: bool, bold: *mut i32) -> i32 {
    // SAFETY: `terminal_colors()` points to initialized global `t_colors` and `bold` is writable when set.
    unsafe {
        let (color, bold_flag) =
            lookup_color_safe(index as usize, foreground, *host::terminal_colors());
        if let Some(flag) = bold_flag {
            *bold = flag;
        }
        color
    }
}
/// # Safety
/// Index names a live native group; color/index are writable native slots.
pub unsafe extern "C" fn reovim_set_gui_color(
    index: i32,
    initialize: bool,
    arg: *const u8,
    color: *mut i32,
    color_index: *mut i32,
) -> bool {
    let blocked = host::update_group(index, |g| {
        if initialize && g.set & 4 != 0 {
            true
        } else {
            if !initialize {
                g.set |= 4;
            }
            false
        }
    });
    if blocked {
        return false;
    }
    // SAFETY: Caller passes valid NUL-terminated `arg` and writable `color`/`color_index`.
    unsafe {
        let old_color = *color;
        let old_index = *color_index;
        if core::ffi::CStr::from_ptr(arg.cast()).to_bytes() != b"NONE" {
            *color = reovim_name_to_color(arg, color_index);
        } else {
            *color = -1;
            *color_index = -1;
        }
        *color != old_color || *color_index != old_index
    }
}
pub unsafe extern "C" fn set_attr(index: i32) {
    let g = host::get_group(index);
    let attrs = crate::highlight::HlAttrs {
        rgb_ae_attr: g.gui,
        cterm_ae_attr: g.cterm,
        rgb_fg_color: if g.rgb_fg_index != -1 { g.rgb_fg } else { -1 },
        rgb_bg_color: if g.rgb_bg_index != -1 { g.rgb_bg } else { -1 },
        rgb_sp_color: if g.rgb_sp_index != -1 { g.rgb_sp } else { -1 },
        cterm_fg_color: g.cterm_fg as i16,
        cterm_bg_color: g.cterm_bg as i16,
        hl_blend: g.blend,
        url: -1,
    };
    // SAFETY: Main-thread highlight attribute registration and mode-info notification.
    let attr = unsafe { crate::highlight::core::hl_get_syn_attr(0, index + 1, attrs) };
    host::update_group(index, |slot| slot.attr = attr);
    // SAFETY: Checks cursor highlight usage and updates UI mode info on main thread.
    unsafe {
        if cursor_uses_group(index + 1) {
            crate::upcalls_l6_ui::reovim_upcall_l6u_mode_info_set();
        }
    }
}
/// # Safety
/// Index names a live native highlight group.
pub use set_attr as reovim_set_hl_attr;
fn has_highlight_attr(attr: i32, flag: i32) -> bool {
    if flag & 0x38 != 0 {
        attr & 0x38 == flag
    } else {
        attr & flag != 0
    }
}

/// # Safety
/// Host points to native highlight groups.
pub unsafe extern "C" fn reovim_highlight_has_attr(id: i32, flag: i32, mode: i32) -> *const u8 {
    if id <= 0 || id > host::groups_len() {
        return ptr::null();
    }
    let g = host::get_group(id - 1);
    let attr = if mode == b'g' as i32 { g.gui } else { g.cterm };
    if has_highlight_attr(attr, flag) {
        c"1".as_ptr().cast()
    } else {
        ptr::null()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HighlightColorChannel {
    Fg,
    Bg,
    Sp,
    Font,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HighlightColorQuery {
    channel: HighlightColorChannel,
    prefer_hex: bool,
}

fn parse_highlight_color_query(what: &[u8]) -> Option<HighlightColorQuery> {
    let prefix = what.get(..2)?;
    let channel = if prefix.eq_ignore_ascii_case(b"fg") {
        HighlightColorChannel::Fg
    } else if prefix.eq_ignore_ascii_case(b"bg") {
        HighlightColorChannel::Bg
    } else if prefix.eq_ignore_ascii_case(b"sp") {
        HighlightColorChannel::Sp
    } else if what
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"font"))
    {
        HighlightColorChannel::Font
    } else {
        return None;
    };
    Some(HighlightColorQuery {
        channel,
        prefer_hex: what.get(2) == Some(&b'#'),
    })
}

/// # Safety
/// What is NUL-terminated; host points to native colors, groups and scratch storage.
pub unsafe extern "C" fn reovim_highlight_color(id: i32, what: *const u8, mode: i32) -> *const u8 {
    // SAFETY: `what` is a valid NUL-terminated query string; highlight group table is live.
    unsafe {
        if id <= 0 || id > host::groups_len() {
            return ptr::null();
        }
        let what_bytes = core::ffi::CStr::from_ptr(what.cast()).to_bytes();
        let Some(query) = parse_highlight_color_query(what_bytes) else {
            return ptr::null();
        };
        let g = host::get_group(id - 1);
        if mode == b'g' as i32 {
            if query.prefer_hex && crate::upcalls_l6_ui::reovim_upcall_l6u_rgb_attached() {
                let color = match query.channel {
                    HighlightColorChannel::Fg => g.rgb_fg,
                    HighlightColorChannel::Sp => g.rgb_sp,
                    HighlightColorChannel::Bg | HighlightColorChannel::Font => g.rgb_bg,
                };
                if !(0..=0xffffff).contains(&color) {
                    return ptr::null();
                }
                let encoded = host::format_hex_bytes(color);
                ptr::copy_nonoverlapping(encoded.as_ptr(), host::color_scratch(), encoded.len());
                return host::color_scratch();
            }
            let (index, value) = match query.channel {
                HighlightColorChannel::Fg => (g.rgb_fg_index, g.rgb_fg),
                HighlightColorChannel::Sp => (g.rgb_sp_index, g.rgb_sp),
                HighlightColorChannel::Bg | HighlightColorChannel::Font => {
                    (g.rgb_bg_index, g.rgb_bg)
                }
            };
            return reovim_coloridx_to_name(index, value, host::color_scratch());
        }
        if matches!(
            query.channel,
            HighlightColorChannel::Font | HighlightColorChannel::Sp
        ) {
            return ptr::null();
        }
        if mode == b'c' as i32 {
            let color = (if query.channel == HighlightColorChannel::Fg {
                g.cterm_fg
            } else {
                g.cterm_bg
            }) - 1;
            if color < 0 {
                return ptr::null();
            }
            let mut scratch = [0u8; 20];
            let len = host::format_number_bytes(color, &mut scratch);
            ptr::copy_nonoverlapping(scratch.as_ptr(), host::color_scratch(), len);
            return host::color_scratch();
        }
        ptr::null()
    }
}
/// # Safety
/// Native array has room for the temporary groups and table output entry.
pub unsafe extern "C" fn reovim_combine_stl_hlt(
    id: i32,
    status: i32,
    alternate: i32,
    count: i32,
    index: i32,
    hlf: i32,
    table: *mut i32,
) {
    // SAFETY: `table` is writable at `index` and `host::highlight_attrs()` is valid at `hlf`.
    unsafe {
        let mut destination = if alternate == 0 {
            let mut g = Group::zeroed();
            let hlf_attr = *host::highlight_attrs().add(hlf as usize);
            g.cterm = hlf_attr;
            g.gui = hlf_attr;
            g
        } else {
            host::get_group(alternate - 1)
        };
        destination.link = 0;
        let source = host::get_group(id - 1);
        let base = host::get_group(status - 1);
        destination.cterm ^= source.cterm ^ base.cterm;
        if source.cterm_fg != base.cterm_fg {
            destination.cterm_fg = source.cterm_fg;
        }
        if source.cterm_bg != base.cterm_bg {
            destination.cterm_bg = source.cterm_bg;
        }
        destination.gui ^= source.gui ^ base.gui;
        if source.rgb_fg != base.rgb_fg {
            destination.rgb_fg = source.rgb_fg;
        }
        if source.rgb_bg != base.rgb_bg {
            destination.rgb_bg = source.rgb_bg;
        }
        if source.rgb_sp != base.rgb_sp {
            destination.rgb_sp = source.rgb_sp;
        }
        host::ensure_group_len((count + index + 1) as usize);
        host::set_group(count + index, destination);
        set_attr(count + index);
        *table.add(index as usize) = boundary::reovim_group_syn_id2attr(count + index + 1);
    }
}

pub unsafe extern "C" fn has_settings(index: i32, check_link: bool) -> bool {
    let g = host::get_group(index);
    !g.cleared
        && (g.attr != 0
            || g.cterm_fg != 0
            || g.cterm_bg != 0
            || g.rgb_fg_index != -1
            || g.rgb_bg_index != -1
            || g.rgb_sp_index != -1
            || (check_link && g.set & 8 != 0))
}
fn update_script(context: &mut ScriptContext) {
    // SAFETY: `host::script_context()` is initialized on the main editor thread and `context` is exclusively borrowed.
    unsafe {
        *context = *host::script_context();
        context.line = context.line.wrapping_add(host::source_line());
        crate::upcalls::reovim_lua_set_sctx(context);
    }
}
/// # Safety
/// Index refers to a live native highlight group.
pub use self::has_settings as reovim_hl_has_settings;
/// # Safety
/// Dict follows the native highlight keyset layout; group and callbacks remain live.
pub unsafe extern "C" fn reovim_set_hl_group(
    id: i32,
    attrs: crate::highlight::HlAttrs,
    dict: *const u8,
    link: i32,
) {
    // SAFETY: `dict` follows the native highlight keyset layout and highlight globals remain live.
    unsafe {
        let index = id - 1;
        let default = attrs.rgb_ae_attr & 0x2000 != 0;
        if default && has_settings(index, true) && !*dict.add(host::dict_fields()[0]).cast::<bool>()
        {
            return;
        }
        let mut g = host::get_group(index);
        g.cleared = false;
        let old_link = g.link;
        if link > 0 {
            g.link = link;
            update_script(&mut g.script_context);
            g.set |= 8;
            if default {
                g.default_link = link;
                update_script(&mut g.default_context);
            }
        } else {
            g.link = 0;
        }
        let keys = *dict.add(host::dict_keys()).cast::<u64>();
        let update =
            keys & host::dict_masks()[0] != 0 && *dict.add(host::dict_fields()[1]).cast::<bool>();
        g.gui = attrs.rgb_ae_attr & !0x2000;
        g.rgb_fg = attrs.rgb_fg_color;
        g.rgb_bg = attrs.rgb_bg_color;
        g.rgb_sp = attrs.rgb_sp_color;
        let linked = if old_link > 0 {
            Some(host::get_group(old_link - 1))
        } else {
            None
        };
        for (j, destination, value) in [
            (0, &mut g.rgb_fg_index, g.rgb_fg),
            (1, &mut g.rgb_bg_index, g.rgb_bg),
            (2, &mut g.rgb_sp_index, g.rgb_sp),
        ] {
            let offset = host::dict_fields()[if keys & host::dict_masks()[j + 1] != 0 {
                j + 2
            } else {
                j + 5
            }];
            let name = *dict.add(offset).cast::<crate::decoration::ApiObject>();
            if name.kind != 0 {
                if value < 0 {
                    *destination = -1;
                } else if name.kind == 4 && name.data.string.size != 0 {
                    reovim_name_to_color(name.data.string.data, destination);
                } else {
                    *destination = -2;
                }
            } else if !update {
                *destination = -1;
            } else if let Some(linked) = linked
                && value >= 0
            {
                let inherited = match j {
                    0 => linked.rgb_fg_index,
                    1 => linked.rgb_bg_index,
                    _ => linked.rgb_sp_index,
                };
                *destination = if inherited != -1 { inherited } else { -2 };
            }
        }
        g.cterm = attrs.cterm_ae_attr & !0x2000;
        g.cterm_bg = attrs.cterm_bg_color as i32;
        g.cterm_fg = attrs.cterm_fg_color as i32;
        g.cterm_bold = g.cterm & 2 != 0;
        if attrs.hl_blend != -1 {
            g.blend = attrs.hl_blend;
        } else if !update {
            g.blend = -1;
        }
        update_script(&mut g.script_context);
        g.attr = crate::highlight::core::hl_get_syn_attr(0, id, attrs);
        host::set_group(index, g);
        if core::ffi::CStr::from_ptr(g.uppercase_name.cast()).to_bytes() == b"NORMAL" {
            reovim_base::editor_globals::set_cterm_normal_fg_color(g.cterm_fg);
            reovim_base::editor_globals::set_cterm_normal_bg_color(g.cterm_bg);
            let changed = *host::normal_bg_mut() != g.rgb_bg
                || *host::normal_fg_mut() != g.rgb_fg
                || reovim_base::editor_globals::normal_sp() != g.rgb_sp;
            *host::normal_fg_mut() = g.rgb_fg;
            *host::normal_bg_mut() = g.rgb_bg;
            reovim_base::editor_globals::set_normal_sp(g.rgb_sp);
            if changed {
                reovim_highlight_attr_set_all();
            }
            crate::upcalls_l6_ui::reovim_upcall_l6u_default_colors_set();
        } else if cursor_uses_group(id) {
            crate::upcalls_l6_ui::reovim_upcall_l6u_mode_info_set();
        }
        if !reovim_base::editor_globals::updating_screen() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(40);
        }
        reovim_base::editor_globals::set_need_highlight_changed(true);
    }
}

pub unsafe extern "C" fn load_colors(name: *mut u8) -> i32 {
    // SAFETY: `name` is a valid NUL-terminated colorscheme name and `current_buf()` points to a live buffer.
    unsafe {
        if host::loading_colors() {
            return 1;
        }
        host::set_loading_colors(true);
        let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
        let buffer = *crate::value::window::host::current_buf();
        let file = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::FNAME);
        host::colors_autocmd(true, name, file, buffer);
        // Preserve snprintf truncation if a callback changes the caller's name bytes.
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let mut pattern = Vec::with_capacity(length + 12);
        for &byte in b"colors/".iter().chain(name_bytes).chain(b".*") {
            if pattern.len() == length + 11 {
                break;
            }
            pattern.push(byte);
        }
        pattern.push(0);
        let result = host::source_colors(pattern.as_mut_ptr());
        if result == 1 {
            let buffer = *crate::value::window::host::current_buf();
            let file = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::FNAME);
            host::colors_autocmd(false, name, file, buffer);
        }
        host::set_loading_colors(false);
        result
    }
}
/// # Safety
/// Colorscheme name remains a valid native string across synchronous callbacks.
pub use self::load_colors as reovim_load_colors;
fn apply_init_link(entry: &init_tables::InitLink, force: bool, init: bool) {
    let from_bytes = entry.from.to_bytes();
    let to_bytes = entry.to.to_bytes();
    // SAFETY: `from_bytes` and `to_bytes` are static UTF-8 slices; highlight tables are main-thread globals.
    unsafe {
        let from_id = check_group(from_bytes.as_ptr(), from_bytes.len());
        let to_id = if to_bytes.is_empty() {
            0
        } else {
            check_group(to_bytes.as_ptr(), to_bytes.len())
        };
        if from_id <= 0 {
            return;
        }
        let mut g = host::get_group(from_id - 1);
        if force || g.default_link == 0 {
            g.default_link = to_id;
            update_script(&mut g.default_context);
        }
        if !init || g.set == 0 {
            host::set_group(from_id - 1, g);
            if to_id > 0 && !force && !init && has_settings(from_id - 1, true) {
                return;
            }
            let old_sid = g.script_context.id;
            let current_sid = (*host::script_context()).id;
            if g.link != to_id || old_sid != current_sid || g.cleared {
                if !init {
                    g.set |= 8;
                }
                g.link = to_id;
                update_script(&mut g.script_context);
                g.cleared = false;
                host::set_group(from_id - 1, g);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35);
                reovim_base::editor_globals::set_need_highlight_changed(true);
            }
        } else {
            host::set_group(from_id - 1, g);
        }
    }
}

fn apply_init_gui_color(
    index: i32,
    init: bool,
    rgb_idx: i16,
    color: &mut i32,
    color_index: &mut i32,
) -> bool {
    let blocked = host::update_group(index, |g| {
        if init && g.set & 4 != 0 {
            true
        } else {
            if !init {
                g.set |= 4;
            }
            false
        }
    });
    if blocked {
        return false;
    }
    let old_color = *color;
    let old_index = *color_index;
    // SAFETY: `normal_bg`/`normal_fg`/`colors` are valid initialized editor tables.
    unsafe {
        match rgb_idx {
            -1 => {
                *color = -1;
                *color_index = -1;
            }
            -4 => {
                *color = *host::normal_bg();
                *color_index = -4;
            }
            -3 => {
                *color = *host::normal_fg();
                *color_index = -3;
            }
            idx => {
                *color = retired::color_name_table[idx as usize].color;
                *color_index = idx as i32;
            }
        }
    }
    *color != old_color || *color_index != old_index
}

fn apply_init_def(entry: &init_tables::InitDef, force: bool, init: bool) {
    // SAFETY: Main-thread highlight initialization with static `InitDef` entries.
    unsafe {
        let name_bytes = entry.name.to_bytes();
        let id = check_group(name_bytes.as_ptr(), name_bytes.len());
        if id == 0 {
            return;
        }
        let index = id - 1;
        let default = entry.flags & init_tables::FLAG_DEFAULT != 0;
        if default && has_settings(index, true) {
            return;
        }
        let before = host::get_group(index);
        let normal = entry.flags & init_tables::FLAG_NORMAL != 0;
        if force && init {
            reovim_highlight_clear(index);
            host::update_group(index, |g| g.set = 0);
        }
        let mut did_change = false;
        if entry.flags & init_tables::FLAG_HAS_CTERM != 0 {
            host::update_group(index, |g| {
                if !init || g.set & 2 == 0 {
                    if !init {
                        g.set |= 2;
                    }
                    g.cterm = entry.cterm;
                    g.cterm_bold = false;
                }
            });
        }
        if entry.flags & init_tables::FLAG_HAS_GUI != 0 {
            host::update_group(index, |g| {
                if !init || g.set & 4 == 0 {
                    if !init {
                        g.set |= 4;
                    }
                    g.gui = entry.gui;
                }
            });
        }
        if entry.cterm_fg != init_tables::CTERM_UNSET {
            let apply = host::update_group(index, |g| {
                if !init || g.set & 2 == 0 {
                    if !init {
                        g.set |= 2;
                    }
                    if g.cterm_bold {
                        g.cterm &= !2;
                        g.cterm_bold = false;
                    }
                    true
                } else {
                    false
                }
            });
            if apply {
                let color = if entry.flags & init_tables::FLAG_CTERMFG_NAMED != 0 {
                    let mut bold = -1;
                    let c = reovim_lookup_color(entry.cterm_fg as i32, true, &mut bold);
                    host::update_group(index, |g| {
                        if bold == 1 {
                            g.cterm |= 2;
                            g.cterm_bold = true;
                        } else if bold == 0 {
                            g.cterm &= !2;
                        }
                    });
                    c
                } else {
                    entry.cterm_fg as i32
                };
                host::update_group(index, |g| g.cterm_fg = color.wrapping_add(1));
                if normal {
                    reovim_base::editor_globals::set_cterm_normal_fg_color(color.wrapping_add(1));
                }
            }
        }
        if entry.cterm_bg != init_tables::CTERM_UNSET {
            let apply = host::update_group(index, |g| {
                if !init || g.set & 2 == 0 {
                    if !init {
                        g.set |= 2;
                    }
                    true
                } else {
                    false
                }
            });
            if apply {
                let color = if entry.flags & init_tables::FLAG_CTERMBG_NAMED != 0 {
                    let mut bold = -1;
                    let c = reovim_lookup_color(entry.cterm_bg as i32, false, &mut bold);
                    host::update_group(index, |g| {
                        if bold == 1 {
                            g.cterm |= 2;
                            g.cterm_bold = true;
                        } else if bold == 0 {
                            g.cterm &= !2;
                        }
                    });
                    c
                } else {
                    entry.cterm_bg as i32
                };
                host::update_group(index, |g| g.cterm_bg = color.wrapping_add(1));
                if normal {
                    reovim_base::editor_globals::set_cterm_normal_bg_color(color.wrapping_add(1));
                }
            }
        }
        if entry.rgb_fg_idx != init_tables::RGB_UNSET {
            let cur = host::get_group(index);
            let (mut color, mut color_index) = (cur.rgb_fg, cur.rgb_fg_index);
            did_change |=
                apply_init_gui_color(index, init, entry.rgb_fg_idx, &mut color, &mut color_index);
            host::update_group(index, |g| {
                g.rgb_fg = color;
                g.rgb_fg_index = color_index;
            });
            if normal {
                *host::normal_fg_mut() = color;
            }
        }
        if entry.rgb_bg_idx != init_tables::RGB_UNSET {
            let cur = host::get_group(index);
            let (mut color, mut color_index) = (cur.rgb_bg, cur.rgb_bg_index);
            did_change |=
                apply_init_gui_color(index, init, entry.rgb_bg_idx, &mut color, &mut color_index);
            host::update_group(index, |g| {
                g.rgb_bg = color;
                g.rgb_bg_index = color_index;
            });
            if normal {
                *host::normal_bg_mut() = color;
            }
        }
        if entry.rgb_sp_idx != init_tables::RGB_UNSET {
            let cur = host::get_group(index);
            let (mut color, mut color_index) = (cur.rgb_sp, cur.rgb_sp_index);
            did_change |=
                apply_init_gui_color(index, init, entry.rgb_sp_idx, &mut color, &mut color_index);
            host::update_group(index, |g| {
                g.rgb_sp = color;
                g.rgb_sp_index = color_index;
            });
            if normal {
                reovim_base::editor_globals::set_normal_sp(color);
            }
        }
        host::update_group(index, |g| {
            if entry.flags & init_tables::FLAG_HAS_BLEND != 0 {
                g.blend = entry.blend as i32;
            }
            g.cleared = false;
            if !init || g.set & 8 == 0 {
                g.link = 0;
            }
        });
        let mut changed_highlight = false;
        if normal {
            reovim_highlight_attr_set_all();
            if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(5) && *host::starting() == 0 {
                crate::upcalls_l6_ui::reovim_upcall_l6u_refresh();
            } else {
                crate::upcalls_l6_ui::reovim_upcall_l6u_default_colors_set();
            }
            changed_highlight = true;
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(40);
        } else {
            set_attr(index);
        }
        let mut ctx = host::get_group(index).script_context;
        update_script(&mut ctx);
        host::update_group(index, |g| g.script_context = ctx);
        let after = host::get_group(index);
        if (did_change || !after.same_fields(&before)) && !changed_highlight {
            if !reovim_base::editor_globals::updating_screen() {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(40);
            }
            reovim_base::editor_globals::set_need_highlight_changed(true);
        }
    }
}

pub unsafe extern "C-unwind" fn apply_init_cmdline(reset: bool, init: bool) {
    apply_init_def(&init_tables::INIT_CMDLINE_INTERNAL_ERROR, reset, init);
    for link in &init_tables::INIT_CMDLINE_LINKS {
        apply_init_link(link, reset, init);
    }
}

/// # Safety
/// Host owns live highlight state, initialization tables and synchronous callbacks.
pub unsafe extern "C" fn reovim_init_highlight(both: bool, reset: bool) {
    // SAFETY: Main-thread highlight initialization with live editor globals and static `init_tables`.
    unsafe {
        let name = crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_var_value(
            c"g:colors_name".as_ptr().cast(),
        );
        if !name.is_null() {
            let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
            let mut copy = Vec::with_capacity(name_bytes.len() + 1);
            copy.extend_from_slice(name_bytes);
            copy.push(0);
            if load_colors(copy.as_mut_ptr()) != 0 {
                return;
            }
        }
        if both {
            host::set_had_both(true);
            for def in &init_tables::INIT_BOTH_DEFS_0 {
                apply_init_def(def, reset, true);
            }
            for link in &init_tables::INIT_BOTH_LINKS_1 {
                apply_init_link(link, reset, true);
            }
            for def in &init_tables::INIT_BOTH_DEFS_2 {
                apply_init_def(def, reset, true);
            }
            for link in &init_tables::INIT_BOTH_LINKS_3 {
                apply_init_link(link, reset, true);
            }
            for def in &init_tables::INIT_BOTH_DEFS_4 {
                apply_init_def(def, reset, true);
            }
            for link in &init_tables::INIT_BOTH_LINKS_5 {
                apply_init_link(link, reset, true);
            }
        } else if !host::had_both() {
            return;
        }
        let theme_defs: &[init_tables::InitDef] = if **host::background() == b'l' {
            &init_tables::INIT_LIGHT
        } else {
            &init_tables::INIT_DARK
        };
        for def in theme_defs {
            apply_init_def(def, reset, true);
        }
        boundary::reovim_group_syn_init_cmdline_highlight(false, false);
    }
}

/// # Safety
/// Host references live built-in group tables, UI attributes and provider caches.
pub unsafe extern "C" fn reovim_highlight_changed() {
    // SAFETY: Highlight globals, built-in name tables, and UI attribute arrays are live on the main thread.
    unsafe {
        let mut status = -1;
        let mut inactive_status = 0;
        reovim_base::editor_globals::set_need_highlight_changed(false);
        let attributes = host::highlight_attrs().cast_mut();
        *attributes = 0;
        for builtin in 1..host::builtin_count() {
            let name = *host::builtin_names().add(builtin as usize);
            let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
            let id = check_group(name, length);
            if id == 0 {
                std::process::abort();
            }
            let mut namespace = -1;
            let mut final_id = id;
            reovim_syn_ns_get_final_id(&mut namespace, &mut final_id);
            if builtin == host::inactive_status_group() {
                inactive_status = final_id;
            } else if builtin == host::status_group() {
                status = final_id;
            }
            *attributes.add(builtin as usize) = crate::highlight::core::hl_get_ui_attr(
                namespace,
                builtin,
                final_id,
                builtin == host::inactive_group(),
            );
            if *attributes.add(builtin as usize)
                != *host::previous_attributes().add(builtin as usize)
            {
                if builtin == host::message_group() {
                    reovim_base::editor_globals::set_clear_cmdline(true);
                    *host::message_blending() =
                        crate::highlight::core::syn_attr2entry(*attributes.add(builtin as usize))
                            .hl_blend
                            > -1;
                }
                host::group_event(
                    crate::decoration::ApiString {
                        data: name.cast_mut(),
                        size: length,
                    },
                    *attributes.add(builtin as usize),
                );
                *host::previous_attributes().add(builtin as usize) =
                    *attributes.add(builtin as usize);
            }
        }
        let count = host::groups_len();
        host::ensure_group_len(count as usize + 10);
        if status == -1 {
            host::set_group(count + 9, Group::zeroed());
            status = count + 10;
        }
        for i in 0..9 {
            let name = [b'U', b's', b'e', b'r', b'1' + i as u8];
            let id = lookup_slice(&name);
            if id == 0 {
                *host::user_attributes().add(i) = 0;
                *host::inactive_attributes().add(i) = 0;
            } else {
                let mut optional = false;
                *host::user_attributes().add(i) = reovim_syn_ns_id2attr(-1, id, &mut optional);
                reovim_combine_stl_hlt(
                    id,
                    status,
                    inactive_status,
                    count,
                    i as i32,
                    host::inactive_status_group(),
                    host::inactive_attributes(),
                );
            }
        }
        host::truncate_groups(count as usize);
        crate::decoration::reovim_decor_provider_invalidate_hl();
    }
}
pub unsafe extern "C-unwind" fn list_highlight() {
    // SAFETY: Native message and UI flush callbacks remain live during highlight listing.
    unsafe {
        for i in (0..10).rev() {
            boundary::reovim_group_highlight_list_two(i, host::display_highlight());
        }
        for _ in 0..40 {
            boundary::reovim_group_highlight_list_two(99, 0);
        }
    }
}
/// # Safety
/// Host references native message services and highlight state.
pub use list_highlight as reovim_highlight_list;
#[derive(Debug, PartialEq, Eq)]
struct HighlightCmdContext {
    pattern_offset: usize,
    expand_nothing: bool,
    include_default: bool,
    include_link: i32,
    list_highlights: bool,
}

fn trim_leading_ws(mut s: &[u8]) -> &[u8] {
    while let Some((&b, rest)) = s.split_first() {
        if matches!(b, b' ' | b'\t') {
            s = rest;
        } else {
            break;
        }
    }
    s
}

fn split_first_word(s: &[u8]) -> (&[u8], &[u8]) {
    let end = s
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(s.len());
    (&s[..end], &s[end..])
}

fn is_ascii_prefix(word: &[u8], token: &[u8]) -> bool {
    token.len() <= word.len() && word.starts_with(token)
}

fn compute_highlight_cmd_context(arg: &[u8]) -> HighlightCmdContext {
    let mut ctx = HighlightCmdContext {
        pattern_offset: 0,
        expand_nothing: false,
        include_default: true,
        include_link: 2,
        list_highlights: false,
    };
    if arg.is_empty() {
        return ctx;
    }
    let mut cur = arg;
    let (mut word, mut after_word) = split_first_word(cur);
    if after_word.is_empty() {
        return ctx;
    }
    ctx.include_default = false;
    if is_ascii_prefix(b"default", word) {
        cur = trim_leading_ws(after_word);
        ctx.pattern_offset = arg.len() - cur.len();
        (word, after_word) = split_first_word(cur);
    }
    if after_word.is_empty() {
        return ctx;
    }
    ctx.include_link = 0;
    if cur.starts_with(b"Ni") {
        ctx.list_highlights = true;
    }
    if is_ascii_prefix(b"link", word) || is_ascii_prefix(b"clear", word) {
        cur = trim_leading_ws(after_word);
        ctx.pattern_offset = arg.len() - cur.len();
        (_, after_word) = split_first_word(cur);
        if !after_word.is_empty() {
            cur = trim_leading_ws(after_word);
            ctx.pattern_offset = arg.len() - cur.len();
            (_, after_word) = split_first_word(cur);
        }
    }
    if !after_word.is_empty() {
        ctx.expand_nothing = true;
    }
    ctx
}

#[derive(Debug, PartialEq, Eq)]
enum HighlightArgToken<'a> {
    NoneKey,
    KeyValue {
        key: [u8; 64],
        key_len: usize,
        value: &'a [u8],
        key_start: usize,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum HighlightArgError {
    LeadingEquals { key_start: usize },
    TooLong,
    MissingEquals { key_start: usize },
    MissingClosingQuote { key_start: usize },
    EmptyArgument { key_start: usize },
}

fn skip_ascii_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
        pos += 1;
    }
    pos
}

fn next_highlight_arg(
    bytes: &[u8],
    pos: usize,
) -> Option<Result<(HighlightArgToken<'_>, usize), HighlightArgError>> {
    if pos >= bytes.len() || ends_command(bytes[pos]) {
        return None;
    }
    let key_start = pos;
    if bytes[pos] == b'=' {
        return Some(Err(HighlightArgError::LeadingEquals { key_start }));
    }
    let mut cursor = pos;
    while cursor < bytes.len() && !matches!(bytes[cursor], b' ' | b'\t' | b'=') {
        cursor += 1;
    }
    let key_len = cursor - key_start;
    if key_len > 63 {
        return Some(Err(HighlightArgError::TooLong));
    }
    let mut key = [0u8; 64];
    for (dst, &src) in key[..key_len].iter_mut().zip(&bytes[key_start..cursor]) {
        *dst = src.to_ascii_uppercase();
    }
    cursor = skip_ascii_ws(bytes, cursor);
    if &key[..key_len] == b"NONE" {
        return Some(Ok((HighlightArgToken::NoneKey, cursor)));
    }
    if cursor >= bytes.len() || bytes[cursor] != b'=' {
        return Some(Err(HighlightArgError::MissingEquals { key_start }));
    }
    cursor = skip_ascii_ws(bytes, cursor + 1);
    let (value, after_arg) = if cursor < bytes.len() && bytes[cursor] == b'\'' {
        let arg_start = cursor + 1;
        let Some(rel_end) = bytes[arg_start..].iter().position(|&b| b == b'\'') else {
            return Some(Err(HighlightArgError::MissingClosingQuote { key_start }));
        };
        let end = arg_start + rel_end;
        (&bytes[arg_start..end], end + 1)
    } else {
        let arg_start = cursor;
        let mut end = arg_start;
        while end < bytes.len() && !matches!(bytes[end], b' ' | b'\t') {
            end += 1;
        }
        (&bytes[arg_start..end], end)
    };
    if value.is_empty() {
        return Some(Err(HighlightArgError::EmptyArgument { key_start }));
    }
    if value.len() > 511 {
        return Some(Err(HighlightArgError::TooLong));
    }
    let next_pos = skip_ascii_ws(bytes, after_arg);
    Some(Ok((
        HighlightArgToken::KeyValue {
            key,
            key_len,
            value,
            key_start,
        },
        next_pos,
    )))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HighlightCommandHead {
    ListAll,
    ShowGroup {
        name_start: usize,
        name_len: usize,
    },
    Link {
        default: bool,
        from_start: usize,
        from_len: usize,
        to_start: usize,
        to_len: usize,
        to_is_none: bool,
    },
    LinkError {
        kind: i32,
        from_start: usize,
    },
    ClearAll,
    Define {
        default: bool,
        clear: bool,
        name_start: usize,
        name_len: usize,
        rest_start: usize,
    },
}

#[inline]
fn byte_at(bytes: &[u8], pos: usize) -> u8 {
    bytes.get(pos).copied().unwrap_or(0)
}

#[inline]
fn skip_to_ascii_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && !matches!(bytes[pos], b' ' | b'\t') {
        pos += 1;
    }
    pos
}

fn parse_highlight_command_header(line: &[u8], init: bool) -> HighlightCommandHead {
    if !init && ends_command(byte_at(line, 0)) {
        return HighlightCommandHead::ListAll;
    }
    let mut default = false;
    let mut name_start = 0;
    let mut name_end = skip_to_ascii_ws(line, name_start);
    let mut rest_start = skip_ascii_ws(line, name_end);
    if is_ascii_prefix(b"default", &line[name_start..name_end]) {
        default = true;
        name_start = rest_start;
        name_end = skip_to_ascii_ws(line, name_start);
        rest_start = skip_ascii_ws(line, name_end);
    }
    let clear = is_ascii_prefix(b"clear", &line[name_start..name_end]);
    let link = !clear && is_ascii_prefix(b"link", &line[name_start..name_end]);
    if !clear && !link && ends_command(byte_at(line, rest_start)) {
        return HighlightCommandHead::ShowGroup {
            name_start,
            name_len: name_end - name_start,
        };
    }
    if link {
        let from_start = rest_start;
        let from_end = skip_to_ascii_ws(line, from_start);
        let to_start = skip_ascii_ws(line, from_end);
        let to_end = skip_to_ascii_ws(line, to_start);
        if ends_command(byte_at(line, from_start)) || ends_command(byte_at(line, to_start)) {
            return HighlightCommandHead::LinkError {
                kind: 1,
                from_start,
            };
        }
        if !ends_command(byte_at(line, skip_ascii_ws(line, to_end))) {
            return HighlightCommandHead::LinkError {
                kind: 2,
                from_start,
            };
        }
        let to_is_none = line[to_start..].starts_with(b"NONE");
        return HighlightCommandHead::Link {
            default,
            from_start,
            from_len: from_end - from_start,
            to_start,
            to_len: to_end - to_start,
            to_is_none,
        };
    }
    if clear {
        name_start = rest_start;
        if ends_command(byte_at(line, name_start)) {
            return HighlightCommandHead::ClearAll;
        }
        name_end = skip_to_ascii_ws(line, name_start);
        rest_start = skip_ascii_ws(line, name_end);
    }
    HighlightCommandHead::Define {
        default,
        clear,
        name_start,
        name_len: name_end - name_start,
        rest_start,
    }
}
/// # Safety
/// Completion state follows native expand_T layout; arg is a terminated command string.
pub unsafe extern "C" fn reovim_set_context_in_highlight_cmd(completion: *mut u8, arg: *const u8) {
    // SAFETY: `arg` is a valid NUL-terminated command string.
    let arg_bytes = unsafe { core::ffi::CStr::from_ptr(arg.cast()) }.to_bytes();
    let ctx = compute_highlight_cmd_context(arg_bytes);
    // SAFETY: `completion` follows native `expand_T` layout and `ctx.pattern_offset <= arg_bytes.len()`.
    unsafe {
        let context = completion.add(host::completion_context()).cast::<i32>();
        let pattern = completion
            .add(host::completion_pattern())
            .cast::<*const u8>();
        *context = if ctx.expand_nothing {
            host::expand_nothing()
        } else {
            host::expand_highlight()
        };
        *pattern = arg.add(ctx.pattern_offset);
        reovim_base::editor_globals::set_include_link(ctx.include_link);
        *host::include_default().cast_mut() = i32::from(ctx.include_default);
        if ctx.list_highlights {
            list_highlight();
        }
    }
}

pub unsafe extern "C" fn list_header(
    did_header: bool,
    output_length: i32,
    id: i32,
    force_newline: bool,
) -> bool {
    // SAFETY: `id` names a valid highlight group and message globals/callbacks are live on the main thread.
    unsafe {
        let mut endcol = 19;
        let mut newline = true;
        let mut name_col = 0;
        let mut adjust = true;
        if !did_header {
            if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(4)
                || reovim_base::editor_globals::msg_col() > 0
            {
                crate::message::reovim_msg_putchar(10);
            }
            if *host::interrupted() {
                return true;
            }
            name_col = crate::message::reovim_msg_outtrans(host::get_group(id - 1).name, 0, false);
            reovim_base::editor_globals::set_msg_col(name_col);
            endcol = 15;
        } else if (crate::upcalls_l6_ui::reovim_upcall_l6u_has(4)
            || reovim_base::editor_globals::msg_silent() != 0)
            && !force_newline
        {
            crate::message::reovim_msg_putchar(32);
            adjust = false;
        } else if reovim_base::editor_globals::msg_col() + output_length + 1 >= *host::columns()
            || force_newline
        {
            crate::message::reovim_msg_putchar(10);
            if *host::interrupted() {
                return true;
            }
        } else if reovim_base::editor_globals::msg_col() >= endcol {
            newline = false;
        }
        if adjust {
            if reovim_base::editor_globals::msg_col() >= endcol {
                endcol = reovim_base::editor_globals::msg_col() + 1;
            }
            crate::message::reovim_msg_advance(endcol);
        }
        if !did_header {
            if endcol == *host::columns() - 1 && endcol <= name_col {
                crate::message::reovim_msg_putchar(32);
            }
            crate::message::reovim_msg_puts_hl(c"xxx".as_ptr().cast(), id, false);
            crate::message::reovim_msg_putchar(32);
        }
        newline
    }
}
fn append_listing(buffer: &mut [u8; 100], text: &[u8]) {
    let used = buffer.iter().position(|&c| c == 0).unwrap_or(99);
    let length = text.len().min(99 - used);
    buffer[used..used + length].copy_from_slice(&text[..length]);
    buffer[used + length] = 0;
}

fn format_attr_list(mut mask: i32, buffer: &mut [u8; 100]) {
    for &(name, flag) in &retired::HL_ATTR_ENTRIES {
        if flag == 0 {
            break;
        }
        if ((flag & 0x38) != 0 && (mask & 0x38) == flag)
            || ((flag & 0x38) == 0 && (mask & flag) != 0)
        {
            if buffer[0] != 0 {
                append_listing(buffer, b",");
            }
            append_listing(buffer, name);
            if (flag & 0x38) == 0 {
                mask &= !flag;
            }
        }
    }
}

fn parse_attr_list(mut input: &[u8]) -> Option<i32> {
    let mut attr = 0;
    while !input.is_empty() {
        let mut matched = false;
        for &(name, flag) in retired::HL_ATTR_ENTRIES.iter().rev() {
            if input.len() >= name.len() && input[..name.len()].eq_ignore_ascii_case(name) {
                if flag & 0x38 != 0 {
                    attr &= !0x38;
                }
                attr |= flag;
                input = &input[name.len()..];
                matched = true;
                break;
            }
        }
        if !matched {
            return None;
        }
        if let Some(rest) = input.strip_prefix(b",") {
            input = rest;
        }
    }
    Some(attr)
}

pub unsafe extern "C" fn list_argument(
    id: i32,
    did_header: bool,
    kind: i32,
    integer: i32,
    text: *const u8,
    name: *const u8,
) -> bool {
    // SAFETY: `name` and optional `text` are valid NUL-terminated strings; message globals are live.
    unsafe {
        if *host::interrupted() {
            return false;
        }
        if (kind == 2 && text.is_null()) || (kind != 2 && integer == 0) {
            return did_header;
        }
        let mut buffer = [0u8; 100];
        let mut value = buffer.as_ptr();
        if kind == 3 {
            let mut scratch = [0u8; 20];
            let len = host::format_number_bytes(integer.wrapping_sub(1), &mut scratch);
            buffer[..len].copy_from_slice(&scratch[..len]);
        } else if kind == 2 {
            value = text;
        } else {
            format_attr_list(integer, &mut buffer);
        }
        let name_length = core::ffi::CStr::from_ptr(name.cast()).count_bytes() as i32;
        list_header(
            did_header,
            crate::upcalls_l6_grid::reovim_upcall_l6g_stl_string_width(value) + name_length + 1,
            id,
            false,
        );
        if !*host::interrupted() {
            if *name != 0 {
                crate::message::reovim_msg_puts_hl(name, host::display_highlight(), false);
                crate::message::reovim_msg_puts_hl(
                    c"=".as_ptr().cast(),
                    host::display_highlight(),
                    false,
                );
            }
            crate::message::reovim_msg_outtrans(value, 0, false);
        }
        true
    }
}
/// # Safety
/// ID and strings follow native highlight listing contracts.
pub use self::list_argument as reovim_highlight_list_arg;
/// # Safety
/// ID names a native highlight group and message services remain live.
pub use self::list_header as reovim_syn_list_header;
/// # Safety
/// ID names a live native group; message callbacks obey native listing lifetime rules.
pub unsafe extern "C" fn reovim_highlight_list_one(id: i32) {
    // SAFETY: `id` names a live highlight group and message/eval callbacks are safe on the main thread.
    unsafe {
        let g = host::get_group(id - 1);
        if crate::message::reovim_message_filtered(g.name) {
            return;
        }
        if g.parent != 0 && g.cleared {
            return;
        }
        let mut did_header = false;
        did_header = list_argument(
            id,
            did_header,
            1,
            g.cterm,
            ptr::null(),
            c"cterm".as_ptr().cast(),
        );
        did_header = list_argument(
            id,
            did_header,
            3,
            g.cterm_fg,
            ptr::null(),
            c"ctermfg".as_ptr().cast(),
        );
        did_header = list_argument(
            id,
            did_header,
            3,
            g.cterm_bg,
            ptr::null(),
            c"ctermbg".as_ptr().cast(),
        );
        did_header = list_argument(
            id,
            did_header,
            1,
            g.gui,
            ptr::null(),
            c"gui".as_ptr().cast(),
        );
        let mut hex = [0u8; 8];
        let color = reovim_coloridx_to_name(g.rgb_fg_index, g.rgb_fg, hex.as_mut_ptr());
        did_header = list_argument(id, did_header, 2, 0, color, c"guifg".as_ptr().cast());
        let color = reovim_coloridx_to_name(g.rgb_bg_index, g.rgb_bg, hex.as_mut_ptr());
        did_header = list_argument(id, did_header, 2, 0, color, c"guibg".as_ptr().cast());
        let color = reovim_coloridx_to_name(g.rgb_sp_index, g.rgb_sp, hex.as_mut_ptr());
        did_header = list_argument(id, did_header, 2, 0, color, c"guisp".as_ptr().cast());
        did_header = list_argument(
            id,
            did_header,
            3,
            g.blend.wrapping_add(1),
            ptr::null(),
            c"blend".as_ptr().cast(),
        );
        if g.link != 0 && !*host::interrupted() {
            list_header(did_header, 0, id, true);
            did_header = true;
            crate::message::reovim_msg_puts_hl(
                c"links to".as_ptr().cast(),
                host::display_highlight(),
                false,
            );
            crate::message::reovim_msg_putchar(32);
            let link = host::get_group(id - 1).link;
            crate::message::reovim_msg_outtrans(host::get_group(link - 1).name, 0, false);
        }
        if !did_header {
            list_argument(
                id,
                did_header,
                2,
                0,
                c"cleared".as_ptr().cast(),
                c"".as_ptr().cast(),
            );
        }
        if *host::verbose() > 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_last_set_msg(g.script_context);
        }
    }
}

fn empty_dict() -> crate::decoration::ApiDict {
    crate::decoration::ApiDict {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
fn put_dict(
    dict: &mut crate::decoration::ApiDict,
    key: &core::ffi::CStr,
    value: crate::decoration::ApiObject,
) {
    let size = key.to_bytes().len();
    // SAFETY: `dict` was allocated with sufficient capacity by `host::make_dict`.
    unsafe {
        dict.items.add(dict.size).write(crate::decoration::ApiPair {
            key: crate::decoration::ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size,
            },
            value,
        });
    }
    dict.size += 1;
}
pub unsafe extern "C" fn group_dict(
    dict: *mut crate::decoration::ApiDict,
    namespace: i32,
    id: i32,
    arena: *mut crate::script::api_object::UiArena,
) -> bool {
    // SAFETY: `dict` is writable, `arena` outlives the returned dictionary, and `id` names a valid group.
    unsafe {
        let g = host::get_group(id - 1);
        let mut ns = namespace;
        let link = if namespace == 0 {
            g.link
        } else {
            crate::highlight::core::namespace::ns_get_hl(&mut ns, id, true, g.set != 0)
        };
        if link == -1 {
            return false;
        }
        if namespace == 0 && g.cleared && g.set == 0 {
            return false;
        }
        ns = namespace;
        let attr = crate::highlight::core::syn_attr2entry(if namespace == 0 {
            g.attr
        } else {
            crate::highlight::core::namespace::ns_get_hl(&mut ns, id, false, g.set != 0)
        });
        *dict = host::make_dict(arena, host::attribute_dict_size() + 1);
        if attr.rgb_ae_attr & 0x2000 != 0 {
            put_dict(
                &mut *dict,
                c"default",
                crate::decoration::ApiObject {
                    kind: 1,
                    data: crate::decoration::ApiData { boolean: true },
                },
            );
        }
        if link > 0 {
            debug_assert!(link <= host::groups_len());
            let name = host::get_group(link - 1).name;
            let size = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
            put_dict(
                &mut *dict,
                c"link",
                crate::decoration::ApiObject {
                    kind: 4,
                    data: crate::decoration::ApiData {
                        string: crate::decoration::ApiString { data: name, size },
                    },
                },
            );
        }
        let mut cterm = host::make_dict(arena, host::attribute_dict_size());
        crate::highlight::core::dictionary::hlattrs2dict(dict, ptr::null_mut(), attr, true, true);
        crate::highlight::core::dictionary::hlattrs2dict(dict, &mut cterm, attr, false, true);
        if cterm.size != 0 {
            put_dict(
                &mut *dict,
                c"cterm",
                crate::decoration::ApiObject {
                    kind: 6,
                    data: crate::decoration::ApiData { dict: cterm },
                },
            );
        }
        true
    }
}
pub unsafe extern "C" fn current_final_id(mut id: i32) -> i32 {
    // SAFETY: `current_win()` points to a live window whose active highlight namespace field is initialized.
    unsafe {
        let mut ns = *(*crate::value::window::host::current_win())
            .cast::<u8>()
            .add(host::active_namespace())
            .cast::<i32>();
        final_id(&mut ns, &mut id);
        id
    }
}
/// # Safety
/// ID and namespace follow native highlight lookup contracts; arena outlives the result.
pub use self::group_dict as reovim_hlgroup2dict;
/// # Safety
/// Options follow the native get_highlight keyset; error and arena are native-owned.
pub unsafe extern "C" fn reovim_ns_get_hl_defs(
    namespace: i32,
    options: *const u8,
    arena: *mut crate::script::api_object::UiArena,
    error: *mut crate::decoration::ApiError,
) -> crate::decoration::ApiDict {
    // SAFETY: `options` follows the native get_highlight keyset, and `arena`/`error` are valid native pointers.
    unsafe {
        let keys = *options.add(host::get_keys()).cast::<u64>();
        let link =
            keys & host::get_masks()[0] == 0 || *options.add(host::get_fields()[0]).cast::<bool>();
        let mut id = -1;
        if keys & host::get_masks()[2] != 0 {
            let create = keys & host::get_masks()[1] == 0
                || *options.add(host::get_fields()[1]).cast::<bool>();
            let name = *options
                .add(host::get_fields()[2])
                .cast::<crate::decoration::ApiString>();
            id = if create {
                check_group(name.data, name.size)
            } else {
                lookup(name.data, name.size)
            };
            if id == 0 && !create {
                return empty_dict();
            }
        } else if keys & host::get_masks()[3] != 0 {
            id = *options.add(host::get_fields()[3]).cast::<i64>() as i32;
        }
        if id != -1 {
            if id < 1 || id > host::groups_len() {
                host::id_error(error);
                return empty_dict();
            }
            let mut dict = empty_dict();
            group_dict(
                &mut dict,
                namespace,
                if link { id } else { current_final_id(id) },
                arena,
            );
            return dict;
        }
        if (*error).kind != -1 {
            return empty_dict();
        }
        let mut result = host::make_dict(arena, host::groups_len() as usize);
        let mut i = 1;
        while i <= host::groups_len() {
            let mut dict = empty_dict();
            if group_dict(&mut dict, namespace, i, arena) {
                let id = if link { i } else { current_final_id(i) };
                put_dict(
                    &mut result,
                    core::ffi::CStr::from_ptr(host::get_group(id - 1).name.cast()),
                    crate::decoration::ApiObject {
                        kind: 6,
                        data: crate::decoration::ApiData { dict },
                    },
                );
            }
            i += 1;
        }
        result
    }
}
fn ends_command(c: u8) -> bool {
    matches!(c, 0 | b'|' | b'"' | b'\n')
}
pub unsafe extern "C" fn restore_terminal_colors() {
    // SAFETY: Normal foreground/background globals are writable on the main editor thread.
    unsafe {
        *host::normal_fg_mut() = -1;
        *host::normal_bg_mut() = -1;
        reovim_base::editor_globals::set_normal_sp(-1);
        reovim_base::editor_globals::set_cterm_normal_fg_color(0);
        reovim_base::editor_globals::set_cterm_normal_bg_color(0);
    }
}
pub unsafe extern "C-unwind" fn highlight_command(line: *const u8, force: bool, init: bool) {
    // SAFETY: `line` is a valid NUL-terminated command string; editor highlight state is live.
    unsafe {
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let (default, clear, name_ptr, name_len, rest) =
            match parse_highlight_command_header(line_bytes, init) {
                HighlightCommandHead::ListAll => {
                    crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
                    let mut id = 1;
                    while id <= host::groups_len() && !*host::interrupted() {
                        reovim_highlight_list_one(id);
                        id += 1;
                    }
                    return;
                }
                HighlightCommandHead::ShowGroup {
                    name_start,
                    name_len,
                } => {
                    let name_ptr = line.add(name_start);
                    let id = lookup(name_ptr, name_len);
                    if id == 0 {
                        command_error(0, Some(core::ffi::CStr::from_ptr(name_ptr.cast())));
                    } else {
                        crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
                        reovim_highlight_list_one(id);
                    }
                    return;
                }
                HighlightCommandHead::LinkError { kind, from_start } => {
                    command_error(
                        kind,
                        Some(core::ffi::CStr::from_ptr(line.add(from_start).cast())),
                    );
                    return;
                }
                HighlightCommandHead::Link {
                    default,
                    from_start,
                    from_len,
                    to_start,
                    to_len,
                    to_is_none,
                } => {
                    let from_id = check_group(line.add(from_start), from_len);
                    let to_id = if to_is_none {
                        0
                    } else {
                        check_group(line.add(to_start), to_len)
                    };
                    if from_id > 0 {
                        let mut g = host::get_group(from_id - 1);
                        if default && (force || g.default_link == 0) {
                            g.default_link = to_id;
                            update_script(&mut g.default_context);
                        }
                        if !init || g.set == 0 {
                            host::set_group(from_id - 1, g);
                            if to_id > 0 && !force && !init && has_settings(from_id - 1, default) {
                                if !host::sourcing_named() && !default {
                                    command_error(3, None);
                                }
                            } else {
                                let old_sid = g.script_context.id;
                                let current_sid = (*host::script_context()).id;
                                if g.link != to_id || old_sid != current_sid || g.cleared {
                                    if !init {
                                        g.set |= 8;
                                    }
                                    g.link = to_id;
                                    update_script(&mut g.script_context);
                                    g.cleared = false;
                                    host::set_group(from_id - 1, g);
                                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(
                                        35,
                                    );
                                    reovim_base::editor_globals::set_need_highlight_changed(true);
                                }
                            }
                        } else {
                            host::set_group(from_id - 1, g);
                        }
                    }
                    return;
                }
                HighlightCommandHead::ClearAll => {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_p_do_unlet(
                        c"g:colors_name".as_ptr().cast(),
                        c"g:colors_name".to_bytes().len(),
                        true,
                    );
                    restore_terminal_colors();
                    let mut i = 0;
                    while i < host::groups_len() {
                        reovim_highlight_clear(i);
                        i += 1;
                    }
                    reovim_init_highlight(true, true);
                    reovim_highlight_changed();
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(40);
                    return;
                }
                HighlightCommandHead::Define {
                    default,
                    clear,
                    name_start,
                    name_len,
                    rest_start,
                } => (
                    default,
                    clear,
                    line.add(name_start),
                    name_len,
                    line.add(rest_start),
                ),
            };
        let id = check_group(name_ptr, name_len);
        if id == 0 {
            return;
        }
        let index = id - 1;
        if default && has_settings(index, true) {
            return;
        }
        let before = host::get_group(index);
        let normal =
            core::ffi::CStr::from_ptr(before.uppercase_name.cast()).to_bytes() == b"NORMAL";
        if clear || (force && init) {
            reovim_highlight_clear(index);
            if !clear {
                host::update_group(index, |g| g.set = 0);
            }
        }
        let mut did_change = false;
        let mut error = false;
        let mut argument = [0u8; 512];
        if !clear {
            let rest_bytes = core::ffi::CStr::from_ptr(rest.cast()).to_bytes();
            let mut pos = 0usize;
            while let Some(parsed) = next_highlight_arg(rest_bytes, pos) {
                let (token, next_pos) = match parsed {
                    Ok(ok) => ok,
                    Err(HighlightArgError::LeadingEquals { key_start }) => {
                        command_error(
                            4,
                            Some(core::ffi::CStr::from_ptr(rest.add(key_start).cast())),
                        );
                        error = true;
                        break;
                    }
                    Err(HighlightArgError::TooLong) => {
                        command_error(5, None);
                        error = true;
                        break;
                    }
                    Err(HighlightArgError::MissingEquals { key_start }) => {
                        command_error(
                            6,
                            Some(core::ffi::CStr::from_ptr(rest.add(key_start).cast())),
                        );
                        error = true;
                        break;
                    }
                    Err(HighlightArgError::MissingClosingQuote { key_start }) => {
                        command_error(
                            7,
                            Some(core::ffi::CStr::from_ptr(rest.add(key_start).cast())),
                        );
                        error = true;
                        break;
                    }
                    Err(HighlightArgError::EmptyArgument { key_start }) => {
                        command_error(
                            8,
                            Some(core::ffi::CStr::from_ptr(rest.add(key_start).cast())),
                        );
                        error = true;
                        break;
                    }
                };
                pos = next_pos;
                let (key, key_length, value, key_start) = match token {
                    HighlightArgToken::NoneKey => {
                        let do_clear = host::update_group(index, |g| {
                            if !init || g.set == 0 {
                                if !init {
                                    g.set |= 6;
                                }
                                true
                            } else {
                                false
                            }
                        });
                        if do_clear {
                            reovim_highlight_clear(index);
                        }
                        continue;
                    }
                    HighlightArgToken::KeyValue {
                        key,
                        key_len,
                        value,
                        key_start,
                    } => (key, key_len, value, rest.add(key_start)),
                };
                let key_bytes = &key[..key_length];
                let argument_length = value.len();
                argument[..argument_length].copy_from_slice(value);
                argument[argument_length] = 0;
                let arg = argument.as_ptr();
                match key_bytes {
                    b"TERM" | b"CTERM" | b"GUI" => {
                        let Some(attr) = parse_attr_list(&argument[..argument_length]) else {
                            command_error(9, Some(core::ffi::CStr::from_ptr(arg.cast())));
                            error = true;
                            break;
                        };
                        host::update_group(index, |g| {
                            if key[0] == b'C' {
                                if !init || g.set & 2 == 0 {
                                    if !init {
                                        g.set |= 2;
                                    }
                                    g.cterm = attr;
                                    g.cterm_bold = false;
                                }
                            } else if key[0] == b'G' && (!init || g.set & 4 == 0) {
                                if !init {
                                    g.set |= 4;
                                }
                                g.gui = attr;
                            }
                        });
                    }
                    b"FONT" | b"START" | b"STOP" => {}
                    b"CTERMFG" | b"CTERMBG" => {
                        let foreground = key[5] == b'F';
                        let apply = host::update_group(index, |g| {
                            if !init || g.set & 2 == 0 {
                                if !init {
                                    g.set |= 2;
                                }
                                if foreground && g.cterm_bold {
                                    g.cterm &= !2;
                                    g.cterm_bold = false;
                                }
                                true
                            } else {
                                false
                            }
                        });
                        if apply {
                            let color;
                            match classify_cterm_color_arg(&argument[..argument_length]) {
                                CtermColorArg::Number(n) => color = n,
                                CtermColorArg::NormalFg => {
                                    if reovim_base::editor_globals::cterm_normal_fg_color() != 0 {
                                        color =
                                            reovim_base::editor_globals::cterm_normal_fg_color()
                                                - 1;
                                    } else {
                                        command_error(10, None);
                                        error = true;
                                        break;
                                    }
                                }
                                CtermColorArg::NormalBg => {
                                    if reovim_base::editor_globals::cterm_normal_bg_color() > 0 {
                                        color =
                                            reovim_base::editor_globals::cterm_normal_bg_color()
                                                - 1;
                                    } else {
                                        command_error(11, None);
                                        error = true;
                                        break;
                                    }
                                }
                                CtermColorArg::Named => {
                                    let Some(i) =
                                        find_cterm_color_index(&argument[..argument_length])
                                    else {
                                        command_error(
                                            12,
                                            Some(core::ffi::CStr::from_ptr(key_start.cast())),
                                        );
                                        error = true;
                                        break;
                                    };
                                    let mut bold = -1;
                                    color = reovim_lookup_color(i as i32, foreground, &mut bold);
                                    host::update_group(index, |g| {
                                        if bold == 1 {
                                            g.cterm |= 2;
                                            g.cterm_bold = true;
                                        } else if bold == 0 {
                                            g.cterm &= !2;
                                        }
                                    });
                                }
                            }
                            if foreground {
                                host::update_group(index, |g| g.cterm_fg = color.wrapping_add(1));
                                if normal {
                                    reovim_base::editor_globals::set_cterm_normal_fg_color(
                                        color.wrapping_add(1),
                                    );
                                }
                            } else {
                                host::update_group(index, |g| g.cterm_bg = color.wrapping_add(1));
                                if normal {
                                    reovim_base::editor_globals::set_cterm_normal_bg_color(
                                        color.wrapping_add(1),
                                    );
                                    if !crate::upcalls_l6_ui::reovim_upcall_l6u_rgb_attached()
                                        && color >= 0
                                    {
                                        let dark =
                                            classify_cterm_dark_bg(*host::terminal_colors(), color);
                                        if let Some(dark) = dark
                                            && dark != (**host::background() == b'd')
                                            && !crate::options::lifecycle::reovim_option_was_set(
                                                host::background_index(),
                                            )
                                        {
                                            set_background(dark);
                                            crate::options::lifecycle::reovim_reset_option_was_set(
                                                host::background_index(),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                    b"GUIFG" | b"GUIBG" | b"GUISP" => {
                        let cur = host::get_group(index);
                        let (mut color, mut color_index) = match key_bytes {
                            b"GUIFG" => (cur.rgb_fg, cur.rgb_fg_index),
                            b"GUIBG" => (cur.rgb_bg, cur.rgb_bg_index),
                            _ => (cur.rgb_sp, cur.rgb_sp_index),
                        };
                        did_change =
                            reovim_set_gui_color(index, init, arg, &mut color, &mut color_index);
                        host::update_group(index, |g| match key_bytes {
                            b"GUIFG" => {
                                g.rgb_fg = color;
                                g.rgb_fg_index = color_index;
                            }
                            b"GUIBG" => {
                                g.rgb_bg = color;
                                g.rgb_bg_index = color_index;
                            }
                            _ => {
                                g.rgb_sp = color;
                                g.rgb_sp_index = color_index;
                            }
                        });
                        if normal {
                            match key_bytes {
                                b"GUIFG" => *host::normal_fg_mut() = color,
                                b"GUIBG" => *host::normal_bg_mut() = color,
                                _ => reovim_base::editor_globals::set_normal_sp(color),
                            }
                        }
                    }
                    b"BLEND" => {
                        let blend = if &argument[..argument_length] != b"NONE" {
                            host::parse_long(&argument[..argument_length]) as i32
                        } else {
                            -1
                        };
                        host::update_group(index, |g| g.blend = blend);
                    }
                    _ => {
                        command_error(13, Some(core::ffi::CStr::from_ptr(key_start.cast())));
                        error = true;
                        break;
                    }
                }
                host::update_group(index, |g| {
                    g.cleared = false;
                    if !init || g.set & 8 == 0 {
                        g.link = 0;
                    }
                });
            }
        }
        let mut changed_highlight = false;
        if !error && normal {
            reovim_highlight_attr_set_all();
            if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(5) && *host::starting() == 0 {
                crate::upcalls_l6_ui::reovim_upcall_l6u_refresh();
            } else {
                crate::upcalls_l6_ui::reovim_upcall_l6u_default_colors_set();
            }
            changed_highlight = true;
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(40);
        } else {
            set_attr(index);
        }
        let mut ctx = host::get_group(index).script_context;
        update_script(&mut ctx);
        host::update_group(index, |g| g.script_context = ctx);
        let after = host::get_group(index);
        if (did_change || !after.same_fields(&before)) && !changed_highlight {
            if !reovim_base::editor_globals::updating_screen() {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(40);
            }
            reovim_base::editor_globals::set_need_highlight_changed(true);
        }
    }
}
/// # Safety
/// Command is a terminated native highlight command; callbacks follow native reentrancy rules.
pub use highlight_command as reovim_do_highlight;
// Support initializer is deliberately excluded from the original-function count.
/// # Safety
/// Host references writable native normal-color state.
pub use restore_terminal_colors as reovim_restore_cterm_colors;

pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_cursor_mode_uses_syn_id as cursor_uses_group;
pub use reovim_init_highlight as init_highlight;
pub use reovim_name_to_color as name_to_color;

/// Parses a non-negative ASCII integer prefix matching `atoi` on a digit-leading argument.
fn parse_cterm_color_number(bytes: &[u8]) -> i32 {
    let mut acc: i64 = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
    }
    acc as i32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CtermColorArg {
    Number(i32),
    NormalFg,
    NormalBg,
    Named,
}

fn classify_cterm_color_arg(arg: &[u8]) -> CtermColorArg {
    if arg.first().is_some_and(u8::is_ascii_digit) {
        CtermColorArg::Number(parse_cterm_color_number(arg))
    } else if arg.eq_ignore_ascii_case(b"fg") {
        CtermColorArg::NormalFg
    } else if arg.eq_ignore_ascii_case(b"bg") {
        CtermColorArg::NormalBg
    } else {
        CtermColorArg::Named
    }
}

fn classify_cterm_dark_bg(terminal_colors: i32, color: i32) -> Option<bool> {
    if terminal_colors < 16 {
        Some(color == 0 || color == 4)
    } else if color < 16 {
        Some(color < 7 || color == 8)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_rgb_accepts_six_digit_hex_only() {
        assert_eq!(parse_hex_rgb(b"#000000"), Some(0x000000));
        assert_eq!(parse_hex_rgb(b"#ff80aB"), Some(0xff80ab));
        assert_eq!(parse_hex_rgb(b"#FFFFFF"), Some(0xffffff));
        assert_eq!(parse_hex_rgb(b"#12345"), None);
        assert_eq!(parse_hex_rgb(b"#1234567"), None);
        assert_eq!(parse_hex_rgb(b"#12345g"), None);
        assert_eq!(parse_hex_rgb(b"123456"), None);
        assert_eq!(parse_hex_rgb(b""), None);
    }

    #[test]
    fn resolve_special_or_hex_color_handles_hex_fg_bg_and_unknown() {
        assert_eq!(
            resolve_special_or_hex_color(b"#1a2b3c", 0x111111, 0x222222),
            Some((0x1a2b3c, -2))
        );
        assert_eq!(
            resolve_special_or_hex_color(b"FG", 0x111111, 0x222222),
            Some((0x111111, -3))
        );
        assert_eq!(
            resolve_special_or_hex_color(b"foreground", 0x111111, 0x222222),
            Some((0x111111, -3))
        );
        assert_eq!(
            resolve_special_or_hex_color(b"bg", 0x111111, 0x222222),
            Some((0x222222, -4))
        );
        assert_eq!(
            resolve_special_or_hex_color(b"Background", 0x111111, 0x222222),
            Some((0x222222, -4))
        );
        assert_eq!(
            resolve_special_or_hex_color(b"Red", 0x111111, 0x222222),
            None
        );
    }

    #[test]
    fn find_cterm_color_index_matches_case_insensitively() {
        assert_eq!(find_cterm_color_index(b"Black"), Some(0));
        assert_eq!(find_cterm_color_index(b"darkblue"), Some(1));
        assert_eq!(find_cterm_color_index(b"LIGHTRED"), Some(21));
        assert_eq!(find_cterm_color_index(b"none"), Some(27));
        assert_eq!(find_cterm_color_index(b""), None);
        assert_eq!(find_cterm_color_index(b"Chartreuse"), None);
    }

    #[test]
    fn parse_and_format_attr_list_roundtrip() {
        let mask = parse_attr_list(b"bold,italic,undercurl").unwrap();
        assert_eq!(mask, 2 | 4 | 16);
        let mut buf = [0u8; 100];
        format_attr_list(mask, &mut buf);
        let len = buf.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&buf[..len], b"bold,undercurl,italic");

        // Later underline style replaces earlier underline style bits (0x38).
        assert_eq!(parse_attr_list(b"underline,underdashed"), Some(40));
        // Case-insensitive + NONE.
        assert_eq!(parse_attr_list(b"NONE"), Some(0));
        assert_eq!(parse_attr_list(b"BOLD,Reverse"), Some(2 | 1));
        // Invalid attribute fails.
        assert_eq!(parse_attr_list(b"bold,unknown"), None);
    }

    #[test]
    fn compute_highlight_cmd_context_tracks_default_link_clear_and_extra_args() {
        assert_eq!(
            compute_highlight_cmd_context(b""),
            HighlightCmdContext {
                pattern_offset: 0,
                expand_nothing: false,
                include_default: true,
                include_link: 2,
                list_highlights: false,
            }
        );
        assert_eq!(
            compute_highlight_cmd_context(b"def"),
            HighlightCmdContext {
                pattern_offset: 0,
                expand_nothing: false,
                include_default: true,
                include_link: 2,
                list_highlights: false,
            }
        );
        assert_eq!(
            compute_highlight_cmd_context(b"default link Foo Bar"),
            HighlightCmdContext {
                pattern_offset: 17,
                expand_nothing: false,
                include_default: false,
                include_link: 0,
                list_highlights: false,
            }
        );
        assert_eq!(
            compute_highlight_cmd_context(b"default link Foo Bar extra"),
            HighlightCmdContext {
                pattern_offset: 17,
                expand_nothing: true,
                include_default: false,
                include_link: 0,
                list_highlights: false,
            }
        );
        assert_eq!(
            compute_highlight_cmd_context(b"clear Group"),
            HighlightCmdContext {
                pattern_offset: 6,
                expand_nothing: false,
                include_default: false,
                include_link: 0,
                list_highlights: false,
            }
        );
        assert_eq!(
            compute_highlight_cmd_context(b"Ni "),
            HighlightCmdContext {
                pattern_offset: 0,
                expand_nothing: true,
                include_default: false,
                include_link: 0,
                list_highlights: true,
            }
        );
    }

    #[test]
    fn parse_cterm_color_number_stops_at_non_digit() {
        assert_eq!(parse_cterm_color_number(b"0"), 0);
        assert_eq!(parse_cterm_color_number(b"255"), 255);
        assert_eq!(parse_cterm_color_number(b"42px"), 42);
        assert_eq!(parse_cterm_color_number(b""), 0);
    }

    #[test]
    fn classify_cterm_color_arg_distinguishes_number_fg_bg_and_named() {
        assert_eq!(classify_cterm_color_arg(b"12"), CtermColorArg::Number(12));
        assert_eq!(classify_cterm_color_arg(b"fg"), CtermColorArg::NormalFg);
        assert_eq!(classify_cterm_color_arg(b"FG"), CtermColorArg::NormalFg);
        assert_eq!(classify_cterm_color_arg(b"Bg"), CtermColorArg::NormalBg);
        assert_eq!(classify_cterm_color_arg(b"Red"), CtermColorArg::Named);
        assert_eq!(classify_cterm_color_arg(b"fg2"), CtermColorArg::Named);
    }

    #[test]
    fn classify_cterm_dark_bg_handles_8_and_16_plus_palettes() {
        assert_eq!(classify_cterm_dark_bg(8, 0), Some(true));
        assert_eq!(classify_cterm_dark_bg(8, 4), Some(true));
        assert_eq!(classify_cterm_dark_bg(8, 7), Some(false));
        assert_eq!(classify_cterm_dark_bg(256, 6), Some(true));
        assert_eq!(classify_cterm_dark_bg(256, 7), Some(false));
        assert_eq!(classify_cterm_dark_bg(256, 8), Some(true));
        assert_eq!(classify_cterm_dark_bg(256, 15), Some(false));
        assert_eq!(classify_cterm_dark_bg(256, 16), None);
    }

    #[test]
    fn parse_highlight_color_query_handles_short_case_and_hex_suffix() {
        assert_eq!(
            parse_highlight_color_query(b"fg"),
            Some(HighlightColorQuery {
                channel: HighlightColorChannel::Fg,
                prefer_hex: false,
            })
        );
        assert_eq!(
            parse_highlight_color_query(b"BG#"),
            Some(HighlightColorQuery {
                channel: HighlightColorChannel::Bg,
                prefer_hex: true,
            })
        );
        assert_eq!(
            parse_highlight_color_query(b"sp#"),
            Some(HighlightColorQuery {
                channel: HighlightColorChannel::Sp,
                prefer_hex: true,
            })
        );
        assert_eq!(
            parse_highlight_color_query(b"Font"),
            Some(HighlightColorQuery {
                channel: HighlightColorChannel::Font,
                prefer_hex: false,
            })
        );
        assert_eq!(parse_highlight_color_query(b""), None);
        assert_eq!(parse_highlight_color_query(b"f"), None);
        assert_eq!(parse_highlight_color_query(b"fo"), None);
    }

    #[test]
    fn has_highlight_attr_matches_exact_underline_style_and_single_bits() {
        // Underline style bits live in 0x38 and must match the exact style value.
        assert!(has_highlight_attr(0x10 | 0x02, 0x10));
        assert!(!has_highlight_attr(0x18, 0x10));
        assert!(has_highlight_attr(0x10 | 0x02, 0x02));
        assert!(!has_highlight_attr(0x10, 0x02));
    }

    #[test]
    fn classify_color_index_and_completion_entry_map_all_variants() {
        assert_eq!(classify_color_index(5), ColorIndexTarget::TableIndex(5));
        assert_eq!(classify_color_index(-1), ColorIndexTarget::None);
        assert_eq!(classify_color_index(-2), ColorIndexTarget::Hex);
        assert_eq!(classify_color_index(-3), ColorIndexTarget::Fg);
        assert_eq!(classify_color_index(-4), ColorIndexTarget::Bg);
        assert_eq!(classify_color_index(-5), ColorIndexTarget::Invalid);

        assert_eq!(
            classify_highlight_completion_entry(-1, 3, false, false, 1, 1, 1),
            HighlightCompletionEntry::End
        );
        assert_eq!(
            classify_highlight_completion_entry(1, 3, true, true, 1, 1, 1),
            HighlightCompletionEntry::Cleared
        );
        assert_eq!(
            classify_highlight_completion_entry(1, 3, true, false, 1, 1, 1),
            HighlightCompletionEntry::Group(1)
        );
        assert_eq!(
            classify_highlight_completion_entry(3, 3, false, false, 1, 1, 1),
            HighlightCompletionEntry::Keyword(c"none")
        );
        assert_eq!(
            classify_highlight_completion_entry(4, 3, false, false, 1, 1, 1),
            HighlightCompletionEntry::Keyword(c"default")
        );
        assert_eq!(
            classify_highlight_completion_entry(5, 3, false, false, 1, 1, 1),
            HighlightCompletionEntry::Keyword(c"link")
        );
        assert_eq!(
            classify_highlight_completion_entry(6, 3, false, false, 1, 1, 1),
            HighlightCompletionEntry::Keyword(c"clear")
        );
        assert_eq!(
            classify_highlight_completion_entry(7, 3, false, false, 1, 1, 1),
            HighlightCompletionEntry::End
        );
    }

    #[test]
    fn next_highlight_arg_parses_keys_quoted_values_none_and_errors() {
        let input = b"guifg=#ff0000 font='JetBrains Mono' NONE gui = bold";
        let (t1, p1) = next_highlight_arg(input, 0).unwrap().unwrap();
        match t1 {
            HighlightArgToken::KeyValue {
                key,
                key_len,
                value,
                key_start,
            } => {
                assert_eq!(&key[..key_len], b"GUIFG");
                assert_eq!(value, b"#ff0000");
                assert_eq!(key_start, 0);
            }
            _ => panic!("expected KeyValue"),
        }
        let (t2, p2) = next_highlight_arg(input, p1).unwrap().unwrap();
        match t2 {
            HighlightArgToken::KeyValue {
                key,
                key_len,
                value,
                ..
            } => {
                assert_eq!(&key[..key_len], b"FONT");
                assert_eq!(value, b"JetBrains Mono");
            }
            _ => panic!("expected KeyValue"),
        }
        let (t3, p3) = next_highlight_arg(input, p2).unwrap().unwrap();
        assert_eq!(t3, HighlightArgToken::NoneKey);
        let (t4, p4) = next_highlight_arg(input, p3).unwrap().unwrap();
        match t4 {
            HighlightArgToken::KeyValue {
                key,
                key_len,
                value,
                ..
            } => {
                assert_eq!(&key[..key_len], b"GUI");
                assert_eq!(value, b"bold");
            }
            _ => panic!("expected KeyValue"),
        }
        assert!(next_highlight_arg(input, p4).is_none());

        assert_eq!(
            next_highlight_arg(b"=foo", 0),
            Some(Err(HighlightArgError::LeadingEquals { key_start: 0 }))
        );
        assert_eq!(
            next_highlight_arg(b"guifg", 0),
            Some(Err(HighlightArgError::MissingEquals { key_start: 0 }))
        );
        assert_eq!(
            next_highlight_arg(b"font='unterminated", 0),
            Some(Err(HighlightArgError::MissingClosingQuote { key_start: 0 }))
        );
        assert_eq!(
            next_highlight_arg(b"guifg=", 0),
            Some(Err(HighlightArgError::EmptyArgument { key_start: 0 }))
        );
        assert_eq!(
            next_highlight_arg(b"guifg=''", 0),
            Some(Err(HighlightArgError::EmptyArgument { key_start: 0 }))
        );
        let long_key = [b'a'; 64];
        assert_eq!(
            next_highlight_arg(&long_key, 0),
            Some(Err(HighlightArgError::TooLong))
        );
    }

    #[test]
    fn parse_highlight_command_header_covers_all_forms() {
        assert_eq!(
            parse_highlight_command_header(b"", false),
            HighlightCommandHead::ListAll
        );
        assert_eq!(
            parse_highlight_command_header(b"| echo hi", false),
            HighlightCommandHead::ListAll
        );
        assert_eq!(
            parse_highlight_command_header(b"Normal", false),
            HighlightCommandHead::ShowGroup {
                name_start: 0,
                name_len: 6,
            }
        );
        assert_eq!(
            parse_highlight_command_header(b"clear", false),
            HighlightCommandHead::ClearAll
        );
        assert_eq!(
            parse_highlight_command_header(b"clear Normal", false),
            HighlightCommandHead::Define {
                default: false,
                clear: true,
                name_start: 6,
                name_len: 6,
                rest_start: 12,
            }
        );
        assert_eq!(
            parse_highlight_command_header(b"default link Foo NONE", false),
            HighlightCommandHead::Link {
                default: true,
                from_start: 13,
                from_len: 3,
                to_start: 17,
                to_len: 4,
                to_is_none: true,
            }
        );
        assert_eq!(
            parse_highlight_command_header(b"link Foo", false),
            HighlightCommandHead::LinkError {
                kind: 1,
                from_start: 5,
            }
        );
        assert_eq!(
            parse_highlight_command_header(b"link Foo Bar Baz", false),
            HighlightCommandHead::LinkError {
                kind: 2,
                from_start: 5,
            }
        );
        assert_eq!(
            parse_highlight_command_header(b"default Normal guifg=#ffffff", false),
            HighlightCommandHead::Define {
                default: true,
                clear: false,
                name_start: 8,
                name_len: 6,
                rest_start: 15,
            }
        );
    }

    #[test]
    fn safe_group_table_push_update_scratch_and_equality() {
        retired::clear_groups();
        assert_eq!(host::groups_len(), 0);
        let mut g1 = Group::zeroed();
        g1.rgb_fg = 0x112233;
        g1.rgb_fg_index = 4;
        g1.gui = 2;
        let id1 = host::push_group(g1);
        assert_eq!(id1, 1);
        assert_eq!(host::groups_len(), 1);
        let got = host::get_group(0);
        assert!(got.same_fields(&g1));

        host::update_group(0, |g| {
            g.blend = 15;
            g.cleared = false;
        });
        let updated = host::get_group(0);
        assert!(!updated.same_fields(&g1));
        assert_eq!(updated.blend, 15);

        host::ensure_group_len(11);
        assert_eq!(host::groups_len(), 11);
        host::truncate_groups(1);
        assert_eq!(host::groups_len(), 1);
        retired::clear_groups();
        assert_eq!(host::groups_len(), 0);
    }
}
