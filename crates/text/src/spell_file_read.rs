//! Binary spell sections and tries keep the Native stream and dictionary ownership contracts.
use crate::{
    regex_types::Prog,
    spell_characters::{self as characters, Table, did_set_spelltab, spelltab},
    spell_dictionary::{self as dictionary, first_lang},
    spell_models::{FromTo, SalItem, Slang},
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
use reovim_base::allocation;
use reovim_base::paths::path_tail_cstr as path_tail;
use reovim_base::upcalls::emsg_cstr as emsg;
use reovim_base::{
    garray::{self, GArray},
    grapheme,
    hash::reovim_hash_hash,
    hashtab,
    libc_ext::{fclose, ferror, fread, strerror},
    text, text_unicode, unicode, utf8, utf8proc,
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
    /// Read a `width`-byte length prefix followed by that many bytes (`Ok(None)` if length == 0).
    fn take_counted(&mut self, width: usize) -> Result<Option<&[u8]>, i32> {
        let len = self.number(width);
        if len < 0 {
            return Err(TRUNC);
        }
        let len = len as u32 as usize;
        if len == 0 {
            return Ok(None);
        }
        self.take(len).map(Some)
    }
}
unsafe fn read_string(r: &mut Reader, len: usize) -> *mut u8 {
    let Ok(b) = r.take(len) else {
        return ptr::null_mut();
    };
    // SAFETY: `xmallocz` returns `len + 1` writable bytes (it aborts on failure); `b` holds
    // exactly `len` bytes of the file buffer.
    unsafe {
        let buf = allocation::reovim_xmallocz(len).cast::<u8>();
        ptr::copy_nonoverlapping(b.as_ptr(), buf, len);
        buf
    }
}
unsafe fn alloc(n: usize) -> *mut u8 {
    // SAFETY: `reovim_xmalloc` allocates `n` bytes (aborting on OOM).
    unsafe { allocation::reovim_xmalloc(n).cast() }
}
unsafe fn free<T>(p: *mut T) {
    // SAFETY: Caller transfers ownership of an `xmalloc`-allocated pointer (or null).
    unsafe { allocation::reovim_xfree(p.cast()) }
}

#[inline]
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

fn tables_equal(a: &Table, b: &Table) -> bool {
    a.word == b.word && a.upper == b.upper && a.fold == b.fold && a.capitals == b.capitals
}

/// Build a spell `Table` from raw 128..256 flag bytes and folded-character bytes.
fn build_charflags_table(flags: &[u8], fold_bytes: &[u8], arabic: bool) -> Table {
    let mut t = Table {
        word: [false; 256],
        upper: [false; 256],
        fold: [0; 256],
        capitals: [0; 256],
    };
    t.clear();
    let mut rest = fold_bytes;
    for i in 0..128 {
        if let Some(&fl) = flags.get(i) {
            t.word[i + 128] = fl & 1 != 0;
            t.upper[i + 128] = fl & 2 != 0;
        }
        if !rest.is_empty() {
            let (step, c) = decode_cluster_slice(rest, arabic);
            if step > 0 {
                rest = &rest[step..];
                t.fold[i + 128] = c as u8;
                if i as i32 + 128 != c && t.upper[i + 128] && (0..256).contains(&c) {
                    t.capitals[c as usize] = (i + 128) as u8;
                }
            }
        }
    }
    t
}

/// Group `items` contiguously by their first lead byte (`0..256`) and populate `first`.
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
unsafe fn cnt_string(r: &mut Reader, n: i32, cnt: *mut i32) -> *mut u8 {
    unsafe {
        let value = r.number(n as usize);
        if value < 0 {
            *cnt = TRUNC;
            return ptr::null_mut();
        }
        let value = value as u32;
        *cnt = value as i32;
        if value == 0 {
            return ptr::null_mut();
        }
        let s = read_string(r, value as i32 as usize);
        if s.is_null() {
            *cnt = OTHER;
        }
        s
    }
}
unsafe fn finish(t: *mut Table) -> i32 {
    // SAFETY: Caller passes a valid `Table` pointer; `spelltab` and `did_set_spelltab` are main-thread globals.
    unsafe {
        if *did_set_spelltab.get() {
            if !tables_equal(&*spelltab.get(), &*t) {
                emsg(
                    c"E763: Word characters differ between spell files"
                        .as_ptr()
                        .cast(),
                );
                return 0;
            }
        } else {
            ptr::copy_nonoverlapping(t, spelltab.get(), 1);
            *did_set_spelltab.get() = true;
        }
        1
    }
}
unsafe fn charflags(f: *const u8, n: i32, fol: *const u8) {
    // SAFETY: Caller passes `n` readable flag bytes at `f` and NUL-terminated `fol`.
    unsafe {
        let flags = core::slice::from_raw_parts(f, n.max(0) as usize);
        let fold_bytes = CStr::from_ptr(fol.cast()).to_bytes();
        let mut t = build_charflags_table(flags, fold_bytes, arabic_shaping());
        finish(&mut t);
    }
}
unsafe fn read_charflags(r: &mut Reader) -> i32 {
    let flags = match r.take_counted(1) {
        Ok(f) => f.map(<[u8]>::to_vec),
        Err(e) => return e,
    };
    let fold_bytes = match r.take_counted(2) {
        Ok(t) => t,
        Err(e) => return e,
    };
    if let (Some(f), Some(t)) = (&flags, fold_bytes) {
        // SAFETY: Main-thread read of arabic shaping options and update of global `spelltab`.
        unsafe {
            let mut tab = build_charflags_table(f, t, arabic_shaping());
            finish(&mut tab);
        }
    }
    if flags.is_some() != fold_bytes.is_some() {
        FORM
    } else {
        0
    }
}
unsafe fn prefcond(r: &mut Reader, p: *mut Slang) -> i32 {
    // SAFETY: Caller passes a live `Slang` pointer.
    unsafe {
        let n = r.get2c();
        if n <= 0 {
            return FORM;
        }
        (*p).sl_prefprog =
            allocation::reovim_xcalloc(n as usize, mem::size_of::<*mut Prog>()).cast();
        (*p).sl_prefixcnt = n;
        for i in 0..n {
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
                *(*p).sl_prefprog.add(i as usize) = vim_regcomp(b.as_ptr(), 3).cast();
            }
        }
        0
    }
}
unsafe fn rep(r: &mut Reader, g: *mut GArray, first: *mut i16) -> i32 {
    unsafe {
        let n = r.get2c();
        if n < 0 {
            return TRUNC;
        }
        garray::ga_grow(g, n);
        while (*g).len < n {
            let item = (*g).data.cast::<FromTo>().add((*g).len as usize);
            let mut c = 0;
            (*item).ft_from = cnt_string(r, 1, &mut c);
            if c < 0 {
                return c;
            }
            if c == 0 {
                return FORM;
            }
            (*item).ft_to = cnt_string(r, 1, &mut c);
            if c <= 0 {
                free((*item).ft_from);
                return if c < 0 { c } else { FORM };
            }
            (*g).len += 1;
        }
        for i in 0..256 {
            *first.add(i) = -1;
        }
        for i in 0..(*g).len {
            let item = (*g).data.cast::<FromTo>().add(i as usize);
            let slot = first.add(*(*item).ft_from as usize);
            if *slot == -1 {
                *slot = i as i16;
            }
        }
        0
    }
}
unsafe fn wide(s: *const u8) -> *mut i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 byte string.
    unsafe {
        let decoded = decode_wide_clusters(CStr::from_ptr(s.cast()).to_bytes(), arabic_shaping());
        let out = alloc(decoded.len() * mem::size_of::<i32>()).cast::<i32>();
        ptr::copy_nonoverlapping(decoded.as_ptr(), out, decoded.len());
        out
    }
}
unsafe fn sal_first(p: *mut Slang) {
    // SAFETY: Caller passes a live `Slang` whose `sl_sal` holds valid `SalItem`s with non-null `sm_lead_w`.
    unsafe {
        let g = &mut (*p).sl_sal;
        let slice = if g.len > 0 && !g.data.is_null() {
            core::slice::from_raw_parts_mut(g.data.cast::<SalItem>(), g.len as usize)
        } else {
            &mut []
        };
        group_sal_items_by_first_byte(
            slice,
            |item| (*item.sm_lead_w & 255) as usize,
            &mut (*p).sl_sal_first,
        );
    }
}
unsafe fn sal(r: &mut Reader, slang: *mut Slang) -> i32 {
    unsafe {
        (*slang).sl_sofo = false;
        let flags = r.byte();
        if flags & 1 != 0 {
            (*slang).sl_followup = true;
        }
        if flags & 2 != 0 {
            (*slang).sl_collapse = true;
        }
        if flags & 4 != 0 {
            (*slang).sl_rem_accents = true;
        }
        let cnt = r.get2c();
        if cnt < 0 {
            return TRUNC;
        }
        let g = &mut (*slang).sl_sal;
        garray::ga_init(g, mem::size_of::<SalItem>() as i32, 10);
        garray::ga_grow(g, cnt + 1);
        while g.len < cnt {
            let item = g.data.cast::<SalItem>().add(g.len as usize);
            let mut ccnt = r.byte();
            if ccnt < 0 {
                return TRUNC;
            }
            let mut p = alloc(ccnt as usize + 2);
            (*item).sm_lead = p;
            let mut c = 0;
            let mut i = 0;
            while i < ccnt {
                c = r.byte();
                if is_sal_lead_terminator(c) {
                    break;
                }
                *p = c as u8;
                p = p.add(1);
                i += 1;
            }
            (*item).sm_leadlen = p.offset_from((*item).sm_lead) as i32;
            *p = 0;
            p = p.add(1);
            if c == i32::from(b'(') {
                (*item).sm_oneof = p;
                i += 1;
                while i < ccnt {
                    c = r.byte();
                    if c == i32::from(b')') {
                        break;
                    }
                    *p = c as u8;
                    p = p.add(1);
                    i += 1;
                }
                *p = 0;
                p = p.add(1);
                i += 1;
                if i < ccnt {
                    c = r.byte();
                }
            } else {
                (*item).sm_oneof = ptr::null_mut();
            }
            (*item).sm_rules = p;
            if i < ccnt {
                *p = c as u8;
                p = p.add(1);
            }
            i += 1;
            if i < ccnt {
                let rem = (ccnt - i) as usize;
                let res = bytes_into_slice(r, core::slice::from_raw_parts_mut(p, rem), true);
                if res != 0 {
                    free((*item).sm_lead);
                    return res;
                }
                p = p.add(rem);
            }
            *p = 0;
            (*item).sm_to = cnt_string(r, 1, &mut ccnt);
            if ccnt < 0 {
                free((*item).sm_lead);
                return ccnt;
            }
            (*item).sm_lead_w = wide((*item).sm_lead);
            (*item).sm_leadlen = count_clusters_slice(
                CStr::from_ptr((*item).sm_lead.cast()).to_bytes(),
                arabic_shaping(),
            ) as i32;
            (*item).sm_oneof_w = if (*item).sm_oneof.is_null() {
                ptr::null_mut()
            } else {
                wide((*item).sm_oneof)
            };
            (*item).sm_to_w = if (*item).sm_to.is_null() {
                ptr::null_mut()
            } else {
                wide((*item).sm_to)
            };
            g.len += 1;
        }
        if g.len != 0 {
            let item = g.data.cast::<SalItem>().add(g.len as usize);
            let p = alloc(1);
            *p = 0;
            (*item).sm_lead = p;
            (*item).sm_lead_w = wide(p);
            (*item).sm_leadlen = 0;
            (*item).sm_oneof = ptr::null_mut();
            (*item).sm_oneof_w = ptr::null_mut();
            (*item).sm_rules = p;
            (*item).sm_to = ptr::null_mut();
            (*item).sm_to_w = ptr::null_mut();
            g.len += 1;
        }
        sal_first(slang);
        0
    }
}
unsafe fn words(r: &mut Reader, p: *mut Slang, n: i32) -> i32 {
    unsafe {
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
            dictionary::reovim_spell_dictionary_count_word(p, word.as_mut_ptr(), -1, 10);
            done += i as i32 + 1;
        }
        0
    }
}
unsafe fn sofo(p: *mut Slang, from: *const u8, to: *const u8) -> i32 {
    unsafe {
        let g = &mut (*p).sl_sal;
        garray::ga_init(g, mem::size_of::<*mut i32>() as i32, 1);
        garray::ga_grow(g, 256);
        ptr::write_bytes(g.data, 0, mem::size_of::<*mut i32>() * 256);
        g.len = 256;
        let (mut f, mut t) = (from, to);
        while *f != 0 && *t != 0 {
            let c = text_unicode::reovim_text_char_adv(&mut f);
            text_unicode::reovim_text_char_adv(&mut t);
            if c >= 256 {
                (*p).sl_sal_first[(c & 255) as usize] += 1;
            }
        }
        if *f != 0 || *t != 0 {
            return FORM;
        }
        let mut tails = [ptr::null_mut(); 256];
        for (i, tail) in tails.iter_mut().enumerate() {
            if (*p).sl_sal_first[i] > 0 {
                let list = alloc(mem::size_of::<i32>() * ((*p).sl_sal_first[i] * 2 + 1) as usize)
                    .cast::<i32>();
                *g.data.cast::<*mut i32>().add(i) = list;
                *list = 0;
                *tail = list;
            }
        }
        (*p).sl_sal_first.fill(0);
        f = from;
        t = to;
        while *f != 0 && *t != 0 {
            let c = text_unicode::reovim_text_char_adv(&mut f);
            let v = text_unicode::reovim_text_char_adv(&mut t);
            if c >= 256 {
                let index = (c & 255) as usize;
                let list = tails[index];
                *list = c;
                *list.add(1) = v;
                *list.add(2) = 0;
                // Preserve Native's first-zero append position even for a decoded zero mapping.
                tails[index] = list.add(if v == 0 { 1 } else { 2 });
            } else {
                (*p).sl_sal_first[c as usize] = v;
            }
        }
        0
    }
}
unsafe fn read_sofo(r: &mut Reader, p: *mut Slang) -> i32 {
    unsafe {
        (*p).sl_sofo = true;
        let mut n = 0;
        let f = cnt_string(r, 2, &mut n);
        if n < 0 {
            return n;
        }
        let t = cnt_string(r, 2, &mut n);
        if n < 0 {
            free(f);
            return n;
        }
        let res = if !f.is_null() && !t.is_null() {
            sofo(p, f, t)
        } else if f.is_null() != t.is_null() {
            FORM
        } else {
            0
        };
        free(f);
        free(t);
        res
    }
}
unsafe fn compound(r: &mut Reader, p: *mut Slang, len: i32) -> i32 {
    unsafe {
        let mut todo = len;
        if todo < 2 {
            return FORM;
        }
        todo -= 1;
        let mut c = r.byte();
        if c < 2 {
            c = 254;
        }
        (*p).sl_compmax = c;
        todo -= 1;
        c = r.byte();
        if c < 1 {
            c = 0;
        }
        (*p).sl_compminlen = c;
        todo -= 1;
        c = r.byte();
        if c < 1 {
            c = 254;
        }
        (*p).sl_compsylmax = c;
        // The optional compound-options part starts with a NUL; anything else is the pattern.
        if r.data.get(r.pos) == Some(&0) {
            r.pos += 1;
            todo -= 1;
            c = r.byte();
            todo -= 1;
            (*p).sl_compoptions = c;
            let g = &mut (*p).sl_comppat;
            c = r.get2c();
            if c < 0 {
                return TRUNC;
            }
            todo -= 2;
            garray::ga_init(g, mem::size_of::<*mut u8>() as i32, c);
            garray::ga_grow(g, c);
            loop {
                c -= 1;
                if c < 0 {
                    break;
                }
                let mut n = 0;
                let slot = g.data.cast::<*mut u8>().add(g.len as usize);
                g.len += 1;
                *slot = cnt_string(r, 1, &mut n);
                if n < 0 {
                    return n;
                }
                todo -= n + 1;
            }
        }
        if !(0..=100000).contains(&todo) {
            return FORM;
        }
        let pat = alloc(todo as usize * 4 + 7);
        let mut cp = alloc(todo as usize + 1);
        (*p).sl_compstartflags = cp;
        *cp = 0;
        let mut ap = alloc(todo as usize + 1);
        (*p).sl_compallflags = ap;
        *ap = 0;
        let mut cr = alloc(todo as usize + 1);
        (*p).sl_comprules = cr;
        let mut pp = pat;
        ptr::copy_nonoverlapping(b"^\\(".as_ptr(), pp, 3);
        pp = pp.add(3);
        let mut start = 1;
        while todo > 0 {
            todo -= 1;
            c = r.byte();
            if c == -1 {
                free(pat);
                return TRUNC;
            }
            if !is_comprule_meta(c) && !characters::reovim_spell_byte_in((*p).sl_compallflags, c) {
                *ap = c as u8;
                ap = ap.add(1);
                *ap = 0;
            }
            if start != 0 {
                if c == i32::from(b'[') {
                    start = 2;
                } else if c == i32::from(b']') {
                    start = 0;
                } else {
                    if !characters::reovim_spell_byte_in((*p).sl_compstartflags, c) {
                        *cp = c as u8;
                        cp = cp.add(1);
                        *cp = 0;
                    }
                    if start == 1 {
                        start = 0;
                    }
                }
            }
            if !cr.is_null() {
                if c == i32::from(b'?') || c == i32::from(b'+') || c == i32::from(b'*') {
                    free((*p).sl_comprules);
                    (*p).sl_comprules = ptr::null_mut();
                    cr = ptr::null_mut();
                } else {
                    *cr = c as u8;
                    cr = cr.add(1);
                }
            }
            if c == i32::from(b'/') {
                *pp = b'\\';
                *pp.add(1) = b'|';
                pp = pp.add(2);
                start = 1;
            } else {
                if c == i32::from(b'?') || c == i32::from(b'+') || c == i32::from(b'~') {
                    *pp = b'\\';
                    pp = pp.add(1);
                }
                pp = pp.add(unicode::reovim_utf_char2bytes(c, pp) as usize);
            }
        }
        ptr::copy_nonoverlapping(c"\\)$".as_ptr().cast(), pp, 4);
        if !cr.is_null() {
            *cr = 0;
        }
        (*p).sl_compprog = vim_regcomp(pat, 7).cast();
        free(pat);
        if (*p).sl_compprog.is_null() { FORM } else { 0 }
    }
}
unsafe fn map(p: *mut Slang, input: *const u8) {
    unsafe {
        if *input == 0 {
            (*p).sl_has_map = false;
            return;
        }
        (*p).sl_has_map = true;
        (*p).sl_map_array.fill(0);
        hashtab::reovim_hash_init(&mut (*p).sl_map_hash);
        let mut head = 0;
        let mut s = input;
        while *s != 0 {
            let c = text_unicode::reovim_text_char_adv(&mut s);
            if c == i32::from(b'/') {
                head = 0;
                continue;
            }
            if head == 0 {
                head = c;
            }
            if c < 256 {
                (*p).sl_map_array[c as usize] = head;
            } else {
                let n = text_unicode::reovim_text_charlen(c) as usize;
                let z = text_unicode::reovim_text_charlen(head) as usize;
                let b = alloc(n + z + 2);
                unicode::reovim_utf_char2bytes(c, b);
                *b.add(n) = 0;
                unicode::reovim_utf_char2bytes(head, b.add(n + 1));
                *b.add(n + z + 1) = 0;
                let table = &mut (*p).sl_map_hash;
                let hash = reovim_hash_hash(b);
                let item = hashtab::reovim_hash_lookup_host(
                    table.array,
                    table.mask,
                    b,
                    text::length(b),
                    hash,
                );
                if (*item).key.is_null() || (*item).key == hashtab::removed() {
                    hashtab::reovim_hash_add_item_full(table, item, b, hash);
                } else {
                    emsg(c"E783: Duplicate char in MAP entry".as_ptr().cast());
                    free(b);
                }
            }
        }
    }
}
const SHARED: i32 = 0x08000000;
/// Reads the sibling list of one tree node at `start`; returns the index after it, or an error.
#[allow(clippy::too_many_arguments)]
unsafe fn entries(
    r: &mut Reader,
    byts: *mut u8,
    idxs: *mut i32,
    max: i32,
    start: i32,
    prefix: bool,
    conditions: i32,
    depth: usize,
) -> i32 {
    unsafe {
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
        *byts.add(idx as usize) = n as u8;
        idx += 1;
        for _ in 1..=n {
            let mut c = r.byte();
            if c < 0 {
                return TRUNC;
            }
            if c <= 3 {
                if c == 0 && !prefix {
                    *idxs.add(idx as usize) = 0;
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
                    *idxs.add(idx as usize) = c;
                    c = 0;
                } else {
                    let z = r.get3c();
                    if z < 0 || z >= max {
                        return FORM;
                    }
                    *idxs.add(idx as usize) = z + SHARED;
                    c = r.byte();
                }
            }
            *byts.add(idx as usize) = c as u8;
            idx += 1;
        }
        idx
    }
}
/// Reads a whole word tree depth first: each child's sibling list follows its parent's.
unsafe fn node(
    r: &mut Reader,
    byts: *mut u8,
    idxs: *mut i32,
    max: i32,
    prefix: bool,
    conditions: i32,
) -> i32 {
    // SAFETY: `tree` passes `byts`/`idxs` arrays of `max` entries; `entries` bounds every write
    // by `max` and each visited `start + i` slot was written by an earlier `entries` call.
    unsafe {
        let mut idx = entries(r, byts, idxs, max, 0, prefix, conditions, 0);
        // (start of a node whose children are being read, next child to visit)
        let mut stack = vec![(0, 1)];
        while idx >= 0 {
            let Some(top) = stack.last_mut() else { break };
            let (start, i) = *top;
            if i > i32::from(*byts.add(start as usize)) {
                stack.pop();
                continue;
            }
            top.1 += 1;
            let slot = (start + i) as usize;
            if *byts.add(slot) == 0 {
                continue;
            }
            if *idxs.add(slot) & SHARED != 0 {
                *idxs.add(slot) &= !SHARED;
                continue;
            }
            *idxs.add(slot) = idx;
            let child = idx;
            idx = entries(r, byts, idxs, max, child, prefix, conditions, stack.len());
            stack.push((child, 1));
        }
        idx
    }
}
pub unsafe fn tree(
    r: &mut Reader,
    byts: *mut *mut u8,
    len_out: *mut i32,
    idxs: *mut *mut i32,
    prefix: bool,
    conditions: i32,
) -> i32 {
    unsafe {
        let n = r.get4c();
        if n < 0 {
            return TRUNC;
        }
        if n as usize > usize::MAX / mem::size_of::<i32>() {
            return FORM;
        }
        if n <= 0 {
            return 0;
        }
        let b = allocation::reovim_xcalloc(1, n as usize).cast::<u8>();
        *byts = b;
        if !len_out.is_null() {
            *len_out = n;
        }
        let a = allocation::reovim_xcalloc(n as usize, mem::size_of::<i32>()).cast::<i32>();
        *idxs = a;
        let end = node(r, b, a, n, prefix, conditions);
        if end < 0 {
            end
        } else if end != n {
            FORM
        } else {
            0
        }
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
                    free((*p).sl_info);
                    (*p).sl_info = ptr::null_mut();
                    (*p).sl_info = read_string(r, n as usize);
                    if (*p).sl_info.is_null() {
                        return false;
                    }
                    0
                }
                0 => read_region_into(r, &mut (*p).sl_regions, n),
                1 => read_charflags(r),
                2 => {
                    (*p).sl_midword = read_string(r, n as usize);
                    if (*p).sl_midword.is_null() {
                        return false;
                    }
                    0
                }
                3 => prefcond(r, p),
                4 => rep(r, &mut (*p).sl_rep, (*p).sl_rep_first.as_mut_ptr()),
                12 => rep(r, &mut (*p).sl_repsal, (*p).sl_repsal_first.as_mut_ptr()),
                5 => sal(r, p),
                6 => read_sofo(r, p),
                7 => {
                    let s = read_string(r, n as usize);
                    if s.is_null() {
                        return false;
                    }
                    map(p, s);
                    free(s);
                    0
                }
                13 => words(r, p, n),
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
                8 => compound(r, p, n),
                10 => {
                    (*p).sl_nobreak = true;
                    0
                }
                9 => {
                    (*p).sl_syllable = read_string(r, n as usize);
                    if (*p).sl_syllable.is_null()
                        || dictionary::reovim_spell_dictionary_syllable_init(p) != 1
                    {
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
        let res = tree(
            r,
            &mut (*p).sl_fbyts,
            &mut (*p).sl_fbyts_len,
            &mut (*p).sl_fidxs,
            false,
            0,
        );
        if error_result(res) {
            return false;
        }
        let res = tree(
            r,
            &mut (*p).sl_kbyts,
            ptr::null_mut(),
            &mut (*p).sl_kidxs,
            false,
            0,
        );
        if error_result(res) {
            return false;
        }
        let res = tree(
            r,
            &mut (*p).sl_pbyts,
            ptr::null_mut(),
            &mut (*p).sl_pidxs,
            true,
            (*p).sl_prefixcnt,
        );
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
                (*q).sl_fname = allocation::reovim_xstrdup(name);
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
                (*p).sl_next = *first_lang.get();
                *first_lang.get() = p;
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
export!(reovim_spell_file_set_sofo,sofo,(p:*mut Slang,f:*const u8,t:*const u8)->i32);
export!(reovim_spell_file_sal_first,sal_first,(p:*mut Slang)->());
export!(reovim_spell_file_wide,wide,(s:*const u8)->*mut i32);
export!(reovim_spell_file_set_charflags,charflags,(f:*const u8,n:i32,t:*const u8)->());
export!(reovim_spell_file_finish,finish,(t:*mut Table)->i32);
export!(reovim_spell_file_map,map,(p:*mut Slang,s:*const u8)->());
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
    fn wide_clusters_region_charflags_and_sal_grouping() {
        assert_eq!(super::count_clusters_slice("aé한".as_bytes(), false), 3);
        assert_eq!(
            super::decode_wide_clusters("aé".as_bytes(), false),
            vec![b'a' as i32, 'é' as i32, 0]
        );

        let mut reader = super::Reader {
            data: b"usca".to_vec(),
            pos: 0,
            error: 0,
        };
        let mut regions = [0u8; 17];
        assert_eq!(super::read_region_into(&mut reader, &mut regions, 4), 0);
        assert_eq!(&regions[..5], b"usca\0");
        assert_eq!(super::read_region_into(&mut reader, &mut regions, 17), FORM);

        let mut flags = [0u8; 2];
        flags[0] = 3; // word + upper for byte 128
        let tab = super::build_charflags_table(&flags, &[129], false);
        assert!(tab.word[128] && tab.upper[128]);
        assert_eq!(tab.fold[128], 129);
        assert_eq!(tab.capitals[129], 128);
        assert!(super::tables_equal(&tab, &tab));

        let mut items = vec![(b'b', 1), (b'a', 2), (b'b', 3), (b'a', 4)];
        let mut first = [0i32; 256];
        super::group_sal_items_by_first_byte(&mut items, |x| x.0 as usize, &mut first);
        assert_eq!(items, vec![(b'b', 1), (b'b', 3), (b'a', 2), (b'a', 4)]);
        assert_eq!(first[b'b' as usize], 0);
        assert_eq!(first[b'a' as usize], 2);
    }
}
