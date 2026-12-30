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

//! Safe Rust terminfo trie driver (port of `neovim/src/nvim/tui/termkey/driver-ti.c`).

use super::{Key, KeyInfo, KeyKind, KeySym, MOD_SHIFT, RES_AGAIN, RES_EOF, RES_KEY, RES_NONE};
use core::ffi::CStr;

pub(super) const SPECIAL_KEYS: usize = 16;
pub(super) const FUNCTION_KEYS: usize = 63;

/// What the terminal sends for its special keys and function keys, as its terminfo entry says.
#[derive(Clone, Copy)]
pub struct KeyStrings<'a> {
    /// In the order of `TerminfoKey`: the key alone, and with shift.
    pub special: [[Option<&'a CStr>; 2]; SPECIAL_KEYS],
    /// F1 is the first.
    pub function: [Option<&'a CStr>; FUNCTION_KEYS],
}

impl KeyStrings<'_> {
    pub const BACKSPACE: usize = K_BACKSPACE;
    pub const DELETE: usize = K_DC;
    pub(super) const NONE: Self = Self {
        special: [[None; 2]; SPECIAL_KEYS],
        function: [None; FUNCTION_KEYS],
    };
}

// Indices into `KeyStrings::special` (`TerminfoKey` in `terminfo_enum_defs.h`).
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
    sym: i32,
    mods: i32,
}

const FUNCS: &[FuncDef] = &[
    FuncDef {
        ti_key: K_BACKSPACE,
        sym: KeySym::Backspace as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_BEG,
        sym: KeySym::Begin as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_BTAB,
        sym: KeySym::Tab as i32,
        mods: MOD_SHIFT,
    },
    FuncDef {
        ti_key: K_CLEAR,
        sym: KeySym::Clear as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_DC,
        sym: KeySym::Delete as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_END,
        sym: KeySym::End as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_FIND,
        sym: KeySym::Find as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_HOME,
        sym: KeySym::Home as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_IC,
        sym: KeySym::Insert as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_LEFT,
        sym: KeySym::Left as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_NPAGE,
        sym: KeySym::PageDown as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_PPAGE,
        sym: KeySym::PageUp as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_RIGHT,
        sym: KeySym::Right as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_SELECT,
        sym: KeySym::Select as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_SUSPEND,
        sym: KeySym::Suspend as i32,
        mods: 0,
    },
    FuncDef {
        ti_key: K_UNDO,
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

#[derive(Default)]
pub(crate) struct TerminfoDriver {
    root: Option<TrieNode>,
}

impl TerminfoDriver {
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

    /// Build the trie of the strings in `keys`, unless there is one already.
    pub(crate) fn start(&mut self, keys: &KeyStrings<'_>) {
        if self.root.is_some() {
            return;
        }
        let mut root = TrieNode::full_branch();
        for f in FUNCS {
            let [plain, shifted] = keys.special[f.ti_key].map(sequence);
            let Some(plain) = plain else {
                continue;
            };
            let mut insert = |seq: &[u8], modifiers: i32| {
                root.insert(
                    seq,
                    KeyInfo {
                        kind: KeyKind::Keysym as i32,
                        sym: f.sym,
                        modifier_mask: modifiers,
                        modifier_set: modifiers,
                    },
                );
            };
            insert(plain, f.mods);
            if let Some(shifted) = shifted {
                insert(shifted, f.mods | MOD_SHIFT);
            }
        }

        // The first function key without a string ends the list.
        for (number, seq) in (1..).zip(keys.function.into_iter().map_while(sequence)) {
            root.insert(
                seq,
                KeyInfo {
                    kind: KeyKind::Function as i32,
                    sym: number,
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

fn sequence(text: Option<&CStr>) -> Option<&[u8]> {
    text.map(CStr::to_bytes).filter(|bytes| !bytes.is_empty())
}
