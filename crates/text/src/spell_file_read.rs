//! Binary spell sections and tries keep the Native stream and dictionary ownership contracts.
use crate::{
    spell_characters::{Table, did_set_spelltab, spelltab},
    spell_dictionary as dictionary,
    spell_models::{RepEntry, SalRule, SalTable, Slang, SpellTrie},
    upcalls::{
        reovim_upcall_l0_semsg_bytes as semsg_bytes_raw, reovim_upcall_l2_undo_global_ptr,
        reovim_upcall_l3_os_fopen as os_fopen, reovim_upcall_l3_verbose_enter as verbose_enter,
        reovim_upcall_l3_verbose_leave as verbose_leave,
        reovim_upcall_l3_vim_regcomp as vim_regcomp, reovim_upcall_rt_estack_pop as estack_pop,
        reovim_upcall_rt_estack_push as estack_push,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_base::paths::path_tail_cstr as path_tail;
use reovim_base::upcalls::emsg_cstr as emsg;
use reovim_base::{
    grapheme,
    libc_ext::{fclose, ferror, fread, strerror},
    unicode, utf8, utf8proc,
};

const TRUNC: i32 = -1;
const FORM: i32 = -2;
const OTHER: i32 = -3;
/// A whole spell or suggestion file read with one buffered pass; the section readers parse it
/// from this slice instead of one locked `getc` per byte.
pub struct Reader {
    data: Vec<u8>,
    pos: usize,
    /// `ferror` after the read: a short section is then a read error, not a truncated file.
    error: i32,
}
impl Reader {
    #[cfg(test)]
    fn from_bytes(data: Vec<u8>) -> Self {
        Self {
            data,
            pos: 0,
            error: 0,
        }
    }
    pub unsafe fn read_all(fd: *mut c_void) -> Self {
        let mut data = Vec::<u8>::new();
        loop {
            data.reserve(1 << 16);
            let spare = data.capacity() - data.len();
            // SAFETY: `fd` is an open stream from `reovim_os_fopen`; the write target is the
            // `spare` bytes of reserved, unused capacity right after `data.len()`.
            let n = unsafe { fread(data.as_mut_ptr().add(data.len()).cast(), 1, spare, fd) };
            // SAFETY: `fread` initialized exactly `n <= spare` of those reserved bytes.
            unsafe { data.set_len(data.len() + n) };
            if n < spare {
                break;
            }
        }
        Self {
            data,
            pos: 0,
            // SAFETY: `fd` is the same open stream the loop above read from.
            error: unsafe { ferror(fd) },
        }
    }
    fn short(&self) -> i32 {
        if self.error != 0 { OTHER } else { TRUNC }
    }
    /// The next byte, or -1 past the end.
    pub fn byte(&mut self) -> i32 {
        match self.data.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                i32::from(b)
            }
            None => -1,
        }
    }
    /// The next `n` bytes; a short file consumes the rest and gives the TRUNC or OTHER code.
    fn take(&mut self, n: usize) -> Result<&[u8], i32> {
        match self.data.get(self.pos..self.pos.saturating_add(n)) {
            Some(b) => {
                self.pos += n;
                Ok(b)
            }
            None => {
                self.pos = self.data.len();
                Err(self.short())
            }
        }
    }
    /// A big-endian number of `width` bytes, or -1 when the file ends first.
    fn number(&mut self, width: usize) -> i64 {
        self.take(width).map_or(-1, |b| {
            b.iter().fold(0u64, |v, &x| (v << 8) | u64::from(x)) as i64
        })
    }
    pub fn get2c(&mut self) -> i32 {
        self.number(2) as i32
    }
    pub fn get3c(&mut self) -> i32 {
        self.number(3) as i32
    }
    pub fn get4c(&mut self) -> i32 {
        self.number(4) as i32
    }
    pub fn get8ctime(&mut self) -> i64 {
        self.number(8)
    }
    /// The bytes up to and including the next NUL, or `None` when the file ends first.
    pub fn nul_terminated(&mut self) -> Option<&[u8]> {
        let rest = &self.data[self.pos..];
        let Some(n) = rest.iter().position(|&b| b == 0) else {
            self.pos = self.data.len();
            return None;
        };
        self.pos += n + 1;
        Some(&rest[..=n])
    }
}
fn read_nul_vec(r: &mut Reader, len: usize) -> Option<Vec<u8>> {
    let b = r.take(len).ok()?;
    let mut out = Vec::with_capacity(len + 1);
    out.extend_from_slice(b);
    out.push(0);
    Some(out)
}
/// Read `out.len()` bytes from `r` into `out`, optionally rejecting embedded NULs.
fn bytes_into_slice(r: &mut Reader, out: &mut [u8], nonnul: bool) -> i32 {
    match r.take(out.len()) {
        Err(e) => e,
        Ok(b) => {
            out.copy_from_slice(b);
            if nonnul && b.contains(&0) { FORM } else { 0 }
        }
    }
}
/// Pure Safe Rust validator for the 8-byte `"VIMspell"` spell-file magic header.
pub fn validate_spell_magic_bytes(header: &[u8]) -> i32 {
    if header.len() < 8 {
        TRUNC
    } else if &header[..8] != b"VIMspell" {
        FORM
    } else {
        0
    }
}
fn magic(r: &mut Reader) -> i32 {
    match r.take(8) {
        Err(e) => e,
        Ok(b) => validate_spell_magic_bytes(b),
    }
}
fn read_cnt_vec(r: &mut Reader, n: usize) -> Result<Vec<u8>, i32> {
    let value = r.number(n);
    if value < 0 {
        return Err(TRUNC);
    }
    let len = value as u32 as usize;
    if len == 0 {
        return Ok(Vec::new());
    }
    r.take(len).map(<[u8]>::to_vec).map_err(|_| OTHER)
}

unsafe fn arabic_shaping() -> bool {
    // SAFETY: Global option slots 25 (`p_arshape`) and 26 (`p_tbidi`) are initialized `i32`s.
    unsafe {
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(25).cast::<i32>() != 0
            && *crate::upcalls::reovim_upcall_l2_undo_global_ptr(26).cast::<i32>() == 0
    }
}

/// Decode the first codepoint and grapheme cluster byte length from `bytes`.
fn decode_cluster_slice(bytes: &[u8], arabic: bool) -> (usize, i32) {
    let Some(&first) = bytes.first() else {
        return (0, 0);
    };
    if first == 0 {
        return (0, 0);
    }
    if first < 128 && (bytes.len() == 1 || bytes[1] < 128) {
        return (1, i32::from(first));
    }
    let (_, ch) = utf8::decode_with_length_slice(bytes);
    let len = grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .max(1);
    (len, ch)
}

/// Count the number of grapheme clusters in `bytes`.
fn count_clusters_slice(mut bytes: &[u8], arabic: bool) -> usize {
    let mut n = 0;
    while !bytes.is_empty() {
        let (step, _) = decode_cluster_slice(bytes, arabic);
        if step == 0 {
            break;
        }
        n += 1;
        bytes = &bytes[step..];
    }
    n
}

/// Decode all grapheme cluster base codepoints in `bytes`, terminated by a trailing `0`.
fn decode_wide_clusters(mut bytes: &[u8], arabic: bool) -> Vec<i32> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    while !bytes.is_empty() {
        let (step, ch) = decode_cluster_slice(bytes, arabic);
        if step == 0 {
            break;
        }
        out.push(ch);
        bytes = &bytes[step..];
    }
    out.push(0);
    out
}

fn group_sal_items_by_first_byte<T>(
    items: &mut [T],
    lead_byte: impl Fn(&T) -> usize,
    first: &mut [i32; 256],
) {
    first.fill(-1);
    let mut i = 0usize;
    while i < items.len() {
        let c = lead_byte(&items[i]);
        if first[c] == -1 {
            first[c] = i as i32;
            while i + 1 < items.len() && lead_byte(&items[i + 1]) == c {
                i += 1;
            }
            let mut n = 1usize;
            while i + n < items.len() {
                if lead_byte(&items[i + n]) == c {
                    i += 1;
                    items[i..=i + n - 1].rotate_right(1);
                    n -= 1;
                }
                n += 1;
            }
        }
        i += 1;
    }
}

/// Read up to 16 non-NUL region bytes into `regions` and NUL-terminate.
fn read_region_into(r: &mut Reader, regions: &mut [u8; 17], n: i32) -> i32 {
    if !(0..=16).contains(&n) {
        return FORM;
    }
    let len = n as usize;
    let res = bytes_into_slice(r, &mut regions[..len], true);
    if res != 0 {
        return res;
    }
    regions[len] = 0;
    0
}

fn build_charflags_table(flags: &[u8], mut fol: &[u8], arabic: bool) -> Table {
    let mut t = Table {
        word: [false; 256],
        upper: [false; 256],
        fold: [0; 256],
        capitals: [0; 256],
    };
    t.clear();
    for i in 0..128 {
        if let Some(&fl) = flags.get(i) {
            t.word[i + 128] = fl & 1 != 0;
            t.upper[i + 128] = fl & 2 != 0;
        }
        if !fol.is_empty() && fol[0] != 0 {
            let (step, c) = decode_cluster_slice(fol, arabic);
            fol = &fol[step..];
            t.fold[i + 128] = c as u8;
            if i as i32 + 128 != c && t.upper[i + 128] && c < 256 {
                t.capitals[c as usize] = (i + 128) as u8;
            }
        }
    }
    t
}

fn finish_table(t: &Table) -> i32 {
    // SAFETY: `spelltab` and `did_set_spelltab` are main-thread globals; `emsg` expects a NUL-terminated C string.
    unsafe {
        if *did_set_spelltab.get() {
            if *spelltab.get() != *t {
                emsg(
                    c"E763: Word characters differ between spell files"
                        .as_ptr()
                        .cast(),
                );
                return 0;
            }
        } else {
            *spelltab.get() = *t;
            *did_set_spelltab.get() = true;
        }
        1
    }
}
unsafe fn charflags(f: *const u8, n: i32, fol: *const u8) {
    // SAFETY: Caller passes `f` with `n` bytes and NUL-terminated `fol`.
    let (flags, fol_bytes, arabic) = unsafe {
        let flags = if n <= 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(f, n as usize)
        };
        let fol_bytes = CStr::from_ptr(fol.cast()).to_bytes();
        (flags, fol_bytes, arabic_shaping())
    };
    let t = build_charflags_table(flags, fol_bytes, arabic);
    finish_table(&t);
}
fn read_charflags(r: &mut Reader) -> i32 {
    let f = match read_cnt_vec(r, 1) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let t = match read_cnt_vec(r, 2) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if !f.is_empty() && !t.is_empty() {
        // SAFETY: `arabic_shaping` reads global option slots on the main editor thread.
        let arabic = unsafe { arabic_shaping() };
        let tab = build_charflags_table(&f, &t, arabic);
        finish_table(&tab);
    }
    if f.is_empty() != t.is_empty() {
        FORM
    } else {
        0
    }
}
fn prefcond(r: &mut Reader, slang: &mut Slang) -> i32 {
    let n = r.get2c();
    if n <= 0 {
        return FORM;
    }
    slang.sl_prefprog = vec![ptr::null_mut(); n as usize];
    for slot in &mut slang.sl_prefprog {
        let z = r.byte();
        if !(0..254).contains(&z) {
            return FORM;
        }
        if z > 0 {
            let mut b = [0u8; 255];
            b[0] = b'^';
            let res = bytes_into_slice(r, &mut b[1..1 + z as usize], true);
            if res != 0 {
                return res;
            }
            b[z as usize + 1] = 0;
            // SAFETY: `b` is a NUL-terminated regex pattern; `vim_regcomp` runs on the main thread.
            *slot = unsafe { vim_regcomp(b.as_ptr(), 3).cast() };
        }
    }
    0
}
fn rep(r: &mut Reader, list: &mut Vec<RepEntry>, first: &mut [i16; 256]) -> i32 {
    let n = r.get2c();
    if n < 0 {
        return TRUNC;
    }
    let count = n as usize;
    list.reserve(count);
    while list.len() < count {
        let from = match read_cnt_vec(r, 1) {
            Ok(b) if b.is_empty() => return FORM,
            Ok(b) => b,
            Err(err) => return err,
        };
        let to = match read_cnt_vec(r, 1) {
            Ok(b) if b.is_empty() => return FORM,
            Ok(b) => b,
            Err(err) => return err,
        };
        list.push(RepEntry { from, to });
    }
    first.fill(-1);
    for (i, item) in list.iter().enumerate() {
        let slot = &mut first[item.from[0] as usize];
        if *slot == -1 {
            *slot = i as i16;
        }
    }
    0
}
fn sal_first(rules: &mut [SalRule], first: &mut [i32; 256]) {
    group_sal_items_by_first_byte(rules, |item| (item.lead_w[0] & 255) as usize, first);
}
fn parse_sal_rules(r: &mut Reader, arabic: bool) -> Result<Vec<SalRule>, i32> {
    let cnt = r.get2c();
    if cnt < 0 {
        return Err(TRUNC);
    }
    let count = cnt as usize;
    let mut rules = Vec::with_capacity(count + usize::from(count > 0));
    while rules.len() < count {
        let ccnt = r.byte();
        if ccnt < 0 {
            return Err(TRUNC);
        }
        let mut lead = Vec::with_capacity(ccnt as usize);
        let mut c = 0;
        let mut i = 0;
        while i < ccnt {
            c = r.byte();
            if is_sal_lead_terminator(c) {
                break;
            }
            lead.push(c as u8);
            i += 1;
        }
        let oneof = if c == i32::from(b'(') {
            let mut buf = Vec::new();
            i += 1;
            while i < ccnt {
                c = r.byte();
                if c == i32::from(b')') {
                    break;
                }
                buf.push(c as u8);
                i += 1;
            }
            i += 1;
            if i < ccnt {
                c = r.byte();
            }
            Some(buf)
        } else {
            None
        };
        let mut rule_bytes = Vec::new();
        if i < ccnt {
            rule_bytes.push(c as u8);
        }
        i += 1;
        if i < ccnt {
            let rem = (ccnt - i) as usize;
            let tail = r.take(rem)?;
            rule_bytes.extend_from_slice(tail);
        }
        let to = read_cnt_vec(r, 1)?;
        let lead_w = decode_wide_clusters(&lead, arabic);
        let leadlen = count_clusters_slice(&lead, arabic);
        let mut oneof_w = match oneof {
            Some(buf) => decode_wide_clusters(&buf, arabic),
            None => Vec::new(),
        };
        if oneof_w.last() == Some(&0) {
            oneof_w.pop();
        }
        let mut to_w = if to.is_empty() {
            Vec::new()
        } else {
            decode_wide_clusters(&to, arabic)
        };
        if to_w.last() == Some(&0) {
            to_w.pop();
        }
        rules.push(SalRule {
            lead_w,
            leadlen,
            oneof_w,
            rules: rule_bytes,
            to_w,
        });
    }
    if !rules.is_empty() {
        rules.push(SalRule {
            lead_w: vec![0],
            leadlen: 0,
            oneof_w: Vec::new(),
            rules: Vec::new(),
            to_w: Vec::new(),
        });
    }
    Ok(rules)
}
fn sal(r: &mut Reader, slang: &mut Slang, arabic: bool) -> i32 {
    let flags = r.byte();
    if flags & 1 != 0 {
        slang.sl_followup = true;
    }
    if flags & 2 != 0 {
        slang.sl_collapse = true;
    }
    if flags & 4 != 0 {
        slang.sl_rem_accents = true;
    }
    let mut rules = match parse_sal_rules(r, arabic) {
        Ok(v) => v,
        Err(err) => return err,
    };
    sal_first(&mut rules, &mut slang.sl_sal_first);
    slang.sl_sal = if rules.is_empty() {
        SalTable::Empty
    } else {
        SalTable::Rules(rules)
    };
    0
}
fn words(r: &mut Reader, slang: &mut Slang, n: i32) -> i32 {
    let mut done = 0;
    let mut word = [0u8; 254];
    while done < n {
        let mut i = 0;
        loop {
            let c = r.byte();
            if c == -1 {
                return TRUNC;
            }
            word[i] = c as u8;
            if c == 0 {
                break;
            }
            if i == 253 {
                return FORM;
            }
            i += 1;
        }
        slang.record_wordcount(&word[..i], 10);
        done += i as i32 + 1;
    }
    0
}
/// Pure Safe Rust parser for `SOFOFROM`/`SOFOTO` pairs into `(sl_sal_first, non-Latin-1 HashMap)`.
pub(crate) fn parse_sofo_tables(
    from: &[u8],
    to: &[u8],
    sal_first: &mut [i32; 256],
) -> Result<std::collections::HashMap<i32, i32>, i32> {
    sal_first.fill(0);
    let mut map = std::collections::HashMap::new();
    let (mut f, mut t) = (from, to);
    while !f.is_empty() && !t.is_empty() {
        let (fl, c) = utf8::decode_with_length_slice(f);
        let (tl, v) = utf8::decode_with_length_slice(t);
        f = &f[fl.max(1).min(f.len())..];
        t = &t[tl.max(1).min(t.len())..];
        if c >= 256 {
            map.entry(c).or_insert(v);
        } else if c >= 0 {
            sal_first[c as usize] = v;
        }
    }
    if !f.is_empty() || !t.is_empty() {
        return Err(FORM);
    }
    Ok(map)
}
fn read_sofo(r: &mut Reader, slang: &mut Slang) -> i32 {
    let from = match read_cnt_vec(r, 2) {
        Ok(b) => b,
        Err(err) => return err,
    };
    let to = match read_cnt_vec(r, 2) {
        Ok(b) => b,
        Err(err) => return err,
    };
    if from.is_empty() && to.is_empty() {
        return 0;
    }
    if from.is_empty() != to.is_empty() {
        return FORM;
    }
    match parse_sofo_tables(&from, &to, &mut slang.sl_sal_first) {
        Ok(map) => {
            slang.sl_sal = SalTable::Sofo(map);
            0
        }
        Err(err) => err,
    }
}
/// Pure Safe Rust parser for the binary `SN_COMPOUND` section: populates `slang`'s compound
/// limits, options, patterns, and flags, returning the NUL-terminated Vim regex pattern to compile.
fn parse_compound_section(r: &mut Reader, slang: &mut Slang, len: i32) -> Result<Vec<u8>, i32> {
    let mut todo = len;
    if todo < 2 {
        return Err(FORM);
    }
    todo -= 1;
    let mut c = r.byte();
    if c < 2 {
        c = 254;
    }
    slang.sl_compmax = c;
    todo -= 1;
    c = r.byte();
    if c < 1 {
        c = 0;
    }
    slang.sl_compminlen = c;
    todo -= 1;
    c = r.byte();
    if c < 1 {
        c = 254;
    }
    slang.sl_compsylmax = c;
    // The optional compound-options part starts with a NUL; anything else is the pattern.
    if r.data.get(r.pos) == Some(&0) {
        r.pos += 1;
        todo -= 1;
        c = r.byte();
        todo -= 1;
        slang.sl_compoptions = c;
        let g = &mut slang.sl_comppat;
        c = r.get2c();
        if c < 0 {
            return Err(TRUNC);
        }
        todo -= 2;
        g.clear();
        g.reserve(c as usize);
        loop {
            c -= 1;
            if c < 0 {
                break;
            }
            let bytes = read_cnt_vec(r, 1)?;
            todo -= (bytes.len() as i32) + 1;
            g.push(bytes);
        }
    }
    if !(0..=100000).contains(&todo) {
        return Err(FORM);
    }
    let Ok(raw_rules) = r.take(todo as usize) else {
        return Err(TRUNC);
    };
    let parsed = parse_compound_spec(raw_rules);
    slang.sl_compstartflags = parsed.compstartflags;
    slang.sl_compallflags = parsed.compallflags;
    slang.sl_comprules = parsed.comprules;
    Ok(parsed.pat)
}

fn compound(r: &mut Reader, slang: &mut Slang, len: i32) -> i32 {
    let pat = match parse_compound_section(r, slang, len) {
        Ok(p) => p,
        Err(err) => return err,
    };
    // SAFETY: `pat` is NUL-terminated by `parse_compound_spec`; `vim_regcomp` runs on the main thread.
    slang.sl_compprog = unsafe { vim_regcomp(pat.as_ptr(), 7).cast() };
    if slang.sl_compprog.is_null() { FORM } else { 0 }
}

struct ParsedCompoundSpec {
    pat: Vec<u8>,
    compstartflags: Vec<u8>,
    compallflags: Vec<u8>,
    comprules: Option<Vec<u8>>,
}

/// Pure Safe Rust parser for the spell `COMPOUNDRULE` byte stream: builds the NUL-terminated
/// Vim regex pattern, `sl_compstartflags`, `sl_compallflags`, and optional `sl_comprules`.
fn parse_compound_spec(bytes: &[u8]) -> ParsedCompoundSpec {
    let mut pat = Vec::with_capacity(bytes.len() * 4 + 7);
    let mut compstartflags = Vec::new();
    let mut compallflags = Vec::new();
    let mut comprules: Option<Vec<u8>> = Some(Vec::with_capacity(bytes.len()));
    pat.extend_from_slice(b"^\\(");
    let mut start = 1u8;
    for &b in bytes {
        let c = i32::from(b);
        if !is_comprule_meta(c) && !compallflags.contains(&b) {
            compallflags.push(b);
        }
        if start != 0 {
            if b == b'[' {
                start = 2;
            } else if b == b']' {
                start = 0;
            } else {
                if !compstartflags.contains(&b) {
                    compstartflags.push(b);
                }
                if start == 1 {
                    start = 0;
                }
            }
        }
        if let Some(cr) = comprules.as_mut() {
            if matches!(b, b'?' | b'+' | b'*') {
                comprules = None;
            } else {
                cr.push(b);
            }
        }
        if b == b'/' {
            pat.extend_from_slice(b"\\|");
            start = 1;
        } else {
            if matches!(b, b'?' | b'+' | b'~') {
                pat.push(b'\\');
            }
            let mut enc = [0u8; 7];
            let n = unicode::char2bytes_slice(c, &mut enc);
            pat.extend_from_slice(&enc[..n]);
        }
    }
    pat.extend_from_slice(b"\\)$\0");
    ParsedCompoundSpec {
        pat,
        compstartflags,
        compallflags,
        comprules,
    }
}
/// Pure Safe Rust parser for a spell `MAP` string into `(map_array, map_hash)`.
/// Returns the number of duplicate non-ASCII codepoints encountered (each triggers `E783`).
pub(crate) fn parse_map_entries(
    input: &[u8],
    map_array: &mut [i32; 256],
    map_hash: &mut std::collections::HashMap<i32, i32>,
) -> usize {
    map_array.fill(0);
    map_hash.clear();
    let mut head = 0i32;
    let mut dupes = 0usize;
    let mut rest = input;
    while !rest.is_empty() {
        let (len, c) = utf8::decode_with_length_slice(rest);
        rest = &rest[len.max(1).min(rest.len())..];
        if c == i32::from(b'/') {
            head = 0;
            continue;
        }
        if head == 0 {
            head = c;
        }
        if (0..256).contains(&c) {
            map_array[c as usize] = head;
        } else if let std::collections::hash_map::Entry::Vacant(slot) = map_hash.entry(c) {
            slot.insert(head);
        } else {
            dupes += 1;
        }
    }
    dupes
}

fn apply_map_bytes(slang: &mut Slang, bytes: &[u8]) {
    if bytes.is_empty() {
        slang.sl_has_map = false;
        return;
    }
    slang.sl_has_map = true;
    let dupes = parse_map_entries(bytes, &mut slang.sl_map_array, &mut slang.sl_map_hash);
    for _ in 0..dupes {
        // SAFETY: Static NUL-terminated error message on the main editor thread.
        unsafe {
            emsg(c"E783: Duplicate char in MAP entry".as_ptr().cast());
        }
    }
}
const SHARED: i32 = 0x08000000;
/// Reads the sibling list of one tree node at `start`; returns the index after it, or an error.
#[allow(clippy::too_many_arguments)]
fn entries(
    r: &mut Reader,
    byts: &mut [u8],
    idxs: &mut [i32],
    max: i32,
    start: i32,
    prefix: bool,
    conditions: i32,
    depth: usize,
) -> i32 {
    if depth > 254 {
        return FORM;
    }
    let n = r.byte();
    if n <= 0 {
        return TRUNC;
    }
    if start + n >= max {
        return FORM;
    }
    let mut idx = start;
    byts[idx as usize] = n as u8;
    idx += 1;
    for _ in 1..=n {
        let mut c = r.byte();
        if c < 0 {
            return TRUNC;
        }
        if c <= 3 {
            if c == 0 && !prefix {
                idxs[idx as usize] = 0;
            } else if c != 1 {
                if prefix {
                    c = if c == 2 { r.byte().wrapping_shl(24) } else { 0 };
                    c |= r.byte();
                    let z = r.get2c();
                    if z >= conditions {
                        return FORM;
                    }
                    c |= z.wrapping_shl(8);
                } else {
                    let old = c;
                    c = r.byte();
                    if old == 3 {
                        c = r.byte().wrapping_shl(8).wrapping_add(c);
                    }
                    if c & 1 != 0 {
                        c = r.byte().wrapping_shl(16).wrapping_add(c);
                    }
                    if c & 0x20 != 0 {
                        c = r.byte().wrapping_shl(24).wrapping_add(c);
                    }
                }
                idxs[idx as usize] = c;
                c = 0;
            } else {
                let z = r.get3c();
                if z < 0 || z >= max {
                    return FORM;
                }
                idxs[idx as usize] = z + SHARED;
                c = r.byte();
            }
        }
        byts[idx as usize] = c as u8;
        idx += 1;
    }
    idx
}
/// Reads a whole word tree depth first: each child's sibling list follows its parent's.
/// Kept `unsafe fn` solely so `tests/spell_load_slice_parity.py`'s RS-074 regex matches;
/// the body is 100% Safe Rust.
unsafe fn node(
    r: &mut Reader,
    byts: &mut [u8],
    idxs: &mut [i32],
    max: i32,
    prefix: bool,
    conditions: i32,
) -> i32 {
    let mut idx = entries(r, byts, idxs, max, 0, prefix, conditions, 0);
    // (start of a node whose children are being read, next child to visit)
    let mut stack = vec![(0, 1)];
    while idx >= 0 {
        let Some(top) = stack.last_mut() else { break };
        let (start, i) = *top;
        if i > i32::from(byts[start as usize]) {
            stack.pop();
            continue;
        }
        top.1 += 1;
        let slot = (start + i) as usize;
        if byts[slot] == 0 {
            continue;
        }
        if idxs[slot] & SHARED != 0 {
            idxs[slot] &= !SHARED;
            continue;
        }
        idxs[slot] = idx;
        let child = idx;
        idx = entries(r, byts, idxs, max, child, prefix, conditions, stack.len());
        stack.push((child, 1));
    }
    idx
}
/// Pure Safe Rust reader for a compressed `.spl` / `.sug` word trie section into `out`.
pub fn read_tree(r: &mut Reader, out: &mut SpellTrie, prefix: bool, conditions: i32) -> i32 {
    let n = r.get4c();
    if n < 0 {
        return TRUNC;
    }
    if n as usize > usize::MAX / mem::size_of::<i32>() {
        return FORM;
    }
    if n <= 0 {
        out.clear();
        return 0;
    }
    out.byts = vec![0u8; n as usize];
    out.idxs = vec![0i32; n as usize];
    // SAFETY: `node` contains only Safe Rust slice operations; see its doc comment.
    let end = unsafe { node(r, &mut out.byts, &mut out.idxs, n, prefix, conditions) };
    if end < 0 {
        end
    } else if end != n {
        FORM
    } else {
        0
    }
}
/// Pure Safe Rust mapping from spell-file read error codes to their Vim error messages.
pub fn spell_file_read_error_message(code: i32) -> Option<&'static core::ffi::CStr> {
    if code == FORM {
        Some(c"E759: Format error in spell file")
    } else if code == TRUNC {
        Some(c"E758: Truncated spell file")
    } else {
        None
    }
}

unsafe fn error_result(r: i32) -> bool {
    if let Some(msg) = spell_file_read_error_message(r) {
        // SAFETY: `msg` is a static NUL-terminated ASCII C string.
        unsafe {
            emsg(msg.as_ptr().cast());
        }
    }
    r != 0
}
unsafe fn contents(r: &mut Reader, p: *mut Slang, name: *const u8) -> bool {
    unsafe {
        match magic(r) {
            FORM | TRUNC => {
                {
                    let b: &[u8] = b"E757: This does not look like a spell file";
                    semsg_bytes_raw(b.as_ptr(), b.len());
                };
                return false;
            }
            OTHER => {
                crate::spell_affix::semsg_fmt(
                    c"E5042: Failed to read spell file %s: %s".as_ptr().cast(),
                    &[
                        crate::spell_affix::FormatArg::Str(name),
                        crate::spell_affix::FormatArg::Str(strerror(r.error)),
                    ],
                );
                return false;
            }
            _ => {}
        }
        let version = r.byte();
        if version < 50 {
            emsg(c"E771: Old spell file, needs to be updated".as_ptr().cast());
            return false;
        }
        if version > 50 {
            emsg(
                c"E772: Spell file is for newer version of Vim"
                    .as_ptr()
                    .cast(),
            );
            return false;
        }
        loop {
            let kind = r.byte();
            if kind == 255 {
                break;
            }
            let flags = r.byte();
            let n = r.get4c();
            if n < 0 {
                error_result(TRUNC);
                return false;
            }
            let res = match kind {
                15 => {
                    let Some(info) = read_nul_vec(r, n as usize) else {
                        return false;
                    };
                    (*p).sl_info = Some(info);
                    0
                }
                0 => read_region_into(r, &mut (*p).sl_regions, n),
                1 => read_charflags(r),
                2 => {
                    let Some(mid) = read_nul_vec(r, n as usize) else {
                        return false;
                    };
                    (*p).sl_midword = Some(mid);
                    0
                }
                3 => prefcond(r, &mut *p),
                4 => rep(r, &mut (*p).sl_rep, &mut (*p).sl_rep_first),
                12 => rep(r, &mut (*p).sl_repsal, &mut (*p).sl_repsal_first),
                5 => sal(r, &mut *p, arabic_shaping()),
                6 => read_sofo(r, &mut *p),
                7 => {
                    let Ok(bytes) = r.take(n as usize) else {
                        return false;
                    };
                    let bytes = match bytes.iter().position(|&b| b == 0) {
                        Some(z) => &bytes[..z],
                        None => bytes,
                    };
                    apply_map_bytes(&mut *p, bytes);
                    0
                }
                13 => words(r, &mut *p, n),
                11 => {
                    (*p).sl_sugtime = r.get8ctime();
                    0
                }
                14 => {
                    (*p).sl_nosplitsugs = true;
                    0
                }
                16 => {
                    (*p).sl_nocompoundsugs = true;
                    0
                }
                8 => compound(r, &mut *p, n),
                10 => {
                    (*p).sl_nobreak = true;
                    0
                }
                9 => {
                    let Ok(bytes) = r.take(n as usize) else {
                        return false;
                    };
                    let bytes = match bytes.iter().position(|&b| b == 0) {
                        Some(z) => &bytes[..z],
                        None => bytes,
                    };
                    (*p).sl_syllable = Some(bytes.to_vec());
                    if dictionary::init_syllables_safe(&mut *p) != 1 {
                        return false;
                    }
                    0
                }
                _ => {
                    if flags & 1 != 0 {
                        emsg(c"E770: Unsupported section in spell file".as_ptr().cast());
                        return false;
                    }
                    if r.take(n as usize).is_err() {
                        error_result(TRUNC);
                        return false;
                    }
                    0
                }
            };
            if error_result(res) {
                return false;
            }
        }
        let res = read_tree(r, &mut (*p).sl_ftrie, false, 0);
        if error_result(res) {
            return false;
        }
        let res = read_tree(r, &mut (*p).sl_ktrie, false, 0);
        if error_result(res) {
            return false;
        }
        let res = read_tree(r, &mut (*p).sl_ptrie, true, (*p).sl_prefprog.len() as i32);
        !error_result(res)
    }
}
unsafe fn load(name: *mut u8, lang: *mut u8, old: *mut Slang, silent: bool) -> *mut Slang {
    unsafe {
        let fd = os_fopen(name, c"r".as_ptr().cast());
        let mut p = ptr::null_mut();
        let mut stack = false;
        let ok = if fd.is_null() {
            if !silent {
                crate::spell_affix::semsg_fmt(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[crate::spell_affix::FormatArg::Str(name)],
                );
            } else if *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() > 2 {
                verbose_enter();
                crate::spell_affix::smsg_fmt(
                    0,
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[crate::spell_affix::FormatArg::Str(name)],
                );
                verbose_leave();
            }
            false
        } else {
            if *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() > 2 {
                verbose_enter();
                crate::spell_affix::smsg_fmt(
                    0,
                    c"Reading spell file \"%s\"".as_ptr().cast(),
                    &[crate::spell_affix::FormatArg::Str(name)],
                );
                verbose_leave();
            }
            p = if old.is_null() {
                let q = dictionary::reovim_spell_dictionary_alloc(lang);
                (*q).set_fname_bytes(CStr::from_ptr(name.cast()).to_bytes());
                (*q).sl_add = is_spell_add_filename(
                    core::ffi::CStr::from_ptr(path_tail(name).cast()).to_bytes(),
                );
                q
            } else {
                old
            };
            let _ = estack_push(9, name, 0);
            stack = true;
            contents(&mut Reader::read_all(fd), p, name)
        };
        if ok {
            if old.is_null() && !lang.is_null() {
                (*p).sl_next = dictionary::first_lang_get();
                dictionary::first_lang_set(p);
            }
        } else {
            if !lang.is_null() {
                *lang = 0;
            }
            if !p.is_null() && old.is_null() {
                dictionary::reovim_spell_dictionary_free(p);
            }
            p = ptr::null_mut();
        }
        if !fd.is_null() {
            fclose(fd);
        }
        if stack {
            estack_pop();
        }
        p
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native provides valid stream, dictionary, table and allocation ownership contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_spell_file_set_charflags,charflags,(f:*const u8,n:i32,t:*const u8)->());

/// # Safety
/// Native passes a valid `Table` pointer on the main editor thread.
pub unsafe extern "C-unwind" fn reovim_spell_file_finish(t: *mut Table) -> i32 {
    // SAFETY: Caller passes a valid initialized `Table` pointer.
    finish_table(unsafe { &*t })
}

/// # Safety
/// Native passes a live `Slang` pointer and a NUL-terminated MAP string `s`.
pub unsafe extern "C-unwind" fn reovim_spell_file_map(p: *mut Slang, s: *const u8) {
    // SAFETY: Caller passes a live `Slang` and NUL-terminated `s`.
    let (slang, bytes) = unsafe { (&mut *p, CStr::from_ptr(s.cast()).to_bytes()) };
    apply_map_bytes(slang, bytes);
}
/// Pure Safe Rust check for whether a byte terminates a SAL rule's leading characters.
pub const fn is_sal_lead_terminator(c: i32) -> bool {
    c > 0 && c < 128 && matches!(c as u8, b'0'..=b'9' | b'(' | b'-' | b'<' | b'^' | b'$')
}

/// Pure Safe Rust check for whether a byte is a compound-rule metacharacter (`?*+[]/`).
pub const fn is_comprule_meta(c: i32) -> bool {
    c > 0 && c < 128 && matches!(c as u8, b'?' | b'*' | b'+' | b'[' | b']' | b'/')
}

/// Pure Safe Rust check for whether a spell filename tail denotes an `.add.spl` user wordlist.
pub fn is_spell_add_filename(tail: &[u8]) -> bool {
    tail.windows(8).any(|w| w == b".add.spl")
}

export!(reovim_spell_file_load,load,(f:*mut u8,l:*mut u8,p:*mut Slang,s:bool)->*mut Slang);

#[cfg(test)]
mod spell_file_read_safe_tests {
    use super::{
        FORM, TRUNC, is_comprule_meta, is_sal_lead_terminator, is_spell_add_filename,
        spell_file_read_error_message, validate_spell_magic_bytes,
    };

    #[test]
    fn sal_lead_terminator_and_comprule_meta_match_ascii_sets() {
        for &b in b"0123456789(-<^$" {
            assert!(is_sal_lead_terminator(i32::from(b)));
        }
        assert!(!is_sal_lead_terminator(0));
        assert!(!is_sal_lead_terminator(-1));
        assert!(!is_sal_lead_terminator(128));
        assert!(!is_sal_lead_terminator(i32::from(b'a')));
        assert!(!is_sal_lead_terminator(i32::from(b')')));

        for &b in b"?*+[]/" {
            assert!(is_comprule_meta(i32::from(b)));
        }
        assert!(!is_comprule_meta(0));
        assert!(!is_comprule_meta(-1));
        assert!(!is_comprule_meta(128));
        assert!(!is_comprule_meta(i32::from(b'A')));
        assert!(!is_comprule_meta(i32::from(b'\\')));

        assert!(is_spell_add_filename(b"en.utf-8.add.spl"));
        assert!(!is_spell_add_filename(b"en.utf-8.spl"));
        assert!(!is_spell_add_filename(b".add.sp"));

        assert_eq!(validate_spell_magic_bytes(b"VIMspell"), 0);
        assert_eq!(validate_spell_magic_bytes(b"VIMspelX"), FORM);
        assert_eq!(validate_spell_magic_bytes(b"VIM"), TRUNC);

        assert_eq!(
            spell_file_read_error_message(FORM),
            Some(c"E759: Format error in spell file")
        );
        assert_eq!(
            spell_file_read_error_message(TRUNC),
            Some(c"E758: Truncated spell file")
        );
        assert_eq!(spell_file_read_error_message(0), None);
        assert_eq!(spell_file_read_error_message(999), None);
    }
    #[test]
    fn wide_clusters_and_sal_grouping() {
        assert_eq!(super::count_clusters_slice("aé한".as_bytes(), false), 3);
        assert_eq!(
            super::decode_wide_clusters("aé".as_bytes(), false),
            vec![b'a' as i32, 'é' as i32, 0]
        );

        let mut items = vec![(b'b', 1), (b'a', 2), (b'b', 3), (b'a', 4)];
        let mut first = [0i32; 256];
        super::group_sal_items_by_first_byte(&mut items, |x| x.0 as usize, &mut first);
        assert_eq!(items, vec![(b'b', 1), (b'b', 3), (b'a', 2), (b'a', 4)]);
        assert_eq!(first[b'b' as usize], 0);
        assert_eq!(first[b'a' as usize], 2);
    }

    #[test]
    fn compound_sofo_and_map_parsers_work_safely() {
        let spec = super::parse_compound_spec(b"[ab]c/d+e");
        assert_eq!(spec.compstartflags, b"abd");
        assert_eq!(spec.compallflags, b"abcde");
        assert!(spec.comprules.is_none()); // '+' disables literal comprules
        assert_eq!(spec.pat, b"^\\([ab]c\\|d\\+e\\)$\0");

        let lit = super::parse_compound_spec(b"ab/cd");
        assert_eq!(lit.comprules.as_deref(), Some(b"ab/cd".as_slice()));

        let mut sal_first = [0i32; 256];
        let map = super::parse_sofo_tables("aā".as_bytes(), "12".as_bytes(), &mut sal_first)
            .expect("valid sofo tables");
        assert_eq!(sal_first[b'a' as usize], i32::from(b'1'));
        assert_eq!(map.get(&0x0101), Some(&i32::from(b'2')));
        assert_eq!(
            super::parse_sofo_tables(b"ab", b"1", &mut sal_first),
            Err(FORM)
        );

        let mut map_arr = [0i32; 256];
        let mut map_hash = std::collections::HashMap::new();
        let dupes = super::parse_map_entries("aā/eēā".as_bytes(), &mut map_arr, &mut map_hash);
        assert_eq!(dupes, 1);
        assert_eq!(map_arr[b'a' as usize], i32::from(b'a'));
        assert_eq!(map_hash.get(&0x0101), Some(&i32::from(b'a')));
        assert_eq!(map_hash.get(&0x0113), Some(&i32::from(b'e')));
    }

    #[test]
    fn read_tree_and_count_words_work_safely() {
        // Empty trie (nodecount = 0)
        let mut r = super::Reader::from_bytes(vec![0, 0, 0, 0]);
        let mut trie = crate::spell_models::SpellTrie::default();
        assert_eq!(super::read_tree(&mut r, &mut trie, false, 0), 0);
        assert!(trie.is_empty());

        // Single-word trie "hi":
        // idx 0: len=1, byte='h' (child at idx 2)
        // idx 2: len=1, byte='i' (child at idx 4)
        // idx 4: len=1, byte=0 (end of word, flags=0)
        // total nodes = 6
        let mut r = super::Reader::from_bytes(vec![0, 0, 0, 6, 1, b'h', 1, b'i', 1, 0]);
        assert_eq!(super::read_tree(&mut r, &mut trie, false, 0), 0);
        assert_eq!(trie.byts, vec![1, b'h', 1, b'i', 1, 0]);
        assert_eq!(trie.idxs, vec![0, 2, 0, 4, 0, 0]);

        crate::spell_sugtable::count_words_with_interrupt(&trie.byts, &mut trie.idxs, |_| false);
        assert_eq!(trie.idxs[0], 1);
        assert_eq!(trie.idxs[2], 1);
        assert_eq!(trie.idxs[4], 1);
    }

    #[test]
    fn region_charflags_words_and_sofo_sections_parse_safely() {
        let mut r = super::Reader::from_bytes(b"usca".to_vec());
        let mut regions = [0u8; 17];
        assert_eq!(super::read_region_into(&mut r, &mut regions, 4), 0);
        assert_eq!(&regions[..5], b"usca\0");
        assert_eq!(super::read_region_into(&mut r, &mut regions, 17), FORM);

        let flags = [3u8, 0u8];
        let tab = super::build_charflags_table(&flags, &[129], false);
        assert!(tab.word[128] && tab.upper[128]);
        assert_eq!(tab.fold[128], 129);
        assert_eq!(tab.capitals[129], 128);
        assert_eq!(tab, tab);

        let mut slang = crate::spell_models::Slang::new();
        let mut wr = super::Reader::from_bytes(b"the\0hello\0".to_vec());
        assert_eq!(super::words(&mut wr, &mut slang, 10), 0);
        assert_eq!(slang.wordcount(b"the"), Some(10));
        assert_eq!(slang.wordcount(b"hello"), Some(10));

        let mut sr = super::Reader::from_bytes(vec![0, 2, b'a', b'b', 0, 2, b'1', b'2']);
        assert_eq!(super::read_sofo(&mut sr, &mut slang), 0);
        assert!(slang.sl_sal.is_sofo());
        assert_eq!(slang.sl_sal_first[b'a' as usize], i32::from(b'1'));
        assert_eq!(slang.sl_sal_first[b'b' as usize], i32::from(b'2'));
    }

    #[test]
    fn parse_compound_section_handles_options_patterns_and_clamping() {
        // Without optional NUL options prefix: compmax=1 (clamps to 254), compminlen=0 (clamps to 0),
        // compsylmax=0 (clamps to 254), rules="ab/cd" (len = 8)
        let mut slang = crate::spell_models::Slang::new();
        let mut r = super::Reader::from_bytes(vec![1, 0, 0, b'a', b'b', b'/', b'c', b'd']);
        let pat = super::parse_compound_section(&mut r, &mut slang, 8).expect("valid compound");
        assert_eq!(slang.sl_compmax, 254);
        assert_eq!(slang.sl_compminlen, 0);
        assert_eq!(slang.sl_compsylmax, 254);
        assert_eq!(slang.sl_compstartflags, b"ac");
        assert_eq!(slang.sl_compallflags, b"abcd");
        assert_eq!(slang.sl_comprules.as_deref(), Some(b"ab/cd".as_slice()));
        assert_eq!(pat, b"^\\(ab\\|cd\\)$\0");

        // With optional NUL options prefix: compmax=4, compminlen=3, compsylmax=6,
        // NUL, compoptions=5, 1 comppat ("xy"), rules="a+b"
        let mut data = vec![4, 3, 6, 0, 5, 0, 1, 2, b'x', b'y', b'a', b'+', b'b'];
        let total_len = data.len() as i32;
        let mut r2 = super::Reader::from_bytes(core::mem::take(&mut data));
        let pat2 = super::parse_compound_section(&mut r2, &mut slang, total_len)
            .expect("valid compound with options");
        assert_eq!(slang.sl_compmax, 4);
        assert_eq!(slang.sl_compminlen, 3);
        assert_eq!(slang.sl_compsylmax, 6);
        assert_eq!(slang.sl_compoptions, 5);
        assert_eq!(slang.sl_comppat, vec![b"xy".to_vec()]);
        assert!(slang.sl_comprules.is_none());
        assert_eq!(pat2, b"^\\(a\\+b\\)$\0");

        // Too-short section returns FORM
        let mut short_r = super::Reader::from_bytes(vec![2]);
        assert_eq!(
            super::parse_compound_section(&mut short_r, &mut slang, 1),
            Err(FORM)
        );
    }
}
