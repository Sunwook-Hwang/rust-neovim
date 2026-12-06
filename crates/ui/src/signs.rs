//! Sign definitions borrow Native maps, glyph storage and decoration slots.
//! Mutations retain Native allocation and update already placed sign attributes.
#![allow(clippy::too_many_arguments)]
use crate::{
    allocation::{self},
    decoration::{ApiString, NativeVec, SignHighlight},
    garray::{self},
    highlight_group,
    maps::{self, Map},
    value::{self, Dict, List},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
pub mod abi;
pub mod builtins;
pub mod commands;
pub mod retired;
#[repr(C)]
pub struct Definition {
    pub name: *mut u8,
    pub icon: *mut u8,
    pub text: [u32; 2],
    pub line: i32,
    pub highlight: i32,
    pub cursorline: i32,
    pub number: i32,
    pub priority: i32,
}
/// `offsetof(buf_T, b_marktree)`
const BUFFER_TREE: usize = 12504;
/// `UPD_NOT_VALID`
const REDRAW_INVALID: i32 = 40;
/// `offsetof(buf_T, b_next)`, `offsetof(buf_T, b_ml.ml_line_count)`, `offsetof(buf_T, b_fnum)`
pub(super) const BUFFER_NEXT: usize = 120;
const BUFFER_LINES: usize = 8;
const BUFFER_NUMBER: usize = 0;
/// `offsetof(buf_T, b_fname)`
pub(super) const BUFFER_NAME: usize = 176;
/// `HLF_D`
const DISPLAY_HIGHLIGHT: i32 = 5;
#[inline(always)]
pub(super) fn host_names() -> *mut Map {
    retired::SIGN_MAP.get()
}
#[inline(always)]
pub(super) fn host_namespaces() -> *mut Map {
    retired::namespace_ids.get().cast()
}
#[inline(always)]
pub(super) fn host_items() -> *mut NativeVec<SignHighlight> {
    retired::decor_items.get().cast()
}
#[inline(always)]
pub(super) fn host_first_break() -> unsafe extern "C" fn(i32, i32) -> bool {
    retired::utf8proc_grapheme_break
}
#[inline(always)]
pub(super) fn host_error_texts() -> *const *const u8 {
    (&raw const retired::ERROR_TEXTS).cast()
}
#[inline(always)]
pub(super) fn host_number_scratch() -> *mut u8 {
    retired::NUMBER_SCRATCH.get().cast()
}
#[inline(always)]
pub(super) fn host_namespace_ids() -> *mut NativeVec<i64> {
    retired::SIGN_NS.get()
}
#[inline(always)]
pub(super) fn host_create_namespace() -> unsafe extern "C" fn(ApiString) -> i64 {
    unsafe extern "C" fn create(name: ApiString) -> i64 {
        // SAFETY: Same contract as the `extern "C"` API entry this pointer used to name.
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_create_namespace_native(name) }
    }
    create
}
#[inline(always)]
pub(super) fn host_first_buffer() -> *const *mut c_void {
    retired::firstbuf.get().cast_const().cast()
}
#[inline(always)]
pub(super) fn host_describe_namespace() -> unsafe extern "C" fn(i32, *const u8) -> *const u8 {
    unsafe extern "C" fn describe(ns: i32, unknown: *const u8) -> *const u8 {
        // SAFETY: Same contract as the `extern "C"` API entry this pointer used to name.
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_describe_ns_native(ns, unknown)
        }
    }
    describe
}
#[inline(always)]
pub(super) fn host_fold_open() -> unsafe extern "C-unwind" fn() {
    retired::foldOpenCursor
}
#[inline(always)]
pub(super) fn host_expand_state() -> *mut i32 {
    retired::EXPAND_WHAT.get()
}
#[inline(always)]
pub(super) fn host_expand_offsets() -> [usize; 2] {
    [8, 0]
}
#[inline(always)]
pub(super) fn host_expand_contexts() -> [i32; 5] {
    [34, 0, 13, 2, 9]
}
#[inline(always)]
pub(super) fn host_message_formats() -> *const *const u8 {
    (&raw const retired::MESSAGE_FORMATS).cast()
}
struct Scratch<T> {
    data: NativeVec<T>,
}
impl<T> Scratch<T> {
    fn new() -> Self {
        Self {
            data: NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        }
    }
    unsafe fn push(&mut self, value: T) {
        unsafe {
            if self.data.size == self.data.capacity {
                self.data.capacity = if self.data.capacity == 0 {
                    8
                } else {
                    self.data.capacity * 2
                };
                self.data.items = allocation::reovim_xrealloc(
                    self.data.items.cast(),
                    self.data.capacity * mem::size_of::<T>(),
                )
                .cast();
            }
            self.data.items.add(self.data.size).write(value);
            self.data.size += 1;
        }
    }
    fn as_mut_slice(&mut self) -> &mut [T] {
        if self.data.size == 0 {
            &mut []
        } else {
            unsafe { core::slice::from_raw_parts_mut(self.data.items, self.data.size) }
        }
    }
    fn as_slice(&self) -> &[T] {
        if self.data.size == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(self.data.items, self.data.size) }
        }
    }
}
impl<T> Drop for Scratch<T> {
    fn drop(&mut self) {
        unsafe {
            reovim_base::allocation::ops::free(self.data.items.cast());
        }
    }
}

unsafe fn lookup(name: *const u8) -> *mut Definition {
    unsafe {
        let empty: *mut Definition = ptr::null_mut();
        *maps::reovim_map_get(
            host_names(),
            ptr::addr_of!(name).cast(),
            mem::size_of::<*const u8>(),
            2,
            mem::size_of::<*mut Definition>(),
            ptr::addr_of!(empty).cast(),
        )
        .cast::<*mut Definition>()
    }
}
fn is_wildcard_sign_group(group: &[u8]) -> bool {
    group == b"*"
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn group_get_ns(group: *const u8) -> i64 {
    unsafe {
        if group.is_null() {
            return 0;
        }
        if is_wildcard_sign_group(CStr::from_ptr(group.cast()).to_bytes()) {
            return u32::MAX as i64;
        }
        let key = ApiString {
            data: group.cast_mut(),
            size: garray::string_len(group),
        };
        let empty = 0i32;
        let ns = *maps::reovim_map_get(
            host_namespaces(),
            ptr::addr_of!(key).cast(),
            mem::size_of::<ApiString>(),
            3,
            4,
            ptr::addr_of!(empty).cast(),
        )
        .cast::<i32>();
        if ns == 0 { -1 } else { i64::from(ns) }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_get_name(sign: *const SignHighlight) -> *const u8 {
    unsafe {
        let name = (*sign).sign_name;
        if name.is_null() {
            c"".as_ptr().cast()
        } else if lookup(name).is_null() {
            c"[Deleted]".as_ptr().cast()
        } else {
            name
        }
    }
}
fn tree_has_signs(tree: &crate::marktree::Tree) -> bool {
    tree.meta[2].wrapping_add(tree.meta[3]) != 0
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn buf_has_signs(buffer: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid buffer pointer with an initialized marktree.
    unsafe { tree_has_signs(&*tree(buffer)) }
}
pub(crate) fn sign_cmd_idx_bytes(word: &[u8]) -> i32 {
    [
        b"define".as_slice(),
        b"undefine",
        b"list",
        b"place",
        b"unplace",
        b"jump",
    ]
    .iter()
    .position(|s| *s == word)
    .unwrap_or(6) as i32
}

/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_cmd_idx(begin: *const u8, end: *mut u8) -> i32 {
    // SAFETY: Caller passes valid pointers into the same buffer with `begin <= end`.
    let word = unsafe {
        let len = end.offset_from(begin).max(0) as usize;
        core::slice::from_raw_parts(begin, len)
    };
    sign_cmd_idx_bytes(word)
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn describe_sign_text(buffer: *mut u8, text: *const u32) -> usize {
    unsafe {
        let mut position = 0;
        for i in 0..2 {
            let len = crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(
                buffer.add(position),
                *text.add(i),
            );
            if len == 0 {
                break;
            }
            position += len;
        }
        position
    }
}
fn unescape_sign_text_in_place(bytes: &mut [u8]) -> usize {
    let mut read = 0;
    let mut write = 0;
    let len = bytes.len();
    while read < len {
        if bytes[read] == b'\\' && read + 1 < len {
            read += 1;
        }
        bytes[write] = bytes[read];
        write += 1;
        read += 1;
    }
    write
}

fn finalize_sign_cells(output: &mut [u32; 2], cells: i32) {
    if cells < 1 {
        output[0] = 0;
    } else if cells == 1 {
        output[1] = u32::from(b' ');
    }
}

/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn init_sign_text(
    definition: *mut Definition,
    output: *mut u32,
    text: *mut u8,
) -> i32 {
    unsafe {
        let len = garray::string_len(text);
        let new_len = if definition.is_null() {
            len
        } else {
            let n = unescape_sign_text_in_place(core::slice::from_raw_parts_mut(text, len));
            *text.add(n) = 0;
            n
        };
        let end = text.add(new_len);
        let arabic = *crate::startup::globals_retired::p_arshape
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            && *crate::startup::globals_retired::p_tbidi
                .get()
                .cast_const()
                .cast::<i32>()
                == 0;
        let mut cells = 0i32;
        let mut s = text;
        while s < end {
            let mut code = 0;
            let mut length = 0;
            let sc = crate::render::decode_cluster(
                s,
                &mut length,
                &mut code,
                |c| !(host_first_break())(32, c),
                |a, b, state| {
                    crate::grapheme::composes(
                        a,
                        b,
                        state,
                        crate::grapheme::utf8proc_grapheme_break_stateful,
                        arabic,
                    )
                },
                |p, len| crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(p, len),
            );
            let width_options = crate::value::mbyte::retired::reovim_width_options();
            if !crate::unicode::reovim_isprint(code, width_options.chartab) {
                break;
            }
            let width = crate::unicode::reovim_unicode_ptr2cells(
                s,
                &width_options,
                crate::options::host::unicode_property(),
            );
            if cells + width > 2 {
                cells += width;
                break;
            }
            *output.offset(cells as isize) = sc;
            if width == 2 {
                *output.offset(cells as isize + 1) = 0;
            }
            cells += width;
            s = s.add(length as usize);
        }
        if s != end || cells > 2 {
            if !definition.is_null() {
                report_sign_error(0, text);
            }
            return 0;
        }
        finalize_sign_cells(&mut *output.cast::<[u32; 2]>(), cells);
        1
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_define_by_name(
    name: *const u8,
    icon: *const u8,
    text: *mut u8,
    line: *const u8,
    highlight: *const u8,
    cursorline: *const u8,
    number: *const u8,
    priority: i32,
) -> i32 {
    unsafe {
        let mut key = ptr::null_mut();
        let mut new = false;
        let initial: *mut Definition = ptr::null_mut();
        let slot = maps::reovim_map_put_ref(
            host_names(),
            ptr::addr_of!(name).cast(),
            mem::size_of::<*const u8>(),
            2,
            mem::size_of::<*mut Definition>(),
            ptr::addr_of!(initial).cast(),
            &mut key,
            &mut new,
        )
        .cast::<*mut Definition>();
        if new {
            let owned = allocation::reovim_xstrdup(name);
            *key.cast::<*mut u8>() = owned;
            *slot = allocation::reovim_xcalloc(1, mem::size_of::<Definition>()).cast();
            (**slot).name = owned;
        }
        let sp = *slot;
        if !icon.is_null() {
            reovim_base::allocation::ops::free((*sp).icon.cast());
            (*sp).icon = allocation::reovim_xstrdup(icon);
            crate::text::halve_with((*sp).icon, |p| {
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_rem_backslash(p)
            });
        }
        if !text.is_null() && init_sign_text(sp, ptr::addr_of_mut!((*sp).text).cast(), text) == 0 {
            return 0;
        }
        (*sp).priority = priority;
        for (arg, dst) in [
            (line, ptr::addr_of_mut!((*sp).line)),
            (highlight, ptr::addr_of_mut!((*sp).highlight)),
            (cursorline, ptr::addr_of_mut!((*sp).cursorline)),
            (number, ptr::addr_of_mut!((*sp).number)),
        ] {
            if !arg.is_null() {
                *dst = if *arg == 0 {
                    0
                } else {
                    highlight_group::reovim_syn_check_group(arg, garray::string_len(arg))
                };
            }
        }
        if !new {
            let mut redrawn = false;
            let mut i = 0;
            while i < (*host_items()).size {
                let sh = (*host_items()).items.add(i);
                if !(*sh).sign_name.is_null()
                    && CStr::from_ptr((*sh).sign_name.cast()) == CStr::from_ptr(name.cast())
                {
                    (*sh).text = (*sp).text;
                    (*sh).highlight = (*sp).highlight;
                    (*sh).line_highlight = (*sp).line;
                    (*sh).number_highlight = (*sp).number;
                    (*sh).cursorline_highlight = (*sp).cursorline;
                    if !redrawn {
                        let mut w = *crate::value::window::host::first_win();
                        while !w.is_null() {
                            let buffer = *w
                                .cast::<u8>()
                                .add(crate::value::window::WIN_BUFFER)
                                .cast::<*mut c_void>();
                            if buf_has_signs(buffer) {
                                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(
                                    buffer,
                                    REDRAW_INVALID,
                                );
                            }
                            w = *w
                                .cast::<u8>()
                                .add(crate::value::window::WIN_NEXT)
                                .cast::<*mut c_void>();
                        }
                        redrawn = true;
                    }
                }
                i += 1;
            }
        }
        1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_undefine_by_name(name: *const u8) -> i32 {
    unsafe {
        let mut key = name;
        let mut sp: *mut Definition = ptr::null_mut();
        maps::reovim_map_del(
            host_names(),
            ptr::addr_of_mut!(key).cast(),
            mem::size_of::<*const u8>(),
            2,
            mem::size_of::<*mut Definition>(),
            ptr::addr_of_mut!(sp).cast(),
            ptr::null_mut(),
        );
        if sp.is_null() {
            report_sign_error(1, name);
            return 0;
        }
        reovim_base::allocation::ops::free((*sp).name.cast());
        reovim_base::allocation::ops::free((*sp).icon.cast());
        reovim_base::allocation::ops::free(sp.cast());
        1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn free_signs() {
    unsafe {
        let count = (*host_names()).set.hash.keys as usize;
        let names = (*host_names()).set.keys.cast::<*const u8>();
        let mut saved = Scratch::new();
        for i in 0..count {
            saved.push(*names.add(i));
        }
        for &name in saved.as_slice() {
            sign_undefine_by_name(name);
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn get_nth_sign_name(index: i32) -> *mut u8 {
    unsafe {
        if index < 0 || index as u32 >= (*host_names()).set.hash.keys {
            ptr::null_mut()
        } else {
            *(*host_names())
                .set
                .keys
                .cast::<*mut u8>()
                .add(index as usize)
        }
    }
}
pub(crate) unsafe fn put_text(dict: *mut Dict, key: &CStr, text: *const u8) {
    // SAFETY: Caller supplies a valid `Dict`, NUL-terminated `key`, and NUL-terminated `text`.
    unsafe {
        value::reovim_tv_dict_add_str_len(dict, key.as_ptr().cast(), key.count_bytes(), text, -1);
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_get_info_dict(sp: *const Definition) -> *mut Dict {
    unsafe {
        let dict = value::reovim_tv_dict_alloc();
        put_text(dict, c"name", (*sp).name);
        if !(*sp).icon.is_null() {
            put_text(dict, c"icon", (*sp).icon);
        }
        if (*sp).text[0] != 0 {
            let mut buffer = [0u8; 64];
            describe_sign_text(buffer.as_mut_ptr(), ptr::addr_of!((*sp).text).cast());
            put_text(dict, c"text", buffer.as_ptr());
        }
        if (*sp).priority > 0 {
            value::reovim_tv_dict_add_nr(
                dict,
                c"priority".as_ptr().cast(),
                8,
                i64::from((*sp).priority),
            );
        }
        for (key, id) in [
            (c"linehl", (*sp).line),
            (c"texthl", (*sp).highlight),
            (c"culhl", (*sp).cursorline),
            (c"numhl", (*sp).number),
        ] {
            if id > 0 {
                let name =
                    highlight_group::reovim_get_highlight_name_ext(ptr::null_mut(), id - 1, false);
                put_text(
                    dict,
                    key,
                    if name.is_null() {
                        c"NONE".as_ptr().cast()
                    } else {
                        name
                    },
                );
            }
        }
        dict
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_define_from_dict(mut name: *mut u8, dict: *const Dict) -> i32 {
    unsafe {
        let get = |key: &CStr| {
            value::reovim_tv_dict_get_string(
                dict,
                key.as_ptr().cast(),
                false,
                host_number_scratch(),
            )
        };
        if name.is_null() {
            name = get(c"name");
            if name.is_null() || *name == 0 {
                return -1;
            }
        }
        let mut attrs = [ptr::null_mut(); 7];
        let mut priority = -1;
        if !dict.is_null() {
            for (i, key) in [c"icon", c"linehl", c"text", c"texthl", c"culhl", c"numhl"]
                .iter()
                .enumerate()
            {
                attrs[i] = get(key);
            }
            priority =
                value::reovim_tv_dict_get_number_def(dict, c"priority".as_ptr().cast(), -1) as i32;
        }
        sign_define_by_name(
            name, attrs[0], attrs[2], attrs[1], attrs[3], attrs[4], attrs[5], priority,
        ) - 1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_define_multiple(list: *const List, out: *mut List) {
    unsafe {
        let mut node = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !node.is_null() {
            let tv = ptr::addr_of!((*node).value);
            let result = if (*tv).kind == 5 {
                sign_define_from_dict(ptr::null_mut(), (*tv).data.dict)
            } else {
                report_sign_error(2, ptr::null());
                -1
            };
            value::reovim_tv_list_append_number(out, result as i64);
            node = (*node).next;
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_undefine_multiple(list: *const List, out: *mut List) {
    unsafe {
        let mut node = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !node.is_null() {
            let name = value::reovim_tv_get_string_buf_chk(
                ptr::addr_of!((*node).value),
                host_number_scratch(),
            );
            let result = if !name.is_null() && sign_undefine_by_name(name) == 1 {
                0
            } else {
                -1
            };
            value::reovim_tv_list_append_number(out, result);
            node = (*node).next;
        }
    }
}
unsafe fn tree(buffer: *mut c_void) -> *mut crate::marktree::Tree {
    unsafe { buffer.cast::<u8>().add(BUFFER_TREE).cast() }
}
unsafe fn mark_decor(mark: crate::marktree::Key) -> crate::decoration::InlineDecoration {
    unsafe {
        crate::decoration::InlineDecoration {
            ext: mark.flags & (1 << 7) != 0,
            data: mem::transmute::<crate::marktree::DecorData, crate::decoration::InlineData>(
                mark.decor,
            ),
        }
    }
}
fn is_sign(mark: crate::marktree::Key) -> bool {
    mark.flags & ((1 << 10) | (1 << 9)) != 0
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn buf_set_sign(
    buffer: *mut c_void,
    id: *mut u32,
    group: *const u8,
    priority: i32,
    line: i32,
    sp: *const Definition,
) {
    unsafe {
        let create = || {
            (host_create_namespace())(ApiString {
                data: group.cast_mut(),
                size: garray::string_len(group),
            })
        };
        if !group.is_null() && group_get_ns(group) < 0 {
            let ns = create();
            let v = host_namespace_ids();
            if (*v).size == (*v).capacity {
                (*v).capacity = if (*v).capacity == 0 {
                    8
                } else {
                    (*v).capacity * 2
                };
                (*v).items = allocation::reovim_xrealloc(
                    (*v).items.cast(),
                    (*v).capacity * mem::size_of::<i64>(),
                )
                .cast();
            }
            (*v).items.add((*v).size).write(ns);
            (*v).size += 1;
        }
        let ns = if group.is_null() { 0 } else { create() as u32 };
        let sign = SignHighlight {
            flags: 1,
            priority: priority as u16,
            highlight: (*sp).highlight,
            text: (*sp).text,
            sign_name: allocation::reovim_xstrdup((*sp).name),
            sign_add_id: 0,
            number_highlight: (*sp).number,
            line_highlight: (*sp).line,
            cursorline_highlight: (*sp).cursorline,
            next: u32::MAX,
            url: ptr::null(),
        };
        let index = crate::decoration::reovim_decor_put_sh(sign);
        let decor = crate::decoration::InlineDecoration {
            ext: true,
            data: crate::decoration::InlineData {
                ext: crate::decoration::ExtDecoration {
                    sign_index: index,
                    virtual_text: ptr::null_mut(),
                },
            },
        };
        let flags = if (*sp).text[0] != 0 { 1 << 9 } else { 0 }
            | if (*sp).line != 0 || (*sp).number != 0 || (*sp).cursorline != 0 {
                1 << 10
            } else {
                0
            };
        let count = *buffer.cast::<u8>().add(BUFFER_LINES).cast::<i32>();
        crate::extmark::extmark_set(
            buffer,
            ns,
            id,
            count.min(line) - 1,
            0,
            -1,
            -1,
            decor,
            flags,
            true,
            false,
            true,
            true,
            ptr::null_mut(),
        );
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn buf_mod_sign(
    buffer: *mut c_void,
    id: *mut u32,
    group: *const u8,
    priority: i32,
    sp: *const Definition,
) -> i32 {
    unsafe {
        let ns = group_get_ns(group);
        if ns < 0 || (!group.is_null() && ns == 0) {
            return 0;
        }
        let mark = crate::marktree::iterator::marktree_lookup_ns(
            tree(buffer),
            ns as u32,
            *id,
            false,
            ptr::null_mut(),
        );
        if mark.pos.row >= 0 {
            buf_set_sign(buffer, id, group, priority, mark.pos.row + 1, sp);
        }
        mark.pos.row + 1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn buf_findsign(buffer: *mut c_void, id: i32, group: *const u8) -> i32 {
    unsafe {
        let ns = group_get_ns(group);
        if ns < 0 || (!group.is_null() && ns == 0) {
            return 0;
        }
        crate::marktree::iterator::marktree_lookup_ns(
            tree(buffer),
            ns as u32,
            id as u32,
            false,
            ptr::null_mut(),
        )
        .pos
        .row + 1
    }
}
fn compare_sign_rows(a_row: i32, b_row: i32) -> Option<i32> {
    if a_row == b_row {
        None
    } else if a_row > b_row {
        Some(1)
    } else {
        Some(-1)
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_row_cmp(first: *const c_void, second: *const c_void) -> i32 {
    unsafe {
        let a = *first.cast::<crate::marktree::Key>();
        let b = *second.cast::<crate::marktree::Key>();
        if let Some(ord) = compare_sign_rows(a.pos.row, b.pos.row) {
            return ord;
        }
        let sa = crate::decoration::reovim_decor_find_sign(mark_decor(a));
        let sb = crate::decoration::reovim_decor_find_sign(mark_decor(b));
        assert!(!sa.is_null() && !sb.is_null());
        let ia = crate::decoration::SignItem { sign: sa, id: a.id };
        let ib = crate::decoration::SignItem { sign: sb, id: b.id };
        crate::decoration::reovim_sign_item_cmp(ptr::addr_of!(ia).cast(), ptr::addr_of!(ib).cast())
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn buf_delete_signs(
    buffer: *mut c_void,
    group: *const u8,
    id: i32,
    atline: i32,
) -> i32 {
    unsafe {
        use crate::marktree::{END, Iter, Pair, iterator::*};
        let ns = group_get_ns(group);
        if ns < 0 {
            return 0;
        }
        let mut itr: Iter = mem::zeroed();
        let row = if atline > 0 { atline - 1 } else { 0 };
        let mut best: Option<crate::marktree::Key> = None;
        let mut select = |mark: crate::marktree::Key| {
            if best.is_none_or(|old| {
                sign_row_cmp(ptr::from_ref(&mark).cast(), ptr::from_ref(&old).cast()) < 0
            }) {
                best = Some(mark);
            }
        };
        let t = tree(buffer);
        if atline > 0 {
            if !marktree_itr_get_overlap(t, row, 0, &mut itr) {
                return 0;
            }
            let mut pair: Pair = mem::zeroed();
            while marktree_itr_step_overlap(t, &mut itr, &mut pair) {
                if (ns == u32::MAX as i64 || ns == pair.start.namespace as i64)
                    && is_sign(pair.start)
                {
                    select(pair.start);
                }
            }
        } else {
            marktree_itr_get(t, 0, 0, &mut itr);
        }
        while !itr.node.is_null() {
            let mark = marktree_itr_current(&itr);
            if row != 0 && mark.pos.row > row {
                break;
            }
            if mark.flags & END == 0
                && is_sign(mark)
                && (id == 0 || mark.id as i32 == id)
                && (ns == u32::MAX as i64 || ns == mark.namespace as i64)
            {
                if atline > 0 {
                    select(mark);
                    marktree_itr_next(t, &mut itr);
                } else {
                    crate::extmark::extmark_del(buffer, &mut itr, mark, true);
                }
            } else {
                marktree_itr_next(t, &mut itr);
            }
        }
        if let Some(mark) = best {
            crate::extmark::extmark_del_id(buffer, mark.namespace, mark.id);
        } else if atline > 0 {
            return 0;
        }
        1
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_place(
    id: *mut u32,
    group: *const u8,
    name: *const u8,
    buffer: *mut c_void,
    mut line: i32,
    mut priority: i32,
) -> i32 {
    unsafe {
        if !group.is_null() && (*group == b'*' || *group == 0) {
            return 0;
        }
        let sp = lookup(name);
        if sp.is_null() {
            report_sign_error(1, name);
            return 0;
        }
        if priority == -1 {
            priority = if (*sp).priority != -1 {
                (*sp).priority
            } else {
                10
            };
        }
        if line > 0 {
            buf_set_sign(buffer, id, group, priority, line, sp);
        } else {
            line = buf_mod_sign(buffer, id, group, priority, sp);
        }
        if line <= 0 {
            report_sign_error(3, name);
            return 0;
        }
        1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_unplace_inner(
    buffer: *mut c_void,
    id: i32,
    group: *const u8,
    atline: i32,
) -> i32 {
    unsafe {
        if !buf_has_signs(buffer) {
            return 0;
        }
        if id == 0 || atline > 0 || (!group.is_null() && *group == b'*') {
            if buf_delete_signs(buffer, group, id, atline) == 0 {
                return 0;
            }
        } else {
            let ns = group_get_ns(group);
            if ns < 0 || !crate::extmark::extmark_del_id(buffer, ns as u32, id as u32) {
                return 0;
            }
        }
        1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_unplace(
    buffer: *mut c_void,
    id: i32,
    group: *const u8,
    atline: i32,
) -> i32 {
    unsafe {
        if !buffer.is_null() {
            return sign_unplace_inner(buffer, id, group, atline);
        }
        let mut result = 1;
        let mut current = *host_first_buffer();
        while !current.is_null() {
            if sign_unplace_inner(current, id, group, atline) == 0 {
                result = 0;
            }
            current = *current.cast::<u8>().add(BUFFER_NEXT).cast::<*mut c_void>();
        }
        result
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_get_placed_info_dict(mark: crate::marktree::Key) -> *mut Dict {
    unsafe {
        let dict = value::reovim_tv_dict_alloc();
        let sign = crate::decoration::reovim_decor_find_sign(mark_decor(mark));
        put_text(dict, c"name", sign_get_name(sign));
        value::reovim_tv_dict_add_nr(dict, c"id".as_ptr().cast(), 2, mark.id as i32 as i64);
        put_text(
            dict,
            c"group",
            (host_describe_namespace())(mark.namespace as i32, c"".as_ptr().cast()),
        );
        value::reovim_tv_dict_add_nr(dict, c"lnum".as_ptr().cast(), 4, (mark.pos.row + 1) as i64);
        value::reovim_tv_dict_add_nr(
            dict,
            c"priority".as_ptr().cast(),
            8,
            (*sign).priority as i64,
        );
        dict
    }
}
const SIGN_META_FILTER: [u32; 5] = [0, 0, u32::MAX, u32::MAX, 0];

/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn get_buffer_signs(buffer: *mut c_void) -> *mut List {
    unsafe {
        use crate::marktree::iterator::*;
        let list = value::reovim_tv_list_alloc(-3);
        let mut itr = mem::zeroed();
        let t = tree(buffer);
        if crate::marktree::has_invalidated_mark() {
            marktree_itr_get(t, 0, 0, &mut itr);
            while !itr.node.is_null() {
                let mark = marktree_itr_current(&itr);
                if mark.flags & crate::marktree::END == 0 && is_sign(mark) {
                    value::reovim_tv_list_append_dict(list, sign_get_placed_info_dict(mark));
                }
                marktree_itr_next(t, &mut itr);
            }
        } else {
            let mut has = marktree_itr_get_filter(
                t,
                0,
                0,
                i32::MAX,
                i32::MAX,
                SIGN_META_FILTER.as_ptr(),
                &mut itr,
            );
            while has {
                let mark = marktree_itr_current(&itr);
                value::reovim_tv_list_append_dict(list, sign_get_placed_info_dict(mark));
                has = marktree_itr_next_filter(
                    t,
                    &mut itr,
                    i32::MAX,
                    i32::MAX,
                    SIGN_META_FILTER.as_ptr(),
                );
            }
        }
        list
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_get_placed_in_buf(
    buffer: *mut c_void,
    line: i32,
    id: i32,
    group: *const u8,
    out: *mut List,
) {
    unsafe {
        use crate::marktree::iterator::*;
        let dict = value::reovim_tv_dict_alloc();
        value::reovim_tv_list_append_dict(out, dict);
        let nr = *buffer.cast::<u8>().add(BUFFER_NUMBER).cast::<i32>();
        value::reovim_tv_dict_add_nr(dict, c"bufnr".as_ptr().cast(), 5, nr as i64);
        let list = value::reovim_tv_list_alloc(-3);
        value::reovim_tv_dict_add_list(dict, c"signs".as_ptr().cast(), 5, list);
        let ns = group_get_ns(group);
        if !buf_has_signs(buffer) || ns < 0 {
            return;
        }
        let t = tree(buffer);
        let mut itr = mem::zeroed();
        let mut signs = Scratch::new();
        let start_row = if line != 0 { line - 1 } else { 0 };
        let stop_row = if line != 0 { line } else { i32::MAX };
        let stop_col = if line != 0 { 0 } else { i32::MAX };
        if crate::marktree::has_invalidated_mark() {
            marktree_itr_get(t, start_row, 0, &mut itr);
            while !itr.node.is_null() {
                let mark = marktree_itr_current(&itr);
                if line != 0 && mark.pos.row >= line {
                    break;
                }
                if mark.flags & crate::marktree::END == 0
                    && (ns == u32::MAX as i64 || ns == mark.namespace as i64)
                    && (line == 0 || line == mark.pos.row + 1)
                    && (id == 0 || id == mark.id as i32)
                    && is_sign(mark)
                {
                    signs.push(mark);
                }
                marktree_itr_next(t, &mut itr);
            }
        } else {
            let mut has = marktree_itr_get_filter(
                t,
                start_row,
                0,
                stop_row,
                stop_col,
                SIGN_META_FILTER.as_ptr(),
                &mut itr,
            );
            while has {
                let mark = marktree_itr_current(&itr);
                if (ns == u32::MAX as i64 || ns == mark.namespace as i64)
                    && (line == 0 || line == mark.pos.row + 1)
                    && (id == 0 || id == mark.id as i32)
                {
                    signs.push(mark);
                }
                has = marktree_itr_next_filter(
                    t,
                    &mut itr,
                    stop_row,
                    stop_col,
                    SIGN_META_FILTER.as_ptr(),
                );
            }
        }
        signs.as_mut_slice().sort_unstable_by(|a, b| {
            sign_row_cmp(ptr::from_ref(a).cast(), ptr::from_ref(b).cast()).cmp(&0)
        });
        for &mark in signs.as_slice() {
            value::reovim_tv_list_append_dict(list, sign_get_placed_info_dict(mark));
        }
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_get_placed(
    buffer: *mut c_void,
    line: i32,
    id: i32,
    group: *const u8,
    out: *mut List,
) {
    unsafe {
        if !buffer.is_null() {
            sign_get_placed_in_buf(buffer, line, id, group, out);
        } else {
            let mut b = *host_first_buffer();
            while !b.is_null() {
                if buf_has_signs(b) {
                    sign_get_placed_in_buf(b, 0, id, group, out);
                }
                b = *b.cast::<u8>().add(BUFFER_NEXT).cast::<*mut c_void>();
            }
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn get_nth_sign_group_name(index: i32) -> *mut u8 {
    unsafe {
        if index < (*host_namespace_ids()).size as i32 {
            (host_describe_namespace())(
                *(*host_namespace_ids()).items.offset(index as isize) as i32,
                c"".as_ptr().cast(),
            )
            .cast_mut()
        } else {
            ptr::null_mut()
        }
    }
}
/// Pure Safe Rust formatter for `:sign jump` buffer switch (`"e +<line> <raw-name>\0"`).
/// Preserves arbitrary non-UTF-8 raw filename bytes without lossy conversion.
fn format_sign_jump_edit_cmd_into(out: &mut [u8], line: i64, name: &[u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut prefix = [0u8; 32];
    let p_len = crate::message::format_into_stack_buf(&mut prefix, format_args!("e +{line} "));
    let copy_prefix = p_len.min(limit);
    out[..copy_prefix].copy_from_slice(&prefix[..copy_prefix]);
    let copy_name = name.len().min(limit.saturating_sub(copy_prefix));
    out[copy_prefix..copy_prefix + copy_name].copy_from_slice(&name[..copy_name]);
    let total = copy_prefix + copy_name;
    out[total] = 0;
    total
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_jump(id: i32, group: *const u8, buffer: *mut c_void) -> i32 {
    unsafe {
        let line = buf_findsign(buffer, id, group);
        if line <= 0 {
            report_invalid_id(id);
            return -1;
        }
        if !value::window::reovim_buf_jump_open_win(buffer).is_null() {
            let window = *crate::value::window::host::current_win();
            (*window
                .cast::<u8>()
                .add(crate::value::window::host::win_cursor())
                .cast::<value::mbyte::Position>())
            .line = line;
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum(window);
            crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(1);
        } else {
            let name = *buffer.cast::<u8>().add(BUFFER_NAME).cast::<*const u8>();
            if name.is_null() {
                report_sign_error(6, ptr::null());
                return -1;
            }
            let name_len = garray::string_len(name);
            let len = name_len + 24;
            let cmd = allocation::reovim_xmallocz(len).cast::<u8>();
            let out = core::slice::from_raw_parts_mut(cmd, len);
            let name_bytes = core::slice::from_raw_parts(name, name_len);
            let _ = format_sign_jump_edit_cmd_into(out, i64::from(line), name_bytes);
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd);
            reovim_base::allocation::ops::free(cmd.cast());
        }
        (host_fold_open())();
        line
    }
}

fn message_string(text: *const u8) -> value::Value {
    value::Value {
        kind: 2,
        lock: 0,
        data: value::Payload {
            string: if text.is_null() {
                c"[NULL]".as_ptr().cast_mut().cast()
            } else {
                text.cast_mut()
            },
        },
    }
}
fn message_number(number: i64) -> value::Value {
    value::Value {
        kind: 1,
        lock: 0,
        data: value::Payload { number },
    }
}
const MESSAGE_END: value::Value = value::Value {
    kind: 0,
    lock: 0,
    data: value::Payload { number: 0 },
};
unsafe fn report_sign_error(code: i32, text: *const u8) {
    unsafe {
        let format = *host_error_texts().add(code as usize);
        if matches!(code, 2 | 4..=8 | 13) {
            crate::message::reovim_emsg(format);
        } else {
            crate::message::typed_error(format, text, false);
        }
    }
}
unsafe fn report_invalid_id(id: i32) {
    unsafe {
        crate::message::typed_error_value(
            *host_message_formats().add(6),
            message_number(id as i64),
            false,
        );
    }
}
unsafe fn message_format(
    output: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &mut [value::Value],
) {
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(
            output,
            capacity,
            format,
            ptr::null_mut(),
            args.as_mut_ptr(),
        );
    }
}
unsafe fn show_message(
    code: i32,
    text: *const u8,
    group: *const u8,
    line: i64,
    id: u32,
    priority: i32,
) {
    unsafe {
        let translated = |index: usize| *host_message_formats().add(index);
        match code {
            0 => crate::message::reovim_msg_puts_title(translated(0)),
            1 => crate::message::reovim_msg_putchar(10),
            2 => {
                let mut buffer = [0u8; 480];
                message_format(
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    translated(1),
                    &mut [message_string(text), MESSAGE_END],
                );
                crate::message::reovim_msg_puts_hl(buffer.as_ptr(), DISPLAY_HIGHLIGHT, false);
            }
            3 => {
                let mut buffer = [0u8; 480];
                let mut name_buffer = [0u8; 480];
                let mut group_buffer = [0u8; 480];
                if !text.is_null() {
                    message_format(
                        name_buffer.as_mut_ptr(),
                        name_buffer.len(),
                        translated(2),
                        &mut [message_string(text), MESSAGE_END],
                    );
                }
                if !group.is_null() {
                    message_format(
                        group_buffer.as_mut_ptr(),
                        group_buffer.len(),
                        translated(3),
                        &mut [message_string(group), MESSAGE_END],
                    );
                }
                message_format(
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    translated(4),
                    &mut [
                        message_number(line as i32 as i64),
                        message_number(id as i64),
                        message_string(group_buffer.as_ptr()),
                        message_string(name_buffer.as_ptr()),
                        message_number(priority as i64),
                        MESSAGE_END,
                    ],
                );
                crate::message::reovim_msg_puts(buffer.as_ptr());
            }
            4 => {
                message_format(
                    crate::message::host::io_buffer(),
                    crate::message::host::io_capacity(),
                    c"sign %s".as_ptr().cast(),
                    &mut [message_string(text), MESSAGE_END],
                );
                crate::message::reovim_smsg(0);
            }
            5 => crate::message::reovim_msg_puts(c" icon=".as_ptr().cast()),
            6 => {
                crate::message::reovim_msg_outtrans(text, 0, false);
            }
            7 => crate::message::reovim_msg_puts(translated(5)),
            8 => crate::message::reovim_msg_puts(c" text=".as_ptr().cast()),
            9 => {
                let mut buffer = [0u8; 480];
                message_format(
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    c" priority=%d".as_ptr().cast(),
                    &mut [message_number(priority as i64), MESSAGE_END],
                );
                crate::message::reovim_msg_puts(buffer.as_ptr());
            }
            10 => crate::message::reovim_msg_puts(text),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        compare_sign_rows, finalize_sign_cells, is_wildcard_sign_group, sign_cmd_idx_bytes,
        unescape_sign_text_in_place,
    };

    #[test]
    fn sign_cmd_idx_maps_known_subcommands_and_unknown() {
        assert_eq!(sign_cmd_idx_bytes(b"define"), 0);
        assert_eq!(sign_cmd_idx_bytes(b"undefine"), 1);
        assert_eq!(sign_cmd_idx_bytes(b"list"), 2);
        assert_eq!(sign_cmd_idx_bytes(b"place"), 3);
        assert_eq!(sign_cmd_idx_bytes(b"unplace"), 4);
        assert_eq!(sign_cmd_idx_bytes(b"jump"), 5);
        assert_eq!(sign_cmd_idx_bytes(b""), 6);
        assert_eq!(sign_cmd_idx_bytes(b"DEFINE"), 6);
        assert_eq!(sign_cmd_idx_bytes(b"def"), 6);
        assert_eq!(sign_cmd_idx_bytes(b"unknown"), 6);
    }

    #[test]
    fn unescape_sign_text_strips_escape_backslashes_and_keeps_trailing() {
        let mut buf = *b"\\a\\b";
        let n = unescape_sign_text_in_place(&mut buf);
        assert_eq!(&buf[..n], b"ab");

        let mut escaped_slash = *b"\\\\";
        let n = unescape_sign_text_in_place(&mut escaped_slash);
        assert_eq!(&escaped_slash[..n], b"\\");

        let mut trailing = *b"a\\";
        let n = unescape_sign_text_in_place(&mut trailing);
        assert_eq!(&trailing[..n], b"a\\");

        let mut empty = [];
        assert_eq!(unescape_sign_text_in_place(&mut empty), 0);
    }

    #[test]
    fn finalize_sign_cells_pads_single_cell_and_clears_empty() {
        let mut out = [b'X' as u32, b'Y' as u32];
        finalize_sign_cells(&mut out, 0);
        assert_eq!(out[0], 0);

        let mut single = [b'>' as u32, 0];
        finalize_sign_cells(&mut single, 1);
        assert_eq!(single, [b'>' as u32, b' ' as u32]);

        let mut double = [b'>' as u32, b'>' as u32];
        finalize_sign_cells(&mut double, 2);
        assert_eq!(double, [b'>' as u32, b'>' as u32]);
    }

    #[test]
    fn wildcard_group_and_row_comparison() {
        assert!(is_wildcard_sign_group(b"*"));
        assert!(!is_wildcard_sign_group(b""));
        assert!(!is_wildcard_sign_group(b"default"));

        assert_eq!(compare_sign_rows(5, 5), None);
        assert_eq!(compare_sign_rows(10, 5), Some(1));
        assert_eq!(compare_sign_rows(2, 5), Some(-1));
    }
}

#[cfg(test)]
mod signs_safe_tests {
    use super::format_sign_jump_edit_cmd_into;

    #[test]
    fn formats_sign_jump_cmd_preserving_raw_non_utf8_filename() {
        let mut buf = [0xAAu8; 64];
        let n = format_sign_jump_edit_cmd_into(&mut buf, 42, b"/tmp/a\xff\xfe.rs");
        assert_eq!(&buf[..n], b"e +42 /tmp/a\xff\xfe.rs");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 8];
        let n2 = format_sign_jump_edit_cmd_into(&mut tiny, 99, b"longname.txt");
        assert_eq!(n2, 7);
        assert_eq!(&tiny[..8], b"e +99 l\0");
    }
}
