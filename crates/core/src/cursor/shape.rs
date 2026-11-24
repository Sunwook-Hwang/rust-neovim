//! Cursor style parsing and mode publication share the Native shape table.
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct Entry {
    pub full_name: *mut u8,
    pub shape: i32,
    pub mouse_shape: i32,
    pub percentage: i32,
    pub blinkwait: i32,
    pub blinkon: i32,
    pub blinkoff: i32,
    pub id: i32,
    pub language_id: i32,
    pub name: *mut u8,
    pub used_for: u8,
}
#[repr(C)]
pub struct Host {
    pub table: *mut Entry,
    pub option: *const *mut u8,
    pub state: *const i32,
    pub finish_operator: *const bool,
    pub visual: *const bool,
    pub selection: *const *mut u8,
    pub text: *const crate::value::expression::text::TextHost,
    pub groups: *const crate::highlight_group::boundary::BoundaryHost,
    pub commandline: *const crate::completion::boundary::BoundaryHost,
    pub ui: *const crate::ui::UiHost,
    pub decorations: *const crate::decoration::DecorationHost,
    pub options: *const crate::options::OptionHost,
    pub unknown_mode: unsafe extern "C" fn(*const u8),
}
macro_rules! shape {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Native table, global mode state, arena and callback order obey the original cursor-style contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const Host)->$ret{unsafe{let $h=&*host;$body}}
 };
}
unsafe fn clear(h: &Host) {
    unsafe {
        for i in 0..18 {
            let p = h.table.add(i);
            (*p).shape = 0;
            (*p).blinkwait = 0;
            (*p).blinkon = 0;
            (*p).blinkoff = 0;
            (*p).id = 0;
            (*p).language_id = 0;
        }
    }
}
unsafe fn prefix(p: *const u8, name: &CStr) -> bool {
    unsafe { crate::text::reovim_vim_strnicmp(p, name.as_ptr().cast(), name.to_bytes().len()) == 0 }
}
unsafe fn parse(h: &Host, what: i32) -> *const u8 {
    unsafe {
        let mut found_visual_exclusive = false;
        for round in 1..=2 {
            if round == 2 || **h.option == 0 {
                clear(h);
                if **h.option == 0 {
                    crate::ui::reovim_ui_mode_info_set(h.ui);
                    return ptr::null();
                }
            }
            let mut mode = *h.option;
            while !mode.is_null() && *mode != 0 {
                let colon = crate::text_unicode::reovim_text_strchr(mode, 58);
                let comma = crate::text_unicode::reovim_text_strchr(mode, 44);
                if colon.is_null() || (!comma.is_null() && comma < colon) {
                    return c"E545: Missing colon".as_ptr().cast();
                }
                if colon == mode {
                    return c"E546: Illegal mode".as_ptr().cast();
                }
                let mut all = -1;
                let mut p = colon.add(1);
                while mode < colon || all >= 0 {
                    let idx;
                    if all < 0 {
                        let len = if *mode.add(1) == b'-' || *mode.add(1) == b':' {
                            1
                        } else {
                            2
                        };
                        if len == 1 && (*mode).eq_ignore_ascii_case(&b'a') {
                            all = 17;
                            idx = all as usize;
                            all -= 1;
                        } else {
                            let mut found = 18;
                            for i in 0..18 {
                                if crate::text::reovim_vim_strnicmp(
                                    mode,
                                    (*h.table.add(i)).name,
                                    len,
                                ) == 0
                                {
                                    found = i;
                                    break;
                                }
                            }
                            if found == 18 || i32::from((*h.table.add(found)).used_for) & what == 0
                            {
                                return c"E546: Illegal mode".as_ptr().cast();
                            }
                            if len == 2 && *mode == b'v' && *mode.add(1) == b'e' {
                                found_visual_exclusive = true;
                            }
                            idx = found;
                        }
                        mode = mode.add(len + 1);
                    } else {
                        idx = all as usize;
                        all -= 1;
                    }
                    p = colon.add(1);
                    while *p != 0 && *p != b',' {
                        let initial = *p;
                        let length = if prefix(p, c"ver") || prefix(p, c"hor") {
                            3
                        } else if prefix(p, c"blinkwait") {
                            9
                        } else if prefix(p, c"blinkon") {
                            7
                        } else if prefix(p, c"blinkoff") {
                            8
                        } else {
                            0
                        };
                        if length != 0 {
                            p = p.add(length);
                            if !(*p).is_ascii_digit() {
                                return c"E548: Digit expected".as_ptr().cast();
                            }
                            let n = crate::value::expression::text::reovim_getdigits_int(
                                h.text, &mut p, false, 0,
                            );
                            if length == 3 {
                                if n == 0 {
                                    return c"E549: Illegal percentage".as_ptr().cast();
                                }
                                if round == 2 {
                                    (*h.table.add(idx)).shape =
                                        if initial.eq_ignore_ascii_case(&b'v') {
                                            2
                                        } else {
                                            1
                                        };
                                    (*h.table.add(idx)).percentage = n;
                                }
                            } else if round == 2 {
                                let entry = h.table.add(idx);
                                match length {
                                    9 => (*entry).blinkwait = n,
                                    7 => (*entry).blinkon = n,
                                    _ => (*entry).blinkoff = n,
                                }
                            }
                        } else if prefix(p, c"block") {
                            if round == 2 {
                                (*h.table.add(idx)).shape = 0;
                            }
                            p = p.add(5);
                        } else {
                            let mut end = crate::text_unicode::reovim_text_strchr(p, 45);
                            if comma.is_null() {
                                if end.is_null() {
                                    end = p.add(CStr::from_ptr(p.cast()).to_bytes().len());
                                }
                            } else if end.is_null() || end > comma {
                                end = comma;
                            }
                            let slash = crate::text_unicode::reovim_text_strchr(p, 47);
                            let mut first = i32::from(initial);
                            if !slash.is_null() && slash < end {
                                first = crate::highlight_group::reovim_syn_check_group(
                                    p,
                                    slash.offset_from(p) as usize,
                                    (*h.groups).groups,
                                );
                                p = slash.add(1);
                            }
                            if round == 2 {
                                let id = crate::highlight_group::reovim_syn_check_group(
                                    p,
                                    end.offset_from(p) as usize,
                                    (*h.groups).groups,
                                );
                                (*h.table.add(idx)).id = id;
                                (*h.table.add(idx)).language_id = id;
                                if !slash.is_null() && slash < end {
                                    (*h.table.add(idx)).id = first;
                                }
                            }
                            p = end;
                        }
                        if *p == b'-' {
                            p = p.add(1);
                        }
                    }
                }
                mode = p;
                if !mode.is_null() && *mode == b',' {
                    mode = mode.add(1);
                }
            }
        }
        if !found_visual_exclusive {
            let source = h.table.add(1);
            let dest = h.table.add(8);
            (*dest).shape = (*source).shape;
            (*dest).percentage = (*source).percentage;
            (*dest).blinkwait = (*source).blinkwait;
            (*dest).blinkon = (*source).blinkon;
            (*dest).blinkoff = (*source).blinkoff;
            (*dest).id = (*source).id;
            (*dest).language_id = (*source).language_id;
        }
        crate::ui::reovim_ui_mode_info_set(h.ui);
        ptr::null()
    }
}
fn number(n: i32) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData {
            integer: i64::from(n),
        },
    }
}
unsafe fn string(p: *mut u8) -> ApiObject {
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: p,
                    size: CStr::from_ptr(p.cast()).to_bytes().len(),
                },
            },
        }
    }
}
unsafe fn put(dict: &mut ApiDict, key: &CStr, value: ApiObject) {
    unsafe {
        dict.items.add(dict.size).write(ApiPair {
            key: ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        dict.size += 1;
    }
}
unsafe fn styles(h: &Host, arena: *mut c_void) -> ApiArray {
    unsafe {
        let mut all = ((*h.decorations).arena_array)(arena, 18);
        for i in 0..18 {
            let p = h.table.add(i);
            let mut d =
                (*h.options).arena_dict(arena, 3 + if (*p).used_for & 2 != 0 { 9 } else { 0 });
            put(&mut d, c"name", string((*p).full_name));
            put(&mut d, c"short_name", string((*p).name));
            if (*p).used_for & 1 != 0 {
                put(&mut d, c"mouse_shape", number((*p).mouse_shape));
            }
            if (*p).used_for & 2 != 0 {
                let name = match (*p).shape {
                    0 => c"block",
                    2 => c"vertical",
                    1 => c"horizontal",
                    _ => c"unknown",
                };
                put(
                    &mut d,
                    c"cursor_shape",
                    string(name.as_ptr().cast_mut().cast()),
                );
                for (key, n) in [
                    (c"cell_percentage", (*p).percentage),
                    (c"blinkwait", (*p).blinkwait),
                    (c"blinkon", (*p).blinkon),
                    (c"blinkoff", (*p).blinkoff),
                    (c"hl_id", (*p).id),
                    (c"id_lm", (*p).language_id),
                ] {
                    put(&mut d, key, number(n));
                }
                for (key, id) in [(c"attr_id", (*p).id), (c"attr_id_lm", (*p).language_id)] {
                    let attr = if id == 0 {
                        0
                    } else {
                        crate::highlight_group::boundary::reovim_group_syn_id2attr(id, h.groups)
                    };
                    put(&mut d, key, number(attr));
                }
            }
            all.items.add(all.size).write(ApiObject {
                kind: 6,
                data: ApiData { dict: d },
            });
            all.size += 1;
        }
        all
    }
}
shape!(reovim_clear_shape_table,()->(),h,{clear(h)});
shape!(reovim_parse_shape_opt,(what:i32)->*const u8,h,{parse(h,what)});
shape!(reovim_mode_style_array,(arena:*mut c_void)->ApiArray,h,{styles(h,arena)});
shape!(reovim_cursor_is_block_during_visual,(exclusive:bool)->bool,h,{let p=h.table.add(if exclusive{8}else{1});(*p).shape==0&&(*p).blinkon==0});
shape!(reovim_cursor_mode_str2int,(mode:*const u8)->i32,h,{for i in 0..18{if CStr::from_ptr((*h.table.add(i)).full_name.cast())==CStr::from_ptr(mode.cast()){return i as i32;}}(h.unknown_mode)(mode);-1});
shape!(reovim_cursor_mode_uses_syn_id,(id:i32)->bool,h,{if **h.option==0{return false;}for i in 0..18{let p=h.table.add(i);if (*p).id==id||(*p).language_id==id{return true;}}false});
shape!(reovim_cursor_get_mode_idx,()->i32,h,{
 let state=*h.state;if state==0x6010{16}else if state==0x80{17}else if state&(0x200|0x100)!=0{3}else if state&0x10!=0{2}else if state&8!=0{
  if crate::completion::boundary::reovim_cmdline_at_end(h.commandline){4}else if crate::completion::boundary::reovim_cmdline_overstrike(h.commandline){6}else{5}
 }else if *h.finish_operator{7}else if *h.visual{if **h.selection==b'e'{8}else{1}}else{0}
});

/// # Safety
/// `out` points to `capacity` writable size values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_shape_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<Host>(),
        core::mem::align_of::<Host>(),
        core::mem::offset_of!(Host, table),
        core::mem::offset_of!(Host, option),
        core::mem::offset_of!(Host, state),
        core::mem::offset_of!(Host, finish_operator),
        core::mem::offset_of!(Host, visual),
        core::mem::offset_of!(Host, selection),
        core::mem::offset_of!(Host, text),
        core::mem::offset_of!(Host, groups),
        core::mem::offset_of!(Host, commandline),
        core::mem::offset_of!(Host, ui),
        core::mem::offset_of!(Host, decorations),
        core::mem::offset_of!(Host, options),
        core::mem::offset_of!(Host, unknown_mode),
        core::mem::size_of::<Entry>(),
        core::mem::align_of::<Entry>(),
        core::mem::offset_of!(Entry, full_name),
        core::mem::offset_of!(Entry, shape),
        core::mem::offset_of!(Entry, mouse_shape),
        core::mem::offset_of!(Entry, percentage),
        core::mem::offset_of!(Entry, blinkwait),
        core::mem::offset_of!(Entry, blinkon),
        core::mem::offset_of!(Entry, blinkoff),
        core::mem::offset_of!(Entry, id),
        core::mem::offset_of!(Entry, language_id),
        core::mem::offset_of!(Entry, name),
        core::mem::offset_of!(Entry, used_for),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

pub(crate) unsafe fn parse_shape_opt(what: i32) -> *const u8 {
    unsafe { reovim_parse_shape_opt(what, crate::host_tables::cursor_shape()) }
}
