//! Highlight groups borrow native arrays, maps and namespace callbacks.
pub mod boundary;
mod init_tables;
pub mod retired;
use crate::garray::{self, GArray};
use crate::value::expression::evaluator::parser::ScriptContext;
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
#[repr(C)]
pub struct ColorName {
    pub name: *const u8,
    pub color: i32,
}
pub(crate) const COLORS_COUNT: usize = 708;
#[repr(C)]
pub struct GroupHost(pub u8);

impl GroupHost {
    #[inline(always)]
    pub(crate) fn groups(&self) -> *mut GArray {
        &raw mut retired::highlight_ga
    }
    #[inline(always)]
    pub(crate) fn normal_fg(&self) -> *const i32 {
        (&raw mut crate::startup::globals_retired::normal_fg)
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn normal_bg(&self) -> *const i32 {
        (&raw mut crate::startup::globals_retired::normal_bg)
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn colors(&self) -> *const ColorName {
        (&raw const retired::color_name_table).cast::<ColorName>()
    }
    #[inline(always)]
    pub(crate) fn include_none(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::include_none).cast()
    }
    #[inline(always)]
    pub(crate) fn include_default(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::include_default).cast()
    }
    #[inline(always)]
    pub(crate) fn include_link(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::include_link).cast()
    }
    #[inline(always)]
    pub(crate) fn normal_sp(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::normal_sp).cast()
    }
    #[inline(always)]
    pub(crate) fn normal_cterm_bg(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::cterm_normal_bg_color).cast()
    }
    #[inline(always)]
    pub(crate) fn need_changed(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_highlight_changed).cast()
    }
    #[inline(always)]
    pub(crate) fn background(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_bg).cast()
    }
    #[inline(always)]
    pub(crate) fn user_attributes(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::highlight_user).cast()
    }
    #[inline(always)]
    pub(crate) fn inactive_attributes(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::highlight_stlnc).cast()
    }
    #[inline(always)]
    pub(crate) fn core(&self) -> *const crate::highlight::core::Host {
        &raw const crate::highlight::core::retired::reovim_highlight_core_host
    }
    #[inline(always)]
    pub(crate) fn messages(&self) -> *const crate::message::Host {
        &raw const crate::message::retired::reovim_message_core_host
    }
}
unsafe fn set_background(dark: bool, h: &GroupHost) {
    unsafe {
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
        crate::options::reovim_set_option_value_give_err(
            h.background_index(),
            value,
            0,
            (*h.messages()).options(),
        );
    }
}
unsafe fn group_error(kind: i32, h: &GroupHost) {
    unsafe {
        if !(0..4).contains(&kind) {
            std::process::abort();
        }
        let messages = &*h.messages();
        if kind == 1 {
            crate::message::reovim_msg_source(messages.warning_highlight(), messages);
        }
        let text =
            (crate::input::prompt::prompt_hf::translate)(*h.error_texts().add(kind as usize));
        crate::message::reovim_emsg(text, messages);
    }
}
unsafe fn command_error(kind: i32, text: *const u8, h: &GroupHost) {
    unsafe {
        if !(0..14).contains(&kind) {
            std::process::abort();
        }
        let messages = &*h.messages();
        let format = *h.command_error_texts().add(kind as usize);
        if matches!(kind, 3 | 5 | 10 | 11) {
            crate::message::reovim_emsg(
                (crate::input::prompt::prompt_hf::translate)(format),
                messages,
            );
        } else {
            crate::message::typed_error(format, text, false, messages);
        }
    }
}
unsafe fn group(h: &GroupHost, index: i32) -> *mut Group {
    unsafe { (*h.groups()).data.cast::<Group>().add(index as usize) }
}
unsafe fn lookup(h: &GroupHost, name: *const u8, len: usize) -> i32 {
    unsafe {
        if len == 0 || len > 200 {
            return 0;
        }
        // Group names are almost always short: zero a 32-byte buffer instead of 201 bytes.
        let mut short = [0u8; 32];
        let mut long;
        let upper: &mut [u8] = if len < short.len() {
            &mut short
        } else {
            long = [0u8; 201];
            &mut long
        };
        for (i, c) in upper.iter_mut().take(len).enumerate() {
            *c = (*name.add(i)).to_ascii_uppercase();
        }
        h.lookup_name(upper.as_ptr())
    }
}
/// # Safety
/// Name has len readable bytes, host points to the native highlight map.
pub unsafe extern "C" fn reovim_syn_name2id_len(
    name: *const u8,
    len: usize,
    host: *const GroupHost,
) -> i32 {
    unsafe { lookup(&*host, name, len) }
}
/// # Safety
/// Index names a live native highlight group.
pub unsafe extern "C" fn reovim_highlight_clear(index: i32, host: *const GroupHost) {
    unsafe {
        let g = group(&*host, index);
        (*g).cleared = true;
        (*g).attr = 0;
        (*g).cterm = 0;
        (*g).cterm_bold = false;
        (*g).cterm_fg = 0;
        (*g).cterm_bg = 0;
        (*g).gui = 0;
        (*g).rgb_fg = -1;
        (*g).rgb_bg = -1;
        (*g).rgb_sp = -1;
        (*g).rgb_fg_index = -1;
        (*g).rgb_bg_index = -1;
        (*g).rgb_sp_index = -1;
        (*g).blend = -1;
        (*g).link = (*g).default_link;
        (*g).script_context = (*g).default_context;
    }
}
unsafe fn add_group(h: &GroupHost, name: *const u8, len: usize) -> i32 {
    unsafe {
        for i in 0..len {
            let c = *name.add(i);
            if !crate::unicode::reovim_isprint(c as i32, (*(*h.messages()).text()).chartab()) {
                group_error(0, h);
                return 0;
            } else if !c.is_ascii_alphanumeric() && !matches!(c, b'_' | b'.' | b'@' | b'-') {
                group_error(1, h);
                return 0;
            }
        }
        let mut parent = 0;
        if len > 1
            && *name == b'@'
            && let Some(i) = (0..len).rev().find(|&i| *name.add(i) == b'.')
        {
            parent = check_group(h, name, i);
        }
        if (*h.groups()).data.is_null() {
            (*h.groups()).itemsize = mem::size_of::<Group>() as i32;
            garray::reovim_ga_set_growsize(h.array(), h.groups(), 10);
            garray::grow(h.array(), h.groups(), 450);
        }
        if (*h.groups()).len >= 20000 {
            group_error(2, h);
            return 0;
        }
        garray::grow(h.array(), h.groups(), 1);
        let g = group(h, (*h.groups()).len);
        (*h.groups()).len += 1;
        ptr::write_bytes(g, 0, 1);
        (*g).name = crate::allocation::reovim_arena_memdupz(
            h.name_arena(),
            name,
            len,
            (*h.messages()).allocation(),
        );
        (*g).rgb_fg = -1;
        (*g).rgb_bg = -1;
        (*g).rgb_sp = -1;
        (*g).rgb_fg_index = -1;
        (*g).rgb_bg_index = -1;
        (*g).rgb_sp_index = -1;
        (*g).blend = -1;
        (*g).uppercase_name = crate::allocation::reovim_arena_allocz(
            h.name_arena(),
            len,
            (*h.messages()).allocation(),
        );
        (*g).parent = parent;
        (*g).cleared = true;
        crate::text::reovim_text_upper((*g).uppercase_name, name, len, false);
        let id = (*h.groups()).len;
        h.put_name((*g).uppercase_name, id);
        id
    }
}
/// # Safety
/// Name has len readable bytes and host points to native highlight storage.
pub unsafe extern "C" fn reovim_syn_add_group(
    name: *const u8,
    len: usize,
    host: *const GroupHost,
) -> i32 {
    unsafe { add_group(&*host, name, len) }
}
unsafe fn check_group(h: &GroupHost, name: *const u8, len: usize) -> i32 {
    unsafe {
        if len > 200 {
            group_error(3, h);
            return 0;
        }
        let id = lookup(h, name, len);
        if id == 0 { add_group(h, name, len) } else { id }
    }
}
/// # Safety
/// Name has len readable bytes and host points to native highlight storage.
pub unsafe extern "C" fn reovim_syn_check_group(
    name: *const u8,
    len: usize,
    host: *const GroupHost,
) -> i32 {
    unsafe { check_group(&*host, name, len) }
}
unsafe fn final_id(h: &GroupHost, namespace: *mut i32, id: *mut i32) -> bool {
    unsafe {
        let mut current = *id;
        let mut used = false;
        if current > (*h.groups()).len || current < 1 {
            *id = 0;
            return false;
        }
        for _ in 0..100 {
            let g = group(h, current - 1);
            let check = crate::highlight::core::namespace::ns_get_hl(
                namespace,
                current,
                true,
                (*g).set != 0,
                &*h.core(),
            );
            if check == 0 {
                *id = current;
                return true;
            } else if check > 0 {
                used = true;
                current = check;
                continue;
            }
            if (*g).link > 0 && (*g).link <= (*h.groups()).len {
                current = (*g).link;
            } else if (*g).cleared && (*g).parent > 0 {
                current = (*g).parent;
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
pub unsafe extern "C" fn reovim_syn_ns_get_final_id(
    namespace: *mut i32,
    id: *mut i32,
    host: *const GroupHost,
) -> bool {
    unsafe { final_id(&*host, namespace, id) }
}
/// # Safety
/// ID resolves to a native group; optional and host reference live editor storage.
pub unsafe extern "C" fn reovim_syn_ns_id2attr(
    mut namespace: i32,
    mut id: i32,
    optional: *mut bool,
    host: *const GroupHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if final_id(h, &mut namespace, &mut id) {
            *optional = false;
        }
        let g = group(h, id - 1);
        let attr = crate::highlight::core::namespace::ns_get_hl(
            &mut namespace,
            id,
            false,
            (*g).set != 0,
            &*h.core(),
        );
        if attr >= 0 || (*optional && namespace > 0) {
            attr
        } else {
            (*g).attr
        }
    }
}
/// # Safety
/// Host references mutable native groups and normal colors.
pub unsafe extern "C" fn reovim_highlight_attr_set_all(host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let mut index = 0;
        while index < (*h.groups()).len {
            let g = group(h, index);
            for (source, target) in [
                (
                    ptr::addr_of!((*g).rgb_bg_index),
                    ptr::addr_of_mut!((*g).rgb_bg),
                ),
                (
                    ptr::addr_of!((*g).rgb_fg_index),
                    ptr::addr_of_mut!((*g).rgb_fg),
                ),
                (
                    ptr::addr_of!((*g).rgb_sp_index),
                    ptr::addr_of_mut!((*g).rgb_sp),
                ),
            ] {
                if *source == -3 {
                    *target = *h.normal_fg();
                } else if *source == -4 {
                    *target = *h.normal_bg();
                }
            }
            set_attr(h, index);
            index += 1;
        }
    }
}
/// # Safety
/// Name is NUL-terminated; host references native color names and terminal lookup.
pub unsafe extern "C" fn reovim_name_to_ctermcolor(name: *const u8, host: *const GroupHost) -> i32 {
    unsafe {
        let h = &*host;
        let first = (*name).to_ascii_uppercase();
        for i in (0..h.color_names_count()).rev() {
            let color = *h.color_names().add(i);
            if first == *color && retired::strcasecmp(name.add(1), color.add(1)) == 0 {
                let mut bold = -1;
                return reovim_lookup_color(i as i32, false, &mut bold, h);
            }
        }
        -1
    }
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

/// # Safety
/// Name is NUL-terminated, index is writable and host references native colors.
pub unsafe extern "C" fn reovim_name_to_color(
    name: *const u8,
    index: *mut i32,
    host: *const GroupHost,
) -> i32 {
    unsafe {
        let h = &*host;
        // Preserve short-circuit reads for short strings.
        if *name == b'#' {
            let mut value = 0;
            let mut valid = true;
            for i in 1..=6 {
                let c = *name.add(i);
                let digit = match c {
                    b'0'..=b'9' => c - b'0',
                    b'a'..=b'f' => c - b'a' + 10,
                    b'A'..=b'F' => c - b'A' + 10,
                    _ => {
                        valid = false;
                        break;
                    }
                };
                value = value * 16 + digit as i32;
            }
            if valid && *name.add(7) == 0 {
                *index = -2;
                return value;
            }
        }
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        if name_bytes.eq_ignore_ascii_case(b"bg") || name_bytes.eq_ignore_ascii_case(b"background")
        {
            *index = -4;
            return *h.normal_bg();
        }
        if name_bytes.eq_ignore_ascii_case(b"fg") || name_bytes.eq_ignore_ascii_case(b"foreground")
        {
            *index = -3;
            return *h.normal_fg();
        }
        let mut low = 0;
        let mut high = COLORS_COUNT - 1;
        while low < high {
            let mid = (low + high) / 2;
            let color = h.colors().add(mid);
            let table_name = core::ffi::CStr::from_ptr((*color).name.cast()).to_bytes();
            match cmp_ascii_ignore_case(name_bytes, table_name) {
                core::cmp::Ordering::Less => high = mid,
                core::cmp::Ordering::Greater => low = mid + 1,
                core::cmp::Ordering::Equal => {
                    *index = mid as i32;
                    return (*color).color;
                }
            }
        }
        *index = -1;
        -1
    }
}
/// # Safety
/// Hex buffer has eight writable bytes; nonnegative index names a native color.
pub unsafe extern "C" fn reovim_coloridx_to_name(
    index: i32,
    value: i32,
    hex: *mut u8,
    host: *const GroupHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if index >= 0 {
            return (*h.colors().add(index as usize)).name;
        }
        match index {
            -1 => ptr::null(),
            -3 => c"fg".as_ptr().cast(),
            -4 => c"bg".as_ptr().cast(),
            -2 => {
                h.format_hex(hex, value);
                hex
            }
            _ => std::process::abort(),
        }
    }
}
/// # Safety
/// Host points to native completion state and the native highlight group array.
pub unsafe extern "C" fn reovim_get_highlight_name_ext(
    _expand: *mut c_void,
    index: i32,
    skip_cleared: bool,
    host: *const GroupHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if index < 0 {
            return ptr::null();
        }
        let count = (*h.groups()).len;
        if skip_cleared && index < count && (*group(h, index)).cleared {
            return c"".as_ptr().cast();
        }
        if index == count && *h.include_none() != 0 {
            return c"none".as_ptr().cast();
        } else if index == count + *h.include_none() && *h.include_default() != 0 {
            return c"default".as_ptr().cast();
        } else if index == count + *h.include_none() + *h.include_default()
            && *h.include_link() != 0
        {
            return c"link".as_ptr().cast();
        } else if index == count + *h.include_none() + *h.include_default() + 1
            && *h.include_link() != 0
        {
            return c"clear".as_ptr().cast();
        } else if index >= count {
            return ptr::null();
        }
        (*group(h, index)).name
    }
}
/// # Safety
/// Index is within the native terminal color tables; bold is writable.
pub unsafe extern "C" fn reovim_lookup_color(
    index: i32,
    foreground: bool,
    bold: *mut i32,
    host: *const GroupHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let index = index as usize;
        let mut color = *h.numbers_16().add(index);
        if color < 0 {
            return -1;
        }
        match *h.terminal_colors() {
            8 => {
                color = *h.numbers_8().add(index);
                if foreground {
                    *bold = i32::from(color & 8 != 0);
                }
                color &= 7;
            }
            16 => color = *h.numbers_8().add(index),
            88 => color = *h.numbers_88().add(index),
            colors if colors >= 256 => color = *h.numbers_256().add(index),
            _ => (),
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
    host: *const GroupHost,
) -> bool {
    unsafe {
        let h = &*host;
        let g = group(h, index);
        if initialize && (*g).set & 4 != 0 {
            return false;
        }
        if !initialize {
            (*g).set |= 4;
        }
        let old_color = *color;
        let old_index = *color_index;
        if core::ffi::CStr::from_ptr(arg.cast()).to_bytes() != b"NONE" {
            *color = reovim_name_to_color(arg, color_index, host);
        } else {
            *color = -1;
            *color_index = -1;
        }
        *color != old_color || *color_index != old_index
    }
}
unsafe fn set_attr(h: &GroupHost, index: i32) {
    unsafe {
        let g = group(h, index);
        let attrs = crate::highlight::HlAttrs {
            rgb_ae_attr: (*g).gui,
            cterm_ae_attr: (*g).cterm,
            rgb_fg_color: if (*g).rgb_fg_index != -1 {
                (*g).rgb_fg
            } else {
                -1
            },
            rgb_bg_color: if (*g).rgb_bg_index != -1 {
                (*g).rgb_bg
            } else {
                -1
            },
            rgb_sp_color: if (*g).rgb_sp_index != -1 {
                (*g).rgb_sp
            } else {
                -1
            },
            cterm_fg_color: (*g).cterm_fg as i16,
            cterm_bg_color: (*g).cterm_bg as i16,
            hl_blend: (*g).blend,
            url: -1,
        };
        (*g).attr = crate::highlight::core::hl_get_syn_attr(0, index + 1, attrs, &*h.core());
        if h.cursor_uses_group(index + 1) {
            crate::ui::reovim_ui_mode_info_set((*h.messages()).ui());
        }
    }
}
/// # Safety
/// Index names a live native highlight group.
pub unsafe extern "C" fn reovim_set_hl_attr(index: i32, host: *const GroupHost) {
    unsafe {
        set_attr(&*host, index);
    }
}
/// # Safety
/// Host points to native highlight groups.
pub unsafe extern "C" fn reovim_highlight_has_attr(
    id: i32,
    flag: i32,
    mode: i32,
    host: *const GroupHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if id <= 0 || id > (*h.groups()).len {
            return ptr::null();
        }
        let g = group(h, id - 1);
        let attr = if mode == b'g' as i32 {
            (*g).gui
        } else {
            (*g).cterm
        };
        let present = if flag & 0x38 != 0 {
            attr & 0x38 == flag
        } else {
            attr & flag != 0
        };
        if present {
            c"1".as_ptr().cast()
        } else {
            ptr::null()
        }
    }
}
/// # Safety
/// What is NUL-terminated; host points to native colors, groups and scratch storage.
pub unsafe extern "C" fn reovim_highlight_color(
    id: i32,
    what: *const u8,
    mode: i32,
    host: *const GroupHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if id <= 0 || id > (*h.groups()).len {
            return ptr::null();
        }
        let mut fg = false;
        let mut special = false;
        let mut font = false;
        if (*what).eq_ignore_ascii_case(&b'f') && (*what.add(1)).eq_ignore_ascii_case(&b'g') {
            fg = true;
        } else if (*what).eq_ignore_ascii_case(&b'f')
            && (*what.add(1)).eq_ignore_ascii_case(&b'o')
            && (*what.add(2)).eq_ignore_ascii_case(&b'n')
            && (*what.add(3)).eq_ignore_ascii_case(&b't')
        {
            font = true;
        } else if (*what).eq_ignore_ascii_case(&b's') && (*what.add(1)).eq_ignore_ascii_case(&b'p')
        {
            special = true;
        } else if !((*what).eq_ignore_ascii_case(&b'b')
            && (*what.add(1)).eq_ignore_ascii_case(&b'g'))
        {
            return ptr::null();
        }
        let g = group(h, id - 1);
        if mode == b'g' as i32 {
            if *what.add(2) == b'#' && crate::ui::reovim_ui_rgb_attached((*h.messages()).ui()) {
                let color = if fg {
                    (*g).rgb_fg
                } else if special {
                    (*g).rgb_sp
                } else {
                    (*g).rgb_bg
                };
                if !(0..=0xffffff).contains(&color) {
                    return ptr::null();
                }
                h.format_hex(h.color_scratch(), color);
                return h.color_scratch();
            }
            let (index, value) = if fg {
                ((*g).rgb_fg_index, (*g).rgb_fg)
            } else if special {
                ((*g).rgb_sp_index, (*g).rgb_sp)
            } else {
                ((*g).rgb_bg_index, (*g).rgb_bg)
            };
            return reovim_coloridx_to_name(index, value, h.color_scratch(), host);
        }
        if font || special {
            return ptr::null();
        }
        if mode == b'c' as i32 {
            let color = (if fg { (*g).cterm_fg } else { (*g).cterm_bg }) - 1;
            if color < 0 {
                return ptr::null();
            }
            h.format_number(h.color_scratch(), color);
            return h.color_scratch();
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
    host: *const GroupHost,
) {
    unsafe {
        let h = &*host;
        let destination = group(h, count + index);
        if alternate == 0 {
            ptr::write_bytes(destination, 0, 1);
            (*destination).cterm = *h.highlight_attrs().add(hlf as usize);
            (*destination).gui = *h.highlight_attrs().add(hlf as usize);
        } else {
            ptr::copy(group(h, alternate - 1), destination, 1);
        }
        (*destination).link = 0;
        let source = group(h, id - 1);
        let base = group(h, status - 1);
        (*destination).cterm ^= (*source).cterm ^ (*base).cterm;
        if (*source).cterm_fg != (*base).cterm_fg {
            (*destination).cterm_fg = (*source).cterm_fg;
        }
        if (*source).cterm_bg != (*base).cterm_bg {
            (*destination).cterm_bg = (*source).cterm_bg;
        }
        (*destination).gui ^= (*source).gui ^ (*base).gui;
        if (*source).rgb_fg != (*base).rgb_fg {
            (*destination).rgb_fg = (*source).rgb_fg;
        }
        if (*source).rgb_bg != (*base).rgb_bg {
            (*destination).rgb_bg = (*source).rgb_bg;
        }
        if (*source).rgb_sp != (*base).rgb_sp {
            (*destination).rgb_sp = (*source).rgb_sp;
        }
        (*h.groups()).len = count + index + 1;
        set_attr(h, count + index);
        *table.add(index as usize) = boundary::reovim_group_syn_id2attr(count + index + 1);
    }
}

unsafe fn has_settings(h: &GroupHost, index: i32, check_link: bool) -> bool {
    unsafe {
        let g = group(h, index);
        !(*g).cleared
            && ((*g).attr != 0
                || (*g).cterm_fg != 0
                || (*g).cterm_bg != 0
                || (*g).rgb_fg_index != -1
                || (*g).rgb_bg_index != -1
                || (*g).rgb_sp_index != -1
                || (check_link && (*g).set & 8 != 0))
    }
}
unsafe fn update_script(h: &GroupHost, context: *mut ScriptContext) {
    unsafe {
        *context = *h.script_context();
        let line = context.cast::<u8>().add(h.script_line()).cast::<i32>();
        *line = (*line).wrapping_add(h.source_line());
        crate::lua::converter::executor::reovim_lua_set_sctx(
            context,
            (*(*h.messages()).ui()).lua_runtime(),
        );
    }
}
/// # Safety
/// Index refers to a live native highlight group.
pub unsafe extern "C" fn reovim_hl_has_settings(
    index: i32,
    check_link: bool,
    host: *const GroupHost,
) -> bool {
    unsafe { has_settings(&*host, index, check_link) }
}
/// # Safety
/// Dict follows the native highlight keyset layout; group and callbacks remain live.
pub unsafe extern "C" fn reovim_set_hl_group(
    id: i32,
    attrs: crate::highlight::HlAttrs,
    dict: *const u8,
    link: i32,
    host: *const GroupHost,
) {
    unsafe {
        let h = &*host;
        let index = id - 1;
        let default = attrs.rgb_ae_attr & 0x2000 != 0;
        if default && has_settings(h, index, true) && !*dict.add(h.dict_fields()[0]).cast::<bool>()
        {
            return;
        }
        let g = group(h, index);
        (*g).cleared = false;
        let old_link = (*g).link;
        if link > 0 {
            (*g).link = link;
            update_script(h, ptr::addr_of_mut!((*g).script_context));
            (*g).set |= 8;
            if default {
                (*g).default_link = link;
                update_script(h, ptr::addr_of_mut!((*g).default_context));
            }
        } else {
            (*g).link = 0;
        }
        let keys = *dict.add(h.dict_keys()).cast::<u64>();
        let update = keys & h.dict_masks()[0] != 0 && *dict.add(h.dict_fields()[1]).cast::<bool>();
        (*g).gui = attrs.rgb_ae_attr & !0x2000;
        (*g).rgb_fg = attrs.rgb_fg_color;
        (*g).rgb_bg = attrs.rgb_bg_color;
        (*g).rgb_sp = attrs.rgb_sp_color;
        for (j, destination, value) in [
            (0, ptr::addr_of_mut!((*g).rgb_fg_index), (*g).rgb_fg),
            (1, ptr::addr_of_mut!((*g).rgb_bg_index), (*g).rgb_bg),
            (2, ptr::addr_of_mut!((*g).rgb_sp_index), (*g).rgb_sp),
        ] {
            let offset = h.dict_fields()[if keys & h.dict_masks()[j + 1] != 0 {
                j + 2
            } else {
                j + 5
            }];
            let name = *dict.add(offset).cast::<crate::decoration::ApiObject>();
            if name.kind != 0 {
                if value < 0 {
                    *destination = -1;
                } else if name.kind == 4 && name.data.string.size != 0 {
                    reovim_name_to_color(name.data.string.data, destination, h);
                } else {
                    *destination = -2;
                }
            } else if !update {
                *destination = -1;
            } else if old_link > 0 && value >= 0 {
                let linked = group(h, old_link - 1);
                let inherited = match j {
                    0 => (*linked).rgb_fg_index,
                    1 => (*linked).rgb_bg_index,
                    _ => (*linked).rgb_sp_index,
                };
                *destination = if inherited != -1 { inherited } else { -2 };
            }
        }
        (*g).cterm = attrs.cterm_ae_attr & !0x2000;
        (*g).cterm_bg = attrs.cterm_bg_color as i32;
        (*g).cterm_fg = attrs.cterm_fg_color as i32;
        (*g).cterm_bold = (*g).cterm & 2 != 0;
        if attrs.hl_blend != -1 {
            (*g).blend = attrs.hl_blend;
        } else if !update {
            (*g).blend = -1;
        }
        update_script(h, ptr::addr_of_mut!((*g).script_context));
        (*g).attr = crate::highlight::core::hl_get_syn_attr(0, id, attrs, &*h.core());
        if core::ffi::CStr::from_ptr((*g).uppercase_name.cast()).to_bytes() == b"NORMAL" {
            *h.normal_cterm_fg() = (*g).cterm_fg;
            *h.normal_cterm_bg() = (*g).cterm_bg;
            let changed = *h.normal_bg_mut() != (*g).rgb_bg
                || *h.normal_fg_mut() != (*g).rgb_fg
                || *h.normal_sp() != (*g).rgb_sp;
            *h.normal_fg_mut() = (*g).rgb_fg;
            *h.normal_bg_mut() = (*g).rgb_bg;
            *h.normal_sp() = (*g).rgb_sp;
            if changed {
                reovim_highlight_attr_set_all(h);
            }
            crate::ui::reovim_ui_default_colors_set((*h.messages()).ui());
        } else if h.cursor_uses_group(id) {
            crate::ui::reovim_ui_mode_info_set((*h.messages()).ui());
        }
        if !*h.updating_screen() {
            crate::screen::reovim_redraw_all_later(40, (*h.messages()).screen());
        }
        *h.need_changed() = true;
    }
}

unsafe fn load_colors(h: &GroupHost, name: *mut u8) -> i32 {
    unsafe {
        if *h.loading_colors() {
            return 1;
        }
        *h.loading_colors() = true;
        let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
        let pattern = crate::allocation::reovim_xmalloc(length + 12, (*h.messages()).allocation())
            .cast::<u8>();
        let w = &*h.windows();
        let buffer = *w.current_buf();
        let file = *buffer.cast::<u8>().add(h.buffer_name()).cast::<*mut u8>();
        h.colors_autocmd(true, name, file, buffer);
        // Preserve snprintf truncation if a callback changes the caller's name bytes.
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let mut written = 0;
        for byte in b"colors/".iter().chain(name_bytes).chain(b".*") {
            if written == length + 11 {
                break;
            }
            *pattern.add(written) = *byte;
            written += 1;
        }
        *pattern.add(written) = 0;
        let result = h.source_colors(pattern);
        crate::allocation::reovim_xfree(pattern.cast(), (*h.messages()).allocation());
        if result == 1 {
            let buffer = *w.current_buf();
            let file = *buffer.cast::<u8>().add(h.buffer_name()).cast::<*mut u8>();
            h.colors_autocmd(false, name, file, buffer);
        }
        *h.loading_colors() = false;
        result
    }
}
/// # Safety
/// Colorscheme name remains a valid native string across synchronous callbacks.
pub unsafe extern "C" fn reovim_load_colors(name: *mut u8, host: *const GroupHost) -> i32 {
    unsafe { load_colors(&*host, name) }
}
unsafe fn apply_init_link(h: &GroupHost, entry: &init_tables::InitLink, force: bool, init: bool) {
    unsafe {
        let from_bytes = entry.from.to_bytes();
        let to_bytes = entry.to.to_bytes();
        let from_id = check_group(h, from_bytes.as_ptr(), from_bytes.len());
        let to_id = if to_bytes.is_empty() {
            0
        } else {
            check_group(h, to_bytes.as_ptr(), to_bytes.len())
        };
        if from_id <= 0 {
            return;
        }
        let g = group(h, from_id - 1);
        if force || (*g).default_link == 0 {
            (*g).default_link = to_id;
            update_script(h, ptr::addr_of_mut!((*g).default_context));
        }
        if !init || (*g).set == 0 {
            if to_id > 0 && !force && !init && has_settings(h, from_id - 1, true) {
                return;
            }
            let old_sid = *ptr::addr_of!((*g).script_context)
                .cast::<u8>()
                .add(h.script_id())
                .cast::<i32>();
            let current_sid = *h
                .script_context()
                .cast::<u8>()
                .add(h.script_id())
                .cast::<i32>();
            if (*g).link != to_id || old_sid != current_sid || (*g).cleared {
                if !init {
                    (*g).set |= 8;
                }
                (*g).link = to_id;
                update_script(h, ptr::addr_of_mut!((*g).script_context));
                (*g).cleared = false;
                crate::screen::reovim_redraw_all_later(35, (*h.messages()).screen());
                *h.need_changed() = true;
            }
        }
    }
}

unsafe fn apply_init_gui_color(
    h: &GroupHost,
    index: i32,
    init: bool,
    rgb_idx: i16,
    color: *mut i32,
    color_index: *mut i32,
) -> bool {
    unsafe {
        let g = group(h, index);
        if init && (*g).set & 4 != 0 {
            return false;
        }
        if !init {
            (*g).set |= 4;
        }
        let old_color = *color;
        let old_index = *color_index;
        match rgb_idx {
            -1 => {
                *color = -1;
                *color_index = -1;
            }
            -4 => {
                *color = *h.normal_bg();
                *color_index = -4;
            }
            -3 => {
                *color = *h.normal_fg();
                *color_index = -3;
            }
            idx => {
                *color = (*h.colors().add(idx as usize)).color;
                *color_index = idx as i32;
            }
        }
        *color != old_color || *color_index != old_index
    }
}

unsafe fn apply_init_def(h: &GroupHost, entry: &init_tables::InitDef, force: bool, init: bool) {
    unsafe {
        let name_bytes = entry.name.to_bytes();
        let id = check_group(h, name_bytes.as_ptr(), name_bytes.len());
        if id == 0 {
            return;
        }
        let index = id - 1;
        let default = entry.flags & init_tables::FLAG_DEFAULT != 0;
        if default && has_settings(h, index, true) {
            return;
        }
        let mut before = [0u8; mem::size_of::<Group>()];
        ptr::copy_nonoverlapping(
            group(h, index).cast::<u8>(),
            before.as_mut_ptr(),
            before.len(),
        );
        let normal = entry.flags & init_tables::FLAG_NORMAL != 0;
        if force && init {
            reovim_highlight_clear(index, h);
            (*group(h, index)).set = 0;
        }
        let mut did_change = false;
        if entry.flags & init_tables::FLAG_HAS_CTERM != 0 {
            let g = group(h, index);
            if !init || (*g).set & 2 == 0 {
                if !init {
                    (*g).set |= 2;
                }
                (*g).cterm = entry.cterm;
                (*g).cterm_bold = false;
            }
        }
        if entry.flags & init_tables::FLAG_HAS_GUI != 0 {
            let g = group(h, index);
            if !init || (*g).set & 4 == 0 {
                if !init {
                    (*g).set |= 4;
                }
                (*g).gui = entry.gui;
            }
        }
        if entry.cterm_fg != init_tables::CTERM_UNSET {
            let g = group(h, index);
            if !init || (*g).set & 2 == 0 {
                if !init {
                    (*g).set |= 2;
                }
                if (*g).cterm_bold {
                    (*g).cterm &= !2;
                    (*g).cterm_bold = false;
                }
                let color = if entry.flags & init_tables::FLAG_CTERMFG_NAMED != 0 {
                    let mut bold = -1;
                    let c = reovim_lookup_color(entry.cterm_fg as i32, true, &mut bold, h);
                    let g = group(h, index);
                    if bold == 1 {
                        (*g).cterm |= 2;
                        (*g).cterm_bold = true;
                    } else if bold == 0 {
                        (*g).cterm &= !2;
                    }
                    c
                } else {
                    entry.cterm_fg as i32
                };
                (*group(h, index)).cterm_fg = color.wrapping_add(1);
                if normal {
                    *h.normal_cterm_fg() = color.wrapping_add(1);
                }
            }
        }
        if entry.cterm_bg != init_tables::CTERM_UNSET {
            let g = group(h, index);
            if !init || (*g).set & 2 == 0 {
                if !init {
                    (*g).set |= 2;
                }
                let color = if entry.flags & init_tables::FLAG_CTERMBG_NAMED != 0 {
                    let mut bold = -1;
                    let c = reovim_lookup_color(entry.cterm_bg as i32, false, &mut bold, h);
                    let g = group(h, index);
                    if bold == 1 {
                        (*g).cterm |= 2;
                        (*g).cterm_bold = true;
                    } else if bold == 0 {
                        (*g).cterm &= !2;
                    }
                    c
                } else {
                    entry.cterm_bg as i32
                };
                (*group(h, index)).cterm_bg = color.wrapping_add(1);
                if normal {
                    *h.normal_cterm_bg() = color.wrapping_add(1);
                }
            }
        }
        if entry.rgb_fg_idx != init_tables::RGB_UNSET {
            let g = group(h, index);
            did_change |= apply_init_gui_color(
                h,
                index,
                init,
                entry.rgb_fg_idx,
                ptr::addr_of_mut!((*g).rgb_fg),
                ptr::addr_of_mut!((*g).rgb_fg_index),
            );
            if normal {
                *h.normal_fg_mut() = (*group(h, index)).rgb_fg;
            }
        }
        if entry.rgb_bg_idx != init_tables::RGB_UNSET {
            let g = group(h, index);
            did_change |= apply_init_gui_color(
                h,
                index,
                init,
                entry.rgb_bg_idx,
                ptr::addr_of_mut!((*g).rgb_bg),
                ptr::addr_of_mut!((*g).rgb_bg_index),
            );
            if normal {
                *h.normal_bg_mut() = (*group(h, index)).rgb_bg;
            }
        }
        if entry.rgb_sp_idx != init_tables::RGB_UNSET {
            let g = group(h, index);
            did_change |= apply_init_gui_color(
                h,
                index,
                init,
                entry.rgb_sp_idx,
                ptr::addr_of_mut!((*g).rgb_sp),
                ptr::addr_of_mut!((*g).rgb_sp_index),
            );
            if normal {
                *h.normal_sp() = (*group(h, index)).rgb_sp;
            }
        }
        if entry.flags & init_tables::FLAG_HAS_BLEND != 0 {
            (*group(h, index)).blend = entry.blend as i32;
        }
        let g = group(h, index);
        (*g).cleared = false;
        if !init || (*g).set & 8 == 0 {
            (*g).link = 0;
        }
        let mut changed_highlight = false;
        if normal {
            reovim_highlight_attr_set_all(h);
            if !crate::ui::reovim_ui_has(5, (*h.messages()).ui()) && *h.starting() == 0 {
                crate::ui::reovim_ui_refresh((*h.messages()).ui());
            } else {
                crate::ui::reovim_ui_default_colors_set((*h.messages()).ui());
            }
            changed_highlight = true;
            crate::screen::reovim_redraw_all_later(40, (*h.messages()).screen());
        } else {
            set_attr(h, index);
        }
        update_script(h, ptr::addr_of_mut!((*group(h, index)).script_context));
        let after = core::slice::from_raw_parts(group(h, index).cast::<u8>(), before.len());
        if (did_change || after != before) && !changed_highlight {
            if !*h.updating_screen() {
                crate::screen::reovim_redraw_all_later(40, (*h.messages()).screen());
            }
            *h.need_changed() = true;
        }
    }
}

pub(crate) unsafe fn apply_init_cmdline(h: &GroupHost, reset: bool, init: bool) {
    unsafe {
        apply_init_def(h, &init_tables::INIT_CMDLINE_INTERNAL_ERROR, reset, init);
        for link in &init_tables::INIT_CMDLINE_LINKS {
            apply_init_link(h, link, reset, init);
        }
    }
}

/// # Safety
/// Host owns live highlight state, initialization tables and synchronous callbacks.
pub unsafe extern "C" fn reovim_init_highlight(both: bool, reset: bool, host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let name = crate::value::expression::evaluator::vars::reovim_vars_get_var_value(
            c"g:colors_name".as_ptr().cast(),
            (*h.messages()).vars(),
        );
        if !name.is_null() {
            let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
            let copy = crate::allocation::reovim_xmalloc(length + 1, (*h.messages()).allocation())
                .cast::<u8>();
            ptr::copy_nonoverlapping(name, copy, length + 1);
            let result = load_colors(h, copy);
            crate::allocation::reovim_xfree(copy.cast(), (*h.messages()).allocation());
            if result != 0 {
                return;
            }
        }
        if both {
            *h.had_both() = true;
            for def in &init_tables::INIT_BOTH_DEFS_0 {
                apply_init_def(h, def, reset, true);
            }
            for link in &init_tables::INIT_BOTH_LINKS_1 {
                apply_init_link(h, link, reset, true);
            }
            for def in &init_tables::INIT_BOTH_DEFS_2 {
                apply_init_def(h, def, reset, true);
            }
            for link in &init_tables::INIT_BOTH_LINKS_3 {
                apply_init_link(h, link, reset, true);
            }
            for def in &init_tables::INIT_BOTH_DEFS_4 {
                apply_init_def(h, def, reset, true);
            }
            for link in &init_tables::INIT_BOTH_LINKS_5 {
                apply_init_link(h, link, reset, true);
            }
        } else if !*h.had_both() {
            return;
        }
        let theme_defs: &[init_tables::InitDef] = if **h.background() == b'l' {
            &init_tables::INIT_LIGHT
        } else {
            &init_tables::INIT_DARK
        };
        for def in theme_defs {
            apply_init_def(h, def, reset, true);
        }
        boundary::reovim_group_syn_init_cmdline_highlight(false, false);
    }
}

/// # Safety
/// Host references live built-in group tables, UI attributes and provider caches.
pub unsafe extern "C" fn reovim_highlight_changed(host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let mut status = -1;
        let mut inactive_status = 0;
        *h.need_changed() = false;
        let attributes = h.highlight_attrs().cast_mut();
        *attributes = 0;
        for builtin in 1..h.builtin_count() {
            let name = *h.builtin_names().add(builtin as usize);
            let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
            let id = check_group(h, name, length);
            if id == 0 {
                std::process::abort();
            }
            let mut namespace = -1;
            let mut final_id = id;
            reovim_syn_ns_get_final_id(&mut namespace, &mut final_id, h);
            if builtin == h.inactive_status_group() {
                inactive_status = final_id;
            } else if builtin == h.status_group() {
                status = final_id;
            }
            *attributes.add(builtin as usize) = crate::highlight::core::hl_get_ui_attr(
                namespace,
                builtin,
                final_id,
                builtin == h.inactive_group(),
                &*h.core(),
            );
            if *attributes.add(builtin as usize) != *h.previous_attributes().add(builtin as usize) {
                if builtin == h.message_group() {
                    *h.clear_commandline() = true;
                    *h.message_blending() = crate::highlight::core::syn_attr2entry(
                        *attributes.add(builtin as usize),
                        &*h.core(),
                    )
                    .hl_blend
                        > -1;
                }
                h.group_event(
                    crate::decoration::ApiString {
                        data: name.cast_mut(),
                        size: length,
                    },
                    *attributes.add(builtin as usize),
                );
                *h.previous_attributes().add(builtin as usize) = *attributes.add(builtin as usize);
            }
        }
        garray::grow(h.array(), h.groups(), 10);
        let count = (*h.groups()).len;
        if status == -1 {
            ptr::write_bytes(group(h, count + 9), 0, 1);
            status = count + 10;
        }
        for i in 0..9 {
            let name = [b'U', b's', b'e', b'r', b'1' + i as u8, 0];
            let id = lookup(h, name.as_ptr(), 5);
            if id == 0 {
                *h.user_attributes().add(i) = 0;
                *h.inactive_attributes().add(i) = 0;
            } else {
                let mut optional = false;
                *h.user_attributes().add(i) = reovim_syn_ns_id2attr(-1, id, &mut optional, h);
                reovim_combine_stl_hlt(
                    id,
                    status,
                    inactive_status,
                    count,
                    i as i32,
                    h.inactive_status_group(),
                    h.inactive_attributes(),
                    h,
                );
            }
        }
        (*h.groups()).len = count;
        crate::decoration::reovim_decor_provider_invalidate_hl(h.providers());
    }
}
unsafe fn list_highlight(h: &GroupHost) {
    unsafe {
        for i in (0..10).rev() {
            boundary::reovim_group_highlight_list_two(i, h.display_highlight());
        }
        for _ in 0..40 {
            boundary::reovim_group_highlight_list_two(99, 0);
        }
    }
}
/// # Safety
/// Host references native message services and highlight state.
pub unsafe extern "C" fn reovim_highlight_list(host: *const GroupHost) {
    unsafe {
        list_highlight(&*host);
    }
}
unsafe fn skip_white(mut p: *const u8) -> *const u8 {
    unsafe {
        while matches!(*p, b' ' | b'\t') {
            p = p.add(1);
        }
        p
    }
}
unsafe fn skip_to_white(mut p: *const u8) -> *const u8 {
    unsafe {
        while *p != 0 && !matches!(*p, b' ' | b'\t') {
            p = p.add(1);
        }
        p
    }
}
unsafe fn is_prefix(word: &[u8], p: *const u8, end: *const u8) -> bool {
    unsafe {
        let length = end.offset_from(p) as usize;
        length <= word.len() && word.starts_with(core::slice::from_raw_parts(p, length))
    }
}
/// # Safety
/// Completion state follows native expand_T layout; arg is a terminated command string.
pub unsafe extern "C" fn reovim_set_context_in_highlight_cmd(
    completion: *mut u8,
    arg: *const u8,
    host: *const GroupHost,
) {
    unsafe {
        let h = &*host;
        let context = completion.add(h.completion_context()).cast::<i32>();
        let pattern = completion.add(h.completion_pattern()).cast::<*const u8>();
        *context = h.expand_highlight();
        *pattern = arg;
        *h.include_link().cast_mut() = 2;
        *h.include_default().cast_mut() = 1;
        if *arg == 0 {
            return;
        }
        let mut arg = arg;
        let mut p = skip_to_white(arg);
        if *p == 0 {
            return;
        }
        *h.include_default().cast_mut() = 0;
        if is_prefix(b"default", arg, p) {
            arg = skip_white(p);
            *pattern = arg;
            p = skip_to_white(arg);
        }
        if *p == 0 {
            return;
        }
        *h.include_link().cast_mut() = 0;
        if *arg.add(1) == b'i' && *arg == b'N' {
            list_highlight(h);
        }
        if is_prefix(b"link", arg, p) || is_prefix(b"clear", arg, p) {
            *pattern = skip_white(p);
            p = skip_to_white(*pattern);
            if *p != 0 {
                *pattern = skip_white(p);
                p = skip_to_white(*pattern);
            }
        }
        if *p != 0 {
            *context = h.expand_nothing();
        }
    }
}

unsafe fn list_header(
    h: &GroupHost,
    did_header: bool,
    output_length: i32,
    id: i32,
    force_newline: bool,
) -> bool {
    unsafe {
        let mut endcol = 19;
        let mut newline = true;
        let mut name_col = 0;
        let mut adjust = true;
        if !did_header {
            if !crate::ui::reovim_ui_has(4, (*h.messages()).ui()) || *h.message_column() > 0 {
                crate::message::reovim_msg_putchar(10, h.messages());
            }
            if *h.interrupted() {
                return true;
            }
            name_col = crate::message::reovim_msg_outtrans(
                (*group(h, id - 1)).name,
                0,
                false,
                h.messages(),
            );
            *h.message_column() = name_col;
            endcol = 15;
        } else if (crate::ui::reovim_ui_has(4, (*h.messages()).ui()) || *h.message_silent() != 0)
            && !force_newline
        {
            crate::message::reovim_msg_putchar(32, h.messages());
            adjust = false;
        } else if *h.message_column() + output_length + 1 >= *h.columns() || force_newline {
            crate::message::reovim_msg_putchar(10, h.messages());
            if *h.interrupted() {
                return true;
            }
        } else if *h.message_column() >= endcol {
            newline = false;
        }
        if adjust {
            if *h.message_column() >= endcol {
                endcol = *h.message_column() + 1;
            }
            crate::message::reovim_msg_advance(endcol, h.messages());
        }
        if !did_header {
            if endcol == *h.columns() - 1 && endcol <= name_col {
                crate::message::reovim_msg_putchar(32, h.messages());
            }
            crate::message::reovim_msg_puts_hl(c"xxx".as_ptr().cast(), id, false, h.messages());
            crate::message::reovim_msg_putchar(32, h.messages());
        }
        newline
    }
}
unsafe fn append_listing(buffer: &mut [u8; 100], text: &[u8]) {
    let used = buffer.iter().position(|&c| c == 0).unwrap_or(99);
    let length = text.len().min(99 - used);
    buffer[used..used + length].copy_from_slice(&text[..length]);
    buffer[used + length] = 0;
}
unsafe fn list_argument(
    h: &GroupHost,
    id: i32,
    did_header: bool,
    kind: i32,
    mut integer: i32,
    text: *const u8,
    name: *const u8,
) -> bool {
    unsafe {
        if *h.interrupted() {
            return false;
        }
        if (kind == 2 && text.is_null()) || (kind != 2 && integer == 0) {
            return did_header;
        }
        let mut buffer = [0u8; 100];
        let mut value = buffer.as_ptr();
        if kind == 3 {
            h.format_number(buffer.as_mut_ptr(), integer.wrapping_sub(1));
        } else if kind == 2 {
            value = text;
        } else {
            let mut i = 0;
            while *h.attribute_flags().add(i) != 0 {
                let flag = *h.attribute_flags().add(i);
                if ((flag & 0x38) != 0 && (integer & 0x38) == flag)
                    || ((flag & 0x38) == 0 && (integer & flag) != 0)
                {
                    if buffer[0] != 0 {
                        append_listing(&mut buffer, b",");
                    }
                    append_listing(
                        &mut buffer,
                        core::ffi::CStr::from_ptr((*h.attribute_names().add(i)).cast()).to_bytes(),
                    );
                    if (flag & 0x38) == 0 {
                        integer &= !flag;
                    }
                }
                i += 1;
            }
        }
        let name_length = core::ffi::CStr::from_ptr(name.cast()).count_bytes() as i32;
        list_header(
            h,
            did_header,
            crate::statusline::string_width(value, &*(*(*h.messages()).screen()).status())
                + name_length
                + 1,
            id,
            false,
        );
        if !*h.interrupted() {
            if *name != 0 {
                crate::message::reovim_msg_puts_hl(
                    name,
                    h.display_highlight(),
                    false,
                    h.messages(),
                );
                crate::message::reovim_msg_puts_hl(
                    c"=".as_ptr().cast(),
                    h.display_highlight(),
                    false,
                    h.messages(),
                );
            }
            crate::message::reovim_msg_outtrans(value, 0, false, h.messages());
        }
        true
    }
}
/// # Safety
/// ID and strings follow native highlight listing contracts.
pub unsafe extern "C" fn reovim_highlight_list_arg(
    id: i32,
    did_header: bool,
    kind: i32,
    integer: i32,
    text: *const u8,
    name: *const u8,
    host: *const GroupHost,
) -> bool {
    unsafe { list_argument(&*host, id, did_header, kind, integer, text, name) }
}
/// # Safety
/// ID names a native highlight group and message services remain live.
pub unsafe extern "C" fn reovim_syn_list_header(
    did_header: bool,
    output_length: i32,
    id: i32,
    force_newline: bool,
    host: *const GroupHost,
) -> bool {
    unsafe { list_header(&*host, did_header, output_length, id, force_newline) }
}
/// # Safety
/// ID names a live native group; message callbacks obey native listing lifetime rules.
pub unsafe extern "C" fn reovim_highlight_list_one(id: i32, host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let g = group(h, id - 1);
        if crate::message::reovim_message_filtered((*g).name, h.messages()) {
            return;
        }
        if (*g).parent != 0 && (*g).cleared {
            return;
        }
        let mut did_header = false;
        did_header = list_argument(
            h,
            id,
            did_header,
            1,
            (*g).cterm,
            ptr::null(),
            c"cterm".as_ptr().cast(),
        );
        did_header = list_argument(
            h,
            id,
            did_header,
            3,
            (*g).cterm_fg,
            ptr::null(),
            c"ctermfg".as_ptr().cast(),
        );
        did_header = list_argument(
            h,
            id,
            did_header,
            3,
            (*g).cterm_bg,
            ptr::null(),
            c"ctermbg".as_ptr().cast(),
        );
        did_header = list_argument(
            h,
            id,
            did_header,
            1,
            (*g).gui,
            ptr::null(),
            c"gui".as_ptr().cast(),
        );
        let mut hex = [0u8; 8];
        let color = reovim_coloridx_to_name((*g).rgb_fg_index, (*g).rgb_fg, hex.as_mut_ptr(), h);
        did_header = list_argument(h, id, did_header, 2, 0, color, c"guifg".as_ptr().cast());
        let color = reovim_coloridx_to_name((*g).rgb_bg_index, (*g).rgb_bg, hex.as_mut_ptr(), h);
        did_header = list_argument(h, id, did_header, 2, 0, color, c"guibg".as_ptr().cast());
        let color = reovim_coloridx_to_name((*g).rgb_sp_index, (*g).rgb_sp, hex.as_mut_ptr(), h);
        did_header = list_argument(h, id, did_header, 2, 0, color, c"guisp".as_ptr().cast());
        did_header = list_argument(
            h,
            id,
            did_header,
            3,
            (*g).blend.wrapping_add(1),
            ptr::null(),
            c"blend".as_ptr().cast(),
        );
        if (*g).link != 0 && !*h.interrupted() {
            list_header(h, did_header, 0, id, true);
            did_header = true;
            crate::message::reovim_msg_puts_hl(
                c"links to".as_ptr().cast(),
                h.display_highlight(),
                false,
                h.messages(),
            );
            crate::message::reovim_msg_putchar(32, h.messages());
            let link = (*group(h, id - 1)).link;
            crate::message::reovim_msg_outtrans((*group(h, link - 1)).name, 0, false, h.messages());
        }
        if !did_header {
            list_argument(
                h,
                id,
                did_header,
                2,
                0,
                c"cleared".as_ptr().cast(),
                c"".as_ptr().cast(),
            );
        }
        if *h.verbose() > 0 {
            crate::value::expression::evaluator::message::reovim_message_last_set(
                h.source_messages(),
                (*g).script_context,
            );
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
unsafe fn put_dict(
    dict: &mut crate::decoration::ApiDict,
    key: *const u8,
    value: crate::decoration::ApiObject,
) {
    unsafe {
        let size = core::ffi::CStr::from_ptr(key.cast()).count_bytes();
        dict.items.add(dict.size).write(crate::decoration::ApiPair {
            key: crate::decoration::ApiString {
                data: key.cast_mut(),
                size,
            },
            value,
        });
        dict.size += 1;
    }
}
unsafe fn group_dict(
    h: &GroupHost,
    dict: *mut crate::decoration::ApiDict,
    namespace: i32,
    id: i32,
    arena: *mut crate::script::api_object::UiArena,
) -> bool {
    unsafe {
        let g = group(h, id - 1);
        let mut ns = namespace;
        let link = if namespace == 0 {
            (*g).link
        } else {
            crate::highlight::core::namespace::ns_get_hl(
                &mut ns,
                id,
                true,
                (*g).set != 0,
                &*h.core(),
            )
        };
        if link == -1 {
            return false;
        }
        if namespace == 0 && (*g).cleared && (*g).set == 0 {
            return false;
        }
        ns = namespace;
        let attr = crate::highlight::core::syn_attr2entry(
            if namespace == 0 {
                (*g).attr
            } else {
                crate::highlight::core::namespace::ns_get_hl(
                    &mut ns,
                    id,
                    false,
                    (*g).set != 0,
                    &*h.core(),
                )
            },
            &*h.core(),
        );
        *dict = h.make_dict(arena, h.attribute_dict_size() + 1);
        if attr.rgb_ae_attr & 0x2000 != 0 {
            put_dict(
                &mut *dict,
                c"default".as_ptr().cast(),
                crate::decoration::ApiObject {
                    kind: 1,
                    data: crate::decoration::ApiData { boolean: true },
                },
            );
        }
        if link > 0 {
            debug_assert!(link <= (*h.groups()).len);
            let name = (*group(h, link - 1)).name;
            let size = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
            put_dict(
                &mut *dict,
                c"link".as_ptr().cast(),
                crate::decoration::ApiObject {
                    kind: 4,
                    data: crate::decoration::ApiData {
                        string: crate::decoration::ApiString { data: name, size },
                    },
                },
            );
        }
        let mut cterm = h.make_dict(arena, h.attribute_dict_size());
        crate::highlight::core::dictionary::hlattrs2dict(
            dict,
            ptr::null_mut(),
            attr,
            true,
            true,
            &*h.core(),
        );
        crate::highlight::core::dictionary::hlattrs2dict(
            dict,
            &mut cterm,
            attr,
            false,
            true,
            &*h.core(),
        );
        if cterm.size != 0 {
            put_dict(
                &mut *dict,
                c"cterm".as_ptr().cast(),
                crate::decoration::ApiObject {
                    kind: 6,
                    data: crate::decoration::ApiData { dict: cterm },
                },
            );
        }
        true
    }
}
unsafe fn current_final_id(h: &GroupHost, mut id: i32) -> i32 {
    unsafe {
        let w = &*h.windows();
        let mut ns = *(*w.current_win())
            .cast::<u8>()
            .add(h.active_namespace())
            .cast::<i32>();
        final_id(h, &mut ns, &mut id);
        id
    }
}
/// # Safety
/// ID and namespace follow native highlight lookup contracts; arena outlives the result.
pub unsafe extern "C" fn reovim_hlgroup2dict(
    dict: *mut crate::decoration::ApiDict,
    namespace: i32,
    id: i32,
    arena: *mut crate::script::api_object::UiArena,
    host: *const GroupHost,
) -> bool {
    unsafe { group_dict(&*host, dict, namespace, id, arena) }
}
/// # Safety
/// Options follow the native get_highlight keyset; error and arena are native-owned.
pub unsafe extern "C" fn reovim_ns_get_hl_defs(
    namespace: i32,
    options: *const u8,
    arena: *mut crate::script::api_object::UiArena,
    error: *mut crate::decoration::ApiError,
    host: *const GroupHost,
) -> crate::decoration::ApiDict {
    unsafe {
        let h = &*host;
        let keys = *options.add(h.get_keys()).cast::<u64>();
        let link = keys & h.get_masks()[0] == 0 || *options.add(h.get_fields()[0]).cast::<bool>();
        let mut id = -1;
        if keys & h.get_masks()[2] != 0 {
            let create =
                keys & h.get_masks()[1] == 0 || *options.add(h.get_fields()[1]).cast::<bool>();
            let name = *options
                .add(h.get_fields()[2])
                .cast::<crate::decoration::ApiString>();
            id = if create {
                check_group(h, name.data, name.size)
            } else {
                lookup(h, name.data, name.size)
            };
            if id == 0 && !create {
                return empty_dict();
            }
        } else if keys & h.get_masks()[3] != 0 {
            id = *options.add(h.get_fields()[3]).cast::<i64>() as i32;
        }
        if id != -1 {
            if id < 1 || id > (*h.groups()).len {
                h.id_error(error);
                return empty_dict();
            }
            let mut dict = empty_dict();
            group_dict(
                h,
                &mut dict,
                namespace,
                if link { id } else { current_final_id(h, id) },
                arena,
            );
            return dict;
        }
        if (*error).kind != -1 {
            return empty_dict();
        }
        let mut result = h.make_dict(arena, (*h.groups()).len as usize);
        let mut i = 1;
        while i <= (*h.groups()).len {
            let mut dict = empty_dict();
            if group_dict(h, &mut dict, namespace, i, arena) {
                let id = if link { i } else { current_final_id(h, i) };
                put_dict(
                    &mut result,
                    (*group(h, id - 1)).name,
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
unsafe fn restore_terminal_colors(h: &GroupHost) {
    unsafe {
        *h.normal_fg_mut() = -1;
        *h.normal_bg_mut() = -1;
        *h.normal_sp() = -1;
        *h.normal_cterm_fg() = 0;
        *h.normal_cterm_bg() = 0;
    }
}
unsafe fn highlight_command(h: &GroupHost, mut line: *const u8, force: bool, init: bool) {
    unsafe {
        if !init && ends_command(*line) {
            crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), h.messages());
            let mut id = 1;
            while id <= (*h.groups()).len && !*h.interrupted() {
                reovim_highlight_list_one(id, h);
                id += 1;
            }
            return;
        }
        let mut default = false;
        let mut name_end = skip_to_white(line);
        let mut rest = skip_white(name_end);
        if is_prefix(b"default", line, name_end) {
            default = true;
            line = rest;
            name_end = skip_to_white(line);
            rest = skip_white(name_end);
        }
        let clear = is_prefix(b"clear", line, name_end);
        let link = !clear && is_prefix(b"link", line, name_end);
        if !clear && !link && ends_command(*rest) {
            let id = lookup(h, line, name_end.offset_from(line) as usize);
            if id == 0 {
                command_error(0, line, h);
            } else {
                crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), h.messages());
                reovim_highlight_list_one(id, h);
            }
            return;
        }
        if link {
            let from = rest;
            let from_end = skip_to_white(from);
            let to = skip_white(from_end);
            let to_end = skip_to_white(to);
            if ends_command(*from) || ends_command(*to) {
                command_error(1, from, h);
                return;
            }
            if !ends_command(*skip_white(to_end)) {
                command_error(2, from, h);
                return;
            }
            let from_id = check_group(h, from, from_end.offset_from(from) as usize);
            let to_id = if core::ffi::CStr::from_ptr(to.cast())
                .to_bytes()
                .starts_with(b"NONE")
            {
                0
            } else {
                check_group(h, to, to_end.offset_from(to) as usize)
            };
            let mut g = ptr::null_mut();
            if from_id > 0 {
                g = group(h, from_id - 1);
                if default && (force || (*g).default_link == 0) {
                    (*g).default_link = to_id;
                    update_script(h, ptr::addr_of_mut!((*g).default_context));
                }
            }
            if from_id > 0 && (!init || (*g).set == 0) {
                if to_id > 0 && !force && !init && has_settings(h, from_id - 1, default) {
                    if !h.sourcing_named() && !default {
                        command_error(3, ptr::null(), h);
                    }
                } else {
                    let old_sid = *ptr::addr_of!((*g).script_context)
                        .cast::<u8>()
                        .add(h.script_id())
                        .cast::<i32>();
                    let current_sid = *h
                        .script_context()
                        .cast::<u8>()
                        .add(h.script_id())
                        .cast::<i32>();
                    if (*g).link != to_id || old_sid != current_sid || (*g).cleared {
                        if !init {
                            (*g).set |= 8;
                        }
                        (*g).link = to_id;
                        update_script(h, ptr::addr_of_mut!((*g).script_context));
                        (*g).cleared = false;
                        crate::screen::reovim_redraw_all_later(35, (*h.messages()).screen());
                        *h.need_changed() = true;
                    }
                }
            }
            return;
        }
        if clear {
            line = rest;
            if ends_command(*line) {
                crate::value::expression::evaluator::parser::reovim_do_unlet(
                    (*(*h.messages()).vars()).evaluator(),
                    c"g:colors_name".as_ptr().cast(),
                    c"g:colors_name".to_bytes().len(),
                    true,
                );
                restore_terminal_colors(h);
                let mut i = 0;
                while i < (*h.groups()).len {
                    reovim_highlight_clear(i, h);
                    i += 1;
                }
                reovim_init_highlight(true, true, h);
                reovim_highlight_changed(h);
                crate::screen::reovim_redraw_all_later(40, (*h.messages()).screen());
                return;
            }
            name_end = skip_to_white(line);
            rest = skip_white(name_end);
        }
        let id = check_group(h, line, name_end.offset_from(line) as usize);
        if id == 0 {
            return;
        }
        let index = id - 1;
        if default && has_settings(h, index, true) {
            return;
        }
        // Compare the native representation, including its existing initialized padding.
        let mut before = [0u8; mem::size_of::<Group>()];
        ptr::copy_nonoverlapping(
            group(h, index).cast::<u8>(),
            before.as_mut_ptr(),
            before.len(),
        );
        let normal = core::ffi::CStr::from_ptr((*group(h, index)).uppercase_name.cast()).to_bytes()
            == b"NORMAL";
        if clear || (force && init) {
            reovim_highlight_clear(index, h);
            if !clear {
                (*group(h, index)).set = 0;
            }
        }
        let mut did_change = false;
        let mut error = false;
        let mut key = [0u8; 64];
        let mut argument = [0u8; 512];
        if !clear {
            while !ends_command(*rest) {
                let key_start = rest;
                if *rest == b'=' {
                    command_error(4, key_start, h);
                    error = true;
                    break;
                }
                while *rest != 0 && !matches!(*rest, b' ' | b'\t' | b'=') {
                    rest = rest.add(1);
                }
                let key_length = rest.offset_from(key_start) as usize;
                if key_length > 63 {
                    command_error(5, ptr::null(), h);
                    error = true;
                    break;
                }
                for (i, byte) in key[..key_length].iter_mut().enumerate() {
                    *byte = (*key_start.add(i)).to_ascii_uppercase();
                }
                key[key_length] = 0;
                rest = skip_white(rest);
                let key_bytes = &key[..key_length];
                if key_bytes == b"NONE" {
                    let g = group(h, index);
                    if !init || (*g).set == 0 {
                        if !init {
                            (*g).set |= 6;
                        }
                        reovim_highlight_clear(index, h);
                    }
                    continue;
                }
                if *rest != b'=' {
                    command_error(6, key_start, h);
                    error = true;
                    break;
                }
                rest = skip_white(rest.add(1));
                let argument_start;
                if *rest == b'\'' {
                    argument_start = rest.add(1);
                    rest = argument_start;
                    while *rest != 0 && *rest != b'\'' {
                        rest = rest.add(1);
                    }
                    if *rest == 0 {
                        command_error(7, key_start, h);
                        error = true;
                        break;
                    }
                } else {
                    argument_start = rest;
                    rest = skip_to_white(rest);
                }
                if rest == argument_start {
                    command_error(8, key_start, h);
                    error = true;
                    break;
                }
                let argument_length = rest.offset_from(argument_start) as usize;
                if argument_length > 511 {
                    command_error(5, ptr::null(), h);
                    error = true;
                    break;
                }
                ptr::copy_nonoverlapping(argument_start, argument.as_mut_ptr(), argument_length);
                argument[argument_length] = 0;
                if *rest == b'\'' {
                    rest = rest.add(1);
                }
                let arg = argument.as_ptr();
                match key_bytes {
                    b"TERM" | b"CTERM" | b"GUI" => {
                        let mut attr = 0;
                        let mut offset = 0;
                        while argument[offset] != 0 {
                            let mut matched = false;
                            for i in (0..h.attribute_count()).rev() {
                                let name = *h.attribute_names().add(i);
                                let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
                                if h.compare_n(arg.add(offset), name, length) == 0 {
                                    let flag = *h.attribute_flags().add(i);
                                    if flag & 0x38 != 0 {
                                        attr &= !0x38;
                                    }
                                    attr |= flag;
                                    offset += length;
                                    matched = true;
                                    break;
                                }
                            }
                            if !matched {
                                command_error(9, arg, h);
                                error = true;
                                break;
                            }
                            if argument[offset] == b',' {
                                offset += 1;
                            }
                        }
                        if error {
                            break;
                        }
                        let g = group(h, index);
                        if key[0] == b'C' {
                            if !init || (*g).set & 2 == 0 {
                                if !init {
                                    (*g).set |= 2;
                                }
                                (*g).cterm = attr;
                                (*g).cterm_bold = false;
                            }
                        } else if key[0] == b'G' && (!init || (*g).set & 4 == 0) {
                            if !init {
                                (*g).set |= 4;
                            }
                            (*g).gui = attr;
                        }
                    }
                    b"FONT" | b"START" | b"STOP" => {}
                    b"CTERMFG" | b"CTERMBG" => {
                        let g = group(h, index);
                        if !init || (*g).set & 2 == 0 {
                            if !init {
                                (*g).set |= 2;
                            }
                            let foreground = key[5] == b'F';
                            if foreground && (*g).cterm_bold {
                                (*g).cterm &= !2;
                                (*g).cterm_bold = false;
                            }
                            let color;
                            if argument[0].is_ascii_digit() {
                                color = h.parse_integer(arg);
                            } else if retired::strcasecmp(arg, c"fg".as_ptr().cast()) == 0 {
                                if *h.normal_cterm_fg() != 0 {
                                    color = *h.normal_cterm_fg() - 1;
                                } else {
                                    command_error(10, ptr::null(), h);
                                    error = true;
                                    break;
                                }
                            } else if retired::strcasecmp(arg, c"bg".as_ptr().cast()) == 0 {
                                if *h.normal_cterm_bg() > 0 {
                                    color = *h.normal_cterm_bg() - 1;
                                } else {
                                    command_error(11, ptr::null(), h);
                                    error = true;
                                    break;
                                }
                            } else {
                                let first = argument[0].to_ascii_uppercase();
                                let mut found = None;
                                for i in (0..h.color_names_count()).rev() {
                                    let name = *h.color_names().add(i);
                                    if first == *name
                                        && retired::strcasecmp(arg.add(1), name.add(1)) == 0
                                    {
                                        found = Some(i);
                                        break;
                                    }
                                }
                                let Some(i) = found else {
                                    command_error(12, key_start, h);
                                    error = true;
                                    break;
                                };
                                let mut bold = -1;
                                color = reovim_lookup_color(i as i32, foreground, &mut bold, h);
                                let g = group(h, index);
                                if bold == 1 {
                                    (*g).cterm |= 2;
                                    (*g).cterm_bold = true;
                                } else if bold == 0 {
                                    (*g).cterm &= !2;
                                }
                            }
                            if foreground {
                                (*group(h, index)).cterm_fg = color.wrapping_add(1);
                                if normal {
                                    *h.normal_cterm_fg() = color.wrapping_add(1);
                                }
                            } else {
                                (*group(h, index)).cterm_bg = color.wrapping_add(1);
                                if normal {
                                    *h.normal_cterm_bg() = color.wrapping_add(1);
                                    if !crate::ui::reovim_ui_rgb_attached((*h.messages()).ui())
                                        && color >= 0
                                    {
                                        let dark = if *h.terminal_colors() < 16 {
                                            Some(color == 0 || color == 4)
                                        } else if color < 16 {
                                            Some(color < 7 || color == 8)
                                        } else {
                                            None
                                        };
                                        if let Some(dark) = dark
                                            && dark != (**h.background() == b'd')
                                            && !crate::options::lifecycle::reovim_option_was_set(
                                                h.background_index(),
                                            )
                                        {
                                            set_background(dark, h);
                                            crate::options::lifecycle::reovim_reset_option_was_set(
                                                h.background_index(),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                    b"GUIFG" | b"GUIBG" | b"GUISP" => {
                        let g = group(h, index);
                        let (color, color_index) = match key_bytes {
                            b"GUIFG" => (
                                ptr::addr_of_mut!((*g).rgb_fg),
                                ptr::addr_of_mut!((*g).rgb_fg_index),
                            ),
                            b"GUIBG" => (
                                ptr::addr_of_mut!((*g).rgb_bg),
                                ptr::addr_of_mut!((*g).rgb_bg_index),
                            ),
                            _ => (
                                ptr::addr_of_mut!((*g).rgb_sp),
                                ptr::addr_of_mut!((*g).rgb_sp_index),
                            ),
                        };
                        did_change = reovim_set_gui_color(index, init, arg, color, color_index, h);
                        if normal {
                            let g = group(h, index);
                            match key_bytes {
                                b"GUIFG" => *h.normal_fg_mut() = (*g).rgb_fg,
                                b"GUIBG" => *h.normal_bg_mut() = (*g).rgb_bg,
                                _ => *h.normal_sp() = (*g).rgb_sp,
                            }
                        }
                    }
                    b"BLEND" => {
                        (*group(h, index)).blend = if &argument[..argument_length] != b"NONE" {
                            h.parse_long(arg) as i32
                        } else {
                            -1
                        };
                    }
                    _ => {
                        command_error(13, key_start, h);
                        error = true;
                        break;
                    }
                }
                let g = group(h, index);
                (*g).cleared = false;
                if !init || (*g).set & 8 == 0 {
                    (*g).link = 0;
                }
                rest = skip_white(rest);
            }
        }
        let mut changed_highlight = false;
        if !error && normal {
            reovim_highlight_attr_set_all(h);
            if !crate::ui::reovim_ui_has(5, (*h.messages()).ui()) && *h.starting() == 0 {
                crate::ui::reovim_ui_refresh((*h.messages()).ui());
            } else {
                crate::ui::reovim_ui_default_colors_set((*h.messages()).ui());
            }
            changed_highlight = true;
            crate::screen::reovim_redraw_all_later(40, (*h.messages()).screen());
        } else {
            set_attr(h, index);
        }
        update_script(h, ptr::addr_of_mut!((*group(h, index)).script_context));
        let after = core::slice::from_raw_parts(group(h, index).cast::<u8>(), before.len());
        if (did_change || after != before) && !changed_highlight {
            if !*h.updating_screen() {
                crate::screen::reovim_redraw_all_later(40, (*h.messages()).screen());
            }
            *h.need_changed() = true;
        }
    }
}
/// # Safety
/// Command is a terminated native highlight command; callbacks follow native reentrancy rules.
pub unsafe extern "C" fn reovim_do_highlight(
    line: *const u8,
    force: bool,
    init: bool,
    host: *const GroupHost,
) {
    unsafe {
        highlight_command(&*host, line, force, init);
    }
}
// Support initializer is deliberately excluded from the original-function count.
/// # Safety
/// Host references writable native normal-color state.
pub unsafe extern "C" fn reovim_restore_cterm_colors(host: *const GroupHost) {
    unsafe {
        restore_terminal_colors(&*host);
    }
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_group(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<Group>(),
        core::mem::align_of::<Group>(),
        core::mem::offset_of!(Group, name),
        core::mem::offset_of!(Group, uppercase_name),
        core::mem::offset_of!(Group, cleared),
        core::mem::offset_of!(Group, attr),
        core::mem::offset_of!(Group, link),
        core::mem::offset_of!(Group, default_link),
        core::mem::offset_of!(Group, set),
        core::mem::offset_of!(Group, default_context),
        core::mem::offset_of!(Group, script_context),
        core::mem::offset_of!(Group, cterm),
        core::mem::offset_of!(Group, cterm_fg),
        core::mem::offset_of!(Group, cterm_bg),
        core::mem::offset_of!(Group, cterm_bold),
        core::mem::offset_of!(Group, gui),
        core::mem::offset_of!(Group, rgb_fg),
        core::mem::offset_of!(Group, rgb_bg),
        core::mem::offset_of!(Group, rgb_sp),
        core::mem::offset_of!(Group, rgb_fg_index),
        core::mem::offset_of!(Group, rgb_bg_index),
        core::mem::offset_of!(Group, rgb_sp_index),
        core::mem::offset_of!(Group, blend),
        core::mem::offset_of!(Group, parent),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

impl GroupHost {
    #[inline]
    pub(crate) unsafe fn cursor_uses_group(&self, a0: i32) -> bool {
        unsafe {
            crate::cursor::shape::reovim_cursor_mode_uses_syn_id(
                a0,
                (*(*self.messages()).ui()).shape(),
            )
        }
    }
}

pub(crate) unsafe fn init_highlight(both: bool, reset: bool) {
    unsafe { reovim_init_highlight(both, reset, crate::host_tables::highlight_group()) }
}

pub(crate) unsafe fn name_to_color(name: *const u8, index: *mut i32) -> i32 {
    unsafe { reovim_name_to_color(name, index, crate::host_tables::highlight_group()) }
}
