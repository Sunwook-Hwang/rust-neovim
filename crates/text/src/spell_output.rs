//! Spell dump traversal, information and replacement share canonical editor owners.
use crate::spell_window::SpellBlock;
use crate::{
    regex_types::Position,
    spell_affix::{FormatArg, semsg_fmt},
    spell_characters as characters, spell_dictionary as dictionary,
    spell_files::SpellFile,
    spell_language as language,
    spell_wordfile::{check_interrupt, copy_cstr_buf, cstr_bytes},
    upcalls::{
        reovim_upcall_l2_undo_msg_end as msg_end,
        reovim_upcall_l2_undo_msg_ext_set_kind as msg_ext_set_kind,
        reovim_upcall_l2_undo_msg_start as msg_start,
        reovim_upcall_l2s_inserted_bytes as change_inserted,
        reovim_upcall_l2s_ml_append_current as ml_append_current,
        reovim_upcall_l2s_ml_delete_current as ml_delete_current,
        reovim_upcall_l3_out_do_search as do_search,
        reovim_upcall_l3_out_ex_dump_open_new_buf as ex_dump_open_new_buf,
        reovim_upcall_l3_out_msg_putchar as msg_putchar,
        reovim_upcall_l3_out_replace_line as replace_line,
        reovim_upcall_l3_sugcmd_cursor_line as cursor_line,
        reovim_upcall_l3_sugcmd_msg_puts as msg_puts,
        reovim_upcall_l3_sugcmd_undo_save_cursor as undo_save_cursor,
        reovim_upcall_l4e_sub_message as sub_message,
        reovim_upcall_l5i_compl_add_infercase as compl_add_infercase,
        reovim_upcall_l5i_compl_check_keys as compl_check_keys,
        reovim_upcall_l5i_compl_interrupted as compl_interrupted,
        reovim_upcall_l6s_redraw_later as redraw_later,
    },
};
use core::ffi::CStr;
use reovim_base::typed_refs::{LiveBuffer, LiveWindowMut, win};
use reovim_base::{editor_globals, render, unicode, utf8, utf8proc};

const IOSIZE: usize = 1025;
const UPD_NOT_VALID: i32 = 40;

const KEEP: i32 = 1;
const COUNT: i32 = 2;
const ICASE: i32 = 4;
const ONE: i32 = 8;
const ALL: i32 = 16;

fn line_count() -> i32 {
    reovim_base::live_state::current_buffer().map_or(0, LiveBuffer::line_count)
}

fn with_curwin_mut<R>(f: impl FnOnce(&mut LiveWindowMut<'_>) -> R) -> Option<R> {
    let mut win = reovim_base::live_state::current_window_mut()?;
    Some(f(&mut win))
}

fn no_spell_check() -> bool {
    reovim_base::live_state::current_window().is_none_or(characters::no_check)
}

fn append_line(n: i32, line_z: &CStr) {
    ml_append_current(n, line_z);
}

fn add_completion_infercase(word: &[u8], dir: i32) -> i32 {
    let ignore_case = reovim_base::live_state::ignorecase();
    compl_add_infercase(word, ignore_case, None, dir, false, 0)
}

fn is_compl_interrupted() -> bool {
    compl_interrupted()
}

fn check_compl_keys() {
    compl_check_keys(50, false);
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
    utf8proc::fold_single(c)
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
    file: SpellFile,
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
        if equal
            && let Some(dir) = direction
            && add_completion_infercase(p_bytes, *dir) == 1
        {
            *dir = 1;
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
        && let Some(count) = file.try_read(|lang| lang.wordcount(untagged)).flatten()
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

enum PrefixStep {
    Done,
    Word { count: i32, lower: i32, upper: i32 },
    Descend { byte: u8, next_idx: i32 },
    Skip,
}

#[allow(clippy::too_many_arguments)]
fn prefixes_safe(
    file: SpellFile,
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
    if file
        .try_read(|lang| lang.sl_ptrie.is_empty())
        .unwrap_or(true)
    {
        return n;
    }
    let mut depth: i32 = 0;
    current[0] = 1;
    while depth >= 0 && !reovim_base::editor_globals::got_int() {
        let d = depth as usize;
        let cur = current[d];
        let base_node = indices[d];
        let Some(step) = file.try_read(|lang| {
            let length = i32::from(lang.sl_ptrie.byte(base_node as usize));
            if cur > length {
                return PrefixStep::Done;
            }
            let node = base_node + cur;
            let byte = lang.sl_ptrie.byte(node as usize);
            if byte == 0 {
                let mut count = 1;
                while count < length {
                    if lang.sl_ptrie.byte((node + count) as usize) != 0 {
                        break;
                    }
                    count += 1;
                }
                let lower = CStr::from_bytes_until_nul(&input_z).map_or(0, |input_cstr| {
                    dictionary::prefix(count, node, flags, input_cstr.to_bytes(), lang, false)
                });
                let upper_acc = if has_upper {
                    CStr::from_bytes_until_nul(&upper).map_or(0, |upper_cstr| {
                        dictionary::prefix(count, node, flags, upper_cstr.to_bytes(), lang, true)
                    })
                } else {
                    0
                };
                PrefixStep::Word {
                    count,
                    lower,
                    upper: upper_acc,
                }
            } else if d + 1 < indices.len() {
                PrefixStep::Descend {
                    byte,
                    next_idx: lang.sl_ptrie.index(node as usize),
                }
            } else {
                PrefixStep::Skip
            }
        }) else {
            return n;
        };
        match step {
            PrefixStep::Done => {
                depth -= 1;
                check_interrupt();
            }
            PrefixStep::Word {
                count,
                lower,
                upper: upper_acc,
            } => {
                current[d] += count;
                if lower != 0 {
                    copy_cstr_buf(&mut prefix[d..], input);
                    word_safe(
                        file,
                        cstr_bytes(&prefix),
                        pattern,
                        direction.as_deref_mut(),
                        dumpflags,
                        if lower & 0x01000000 != 0 {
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
                if upper_acc != 0 {
                    copy_cstr_buf(&mut prefix[d..], cstr_bytes(&upper));
                    word_safe(
                        file,
                        cstr_bytes(&prefix),
                        pattern,
                        direction.as_deref_mut(),
                        dumpflags,
                        if upper_acc & 0x01000000 != 0 {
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
            PrefixStep::Descend { byte, next_idx } => {
                current[d] += 1;
                // Deeper than any word a spell file may hold: a node of a damaged file below itself.
                prefix[d] = byte;
                depth += 1;
                indices[depth as usize] = next_idx;
                current[depth as usize] = 1;
            }
            PrefixStep::Skip => {
                current[d] += 1;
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
    let mut regions: Option<Vec<u8>> = None;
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
    let block = SpellBlock::current();
    let langs = block.languages();
    for lp in langs.iter() {
        let reg = lp.lp_slang.read(|s| cstr_bytes(&s.sl_regions).to_vec());
        if let Some(reg) = reg
            && !reg.is_empty()
        {
            match &regions {
                None => regions = Some(reg),
                Some(prev) if *prev != reg => {
                    do_region = false;
                    break;
                }
                _ => {}
            }
        }
    }
    if do_region
        && let Some(reg) = regions.as_deref()
        && pattern.is_none()
    {
        append_formatted(n, &mut formatted, &[b"/regions=", reg]);
        n += 1;
    } else {
        do_region = false;
    }
    for lp in langs.iter() {
        let file = lp.lp_slang;
        let Some((ftrie_empty, fname, ptrie_empty)) = file.try_read(|slang| {
            (
                slang.sl_ftrie.is_empty(),
                pattern.is_none().then(|| slang.fname_bytes().to_vec()),
                slang.sl_ptrie.is_empty(),
            )
        }) else {
            continue;
        };
        if ftrie_empty {
            continue;
        }
        if let Some(fname) = fname {
            append_formatted(n, &mut formatted, &[b"# file: ", &fname]);
            n += 1;
        }
        let patlen = match pattern {
            Some(pat) if ptrie_empty => pat.len() as i32,
            _ => -1,
        };
        'rounds: for round in 1..=2 {
            if round == 1 {
                flags &= !KEEP;
            } else {
                flags |= KEEP;
            }
            let Some(is_empty) = file.try_read(|slang| {
                if round == 1 {
                    slang.sl_ftrie.is_empty()
                } else {
                    slang.sl_ktrie.is_empty()
                }
            }) else {
                break 'rounds;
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
                let base = indices[d];
                let cur = current[d];
                // Short borrow per trie node step: never hold `STORE` over `check_compl_keys`,
                // `check_interrupt`, completion callbacks, or buffer appends.
                let Some((limit, code, next_val)) = file.try_read(|slang| {
                    let trie = if round == 1 {
                        &slang.sl_ftrie
                    } else {
                        &slang.sl_ktrie
                    };
                    let limit = i32::from(trie.byte(base as usize));
                    let node_idx = base + cur;
                    let (code, next_val) = if cur <= limit {
                        (trie.byte(node_idx as usize), trie.index(node_idx as usize))
                    } else {
                        (0, 0)
                    };
                    (limit, code, next_val)
                }) else {
                    break 'rounds;
                };
                if cur > limit {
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
                                    file,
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
                                    file,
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
    let block = SpellBlock::current();
    let langs = block.languages();
    msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
    msg_start();
    for (i, lp) in langs.iter().enumerate() {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        // Snapshot before printing: the more prompt can run autocommands that free spell files.
        let Some((fname, info)) = lp
            .lp_slang
            .read(|slang| (slang.fname_bytes().to_vec(), slang.sl_info.clone()))
        else {
            continue;
        };
        msg_puts(b"file: ");
        msg_puts(&fname);
        let info = info.as_deref();
        if i < langs.len() || info.is_some() {
            msg_putchar(10);
        }
        if let Some(p) = info {
            msg_puts(
                core::ffi::CStr::from_bytes_until_nul(p)
                    .unwrap_or(c"")
                    .to_bytes(),
            );
            if i + 1 < langs.len() {
                msg_putchar(10);
            }
        }
    }
    msg_end();
}

fn ex_dump(forceit: bool) {
    if no_spell_check() {
        return;
    }
    let opened = ex_dump_open_new_buf();
    if !opened {
        return;
    }
    dump_safe(None, false, None, if forceit { COUNT } else { 0 });
    if line_count() > 1 {
        let _ = ml_delete_current(line_count(), 0);
    }
    if let Some(window) = reovim_base::live_state::current_window() {
        redraw_later(window, UPD_NOT_VALID);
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
    let pattern =
        std::ffi::CString::from_vec_with_nul(build_search_pattern(from_bytes)).unwrap_or_default();
    let mut previous = 0;

    editor_globals::set_sub_nsubs(0);
    editor_globals::set_sub_nlines(0);
    with_curwin_mut(|w| {
        w.write(win::CURSOR, Position { line: 0, ..saved });
    });

    let wrap = reovim_base::live_state::replace_wrapscan(false);
    loop {
        if reovim_base::editor_globals::got_int() || !do_search(&pattern) || !undo_save_cursor() {
            break;
        }
        let cur = with_curwin_mut(|w| w.read(win::CURSOR)).unwrap_or(saved);
        let old = cursor_line();
        let old_bytes = old.to_bytes();
        if difference <= 0
            || !crate::spell_lookup::cstr_prefix_eq(
                old_bytes.get(cur.col as usize..).unwrap_or(&[]),
                to_bytes,
                tolen,
            )
        {
            let new_bytes = build_replaced_line(old_bytes, cur.col as usize, fromlen, to_bytes);
            replace_line(cur.line, &new_bytes);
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
    reovim_base::live_state::replace_wrapscan(wrap);
    if editor_globals::sub_nsubs() != 0 {
        sub_message(false);
    }

    with_curwin_mut(|w| w.write(win::CURSOR, saved));
    if editor_globals::sub_nsubs() == 0 {
        semsg_fmt(b"E753: Not found: %s", &[FormatArg::Bytes(from_bytes)]);
    }
}

pub extern "C-unwind" fn reovim_spell_output_replace_inner() {
    replace();
}

pub extern "C-unwind" fn reovim_spell_output_info_inner() {
    info();
}

pub extern "C-unwind" fn reovim_spell_output_ex_dump_force(forceit: bool) {
    ex_dump(forceit);
}

/// Adds the words of the word lists that start with `pattern` to the completion.
pub fn dump_matches(pattern: &[u8], ignore_case: bool, direction: &mut i32) {
    dump_safe(Some(pattern), ignore_case, Some(direction), 0);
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
