//! Binary spell sections and tries keep the Native stream and dictionary ownership contracts.
use super::{
    characters::{self, Table},
    dictionary,
    language::LanguageHost,
    models::{FromTo, SalItem, Slang},
};
use crate::{
    allocation,
    garray::{self, GArray},
    hashtab, regex, text, text_unicode, unicode,
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct ReadHost {
    pub language: *const LanguageHost,
    pub verbose: *const i64,
    pub reading: unsafe extern "C-unwind" fn(bool, *const u8),
}
unsafe extern "C" {
    fn getc(fd: *mut c_void) -> i32;
    fn ungetc(c: i32, fd: *mut c_void) -> i32;
    fn fread(p: *mut c_void, size: usize, n: usize, fd: *mut c_void) -> usize;
    fn feof(fd: *mut c_void) -> i32;
    fn ferror(fd: *mut c_void) -> i32;
    fn fclose(fd: *mut c_void) -> i32;
    fn strerror(code: i32) -> *mut u8;
    fn strstr(p: *const u8, needle: *const u8) -> *mut u8;
}
const TRUNC: i32 = -1;
const FORM: i32 = -2;
const OTHER: i32 = -3;
unsafe fn read_number(fd: *mut c_void, width: u32) -> i64 {
    let mut value = 0u64;
    for _ in 0..width {
        let byte = unsafe { getc(fd) };
        if byte < 0 {
            return -1;
        }
        value = (value << 8) | u64::from(byte as u8);
    }
    value as i64
}
pub(super) unsafe fn get2c(fd: *mut c_void) -> i32 {
    unsafe { read_number(fd, 2) as i32 }
}
pub(super) unsafe fn get3c(fd: *mut c_void) -> i32 {
    unsafe { read_number(fd, 3) as i32 }
}
pub(super) unsafe fn get4c(fd: *mut c_void) -> i32 {
    unsafe { read_number(fd, 4) as i32 }
}
pub(super) unsafe fn get8ctime(fd: *mut c_void) -> i64 {
    unsafe { read_number(fd, 8) }
}
unsafe fn read_string(h: &ReadHost, fd: *mut c_void, len: usize) -> *mut u8 {
    unsafe {
        let buf = allocation::reovim_xmallocz(len, d(h).allocation).cast::<u8>();
        for i in 0..len {
            let byte = getc(fd);
            if byte < 0 {
                allocation::reovim_xfree(buf.cast(), d(h).allocation);
                return ptr::null_mut();
            }
            *buf.add(i) = byte as u8;
        }
        buf
    }
}
pub(super) unsafe fn close_file(fd: *mut c_void) {
    unsafe {
        fclose(fd);
    }
}
unsafe fn d(h: &ReadHost) -> &dictionary::DictionaryHost {
    unsafe { &*(*h.language).dictionary }
}
unsafe fn chars(h: &ReadHost) -> &characters::CharacterHost {
    unsafe { &*d(h).characters }
}
unsafe fn alloc(h: &ReadHost, n: usize) -> *mut u8 {
    unsafe { allocation::reovim_xmalloc(n, d(h).allocation).cast() }
}
unsafe fn free<T>(h: &ReadHost, p: *mut T) {
    unsafe { allocation::reovim_xfree(p.cast(), d(h).allocation) }
}
unsafe fn array(h: &ReadHost) -> *const garray::ArrayHost {
    unsafe { (*d(h).values).array }
}
unsafe fn cluster(h: &ReadHost, p: &mut *const u8) -> i32 {
    unsafe {
        let c = chars(h);
        text_unicode::reovim_text_cluster_adv(p, c.breaks, *c.arabic != 0 && *c.bidi == 0)
    }
}
unsafe fn count(h: &ReadHost, p: *const u8) -> i32 {
    unsafe {
        let c = chars(h);
        text_unicode::reovim_text_clusters(p, 0, false, c.breaks, *c.arabic != 0 && *c.bidi == 0)
    }
}
unsafe fn bytes(fd: *mut c_void, out: *mut u8, n: usize, nonnul: bool) -> i32 {
    unsafe {
        if fread(out.cast(), 1, n, fd) != n {
            return if feof(fd) != 0 { TRUNC } else { OTHER };
        }
        if nonnul && core::slice::from_raw_parts(out, n).contains(&0) {
            FORM
        } else {
            0
        }
    }
}
unsafe fn magic(_h: &ReadHost, fd: *mut c_void) -> i32 {
    unsafe {
        let mut b = [0; 8];
        let r = bytes(fd, b.as_mut_ptr(), 8, false);
        if r != 0 {
            r
        } else if &b != b"VIMspell" {
            FORM
        } else {
            0
        }
    }
}
unsafe fn cnt_string(h: &ReadHost, fd: *mut c_void, n: i32, cnt: *mut i32) -> *mut u8 {
    unsafe {
        let mut value = 0u32;
        for _ in 0..n {
            let c = getc(fd);
            if c == -1 {
                *cnt = TRUNC;
                return ptr::null_mut();
            }
            value = (value << 8).wrapping_add(c as u32);
        }
        *cnt = value as i32;
        if value == 0 {
            return ptr::null_mut();
        }
        let s = read_string(h, fd, value as i32 as usize);
        if s.is_null() {
            *cnt = OTHER;
        }
        s
    }
}
unsafe fn region(_h: &ReadHost, fd: *mut c_void, p: *mut Slang, n: i32) -> i32 {
    unsafe {
        if n > 16 {
            return FORM;
        }
        let r = bytes(fd, (*p).sl_regions.as_mut_ptr(), n as usize, true);
        if r != 0 {
            return r;
        }
        (*p).sl_regions[n as usize] = 0;
        0
    }
}
unsafe fn finish(h: &ReadHost, t: *mut Table) -> i32 {
    unsafe {
        let c = chars(h);
        if *c.initialized {
            for i in 0..256 {
                if (*c.table).word[i] != (*t).word[i]
                    || (*c.table).upper[i] != (*t).upper[i]
                    || (*c.table).fold[i] != (*t).fold[i]
                    || (*c.table).capitals[i] != (*t).capitals[i]
                {
                    crate::message::emsg(
                        c"E763: Word characters differ between spell files"
                            .as_ptr()
                            .cast(),
                    );
                    return 0;
                }
            }
        } else {
            ptr::copy_nonoverlapping(t, c.table, 1);
            *c.initialized = true;
        }
        1
    }
}
unsafe fn charflags(h: &ReadHost, f: *const u8, n: i32, fol: *const u8) {
    unsafe {
        let mut t: Table = mem::zeroed();
        characters::reovim_spell_table_clear(&mut t, d(h).characters);
        let mut p = fol;
        for i in 0..128 {
            if (i as i32) < n {
                t.word[i + 128] = *f.add(i) & 1 != 0;
                t.upper[i + 128] = *f.add(i) & 2 != 0;
            }
            if *p != 0 {
                let c = cluster(h, &mut p);
                t.fold[i + 128] = c as u8;
                if i as i32 + 128 != c && t.upper[i + 128] && c < 256 {
                    t.capitals[c as usize] = (i + 128) as u8;
                }
            }
        }
        finish(h, &mut t);
    }
}
unsafe fn read_charflags(h: &ReadHost, fd: *mut c_void) -> i32 {
    unsafe {
        let (mut nf, mut nt) = (0, 0);
        let f = cnt_string(h, fd, 1, &mut nf);
        if nf < 0 {
            return nf;
        }
        let t = cnt_string(h, fd, 2, &mut nt);
        if nt < 0 {
            free(h, f);
            return nt;
        }
        if !f.is_null() && !t.is_null() {
            charflags(h, f, nf, t);
        }
        let mismatch = f.is_null() != t.is_null();
        free(h, f);
        free(h, t);
        if mismatch { FORM } else { 0 }
    }
}
unsafe fn prefcond(h: &ReadHost, fd: *mut c_void, p: *mut Slang) -> i32 {
    unsafe {
        let n = get2c(fd);
        if n <= 0 {
            return FORM;
        }
        (*p).sl_prefprog = allocation::reovim_xcalloc(
            n as usize,
            mem::size_of::<*mut regex::Prog>(),
            d(h).allocation,
        )
        .cast();
        (*p).sl_prefixcnt = n;
        for i in 0..n {
            let z = getc(fd);
            if !(0..254).contains(&z) {
                return FORM;
            }
            if z > 0 {
                let mut b = [0u8; 255];
                b[0] = b'^';
                let r = bytes(fd, b.as_mut_ptr().add(1), z as usize, true);
                if r != 0 {
                    return r;
                }
                b[z as usize + 1] = 0;
                *(*p).sl_prefprog.add(i as usize) =
                    regex::reovim_vim_regcomp(b.as_ptr(), 3, (*d(h).regex).regex);
            }
        }
        0
    }
}
unsafe fn rep(h: &ReadHost, fd: *mut c_void, g: *mut GArray, first: *mut i16) -> i32 {
    unsafe {
        let n = get2c(fd);
        if n < 0 {
            return TRUNC;
        }
        garray::reovim_ga_grow(array(h), g, n);
        while (*g).len < n {
            let item = (*g).data.cast::<FromTo>().add((*g).len as usize);
            let mut c = 0;
            (*item).ft_from = cnt_string(h, fd, 1, &mut c);
            if c < 0 {
                return c;
            }
            if c == 0 {
                return FORM;
            }
            (*item).ft_to = cnt_string(h, fd, 1, &mut c);
            if c <= 0 {
                free(h, (*item).ft_from);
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
unsafe fn wide(h: &ReadHost, s: *const u8) -> *mut i32 {
    unsafe {
        let out = alloc(h, (count(h, s) as usize + 1) * mem::size_of::<i32>()).cast::<i32>();
        let mut p = s;
        let mut i = 0;
        while *p != 0 {
            *out.add(i) = cluster(h, &mut p);
            i += 1;
        }
        *out.add(i) = 0;
        out
    }
}
unsafe fn sal_first(_h: &ReadHost, p: *mut Slang) {
    unsafe {
        (*p).sl_sal_first.fill(-1);
        let g = &mut (*p).sl_sal;
        let a = g.data.cast::<SalItem>();
        let mut i = 0;
        while i < g.len {
            let c = (*(*a.add(i as usize)).sm_lead_w & 255) as usize;
            if (*p).sl_sal_first[c] == -1 {
                (*p).sl_sal_first[c] = i;
                while i + 1 < g.len && *(*a.add((i + 1) as usize)).sm_lead_w & 255 == c as i32 {
                    i += 1;
                }
                let mut n = 1;
                while i + n < g.len {
                    if *(*a.add((i + n) as usize)).sm_lead_w & 255 == c as i32 {
                        i += 1;
                        n -= 1;
                        let saved = ptr::read(a.add((i + n) as usize));
                        ptr::copy(a.add(i as usize), a.add(i as usize + 1), n as usize);
                        ptr::write(a.add(i as usize), saved);
                    }
                    n += 1;
                }
            }
            i += 1;
        }
    }
}
unsafe fn sal(h: &ReadHost, fd: *mut c_void, slang: *mut Slang) -> i32 {
    unsafe {
        (*slang).sl_sofo = false;
        let flags = getc(fd);
        if flags & 1 != 0 {
            (*slang).sl_followup = true;
        }
        if flags & 2 != 0 {
            (*slang).sl_collapse = true;
        }
        if flags & 4 != 0 {
            (*slang).sl_rem_accents = true;
        }
        let cnt = get2c(fd);
        if cnt < 0 {
            return TRUNC;
        }
        let g = &mut (*slang).sl_sal;
        garray::reovim_ga_init(array(h), g, mem::size_of::<SalItem>() as i32, 10);
        garray::reovim_ga_grow(array(h), g, cnt + 1);
        while g.len < cnt {
            let item = g.data.cast::<SalItem>().add(g.len as usize);
            let mut ccnt = getc(fd);
            if ccnt < 0 {
                return TRUNC;
            }
            let mut p = alloc(h, ccnt as usize + 2);
            (*item).sm_lead = p;
            let mut c = 0;
            let mut i = 0;
            while i < ccnt {
                c = getc(fd);
                if !text_unicode::reovim_text_strchr(c"0123456789(-<^$".as_ptr().cast(), c)
                    .is_null()
                {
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
                    c = getc(fd);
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
                    c = getc(fd);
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
                let r = bytes(fd, p, (ccnt - i) as usize, true);
                if r != 0 {
                    free(h, (*item).sm_lead);
                    return r;
                }
                p = p.add((ccnt - i) as usize);
            }
            *p = 0;
            (*item).sm_to = cnt_string(h, fd, 1, &mut ccnt);
            if ccnt < 0 {
                free(h, (*item).sm_lead);
                return ccnt;
            }
            (*item).sm_lead_w = wide(h, (*item).sm_lead);
            (*item).sm_leadlen = count(h, (*item).sm_lead);
            (*item).sm_oneof_w = if (*item).sm_oneof.is_null() {
                ptr::null_mut()
            } else {
                wide(h, (*item).sm_oneof)
            };
            (*item).sm_to_w = if (*item).sm_to.is_null() {
                ptr::null_mut()
            } else {
                wide(h, (*item).sm_to)
            };
            g.len += 1;
        }
        if g.len != 0 {
            let item = g.data.cast::<SalItem>().add(g.len as usize);
            let p = alloc(h, 1);
            *p = 0;
            (*item).sm_lead = p;
            (*item).sm_lead_w = wide(h, p);
            (*item).sm_leadlen = 0;
            (*item).sm_oneof = ptr::null_mut();
            (*item).sm_oneof_w = ptr::null_mut();
            (*item).sm_rules = p;
            (*item).sm_to = ptr::null_mut();
            (*item).sm_to_w = ptr::null_mut();
            g.len += 1;
        }
        sal_first(h, slang);
        0
    }
}
unsafe fn words(h: &ReadHost, fd: *mut c_void, p: *mut Slang, n: i32) -> i32 {
    unsafe {
        let mut done = 0;
        let mut word = [0u8; 254];
        while done < n {
            let mut i = 0;
            loop {
                let c = getc(fd);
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
            dictionary::reovim_spell_dictionary_count_word(p, word.as_mut_ptr(), -1, 10, d(h));
            done += i as i32 + 1;
        }
        0
    }
}
unsafe fn sofo(h: &ReadHost, p: *mut Slang, from: *const u8, to: *const u8) -> i32 {
    unsafe {
        let g = &mut (*p).sl_sal;
        garray::reovim_ga_init(array(h), g, mem::size_of::<*mut i32>() as i32, 1);
        garray::reovim_ga_grow(array(h), g, 256);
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
                let list = alloc(
                    h,
                    mem::size_of::<i32>() * ((*p).sl_sal_first[i] * 2 + 1) as usize,
                )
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
unsafe fn read_sofo(h: &ReadHost, fd: *mut c_void, p: *mut Slang) -> i32 {
    unsafe {
        (*p).sl_sofo = true;
        let mut n = 0;
        let f = cnt_string(h, fd, 2, &mut n);
        if n < 0 {
            return n;
        }
        let t = cnt_string(h, fd, 2, &mut n);
        if n < 0 {
            free(h, f);
            return n;
        }
        let r = if !f.is_null() && !t.is_null() {
            sofo(h, p, f, t)
        } else if f.is_null() != t.is_null() {
            FORM
        } else {
            0
        };
        free(h, f);
        free(h, t);
        r
    }
}
unsafe fn compound(h: &ReadHost, fd: *mut c_void, p: *mut Slang, len: i32) -> i32 {
    unsafe {
        let mut todo = len;
        if todo < 2 {
            return FORM;
        }
        todo -= 1;
        let mut c = getc(fd);
        if c < 2 {
            c = 254;
        }
        (*p).sl_compmax = c;
        todo -= 1;
        c = getc(fd);
        if c < 1 {
            c = 0;
        }
        (*p).sl_compminlen = c;
        todo -= 1;
        c = getc(fd);
        if c < 1 {
            c = 254;
        }
        (*p).sl_compsylmax = c;
        c = getc(fd);
        if c != 0 {
            ungetc(c, fd);
        } else {
            todo -= 1;
            c = getc(fd);
            todo -= 1;
            (*p).sl_compoptions = c;
            let g = &mut (*p).sl_comppat;
            c = get2c(fd);
            if c < 0 {
                return TRUNC;
            }
            todo -= 2;
            garray::reovim_ga_init(array(h), g, mem::size_of::<*mut u8>() as i32, c);
            garray::reovim_ga_grow(array(h), g, c);
            loop {
                c -= 1;
                if c < 0 {
                    break;
                }
                let mut n = 0;
                let slot = g.data.cast::<*mut u8>().add(g.len as usize);
                g.len += 1;
                *slot = cnt_string(h, fd, 1, &mut n);
                if n < 0 {
                    return n;
                }
                todo -= n + 1;
            }
        }
        if !(0..=100000).contains(&todo) {
            return FORM;
        }
        let pat = alloc(h, todo as usize * 4 + 7);
        let mut cp = alloc(h, todo as usize + 1);
        (*p).sl_compstartflags = cp;
        *cp = 0;
        let mut ap = alloc(h, todo as usize + 1);
        (*p).sl_compallflags = ap;
        *ap = 0;
        let mut cr = alloc(h, todo as usize + 1);
        (*p).sl_comprules = cr;
        let mut pp = pat;
        ptr::copy_nonoverlapping(b"^\\(".as_ptr(), pp, 3);
        pp = pp.add(3);
        let mut start = 1;
        while todo > 0 {
            todo -= 1;
            c = getc(fd);
            if c == -1 {
                free(h, pat);
                return TRUNC;
            }
            if text_unicode::reovim_text_strchr(c"?*+[]/".as_ptr().cast(), c).is_null()
                && !characters::reovim_spell_byte_in((*p).sl_compallflags, c, d(h).characters)
            {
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
                    if !characters::reovim_spell_byte_in((*p).sl_compstartflags, c, d(h).characters)
                    {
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
                    free(h, (*p).sl_comprules);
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
        (*p).sl_compprog = regex::reovim_vim_regcomp(pat, 7, (*d(h).regex).regex);
        free(h, pat);
        if (*p).sl_compprog.is_null() { FORM } else { 0 }
    }
}
unsafe fn map(h: &ReadHost, p: *mut Slang, input: *const u8) {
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
                let b = alloc(h, n + z + 2);
                unicode::reovim_utf_char2bytes(c, b);
                *b.add(n) = 0;
                unicode::reovim_utf_char2bytes(head, b.add(n + 1));
                *b.add(n + z + 1) = 0;
                let table = &mut (*p).sl_map_hash;
                let hash = crate::reovim_hash_hash(b);
                let item = hashtab::reovim_hash_lookup_host(
                    table.array,
                    table.mask,
                    b,
                    text::length(b),
                    hash,
                    d(h).hashes,
                );
                if (*item).key.is_null() || (*item).key == (*d(h).hashes).removed {
                    hashtab::reovim_hash_add_item_full(table, item, b, hash, d(h).hashes);
                } else {
                    crate::message::emsg(c"E783: Duplicate char in MAP entry".as_ptr().cast());
                    free(h, b);
                }
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn node(
    _h: &ReadHost,
    fd: *mut c_void,
    byts: *mut u8,
    idxs: *mut i32,
    max: i32,
    start: i32,
    prefix: bool,
    conditions: i32,
    depth: i32,
) -> i32 {
    unsafe {
        const SHARED: i32 = 0x08000000;
        if depth > 254 {
            return FORM;
        }
        let n = getc(fd);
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
            let mut c = getc(fd);
            if c < 0 {
                return TRUNC;
            }
            if c <= 3 {
                if c == 0 && !prefix {
                    *idxs.add(idx as usize) = 0;
                } else if c != 1 {
                    if prefix {
                        c = if c == 2 { getc(fd).wrapping_shl(24) } else { 0 };
                        c |= getc(fd);
                        let z = get2c(fd);
                        if z >= conditions {
                            return FORM;
                        }
                        c |= z.wrapping_shl(8);
                    } else {
                        let old = c;
                        c = getc(fd);
                        if old == 3 {
                            c = getc(fd).wrapping_shl(8).wrapping_add(c);
                        }
                        if c & 1 != 0 {
                            c = getc(fd).wrapping_shl(16).wrapping_add(c);
                        }
                        if c & 0x20 != 0 {
                            c = getc(fd).wrapping_shl(24).wrapping_add(c);
                        }
                    }
                    *idxs.add(idx as usize) = c;
                    c = 0;
                } else {
                    let z = get3c(fd);
                    if z < 0 || z >= max {
                        return FORM;
                    }
                    *idxs.add(idx as usize) = z + SHARED;
                    c = getc(fd);
                }
            }
            *byts.add(idx as usize) = c as u8;
            idx += 1;
        }
        for i in 1..=n {
            let slot = (start + i) as usize;
            if *byts.add(slot) != 0 {
                if *idxs.add(slot) & SHARED != 0 {
                    *idxs.add(slot) &= !SHARED;
                } else {
                    *idxs.add(slot) = idx;
                    idx = node(_h, fd, byts, idxs, max, idx, prefix, conditions, depth + 1);
                    if idx < 0 {
                        break;
                    }
                }
            }
        }
        idx
    }
}
unsafe fn tree(
    h: &ReadHost,
    fd: *mut c_void,
    byts: *mut *mut u8,
    len_out: *mut i32,
    idxs: *mut *mut i32,
    prefix: bool,
    conditions: i32,
) -> i32 {
    unsafe {
        let n = get4c(fd);
        if n < 0 {
            return TRUNC;
        }
        if n as usize > usize::MAX / mem::size_of::<i32>() {
            return FORM;
        }
        if n <= 0 {
            return 0;
        }
        let b = allocation::reovim_xcalloc(1, n as usize, d(h).allocation).cast::<u8>();
        *byts = b;
        if !len_out.is_null() {
            *len_out = n;
        }
        let a = allocation::reovim_xcalloc(n as usize, mem::size_of::<i32>(), d(h).allocation)
            .cast::<i32>();
        *idxs = a;
        let end = node(h, fd, b, a, n, 0, prefix, conditions, 0);
        if end < 0 {
            end
        } else if end != n {
            FORM
        } else {
            0
        }
    }
}
unsafe fn error_result(_h: &ReadHost, r: i32) -> bool {
    unsafe {
        if r == FORM {
            crate::message::emsg(c"E759: Format error in spell file".as_ptr().cast());
        } else if r == TRUNC {
            crate::message::emsg(c"E758: Truncated spell file".as_ptr().cast());
        }
        r != 0
    }
}
unsafe fn contents(h: &ReadHost, fd: *mut c_void, p: *mut Slang, name: *const u8) -> bool {
    unsafe {
        match magic(h, fd) {
            FORM | TRUNC => {
                crate::message::semsg_bytes(b"E757: This does not look like a spell file");
                return false;
            }
            OTHER => {
                crate::message::semsg_fmt(
                    c"E5042: Failed to read spell file %s: %s".as_ptr().cast(),
                    &[
                        crate::message::FormatArg::Str(name),
                        crate::message::FormatArg::Str(strerror(ferror(fd))),
                    ],
                );
                return false;
            }
            _ => {}
        }
        let version = getc(fd);
        if version < 50 {
            crate::message::emsg(c"E771: Old spell file, needs to be updated".as_ptr().cast());
            return false;
        }
        if version > 50 {
            crate::message::emsg(
                c"E772: Spell file is for newer version of Vim"
                    .as_ptr()
                    .cast(),
            );
            return false;
        }
        loop {
            let kind = getc(fd);
            if kind == 255 {
                break;
            }
            let flags = getc(fd);
            let mut n = get4c(fd);
            if n < 0 {
                error_result(h, TRUNC);
                return false;
            }
            let r = match kind {
                15 => {
                    free(h, (*p).sl_info);
                    (*p).sl_info = ptr::null_mut();
                    (*p).sl_info = read_string(h, fd, n as usize);
                    if (*p).sl_info.is_null() {
                        return false;
                    }
                    0
                }
                0 => region(h, fd, p, n),
                1 => read_charflags(h, fd),
                2 => {
                    (*p).sl_midword = read_string(h, fd, n as usize);
                    if (*p).sl_midword.is_null() {
                        return false;
                    }
                    0
                }
                3 => prefcond(h, fd, p),
                4 => rep(h, fd, &mut (*p).sl_rep, (*p).sl_rep_first.as_mut_ptr()),
                12 => rep(
                    h,
                    fd,
                    &mut (*p).sl_repsal,
                    (*p).sl_repsal_first.as_mut_ptr(),
                ),
                5 => sal(h, fd, p),
                6 => read_sofo(h, fd, p),
                7 => {
                    let s = read_string(h, fd, n as usize);
                    if s.is_null() {
                        return false;
                    }
                    map(h, p, s);
                    free(h, s);
                    0
                }
                13 => words(h, fd, p, n),
                11 => {
                    (*p).sl_sugtime = get8ctime(fd);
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
                8 => compound(h, fd, p, n),
                10 => {
                    (*p).sl_nobreak = true;
                    0
                }
                9 => {
                    (*p).sl_syllable = read_string(h, fd, n as usize);
                    if (*p).sl_syllable.is_null()
                        || dictionary::reovim_spell_dictionary_syllable_init(p, d(h)) != 1
                    {
                        return false;
                    }
                    0
                }
                _ => {
                    if flags & 1 != 0 {
                        crate::message::emsg(
                            c"E770: Unsupported section in spell file".as_ptr().cast(),
                        );
                        return false;
                    }
                    while n > 0 {
                        n -= 1;
                        if getc(fd) < 0 {
                            error_result(h, TRUNC);
                            return false;
                        }
                    }
                    0
                }
            };
            if error_result(h, r) {
                return false;
            }
        }
        let r = tree(
            h,
            fd,
            &mut (*p).sl_fbyts,
            &mut (*p).sl_fbyts_len,
            &mut (*p).sl_fidxs,
            false,
            0,
        );
        if error_result(h, r) {
            return false;
        }
        let r = tree(
            h,
            fd,
            &mut (*p).sl_kbyts,
            ptr::null_mut(),
            &mut (*p).sl_kidxs,
            false,
            0,
        );
        if error_result(h, r) {
            return false;
        }
        let r = tree(
            h,
            fd,
            &mut (*p).sl_pbyts,
            ptr::null_mut(),
            &mut (*p).sl_pidxs,
            true,
            (*p).sl_prefixcnt,
        );
        !error_result(h, r)
    }
}
unsafe fn load(
    h: &ReadHost,
    name: *mut u8,
    lang: *mut u8,
    old: *mut Slang,
    silent: bool,
) -> *mut Slang {
    unsafe {
        let fd = crate::filesystem::reovim_os_fopen(name, c"r".as_ptr().cast());
        let mut p = ptr::null_mut();
        let mut stack = false;
        let ok = if fd.is_null() {
            if !silent {
                crate::message::semsg_fmt(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            } else if *h.verbose > 2 {
                (h.reading)(true, name);
            }
            false
        } else {
            if *h.verbose > 2 {
                (h.reading)(false, name);
            }
            p = if old.is_null() {
                let q = dictionary::reovim_spell_dictionary_alloc(lang, d(h));
                (*q).sl_fname = allocation::reovim_xstrdup(name, d(h).allocation);
                (*q).sl_add =
                    !strstr(crate::paths::path_tail(name), c".add.spl".as_ptr().cast()).is_null();
                q
            } else {
                old
            };
            crate::runtime::reovim_estack_push(9, name, 0);
            stack = true;
            contents(h, fd, p, name)
        };
        if ok {
            if old.is_null() && !lang.is_null() {
                (*p).sl_next = *d(h).first_language;
                *d(h).first_language = p;
            }
        } else {
            if !lang.is_null() {
                *lang = 0;
            }
            if !p.is_null() && old.is_null() {
                dictionary::reovim_spell_dictionary_free(p, d(h));
            }
            p = ptr::null_mut();
        }
        if !fd.is_null() {
            fclose(fd);
        }
        if stack {
            crate::runtime::reovim_estack_pop();
        }
        p
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native provides valid stream, dictionary, table and allocation ownership contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const ReadHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_spell_file_magic,magic,(fd:*mut c_void)->i32);
export!(reovim_spell_file_counted,cnt_string,(fd:*mut c_void,n:i32,c:*mut i32)->*mut u8);
export!(reovim_spell_file_region,region,(fd:*mut c_void,p:*mut Slang,n:i32)->i32);
export!(reovim_spell_file_charflags,read_charflags,(fd:*mut c_void)->i32);
export!(reovim_spell_file_prefcond,prefcond,(fd:*mut c_void,p:*mut Slang)->i32);
export!(reovim_spell_file_rep,rep,(fd:*mut c_void,g:*mut GArray,f:*mut i16)->i32);
export!(reovim_spell_file_sal,sal,(fd:*mut c_void,p:*mut Slang)->i32);
export!(reovim_spell_file_words,words,(fd:*mut c_void,p:*mut Slang,n:i32)->i32);
export!(reovim_spell_file_sofo,read_sofo,(fd:*mut c_void,p:*mut Slang)->i32);
export!(reovim_spell_file_compound,compound,(fd:*mut c_void,p:*mut Slang,n:i32)->i32);
export!(reovim_spell_file_set_sofo,sofo,(p:*mut Slang,f:*const u8,t:*const u8)->i32);
export!(reovim_spell_file_sal_first,sal_first,(p:*mut Slang)->());
export!(reovim_spell_file_wide,wide,(s:*const u8)->*mut i32);
export!(reovim_spell_file_tree,tree,(fd:*mut c_void,b:*mut *mut u8,n:*mut i32,i:*mut *mut i32,p:bool,c:i32)->i32);
#[allow(clippy::too_many_arguments)]
/// # Safety
/// Arrays and Native recursion/index arguments obey the existing tree reader bounds.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_file_node(
    fd: *mut c_void,
    b: *mut u8,
    i: *mut i32,
    max: i32,
    start: i32,
    p: bool,
    c: i32,
    z: i32,
    host: *const ReadHost,
) -> i32 {
    unsafe { node(&*host, fd, b, i, max, start, p, c, z) }
}
export!(reovim_spell_file_set_charflags,charflags,(f:*const u8,n:i32,t:*const u8)->());
export!(reovim_spell_file_finish,finish,(t:*mut Table)->i32);
export!(reovim_spell_file_map,map,(p:*mut Slang,s:*const u8)->());
export!(reovim_spell_file_load,load,(f:*mut u8,l:*mut u8,p:*mut Slang,s:bool)->*mut Slang);
crate::foundations::layout!(
    reovim_spell_file_read_layout,
    ReadHost {
        language,
        verbose,
        reading
    }
);
