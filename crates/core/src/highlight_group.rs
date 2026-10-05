//! Highlight groups borrow native arrays, maps and namespace callbacks.
use crate::garray::{self, ArrayHost, GArray};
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
#[repr(C)]
pub struct GroupHost {
    pub array: *const ArrayHost,
    pub groups: *mut GArray,
    pub normal_fg: *const i32,
    pub normal_bg: *const i32,
    pub color_names: *const *const u8,
    pub color_names_count: usize,
    pub colors: *const ColorName,
    pub colors_count: usize,
    pub include_none: *const i32,
    pub include_default: *const i32,
    pub include_link: *const i32,
    pub lookup_name: unsafe extern "C" fn(*const u8) -> i32,
    pub put_name: unsafe extern "C" fn(*const u8, i32),
    pub duplicate: unsafe extern "C" fn(*const u8, usize) -> *mut u8,
    pub printable: unsafe extern "C" fn(i32) -> bool,
    pub error: unsafe extern "C" fn(i32),
    pub namespace: unsafe extern "C" fn(*mut i32, i32, bool, i32) -> i32,
    pub set_attr: unsafe extern "C" fn(i32),
    pub compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub lookup_color: unsafe extern "C" fn(i32, bool, *mut i32) -> i32,
    pub format_hex: unsafe extern "C" fn(*mut u8, i32),
    pub terminal_colors: *const i32,
    pub numbers_8: *const i32,
    pub numbers_16: *const i32,
    pub numbers_88: *const i32,
    pub numbers_256: *const i32,
    pub color_scratch: *mut u8,
    pub rgb_attached: unsafe extern "C" fn() -> bool,
    pub format_number: unsafe extern "C" fn(*mut u8, i32),
    pub syntax_attr: unsafe extern "C" fn(i32, i32, crate::highlight::HlAttrs) -> i32,
    pub cursor_uses_group: unsafe extern "C" fn(i32) -> bool,
    pub mode_info: unsafe extern "C" fn(),
    pub highlight_attrs: *const i32,
    pub id_attr: unsafe extern "C" fn(i32) -> i32,
    pub dict_fields: [usize; 8],
    pub dict_masks: [u64; 4],
    pub dict_keys: usize,
    pub script_context: *const ScriptContext,
    pub script_line: usize,
    pub source_line: unsafe extern "C" fn() -> i32,
    pub lua_context: unsafe extern "C" fn(*mut ScriptContext),
    pub normal_fg_mut: *mut i32,
    pub normal_bg_mut: *mut i32,
    pub normal_sp: *mut i32,
    pub normal_cterm_fg: *mut i32,
    pub normal_cterm_bg: *mut i32,
    pub updating_screen: *const bool,
    pub need_changed: *mut bool,
    pub default_colors: unsafe extern "C" fn(),
    pub redraw_all: unsafe extern "C" fn(i32),
    pub windows: *const crate::value::window::WindowHost,
    pub buffer_name: usize,
    pub had_both: *mut bool,
    pub loading_colors: *mut bool,
    pub background: *const *mut u8,
    pub initial_both: *const *const u8,
    pub initial_light: *const *const u8,
    pub initial_dark: *const *const u8,
    pub variable_value: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub malloc: unsafe extern "C" fn(usize) -> *mut c_void,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub highlight_command: unsafe extern "C" fn(*const u8, bool, bool),
    pub commandline_highlight: unsafe extern "C" fn(bool, bool),
    pub colors_autocmd: unsafe extern "C" fn(bool, *mut u8, *mut u8, *mut c_void) -> bool,
    pub source_colors: unsafe extern "C" fn(*mut u8) -> i32,
    pub builtin_names: *const *const u8,
    pub previous_attributes: *mut i32,
    pub user_attributes: *mut i32,
    pub inactive_attributes: *mut i32,
    pub builtin_count: i32,
    pub status_group: i32,
    pub inactive_status_group: i32,
    pub inactive_group: i32,
    pub message_group: i32,
    pub clear_commandline: *mut bool,
    pub message_blending: *mut bool,
    pub ui_attribute: unsafe extern "C" fn(i32, i32, i32, bool) -> i32,
    pub attribute_entry: unsafe extern "C" fn(i32) -> crate::highlight::HlAttrs,
    pub group_event: unsafe extern "C" fn(crate::decoration::ApiString, i32),
    pub providers: *const crate::decoration::ProviderHost,
    pub completion_context: usize,
    pub completion_pattern: usize,
    pub expand_highlight: i32,
    pub expand_nothing: i32,
    pub list_two: unsafe extern "C" fn(i32, i32),
    pub display_highlight: i32,
    pub interrupted: *const bool,
    pub verbose: *const i64,
    pub message_column: *mut i32,
    pub message_silent: *const i32,
    pub columns: *const i32,
    pub attribute_flags: *const i32,
    pub attribute_names: *const *const u8,
    pub message_filtered: unsafe extern "C" fn(*const u8) -> bool,
    pub messages_attached: unsafe extern "C" fn() -> bool,
    pub message_character: unsafe extern "C" fn(i32),
    pub message_advance: unsafe extern "C" fn(i32),
    pub message_put: unsafe extern "C" fn(*const u8, i32, bool),
    pub message_translate: unsafe extern "C" fn(*const u8, i32, bool) -> i32,
    pub string_width: unsafe extern "C" fn(*const u8) -> i32,
    pub last_set_message: unsafe extern "C" fn(ScriptContext),
    pub get_fields: [usize; 4],
    pub get_keys: usize,
    pub get_masks: [u64; 4],
    pub active_namespace: usize,
    pub attribute_dict_size: usize,
    pub make_dict: unsafe extern "C" fn(*mut crate::ui::Arena, usize) -> crate::decoration::ApiDict,
    pub attributes_to_dict: unsafe extern "C" fn(
        *mut crate::decoration::ApiDict,
        *mut crate::decoration::ApiDict,
        crate::highlight::HlAttrs,
        bool,
        bool,
    ),
    pub id_error: unsafe extern "C" fn(*mut crate::decoration::ApiError),
    pub message_kind: unsafe extern "C" fn(*const u8),
    pub command_error: unsafe extern "C" fn(i32, *const u8),
    pub sourcing_named: unsafe extern "C" fn() -> bool,
    pub script_id: usize,
    pub attribute_count: usize,
    pub unset_colors_name: unsafe extern "C" fn(),
    pub compare_n: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    pub parse_integer: unsafe extern "C" fn(*const u8) -> i32,
    pub parse_long: unsafe extern "C" fn(*const u8) -> core::ffi::c_long,
    pub background_was_set: unsafe extern "C" fn() -> bool,
    pub set_background: unsafe extern "C" fn(bool),
    pub reset_background: unsafe extern "C" fn(),
    pub linegrid_attached: unsafe extern "C" fn() -> bool,
    pub starting: *const i32,
    pub refresh_ui: unsafe extern "C" fn(),
}
unsafe fn group(h: &GroupHost, index: i32) -> *mut Group {
    unsafe { (*h.groups).data.cast::<Group>().add(index as usize) }
}
unsafe fn lookup(h: &GroupHost, name: *const u8, len: usize) -> i32 {
    unsafe {
        if len == 0 || len > 200 {
            return 0;
        }
        let mut upper = [0u8; 201];
        for (i, c) in upper.iter_mut().take(len).enumerate() {
            *c = (*name.add(i)).to_ascii_uppercase();
        }
        (h.lookup_name)(upper.as_ptr())
    }
}
/// # Safety
/// Name has len readable bytes, host points to the native highlight map.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_syn_name2id_len(
    name: *const u8,
    len: usize,
    host: *const GroupHost,
) -> i32 {
    unsafe { lookup(&*host, name, len) }
}
/// # Safety
/// Index names a live native highlight group.
#[unsafe(no_mangle)]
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
            if !(h.printable)(c as i32) {
                (h.error)(0);
                return 0;
            } else if !c.is_ascii_alphanumeric() && !matches!(c, b'_' | b'.' | b'@' | b'-') {
                (h.error)(1);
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
        if (*h.groups).data.is_null() {
            (*h.groups).itemsize = mem::size_of::<Group>() as i32;
            garray::reovim_ga_set_growsize(h.array, h.groups, 10);
            garray::grow(h.array, h.groups, 300);
        }
        if (*h.groups).len >= 20000 {
            (h.error)(2);
            return 0;
        }
        garray::grow(h.array, h.groups, 1);
        let g = group(h, (*h.groups).len);
        (*h.groups).len += 1;
        ptr::write_bytes(g, 0, 1);
        (*g).name = (h.duplicate)(name, len);
        (*g).rgb_fg = -1;
        (*g).rgb_bg = -1;
        (*g).rgb_sp = -1;
        (*g).rgb_fg_index = -1;
        (*g).rgb_bg_index = -1;
        (*g).rgb_sp_index = -1;
        (*g).blend = -1;
        (*g).uppercase_name = (h.duplicate)(name, len);
        (*g).parent = parent;
        (*g).cleared = true;
        let mut cursor = (*g).uppercase_name;
        while *cursor != 0 {
            *cursor = (*cursor).to_ascii_uppercase();
            cursor = cursor.add(1);
        }
        let id = (*h.groups).len;
        (h.put_name)((*g).uppercase_name, id);
        id
    }
}
/// # Safety
/// Name has len readable bytes and host points to native highlight storage.
#[unsafe(no_mangle)]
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
            (h.error)(3);
            return 0;
        }
        let id = lookup(h, name, len);
        if id == 0 { add_group(h, name, len) } else { id }
    }
}
/// # Safety
/// Name has len readable bytes and host points to native highlight storage.
#[unsafe(no_mangle)]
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
        if current > (*h.groups).len || current < 1 {
            *id = 0;
            return false;
        }
        for _ in 0..100 {
            let g = group(h, current - 1);
            let check = (h.namespace)(namespace, current, true, (*g).set);
            if check == 0 {
                *id = current;
                return true;
            } else if check > 0 {
                used = true;
                current = check;
                continue;
            }
            if (*g).link > 0 && (*g).link <= (*h.groups).len {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_syn_ns_get_final_id(
    namespace: *mut i32,
    id: *mut i32,
    host: *const GroupHost,
) -> bool {
    unsafe { final_id(&*host, namespace, id) }
}
/// # Safety
/// ID resolves to a native group; optional and host reference live editor storage.
#[unsafe(no_mangle)]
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
        let attr = (h.namespace)(&mut namespace, id, false, (*g).set);
        if attr >= 0 || (*optional && namespace > 0) {
            attr
        } else {
            (*g).attr
        }
    }
}
/// # Safety
/// Host references mutable native groups and normal colors.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_highlight_attr_set_all(host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let mut index = 0;
        while index < (*h.groups).len {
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
                    *target = *h.normal_fg;
                } else if *source == -4 {
                    *target = *h.normal_bg;
                }
            }
            (h.set_attr)(index);
            index += 1;
        }
    }
}
/// # Safety
/// Name is NUL-terminated; host references native color names and terminal lookup.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_name_to_ctermcolor(name: *const u8, host: *const GroupHost) -> i32 {
    unsafe {
        let h = &*host;
        let first = (*name).to_ascii_uppercase();
        for i in (0..h.color_names_count).rev() {
            let color = *h.color_names.add(i);
            if first == *color && (h.compare)(name.add(1), color.add(1)) == 0 {
                let mut bold = -1;
                return (h.lookup_color)(i as i32, false, &mut bold);
            }
        }
        -1
    }
}
/// # Safety
/// Name is NUL-terminated, index is writable and host references native colors.
#[unsafe(no_mangle)]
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
        if (h.compare)(name, c"bg".as_ptr().cast()) == 0
            || (h.compare)(name, c"background".as_ptr().cast()) == 0
        {
            *index = -4;
            return *h.normal_bg;
        }
        if (h.compare)(name, c"fg".as_ptr().cast()) == 0
            || (h.compare)(name, c"foreground".as_ptr().cast()) == 0
        {
            *index = -3;
            return *h.normal_fg;
        }
        let mut low = 0;
        let mut high = h.colors_count - 1;
        while low < high {
            let mid = (low + high) / 2;
            let color = h.colors.add(mid);
            let cmp = (h.compare)(name, (*color).name);
            if cmp < 0 {
                high = mid;
            } else if cmp > 0 {
                low = mid + 1;
            } else {
                *index = mid as i32;
                return (*color).color;
            }
        }
        *index = -1;
        -1
    }
}
/// # Safety
/// Hex buffer has eight writable bytes; nonnegative index names a native color.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_coloridx_to_name(
    index: i32,
    value: i32,
    hex: *mut u8,
    host: *const GroupHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if index >= 0 {
            return (*h.colors.add(index as usize)).name;
        }
        match index {
            -1 => ptr::null(),
            -3 => c"fg".as_ptr().cast(),
            -4 => c"bg".as_ptr().cast(),
            -2 => {
                (h.format_hex)(hex, value);
                hex
            }
            _ => std::process::abort(),
        }
    }
}
/// # Safety
/// Host points to native completion state and the native highlight group array.
#[unsafe(no_mangle)]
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
        let count = (*h.groups).len;
        if skip_cleared && index < count && (*group(h, index)).cleared {
            return c"".as_ptr().cast();
        }
        if index == count && *h.include_none != 0 {
            return c"none".as_ptr().cast();
        } else if index == count + *h.include_none && *h.include_default != 0 {
            return c"default".as_ptr().cast();
        } else if index == count + *h.include_none + *h.include_default && *h.include_link != 0 {
            return c"link".as_ptr().cast();
        } else if index == count + *h.include_none + *h.include_default + 1 && *h.include_link != 0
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_lookup_color(
    index: i32,
    foreground: bool,
    bold: *mut i32,
    host: *const GroupHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let index = index as usize;
        let mut color = *h.numbers_16.add(index);
        if color < 0 {
            return -1;
        }
        match *h.terminal_colors {
            8 => {
                color = *h.numbers_8.add(index);
                if foreground {
                    *bold = i32::from(color & 8 != 0);
                }
                color &= 7;
            }
            16 => color = *h.numbers_8.add(index),
            88 => color = *h.numbers_88.add(index),
            colors if colors >= 256 => color = *h.numbers_256.add(index),
            _ => (),
        }
        color
    }
}
/// # Safety
/// Index names a live native group; color/index are writable native slots.
#[unsafe(no_mangle)]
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
        (*g).attr = (h.syntax_attr)(0, index + 1, attrs);
        if (h.cursor_uses_group)(index + 1) {
            (h.mode_info)();
        }
    }
}
/// # Safety
/// Index names a live native highlight group.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_hl_attr(index: i32, host: *const GroupHost) {
    unsafe {
        set_attr(&*host, index);
    }
}
/// # Safety
/// Host points to native highlight groups.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_highlight_has_attr(
    id: i32,
    flag: i32,
    mode: i32,
    host: *const GroupHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if id <= 0 || id > (*h.groups).len {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_highlight_color(
    id: i32,
    what: *const u8,
    mode: i32,
    host: *const GroupHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        if id <= 0 || id > (*h.groups).len {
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
            if *what.add(2) == b'#' && (h.rgb_attached)() {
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
                (h.format_hex)(h.color_scratch, color);
                return h.color_scratch;
            }
            let (index, value) = if fg {
                ((*g).rgb_fg_index, (*g).rgb_fg)
            } else if special {
                ((*g).rgb_sp_index, (*g).rgb_sp)
            } else {
                ((*g).rgb_bg_index, (*g).rgb_bg)
            };
            return reovim_coloridx_to_name(index, value, h.color_scratch, host);
        }
        if font || special {
            return ptr::null();
        }
        if mode == b'c' as i32 {
            let color = (if fg { (*g).cterm_fg } else { (*g).cterm_bg }) - 1;
            if color < 0 {
                return ptr::null();
            }
            (h.format_number)(h.color_scratch, color);
            return h.color_scratch;
        }
        ptr::null()
    }
}
/// # Safety
/// Native array has room for the temporary groups and table output entry.
#[unsafe(no_mangle)]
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
            (*destination).cterm = *h.highlight_attrs.add(hlf as usize);
            (*destination).gui = *h.highlight_attrs.add(hlf as usize);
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
        (*h.groups).len = count + index + 1;
        set_attr(h, count + index);
        *table.add(index as usize) = (h.id_attr)(count + index + 1);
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
        *context = *h.script_context;
        let line = context.cast::<u8>().add(h.script_line).cast::<i32>();
        *line = (*line).wrapping_add((h.source_line)());
        (h.lua_context)(context);
    }
}
/// # Safety
/// Index refers to a live native highlight group.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hl_has_settings(
    index: i32,
    check_link: bool,
    host: *const GroupHost,
) -> bool {
    unsafe { has_settings(&*host, index, check_link) }
}
/// # Safety
/// Dict follows the native highlight keyset layout; group and callbacks remain live.
#[unsafe(no_mangle)]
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
        if default && has_settings(h, index, true) && !*dict.add(h.dict_fields[0]).cast::<bool>() {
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
        let keys = *dict.add(h.dict_keys).cast::<u64>();
        let update = keys & h.dict_masks[0] != 0 && *dict.add(h.dict_fields[1]).cast::<bool>();
        (*g).gui = attrs.rgb_ae_attr & !0x2000;
        (*g).rgb_fg = attrs.rgb_fg_color;
        (*g).rgb_bg = attrs.rgb_bg_color;
        (*g).rgb_sp = attrs.rgb_sp_color;
        for (j, destination, value) in [
            (0, ptr::addr_of_mut!((*g).rgb_fg_index), (*g).rgb_fg),
            (1, ptr::addr_of_mut!((*g).rgb_bg_index), (*g).rgb_bg),
            (2, ptr::addr_of_mut!((*g).rgb_sp_index), (*g).rgb_sp),
        ] {
            let offset = h.dict_fields[if keys & h.dict_masks[j + 1] != 0 {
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
        (*g).attr = (h.syntax_attr)(0, id, attrs);
        if core::ffi::CStr::from_ptr((*g).uppercase_name.cast()).to_bytes() == b"NORMAL" {
            *h.normal_cterm_fg = (*g).cterm_fg;
            *h.normal_cterm_bg = (*g).cterm_bg;
            let changed = *h.normal_bg_mut != (*g).rgb_bg
                || *h.normal_fg_mut != (*g).rgb_fg
                || *h.normal_sp != (*g).rgb_sp;
            *h.normal_fg_mut = (*g).rgb_fg;
            *h.normal_bg_mut = (*g).rgb_bg;
            *h.normal_sp = (*g).rgb_sp;
            if changed {
                reovim_highlight_attr_set_all(h);
            }
            (h.default_colors)();
        } else if (h.cursor_uses_group)(id) {
            (h.mode_info)();
        }
        if !*h.updating_screen {
            (h.redraw_all)(40);
        }
        *h.need_changed = true;
    }
}

unsafe fn load_colors(h: &GroupHost, name: *mut u8) -> i32 {
    unsafe {
        if *h.loading_colors {
            return 1;
        }
        *h.loading_colors = true;
        let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
        let pattern = (h.malloc)(length + 12).cast::<u8>();
        let w = &*h.windows;
        let buffer = *w.current_buf;
        let file = *buffer.cast::<u8>().add(h.buffer_name).cast::<*mut u8>();
        (h.colors_autocmd)(true, name, file, buffer);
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
        let result = (h.source_colors)(pattern);
        (h.free)(pattern.cast());
        if result == 1 {
            let buffer = *w.current_buf;
            let file = *buffer.cast::<u8>().add(h.buffer_name).cast::<*mut u8>();
            (h.colors_autocmd)(false, name, file, buffer);
        }
        *h.loading_colors = false;
        result
    }
}
/// # Safety
/// Colorscheme name remains a valid native string across synchronous callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_load_colors(name: *mut u8, host: *const GroupHost) -> i32 {
    unsafe { load_colors(&*host, name) }
}
/// # Safety
/// Host owns live highlight state, initialization tables and synchronous callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_init_highlight(both: bool, reset: bool, host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let name = (h.variable_value)(c"g:colors_name".as_ptr().cast());
        if !name.is_null() {
            let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
            let copy = (h.malloc)(length + 1).cast::<u8>();
            ptr::copy_nonoverlapping(name, copy, length + 1);
            let result = load_colors(h, copy);
            (h.free)(copy.cast());
            if result != 0 {
                return;
            }
        }
        if both {
            *h.had_both = true;
            let mut i = 0;
            while !(*h.initial_both.add(i)).is_null() {
                (h.highlight_command)(*h.initial_both.add(i), reset, true);
                i += 1;
            }
        } else if !*h.had_both {
            return;
        }
        let initial = if **h.background == b'l' {
            h.initial_light
        } else {
            h.initial_dark
        };
        let mut i = 0;
        while !(*initial.add(i)).is_null() {
            (h.highlight_command)(*initial.add(i), reset, true);
            i += 1;
        }
        (h.commandline_highlight)(false, false);
    }
}

/// # Safety
/// Host references live built-in group tables, UI attributes and provider caches.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_highlight_changed(host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let mut status = -1;
        let mut inactive_status = 0;
        *h.need_changed = false;
        let attributes = h.highlight_attrs.cast_mut();
        *attributes = 0;
        for builtin in 1..h.builtin_count {
            let name = *h.builtin_names.add(builtin as usize);
            let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
            let id = check_group(h, name, length);
            if id == 0 {
                std::process::abort();
            }
            let mut namespace = -1;
            let mut final_id = id;
            reovim_syn_ns_get_final_id(&mut namespace, &mut final_id, h);
            if builtin == h.inactive_status_group {
                inactive_status = final_id;
            } else if builtin == h.status_group {
                status = final_id;
            }
            *attributes.add(builtin as usize) =
                (h.ui_attribute)(namespace, builtin, final_id, builtin == h.inactive_group);
            if *attributes.add(builtin as usize) != *h.previous_attributes.add(builtin as usize) {
                if builtin == h.message_group {
                    *h.clear_commandline = true;
                    *h.message_blending =
                        (h.attribute_entry)(*attributes.add(builtin as usize)).hl_blend > -1;
                }
                (h.group_event)(
                    crate::decoration::ApiString {
                        data: name.cast_mut(),
                        size: length,
                    },
                    *attributes.add(builtin as usize),
                );
                *h.previous_attributes.add(builtin as usize) = *attributes.add(builtin as usize);
            }
        }
        garray::grow(h.array, h.groups, 10);
        let count = (*h.groups).len;
        if status == -1 {
            ptr::write_bytes(group(h, count + 9), 0, 1);
            status = count + 10;
        }
        for i in 0..9 {
            let name = [b'U', b's', b'e', b'r', b'1' + i as u8, 0];
            let id = lookup(h, name.as_ptr(), 5);
            if id == 0 {
                *h.user_attributes.add(i) = 0;
                *h.inactive_attributes.add(i) = 0;
            } else {
                let mut optional = false;
                *h.user_attributes.add(i) = reovim_syn_ns_id2attr(-1, id, &mut optional, h);
                reovim_combine_stl_hlt(
                    id,
                    status,
                    inactive_status,
                    count,
                    i as i32,
                    h.inactive_status_group,
                    h.inactive_attributes,
                    h,
                );
            }
        }
        (*h.groups).len = count;
        crate::decoration::reovim_decor_provider_invalidate_hl(h.providers);
    }
}
unsafe fn list_highlight(h: &GroupHost) {
    unsafe {
        for i in (0..10).rev() {
            (h.list_two)(i, h.display_highlight);
        }
        for _ in 0..40 {
            (h.list_two)(99, 0);
        }
    }
}
/// # Safety
/// Host references native message services and highlight state.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_context_in_highlight_cmd(
    completion: *mut u8,
    arg: *const u8,
    host: *const GroupHost,
) {
    unsafe {
        let h = &*host;
        let context = completion.add(h.completion_context).cast::<i32>();
        let pattern = completion.add(h.completion_pattern).cast::<*const u8>();
        *context = h.expand_highlight;
        *pattern = arg;
        *h.include_link.cast_mut() = 2;
        *h.include_default.cast_mut() = 1;
        if *arg == 0 {
            return;
        }
        let mut arg = arg;
        let mut p = skip_to_white(arg);
        if *p == 0 {
            return;
        }
        *h.include_default.cast_mut() = 0;
        if is_prefix(b"default", arg, p) {
            arg = skip_white(p);
            *pattern = arg;
            p = skip_to_white(arg);
        }
        if *p == 0 {
            return;
        }
        *h.include_link.cast_mut() = 0;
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
            *context = h.expand_nothing;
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
            if !(h.messages_attached)() || *h.message_column > 0 {
                (h.message_character)(10);
            }
            if *h.interrupted {
                return true;
            }
            name_col = (h.message_translate)((*group(h, id - 1)).name, 0, false);
            *h.message_column = name_col;
            endcol = 15;
        } else if ((h.messages_attached)() || *h.message_silent != 0) && !force_newline {
            (h.message_character)(32);
            adjust = false;
        } else if *h.message_column + output_length + 1 >= *h.columns || force_newline {
            (h.message_character)(10);
            if *h.interrupted {
                return true;
            }
        } else if *h.message_column >= endcol {
            newline = false;
        }
        if adjust {
            if *h.message_column >= endcol {
                endcol = *h.message_column + 1;
            }
            (h.message_advance)(endcol);
        }
        if !did_header {
            if endcol == *h.columns - 1 && endcol <= name_col {
                (h.message_character)(32);
            }
            (h.message_put)(c"xxx".as_ptr().cast(), id, false);
            (h.message_character)(32);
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
        if *h.interrupted {
            return false;
        }
        if (kind == 2 && text.is_null()) || (kind != 2 && integer == 0) {
            return did_header;
        }
        let mut buffer = [0u8; 100];
        let mut value = buffer.as_ptr();
        if kind == 3 {
            (h.format_number)(buffer.as_mut_ptr(), integer.wrapping_sub(1));
        } else if kind == 2 {
            value = text;
        } else {
            let mut i = 0;
            while *h.attribute_flags.add(i) != 0 {
                let flag = *h.attribute_flags.add(i);
                if ((flag & 0x38) != 0 && (integer & 0x38) == flag)
                    || ((flag & 0x38) == 0 && (integer & flag) != 0)
                {
                    if buffer[0] != 0 {
                        append_listing(&mut buffer, b",");
                    }
                    append_listing(
                        &mut buffer,
                        core::ffi::CStr::from_ptr((*h.attribute_names.add(i)).cast()).to_bytes(),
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
            (h.string_width)(value) + name_length + 1,
            id,
            false,
        );
        if !*h.interrupted {
            if *name != 0 {
                (h.message_put)(name, h.display_highlight, false);
                (h.message_put)(c"=".as_ptr().cast(), h.display_highlight, false);
            }
            (h.message_translate)(value, 0, false);
        }
        true
    }
}
/// # Safety
/// ID and strings follow native highlight listing contracts.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_highlight_list_one(id: i32, host: *const GroupHost) {
    unsafe {
        let h = &*host;
        let g = group(h, id - 1);
        if (h.message_filtered)((*g).name) {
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
        if (*g).link != 0 && !*h.interrupted {
            list_header(h, did_header, 0, id, true);
            did_header = true;
            (h.message_put)(c"links to".as_ptr().cast(), h.display_highlight, false);
            (h.message_character)(32);
            let link = (*group(h, id - 1)).link;
            (h.message_translate)((*group(h, link - 1)).name, 0, false);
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
        if *h.verbose > 0 {
            (h.last_set_message)((*g).script_context);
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
    arena: *mut crate::ui::Arena,
) -> bool {
    unsafe {
        let g = group(h, id - 1);
        let mut ns = namespace;
        let link = if namespace == 0 {
            (*g).link
        } else {
            (h.namespace)(&mut ns, id, true, (*g).set)
        };
        if link == -1 {
            return false;
        }
        if namespace == 0 && (*g).cleared && (*g).set == 0 {
            return false;
        }
        ns = namespace;
        let attr = (h.attribute_entry)(if namespace == 0 {
            (*g).attr
        } else {
            (h.namespace)(&mut ns, id, false, (*g).set)
        });
        *dict = (h.make_dict)(arena, h.attribute_dict_size + 1);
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
            debug_assert!(link <= (*h.groups).len);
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
        let mut cterm = (h.make_dict)(arena, h.attribute_dict_size);
        (h.attributes_to_dict)(dict, ptr::null_mut(), attr, true, true);
        (h.attributes_to_dict)(dict, &mut cterm, attr, false, true);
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
        let w = &*h.windows;
        let mut ns = *(*w.current_win)
            .cast::<u8>()
            .add(h.active_namespace)
            .cast::<i32>();
        final_id(h, &mut ns, &mut id);
        id
    }
}
/// # Safety
/// ID and namespace follow native highlight lookup contracts; arena outlives the result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlgroup2dict(
    dict: *mut crate::decoration::ApiDict,
    namespace: i32,
    id: i32,
    arena: *mut crate::ui::Arena,
    host: *const GroupHost,
) -> bool {
    unsafe { group_dict(&*host, dict, namespace, id, arena) }
}
/// # Safety
/// Options follow the native get_highlight keyset; error and arena are native-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ns_get_hl_defs(
    namespace: i32,
    options: *const u8,
    arena: *mut crate::ui::Arena,
    error: *mut crate::decoration::ApiError,
    host: *const GroupHost,
) -> crate::decoration::ApiDict {
    unsafe {
        let h = &*host;
        let keys = *options.add(h.get_keys).cast::<u64>();
        let link = keys & h.get_masks[0] == 0 || *options.add(h.get_fields[0]).cast::<bool>();
        let mut id = -1;
        if keys & h.get_masks[2] != 0 {
            let create = keys & h.get_masks[1] == 0 || *options.add(h.get_fields[1]).cast::<bool>();
            let name = *options
                .add(h.get_fields[2])
                .cast::<crate::decoration::ApiString>();
            id = if create {
                check_group(h, name.data, name.size)
            } else {
                lookup(h, name.data, name.size)
            };
            if id == 0 && !create {
                return empty_dict();
            }
        } else if keys & h.get_masks[3] != 0 {
            id = *options.add(h.get_fields[3]).cast::<i64>() as i32;
        }
        if id != -1 {
            if id < 1 || id > (*h.groups).len {
                (h.id_error)(error);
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
        let mut result = (h.make_dict)(arena, (*h.groups).len as usize);
        let mut i = 1;
        while i <= (*h.groups).len {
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
        *h.normal_fg_mut = -1;
        *h.normal_bg_mut = -1;
        *h.normal_sp = -1;
        *h.normal_cterm_fg = 0;
        *h.normal_cterm_bg = 0;
    }
}
unsafe fn highlight_command(h: &GroupHost, mut line: *const u8, force: bool, init: bool) {
    unsafe {
        if !init && ends_command(*line) {
            (h.message_kind)(c"list_cmd".as_ptr().cast());
            let mut id = 1;
            while id <= (*h.groups).len && !*h.interrupted {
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
                (h.command_error)(0, line);
            } else {
                (h.message_kind)(c"list_cmd".as_ptr().cast());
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
                (h.command_error)(1, from);
                return;
            }
            if !ends_command(*skip_white(to_end)) {
                (h.command_error)(2, from);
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
                    if !(h.sourcing_named)() && !default {
                        (h.command_error)(3, ptr::null());
                    }
                } else {
                    let old_sid = *ptr::addr_of!((*g).script_context)
                        .cast::<u8>()
                        .add(h.script_id)
                        .cast::<i32>();
                    let current_sid = *h.script_context.cast::<u8>().add(h.script_id).cast::<i32>();
                    if (*g).link != to_id || old_sid != current_sid || (*g).cleared {
                        if !init {
                            (*g).set |= 8;
                        }
                        (*g).link = to_id;
                        update_script(h, ptr::addr_of_mut!((*g).script_context));
                        (*g).cleared = false;
                        (h.redraw_all)(35);
                        *h.need_changed = true;
                    }
                }
            }
            return;
        }
        if clear {
            line = rest;
            if ends_command(*line) {
                (h.unset_colors_name)();
                restore_terminal_colors(h);
                let mut i = 0;
                while i < (*h.groups).len {
                    reovim_highlight_clear(i, h);
                    i += 1;
                }
                reovim_init_highlight(true, true, h);
                reovim_highlight_changed(h);
                (h.redraw_all)(40);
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
                    (h.command_error)(4, key_start);
                    error = true;
                    break;
                }
                while *rest != 0 && !matches!(*rest, b' ' | b'\t' | b'=') {
                    rest = rest.add(1);
                }
                let key_length = rest.offset_from(key_start) as usize;
                if key_length > 63 {
                    (h.command_error)(5, ptr::null());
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
                    (h.command_error)(6, key_start);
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
                        (h.command_error)(7, key_start);
                        error = true;
                        break;
                    }
                } else {
                    argument_start = rest;
                    rest = skip_to_white(rest);
                }
                if rest == argument_start {
                    (h.command_error)(8, key_start);
                    error = true;
                    break;
                }
                let argument_length = rest.offset_from(argument_start) as usize;
                if argument_length > 511 {
                    (h.command_error)(5, ptr::null());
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
                            for i in (0..h.attribute_count).rev() {
                                let name = *h.attribute_names.add(i);
                                let length = core::ffi::CStr::from_ptr(name.cast()).count_bytes();
                                if (h.compare_n)(arg.add(offset), name, length) == 0 {
                                    let flag = *h.attribute_flags.add(i);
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
                                (h.command_error)(9, arg);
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
                                color = (h.parse_integer)(arg);
                            } else if (h.compare)(arg, c"fg".as_ptr().cast()) == 0 {
                                if *h.normal_cterm_fg != 0 {
                                    color = *h.normal_cterm_fg - 1;
                                } else {
                                    (h.command_error)(10, ptr::null());
                                    error = true;
                                    break;
                                }
                            } else if (h.compare)(arg, c"bg".as_ptr().cast()) == 0 {
                                if *h.normal_cterm_bg > 0 {
                                    color = *h.normal_cterm_bg - 1;
                                } else {
                                    (h.command_error)(11, ptr::null());
                                    error = true;
                                    break;
                                }
                            } else {
                                let first = argument[0].to_ascii_uppercase();
                                let mut found = None;
                                for i in (0..h.color_names_count).rev() {
                                    let name = *h.color_names.add(i);
                                    if first == *name && (h.compare)(arg.add(1), name.add(1)) == 0 {
                                        found = Some(i);
                                        break;
                                    }
                                }
                                let Some(i) = found else {
                                    (h.command_error)(12, key_start);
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
                                    *h.normal_cterm_fg = color.wrapping_add(1);
                                }
                            } else {
                                (*group(h, index)).cterm_bg = color.wrapping_add(1);
                                if normal {
                                    *h.normal_cterm_bg = color.wrapping_add(1);
                                    if !(h.rgb_attached)() && color >= 0 {
                                        let dark = if *h.terminal_colors < 16 {
                                            Some(color == 0 || color == 4)
                                        } else if color < 16 {
                                            Some(color < 7 || color == 8)
                                        } else {
                                            None
                                        };
                                        if let Some(dark) = dark
                                            && dark != (**h.background == b'd')
                                            && !(h.background_was_set)()
                                        {
                                            (h.set_background)(dark);
                                            (h.reset_background)();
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
                                b"GUIFG" => *h.normal_fg_mut = (*g).rgb_fg,
                                b"GUIBG" => *h.normal_bg_mut = (*g).rgb_bg,
                                _ => *h.normal_sp = (*g).rgb_sp,
                            }
                        }
                    }
                    b"BLEND" => {
                        (*group(h, index)).blend = if &argument[..argument_length] != b"NONE" {
                            (h.parse_long)(arg) as i32
                        } else {
                            -1
                        };
                    }
                    _ => {
                        (h.command_error)(13, key_start);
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
            if !(h.linegrid_attached)() && *h.starting == 0 {
                (h.refresh_ui)();
            } else {
                (h.default_colors)();
            }
            changed_highlight = true;
            (h.redraw_all)(40);
        } else {
            set_attr(h, index);
        }
        update_script(h, ptr::addr_of_mut!((*group(h, index)).script_context));
        let after = core::slice::from_raw_parts(group(h, index).cast::<u8>(), before.len());
        if (did_change || after != before) && !changed_highlight {
            if !*h.updating_screen {
                (h.redraw_all)(40);
            }
            *h.need_changed = true;
        }
    }
}
/// # Safety
/// Command is a terminated native highlight command; callbacks follow native reentrancy rules.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
pub unsafe extern "C" fn reovim_render_layout_grouphost(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<GroupHost>(),
        core::mem::align_of::<GroupHost>(),
        core::mem::offset_of!(GroupHost, array),
        core::mem::offset_of!(GroupHost, groups),
        core::mem::offset_of!(GroupHost, normal_fg),
        core::mem::offset_of!(GroupHost, normal_bg),
        core::mem::offset_of!(GroupHost, color_names),
        core::mem::offset_of!(GroupHost, color_names_count),
        core::mem::offset_of!(GroupHost, colors),
        core::mem::offset_of!(GroupHost, colors_count),
        core::mem::offset_of!(GroupHost, include_none),
        core::mem::offset_of!(GroupHost, include_default),
        core::mem::offset_of!(GroupHost, include_link),
        core::mem::offset_of!(GroupHost, lookup_name),
        core::mem::offset_of!(GroupHost, put_name),
        core::mem::offset_of!(GroupHost, duplicate),
        core::mem::offset_of!(GroupHost, printable),
        core::mem::offset_of!(GroupHost, error),
        core::mem::offset_of!(GroupHost, namespace),
        core::mem::offset_of!(GroupHost, set_attr),
        core::mem::offset_of!(GroupHost, compare),
        core::mem::offset_of!(GroupHost, lookup_color),
        core::mem::offset_of!(GroupHost, format_hex),
        core::mem::offset_of!(GroupHost, terminal_colors),
        core::mem::offset_of!(GroupHost, numbers_8),
        core::mem::offset_of!(GroupHost, numbers_16),
        core::mem::offset_of!(GroupHost, numbers_88),
        core::mem::offset_of!(GroupHost, numbers_256),
        core::mem::offset_of!(GroupHost, color_scratch),
        core::mem::offset_of!(GroupHost, rgb_attached),
        core::mem::offset_of!(GroupHost, format_number),
        core::mem::offset_of!(GroupHost, syntax_attr),
        core::mem::offset_of!(GroupHost, cursor_uses_group),
        core::mem::offset_of!(GroupHost, mode_info),
        core::mem::offset_of!(GroupHost, highlight_attrs),
        core::mem::offset_of!(GroupHost, id_attr),
        core::mem::offset_of!(GroupHost, dict_fields),
        core::mem::offset_of!(GroupHost, dict_masks),
        core::mem::offset_of!(GroupHost, dict_keys),
        core::mem::offset_of!(GroupHost, script_context),
        core::mem::offset_of!(GroupHost, script_line),
        core::mem::offset_of!(GroupHost, source_line),
        core::mem::offset_of!(GroupHost, lua_context),
        core::mem::offset_of!(GroupHost, normal_fg_mut),
        core::mem::offset_of!(GroupHost, normal_bg_mut),
        core::mem::offset_of!(GroupHost, normal_sp),
        core::mem::offset_of!(GroupHost, normal_cterm_fg),
        core::mem::offset_of!(GroupHost, normal_cterm_bg),
        core::mem::offset_of!(GroupHost, updating_screen),
        core::mem::offset_of!(GroupHost, need_changed),
        core::mem::offset_of!(GroupHost, default_colors),
        core::mem::offset_of!(GroupHost, redraw_all),
        core::mem::offset_of!(GroupHost, windows),
        core::mem::offset_of!(GroupHost, buffer_name),
        core::mem::offset_of!(GroupHost, had_both),
        core::mem::offset_of!(GroupHost, loading_colors),
        core::mem::offset_of!(GroupHost, background),
        core::mem::offset_of!(GroupHost, initial_both),
        core::mem::offset_of!(GroupHost, initial_light),
        core::mem::offset_of!(GroupHost, initial_dark),
        core::mem::offset_of!(GroupHost, variable_value),
        core::mem::offset_of!(GroupHost, malloc),
        core::mem::offset_of!(GroupHost, free),
        core::mem::offset_of!(GroupHost, highlight_command),
        core::mem::offset_of!(GroupHost, commandline_highlight),
        core::mem::offset_of!(GroupHost, colors_autocmd),
        core::mem::offset_of!(GroupHost, source_colors),
        core::mem::offset_of!(GroupHost, builtin_names),
        core::mem::offset_of!(GroupHost, previous_attributes),
        core::mem::offset_of!(GroupHost, user_attributes),
        core::mem::offset_of!(GroupHost, inactive_attributes),
        core::mem::offset_of!(GroupHost, builtin_count),
        core::mem::offset_of!(GroupHost, status_group),
        core::mem::offset_of!(GroupHost, inactive_status_group),
        core::mem::offset_of!(GroupHost, inactive_group),
        core::mem::offset_of!(GroupHost, message_group),
        core::mem::offset_of!(GroupHost, clear_commandline),
        core::mem::offset_of!(GroupHost, message_blending),
        core::mem::offset_of!(GroupHost, ui_attribute),
        core::mem::offset_of!(GroupHost, attribute_entry),
        core::mem::offset_of!(GroupHost, group_event),
        core::mem::offset_of!(GroupHost, providers),
        core::mem::offset_of!(GroupHost, completion_context),
        core::mem::offset_of!(GroupHost, completion_pattern),
        core::mem::offset_of!(GroupHost, expand_highlight),
        core::mem::offset_of!(GroupHost, expand_nothing),
        core::mem::offset_of!(GroupHost, list_two),
        core::mem::offset_of!(GroupHost, display_highlight),
        core::mem::offset_of!(GroupHost, interrupted),
        core::mem::offset_of!(GroupHost, verbose),
        core::mem::offset_of!(GroupHost, message_column),
        core::mem::offset_of!(GroupHost, message_silent),
        core::mem::offset_of!(GroupHost, columns),
        core::mem::offset_of!(GroupHost, attribute_flags),
        core::mem::offset_of!(GroupHost, attribute_names),
        core::mem::offset_of!(GroupHost, message_filtered),
        core::mem::offset_of!(GroupHost, messages_attached),
        core::mem::offset_of!(GroupHost, message_character),
        core::mem::offset_of!(GroupHost, message_advance),
        core::mem::offset_of!(GroupHost, message_put),
        core::mem::offset_of!(GroupHost, message_translate),
        core::mem::offset_of!(GroupHost, string_width),
        core::mem::offset_of!(GroupHost, last_set_message),
        core::mem::offset_of!(GroupHost, get_fields),
        core::mem::offset_of!(GroupHost, get_keys),
        core::mem::offset_of!(GroupHost, get_masks),
        core::mem::offset_of!(GroupHost, active_namespace),
        core::mem::offset_of!(GroupHost, attribute_dict_size),
        core::mem::offset_of!(GroupHost, make_dict),
        core::mem::offset_of!(GroupHost, attributes_to_dict),
        core::mem::offset_of!(GroupHost, id_error),
        core::mem::offset_of!(GroupHost, message_kind),
        core::mem::offset_of!(GroupHost, command_error),
        core::mem::offset_of!(GroupHost, sourcing_named),
        core::mem::offset_of!(GroupHost, script_id),
        core::mem::offset_of!(GroupHost, attribute_count),
        core::mem::offset_of!(GroupHost, unset_colors_name),
        core::mem::offset_of!(GroupHost, compare_n),
        core::mem::offset_of!(GroupHost, parse_integer),
        core::mem::offset_of!(GroupHost, parse_long),
        core::mem::offset_of!(GroupHost, background_was_set),
        core::mem::offset_of!(GroupHost, set_background),
        core::mem::offset_of!(GroupHost, reset_background),
        core::mem::offset_of!(GroupHost, linegrid_attached),
        core::mem::offset_of!(GroupHost, starting),
        core::mem::offset_of!(GroupHost, refresh_ui),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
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
