//! Spell dump traversal, information and replacement share canonical editor owners.
use crate::{
    regex_types::Position,
    spell_characters as characters, spell_dictionary as dictionary, spell_language as language,
    spell_models::Slang,
    upcalls::{
        reovim_upcall_l2_undo_global_ptr, reovim_upcall_l2_undo_msg_end as msg_end,
        reovim_upcall_l2_undo_msg_ext_set_kind as msg_ext_set_kind,
        reovim_upcall_l2_undo_msg_start as msg_start,
        reovim_upcall_l2s_inserted_bytes as change_inserted,
        reovim_upcall_l2s_ml_append_current as ml_append_current,
        reovim_upcall_l2s_ml_delete_current as ml_delete_current,
        reovim_upcall_l2s_ml_get_buf as ml_get_buf,
        reovim_upcall_l2s_ml_get_buf_len as ml_get_length,
        reovim_upcall_l2s_ml_replace_current as ml_replace_current,
        reovim_upcall_l3_out_do_search as do_search,
        reovim_upcall_l3_out_ex_dump_open_new_buf as ex_dump_open_new_buf,
        reovim_upcall_l3_out_msg_putchar as msg_putchar,
        reovim_upcall_l3_sugcmd_msg_puts as msg_puts,
        reovim_upcall_l3_sugcmd_undo_save_cursor as undo_save_cursor,
        reovim_upcall_l4e_sub_message as sub_message,
        reovim_upcall_l5i_compl_add_infercase as compl_add_infercase,
        reovim_upcall_l5i_compl_check_keys as compl_check_keys,
        reovim_upcall_l5i_compl_interrupted as compl_interrupted,
        reovim_upcall_l5i_os_line_breakcheck as os_line_breakcheck,
        reovim_upcall_l6s_redraw_later as redraw_later,
    },
};
use core::{ffi::c_void, ptr};
use reovim_base::allocation;
use reovim_base::upcalls::emsg_cstr as emsg;
use reovim_base::{
    render, text,
    text_unicode::{self, reovim_utf8proc_decompose_casefold as utf8proc_decompose_char},
};

const IOSIZE: usize = 1025;
const UPD_NOT_VALID: i32 = 40;
const UTF8PROC_CASEFOLD: i32 = 1024;
const OFF_W_CURSOR: usize = reovim_base::typed_refs::win::CURSOR.offset();

const KEEP: i32 = 1;
const COUNT: i32 = 2;
const ICASE: i32 = 4;
const ONE: i32 = 8;
const ALL: i32 = 16;
use crate::spell_dictionary::field;
pub(crate) fn window() -> *mut c_void {
    // SAFETY: `curwin_ptr` returns a valid pointer to the global current window slot.
    unsafe {
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>()
    }
}
fn cursor() -> *mut Position {
    field(window(), OFF_W_CURSOR)
}
pub(crate) fn buffer() -> *mut c_void {
    // SAFETY: `curbuf_ptr` returns a valid pointer to the global current buffer slot.
    unsafe {
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(21).cast::<*mut core::ffi::c_void>()
    }
}
fn line_count() -> i32 {
    // SAFETY: `buffer()` is a live buffer pointer on the main editor thread.
    unsafe {
        reovim_base::typed_refs::LiveBuffer::from_raw(buffer())
            .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES))
    }
}
use crate::spell_suggest_list::win_lang_slice;
/// Case-folded equality of the first `n` bytes of `a` and `b`; a NUL also ends either side.
pub(crate) fn case_equal(a: &[u8], b: &[u8], n: usize) -> bool {
    let a = &a[..a.len().min(n)];
    let b = &b[..b.len().min(n)];
    // SAFETY: `reovim_text_utf_compare` reads at most `a.len()` / `b.len()` bytes from each
    // pointer, and both slices own that many bytes.
    unsafe {
        text_unicode::reovim_text_utf_compare(
            a.as_ptr(),
            b.as_ptr(),
            a.len(),
            b.len(),
            UTF8PROC_CASEFOLD,
            utf8proc_decompose_char,
        ) == 0
    }
}
use ml_append_current as append;
fn format(parts: &[&[u8]]) {
    // SAFETY: `reovim_upcall_l2_undo_global_ptr(9)` returns `NameBuff` with at least `IOSIZE` writable bytes.
    let buf = unsafe {
        core::slice::from_raw_parts_mut(reovim_upcall_l2_undo_global_ptr(9).cast::<u8>(), IOSIZE)
    };
    language::join(buf, parts);
}
// Keep the Native argument boundary without an extra one-use context type.
#[allow(clippy::too_many_arguments)]
fn word(
    lang: *mut Slang,
    input: *mut u8,
    pattern: *mut u8,
    direction: *mut i32,
    dumpflags: i32,
    wordflags: i32,
    n: i32,
) {
    // SAFETY: Caller passes live `lang`, NUL-terminated `input`, and optional NUL-terminated `pattern`/`direction`.
    unsafe {
        let mut fixed = [0u8; 254];
        let mut tagged = [0u8; 264];
        let mut keep = false;
        let mut flags = wordflags;
        if dumpflags & ONE != 0 {
            flags |= 2;
        }
        if dumpflags & ALL != 0 {
            flags |= 4;
        }
        let mut p = if dumpflags & KEEP == 0 && flags & 0xc6 != 0 {
            characters::reovim_spell_make_case(input, fixed.as_mut_ptr(), flags);
            fixed.as_mut_ptr()
        } else {
            if dumpflags & KEEP != 0
                && (characters::reovim_spell_caps(input, ptr::null()) & 0x80 == 0
                    || flags & 0x40 != 0)
            {
                keep = true;
            }
            input
        };
        let untagged = p;
        if pattern.is_null() {
            if flags & (0x10 | 8 | 1) != 0 || keep {
                let mut len = text::length(p);
                ptr::copy_nonoverlapping(p, tagged.as_mut_ptr(), len);
                tagged[len] = b'/';
                len += 1;
                if keep {
                    tagged[len] = b'=';
                    len += 1;
                }
                if flags & 0x10 != 0 {
                    tagged[len] = b'!';
                    len += 1;
                } else if flags & 8 != 0 {
                    tagged[len] = b'?';
                    len += 1;
                }
                if flags & 1 != 0 {
                    for i in 0..7 {
                        if flags & (0x10000 << i) != 0 {
                            tagged[len] = b'1' + i;
                            len += 1;
                        }
                    }
                }
                tagged[len] = 0;
                p = tagged.as_mut_ptr();
            }
            if dumpflags & COUNT != 0 {
                let untagged_bytes = core::ffi::CStr::from_ptr(untagged.cast()).to_bytes();
                if let Some(count) = (*lang).wordcount(untagged_bytes) {
                    let mut digits = [0u8; 6];
                    let mut at = 5;
                    let mut count = u32::from(count);
                    loop {
                        at -= 1;
                        digits[at] = b'0' + (count % 10) as u8;
                        count /= 10;
                        if count == 0 {
                            break;
                        }
                    }
                    format(&[untagged_bytes, b"\t", &digits[at..5]]);
                    p = reovim_upcall_l2_undo_global_ptr(9).cast();
                }
            }
            let _ = append(n, p, 0, 0);
        } else {
            let size = text::length(pattern);
            let equal = if dumpflags & ICASE != 0 {
                case_equal(
                    core::ffi::CStr::from_ptr(p.cast()).to_bytes(),
                    core::ffi::CStr::from_ptr(pattern.cast()).to_bytes(),
                    size,
                )
            } else {
                crate::spell_lookup::cstr_prefix_eq(
                    core::ffi::CStr::from_ptr(p.cast()).to_bytes(),
                    core::ffi::CStr::from_ptr(pattern.cast()).to_bytes(),
                    size,
                )
            };
            if equal
                && compl_add_infercase(
                    p,
                    text::length(p) as i32,
                    *reovim_upcall_l2_undo_global_ptr(18).cast::<i32>() != 0,
                    ptr::null_mut(),
                    *direction,
                    false,
                    0,
                ) == 1
            {
                *direction = 1;
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn prefixes(
    lang: *mut Slang,
    input: *mut u8,
    pattern: *mut u8,
    direction: *mut i32,
    dumpflags: i32,
    flags: i32,
    start: i32,
) -> i32 {
    // SAFETY: Caller passes live `lang`, NUL-terminated `input`, and optional NUL-terminated `pattern`/`direction`.
    unsafe {
        let mut indices = [0i32; 254];
        let mut current = [0i32; 254];
        let mut prefix = [0u8; 254];
        let mut upper = [0u8; 254];
        let mut n = start;
        let c = render::decode_bounded(input, usize::MAX).unwrap().1;
        let has_upper = characters::capital(c) != c;
        if has_upper {
            characters::reovim_spell_onecap(input, upper.as_mut_ptr(), true);
        }
        let bytes = (*lang).sl_ptrie.byts_ptr();
        let next = (*lang).sl_ptrie.idxs_ptr();
        if !bytes.is_null() {
            let mut depth: i32 = 0;
            current[0] = 1;
            while depth >= 0
                && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
            {
                let d = depth as usize;
                let mut node = indices[d];
                let length = i32::from(*bytes.add(node as usize));
                if current[d] > length {
                    depth -= 1;
                    os_line_breakcheck();
                } else {
                    node += current[d];
                    current[d] += 1;
                    let byte = *bytes.add(node as usize);
                    if byte == 0 {
                        let mut count = 1;
                        while count < length {
                            if *bytes.add((node + count) as usize) != 0 {
                                break;
                            }
                            count += 1;
                        }
                        current[d] += count - 1;
                        let accepted = dictionary::prefix(
                            count,
                            node,
                            flags,
                            core::ffi::CStr::from_ptr(input.cast()),
                            &mut *lang,
                            false,
                        );
                        if accepted != 0 {
                            text::reovim_text_strlcpy(prefix.as_mut_ptr().add(d), input, 254 - d);
                            word(
                                lang,
                                prefix.as_mut_ptr(),
                                pattern,
                                direction,
                                dumpflags,
                                if accepted & 0x01000000 != 0 {
                                    flags | 8
                                } else {
                                    flags
                                },
                                n,
                            );
                            if n != 0 {
                                n += 1;
                            }
                        }
                        if has_upper {
                            let accepted = dictionary::prefix(
                                count,
                                node,
                                flags,
                                core::ffi::CStr::from_ptr(upper.as_ptr().cast()),
                                &mut *lang,
                                true,
                            );
                            if accepted != 0 {
                                text::reovim_text_strlcpy(
                                    prefix.as_mut_ptr().add(d),
                                    upper.as_ptr(),
                                    254 - d,
                                );
                                word(
                                    lang,
                                    prefix.as_mut_ptr(),
                                    pattern,
                                    direction,
                                    dumpflags,
                                    if accepted & 0x01000000 != 0 {
                                        flags | 8
                                    } else {
                                        flags
                                    },
                                    n,
                                );
                                if n != 0 {
                                    n += 1;
                                }
                            }
                        }
                    } else {
                        prefix[d] = byte;
                        depth += 1;
                        indices[depth as usize] = *next.add(node as usize);
                        current[depth as usize] = 1;
                    }
                }
            }
        }
        n
    }
}
fn dump(pattern: *mut u8, ignore: i32, direction: *mut i32, initial: i32) {
    // SAFETY: Caller passes valid optional `pattern`, `direction`, and live editor spell language list.
    unsafe {
        let mut indices = [0i32; 254];
        let mut current = [0i32; 254];
        let mut input = [0u8; 254];
        let mut n = 0;
        let mut regions: *const u8 = ptr::null();
        let mut do_region = true;
        let mut flags = initial;
        if !pattern.is_null() {
            if ignore != 0 {
                flags |= ICASE;
            } else {
                let caps = characters::reovim_spell_caps(pattern, ptr::null());
                if caps == 2 {
                    flags |= ONE;
                } else if caps == 4
                    && text::length(pattern)
                        > characters::cluster_len_spell(
                            core::ffi::CStr::from_ptr(pattern.cast()).to_bytes(),
                            characters::arabic_shaping(),
                        )
                {
                    flags |= ALL;
                }
            }
        }
        let langs = win_lang_slice();
        for lp in langs {
            let p = (*lp.lp_slang).sl_regions.as_ptr();
            if *p != 0 {
                if regions.is_null() {
                    regions = p;
                } else if core::ffi::CStr::from_ptr(regions.cast()).to_bytes()
                    != core::ffi::CStr::from_ptr(p.cast()).to_bytes()
                {
                    do_region = false;
                    break;
                }
            }
        }
        if do_region && !regions.is_null() && pattern.is_null() {
            format(&[
                b"/regions=",
                core::ffi::CStr::from_ptr(regions.cast()).to_bytes(),
            ]);
            let _ = append(n, reovim_upcall_l2_undo_global_ptr(9).cast(), 0, 0);
            n += 1;
        } else {
            do_region = false;
        }
        for lp in langs {
            let lang = lp.lp_slang;
            if (*lang).sl_ftrie.is_empty() {
                continue;
            }
            if pattern.is_null() {
                format(&[b"# file: ", (*lang).fname_bytes()]);
                let _ = append(n, reovim_upcall_l2_undo_global_ptr(9).cast(), 0, 0);
                n += 1;
            }
            let patlen = if !pattern.is_null() && (*lang).sl_ptrie.is_empty() {
                text::length(pattern) as i32
            } else {
                -1
            };
            for round in 1..=2 {
                let (bytes, next) = if round == 1 {
                    flags &= !KEEP;
                    ((*lang).sl_ftrie.byts_ptr(), (*lang).sl_ftrie.idxs_ptr())
                } else {
                    flags |= KEEP;
                    ((*lang).sl_ktrie.byts_ptr(), (*lang).sl_ktrie.idxs_ptr())
                };
                if bytes.is_null() {
                    continue;
                }
                let mut depth: i32 = 0;
                indices[0] = 0;
                current[0] = 1;
                while depth >= 0
                    && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
                    && (pattern.is_null() || !compl_interrupted())
                {
                    let d = depth as usize;
                    if current[d] > i32::from(*bytes.add(indices[d] as usize)) {
                        depth -= 1;
                        os_line_breakcheck();
                        compl_check_keys(50, false);
                    } else {
                        let node = indices[d] + current[d];
                        current[d] += 1;
                        let code = *bytes.add(node as usize);
                        if code == 0 || depth >= 253 {
                            let mut wordflags = *next.add(node as usize);
                            if (round == 2 || wordflags & 0x80 == 0)
                                && wordflags & 0x200 == 0
                                && (do_region
                                    || wordflags & 1 == 0
                                    || (wordflags as u32 >> 16) & lp.lp_region as u32 != 0)
                            {
                                input[d] = 0;
                                if !do_region {
                                    wordflags &= !1;
                                }
                                let prefix = (wordflags as u32 >> 24) as i32;
                                if prefix == 0 || current[d] == 2 {
                                    word(
                                        lang,
                                        input.as_mut_ptr(),
                                        pattern,
                                        direction,
                                        flags,
                                        wordflags,
                                        n,
                                    );
                                    if pattern.is_null() {
                                        n += 1;
                                    }
                                }
                                if prefix != 0 {
                                    n = prefixes(
                                        lang,
                                        input.as_mut_ptr(),
                                        pattern,
                                        direction,
                                        flags,
                                        wordflags,
                                        n,
                                    );
                                }
                            }
                        } else {
                            input[d] = code;
                            depth += 1;
                            indices[depth as usize] = *next.add(node as usize);
                            current[depth as usize] = 1;
                            if depth <= patlen
                                && !case_equal(
                                    &input,
                                    core::ffi::CStr::from_ptr(pattern.cast()).to_bytes(),
                                    depth as usize,
                                )
                            {
                                depth -= 1;
                            }
                        }
                    }
                }
            }
        }
    }
}
fn info() {
    // SAFETY: Caller invokes `:spellinfo` on a live editor window with valid spell language table.
    unsafe {
        if characters::reovim_spell_no_check(window()) {
            return;
        }
        msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        msg_start();
        let langs = win_lang_slice();
        for (i, lp) in langs.iter().enumerate() {
            if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                break;
            }
            msg_puts(c"file: ".as_ptr().cast());
            msg_puts((*lp.lp_slang).fname_ptr());
            let info = (*lp.lp_slang).sl_info.as_deref();
            if i < langs.len() || info.is_some() {
                msg_putchar(10);
            }
            if let Some(p) = info {
                msg_puts(p.as_ptr());
                if i + 1 < langs.len() {
                    msg_putchar(10);
                }
            }
        }
        msg_end();
    }
}
fn ex_dump(forceit: bool) {
    // SAFETY: Caller invokes `:spelldump` on a live editor window.
    unsafe {
        if characters::reovim_spell_no_check(window()) {
            return;
        }
        if !ex_dump_open_new_buf() {
            return;
        }
        dump(
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            if forceit { COUNT } else { 0 },
        );
        if line_count() > 1 {
            let _ = ml_delete_current(line_count(), 0);
        }
        redraw_later(window(), UPD_NOT_VALID);
    }
}
fn replace() {
    // SAFETY: Caller invokes `:spellrepall` on a live editor buffer and window.
    unsafe {
        let saved = *cursor();
        let wrap = *crate::upcalls::reovim_upcall_l2_undo_global_ptr(30).cast::<i32>() != 0;
        let mut previous = 0;
        let Some((from_buf, to_buf)) = dictionary::clone_repl_pair() else {
            emsg(c"E752: No previous spell replacement".as_ptr().cast());
            return;
        };
        let from_bytes = &from_buf[..from_buf.len() - 1];
        let to_bytes = &to_buf[..to_buf.len() - 1];
        let fromlen = from_bytes.len();
        let tolen = to_bytes.len();
        let difference = tolen as i64 - fromlen as i64;
        let mut pattern_buf = Vec::with_capacity(fromlen + 7);
        pattern_buf.extend_from_slice(b"\\V\\<");
        pattern_buf.extend_from_slice(from_bytes);
        pattern_buf.extend_from_slice(b"\\>\0");
        let length = pattern_buf.len() - 1;
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(30).cast::<i32>() = 0;
        reovim_base::editor_globals::set_sub_nsubs(0);
        reovim_base::editor_globals::set_sub_nlines(0);
        (*cursor()).line = 0;
        loop {
            if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
                || do_search(pattern_buf.as_mut_ptr(), length) == 0
                || !undo_save_cursor()
            {
                break;
            }
            let old = ml_get_buf(buffer(), (*cursor()).line);
            if difference <= 0
                || !crate::spell_lookup::cstr_prefix_eq(
                    core::ffi::CStr::from_ptr(old.add((*cursor()).col as usize).cast()).to_bytes(),
                    to_bytes,
                    tolen,
                )
            {
                let size =
                    (i64::from(ml_get_length(buffer(), (*cursor()).line)) + difference) as usize;
                let new = allocation::reovim_xmalloc(size + 1).cast::<u8>();
                let col = (*cursor()).col as usize;
                ptr::copy_nonoverlapping(old, new, col);
                ptr::copy_nonoverlapping(to_buf.as_ptr(), new.add(col), tolen + 1);
                let suffix = old.add((*cursor()).col as usize + fromlen);
                ptr::copy_nonoverlapping(
                    suffix,
                    new.add(text::length(new)),
                    text::length(suffix) + 1,
                );
                let _ = ml_replace_current((*cursor()).line, new, false);
                change_inserted(
                    (*cursor()).line,
                    (*cursor()).col,
                    fromlen as i32,
                    tolen as i32,
                );
                if (*cursor()).line != previous {
                    reovim_base::editor_globals::add_sub_nlines(1);
                    previous = (*cursor()).line;
                }
                reovim_base::editor_globals::add_sub_nsubs(1);
            }
            (*cursor()).col += tolen as i32;
        }
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(30).cast::<i32>() = i32::from(wrap);
        *cursor() = saved;
        if reovim_base::editor_globals::sub_nsubs() == 0 {
            crate::spell_affix::semsg_fmt(
                b"E753: Not found: %s",
                &[crate::spell_affix::FormatArg::Bytes(from_bytes)],
            );
        } else {
            sub_message(false);
        }
    }
}
/// # Safety
/// Called on the main editor thread for `:spellrepall`.
pub unsafe extern "C-unwind" fn reovim_spell_output_replace_inner() {
    replace();
}

/// # Safety
/// Called on the main editor thread for `:spellinfo`.
pub unsafe extern "C-unwind" fn reovim_spell_output_info_inner() {
    info();
}

/// # Safety
/// Called on the main editor thread for `:spelldump`.
pub unsafe extern "C-unwind" fn reovim_spell_output_ex_dump_force(forceit: bool) {
    ex_dump(forceit);
}

macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native records and callbacks follow the original dump,completion and edit ownership contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{
    $inner($($a),*)
}
};}
export!(reovim_spell_output_dump,dump,(p:*mut u8,i:i32,d:*mut i32,f:i32)->());
export!(reovim_spell_output_word,word,(s:*mut Slang,w:*mut u8,p:*mut u8,d:*mut i32,f:i32,b:i32,n:i32)->());
export!(reovim_spell_output_prefixes,prefixes,(s:*mut Slang,w:*mut u8,p:*mut u8,d:*mut i32,f:i32,b:i32,n:i32)->i32);
