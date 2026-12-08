//! Drivers of the spelling suggestion search: the 'spellsuggest' option, the expression and
//! file methods, the special "the the" case and the sequence of word and sound searches.
use crate::spell_characters as characters;
use crate::spell_dictionary::OFF_BUF_LANGP;
use crate::spell_lookup as lookup;
use crate::spell_phonetic as phonetic;
use crate::spell_suggest_list::{self as suggest_list, SugInfo, Suggest};
use crate::spell_suggest_score as suggest_score;
use crate::spell_suggest_sound::{self as suggest_sound, LangP, sps_flags};
use crate::spell_suggest_walk::{self as suggest_walk, spell_suggest_timeout};
use crate::spell_sugload as sugload;
use crate::upcalls::{
    reovim_upcall_l3_os_fopen as os_fopen,
    reovim_upcall_l3_spell_sugdrive_expr_each as reovim_spell_sugdrive_expr_each,
    reovim_upcall_l3_vim_fgets as vim_fgets, reovim_upcall_l5i_buf_plain_vgetc as plain_vgetc,
    reovim_upcall_l5i_os_breakcheck as os_breakcheck,
    reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
};
use core::sync::atomic::{AtomicBool, Ordering};
use core::{ffi::CStr, ffi::c_void, mem, ptr};
use reovim_base::allocation;
use reovim_base::text::copy_option_part_cstr as copy_option_part;
use reovim_base::{
    garray::{self, GArray},
    hashtab,
    libc_ext::fclose,
    text, utf8,
};

const HLF_COUNT: i32 = 82;

#[allow(non_upper_case_globals)]
pub static sps_limit: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(9999);

const MAXWLEN: usize = 254;
const MAXPATHL: usize = 4096;
const OK: i32 = 1;
const FAIL: i32 = 0;
const SPS_BEST: i32 = 1;
const SPS_FAST: i32 = 2;
const SPS_DOUBLE: i32 = 4;
const SCORE_REP: i32 = 65;
const SCORE_FILE: i32 = 30;
const SCORE_MAXINIT: i32 = 350;
const SCORE_SFMAX: [i32; 3] = [200, 300, 400];

pub(crate) unsafe fn bytes<'a>(s: *const u8) -> &'a [u8] {
    // SAFETY: caller supplies a NUL-terminated C string pointer.
    unsafe { CStr::from_ptr(s.cast()).to_bytes() }
}

/// Pure Safe Rust domain classification for a single `'spellsuggest'` option entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpsOptionKind {
    Method(i32),
    External,
}

/// Pure Safe Rust validator for non-numeric `'spellsuggest'` option items.
pub fn parse_sps_non_numeric_item(item: &[u8]) -> Option<SpsOptionKind> {
    let digit = |i: usize| item.get(i).is_some_and(u8::is_ascii_digit);
    if item == b"best" {
        Some(SpsOptionKind::Method(SPS_BEST))
    } else if item == b"fast" {
        Some(SpsOptionKind::Method(SPS_FAST))
    } else if item == b"double" {
        Some(SpsOptionKind::Method(SPS_DOUBLE))
    } else if item.starts_with(b"expr:")
        || item.starts_with(b"file:")
        || (item.starts_with(b"timeout:") && (digit(8) || (item.get(8) == Some(&b'-') && digit(9))))
    {
        Some(SpsOptionKind::External)
    } else {
        None
    }
}
/// Pure Safe parser for a numeric `'spellsuggest'` limit item (e.g., `"10"`).
/// Returns `None` if `item` is empty or contains any non-ASCII-digit byte.
pub(crate) fn parse_sps_numeric_limit(item: &[u8]) -> Option<i32> {
    if item.is_empty() || !item.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut val: i64 = 0;
    for &b in item {
        val = val.saturating_mul(10).saturating_add(i64::from(b - b'0'));
    }
    Some(val.min(i64::from(i32::MAX)) as i32)
}

/// Check the 'spellsuggest' option and set the method flags and the limit.
pub unsafe fn check_sps() -> i32 {
    unsafe {
        let mut buf = vec![0u8; MAXPATHL];
        sps_flags.store(0, core::sync::atomic::Ordering::Relaxed);
        sps_limit.store(9999, core::sync::atomic::Ordering::Relaxed);
        let mut p = *crate::upcalls::reovim_upcall_l2_undo_global_ptr(27).cast::<*mut u8>();
        while *p != 0 {
            copy_option_part(
                &mut p,
                buf.as_mut_ptr(),
                MAXPATHL,
                c",".as_ptr().cast_mut().cast(),
            );
            let item = bytes(buf.as_ptr());
            let mut f = 0;
            if item.first().is_some_and(u8::is_ascii_digit) {
                match parse_sps_numeric_limit(item) {
                    Some(limit) => sps_limit.store(limit, core::sync::atomic::Ordering::Relaxed),
                    None => f = -1,
                }
            } else {
                match parse_sps_non_numeric_item(item) {
                    Some(SpsOptionKind::Method(method)) => f = method,
                    Some(SpsOptionKind::External) => {}
                    None => f = -1,
                }
            }
            if f == -1 || (sps_flags.load(core::sync::atomic::Ordering::Relaxed) != 0 && f != 0) {
                sps_flags.store(SPS_BEST, core::sync::atomic::Ordering::Relaxed);
                sps_limit.store(9999, core::sync::atomic::Ordering::Relaxed);
                return FAIL;
            }
            if f != 0 {
                sps_flags.store(f, core::sync::atomic::Ordering::Relaxed);
            }
        }
        if sps_flags.load(core::sync::atomic::Ordering::Relaxed) == 0 {
            sps_flags.store(SPS_BEST, core::sync::atomic::Ordering::Relaxed);
        }
        OK
    }
}
unsafe fn finish_list(su: *mut SugInfo) {
    unsafe {
        // Remove bogus suggestions, sort and truncate at "maxcount".
        let ga = ptr::addr_of_mut!((*su).ga);
        suggest_list::check(su, ga);
        suggest_list::cleanup(ga, (*su).maxscore, (*su).maxcount);
    }
}
unsafe extern "C-unwind" fn visit(ctx: *mut c_void, word: *const u8, score: i32) {
    unsafe {
        let su = ctx.cast::<SugInfo>();
        if score >= 0 && score <= (*su).maxscore {
            suggest_list::add(
                su,
                ptr::addr_of_mut!((*su).ga),
                word,
                (*su).badlen,
                score,
                0,
                true,
                (*su).sallang,
                false,
            );
        }
    }
}
/// Return the byte length of the good-word portion of a `'spellsuggest'` file line
/// (stopping at the first ASCII control byte `< b' '`, such as `\r`, `\n`, or `\0`).
pub(crate) fn suggest_file_good_word_len(tail: &[u8]) -> usize {
    tail.iter().position(|&b| b < b' ').unwrap_or(tail.len())
}

/// Find suggestions in file `fname`: lines of "bad/good".
unsafe fn suggest_file(su: *mut SugInfo, fname: *const u8) {
    unsafe {
        let mut line = [0u8; MAXWLEN * 2];
        let mut cword = [0u8; MAXWLEN];
        // Open the file.
        let fd = os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            crate::spell_affix::semsg_fmt(
                c"E484: Can't open file %s".as_ptr().cast(),
                &[crate::spell_affix::FormatArg::Str(fname)],
            );
            return;
        }
        // Read it line by line.
        while !vim_fgets(line.as_mut_ptr(), (MAXWLEN * 2) as i32, fd)
            && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
        {
            line_breakcheck();
            let Some(slash) = bytes(line.as_ptr()).iter().position(|b| *b == b'/') else {
                continue; // No Tab found, just skip the line.
            };
            line[slash] = 0;
            if text::case_compare::strcasecmp((*su).badword.as_ptr(), line.as_ptr()) == 0 {
                // Match! Isolate the good word, until the end of line or CTRL chars.
                let tail = &mut line[slash + 1..];
                let len = suggest_file_good_word_len(tail);
                tail[len] = 0;
                let mut p = tail.as_mut_ptr();
                // If the suggestion doesn't have specific case duplicate the case of the bad
                // word.
                if characters::reovim_spell_caps(p, ptr::null()) == 0 {
                    characters::reovim_spell_make_case(p, cword.as_mut_ptr(), (*su).badflags);
                    p = cword.as_mut_ptr();
                }
                suggest_list::add(
                    su,
                    ptr::addr_of_mut!((*su).ga),
                    p,
                    (*su).badlen,
                    SCORE_FILE,
                    0,
                    true,
                    (*su).sallang,
                    false,
                );
            }
        }
        fclose(fd);
        finish_list(su);
    }
}
/// Try finding suggestions by recognizing specific situations.
unsafe fn try_special(su: *mut SugInfo) {
    unsafe {
        let mut word = [0u8; MAXWLEN];
        // Recognize a word that is repeated: "the the".
        let fbad = (*su).fbadword.as_mut_ptr();
        let text = bytes(fbad);
        let len = text
            .iter()
            .position(|b| *b == b' ' || *b == b'\t')
            .unwrap_or(text.len());
        let rest = &text[len..];
        let rest = &rest[rest
            .iter()
            .take_while(|b| **b == b' ' || **b == b'\t')
            .count()..];
        if rest.len() == len && text[..len] == *rest {
            // Include badflags: if the badword is onecap or allcap use that for the goodword
            // too: "The the" -> "The".
            let c = *fbad.add(len);
            *fbad.add(len) = 0;
            characters::reovim_spell_make_case(fbad, word.as_mut_ptr(), (*su).badflags);
            *fbad.add(len) = c;
            // Give a soundalike score of 0, compute the score as if deleting one character.
            suggest_list::add(
                su,
                ptr::addr_of_mut!((*su).ga),
                word.as_ptr(),
                (*su).badlen,
                (3 * SCORE_REP) / 4,
                0,
                true,
                (*su).sallang,
                false,
            );
        }
    }
}
/// Try finding suggestions by adding/removing/swapping letters.
unsafe fn try_change(su: *mut SugInfo) {
    unsafe {
        let mut fword = [0u8; MAXWLEN]; // copy of the bad word, case-folded
        let folded = bytes((*su).fbadword.as_ptr());
        let n = folded.len();
        fword[..n].copy_from_slice(folded);
        let p = (*su).badptr.add((*su).badlen as usize);
        characters::reovim_spell_casefold(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
            p,
            bytes(p).len() as i32,
            fword.as_mut_ptr().add(n),
            (MAXWLEN - n) as i32,
        );
        // Make sure the resulting text is not longer than the original text.
        let n = bytes((*su).badptr).len();
        if n < MAXWLEN {
            fword[n] = 0;
        }
        let langs = suggest_list::win_langs();
        for lpi in 0..(*langs).len {
            let lp = (*langs).data.cast::<LangP>().add(lpi as usize);
            // If reloading a spell file fails it's still in the list but everything has been
            // cleared.
            if (*(*lp).slang).sl_fbyts.is_null() {
                continue;
            }
            // Try it for this language. Will add possible suggestions.
            suggest_walk::walk(su, lp, fword.as_mut_ptr(), false, false);
        }
    }
}
/// Find suggestions for the internal method indicated by the 'spellsuggest' flags.
unsafe fn suggest_intern(su: *mut SugInfo, interactive: bool) {
    unsafe {
        let flags = sps_flags.load(core::sync::atomic::Ordering::Relaxed);
        // Load the .sug file(s) that are available and not done yet.
        sugload::reovim_spell_sugload_files();
        // 1. Try special cases, such as repeating a word: "the the" -> "the".
        try_special(su);
        // 2. Try inserting/deleting/swapping/changing a letter, use REP entries or split up
        // the word in two.
        try_change(su);
        // For the resulting top-scorers compute the sound-a-like score.
        if flags & SPS_DOUBLE != 0 {
            suggest_list::score_comp_sal(su);
        }
        // 3. Try finding sound-a-like words.
        if flags & SPS_FAST == 0 {
            if flags & SPS_BEST != 0 {
                // Adjust the word score for the suggestions found so far for how they sound
                // like.
                suggest_list::rescore(su);
            }
            suggest_sound::prep();
            (*su).sfmaxscore = SCORE_MAXINIT * 3;
            for (round, max) in SCORE_SFMAX.iter().enumerate() {
                if round > 0 && (*su).ga.len >= suggest_list::clean_count(&*su) {
                    break;
                }
                (*su).maxscore = *max;
                suggest_sound::try_soundalike(su);
            }
            (*su).maxscore = (*su).sfmaxscore;
            suggest_sound::finish();
        }

        // When CTRL-C was hit while searching do show the results. Only clear *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() when
        // using a command, not for spellsuggest().
        os_breakcheck();
        if interactive && *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
            plain_vgetc();
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() = false;
        }

        if flags & SPS_DOUBLE == 0 && (*su).ga.len != 0 {
            if flags & SPS_BEST != 0 {
                // Adjust the word score for how it sounds like.
                suggest_list::rescore(su);
            }
            finish_list(su);
        }
    }
}

/// # Safety
/// Live `'spellsuggest'` option string is NUL-terminated.
pub use check_sps as reovim_spell_sugdrive_check_sps;

const WF_ONECAP: i32 = 0x02;
const SCORE_ICASE: i32 = 52;
/// Set while a 'spellsuggest' expression runs, to avoid recursion.
static EXPR_BUSY: AtomicBool = AtomicBool::new(false);

/// C `atoi`: optional blanks and sign, then digits.
fn atoi(text: &[u8]) -> i32 {
    let mut it = text
        .iter()
        .copied()
        .skip_while(|b| matches!(b, b' ' | b'\t' | b'\n' | 11 | 12 | b'\r'))
        .peekable();
    let negative = match it.peek() {
        Some(b'-') => {
            it.next();
            true
        }
        Some(b'+') => {
            it.next();
            false
        }
        _ => false,
    };
    let mut n = 0i64;
    for b in it.take_while(u8::is_ascii_digit) {
        n = n.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
    }
    (if negative { n.wrapping_neg() } else { n }) as i32
}
/// Find spell suggestions for the word at the start of `badptr` and leave them in `su`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn find_suggest(
    badptr: *mut u8,
    badlen: i32,
    su: *mut SugInfo,
    maxcount: i32,
    banbadword: bool,
    need_cap: bool,
    interactive: bool,
) {
    unsafe {
        let mut flagged = false;
        let mut buf = vec![0u8; MAXPATHL];
        let mut do_combine = false;
        let mut did_intern = false;

        // Set the info in "*su".
        ptr::write_bytes(su, 0, 1);
        for gap in [ptr::addr_of_mut!((*su).ga), ptr::addr_of_mut!((*su).sga)] {
            garray::ga_init(gap, mem::size_of::<Suggest>() as i32, 10);
        }
        if *badptr == 0 {
            return;
        }
        hashtab::reovim_hash_init(ptr::addr_of_mut!((*su).banned));

        (*su).badptr = badptr;
        (*su).badlen = if badlen != 0 {
            badlen
        } else {
            let mut attr = HLF_COUNT;
            let len = lookup::reovim_spell_lookup_check(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                    .cast::<*mut core::ffi::c_void>(),
                badptr,
                &mut attr,
                ptr::null_mut(),
                false,
            ) as i32;
            flagged = attr != HLF_COUNT;
            len
        };
        (*su).maxcount = maxcount;
        (*su).maxscore = SCORE_MAXINIT;
        (*su).badlen = (*su).badlen.min(MAXWLEN as i32 - 1);
        let len = (*su).badlen as usize;
        ptr::copy_nonoverlapping(badptr, (*su).badword.as_mut_ptr(), len);
        (*su).badword[len] = 0;
        characters::reovim_spell_casefold(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
            badptr,
            (*su).badlen,
            (*su).fbadword.as_mut_ptr(),
            MAXWLEN as i32,
        );
        // TODO(vim): make sure su_badword and su_fbadword always end with NUL.
        (*su).fbadword[len] = 0;

        // get caps flags for bad word
        (*su).badflags = suggest_score::badword_captype(badptr, badptr.add(len));
        if need_cap {
            (*su).badflags |= WF_ONECAP;
        }

        // Find the default language for sound folding.
        let buf_langs = (*crate::upcalls::reovim_upcall_l2_undo_global_ptr(21)
            .cast::<*mut core::ffi::c_void>())
        .cast::<u8>()
        .add(OFF_BUF_LANGP)
        .cast::<GArray>();
        for i in 0..(*buf_langs).len {
            let lp = (*buf_langs).data.cast::<LangP>().add(i as usize);
            if !(*lp).sallang.is_null() {
                (*su).sallang = (*lp).sallang;
                break;
            }
        }
        // Soundfold the bad word with the default sound folding.
        if !(*su).sallang.is_null() {
            phonetic::reovim_spell_phonetic_fold(
                (*su).sallang,
                (*su).fbadword.as_mut_ptr(),
                true,
                (*su).sal_badword.as_mut_ptr(),
            );
        }

        // If the word is not capitalised and spell_check() doesn't complain, then it is only
        // bad because of the missing capital. Suggest the capitalised word.
        if !suggest_score::isupper(utf8::reovim_utf_ptr2char(badptr)) && !flagged {
            characters::reovim_spell_make_case(
                (*su).badword.as_mut_ptr(),
                buf.as_mut_ptr(),
                WF_ONECAP,
            );
            suggest_list::add(
                su,
                ptr::addr_of_mut!((*su).ga),
                buf.as_ptr(),
                (*su).badlen,
                SCORE_ICASE,
                0,
                true,
                (*su).sallang,
                false,
            );
        }

        // Ban the bad word itself. It may appear in another region.
        if banbadword {
            suggest_list::add_banned(su, (*su).badword.as_ptr());
        }

        // Make a copy of 'spellsuggest', because the expression may change it.
        let sps_copy =
            bytes(*crate::upcalls::reovim_upcall_l2_undo_global_ptr(27).cast::<*mut u8>()).to_vec();
        let mut sps_copy = [sps_copy, vec![0]].concat();
        // Loop over the items in 'spellsuggest'.
        let mut p = sps_copy.as_mut_ptr();
        while *p != 0 {
            copy_option_part(
                &mut p,
                buf.as_mut_ptr(),
                MAXPATHL,
                c",".as_ptr().cast_mut().cast(),
            );
            let item = bytes(buf.as_ptr());
            if item.starts_with(b"expr:") {
                if !EXPR_BUSY.swap(true, Ordering::Relaxed) {
                    reovim_spell_sugdrive_expr_each(
                        (*su).badword.as_mut_ptr(),
                        buf.as_mut_ptr().add(5),
                        visit,
                        su.cast(),
                    );
                    finish_list(su);
                    EXPR_BUSY.store(false, Ordering::Relaxed);
                }
            } else if item.starts_with(b"file:") {
                // Use list of suggestions in a file.
                suggest_file(su, buf.as_ptr().add(5));
            } else if item.starts_with(b"timeout:") {
                spell_suggest_timeout
                    .store(atoi(&item[8..]), core::sync::atomic::Ordering::Relaxed);
            } else if !did_intern {
                // Use internal method once.
                suggest_intern(su, interactive);
                if sps_flags.load(core::sync::atomic::Ordering::Relaxed) & SPS_DOUBLE != 0 {
                    do_combine = true;
                }
                did_intern = true;
            }
        }

        if do_combine {
            // Combine the two list of suggestions.
            suggest_list::score_combine(su);
        }
    }
}
/// Get up to `maxcount` suggestions for `word` as a list of allocated strings.
unsafe fn suggest_list_of(
    gap: *mut GArray,
    word: *mut u8,
    maxcount: i32,
    need_cap: bool,
    interactive: bool,
) {
    unsafe {
        let mut sug = mem::zeroed::<SugInfo>();
        find_suggest(word, 0, &mut sug, maxcount, false, need_cap, interactive);

        // Make room in "gap".
        garray::ga_init(gap, mem::size_of::<*mut u8>() as i32, sug.ga.len + 1);
        garray::ga_grow(gap, sug.ga.len);
        for i in 0..sug.ga.len.max(0) as usize {
            let stp = &*sug.ga.data.cast::<Suggest>().add(i);
            // The suggested word may replace only part of "word", add the not replaced part.
            let head = bytes(stp.word);
            let tail = bytes(sug.badptr.add(stp.orglen as usize));
            let wlen = stp.wordlen as usize;
            let wcopy = allocation::xmalloc(wlen + tail.len() + 1).cast::<u8>();
            ptr::copy_nonoverlapping(head.as_ptr(), wcopy, head.len() + 1);
            ptr::copy_nonoverlapping(tail.as_ptr(), wcopy.add(wlen), tail.len() + 1);
            *(*gap).data.cast::<*mut u8>().add((*gap).len as usize) = wcopy;
            (*gap).len += 1;
        }
        suggest_list::find_cleanup(&mut sug);
    }
}
/// # Safety
/// `gap` is an uninitialized `garray_T` and `word` NUL-terminated text.
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_list(
    gap: *mut GArray,
    word: *mut u8,
    maxcount: i32,
    need_cap: bool,
    interactive: bool,
) {
    unsafe { suggest_list_of(gap, word, maxcount, need_cap, interactive) }
}

#[cfg(test)]
mod spell_suggest_drive_safe_tests {
    use super::{SPS_BEST, SPS_DOUBLE, SPS_FAST, SpsOptionKind, parse_sps_non_numeric_item};

    #[test]
    fn parse_sps_non_numeric_item_classifies_methods_and_external_sources() {
        assert_eq!(
            parse_sps_non_numeric_item(b"best"),
            Some(SpsOptionKind::Method(SPS_BEST))
        );
        assert_eq!(
            parse_sps_non_numeric_item(b"fast"),
            Some(SpsOptionKind::Method(SPS_FAST))
        );
        assert_eq!(
            parse_sps_non_numeric_item(b"double"),
            Some(SpsOptionKind::Method(SPS_DOUBLE))
        );
        assert_eq!(
            parse_sps_non_numeric_item(b"expr:MyFunc()"),
            Some(SpsOptionKind::External)
        );
        assert_eq!(
            parse_sps_non_numeric_item(b"file:/tmp/words"),
            Some(SpsOptionKind::External)
        );
        assert_eq!(
            parse_sps_non_numeric_item(b"timeout:500"),
            Some(SpsOptionKind::External)
        );
        assert_eq!(
            parse_sps_non_numeric_item(b"timeout:-1"),
            Some(SpsOptionKind::External)
        );
        assert_eq!(parse_sps_non_numeric_item(b"timeout:abc"), None);
        assert_eq!(parse_sps_non_numeric_item(b"timeout:-"), None);
        assert_eq!(parse_sps_non_numeric_item(b"unknown"), None);

        assert_eq!(super::parse_sps_numeric_limit(b"10"), Some(10));
        assert_eq!(super::parse_sps_numeric_limit(b"0"), Some(0));
        assert_eq!(
            super::parse_sps_numeric_limit(b"999999999999"),
            Some(i32::MAX)
        );
        assert_eq!(super::parse_sps_numeric_limit(b"10x"), None);
        assert_eq!(super::parse_sps_numeric_limit(b""), None);

        assert_eq!(super::suggest_file_good_word_len(b"hello world\n"), 11);
        assert_eq!(super::suggest_file_good_word_len(b"good\r\n"), 4);
        assert_eq!(super::suggest_file_good_word_len(b"plain"), 5);
        assert_eq!(super::suggest_file_good_word_len(b"\tbad"), 0);
    }
}
