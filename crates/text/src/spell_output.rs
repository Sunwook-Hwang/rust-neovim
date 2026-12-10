//! Spell dump traversal, information and replacement share canonical editor owners.
use crate::{
    regex_types::Position,
    spell_affix::{FormatArg, semsg_fmt},
    spell_characters as characters, spell_dictionary as dictionary, spell_language as language,
    spell_models::{Language, Slang},
    spell_suggest_list::win_lang_slice,
    spell_wordfile::{check_interrupt, copy_cstr_buf, cstr_bytes},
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
        reovim_upcall_l6s_redraw_later as redraw_later,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::typed_refs::{LiveBuffer, LiveWindowMut, win};
use reovim_base::{allocation, editor_globals, render, text_unicode, unicode, utf8, utf8proc};

const IOSIZE: usize = 1025;
const UPD_NOT_VALID: i32 = 40;

const KEEP: i32 = 1;
const COUNT: i32 = 2;
const ICASE: i32 = 4;
const ONE: i32 = 8;
const ALL: i32 = 16;

pub(crate) fn window() -> *mut c_void {
    // SAFETY: `curwin_ptr` returns a valid pointer to the global current window slot.
    unsafe {
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>()
    }
}

pub(crate) fn buffer() -> *mut c_void {
    // SAFETY: `curbuf_ptr` returns a valid pointer to the global current buffer slot.
    unsafe {
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(21).cast::<*mut core::ffi::c_void>()
    }
}

fn line_count() -> i32 {
    // SAFETY: `buffer()` is a live buffer pointer on the main editor thread.
    unsafe { LiveBuffer::from_raw(buffer()).map_or(0, LiveBuffer::line_count) }
}

fn with_curwin_mut<R>(f: impl FnOnce(&mut LiveWindowMut<'_>) -> R) -> Option<R> {
    // SAFETY: `window()` is a live window pointer on the main editor thread.
    let mut win = unsafe { LiveWindowMut::from_raw(window()) }?;
    Some(f(&mut win))
}

fn no_spell_check() -> bool {
    // SAFETY: `window()` is a live window pointer on the main editor thread.
    unsafe { characters::reovim_spell_no_check(window()) }
}

fn append_line(n: i32, line_z: &CStr) {
    // SAFETY: `line_z` is NUL-terminated and `ml_append_current` runs on the main editor thread.
    unsafe {
        let _ = ml_append_current(n, line_z.as_ptr().cast_mut().cast(), 0, 0);
    }
}

fn add_completion_infercase(word_z: &CStr, len: i32, dir: i32) -> i32 {
    // SAFETY: Slot 18 (`p_ic`) is an `i32` global and `word_z` is NUL-terminated.
    unsafe {
        let ic = *reovim_upcall_l2_undo_global_ptr(18).cast::<i32>() != 0;
        compl_add_infercase(
            word_z.as_ptr().cast_mut().cast(),
            len,
            ic,
            ptr::null_mut(),
            dir,
            false,
            0,
        )
    }
}

fn lang_slang(lp: &Language) -> &Slang {
    // SAFETY: `Language` entries in `win_lang_slice()` reference live `Slang` allocations.
    unsafe { &*lp.lp_slang }
}

fn is_compl_interrupted() -> bool {
    // SAFETY: `compl_interrupted` reads main-thread completion interrupt state.
    unsafe { compl_interrupted() }
}

fn check_compl_keys() {
    // SAFETY: `compl_check_keys` polls pending keystrokes on the main editor thread.
    unsafe {
        compl_check_keys(50, false);
    }
}

#[inline]
fn read_utf8_adv(bytes: &mut &[u8]) -> i32 {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first < 128 {
        *bytes = &bytes[1..];
        return i32::from(first);
    }
    let k = utf8::lead_length(first);
    if k == 1 || k > bytes.len() {
        return -1;
    }
    let c = utf8::decode_slice(bytes, k);
    if c < 0 {
        return -1;
    }
    if c != i32::from(first) || (c == 0xc3 && bytes[1] == 0x83) {
        *bytes = &bytes[k..];
        c
    } else {
        -1
    }
}

#[inline]
fn casefold_cp(c: i32) -> i32 {
    text_unicode::fold_with(c, |ch| {
        let mut out = [0];
        (utf8proc::casefold_into(ch, &mut out) == 1).then_some(out[0])
    })
}

/// Case-folded equality of the first `n` bytes of `a` and `b`; a NUL also ends either side.
pub(crate) fn case_equal(a: &[u8], b: &[u8], n: usize) -> bool {
    let mut a_slice = &a[..a.len().min(n)];
    let mut b_slice = &b[..b.len().min(n)];
    let (ca, cb) = loop {
        let ca = read_utf8_adv(&mut a_slice);
        let cb = read_utf8_adv(&mut b_slice);
        if ca <= 0 || cb <= 0 {
            break (ca, cb);
        }
        if ca != cb && casefold_cp(ca) != casefold_cp(cb) {
            return false;
        }
    };
    if ca == 0 || cb == 0 {
        return ca == cb;
    }
    let mut tmp = [0u8; 7];
    let (ta, tb) = if ca != -1 && cb == -1 {
        let len = unicode::char2bytes_slice(casefold_cp(ca), &mut tmp);
        (&tmp[..len], b_slice)
    } else if cb != -1 && ca == -1 {
        let len = unicode::char2bytes_slice(casefold_cp(cb), &mut tmp);
        (a_slice, &tmp[..len])
    } else {
        (a_slice, b_slice)
    };
    cstr_bytes(ta) == cstr_bytes(tb)
}

fn format_into(buf: &mut [u8; IOSIZE], parts: &[&[u8]]) {
    language::join(buf, parts);
}

fn append_formatted(n: i32, buf: &mut [u8; IOSIZE], parts: &[&[u8]]) {
    format_into(buf, parts);
    if let Ok(cstr) = CStr::from_bytes_until_nul(buf) {
        append_line(n, cstr);
    }
}

fn format_tagged_word(p_bytes: &[u8], flags: i32, keep: bool, tagged: &mut [u8; 264]) -> usize {
    let mut len = p_bytes.len().min(tagged.len() - 11);
    tagged[..len].copy_from_slice(&p_bytes[..len]);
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
    len
}

#[allow(clippy::too_many_arguments)]
fn word_safe(
    lang: &Slang,
    input: &[u8],
    pattern: Option<&[u8]>,
    direction: Option<&mut i32>,
    dumpflags: i32,
    wordflags: i32,
    n: i32,
) {
    let mut fixed = [0u8; 254];
    let mut tagged = [0u8; 264];
    let mut out_z = [0u8; 254];
    let mut keep = false;
    let mut flags = wordflags;
    if dumpflags & ONE != 0 {
        flags |= 2;
    }
    if dumpflags & ALL != 0 {
        flags |= 4;
    }
    let p_bytes: &[u8] = if dumpflags & KEEP == 0 && flags & 0xc6 != 0 {
        characters::make_case_slice(input, &mut fixed, flags);
        cstr_bytes(&fixed)
    } else {
        if dumpflags & KEEP != 0 && (characters::caps_slice(input) & 0x80 == 0 || flags & 0x40 != 0)
        {
            keep = true;
        }
        input
    };
    let untagged = p_bytes;
    if let Some(pat) = pattern {
        let size = pat.len();
        let equal = if dumpflags & ICASE != 0 {
            case_equal(p_bytes, pat, size)
        } else {
            crate::spell_lookup::cstr_prefix_eq(p_bytes, pat, size)
        };
        if equal {
            copy_cstr_buf(&mut out_z, p_bytes);
            if let Some(dir) = direction
                && let Ok(word_cstr) = CStr::from_bytes_until_nul(&out_z)
                && add_completion_infercase(word_cstr, p_bytes.len() as i32, *dir) == 1
            {
                *dir = 1;
            }
        }
        return;
    }

    let mut line_buf: &[u8] = if flags & (0x10 | 8 | 1) != 0 || keep {
        let len = format_tagged_word(p_bytes, flags, keep, &mut tagged);
        &tagged[..=len]
    } else {
        copy_cstr_buf(&mut out_z, p_bytes);
        &out_z
    };

    let mut formatted = [0u8; IOSIZE];
    if dumpflags & COUNT != 0
        && let Some(count) = lang.wordcount(untagged)
    {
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
        format_into(&mut formatted, &[untagged, b"\t", &digits[at..5]]);
        line_buf = &formatted;
    }

    if let Ok(line_cstr) = CStr::from_bytes_until_nul(line_buf) {
        append_line(n, line_cstr);
    }
}

#[allow(clippy::too_many_arguments)]
fn prefixes_safe(
    lang: &mut Slang,
    input: &[u8],
    pattern: Option<&[u8]>,
    mut direction: Option<&mut i32>,
    dumpflags: i32,
    flags: i32,
    start: i32,
) -> i32 {
    let mut indices = [0i32; 254];
    let mut current = [0i32; 254];
    let mut prefix = [0u8; 254];
    let mut input_z = [0u8; 254];
    let mut upper = [0u8; 254];
    copy_cstr_buf(&mut input_z, input);
    let mut n = start;
    let c = render::decode_bounded_slice(input).unwrap_or((1, 0)).1;
    let has_upper = characters::capital(c) != c;
    if has_upper {
        characters::one_cap_bytes(input, &mut upper, characters::capital);
    }
    if lang.sl_ptrie.is_empty() {
        return n;
    }
    let mut depth: i32 = 0;
    current[0] = 1;
    while depth >= 0 && !reovim_base::editor_globals::got_int() {
        let d = depth as usize;
        let mut node = indices[d];
        let length = i32::from(lang.sl_ptrie.byts[node as usize]);
        if current[d] > length {
            depth -= 1;
            check_interrupt();
        } else {
            node += current[d];
            current[d] += 1;
            let byte = lang.sl_ptrie.byts[node as usize];
            if byte == 0 {
                let mut count = 1;
                while count < length {
                    if lang.sl_ptrie.byts[(node + count) as usize] != 0 {
                        break;
                    }
                    count += 1;
                }
                current[d] += count - 1;
                if let Ok(input_cstr) = CStr::from_bytes_until_nul(&input_z) {
                    let accepted = dictionary::prefix(count, node, flags, input_cstr, lang, false);
                    if accepted != 0 {
                        copy_cstr_buf(&mut prefix[d..], input);
                        word_safe(
                            lang,
                            cstr_bytes(&prefix),
                            pattern,
                            direction.as_deref_mut(),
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
                if has_upper && let Ok(upper_cstr) = CStr::from_bytes_until_nul(&upper) {
                    let accepted = dictionary::prefix(count, node, flags, upper_cstr, lang, true);
                    if accepted != 0 {
                        copy_cstr_buf(&mut prefix[d..], cstr_bytes(&upper));
                        word_safe(
                            lang,
                            cstr_bytes(&prefix),
                            pattern,
                            direction.as_deref_mut(),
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
                indices[depth as usize] = lang.sl_ptrie.idxs[node as usize];
                current[depth as usize] = 1;
            }
        }
    }
    n
}

fn dump_safe(pattern: Option<&[u8]>, ignore: bool, mut direction: Option<&mut i32>, initial: i32) {
    let mut indices = [0i32; 254];
    let mut current = [0i32; 254];
    let mut input = [0u8; 254];
    let mut formatted = [0u8; IOSIZE];
    let mut n = 0;
    let mut regions: Option<&[u8]> = None;
    let mut do_region = true;
    let mut flags = initial;
    if let Some(pat) = pattern {
        if ignore {
            flags |= ICASE;
        } else {
            let caps = characters::caps_slice(pat);
            if caps == 2 {
                flags |= ONE;
            } else if caps == 4
                && pat.len() > characters::cluster_len_spell(pat, characters::arabic_shaping())
            {
                flags |= ALL;
            }
        }
    }
    let langs = win_lang_slice();
    for lp in langs {
        let reg = cstr_bytes(&lang_slang(lp).sl_regions);
        if !reg.is_empty() {
            match regions {
                None => regions = Some(reg),
                Some(prev) if prev != reg => {
                    do_region = false;
                    break;
                }
                _ => {}
            }
        }
    }
    if do_region
        && let Some(reg) = regions
        && pattern.is_none()
    {
        append_formatted(n, &mut formatted, &[b"/regions=", reg]);
        n += 1;
    } else {
        do_region = false;
    }
    for lp in langs {
        // SAFETY: `lp_slang` of each `win_lang_slice()` entry is a live, uniquely-borrowed `Slang` on the main thread.
        let slang = unsafe { &mut *lp.lp_slang };
        if slang.sl_ftrie.is_empty() {
            continue;
        }
        if pattern.is_none() {
            append_formatted(n, &mut formatted, &[b"# file: ", slang.fname_bytes()]);
            n += 1;
        }
        let patlen = match pattern {
            Some(pat) if slang.sl_ptrie.is_empty() => pat.len() as i32,
            _ => -1,
        };
        for round in 1..=2 {
            let is_empty = if round == 1 {
                flags &= !KEEP;
                slang.sl_ftrie.is_empty()
            } else {
                flags |= KEEP;
                slang.sl_ktrie.is_empty()
            };
            if is_empty {
                continue;
            }
            let mut depth: i32 = 0;
            indices[0] = 0;
            current[0] = 1;
            while depth >= 0
                && !reovim_base::editor_globals::got_int()
                && (pattern.is_none() || !is_compl_interrupted())
            {
                let d = depth as usize;
                let (limit, node_idx, code, next_val) = {
                    let trie = if round == 1 {
                        &slang.sl_ftrie
                    } else {
                        &slang.sl_ktrie
                    };
                    let limit = i32::from(trie.byts[indices[d] as usize]);
                    let node_idx = indices[d] + current[d];
                    let (code, next_val) = if current[d] <= limit {
                        (trie.byts[node_idx as usize], trie.idxs[node_idx as usize])
                    } else {
                        (0, 0)
                    };
                    (limit, node_idx, code, next_val)
                };
                let _ = node_idx;
                if current[d] > limit {
                    depth -= 1;
                    check_interrupt();
                    check_compl_keys();
                } else {
                    current[d] += 1;
                    if code == 0 || depth >= 253 {
                        let mut wordflags = next_val;
                        if (round == 2 || wordflags & 0x80 == 0)
                            && wordflags & 0x200 == 0
                            && (do_region
                                || wordflags & 1 == 0
                                || (wordflags as u32 >> 16) & lp.lp_region as u32 != 0)
                        {
                            if !do_region {
                                wordflags &= !1;
                            }
                            let prefix = (wordflags as u32 >> 24) as i32;
                            if prefix == 0 || current[d] == 2 {
                                word_safe(
                                    slang,
                                    &input[..d],
                                    pattern,
                                    direction.as_deref_mut(),
                                    flags,
                                    wordflags,
                                    n,
                                );
                                if pattern.is_none() {
                                    n += 1;
                                }
                            }
                            if prefix != 0 {
                                n = prefixes_safe(
                                    slang,
                                    &input[..d],
                                    pattern,
                                    direction.as_deref_mut(),
                                    flags,
                                    wordflags,
                                    n,
                                );
                            }
                        }
                    } else {
                        input[d] = code;
                        depth += 1;
                        indices[depth as usize] = next_val;
                        current[depth as usize] = 1;
                        if let Some(pat) = pattern
                            && depth <= patlen
                            && !case_equal(&input[..d + 1], pat, depth as usize)
                        {
                            depth -= 1;
                        }
                    }
                }
            }
        }
    }
}

fn info() {
    if no_spell_check() {
        return;
    }
    let langs = win_lang_slice();
    // SAFETY: Caller invokes `:spellinfo` on a live editor window with valid spell language table.
    unsafe {
        msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        msg_start();
        for (i, lp) in langs.iter().enumerate() {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let slang = lang_slang(lp);
            msg_puts(c"file: ".as_ptr().cast());
            msg_puts(slang.fname_ptr());
            let info = slang.sl_info.as_deref();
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
    if no_spell_check() {
        return;
    }
    // SAFETY: Opens scratch dump buffer on the main editor thread.
    let opened = unsafe { ex_dump_open_new_buf() };
    if !opened {
        return;
    }
    dump_safe(None, false, None, if forceit { COUNT } else { 0 });
    // SAFETY: Deletes trailing empty line if present and schedules redraw of `window()`.
    unsafe {
        if line_count() > 1 {
            let _ = ml_delete_current(line_count(), 0);
        }
        redraw_later(window(), UPD_NOT_VALID);
    }
}

fn build_search_pattern(from: &[u8]) -> Vec<u8> {
    let mut pat = Vec::with_capacity(from.len() + 7);
    pat.extend_from_slice(b"\\V\\<");
    pat.extend_from_slice(from);
    pat.extend_from_slice(b"\\>\0");
    pat
}

fn build_replaced_line(old: &[u8], col: usize, fromlen: usize, to: &[u8]) -> Vec<u8> {
    let prefix_len = col.min(old.len());
    let suffix_start = (col + fromlen).min(old.len());
    let mut out = Vec::with_capacity(prefix_len + to.len() + (old.len() - suffix_start));
    out.extend_from_slice(&old[..prefix_len]);
    out.extend_from_slice(to);
    out.extend_from_slice(&old[suffix_start..]);
    out
}

fn replace() {
    let Some((from_buf, to_buf)) = dictionary::clone_repl_pair() else {
        semsg_fmt(b"E752: No previous spell replacement", &[]);
        return;
    };
    let saved = with_curwin_mut(|w| w.read(win::CURSOR)).unwrap_or(Position {
        line: 0,
        col: 0,
        extra: 0,
    });
    let from_bytes = &from_buf[..from_buf.len() - 1];
    let to_bytes = &to_buf[..to_buf.len() - 1];
    let fromlen = from_bytes.len();
    let tolen = to_bytes.len();
    let difference = tolen as i64 - fromlen as i64;
    let mut pattern_buf = build_search_pattern(from_bytes);
    let length = pattern_buf.len() - 1;
    let mut previous = 0;

    editor_globals::set_sub_nsubs(0);
    editor_globals::set_sub_nlines(0);
    with_curwin_mut(|w| {
        w.write(win::CURSOR, Position { line: 0, ..saved });
    });

    // SAFETY: Caller invokes `:spellrepall` on a live editor buffer and window.
    unsafe {
        let p_ws = crate::upcalls::reovim_upcall_l2_undo_global_ptr(30).cast::<i32>();
        let wrap = *p_ws != 0;
        *p_ws = 0;
        loop {
            if reovim_base::editor_globals::got_int()
                || do_search(pattern_buf.as_mut_ptr(), length) == 0
                || !undo_save_cursor()
            {
                break;
            }
            let cur = with_curwin_mut(|w| w.read(win::CURSOR)).unwrap_or(saved);
            let old_ptr = ml_get_buf(buffer(), cur.line);
            let old_len = ml_get_length(buffer(), cur.line).max(0) as usize;
            let old_bytes = core::slice::from_raw_parts(old_ptr, old_len);
            if difference <= 0
                || !crate::spell_lookup::cstr_prefix_eq(
                    old_bytes.get(cur.col as usize..).unwrap_or(&[]),
                    to_bytes,
                    tolen,
                )
            {
                let new_bytes = build_replaced_line(old_bytes, cur.col as usize, fromlen, to_bytes);
                let new = allocation::reovim_xmemdupz(new_bytes.as_ptr().cast(), new_bytes.len())
                    .cast::<u8>();
                let _ = ml_replace_current(cur.line, new, false);
                change_inserted(cur.line, cur.col, fromlen as i32, tolen as i32);
                if cur.line != previous {
                    editor_globals::add_sub_nlines(1);
                    previous = cur.line;
                }
                editor_globals::add_sub_nsubs(1);
            }
            with_curwin_mut(|w| {
                w.write(
                    win::CURSOR,
                    Position {
                        col: cur.col + tolen as i32,
                        ..cur
                    },
                );
            });
        }
        *p_ws = i32::from(wrap);
        if editor_globals::sub_nsubs() != 0 {
            sub_message(false);
        }
    }

    with_curwin_mut(|w| w.write(win::CURSOR, saved));
    if editor_globals::sub_nsubs() == 0 {
        semsg_fmt(b"E753: Not found: %s", &[FormatArg::Bytes(from_bytes)]);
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

/// # Safety
/// Caller passes optional NUL-terminated `p` and optional writable `d`.
pub unsafe extern "C-unwind" fn reovim_spell_output_dump(p: *mut u8, i: i32, d: *mut i32, f: i32) {
    // SAFETY: Non-null `p` is NUL-terminated and non-null `d` is valid for `&mut i32`.
    let (pattern, direction) = unsafe {
        (
            (!p.is_null()).then(|| CStr::from_ptr(p.cast()).to_bytes()),
            (!d.is_null()).then(|| &mut *d),
        )
    };
    dump_safe(pattern, i != 0, direction, f);
}

/// # Safety
/// Caller passes live `s`, NUL-terminated `w`, optional NUL-terminated `p`, and optional writable `d`.
pub unsafe extern "C-unwind" fn reovim_spell_output_word(
    s: *mut Slang,
    w: *mut u8,
    p: *mut u8,
    d: *mut i32,
    f: i32,
    b: i32,
    n: i32,
) {
    // SAFETY: `s` is live, `w` and optional `p` are NUL-terminated, and optional `d` is valid.
    let (lang, input, pattern, direction) = unsafe {
        (
            &*s,
            CStr::from_ptr(w.cast()).to_bytes(),
            (!p.is_null()).then(|| CStr::from_ptr(p.cast()).to_bytes()),
            (!d.is_null()).then(|| &mut *d),
        )
    };
    word_safe(lang, input, pattern, direction, f, b, n);
}

/// # Safety
/// Caller passes live `s`, NUL-terminated `w`, optional NUL-terminated `p`, and optional writable `d`.
pub unsafe extern "C-unwind" fn reovim_spell_output_prefixes(
    s: *mut Slang,
    w: *mut u8,
    p: *mut u8,
    d: *mut i32,
    f: i32,
    b: i32,
    n: i32,
) -> i32 {
    // SAFETY: `s` is live, `w` and optional `p` are NUL-terminated, and optional `d` is valid.
    let (lang, input, pattern, direction) = unsafe {
        (
            &mut *s,
            CStr::from_ptr(w.cast()).to_bytes(),
            (!p.is_null()).then(|| CStr::from_ptr(p.cast()).to_bytes()),
            (!d.is_null()).then(|| &mut *d),
        )
    };
    prefixes_safe(lang, input, pattern, direction, f, b, n)
}

#[cfg(test)]
mod spell_output_safe_tests {
    use super::{
        IOSIZE, build_replaced_line, build_search_pattern, case_equal, format_into,
        format_tagged_word,
    };

    #[test]
    fn case_equal_handles_ascii_unicode_nuls_and_invalid_bytes() {
        assert!(case_equal(b"Hello", b"hELLo", 5));
        assert!(case_equal(b"HelloWorld", b"helloThere", 5));
        assert!(!case_equal(b"Hello", b"hell", 5));
        assert!(case_equal(b"abc\0def", b"ABC", 7));
        assert!(case_equal("Äpfel".as_bytes(), "äPFEL".as_bytes(), 64));
        assert!(!case_equal("Äpfel".as_bytes(), "apfel".as_bytes(), 64));
        assert!(case_equal(b"a\xff", b"a\xff", 4));
        assert!(!case_equal(b"a\xff", b"a\xfe", 4));
    }

    #[test]
    fn format_and_replacement_builders_produce_expected_bytes() {
        let mut buf = [0u8; IOSIZE];
        format_into(&mut buf, &[b"hello", b"\t", b"42"]);
        let end = buf.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&buf[..end], b"hello\t42");

        let mut tagged = [0u8; 264];
        let len = format_tagged_word(b"word", 0x10000 | 8 | 1, true, &mut tagged);
        assert_eq!(&tagged[..len], b"word/=?1");
        assert_eq!(tagged[len], 0);

        assert_eq!(build_search_pattern(b"teh"), b"\\V\\<teh\\>\0");
        assert_eq!(build_replaced_line(b"a teh c", 2, 3, b"the"), b"a the c");
        assert_eq!(build_replaced_line(b"teh", 0, 3, b"the"), b"the");
    }
}
