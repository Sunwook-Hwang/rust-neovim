//! Sign definitions borrow Native maps, glyph storage and decoration slots.
//! Mutations retain Native allocation and update already placed sign attributes.
#![allow(clippy::too_many_arguments)]
use crate::{
    allocation::{self},
    decoration::{ApiString, NativeVec, SignHighlight},
    garray::{self},
    highlight_group,
    value::{self, Dict, List},
};
use core::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_state::typed_refs::BufferRef;

use core::pin::Pin;
use std::collections::HashMap;

/// Owned Safe Rust backing for a single `:sign define` entry.
/// Keeps NUL-terminated `name` and optional `icon` buffers on the heap with pointers mirrored into
/// `def: Definition` so internal and C-ABI readers stay pointer-stable until undefine.
struct OwnedSignDef {
    name: Box<[u8]>,
    icon: Option<Box<[u8]>>,
    def: Definition,
}

impl OwnedSignDef {
    fn new(name_bytes: &[u8]) -> Pin<Box<Self>> {
        let mut owned_name = Vec::with_capacity(name_bytes.len() + 1);
        owned_name.extend_from_slice(name_bytes);
        owned_name.push(0);
        let mut name = owned_name.into_boxed_slice();
        let name_ptr = name.as_mut_ptr();
        Box::pin(Self {
            name,
            icon: None,
            def: Definition {
                name: name_ptr,
                icon: ptr::null_mut(),
                text: [0, 0],
                line: 0,
                highlight: 0,
                cursorline: 0,
                number: 0,
                priority: 0,
            },
        })
    }

    fn name_bytes(&self) -> &[u8] {
        let len = self.name.len().saturating_sub(1);
        &self.name[..len]
    }

    /// Icon path up to its NUL; `:sign define` unescapes it in place, shortening it.
    fn icon_bytes(&self) -> Option<&[u8]> {
        let icon = self.icon.as_deref()?;
        Some(icon.split(|&b| b == 0).next().unwrap_or(icon))
    }

    fn snapshot(&self) -> DefinedSign {
        DefinedSign {
            name: self.name_bytes().to_vec(),
            icon: self.icon_bytes().map(<[u8]>::to_vec),
            def: self.def,
        }
    }

    fn set_icon(&mut self, icon_bytes: &[u8]) {
        let mut owned_icon = Vec::with_capacity(icon_bytes.len() + 1);
        owned_icon.extend_from_slice(icon_bytes);
        owned_icon.push(0);
        let mut icon = owned_icon.into_boxed_slice();
        self.def.icon = icon.as_mut_ptr();
        self.icon = Some(icon);
    }
}

/// Owned copy of a sign definition. Listing works on copies so that no registry borrow
/// spans the message output or dict allocation it triggers.
pub(crate) struct DefinedSign {
    pub(crate) name: Vec<u8>,
    pub(crate) icon: Option<Vec<u8>>,
    pub(crate) def: Definition,
}

/// Safe Rust registry of sign definitions, replacing the C `PMap(cstr_t)` `SIGN_MAP` global
/// and its manual `xstrdup`/`xcalloc`/`free` allocations.
struct SignDefinitionRegistry {
    entries: Vec<Pin<Box<OwnedSignDef>>>,
    index: HashMap<Box<[u8]>, usize>,
}

impl SignDefinitionRegistry {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn contains(&self, name: &[u8]) -> bool {
        self.index.contains_key(name)
    }

    fn get_copy(&self, name: &[u8]) -> Option<Definition> {
        self.index.get(name).map(|&idx| self.entries[idx].def)
    }

    fn get_or_insert(&mut self, name: &[u8]) -> (&mut OwnedSignDef, bool) {
        if let Some(&idx) = self.index.get(name) {
            return (&mut self.entries[idx], false);
        }
        let idx = self.entries.len();
        self.entries.push(OwnedSignDef::new(name));
        self.index.insert(Box::from(name), idx);
        (&mut self.entries[idx], true)
    }

    fn remove(&mut self, name: &[u8]) -> bool {
        let Some(idx) = self.index.remove(name) else {
            return false;
        };
        self.entries.swap_remove(idx);
        if idx < self.entries.len() {
            let swapped_name = self.entries[idx].name_bytes();
            if let Some(slot) = self.index.get_mut(swapped_name) {
                *slot = idx;
            }
        }
        true
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }

    fn nth_name_ptr(&self, index: i32) -> *mut u8 {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.entries.get(i))
            .map_or(ptr::null_mut(), |e| e.def.name)
    }

    /// Copies the sign called `name`, or every sign in definition order.
    fn snapshot(&self, name: Option<&[u8]>) -> Vec<DefinedSign> {
        match name {
            Some(name) => self
                .index
                .get(name)
                .map(|&idx| self.entries[idx].snapshot())
                .into_iter()
                .collect(),
            None => self.entries.iter().map(|e| e.snapshot()).collect(),
        }
    }
}

/// Safe Rust registry of sign group namespace IDs, replacing the raw `SIGN_NS` `NativeVec<i64>`
/// global and its manual `xrealloc` doubling loop.
struct SignNamespaceRegistry {
    ids: Vec<i64>,
}

impl SignNamespaceRegistry {
    const fn new() -> Self {
        Self { ids: Vec::new() }
    }

    fn push(&mut self, ns: i64) {
        self.ids.push(ns);
    }

    fn get(&self, index: i32) -> Option<i32> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.ids.get(i).copied())
            .map(|id| id as i32)
    }
}

std::thread_local! {
    static SIGN_DEFINITIONS: RefCell<SignDefinitionRegistry> =
        RefCell::new(SignDefinitionRegistry::new());
    static SIGN_NAMESPACES: RefCell<SignNamespaceRegistry> =
        const { RefCell::new(SignNamespaceRegistry::new()) };
    static SIGN_EXPAND_STATE: Cell<i32> = const { Cell::new(0) };
}

pub(super) fn defined_signs(name: Option<&[u8]>) -> Vec<DefinedSign> {
    SIGN_DEFINITIONS.with(|reg| reg.borrow().snapshot(name))
}

pub(super) fn sign_expand_state() -> i32 {
    SIGN_EXPAND_STATE.with(Cell::get)
}

pub(super) fn set_sign_expand_state(state: i32) {
    SIGN_EXPAND_STATE.with(|s| s.set(state));
}
pub mod abi;
pub mod builtins;
pub mod commands;
pub mod retired;
#[repr(C)]
#[derive(Clone, Copy)]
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
/// `UPD_NOT_VALID`
const REDRAW_INVALID: i32 = 40;
/// `HLF_D`
const DISPLAY_HIGHLIGHT: i32 = 5;
#[inline(always)]
pub(super) fn host_items() -> *mut NativeVec<SignHighlight> {
    retired::decor_items.get().cast()
}
#[inline(always)]
pub(super) fn host_error_texts() -> *const *const u8 {
    (&raw const retired::ERROR_TEXTS).cast()
}
#[inline(always)]
pub(super) fn host_fold_open() -> unsafe extern "C-unwind" fn() {
    retired::foldOpenCursor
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum SignError {
    InvalidSignText = 0,
    UnknownSign = 1,
    DictRequired = 2,
    CannotChangeSign = 3,
    InvalidArgument = 4,
    ListRequired = 5,
    NoBufferName = 6,
    MissingSignNumber = 7,
    ArgumentRequired = 8,
    InvalidArgument2 = 9,
    TrailingArgument = 10,
    InvalidBufferName = 11,
    UnknownSignCommand = 12,
    MissingSignName = 13,
}

impl SignError {
    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    pub(crate) const fn is_plain_emsg(self) -> bool {
        matches!(
            self,
            Self::DictRequired
                | Self::InvalidArgument
                | Self::ListRequired
                | Self::NoBufferName
                | Self::MissingSignNumber
                | Self::ArgumentRequired
                | Self::MissingSignName
        )
    }
}

fn is_defined(name: &[u8]) -> bool {
    SIGN_DEFINITIONS.with(|reg| reg.borrow().contains(name))
}

fn lookup_def(name: &[u8]) -> Option<Definition> {
    SIGN_DEFINITIONS.with(|reg| reg.borrow().get_copy(name))
}

fn is_wildcard_sign_group(group: &[u8]) -> bool {
    group == b"*"
}

pub(crate) fn group_get_ns_bytes(group: Option<&[u8]>) -> i64 {
    let Some(bytes) = group else {
        return 0;
    };
    if is_wildcard_sign_group(bytes) {
        return u32::MAX as i64;
    }
    crate::api::extmark::lookup_namespace_id(bytes).map_or(-1, i64::from)
}

pub(crate) fn group_get_ns(group: Option<&CStr>) -> i64 {
    group_get_ns_bytes(group.map(CStr::to_bytes))
}

/// Name shown for a placed sign (`[Deleted]` once its definition is gone); `None`
/// for a sign placed without a name.
pub(crate) fn sign_display_name(sign: &SignHighlight) -> Option<&[u8]> {
    if sign.sign_name.is_null() {
        return None;
    }
    // SAFETY: A non-null `sign_name` is the NUL-terminated name owned by `sign`.
    let name = unsafe { CStr::from_ptr(sign.sign_name.cast()).to_bytes() };
    Some(if is_defined(name) { name } else { b"[Deleted]" })
}

fn tree_has_signs(tree: &crate::marktree::Tree) -> bool {
    tree.meta[2].wrapping_add(tree.meta[3]) != 0
}

pub(crate) fn buf_has_signs(buffer: BufferRef) -> bool {
    with_buf_tree(buffer, |t| tree_has_signs(t))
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

pub(crate) fn describe_sign_text_into(buffer: &mut [u8], text: &[u32; 2]) -> usize {
    let mut position = 0;
    for &sc in text {
        if sc == 0 {
            break;
        }
        let len = crate::grid::controller::schar_write_into(sc, &mut buffer[position..]);
        if len == 0 {
            break;
        }
        position += len;
    }
    buffer[position] = 0;
    position
}

/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn describe_sign_text(buffer: *mut u8, text: *const u32) -> usize {
    // SAFETY: Caller passes a writable destination buffer (>= 2 * MAX_SCHAR_SIZE + 1) and a 2-element `schar_T` array.
    let (arr, out) = unsafe {
        let arr = *text.cast::<[u32; 2]>();
        let need = crate::grid::controller::schar_len(arr[0])
            + if arr[0] == 0 {
                0
            } else {
                crate::grid::controller::schar_len(arr[1])
            }
            + 1;
        (arr, core::slice::from_raw_parts_mut(buffer, need))
    };
    describe_sign_text_into(out, &arr)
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

/// Encodes an unescaped sign `text` into at most two screen cells. Returns false when the
/// text is not one or two cells of printable characters.
fn encode_sign_text(text: &[u8], out: &mut [u32; 2]) -> bool {
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::grid::controller::with_width_table(|table| {
        let mut cells = 0i32;
        let mut offset = 0usize;
        while offset < text.len() {
            let rest = &text[offset..];
            let (sc, length, code) = crate::render::decode_cluster_slice(
                rest,
                |c| !crate::grapheme::utf8proc_grapheme_break(32, c),
                |a, b, state| {
                    crate::grapheme::composes_with(a, b, state, arabic, |a, b, s| {
                        crate::utf8proc::grapheme_break_stateful(a, b, Some(s))
                    })
                },
                crate::grid::controller::schar_from_slice,
            );
            if length <= 0 || !crate::unicode::isprint_with_chartab(code, table.chartab) {
                break;
            }
            let width = crate::grid::controller::slice_ptr2cells(rest, table);
            if cells + width > 2 {
                cells += width;
                break;
            }
            out[cells as usize] = sc;
            if width == 2 {
                out[cells as usize + 1] = 0;
            }
            cells += width;
            offset += length as usize;
        }
        if offset != text.len() || cells > 2 {
            return false;
        }
        finalize_sign_cells(out, cells);
        true
    })
}

/// `init_sign_text` over a NUL-terminated `buffer`. For a `:sign define` text (`define`),
/// unescapes it in place and reports E239 when it is invalid.
fn init_sign_text_in_place(buffer: &mut [u8], define: bool, out: &mut [u32; 2]) -> bool {
    let mut len = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    if define {
        len = unescape_sign_text_in_place(&mut buffer[..len]);
        if let Some(terminator) = buffer.get_mut(len) {
            *terminator = 0;
        }
    }
    if encode_sign_text(&buffer[..len], out) {
        return true;
    }
    if define && let Ok(text) = CStr::from_bytes_until_nul(buffer) {
        report_sign_error(SignError::InvalidSignText, text);
    }
    false
}

/// Encodes an API sign text, which ends at its first NUL like the C string it was.
pub(crate) fn encode_api_sign_text(text: &[u8], out: &mut [u32; 2]) -> bool {
    let len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    encode_sign_text(&text[..len], out)
}

/// # Safety
/// `output` is writable for two `u32` cells and `text` is a writable NUL-terminated string.
pub unsafe extern "C" fn init_sign_text(
    definition: *mut Definition,
    output: *mut u32,
    text: *mut u8,
) -> i32 {
    // SAFETY: Caller passes writable `output` (2 `u32` slots) and writable NUL-terminated `text`.
    let (buffer, out) = unsafe {
        let len = garray::string_len(text);
        (
            core::slice::from_raw_parts_mut(text, len + 1),
            &mut *output.cast::<[u32; 2]>(),
        )
    };
    i32::from(init_sign_text_in_place(buffer, !definition.is_null(), out))
}

/// # Safety
pub(crate) struct SignDefineAttrs<'a> {
    pub(crate) icon: Option<&'a [u8]>,
    pub(crate) text: Option<&'a [u8]>,
    pub(crate) line: Option<&'a [u8]>,
    pub(crate) highlight: Option<&'a [u8]>,
    pub(crate) cursorline: Option<&'a [u8]>,
    pub(crate) number: Option<&'a [u8]>,
}

pub(crate) fn sign_define_by_name(name: &CStr, attrs: SignDefineAttrs<'_>, priority: i32) -> i32 {
    let SignDefineAttrs {
        icon,
        text,
        line,
        highlight,
        cursorline,
        number,
    } = attrs;
    let name_bytes = name.to_bytes();
    let (sp, new) = SIGN_DEFINITIONS.with(|reg| {
        let mut reg = reg.borrow_mut();
        let (entry, is_new) = reg.get_or_insert(name_bytes);
        if let Some(bytes) = icon {
            entry.set_icon(bytes);
        }
        (&raw mut entry.def, is_new)
    });
    let mut text_buf = text.map(|bytes| {
        let mut buf = Vec::with_capacity(bytes.len() + 1);
        buf.extend_from_slice(bytes);
        buf.push(0);
        buf
    });
    // SAFETY: `sp` points to a pinned `OwnedSignDef::def` on the main editor thread.
    unsafe {
        if icon.is_some() {
            crate::text::halve_with((*sp).icon, |p| {
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_rem_backslash(p)
            });
        }
        if let Some(buf) = text_buf.as_mut() {
            let mut text_cells = (*sp).text;
            if !init_sign_text_in_place(buf, true, &mut text_cells) {
                return 0;
            }
            (*sp).text = text_cells;
        }
        let def = &mut *sp;
        def.priority = priority;
        for (arg, dst) in [
            (line, &mut def.line),
            (highlight, &mut def.highlight),
            (cursorline, &mut def.cursorline),
            (number, &mut def.number),
        ] {
            if let Some(bytes) = arg {
                *dst = if bytes.is_empty() {
                    0
                } else {
                    highlight_group::reovim_syn_check_group(bytes.as_ptr(), bytes.len())
                };
            }
        }
        if !new {
            let mut redrawn = false;
            let items = &*host_items();
            let slice = if items.size == 0 || items.items.is_null() {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(items.items, items.size)
            };
            for sh in slice {
                if !sh.sign_name.is_null() && CStr::from_ptr(sh.sign_name.cast()) == name {
                    sh.text = def.text;
                    sh.highlight = def.highlight;
                    sh.line_highlight = def.line;
                    sh.number_highlight = def.number;
                    sh.cursorline_highlight = def.cursorline;
                    if !redrawn {
                        for win in crate::value::window::host::windows_live_iter() {
                            if let Some(buf) = win.buffer()
                                && buf_has_signs(buf.raw())
                            {
                                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(
                                    buf.as_ptr(),
                                    REDRAW_INVALID,
                                );
                            }
                        }
                        redrawn = true;
                    }
                }
            }
        }
        1
    }
}

pub(crate) fn sign_undefine_by_bytes(name: &[u8]) -> i32 {
    let removed = SIGN_DEFINITIONS.with(|reg| reg.borrow_mut().remove(name));
    if !removed {
        let mut buf = Vec::with_capacity(name.len() + 1);
        buf.extend_from_slice(name);
        buf.push(0);
        if let Ok(cstr) = CStr::from_bytes_with_nul(&buf) {
            report_sign_error(SignError::UnknownSign, cstr);
        }
        return 0;
    }
    1
}

pub(crate) fn sign_undefine_by_name(name: &CStr) -> i32 {
    let removed = SIGN_DEFINITIONS.with(|reg| reg.borrow_mut().remove(name.to_bytes()));
    if !removed {
        report_sign_error(SignError::UnknownSign, name);
        return 0;
    }
    1
}

pub fn free_signs() {
    SIGN_DEFINITIONS.with(|reg| reg.borrow_mut().clear());
}

pub fn get_nth_sign_name(index: i32) -> *mut u8 {
    SIGN_DEFINITIONS.with(|reg| reg.borrow().nth_name_ptr(index))
}

pub(crate) unsafe fn put_text(dict: *mut Dict, key: &CStr, text: *const u8) {
    // SAFETY: Caller supplies a valid `Dict`, NUL-terminated `key`, and NUL-terminated `text`.
    unsafe {
        value::reovim_tv_dict_add_str_len(dict, key.as_ptr().cast(), key.count_bytes(), text, -1);
    }
}

/// Copy of the name of highlight group `id`, `NONE` when it has none.
fn highlight_name(id: i32) -> Vec<u8> {
    // SAFETY: The group table is live on the main thread; the name is copied before
    // anything can change the table.
    unsafe {
        let name = highlight_group::reovim_get_highlight_name_ext(ptr::null_mut(), id - 1, false);
        if name.is_null() {
            b"NONE".to_vec()
        } else {
            CStr::from_ptr(name.cast()).to_bytes().to_vec()
        }
    }
}

pub(crate) fn sign_get_info_dict(sign: &DefinedSign) -> value::DictMut<'static> {
    let sp = &sign.def;
    let mut dict = value::DictMut::alloc().expect("sign info dict alloc");
    if sp.priority > 0 {
        dict.add_number(b"priority", i64::from(sp.priority));
    }
    dict.add_string(b"name", &sign.name);
    if let Some(icon) = &sign.icon {
        dict.add_string(b"icon", icon);
    }
    if sp.text[0] != 0 {
        let mut text_buffer = [0u8; 64];
        let len = describe_sign_text_into(&mut text_buffer, &sp.text);
        dict.add_string(b"text", &text_buffer[..len]);
    }
    for (key, id) in [
        (b"linehl".as_slice(), sp.line),
        (b"texthl", sp.highlight),
        (b"culhl", sp.cursorline),
        (b"numhl", sp.number),
    ] {
        if id > 0 {
            dict.add_string(key, &highlight_name(id));
        }
    }
    dict
}

pub(crate) fn sign_define_from_dict(name: Option<&CStr>, dict: Option<&Dict>) -> i32 {
    let dict_ref = dict.map(reovim_features::safe_facade::DictRef::from_ref);
    let priority = dict_ref.map_or(-1, |d| d.get_number_def(c"priority", -1) as i32);
    let mut name_buf = [0u8; 65];
    let owned_name = match name {
        Some(_) => None,
        None => {
            let Some(d) = dict_ref else {
                return -1;
            };
            let Some(tv) = d.find("name") else {
                return -1;
            };
            let Some(bytes) = value::ValueRef::from_value(tv.as_raw()).str_bytes(&mut name_buf)
            else {
                return -1;
            };
            if bytes.is_empty() {
                return -1;
            }
            let nul_pos = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            std::ffi::CString::new(&bytes[..nul_pos]).ok()
        }
    };
    let name_cstr = match (name, owned_name.as_deref()) {
        (Some(cstr), _) => cstr,
        (None, Some(cstr)) => cstr,
        (None, None) => return -1,
    };
    let mut attr_bufs = [[0u8; 65]; 6];
    let mut attrs: [Option<Vec<u8>>; 6] = [None, None, None, None, None, None];
    if let Some(d) = dict_ref {
        for (i, key) in ["icon", "linehl", "text", "texthl", "culhl", "numhl"]
            .iter()
            .enumerate()
        {
            if let Some(tv) = d.find(key)
                && let Some(bytes) =
                    value::ValueRef::from_value(tv.as_raw()).str_bytes(&mut attr_bufs[i])
            {
                attrs[i] = Some(bytes.to_vec());
            }
        }
    }
    sign_define_by_name(
        name_cstr,
        SignDefineAttrs {
            icon: attrs[0].as_deref(),
            text: attrs[2].as_deref(),
            line: attrs[1].as_deref(),
            highlight: attrs[3].as_deref(),
            cursorline: attrs[4].as_deref(),
            number: attrs[5].as_deref(),
        },
        priority,
    ) - 1
}

pub(crate) fn sign_define_multiple(list: Option<&List>, out: &mut List) {
    let Some(list) = list else {
        return;
    };
    for tv in reovim_features::safe_facade::ListRef::from_ref(list).iter() {
        // SAFETY: `tv` is a live `List` item and `out` is a live writable `List` on the main editor thread.
        unsafe {
            let result = if let Some(dict_ptr) = tv.as_dict_ptr() {
                sign_define_from_dict(None, Some(&*dict_ptr))
            } else if tv.kind() == reovim_features::safe_facade::TypvalKind::Dict {
                sign_define_from_dict(None, None)
            } else {
                report_plain_error(SignError::DictRequired);
                -1
            };
            value::reovim_tv_list_append_number(out, result as i64);
        }
    }
}

pub(crate) fn sign_undefine_multiple(list: Option<&List>, out: &mut value::ListMut<'_>) {
    let Some(list) = list else {
        return;
    };
    let mut num_buf = [0u8; 65];
    for tv in reovim_features::safe_facade::ListRef::from_ref(list).iter() {
        let result = if let Some(name) =
            value::ValueRef::from_value(tv.as_raw()).str_bytes(&mut num_buf)
            && sign_undefine_by_bytes(name) == 1
        {
            0
        } else {
            -1
        };
        out.append_number(result);
    }
}
pub(crate) fn tree(buffer: BufferRef) -> *mut crate::marktree::Tree {
    // SAFETY: `buffer` is a live `BufferRef` with an initialized marktree.
    unsafe { buffer.field(reovim_state::typed_refs::buf::MARKTREE).cast() }
}

fn with_buf_tree<R>(buffer: BufferRef, f: impl FnOnce(&mut crate::marktree::Tree) -> R) -> R {
    // SAFETY: `buffer` is a live `BufferRef` with an initialized inline `MARKTREE` on the main editor thread.
    let tree_ref = unsafe {
        &mut *buffer
            .field(reovim_state::typed_refs::buf::MARKTREE)
            .cast::<crate::marktree::Tree>()
    };
    f(tree_ref)
}

fn lookup_sign_mark(buffer: BufferRef, ns: u32, id: u32) -> crate::marktree::Key {
    let lookup_id = crate::marktree::lookup_id(ns, id, false);
    with_buf_tree(buffer, |t| {
        crate::marktree::iterator::marktree_lookup(t, lookup_id, None)
    })
}

pub(crate) fn mark_decor(mark: crate::marktree::Key) -> crate::decoration::InlineDecoration {
    // SAFETY: `marktree::DecorData` and `decoration::InlineData` share the identical C union layout.
    let data = unsafe {
        mem::transmute::<crate::marktree::DecorData, crate::decoration::InlineData>(mark.decor)
    };
    crate::decoration::InlineDecoration {
        ext: mark.flags & (1 << 7) != 0,
        data,
    }
}

pub(crate) fn is_sign(mark: crate::marktree::Key) -> bool {
    mark.flags & ((1 << 10) | (1 << 9)) != 0
}

pub(crate) fn buf_set_sign(
    buffer: BufferRef,
    id: &mut u32,
    group: Option<&CStr>,
    priority: i32,
    line: i32,
    sp: &Definition,
) {
    let ns = if let Some(g) = group {
        let is_new = group_get_ns(Some(g)) < 0;
        let created = crate::api::extmark::create_namespace(ApiString {
            data: g.as_ptr().cast_mut().cast(),
            size: g.to_bytes().len(),
        });
        if is_new {
            SIGN_NAMESPACES.with(|reg| reg.borrow_mut().push(created));
        }
        created as u32
    } else {
        0
    };
    // SAFETY: `buffer` is a live `BufferRef`, `sp` is a live `Definition`, and editor state is live on the main thread.
    unsafe {
        let sign = SignHighlight {
            flags: 1,
            priority: priority as u16,
            highlight: sp.highlight,
            text: sp.text,
            sign_name: allocation::reovim_xstrdup(sp.name),
            sign_add_id: 0,
            number_highlight: sp.number,
            line_highlight: sp.line,
            cursorline_highlight: sp.cursorline,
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
        let flags = if sp.text[0] != 0 { 1 << 9 } else { 0 }
            | if sp.line != 0 || sp.number != 0 || sp.cursorline != 0 {
                1 << 10
            } else {
                0
            };
        let count = buffer.line_count();
        crate::extmark::extmark_set(
            buffer.as_ptr(),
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

pub(crate) fn buf_mod_sign(
    buffer: BufferRef,
    id: &mut u32,
    group: Option<&CStr>,
    priority: i32,
    sp: &Definition,
) -> i32 {
    let ns = group_get_ns(group);
    if ns < 0 || (group.is_some() && ns == 0) {
        return 0;
    }
    let mark = lookup_sign_mark(buffer, ns as u32, *id);
    if mark.pos.row >= 0 {
        buf_set_sign(buffer, id, group, priority, mark.pos.row + 1, sp);
    }
    mark.pos.row + 1
}

pub(crate) fn buf_findsign(buffer: BufferRef, id: i32, group: Option<&CStr>) -> i32 {
    let ns = group_get_ns(group);
    if ns < 0 || (group.is_some() && ns == 0) {
        return 0;
    }
    lookup_sign_mark(buffer, ns as u32, id as u32).pos.row + 1
}

fn compare_sign_rows(a_row: i32, b_row: i32) -> Option<Ordering> {
    match a_row.cmp(&b_row) {
        Ordering::Equal => None,
        ord => Some(ord),
    }
}

fn compare_sign_highlights(
    sa: &SignHighlight,
    a_id: u32,
    sb: &SignHighlight,
    b_id: u32,
) -> Ordering {
    (sb.priority, b_id, sb.sign_add_id).cmp(&(sa.priority, a_id, sa.sign_add_id))
}

pub(crate) fn sign_row_cmp(a: &crate::marktree::Key, b: &crate::marktree::Key) -> Ordering {
    if let Some(ord) = compare_sign_rows(a.pos.row, b.pos.row) {
        return ord;
    }
    // SAFETY: Both `a` and `b` are sign marktree keys with valid sign decoration indices.
    let (sa, sb) = unsafe {
        let sa = crate::decoration::reovim_decor_find_sign(mark_decor(*a));
        let sb = crate::decoration::reovim_decor_find_sign(mark_decor(*b));
        assert!(!sa.is_null() && !sb.is_null());
        (&*sa, &*sb)
    };
    compare_sign_highlights(sa, a.id, sb, b.id)
}

fn is_matching_sign_ns(ns: i64, mark_ns: u32) -> bool {
    ns == u32::MAX as i64 || ns == i64::from(mark_ns)
}

fn sign_matches_filter(mark: crate::marktree::Key, ns: i64, line: i32, id: i32) -> bool {
    is_matching_sign_ns(ns, mark.namespace)
        && (line == 0 || line == mark.pos.row + 1)
        && (id == 0 || id == mark.id as i32)
}

pub(crate) fn buf_delete_signs(
    buffer: BufferRef,
    group: Option<&CStr>,
    id: i32,
    atline: i32,
) -> i32 {
    use crate::marktree::{END, Pair, iterator::*};
    let ns = group_get_ns(group);
    if ns < 0 {
        return 0;
    }
    let mut itr = crate::marktree::Iter::default();
    let row = if atline > 0 { atline - 1 } else { 0 };
    let mut best: Option<crate::marktree::Key> = None;
    let mut select = |mark: crate::marktree::Key| {
        if best.is_none_or(|old| sign_row_cmp(&mark, &old) == Ordering::Less) {
            best = Some(mark);
        }
    };
    let t = tree(buffer);
    // SAFETY: `buffer` is a live `BufferRef` with an initialized marktree on the main editor thread.
    unsafe {
        if atline > 0 {
            if !marktree_itr_get_overlap(t, row, 0, &mut itr) {
                return 0;
            }
            let mut pair = Pair::default();
            while marktree_itr_step_overlap(t, &mut itr, &mut pair) {
                if is_matching_sign_ns(ns, pair.start.namespace) && is_sign(pair.start) {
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
                && is_matching_sign_ns(ns, mark.namespace)
            {
                if atline > 0 {
                    select(mark);
                    marktree_itr_next(t, &mut itr);
                } else {
                    crate::extmark::extmark_del(buffer.as_ptr(), &mut itr, mark, true);
                }
            } else {
                marktree_itr_next(t, &mut itr);
            }
        }
        if let Some(mark) = best {
            crate::extmark::extmark_del_id(buffer.as_ptr(), mark.namespace, mark.id);
        } else if atline > 0 {
            return 0;
        }
    }
    1
}

pub(crate) fn sign_place(
    id: &mut u32,
    group: Option<&CStr>,
    name: &CStr,
    buffer: BufferRef,
    mut line: i32,
    mut priority: i32,
) -> i32 {
    if let Some(g) = group
        && matches!(g.to_bytes().first(), None | Some(b'*'))
    {
        return 0;
    }
    let Some(sp) = lookup_def(name.to_bytes()) else {
        report_sign_error(SignError::UnknownSign, name);
        return 0;
    };
    if priority == -1 {
        priority = if sp.priority != -1 { sp.priority } else { 10 };
    }
    if line > 0 {
        buf_set_sign(buffer, id, group, priority, line, &sp);
    } else {
        line = buf_mod_sign(buffer, id, group, priority, &sp);
    }
    if line <= 0 {
        report_sign_error(SignError::CannotChangeSign, name);
        return 0;
    }
    1
}

pub(crate) fn sign_unplace_inner(
    buffer: BufferRef,
    id: i32,
    group: Option<&CStr>,
    atline: i32,
) -> i32 {
    if !buf_has_signs(buffer) {
        return 0;
    }
    if id == 0 || atline > 0 || group.is_some_and(|g| g.to_bytes().first() == Some(&b'*')) {
        if buf_delete_signs(buffer, group, id, atline) == 0 {
            return 0;
        }
    } else {
        let ns = group_get_ns(group);
        if ns < 0 {
            return 0;
        }
        // SAFETY: `buffer` is a live `BufferRef` on the main editor thread.
        let deleted = unsafe {
            let p = buffer.as_ptr();
            crate::extmark::extmark_del_id(p, ns as u32, id as u32)
        };
        if !deleted {
            return 0;
        }
    }
    1
}

pub(crate) fn sign_unplace(
    buffer: Option<BufferRef>,
    id: i32,
    group: Option<&CStr>,
    atline: i32,
) -> i32 {
    if let Some(buf) = buffer {
        return sign_unplace_inner(buf, id, group, atline);
    }
    let mut result = 1;
    for buf_ref in crate::value::window::host::buffers_iter() {
        if sign_unplace_inner(buf_ref, id, group, atline) == 0 {
            result = 0;
        }
    }
    result
}

fn sign_get_placed_info_dict_mut<'a>(mark: crate::marktree::Key) -> value::DictMut<'a> {
    let mut dict = value::DictMut::alloc().expect("sign placed info dict alloc");
    dict.add_number(b"id", mark.id as i32 as i64);
    dict.add_number(b"lnum", (mark.pos.row + 1) as i64);
    // SAFETY: `mark` is a sign marktree key whose decoration names a live sign item.
    let sign = unsafe { &*crate::decoration::reovim_decor_find_sign(mark_decor(mark)) };
    dict.add_number(b"priority", sign.priority as i64);
    dict.add_string(b"name", sign_display_name(sign).unwrap_or_default());
    let group = crate::api::extmark::namespace_name(mark.namespace as i32);
    dict.add_string(b"group", group.as_deref().unwrap_or_default());
    dict
}

pub(crate) fn sign_get_placed_info_dict(mark: crate::marktree::Key) -> *mut Dict {
    sign_get_placed_info_dict_mut(mark).into_raw()
}

const SIGN_META_FILTER: [u32; 5] = [0, 0, u32::MAX, u32::MAX, 0];

fn visit_buffer_sign_marks(
    buffer: BufferRef,
    line: i32,
    id: i32,
    ns: i64,
    mut visit: impl FnMut(crate::marktree::Key),
) {
    use crate::marktree::iterator::*;
    let t = tree(buffer);
    let mut itr = crate::marktree::Iter::default();
    let start_row = if line != 0 { line - 1 } else { 0 };
    let stop_row = if line != 0 { line } else { i32::MAX };
    let stop_col = if line != 0 { 0 } else { i32::MAX };
    // SAFETY: `buffer` is a live `BufferRef` with an initialized marktree on the main thread.
    unsafe {
        if crate::marktree::has_invalidated_mark() {
            marktree_itr_get(t, start_row, 0, &mut itr);
            while !itr.node.is_null() {
                let mark = marktree_itr_current(&itr);
                if line != 0 && mark.pos.row >= line {
                    break;
                }
                if mark.flags & crate::marktree::END == 0
                    && sign_matches_filter(mark, ns, line, id)
                    && is_sign(mark)
                {
                    visit(mark);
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
                if sign_matches_filter(mark, ns, line, id) {
                    visit(mark);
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
    }
}

pub(crate) fn get_buffer_signs(buffer: BufferRef) -> *mut List {
    // SAFETY: `reovim_tv_list_alloc(-3)` returns a live `List` on the main editor thread.
    let mut list = unsafe { value::ListMut::from_raw(value::reovim_tv_list_alloc(-3)) }
        .expect("buffer signs list alloc");
    visit_buffer_sign_marks(buffer, 0, 0, u32::MAX as i64, |mark| {
        list.append_dict(sign_get_placed_info_dict_mut(mark));
    });
    list.as_ptr()
}

/// # Safety
pub(crate) fn sign_get_placed_in_buf(
    buffer: BufferRef,
    line: i32,
    id: i32,
    group: Option<&CStr>,
    out: &mut List,
) {
    let ns = group_get_ns(group);
    // SAFETY: `buffer` is a live `BufferRef` and `out` is a live writable `List` on the main thread.
    let (nr, mut out_list) = unsafe {
        (
            buffer.number(),
            value::ListMut::from_raw(out).expect("non-null List"),
        )
    };
    let mut dict = value::DictMut::alloc().expect("sign placed buf dict alloc");
    dict.add_number(b"bufnr", i64::from(nr));
    let mut signs = Vec::new();
    if buf_has_signs(buffer) && ns >= 0 {
        visit_buffer_sign_marks(buffer, line, id, ns, |mark| signs.push(mark));
        signs.sort_unstable_by(sign_row_cmp);
    }
    dict.add_new_list(b"signs", -3, |list| {
        for &mark in &signs {
            list.append_dict(sign_get_placed_info_dict_mut(mark));
        }
    });
    out_list.append_dict(dict);
}

pub(crate) fn sign_get_placed(
    buffer: Option<BufferRef>,
    line: i32,
    id: i32,
    group: Option<&CStr>,
    out: &mut List,
) {
    if let Some(buf) = buffer {
        sign_get_placed_in_buf(buf, line, id, group, out);
    } else {
        for buf_ref in crate::value::window::host::buffers_iter() {
            if buf_has_signs(buf_ref) {
                sign_get_placed_in_buf(buf_ref, 0, id, group, out);
            }
        }
    }
}

pub fn get_nth_sign_group_name(index: i32) -> *mut u8 {
    if let Some(ns_id) = SIGN_NAMESPACES.with(|reg| reg.borrow().get(index)) {
        crate::api::extmark::describe(ns_id, c"".as_ptr().cast()).cast_mut()
    } else {
        ptr::null_mut()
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

pub(crate) fn sign_jump(id: i32, group: Option<&CStr>, buffer: BufferRef) -> i32 {
    let line = buf_findsign(buffer, id, group);
    if line <= 0 {
        report_invalid_id(id);
        return -1;
    }
    // SAFETY: `buffer` is a live `BufferRef` and window/cmdline upcalls run on the main editor thread.
    unsafe {
        if !value::window::reovim_buf_jump_open_win(buffer.as_ptr()).is_null() {
            let mut win = crate::value::window::host::curwin_live_mut()
                .expect("current window is non-null after jump");
            let mut pos = win.read(reovim_state::typed_refs::win::CURSOR);
            pos.line = line;
            win.write(reovim_state::typed_refs::win::CURSOR, pos);
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum(win.as_ptr());
            crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(1);
        } else {
            let live_buf = buffer.as_live();
            if live_buf
                .read(reovim_state::typed_refs::buf::FNAME)
                .is_null()
            {
                report_plain_error(SignError::NoBufferName);
                return -1;
            }
            let name_bytes = live_buf.read_cstr_bytes(reovim_state::typed_refs::buf::FNAME);
            let mut cmd = vec![0u8; name_bytes.len() + 24];
            let _ = format_sign_jump_edit_cmd_into(&mut cmd, i64::from(line), name_bytes);
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_mut_ptr());
        }
        (host_fold_open())();
    }
    line
}

fn message_number(number: i64) -> value::Value {
    value::Value {
        kind: 1,
        lock: 0,
        data: value::Payload { number },
    }
}

pub(crate) fn report_plain_error(err: SignError) {
    debug_assert!(err.is_plain_emsg());
    report_sign_error(err, c"");
}

pub(crate) fn report_sign_error(err: SignError, text: &CStr) {
    // SAFETY: `ERROR_TEXTS` has 14 static NUL-terminated entries and `text` is a valid `&CStr`.
    unsafe {
        let texts = core::slice::from_raw_parts(host_error_texts(), 14);
        let format = texts[err.index()];
        if err.is_plain_emsg() {
            crate::message::reovim_emsg(format);
        } else {
            crate::message::typed_error(format, text.as_ptr().cast(), false);
        }
    }
}

pub(crate) fn report_invalid_id(id: i32) {
    // SAFETY: `MESSAGE_FORMATS[6]` is a static NUL-terminated `"E157: Invalid sign ID: %d"` format string.
    unsafe {
        let formats = core::slice::from_raw_parts(host_message_formats(), 7);
        crate::message::typed_error_value(formats[6], message_number(id as i64), false);
    }
}

fn format_prefixed_text_into(out: &mut [u8], prefix: &[u8], text: &[u8], suffix: &[u8]) -> usize {
    let mut len = crate::message::copy_fixed_message(out, prefix);
    if len < out.len().saturating_sub(1) {
        len += crate::message::append_fixed_message(&mut out[len..], text);
    }
    if len < out.len().saturating_sub(1) {
        len += crate::message::append_fixed_message(&mut out[len..], suffix);
    }
    len
}

fn format_sign_list_line_into(
    out: &mut [u8; 480],
    line: i32,
    id: u32,
    group: &[u8],
    name: &[u8],
    priority: i32,
) -> usize {
    let mut len =
        crate::message::format_into_stack_buf(out, format_args!("    line={line}  id={id}"));
    if len < out.len().saturating_sub(1) && !group.is_empty() {
        len += crate::message::append_fixed_message(&mut out[len..], group);
    }
    if len < out.len().saturating_sub(1) && !name.is_empty() {
        len += crate::message::append_fixed_message(&mut out[len..], name);
    }
    if len < out.len().saturating_sub(1) {
        let mut prio = [0u8; 32];
        let p_len =
            crate::message::format_into_stack_buf(&mut prio, format_args!("  priority={priority}"));
        len += crate::message::append_fixed_message(&mut out[len..], &prio[..p_len]);
    }
    len
}

/// One piece of `:sign list` and `:sign place` listing output.
pub(crate) enum SignMessage<'a> {
    /// The `--- Signs ---` title.
    Title,
    Newline,
    /// `Signs for {name}:`; `None` for a buffer without a name.
    BufferHeader(Option<&'a [u8]>),
    /// One placed sign row.
    Placed {
        name: Option<&'a [u8]>,
        group: Option<&'a [u8]>,
        line: i64,
        id: u32,
        priority: i32,
    },
    /// `sign {name}` heading a defined sign.
    Defined(&'a [u8]),
    IconLabel,
    /// Text with unprintable characters shown translated.
    Translated(&'a [u8]),
    NotSupported,
    TextLabel,
    Priority(i32),
    Plain(&'a [u8]),
}

pub(crate) fn show_message(message: SignMessage<'_>) {
    use crate::message::{msg_outtrans_bytes, msg_putchar_safe, msg_puts_hl_bytes};
    let puts = |bytes: &[u8]| msg_puts_hl_bytes(bytes, 0, false);
    let mut buffer = [0u8; 480];
    match message {
        SignMessage::Title => crate::message::msg_puts_title_bytes(b"\n--- Signs ---"),
        SignMessage::Newline => msg_putchar_safe(10),
        SignMessage::BufferHeader(name) => {
            let len = format_prefixed_text_into(
                &mut buffer,
                b"Signs for ",
                name.unwrap_or(b"[NULL]"),
                b":",
            );
            msg_puts_hl_bytes(&buffer[..len], DISPLAY_HIGHLIGHT, false);
        }
        SignMessage::Placed {
            name,
            group,
            line,
            id,
            priority,
        } => {
            let mut name_buffer = [0u8; 480];
            let mut group_buffer = [0u8; 480];
            let name_len = name.map_or(0, |name| {
                format_prefixed_text_into(&mut name_buffer, b"  name=", name, b"")
            });
            let group_len = group.map_or(0, |group| {
                format_prefixed_text_into(&mut group_buffer, b"  group=", group, b"")
            });
            let len = format_sign_list_line_into(
                &mut buffer,
                line as i32,
                id,
                &group_buffer[..group_len],
                &name_buffer[..name_len],
                priority,
            );
            puts(&buffer[..len]);
        }
        SignMessage::Defined(name) => {
            let mut text = Vec::with_capacity(5 + name.len());
            text.extend_from_slice(b"sign ");
            text.extend_from_slice(name);
            crate::message::smsg_bytes(0, &text);
        }
        SignMessage::IconLabel => puts(b" icon="),
        SignMessage::Translated(text) => {
            msg_outtrans_bytes(text, 0, false);
        }
        SignMessage::NotSupported => puts(b" (not supported)"),
        SignMessage::TextLabel => puts(b" text="),
        SignMessage::Priority(priority) => {
            let len = crate::message::format_into_stack_buf(
                &mut buffer,
                format_args!(" priority={priority}"),
            );
            puts(&buffer[..len]);
        }
        SignMessage::Plain(text) => puts(text),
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
        assert_eq!(compare_sign_rows(10, 5), Some(core::cmp::Ordering::Greater));
        assert_eq!(compare_sign_rows(2, 5), Some(core::cmp::Ordering::Less));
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

    #[test]
    fn sign_namespace_registry_stores_and_bounds_checks() {
        let mut reg = super::SignNamespaceRegistry::new();
        assert_eq!(reg.get(0), None);
        assert_eq!(reg.get(-1), None);
        reg.push(11);
        reg.push(27);
        assert_eq!(reg.get(0), Some(11));
        assert_eq!(reg.get(1), Some(27));
        assert_eq!(reg.get(2), None);
    }

    #[test]
    fn sign_definition_registry_insert_update_swap_remove_and_clear() {
        let mut reg = super::SignDefinitionRegistry::new();
        let names = |reg: &super::SignDefinitionRegistry| -> Vec<Vec<u8>> {
            reg.snapshot(None)
                .into_iter()
                .map(|sign| sign.name)
                .collect()
        };
        assert!(!reg.contains(b"err"));
        assert!(reg.nth_name_ptr(0).is_null());
        assert!(reg.nth_name_ptr(-1).is_null());

        let (err_ptr, err_new) = {
            let (entry, is_new) = reg.get_or_insert(b"err");
            entry.set_icon(b"/tmp/err.png");
            entry.def.priority = 20;
            (&raw const entry.def, is_new)
        };
        assert!(err_new);
        assert!(reg.contains(b"err"));
        let err = reg.snapshot(Some(b"err"));
        assert_eq!(err.len(), 1);
        assert_eq!(err[0].icon.as_deref(), Some(b"/tmp/err.png".as_slice()));
        assert_eq!(err[0].def.priority, 20);

        let warn_new = {
            let (entry, is_new) = reg.get_or_insert(b"warn");
            entry.def.priority = 10;
            is_new
        };
        assert!(warn_new);
        assert_eq!(names(&reg), vec![b"err".to_vec(), b"warn".to_vec()]);
        assert!(reg.snapshot(Some(b"warn"))[0].icon.is_none());
        assert!(reg.snapshot(Some(b"missing")).is_empty());
        assert!(!reg.nth_name_ptr(0).is_null());
        assert!(!reg.nth_name_ptr(1).is_null());
        assert!(reg.nth_name_ptr(2).is_null());

        // Re-inserting existing name updates in place without changing pointer or count.
        let (err_ptr_again, is_new_again) = {
            let (entry, is_new) = reg.get_or_insert(b"err");
            entry.def.priority = 30;
            (&raw const entry.def, is_new)
        };
        assert!(!is_new_again);
        assert_eq!(err_ptr_again, err_ptr);
        assert_eq!(names(&reg).len(), 2);

        // Removing first entry swap-removes the tail into slot 0 and keeps lookup valid.
        assert!(reg.remove(b"err"));
        assert!(!reg.remove(b"err"));
        assert!(!reg.contains(b"err"));
        assert!(reg.contains(b"warn"));
        assert_eq!(names(&reg), vec![b"warn".to_vec()]);

        reg.clear();
        assert!(!reg.contains(b"warn"));
        assert!(names(&reg).is_empty());
    }

    #[test]
    fn sign_error_indices_and_plain_emsg_classification() {
        use super::{SignError, group_get_ns_bytes};
        let all = [
            (SignError::InvalidSignText, 0, false),
            (SignError::UnknownSign, 1, false),
            (SignError::DictRequired, 2, true),
            (SignError::CannotChangeSign, 3, false),
            (SignError::InvalidArgument, 4, true),
            (SignError::ListRequired, 5, true),
            (SignError::NoBufferName, 6, true),
            (SignError::MissingSignNumber, 7, true),
            (SignError::ArgumentRequired, 8, true),
            (SignError::InvalidArgument2, 9, false),
            (SignError::TrailingArgument, 10, false),
            (SignError::InvalidBufferName, 11, false),
            (SignError::UnknownSignCommand, 12, false),
            (SignError::MissingSignName, 13, true),
        ];
        for (err, idx, plain) in all {
            assert_eq!(err.index(), idx);
            assert_eq!(err.is_plain_emsg(), plain);
        }
        assert_eq!(group_get_ns_bytes(None), 0);
        assert_eq!(group_get_ns_bytes(Some(b"*")), u32::MAX as i64);
    }

    #[test]
    fn describe_sign_text_into_formats_and_nul_terminates() {
        let mut buf = [0xAAu8; 64];
        let n = super::describe_sign_text_into(&mut buf, &[b'>' as u32, b'!' as u32]);
        assert_eq!(&buf[..n], b">!");
        assert_eq!(buf[n], 0);

        let n_empty = super::describe_sign_text_into(&mut buf, &[0, 0]);
        assert_eq!(n_empty, 0);
        assert_eq!(buf[0], 0);
    }

    #[test]
    fn sign_filter_and_message_formatting_helpers() {
        assert!(super::is_matching_sign_ns(u32::MAX as i64, 42));
        assert!(super::is_matching_sign_ns(7, 7));
        assert!(!super::is_matching_sign_ns(7, 8));

        let mut mark = crate::marktree::Key::default();
        mark.pos.row = 4;
        mark.namespace = 3;
        mark.id = 9;
        assert!(super::sign_matches_filter(mark, u32::MAX as i64, 0, 0));
        assert!(super::sign_matches_filter(mark, 3, 5, 9));
        assert!(!super::sign_matches_filter(mark, 4, 5, 9));
        assert!(!super::sign_matches_filter(mark, 3, 6, 9));
        assert!(!super::sign_matches_filter(mark, 3, 5, 10));

        let mut hdr = [0xAAu8; 32];
        let h_len = super::format_prefixed_text_into(&mut hdr, b"Signs for ", b"a\xffb.rs", b":");
        assert_eq!(&hdr[..h_len], b"Signs for a\xffb.rs:");
        assert_eq!(hdr[h_len], 0);

        let mut line_buf = [0u8; 480];
        let l_len = super::format_sign_list_line_into(
            &mut line_buf,
            12,
            7,
            b"  group=g1",
            b"  name=err",
            10,
        );
        assert_eq!(
            &line_buf[..l_len],
            b"    line=12  id=7  group=g1  name=err  priority=10"
        );
        assert_eq!(line_buf[l_len], 0);
    }

    #[test]
    fn compare_sign_highlights_orders_by_priority_then_id() {
        use core::cmp::Ordering;
        let make_sh = |priority: u16, add_id: i32| crate::decoration::SignHighlight {
            flags: 1,
            priority,
            highlight: 0,
            text: [0, 0],
            sign_name: core::ptr::null_mut(),
            sign_add_id: add_id,
            number_highlight: 0,
            line_highlight: 0,
            cursorline_highlight: 0,
            next: u32::MAX,
            url: core::ptr::null(),
        };
        let high_prio = make_sh(20, 1);
        let low_prio = make_sh(10, 5);
        assert_eq!(
            super::compare_sign_highlights(&high_prio, 1, &low_prio, 99),
            Ordering::Less
        );
        assert_eq!(
            super::compare_sign_highlights(&low_prio, 99, &high_prio, 1),
            Ordering::Greater
        );
        // Same priority: higher id sorts earlier (Less).
        let a = make_sh(10, 1);
        let b = make_sh(10, 1);
        assert_eq!(super::compare_sign_highlights(&a, 8, &b, 3), Ordering::Less);
        assert_eq!(
            super::compare_sign_highlights(&a, 3, &b, 8),
            Ordering::Greater
        );
        // Same priority and id: higher sign_add_id sorts earlier (Less).
        let older = make_sh(10, 2);
        let newer = make_sh(10, 9);
        assert_eq!(
            super::compare_sign_highlights(&newer, 5, &older, 5),
            Ordering::Less
        );
        assert_eq!(
            super::compare_sign_highlights(&older, 5, &older, 5),
            Ordering::Equal
        );
    }
}
