//! Native-compatible dictionary records remain owned in place.
use crate::spell_wordtree::{NodeId, WordTreeArena};
use core::{ffi::c_void, ptr};
use reovim_base::key_table::KeyTable;
use std::collections::HashMap;

/// A `REP` / `REPSAL` / `SAL` replacement rule (`from` -> `to`) owned in Safe Rust.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepEntry {
    pub from: Vec<u8>,
    pub to: Vec<u8>,
}
/// A compiled `SAL` phonetic folding rule owned in Safe Rust.
#[derive(Clone, Debug)]
pub struct SalRule {
    /// NUL-terminated wide scalars for the leading pattern (always ends with `0`).
    pub lead_w: Vec<i32>,
    /// Cluster count of `lead_w` (excluding trailing `0`).
    pub leadlen: usize,
    /// Optional character class (`(...)`) scalars (empty when absent).
    pub oneof_w: Vec<i32>,
    /// Raw rule suffix bytes (`-`, `<`, digit priority, `^`, `$`).
    pub rules: Vec<u8>,
    /// Replacement wide scalars (empty when rule deletes/maps to nothing).
    pub to_w: Vec<i32>,
}

/// Sound-folding table for a spell dictionary: either empty, a list of `SAL` rules, or a
/// `SOFO` non-Latin-1 codepoint map (Latin-1 `0..256` lives in `Slang::sl_sal_first`).
#[derive(Clone, Debug, Default)]
pub enum SalTable {
    #[default]
    Empty,
    Rules(Vec<SalRule>),
    Sofo(HashMap<i32, i32>),
}

impl SalTable {
    #[inline]
    pub fn has_rules(&self) -> bool {
        match self {
            Self::Empty => false,
            Self::Rules(v) => !v.is_empty(),
            Self::Sofo(_) => true,
        }
    }

    #[inline]
    pub fn is_sofo(&self) -> bool {
        matches!(self, Self::Sofo(_))
    }
}
/// The byte at `at` of a tree. The nodes of a damaged file can lead past the end of the tree, where
/// every byte is 0: the end of a word.
#[inline]
pub fn byte_at(byts: &[u8], at: usize) -> u8 {
    byts.get(at).copied().unwrap_or_else(past_the_end)
}

/// The index at `at` of a tree, 0 past the end like [`byte_at`].
#[inline]
pub fn index_at(idxs: &[i32], at: usize) -> i32 {
    idxs.get(at).copied().unwrap_or_else(past_the_end)
}

/// Out of line, so that the reads of a sound tree cost what an index does.
#[cold]
fn past_the_end<T: Default>() -> T {
    T::default()
}

/// Where `code` is among the `len` sorted entries of a node from `first` on. The steps are nvim's: they
/// decide what is found in a damaged node that is not sorted.
pub fn child_at(byts: &[u8], first: i32, len: i32, code: u8) -> Option<i32> {
    let node = byts.get(usize::try_from(first).ok()?..)?;
    let (mut low, mut end) = (0, usize::try_from(len).ok()?);
    while end - low > 1 {
        let middle = (low + end - 1) / 2;
        let byte = byte_at(node, middle);
        if byte > code {
            end = middle;
        } else if byte < code {
            low = middle + 1;
        } else {
            return Some(first + middle as i32);
        }
    }
    (low < end && byte_at(node, low) == code).then_some(first + low as i32)
}

/// Owned Safe Rust compressed word trie (`byts` node bytes + parallel `idxs` child/flag indices)
/// replacing raw `xcalloc`/`xfree` `sl_{f,k,p,s}{byts,idxs}` arrays on `Slang`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpellTrie {
    pub byts: Vec<u8>,
    pub idxs: Vec<i32>,
}

impl SpellTrie {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.byts.is_empty()
    }

    #[inline]
    pub fn len(&self) -> i32 {
        self.byts.len() as i32
    }

    /// [`byte_at`] of this tree.
    #[inline]
    pub fn byte(&self, at: usize) -> u8 {
        byte_at(&self.byts, at)
    }

    /// [`index_at`] of this tree.
    #[inline]
    pub fn index(&self, at: usize) -> i32 {
        index_at(&self.idxs, at)
    }

    #[inline]
    pub fn clear(&mut self) {
        self.byts.clear();
        self.idxs.clear();
    }

    #[inline]
    pub fn byts_ptr(&self) -> *const u8 {
        if self.byts.is_empty() {
            ptr::null()
        } else {
            self.byts.as_ptr()
        }
    }

    #[inline]
    pub fn idxs_ptr(&self) -> *const i32 {
        if self.idxs.is_empty() {
            ptr::null()
        } else {
            self.idxs.as_ptr()
        }
    }

    #[inline]
    pub fn byts_mut_ptr(&mut self) -> *mut u8 {
        if self.byts.is_empty() {
            ptr::null_mut()
        } else {
            self.byts.as_mut_ptr()
        }
    }

    #[inline]
    pub fn idxs_mut_ptr(&mut self) -> *mut i32 {
        if self.idxs.is_empty() {
            ptr::null_mut()
        } else {
            self.idxs.as_mut_ptr()
        }
    }
}
pub struct Slang {
    /// NUL-terminated owned language name bytes (when set).
    pub sl_name: Option<Vec<u8>>,
    /// NUL-terminated owned `.spl` filename bytes (when set).
    pub sl_fname: Option<Vec<u8>>,
    pub sl_add: bool,
    pub sl_ftrie: SpellTrie,
    pub sl_ktrie: SpellTrie,
    pub sl_ptrie: SpellTrie,
    pub sl_info: Option<Vec<u8>>,
    pub sl_regions: [u8; 17],
    pub sl_midword: Option<Vec<u8>>,
    pub sl_wordcount: HashMap<Vec<u8>, u16>,
    pub sl_compmax: i32,
    pub sl_compminlen: i32,
    pub sl_compsylmax: i32,
    pub sl_compoptions: i32,
    pub sl_comppat: Vec<Vec<u8>>,
    pub sl_compprog: Option<crate::regex_engine::CompiledRegex>,
    pub sl_comprules: Option<Vec<u8>>,
    pub sl_compstartflags: Vec<u8>,
    pub sl_compallflags: Vec<u8>,
    pub sl_nobreak: bool,
    pub sl_syllable: Option<Vec<u8>>,
    pub sl_syl_items: Vec<Syllable>,
    pub sl_prefprog: Vec<Option<core::cell::RefCell<crate::regex_engine::CompiledRegex>>>,
    pub sl_rep: Vec<RepEntry>,
    pub sl_rep_first: [i16; 256],
    pub sl_sal: SalTable,
    pub sl_sal_first: [i32; 256],
    pub sl_followup: bool,
    pub sl_collapse: bool,
    pub sl_rem_accents: bool,
    pub sl_repsal: Vec<RepEntry>,
    pub sl_repsal_first: [i16; 256],
    pub sl_nosplitsugs: bool,
    pub sl_nocompoundsugs: bool,
    pub sl_sugtime: i64,
    pub sl_strie: SpellTrie,
    pub sl_sugbuf: *mut core::ffi::c_void,
    pub sl_sugloaded: bool,
    pub sl_has_map: bool,
    pub sl_map_hash: HashMap<i32, i32>,
    pub sl_map_array: [i32; 256],
    pub sl_sounddone: HashMap<Vec<u8>, i16>,
}

impl Default for Slang {
    fn default() -> Self {
        Self::new()
    }
}

impl Slang {
    pub fn new() -> Self {
        Self {
            sl_name: None,
            sl_fname: None,
            sl_add: false,
            sl_ftrie: SpellTrie::default(),
            sl_ktrie: SpellTrie::default(),
            sl_ptrie: SpellTrie::default(),
            sl_info: None,
            sl_regions: [0; 17],
            sl_midword: None,
            sl_wordcount: HashMap::new(),
            sl_compmax: 254,
            sl_compminlen: 0,
            sl_compsylmax: 254,
            sl_compoptions: 0,
            sl_comppat: Vec::new(),
            sl_compprog: None,
            sl_comprules: None,
            sl_compstartflags: Vec::new(),
            sl_compallflags: Vec::new(),
            sl_nobreak: false,
            sl_syllable: None,
            sl_syl_items: Vec::new(),
            sl_prefprog: Vec::new(),
            sl_rep: Vec::new(),
            sl_rep_first: [0; 256],
            sl_sal: SalTable::Empty,
            sl_sal_first: [0; 256],
            sl_followup: false,
            sl_collapse: false,
            sl_rem_accents: false,
            sl_repsal: Vec::new(),
            sl_repsal_first: [0; 256],
            sl_nosplitsugs: false,
            sl_nocompoundsugs: false,
            sl_sugtime: 0,
            sl_strie: SpellTrie::default(),
            sl_sugbuf: ptr::null_mut(),
            sl_sugloaded: false,
            sl_has_map: false,
            sl_map_hash: HashMap::new(),
            sl_map_array: [0; 256],
            sl_sounddone: HashMap::new(),
        }
    }

    #[inline]
    pub fn set_name_bytes(&mut self, bytes: &[u8]) {
        let mut buf = Vec::with_capacity(bytes.len() + 1);
        buf.extend_from_slice(bytes);
        buf.push(0);
        self.sl_name = Some(buf);
    }

    #[inline]
    pub fn set_fname_bytes(&mut self, bytes: &[u8]) {
        let mut buf = Vec::with_capacity(bytes.len() + 1);
        buf.extend_from_slice(bytes);
        buf.push(0);
        self.sl_fname = Some(buf);
    }

    #[inline]
    pub fn name_ptr(&self) -> *const u8 {
        self.sl_name.as_deref().map_or(ptr::null(), |b| b.as_ptr())
    }

    #[inline]
    pub fn fname_ptr(&self) -> *const u8 {
        self.sl_fname.as_deref().map_or(ptr::null(), |b| b.as_ptr())
    }

    #[inline]
    pub fn name_bytes(&self) -> &[u8] {
        self.sl_name
            .as_deref()
            .map_or(&[], |b| b.strip_suffix(&[0]).unwrap_or(b))
    }

    #[inline]
    pub fn fname_bytes(&self) -> &[u8] {
        self.sl_fname
            .as_deref()
            .map_or(&[], |b| b.strip_suffix(&[0]).unwrap_or(b))
    }

    #[inline]
    pub fn fname_cstr(&self) -> Option<&core::ffi::CStr> {
        self.sl_fname
            .as_deref()
            .and_then(|b| core::ffi::CStr::from_bytes_until_nul(b).ok())
    }

    /// Increment the occurrence count for `word` by `count`, saturating at `u16::MAX`.
    pub fn record_wordcount(&mut self, word: &[u8], count: u8) {
        if let Some(entry) = self.sl_wordcount.get_mut(word) {
            *entry = entry.saturating_add(u16::from(count));
        } else {
            self.sl_wordcount.insert(word.to_vec(), u16::from(count));
        }
    }

    /// Return the recorded occurrence count for `word`, if present.
    #[inline]
    pub fn wordcount(&self, word: &[u8]) -> Option<u16> {
        self.sl_wordcount.get(word).copied()
    }

    /// Return the MAP equivalence-class head codepoint for `c` (or `0` if unmapped).
    #[inline]
    pub fn map_class(&self, c: i32) -> i32 {
        if (0..256).contains(&c) {
            self.sl_map_array[c as usize]
        } else {
            self.sl_map_hash.get(&c).copied().unwrap_or(0)
        }
    }

    /// Record a sound-alike candidate word and its score. Returns `true` if `word` was
    /// unseen or achieved a strictly lower score than previously recorded.
    pub fn record_sounddone(&mut self, word: &[u8], score: i16) -> bool {
        if let Some(existing) = self.sl_sounddone.get_mut(word) {
            if score >= *existing {
                return false;
            }
            *existing = score;
            true
        } else {
            self.sl_sounddone.insert(word.to_vec(), score);
            true
        }
    }
}

#[repr(C)]
pub struct FromTo {
    pub ft_from: *mut u8,
    pub ft_to: *mut u8,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Language {
    pub lp_slang: *mut Slang,
    pub lp_sallang: *mut Slang,
    pub lp_replang: *mut Slang,
    pub lp_region: i32,
}

impl Language {
    /// The loaded spell file of this entry.
    pub fn slang(&self) -> &Slang {
        // SAFETY: `lp_slang` is set from a loaded `Slang` when the entry is made. `free_all`
        // clears the lists of all buffers and windows before it frees the spell files.
        unsafe { &*self.lp_slang }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Syllable {
    pub sy_chars: [u8; 30],
    pub sy_len: i32,
}

/// ABI-compatible slot placing Neovim's `Conversion` struct (`vimconv_T`) at byte offset 112
/// (`SI_CONV` in `crates/core/src/spell/retired.rs`), so the 3 conversion upcalls can access
/// `si_conv` while every other `SpellInfo` field lives in idiomatic Safe Rust.
#[repr(C)]
pub struct SpellConvSlot {
    _pad: [u64; 14],
    pub conv_kind: i32,
    pub conv_factor: i32,
    pub conv_fd: *mut c_void,
    pub conv_fail: bool,
}

const _: () = {
    assert!(core::mem::offset_of!(SpellConvSlot, conv_kind) == 112);
    assert!(core::mem::offset_of!(SpellConvSlot, conv_fail) == 112 + 16);
    assert!(core::mem::size_of::<SpellConvSlot>() == 136);
};

impl Default for SpellConvSlot {
    fn default() -> Self {
        Self {
            _pad: [0; 14],
            conv_kind: 0,
            conv_factor: 0,
            conv_fd: ptr::null_mut(),
            conv_fail: false,
        }
    }
}

impl SpellConvSlot {
    pub fn as_spin_ptr(&mut self) -> *mut c_void {
        (&raw mut *self).cast()
    }
}

/// Safe Rust builder state for `:mkspell` and `.add.spl` compilation (replaces raw 736-byte
/// `spellinfo_T` blob, 35 `OFF_SI_*` byte offsets, 6 `GArray`s, and `si_commonwords` `HashTable`).
pub struct SpellInfo {
    pub conv_slot: SpellConvSlot,
    pub arena: WordTreeArena,
    pub foldroot: Option<NodeId>,
    pub foldwcount: i32,
    pub keeproot: Option<NodeId>,
    pub keepwcount: i32,
    pub prefroot: Option<NodeId>,
    pub sugtree: bool,
    pub compress_cnt: i32,
    pub spellbuf: *mut c_void,
    pub ascii: bool,
    pub add: bool,
    pub clear_chartab: bool,
    pub region: i32,
    pub memtot: i32,
    pub verbose: bool,
    pub msg_count: i32,
    pub info: Option<Vec<u8>>,
    pub region_count: i32,
    pub region_name: [u8; 20],
    pub rep: Vec<RepEntry>,
    pub repsal: Vec<RepEntry>,
    pub sal: Vec<RepEntry>,
    pub sofofr: Option<Vec<u8>>,
    pub sofoto: Option<Vec<u8>>,
    pub nosugfile: bool,
    pub nosplitsugs: bool,
    pub nocompoundsugs: bool,
    pub followup: bool,
    pub collapse: bool,
    pub commonwords: KeyTable<()>,
    pub sugtime: i64,
    pub rem_accents: bool,
    pub map: Vec<u8>,
    pub midword: Option<Vec<u8>>,
    pub compmax: i32,
    pub compminlen: i32,
    pub compsylmax: i32,
    pub compoptions: i32,
    pub comppat: Vec<Vec<u8>>,
    pub compflags: Option<Vec<u8>>,
    pub nobreak: bool,
    pub syllable: Option<Vec<u8>>,
    pub prefcond: Vec<Option<Vec<u8>>>,
    pub newprefid: i32,
    pub newcompid: i32,
}

impl SpellInfo {
    pub fn new(verbose: bool, ascii: bool) -> Self {
        Self {
            conv_slot: SpellConvSlot::default(),
            arena: WordTreeArena::new(),
            foldroot: None,
            foldwcount: 0,
            keeproot: None,
            keepwcount: 0,
            prefroot: None,
            sugtree: false,
            compress_cnt: 0,
            spellbuf: ptr::null_mut(),
            ascii,
            add: false,
            clear_chartab: false,
            region: 0,
            memtot: 0,
            verbose,
            msg_count: 0,
            info: None,
            region_count: 0,
            region_name: [0; 20],
            rep: Vec::new(),
            repsal: Vec::new(),
            sal: Vec::new(),
            sofofr: None,
            sofoto: None,
            nosugfile: false,
            nosplitsugs: false,
            nocompoundsugs: false,
            followup: true,
            collapse: false,
            commonwords: KeyTable::default(),
            sugtime: 0,
            rem_accents: true,
            map: Vec::new(),
            midword: None,
            compmax: 0,
            compminlen: 0,
            compsylmax: 0,
            compoptions: 0,
            comppat: Vec::new(),
            compflags: None,
            nobreak: false,
            syllable: None,
            prefcond: Vec::new(),
            newprefid: 0,
            newcompid: 127,
        }
    }

    pub fn append_info(&mut self, key: &[u8], value: &[u8]) {
        let buf = self.info.get_or_insert_with(Vec::new);
        if !buf.is_empty() {
            buf.push(b'\n');
        }
        buf.extend_from_slice(key);
        buf.push(b' ');
        buf.extend_from_slice(value);
    }

    pub fn find_or_insert_prefcond(&mut self, cond: Option<&[u8]>) -> i32 {
        if let Some(idx) = self
            .prefcond
            .iter()
            .rposition(|existing| existing.as_deref() == cond)
        {
            idx as i32
        } else {
            let idx = self.prefcond.len() as i32;
            self.prefcond.push(cond.map(|b| b.to_vec()));
            idx
        }
    }

    pub fn push_comppat_pair_unique(&mut self, a: &[u8], b: &[u8]) {
        let exists = self
            .comppat
            .as_chunks::<2>()
            .0
            .iter()
            .any(|[left, right]| left.as_slice() == a && right.as_slice() == b);
        if !exists {
            self.comppat.push(a.to_vec());
            self.comppat.push(b.to_vec());
        }
    }
}

#[cfg(test)]
mod spell_models_safe_tests {
    use super::{SalRule, SalTable};
    use std::collections::HashMap;

    #[test]
    fn child_at_finds_entries_and_stays_in_the_tree() {
        for (code, at) in [
            (b'a', Some(0)),
            (b'e', Some(2)),
            (b'z', Some(4)),
            (b'b', None),
        ] {
            assert_eq!(super::child_at(b"acegz", 0, 5, code), at);
        }
        assert_eq!(super::child_at(b"xacegz", 1, 5, b'g'), Some(4));
        assert_eq!(super::child_at(b"", 0, 0, b'a'), None);
        assert_eq!(super::child_at(b"ac", 1, 200, b'c'), None);
        assert_eq!((super::byte_at(b"ac", 2), super::index_at(&[1], 9)), (0, 0));
    }

    #[test]
    fn spell_info_safe_helpers_and_defaults() {
        let mut si = super::SpellInfo::new(true, false);
        assert!(si.verbose);
        assert!(!si.ascii);
        assert!(si.followup);
        assert!(si.rem_accents);
        assert_eq!(si.newcompid, 127);

        si.append_info(b"NAME", b"English");
        assert_eq!(si.info.as_deref(), Some(&b"NAME English"[..]));
        si.append_info(b"VERSION", b"1.0");
        assert_eq!(si.info.as_deref(), Some(&b"NAME English\nVERSION 1.0"[..]));

        assert_eq!(si.find_or_insert_prefcond(None), 0);
        assert_eq!(si.find_or_insert_prefcond(Some(b"[aeiou]")), 1);
        assert_eq!(si.find_or_insert_prefcond(None), 0);
        assert_eq!(si.find_or_insert_prefcond(Some(b"[aeiou]")), 1);
        assert_eq!(si.prefcond.len(), 2);

        si.push_comppat_pair_unique(b"aa", b"bb");
        si.push_comppat_pair_unique(b"aa", b"bb");
        si.push_comppat_pair_unique(b"cc", b"dd");
        assert_eq!(si.comppat.len(), 4);
    }

    #[test]
    fn slang_wordcount_map_class_and_sounddone_behave_safely() {
        let mut s = super::Slang::new();
        assert!(s.name_ptr().is_null());
        assert!(s.fname_ptr().is_null());
        s.set_name_bytes(b"en");
        s.set_fname_bytes(b"/tmp/en.utf-8.spl");
        assert_eq!(s.name_bytes(), b"en");
        assert_eq!(s.fname_bytes(), b"/tmp/en.utf-8.spl");
        assert!(!s.name_ptr().is_null());
        assert!(!s.fname_ptr().is_null());
        assert_eq!(s.sl_compmax, 254);
        assert_eq!(s.sl_compsylmax, 254);
        assert_eq!(s.wordcount(b"hello"), None);

        s.record_wordcount(b"hello", 10);
        assert_eq!(s.wordcount(b"hello"), Some(10));
        s.record_wordcount(b"hello", 250);
        assert_eq!(s.wordcount(b"hello"), Some(260));
        // Saturation at u16::MAX
        s.sl_wordcount.insert(b"max".to_vec(), u16::MAX - 2);
        s.record_wordcount(b"max", 10);
        assert_eq!(s.wordcount(b"max"), Some(u16::MAX));

        s.sl_map_array[b'a' as usize] = i32::from(b'a');
        s.sl_map_hash.insert(0x0101, i32::from(b'a'));
        assert_eq!(s.map_class(i32::from(b'a')), i32::from(b'a'));
        assert_eq!(s.map_class(0x0101), i32::from(b'a'));
        assert_eq!(s.map_class(0x0103), 0);

        assert!(s.record_sounddone(b"HL", 100));
        assert!(!s.record_sounddone(b"HL", 100));
        assert!(!s.record_sounddone(b"HL", 120));
        assert!(s.record_sounddone(b"HL", 80));
        assert!(!s.record_sounddone(b"HL", 90));

        assert!(!s.sl_sal.has_rules());
        assert!(!s.sl_sal.is_sofo());
        s.sl_sal = SalTable::Sofo(HashMap::new());
        assert!(s.sl_sal.has_rules());
        assert!(s.sl_sal.is_sofo());
        s.sl_sal = SalTable::Rules(vec![SalRule {
            lead_w: vec![i32::from(b'A'), 0],
            leadlen: 1,
            oneof_w: Vec::new(),
            rules: Vec::new(),
            to_w: vec![i32::from(b'*')],
        }]);
        assert!(s.sl_sal.has_rules());
        assert!(!s.sl_sal.is_sofo());
    }
}
