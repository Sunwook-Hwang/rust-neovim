// Ported from libtermkey driver-ti.c (https://github.com/neovim/libtermkey).
//
// Copyright (c) 2009-2019 Paul "LeoNerd" Evans <leonerd@leonerd.org.uk>
// Copyright (c) Neovim contributors
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to
// deal in the Software without restriction, including without limitation the
// rights to use, copy, modify, merge, publish, distribute, sublicense, and/or
// sell copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
// FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS
// IN THE SOFTWARE.

//! Safe Rust terminfo trie driver (port of `upstream/neovim/src/nvim/tui/termkey/driver-ti.c`).

use super::{Key, KeyInfo, KeyKind, KeySym, MOD_SHIFT, RES_AGAIN, RES_EOF, RES_KEY, RES_NONE};
use core::ffi::{CStr, c_void};

/// Terminfo string lookup hook callback (FFI edge matching `TermKey_Terminfo_Getstr_Hook`).
pub(crate) type TerminfoHook = unsafe extern "C" fn(*const u8, *const u8, *mut c_void) -> *const u8;

/// Mirror of C `TerminfoEntry` (`upstream/neovim/src/nvim/tui/terminfo_defs.h`).
const K_TERM_COUNT: usize = 49;
const K_TERM_KEY_COUNT: usize = 16;
const K_TERMINFO_FUNC_KEY_MAX: usize = 63;

#[repr(C)]
struct CTerminfoEntry {
    bce: bool,
    has_tc_or_rgb: bool,
    su: bool,
    max_colors: i32,
    lines: i32,
    columns: i32,
    defs: [*const u8; K_TERM_COUNT],
    keys: [[*const u8; 2]; K_TERM_KEY_COUNT],
    f_keys: [*const u8; K_TERMINFO_FUNC_KEY_MAX],
}

// Indices into `CTerminfoEntry::keys` (`TerminfoKey` in `terminfo_enum_defs.h`).
const K_BACKSPACE: usize = 0;
const K_BEG: usize = 1;
const K_BTAB: usize = 2;
const K_CLEAR: usize = 3;
const K_DC: usize = 4;
const K_END: usize = 5;
const K_FIND: usize = 6;
const K_HOME: usize = 7;
const K_IC: usize = 8;
const K_NPAGE: usize = 9;
const K_PPAGE: usize = 10;
const K_SELECT: usize = 11;
const K_SUSPEND: usize = 12;
const K_UNDO: usize = 13;
const K_LEFT: usize = 14;
const K_RIGHT: usize = 15;

struct FuncDef {
    ti_key: usize,
    name: &'static str,
    sym: i32,
    mods: i32,
}

const FUNCS: &[FuncDef] = &[
    FuncDef {
        ti_key: K_BACKSPACE,
        name: "backspace",
        sym: KeySym::Backspace as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_BEG,
        name: "beg",
        sym: KeySym::Begin as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_BTAB,
        name: "btab",
        sym: KeySym::Tab as i32,
        mods: MOD_SHIFT,
    },
    FuncDef {
        ti_key: K_CLEAR,
        name: "clear",
        sym: KeySym::Clear as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_DC,
        name: "dc",
        sym: KeySym::Delete as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_END,
        name: "end",
        sym: KeySym::End as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_FIND,
        name: "find",
        sym: KeySym::Find as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_HOME,
        name: "home",
        sym: KeySym::Home as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_IC,
        name: "ic",
        sym: KeySym::Insert as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_LEFT,
        name: "left",
        sym: KeySym::Left as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_NPAGE,
        name: "npage",
        sym: KeySym::PageDown as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_PPAGE,
        name: "ppage",
        sym: KeySym::PageUp as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_RIGHT,
        name: "right",
        sym: KeySym::Right as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_SELECT,
        name: "select",
        sym: KeySym::Select as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_SUSPEND,
        name: "suspend",
        sym: KeySym::Suspend as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_UNDO,
        name: "undo",
        sym: KeySym::Undo as i32,
        mods: 0,
    },
];

enum TrieNode {
    Key(KeyInfo),
    Branch {
        min: u8,
        children: Vec<Option<TrieNode>>,
    },
}

impl TrieNode {
    fn empty_branch() -> Self {
        Self::Branch {
            min: 1,
            children: Vec::new(),
        }
    }

    fn full_branch() -> Self {
        let mut children = Vec::with_capacity(256);
        children.resize_with(256, || None);
        Self::Branch { min: 0, children }
    }

    fn lookup(&self, b: u8) -> Option<&Self> {
        match self {
            Self::Key(_) => None,
            Self::Branch { min, children } => {
                if b < *min {
                    return None;
                }
                children.get(usize::from(b - *min)).and_then(Option::as_ref)
            }
        }
    }

    fn insert(&mut self, seq: &[u8], leaf: KeyInfo) {
        if seq.is_empty() {
            return;
        }
        let b = seq[0];
        let rest = &seq[1..];
        let Self::Branch { min, children } = self else {
            return;
        };
        let idx = usize::from(b - *min);
        if rest.is_empty() {
            if children[idx].is_none() {
                children[idx] = Some(Self::Key(leaf));
            }
            return;
        }
        if children[idx].is_none() {
            children[idx] = Some(Self::full_branch());
        }
        if let Some(child) = children[idx].as_mut()
            && matches!(child, Self::Branch { .. })
        {
            child.insert(rest, leaf);
        }
    }

    fn compress(self) -> Self {
        match self {
            Self::Key(k) => Self::Key(k),
            Self::Branch { min, children } => {
                let first = children.iter().position(Option::is_some);
                let Some(first) = first else {
                    return Self::empty_branch();
                };
                let last = children.iter().rposition(Option::is_some).unwrap_or(first);
                let new_min = min + (first as u8);
                let compressed = children
                    .into_iter()
                    .skip(first)
                    .take(last - first + 1)
                    .map(|opt| opt.map(Self::compress))
                    .collect();
                Self::Branch {
                    min: new_min,
                    children: compressed,
                }
            }
        }
    }
}

pub(crate) struct TerminfoDriver {
    raw_ti: *const c_void,
    root: Option<TrieNode>,
}

impl TerminfoDriver {
    pub(crate) fn new(raw_ti: *const c_void) -> Self {
        Self { raw_ti, root: None }
    }

    /// Populate the trie from explicit `(sequence, KeyInfo)` pairs (safe Rust API for tests).
    #[cfg(test)]
    pub(crate) fn load_sequences(&mut self, entries: &[(&[u8], KeyInfo)]) {
        let mut root = TrieNode::full_branch();
        for &(seq, info) in entries {
            if !seq.is_empty() {
                root.insert(seq, info);
            }
        }
        self.root = Some(root.compress());
    }

    /// Load terminfo sequences from the C `TerminfoEntry` pointer and optional C hook.
    pub(crate) fn start(&mut self, hook: Option<TerminfoHook>, hook_data: *mut c_void) {
        if self.root.is_some() {
            return;
        }
        let mut root = TrieNode::full_branch();
        let entry_ptr = self.raw_ti.cast::<CTerminfoEntry>();

        for f in FUNCS {
            let mut name_buf = [0u8; 32];
            let base_name = format_c_name(&mut name_buf, b"key_", f.name.as_bytes());
            let loaded = unsafe {
                let raw = if entry_ptr.is_null() {
                    core::ptr::null()
                } else {
                    (*entry_ptr).keys[f.ti_key][0]
                };
                resolve_seq(raw, base_name, hook, hook_data)
            };
            let Some(seq) = loaded else {
                continue;
            };
            root.insert(
                &seq,
                KeyInfo {
                    kind: KeyKind::Keysym as i32,
                    sym: f.sym,
                    modifier_mask: f.mods,
                    modifier_set: f.mods,
                },
            );

            let shift_name = format_c_name(&mut name_buf, b"key_s", f.name.as_bytes());
            let shifted = unsafe {
                let raw = if entry_ptr.is_null() {
                    core::ptr::null()
                } else {
                    (*entry_ptr).keys[f.ti_key][1]
                };
                resolve_seq(raw, shift_name, hook, hook_data)
            };
            if let Some(sseq) = shifted {
                root.insert(
                    &sseq,
                    KeyInfo {
                        kind: KeyKind::Keysym as i32,
                        sym: f.sym,
                        modifier_mask: f.mods | MOD_SHIFT,
                        modifier_set: f.mods | MOD_SHIFT,
                    },
                );
            }
        }

        for i in 1..=K_TERMINFO_FUNC_KEY_MAX {
            let mut name_buf = [0u8; 16];
            let fname = format_fkey_name(&mut name_buf, i);
            let loaded = unsafe {
                let raw = if entry_ptr.is_null() {
                    core::ptr::null()
                } else {
                    (*entry_ptr).f_keys[i - 1]
                };
                resolve_seq(raw, fname, hook, hook_data)
            };
            let Some(seq) = loaded else {
                break;
            };
            root.insert(
                &seq,
                KeyInfo {
                    kind: KeyKind::Function as i32,
                    sym: i as i32,
                    modifier_mask: 0,
                    modifier_set: 0,
                },
            );
        }

        self.root = Some(root.compress());
    }

    pub(crate) fn peekkey(
        &self,
        buf: &[u8],
        is_closed: bool,
        force: bool,
        key: &mut Key,
    ) -> (i32, usize) {
        if buf.is_empty() {
            return (if is_closed { RES_EOF } else { RES_NONE }, 0);
        }
        let Some(mut node) = self.root.as_ref() else {
            return (RES_NONE, 0);
        };
        let mut pos = 0;
        while pos < buf.len() {
            let Some(next) = node.lookup(buf[pos]) else {
                return (RES_NONE, 0);
            };
            pos += 1;
            match next {
                TrieNode::Key(info) => {
                    key.kind = info.kind;
                    key.code = info.sym;
                    key.modifiers = info.modifier_set;
                    return (RES_KEY, pos);
                }
                TrieNode::Branch { .. } => {
                    node = next;
                }
            }
        }
        if !force {
            (RES_AGAIN, 0)
        } else {
            (RES_NONE, 0)
        }
    }
}

fn format_c_name<'a>(buf: &'a mut [u8; 32], prefix: &[u8], body: &[u8]) -> &'a [u8] {
    let n = prefix.len() + body.len();
    buf[..prefix.len()].copy_from_slice(prefix);
    buf[prefix.len()..n].copy_from_slice(body);
    buf[n] = 0;
    &buf[..=n]
}

fn format_fkey_name(buf: &mut [u8; 16], index: usize) -> &[u8] {
    let prefix = b"key_f";
    buf[..prefix.len()].copy_from_slice(prefix);
    let mut pos = prefix.len();
    if index >= 10 {
        buf[pos] = b'0' + (index / 10) as u8;
        pos += 1;
    }
    buf[pos] = b'0' + (index % 10) as u8;
    pos += 1;
    buf[pos] = 0;
    &buf[..=pos]
}

unsafe fn resolve_seq(
    mut value: *const u8,
    name_nul: &[u8],
    hook: Option<TerminfoHook>,
    hook_data: *mut c_void,
) -> Option<Vec<u8>> {
    if let Some(f) = hook {
        value = unsafe { f(name_nul.as_ptr(), value, hook_data) };
    }
    if value.is_null() || value as isize == -1 {
        return None;
    }
    let bytes = unsafe { CStr::from_ptr(value.cast()).to_bytes() };
    if bytes.is_empty() {
        return None;
    }
    Some(bytes.to_vec())
}
