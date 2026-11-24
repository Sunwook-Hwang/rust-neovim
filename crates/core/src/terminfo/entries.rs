//! Terminal families, optional database capabilities, and the verbose startup report.
use crate::{
    allocation::{Arena, reovim_arena_strdup},
    decoration::ApiString,
    format::output::Builder,
    value::expression::text::{TextHost, reovim_kv_transstr},
};
use core::{
    ffi::{CStr, c_char, c_void},
    ptr,
};

pub(super) const CAPS: usize = 49;
pub(super) const STANDARD: usize = 41;
pub(super) const KEYS: usize = 16;
pub(super) const FKEYS: usize = 63;
pub(super) type Text = *const c_char;

#[repr(C)]
pub(crate) struct Entry {
    pub(crate) bce: bool,
    pub(super) rgb: bool,
    pub(crate) underline: bool,
    pub(crate) max_colors: i32,
    pub(super) lines: i32,
    pub(super) columns: i32,
    pub(super) caps: [Text; CAPS],
    pub(super) keys: [[Text; 2]; KEYS],
    pub(super) fkeys: [Text; FKEYS],
}
#[repr(C)]
pub(super) struct Builtin {
    pub(super) name: Text,
    pub(super) entry: *const Entry,
}
#[repr(C)]
pub(super) struct Database {
    pub(super) open: unsafe extern "C" fn(Text) -> *mut c_void,
    pub(super) destroy: unsafe extern "C" fn(*mut c_void),
    pub(super) get_bool: unsafe extern "C" fn(*const c_void, i32) -> i32,
    pub(super) get_num: unsafe extern "C" fn(*const c_void, i32) -> i32,
    pub(super) get_str: unsafe extern "C" fn(*const c_void, i32) -> Text,
    pub(super) ext_bool_count: unsafe extern "C" fn(*const c_void) -> usize,
    pub(super) ext_bool_name: unsafe extern "C" fn(*const c_void, usize) -> Text,
    pub(super) ext_str_count: unsafe extern "C" fn(*const c_void) -> usize,
    pub(super) ext_str_name: unsafe extern "C" fn(*const c_void, usize) -> Text,
    pub(super) ext_str: unsafe extern "C" fn(*const c_void, usize) -> Text,
    pub(super) bce: i32,
    pub(super) max_colors: i32,
    pub(super) lines: i32,
    pub(super) columns: i32,
    pub(super) no_shift: i32,
    pub(super) caps: [i32; STANDARD],
    pub(super) keys: [[i32; 2]; KEYS],
    pub(super) fkeys: [i32; FKEYS],
    pub(super) ext_names: [Text; CAPS - STANDARD],
}

unsafe extern "C" {
    static reovim_text_host: TextHost;
}

pub(crate) fn family(term: &[u8], name: &[u8]) -> bool {
    matches!(term.strip_prefix(name), Some([] | [b'-' | b'.', ..]))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn terminfo_is_term_family(term: Text, name: Text) -> bool {
    !term.is_null()
        && unsafe {
            family(
                CStr::from_ptr(term).to_bytes(),
                CStr::from_ptr(name).to_bytes(),
            )
        }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn terminfo_is_bsd_console(_term: Text) -> bool {
    #[cfg(any(
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    if !_term.is_null() {
        let term = unsafe { CStr::from_ptr(_term) };
        if matches!(term.to_bytes(), b"vt220" | b"vt100") {
            return true;
        }
        #[cfg(target_os = "freebsd")]
        if term == c"xterm" {
            return unsafe {
                crate::environment::reovim_os_env_exists(c"XTERM_VERSION".as_ptr().cast(), true)
            };
        }
    }
    false
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn terminfo_from_builtin(
    term: Text,
    termname: *mut Text,
) -> *const Entry {
    unsafe {
        let term = if term.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(term).to_bytes()
        };
        let term = match term {
            b"xterm-ghostty" => &b"ghostty"[..],
            _ if [b"iterm2".as_slice(), b"iTerm.app", b"iTerm2.app"]
                .iter()
                .any(|alias| family(term, alias)) =>
            {
                b"iterm"
            }
            _ if family(term, b"gnome") => b"vte",
            _ => term,
        };
        let selected = super::retired::reovim_ti_builtins
            .iter()
            .find(|e| {
                let name = CStr::from_ptr(e.name).to_bytes();
                if name == b"ghostty" {
                    term == name
                } else {
                    family(term, name)
                }
            })
            .unwrap_or(&super::retired::reovim_ti_builtins[0]);
        *termname = selected.name;
        selected.entry
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn terminfo_from_database(
    ti: *mut Entry,
    name: Text,
    arena: *mut Arena,
) -> bool {
    unsafe {
        let Some(db) = super::retired::reovim_ti_database.0.as_ref() else {
            return false;
        };
        let term = (db.open)(name);
        if term.is_null() {
            return false;
        }
        let copy = |s: Text| -> Text {
            if s.is_null() {
                ptr::null()
            } else {
                reovim_arena_strdup(arena, s.cast(), crate::allocation::host()).cast()
            }
        };
        (*ti).bce = (db.get_bool)(term, db.bce) != 0;
        (*ti).max_colors = (db.get_num)(term, db.max_colors);
        (*ti).lines = (db.get_num)(term, db.lines);
        (*ti).columns = (db.get_num)(term, db.columns);
        (*ti).rgb = false;
        (*ti).underline = false;
        for i in 0..(db.ext_bool_count)(term) {
            let name = (db.ext_bool_name)(term, i);
            if !name.is_null() {
                match CStr::from_ptr(name).to_bytes() {
                    b"Tc" | b"RGB" => (*ti).rgb = true,
                    b"Su" => (*ti).underline = true,
                    _ => {}
                }
            }
        }
        for (i, &id) in db.caps.iter().enumerate() {
            (*ti).caps[i] = copy((db.get_str)(term, id));
        }
        let count = (db.ext_str_count)(term);
        for (i, &cap) in db.ext_names.iter().enumerate() {
            for j in 0..count {
                let name = (db.ext_str_name)(term, j);
                if !name.is_null() && CStr::from_ptr(name) == CStr::from_ptr(cap) {
                    (*ti).caps[STANDARD + i] = copy((db.ext_str)(term, j));
                    break;
                }
            }
        }
        for (i, &[key, shift]) in db.keys.iter().enumerate() {
            let data = (db.get_str)(term, key);
            if !data.is_null() {
                (*ti).keys[i][0] = copy(data);
                if shift != db.no_shift {
                    (*ti).keys[i][1] = copy((db.get_str)(term, shift));
                }
            }
        }
        for (i, &key) in db.fkeys.iter().enumerate() {
            (*ti).fkeys[i] = copy((db.get_str)(term, key));
        }
        (db.destroy)(term);
        true
    }
}

fn fmt(value: bool) -> Text {
    if value {
        c"true".as_ptr()
    } else {
        c"false".as_ptr()
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn terminfo_info_msg(
    ti: &Entry,
    termname: Text,
    from_db: bool,
) -> ApiString {
    let mut data = Builder {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
    let out = &raw mut data;
    unsafe {
        let out_b = out.cast::<crate::format::output::Builder>();
        let cstr = |p: Text| crate::logging::cstr_lossy(p.cast());
        let source = if from_db {
            "terminfo database"
        } else {
            "builtin terminfo"
        };
        crate::format::output::kv_push_fmt(
            out_b,
            format_args!("&term: {}\nusing {source}\n\n", cstr(termname)),
        );
        crate::format::output::kv_push_fmt(
            out_b,
            format_args!(
                "Boolean capabilities:\n  back_color_erase: {}\n  truecolor ('Tc' or 'RGB'): {}\n  extended underline ('Su'): {}\n\n",
                cstr(fmt(ti.bce)),
                cstr(fmt(ti.rgb)),
                cstr(fmt(ti.underline)),
            ),
        );
        // The upstream diagnostic displays the column count on both of the last two lines.
        crate::format::output::kv_push_fmt(
            out_b,
            format_args!(
                "Numeric capabilities: (-1 for unknown)\n  lines: {}\n  columns: {}\n  max_colors: {}\n\nString capabilities:\n",
                ti.lines, ti.columns, ti.columns,
            ),
        );
        let translate = |s: Text| {
            reovim_kv_transstr(&raw const reovim_text_host, out.cast(), s.cast(), false);
        };
        for (i, &cap) in ti.caps.iter().enumerate() {
            if !cap.is_null() {
                crate::format::output::kv_push_fmt(
                    out_b,
                    format_args!(
                        "  {:<31} = ",
                        cstr(super::retired::reovim_ti_cap_names[i].0)
                    ),
                );
                translate(cap);
                crate::format::output::kv_push_bytes(out_b, b"\n");
            }
        }
        for (i, &[key, shift]) in ti.keys.iter().enumerate().skip(1) {
            if !key.is_null() {
                let kname = cstr(super::retired::reovim_ti_key_names[i].0);
                crate::format::output::kv_push_fmt(out_b, format_args!("  key_{kname:<27} = "));
                translate(key);
                if !shift.is_null() {
                    crate::format::output::kv_push_fmt(out_b, format_args!(", key_s{kname} = "));
                    translate(shift);
                }
                crate::format::output::kv_push_bytes(out_b, b"\n");
            }
        }
        for (i, &key) in ti.fkeys.iter().enumerate().skip(1) {
            if !key.is_null() {
                let fname = cstr(super::retired::reovim_ti_fkey_names[i].0);
                crate::format::output::kv_push_fmt(out_b, format_args!("  key_{fname:<27} = "));
                translate(key);
                crate::format::output::kv_push_bytes(out_b, b"\n");
            }
        }
    }
    ApiString {
        data: data.items,
        size: data.size,
    }
}
