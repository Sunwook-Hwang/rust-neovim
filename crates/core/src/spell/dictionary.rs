//! Dictionary lifetime, compound and syllable rules use canonical Rust owners.
use super::{
    characters::{self, OFF_B_P_SPL, OFF_B_SPELL_ISMW, OFF_B_SPELL_ISMW_MB, OFF_W_P_SPELL},
    models::*,
    retired::{
        BUF_SIZE, first_lang, firstbuf, firstwin, int_wordlist, p_arshape, p_tbidi,
        reovim_allocation_host, reovim_hash_host, reovim_regex_boundary_host,
        reovim_storage_lifecycle_host, reovim_value_host, repl_from, repl_to,
        utf8proc_grapheme_break_stateful,
    },
};
use crate::{
    allocation,
    garray::{self, GArray},
    hashtab,
    regex::boundaries,
    storage::memline::lifecycle,
    text, text_unicode, unicode,
};
use core::{ffi::c_void, mem, ptr};

const OFF_B_SPELL: usize = 11171;
const OFF_B_P_SWF: usize = 10672;
pub(super) const OFF_B_NEXT: usize = 120;
pub(super) const OFF_BUF_LANGP: usize = 12056;
pub(super) const OFF_W_NEXT: usize = 112;

// Reuse the first scalar only within this live cluster; never cache option state.
unsafe fn character_length(p: *const u8) -> (i32, usize) {
    unsafe {
        let decoded = crate::render::decode_bounded(p, usize::MAX).unwrap();
        let length = crate::grapheme::decoded_cluster::<false>(
            p,
            usize::MAX,
            decoded,
            utf8proc_grapheme_break_stateful,
            p_arshape != 0 && p_tbidi == 0,
        );
        (decoded.1, length)
    }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn free_slot<T>(p: *mut *mut T) {
    unsafe {
        (reovim_value_host.free)((*p).cast());
        *p = ptr::null_mut();
    }
}
unsafe fn alloc(lang: *mut u8) -> *mut Slang {
    unsafe {
        let p = allocation::reovim_xcalloc(
            1,
            mem::size_of::<Slang>(),
            &raw const reovim_allocation_host,
        )
        .cast::<Slang>();
        if !lang.is_null() {
            (*p).sl_name = allocation::reovim_xstrdup(lang, &raw const reovim_allocation_host);
        }
        let array = reovim_value_host.array;
        garray::reovim_ga_init(array, &mut (*p).sl_rep, mem::size_of::<FromTo>() as i32, 10);
        garray::reovim_ga_init(
            array,
            &mut (*p).sl_repsal,
            mem::size_of::<FromTo>() as i32,
            10,
        );
        (*p).sl_compmax = 254;
        (*p).sl_compsylmax = 254;
        hashtab::reovim_hash_init(&mut (*p).sl_wordcount);
        p
    }
}
unsafe fn free_fromto(p: *mut FromTo) {
    unsafe {
        (reovim_value_host.free)((*p).ft_from.cast());
        (reovim_value_host.free)((*p).ft_to.cast());
    }
}
unsafe fn free_sal(p: *mut SalItem) {
    unsafe {
        let free = reovim_value_host.free;
        free((*p).sm_lead.cast());
        free((*p).sm_to.cast());
        free((*p).sm_lead_w.cast());
        free((*p).sm_oneof_w.cast());
        free((*p).sm_to_w.cast());
    }
}
unsafe fn clear_deep<T, F: FnMut(*mut T)>(g: *mut GArray, mut free: F) {
    unsafe {
        if !(*g).data.is_null() {
            let mut i = 0;
            while i < (*g).len {
                free((*g).data.cast::<T>().add(i as usize));
                i += 1;
            }
        }
        garray::reovim_ga_clear(reovim_value_host.array, g);
    }
}
unsafe fn close_buffer(b: *mut c_void) {
    unsafe {
        if b.is_null() {
            return;
        }
        lifecycle::reovim_storage_close(b, 1, &raw const reovim_storage_lifecycle_host);
        (reovim_value_host.free)(b);
    }
}
unsafe fn clear_suggestion(p: *mut Slang) {
    unsafe {
        free_slot(&mut (*p).sl_sbyts);
        free_slot(&mut (*p).sl_sidxs);
        close_buffer((*p).sl_sugbuf);
        (*p).sl_sugbuf = ptr::null_mut();
        (*p).sl_sugloaded = false;
        (*p).sl_sugtime = 0;
    }
}
unsafe fn clear(p: *mut Slang) {
    unsafe {
        free_slot(&mut (*p).sl_fbyts);
        free_slot(&mut (*p).sl_kbyts);
        free_slot(&mut (*p).sl_pbyts);
        free_slot(&mut (*p).sl_fidxs);
        free_slot(&mut (*p).sl_kidxs);
        free_slot(&mut (*p).sl_pidxs);
        clear_deep(&mut (*p).sl_rep, |x| free_fromto(x));
        clear_deep(&mut (*p).sl_repsal, |x| free_fromto(x));
        if (*p).sl_sofo {
            clear_deep::<*mut c_void, _>(&mut (*p).sl_sal, |x| (reovim_value_host.free)(*x));
        } else {
            clear_deep(&mut (*p).sl_sal, |x| free_sal(x));
        }
        let mut i = 0;
        while i < (*p).sl_prefixcnt {
            boundaries::reovim_regex_free_program(
                *(*p).sl_prefprog.add(i as usize),
                &raw const reovim_regex_boundary_host,
            );
            i += 1;
        }
        (*p).sl_prefixcnt = 0;
        free_slot(&mut (*p).sl_prefprog);
        free_slot(&mut (*p).sl_info);
        free_slot(&mut (*p).sl_midword);
        boundaries::reovim_regex_free_program(
            (*p).sl_compprog,
            &raw const reovim_regex_boundary_host,
        );
        (*p).sl_compprog = ptr::null_mut();
        free_slot(&mut (*p).sl_comprules);
        free_slot(&mut (*p).sl_compstartflags);
        free_slot(&mut (*p).sl_compallflags);
        free_slot(&mut (*p).sl_syllable);
        garray::reovim_ga_clear(reovim_value_host.array, &mut (*p).sl_syl_items);
        garray::reovim_ga_clear_strings(reovim_value_host.array, &mut (*p).sl_comppat);
        hashtab::reovim_hash_clear_all(&mut (*p).sl_wordcount, 2, &raw const reovim_hash_host);
        hashtab::reovim_hash_init(&mut (*p).sl_wordcount);
        hashtab::reovim_hash_clear_all(&mut (*p).sl_map_hash, 0, &raw const reovim_hash_host);
        clear_suggestion(p);
        (*p).sl_compmax = 254;
        (*p).sl_compminlen = 0;
        (*p).sl_compsylmax = 254;
        (*p).sl_regions[0] = 0;
    }
}
unsafe fn free(p: *mut Slang) {
    unsafe {
        (reovim_value_host.free)((*p).sl_name.cast());
        (reovim_value_host.free)((*p).sl_fname.cast());
        clear(p);
        (reovim_value_host.free)(p.cast());
    }
}
unsafe fn count_word(p: *mut Slang, word: *mut u8, len: i32, count: u8) {
    unsafe {
        let mut bytes = [0; 254];
        let key = if len == -1 {
            word
        } else if len >= 254 {
            return;
        } else {
            ptr::copy_nonoverlapping(word, bytes.as_mut_ptr(), len as usize);
            bytes[len as usize] = 0;
            bytes.as_mut_ptr()
        };
        let hash = crate::reovim_hash_hash(key);
        let size = text::length(key);
        let table = &mut (*p).sl_wordcount;
        let item = hashtab::reovim_hash_lookup_host(
            table.array,
            table.mask,
            key,
            size,
            hash,
            &raw const reovim_hash_host,
        );
        if (*item).key.is_null() || (*item).key == reovim_hash_host.removed {
            let record =
                allocation::reovim_xmalloc(2 + size + 1, &raw const reovim_allocation_host)
                    .cast::<u8>();
            ptr::copy_nonoverlapping(key, record.add(2), size + 1);
            *record.cast::<u16>() = count.into();
            hashtab::reovim_hash_add_item_full(
                table,
                item,
                record.add(2),
                hash,
                &raw const reovim_hash_host,
            );
        } else {
            let c = (*item).key.sub(2).cast_mut().cast::<u16>();
            *c = (*c).wrapping_add(count.into());
            if *c < u16::from(count) {
                *c = u16::MAX;
            }
        }
    }
}
unsafe fn init_syllables(p: *mut Slang) -> i32 {
    unsafe {
        garray::reovim_ga_init(
            reovim_value_host.array,
            &mut (*p).sl_syl_items,
            mem::size_of::<Syllable>() as i32,
            4,
        );
        let mut slash = text_unicode::reovim_text_strchr((*p).sl_syllable, 47);
        while !slash.is_null() {
            *slash = 0;
            let start = slash.add(1);
            if *start == 0 {
                break;
            }
            slash = text_unicode::reovim_text_strchr(start, 47);
            let len = if slash.is_null() {
                text::length(start)
            } else {
                slash.offset_from(start) as usize
            };
            if len >= 30 {
                return -2;
            }
            let a = &mut (*p).sl_syl_items;
            garray::reovim_ga_grow(reovim_value_host.array, a, 1);
            let syl = a.data.cast::<Syllable>().add(a.len as usize);
            a.len += 1;
            ptr::copy_nonoverlapping(start, (*syl).sy_chars.as_mut_ptr(), len);
            (*syl).sy_chars[len] = 0;
            (*syl).sy_len = len as i32;
        }
        1
    }
}
unsafe extern "C" {
    #[link_name = "strncmp"]
    fn native_strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, n: usize) -> i32;
}
unsafe fn strncmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    unsafe { native_strncmp(a.cast(), b.cast(), n) }
}
unsafe fn syllables(p: *mut Slang, word: *const u8) -> i32 {
    unsafe {
        if (*p).sl_syllable.is_null() {
            return 0;
        }
        let mut count = 0;
        let mut skip = false;
        let mut s = word;
        while *s != 0 {
            if *s == b' ' {
                s = s.add(1);
                count = 0;
                continue;
            }
            let mut length = 0;
            let mut i = 0;
            while i < (*p).sl_syl_items.len {
                let syl = (*p).sl_syl_items.data.cast::<Syllable>().add(i as usize);
                if (*syl).sy_len > length
                    && strncmp(s, (*syl).sy_chars.as_ptr(), (*syl).sy_len as usize) == 0
                {
                    length = (*syl).sy_len;
                }
                i += 1;
            }
            if length != 0 {
                count += 1;
                skip = false;
            } else {
                let (c, len) = character_length(s);
                length = len as i32;
                if text_unicode::reovim_text_strchr((*p).sl_syllable, c).is_null() {
                    skip = false;
                } else if !skip {
                    count += 1;
                    skip = true;
                }
            }
            s = s.add(length as usize);
        }
        count
    }
}
unsafe fn clear_midword(w: *mut c_void) {
    unsafe {
        let s = characters::syntax(w);
        ptr::write_bytes(field::<bool>(s, OFF_B_SPELL_ISMW), false as u8, 256);
        free_slot::<u8>(field(s, OFF_B_SPELL_ISMW_MB));
    }
}
unsafe fn midword(p: *mut Slang, w: *mut c_void) {
    unsafe {
        if (*p).sl_midword.is_null() {
            return;
        }
        let mut s = (*p).sl_midword;
        while *s != 0 {
            let (code, len) = character_length(s);
            let end = s.add(len);
            let syntax = characters::syntax(w);
            if code < 256 && len <= 2 {
                *field::<bool>(syntax, OFF_B_SPELL_ISMW).add(code as usize) = true;
            } else {
                let slot = field::<*mut u8>(syntax, OFF_B_SPELL_ISMW_MB);
                if (*slot).is_null() {
                    *slot = allocation::reovim_xmemdupz(
                        s.cast(),
                        len,
                        &raw const reovim_allocation_host,
                    )
                    .cast();
                } else {
                    let n = text::length(*slot);
                    let new = allocation::reovim_xstrnsave(
                        *slot,
                        n + len,
                        &raw const reovim_allocation_host,
                    );
                    (reovim_value_host.free)((*slot).cast());
                    *slot = new;
                    ptr::copy_nonoverlapping(s, new.add(n), len);
                    *new.add(n + len) = 0;
                }
            }
            s = end;
        }
    }
}
unsafe fn region(r: *const u8, name: *const u8) -> i32 {
    unsafe {
        let mut i = 0;
        loop {
            if *r.add(i) == 0 {
                return 255;
            }
            if *r.add(i) == *name && *r.add(i + 1) == *name.add(1) {
                return (i / 2) as i32;
            }
            i += 2;
        }
    }
}
unsafe fn compound_pattern(p: *mut u8, length: i32, a: *mut GArray) -> bool {
    unsafe {
        let mut i = 0;
        while i + 1 < (*a).len {
            let strings = (*a).data.cast::<*mut u8>();
            let mut pattern = *strings.add(i as usize + 1);
            if strncmp(p.offset(length as isize), pattern, text::length(pattern)) == 0 {
                pattern = *strings.add(i as usize);
                let n = text::length(pattern) as i32;
                if n <= length && strncmp(p.offset((length - n) as isize), pattern, n as usize) == 0
                {
                    return true;
                }
            }
            i += 2;
        }
        false
    }
}
unsafe fn can_compound(p: *mut Slang, word: *const u8, flags: *const u8) -> bool {
    unsafe {
        if (*p).sl_compprog.is_null() {
            return false;
        }
        let mut encoded = [0; 508];
        let mut dst = encoded.as_mut_ptr();
        let mut i = 0;
        while *flags.add(i) != 0 {
            dst = dst.add(unicode::reovim_utf_char2bytes((*flags.add(i)).into(), dst) as usize);
            i += 1;
        }
        *dst = 0;
        if !boundaries::reovim_regex_exec_program(
            &mut (*p).sl_compprog,
            false,
            encoded.as_ptr(),
            0,
            &raw const reovim_regex_boundary_host,
        ) {
            return false;
        }
        if (*p).sl_compsylmax < 254 && syllables(p, word) > (*p).sl_compsylmax {
            return (text::length(flags) as i32) < (*p).sl_compmax;
        }
        true
    }
}
unsafe fn compound_rule(slang: *mut Slang, flags: *const u8) -> bool {
    unsafe {
        let mut p = (*slang).sl_comprules;
        while *p != 0 {
            let mut i = 0;
            loop {
                let c = *flags.add(i);
                if c == 0 {
                    return true;
                }
                if *p == 47 || *p == 0 {
                    break;
                }
                if *p == 91 {
                    let mut matched = false;
                    p = p.add(1);
                    while *p != 93 && *p != 0 {
                        if *p == c {
                            matched = true;
                        }
                        p = p.add(1);
                    }
                    if !matched {
                        break;
                    }
                } else if *p != c {
                    break;
                }
                p = p.add(1);
                i += 1;
            }
            p = text_unicode::reovim_text_strchr(p, 47);
            if p.is_null() {
                break;
            }
            p = p.add(1);
        }
        false
    }
}
unsafe fn prefix(
    total: i32,
    index: i32,
    flags: i32,
    word: *mut u8,
    p: *mut Slang,
    required: bool,
) -> i32 {
    unsafe {
        let id = ((flags as u32) >> 24) as i32;
        let mut count = total - 1;
        while count >= 0 {
            let value = *(*p).sl_pidxs.add((index + count) as usize);
            count -= 1;
            if id != value & 255 || (flags & 0x100 != 0 && value & 0x0200_0000 != 0) {
                continue;
            }
            let prog = (*p)
                .sl_prefprog
                .add((((value as u32) >> 8) & 0xffff) as usize);
            if !(*prog).is_null() {
                if !boundaries::reovim_regex_exec_program(
                    prog,
                    false,
                    word,
                    0,
                    &raw const reovim_regex_boundary_host,
                ) {
                    continue;
                }
            } else if required {
                continue;
            }
            return value;
        }
        0
    }
}
unsafe fn open_buffer() -> *mut c_void {
    unsafe {
        let b = allocation::reovim_xcalloc(1, BUF_SIZE, &raw const reovim_allocation_host);
        *field::<bool>(b, OFF_B_SPELL) = true;
        *field::<i32>(b, OFF_B_P_SWF) = 1;
        if lifecycle::reovim_storage_open(b, &raw const reovim_storage_lifecycle_host) == 0 {
            crate::logging::log_cstr(
                4,
                ptr::null(),
                c"open_buffer",
                line!(),
                true,
                c"Error opening a new memline",
            );
        }
        lifecycle::reovim_storage_open_file(b, &raw const reovim_storage_lifecycle_host);
        b
    }
}
unsafe fn wordlist_filename(out: *mut u8) {
    unsafe {
        let pieces = [
            int_wordlist,
            c".".as_ptr().cast_mut().cast(),
            characters::encoding(),
            c".spl".as_ptr().cast_mut().cast(),
        ];
        let mut used = 0;
        for part in pieces {
            let size = text::length(part);
            let n = size.min(4095 - used);
            ptr::copy_nonoverlapping(part, out.add(used), n);
            used += n;
        }
        *out.add(used) = 0;
    }
}
unsafe fn delete_wordlist() {
    unsafe {
        if int_wordlist.is_null() {
            return;
        }
        let mut file = [0; 4096];
        crate::filesystem::operations::reovim_os_remove(int_wordlist);
        wordlist_filename(file.as_mut_ptr());
        crate::filesystem::operations::reovim_os_remove(file.as_ptr());
        free_slot(&raw mut int_wordlist);
    }
}
unsafe fn free_all() {
    unsafe {
        let mut b = firstbuf;
        while !b.is_null() {
            garray::reovim_ga_clear(reovim_value_host.array, field(b, OFF_BUF_LANGP));
            b = *field(b, OFF_B_NEXT);
        }
        while !first_lang.is_null() {
            let p = first_lang;
            first_lang = (*p).sl_next;
            free(p);
        }
        delete_wordlist();
        free_slot(&raw mut repl_to);
        free_slot(&raw mut repl_from);
    }
}
unsafe fn reload() {
    unsafe {
        characters::reovim_spell_table_init();
        free_all();
        let mut w = firstwin;
        while !w.is_null() {
            let s = characters::syntax(w);
            if **field::<*const u8>(s, OFF_B_P_SPL) != 0 && *field::<i32>(w, OFF_W_P_SPELL) != 0 {
                super::language::reovim_spell_language_parse_direct(w);
                break;
            }
            w = *field(w, OFF_W_NEXT);
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies live dictionary/window records and original allocation, regex and storage contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_spell_dictionary_alloc,alloc,(p:*mut u8)->*mut Slang);
export!(reovim_spell_dictionary_free,free,(p:*mut Slang)->());
export!(reovim_spell_dictionary_fromto_free,free_fromto,(p:*mut FromTo)->());
export!(reovim_spell_dictionary_sal_free,free_sal,(p:*mut SalItem)->());
export!(reovim_spell_dictionary_clear,clear,(p:*mut Slang)->());
export!(reovim_spell_dictionary_suggestion_clear,clear_suggestion,(p:*mut Slang)->());
export!(reovim_spell_dictionary_count_word,count_word,(p:*mut Slang,w:*mut u8,n:i32,c:u8)->());
export!(reovim_spell_dictionary_syllable_init,init_syllables,(p:*mut Slang)->i32);
export!(reovim_spell_dictionary_syllables,syllables,(p:*mut Slang,w:*const u8)->i32);
export!(reovim_spell_dictionary_midword_clear,clear_midword,(w:*mut c_void)->());
export!(reovim_spell_dictionary_midword,midword,(p:*mut Slang,w:*mut c_void)->());
export!(reovim_spell_dictionary_region,region,(r:*const u8,n:*const u8)->i32);
export!(reovim_spell_dictionary_compound_pattern,compound_pattern,(p:*mut u8,n:i32,a:*mut GArray)->bool);
export!(reovim_spell_dictionary_compound,can_compound,(p:*mut Slang,w:*const u8,f:*const u8)->bool);
export!(reovim_spell_dictionary_compound_rule,compound_rule,(p:*mut Slang,f:*const u8)->bool);
export!(reovim_spell_dictionary_prefix,prefix,(n:i32,i:i32,f:i32,w:*mut u8,p:*mut Slang,r:bool)->i32);
export!(reovim_spell_dictionary_open,open_buffer,()->*mut c_void);
export!(reovim_spell_dictionary_close,close_buffer,(b:*mut c_void)->());
export!(reovim_spell_dictionary_wordlist_name,wordlist_filename,(b:*mut u8)->());
export!(reovim_spell_dictionary_wordlist_delete,delete_wordlist,()->());
export!(reovim_spell_dictionary_free_all,free_all,()->());
export!(reovim_spell_dictionary_reload,reload,()->());
