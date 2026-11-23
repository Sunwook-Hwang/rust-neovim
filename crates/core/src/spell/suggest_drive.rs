//! Drivers of the spelling suggestion search: the 'spellsuggest' option, the expression and
//! file methods, the special "the the" case and the sequence of word and sound searches.
use super::characters;
use super::lookup;
use super::phonetic;
use super::suggest_list::{self, SugInfo, Suggest};
use super::suggest_score;
use super::suggest_sound::{self, LangP, SoundHost};
use super::suggest_walk;
use super::sugload::{self, SugLoadHost};
use crate::{
    allocation, fileio, filesystem,
    garray::{self, GArray},
    hashtab,
    input::{buffer as input_buffer, os as input_os},
    options, text, utf8,
    value::expression::text as value_text,
};
use core::sync::atomic::{AtomicBool, Ordering};
use core::{ffi::CStr, ffi::c_void, mem, ptr};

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

#[repr(C)]
pub struct DriveHost {
    pub sound: *const SoundHost,
    pub sugload: *const SugLoadHost,
    pub sps: *const *mut u8,
    pub sps_flags: *mut i32,
    pub sps_limit: *mut i32,
    pub got_int: *mut bool,
    /// Evaluate the expression and call the visitor for every `[word, score]` item.
    pub expr_each: unsafe extern "C-unwind" fn(
        *mut u8,
        *mut u8,
        unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32),
        *mut c_void,
    ),
    pub notopen: unsafe extern "C-unwind" fn(*const u8),
}
unsafe extern "C" {
    fn fclose(fd: *mut c_void) -> i32;
    pub(super) fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
}
unsafe fn bytes<'a>(s: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(s.cast()).to_bytes() }
}
/// Check the 'spellsuggest' option and set the method flags and the limit.
unsafe fn check_sps(h: &DriveHost) -> i32 {
    unsafe {
        let chars = suggest_list::chars(&*(*h.sound).list);
        let mut buf = vec![0u8; MAXPATHL];
        *h.sps_flags = 0;
        *h.sps_limit = 9999;
        let mut p = *h.sps;
        while *p != 0 {
            options::reovim_copy_option_part(
                &mut p,
                buf.as_mut_ptr(),
                MAXPATHL,
                c",".as_ptr().cast_mut().cast(),
                chars.options,
            );
            let item = bytes(buf.as_ptr());
            let digit = |i: usize| item.get(i).is_some_and(u8::is_ascii_digit);
            let mut f = 0;
            if digit(0) {
                let mut s = buf.as_mut_ptr();
                *h.sps_limit = value_text::reovim_getdigits_int(chars.text, &mut s, true, 0);
                if *s != 0 && !(*s).is_ascii_digit() {
                    f = -1;
                }
            } else if item == b"best" {
                f = SPS_BEST;
            } else if item == b"fast" {
                f = SPS_FAST;
            } else if item == b"double" {
                f = SPS_DOUBLE;
            } else if !item.starts_with(b"expr:")
                && !item.starts_with(b"file:")
                && (!item.starts_with(b"timeout:")
                    || (!digit(8) && !(item.get(8) == Some(&b'-') && digit(9))))
            {
                f = -1;
            }
            if f == -1 || (*h.sps_flags != 0 && f != 0) {
                *h.sps_flags = SPS_BEST;
                *h.sps_limit = 9999;
                return FAIL;
            }
            if f != 0 {
                *h.sps_flags = f;
            }
        }
        if *h.sps_flags == 0 {
            *h.sps_flags = SPS_BEST;
        }
        OK
    }
}
unsafe fn finish_list(h: &DriveHost, su: *mut SugInfo) {
    unsafe {
        let list = &*(*h.sound).list;
        // Remove bogus suggestions, sort and truncate at "maxcount".
        let ga = ptr::addr_of_mut!((*su).ga);
        suggest_list::check(list, su, ga);
        suggest_list::cleanup(list, ga, (*su).maxscore, (*su).maxcount);
    }
}
struct Visit {
    host: *const DriveHost,
    su: *mut SugInfo,
}
unsafe extern "C-unwind" fn visit(ctx: *mut c_void, word: *const u8, score: i32) {
    unsafe {
        let v = &*ctx.cast::<Visit>();
        let su = v.su;
        if score >= 0 && score <= (*su).maxscore {
            suggest_list::add(
                &*(*(*v.host).sound).list,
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
/// Find suggestions by evaluating expression `expr`.
unsafe fn suggest_expr(h: &DriveHost, su: *mut SugInfo, expr: *mut u8) {
    unsafe {
        // The work is split up in a few parts to avoid having to export suginfo_T.
        // First evaluate the expression and get the resulting list.
        let mut v = Visit { host: h, su };
        (h.expr_each)(
            (*su).badword.as_mut_ptr(),
            expr,
            visit,
            ptr::addr_of_mut!(v).cast(),
        );
        finish_list(h, su);
    }
}
/// Find suggestions in file `fname`: lines of "bad/good".
unsafe fn suggest_file(h: &DriveHost, su: *mut SugInfo, fname: *const u8) {
    unsafe {
        let sound = &*h.sound;
        let list = &*sound.list;
        let nav = suggest_list::nav(list);
        let d = suggest_list::dict(list);
        let mut line = [0u8; MAXWLEN * 2];
        let mut cword = [0u8; MAXWLEN];
        // Open the file.
        let fd = filesystem::reovim_os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            (h.notopen)(fname);
            return;
        }
        // Read it line by line.
        while !fileio::vim_fgets(line.as_mut_ptr(), (MAXWLEN * 2) as i32, fd) && !*h.got_int {
            input_os::reovim_line_breakcheck(nav.input);
            let Some(slash) = bytes(line.as_ptr()).iter().position(|b| *b == b'/') else {
                continue; // No Tab found, just skip the line.
            };
            line[slash] = 0;
            if text::case_compare::strcasecmp((*su).badword.as_ptr(), line.as_ptr()) == 0 {
                // Match! Isolate the good word, until the end of line or CTRL chars.
                let mut p = line.as_mut_ptr().add(slash + 1);
                let mut len = 0;
                while *p.add(len) >= b' ' {
                    len += 1;
                }
                *p.add(len) = 0;
                // If the suggestion doesn't have specific case duplicate the case of the bad
                // word.
                if characters::reovim_spell_caps(p, ptr::null(), d.characters) == 0 {
                    characters::reovim_spell_make_case(
                        p,
                        cword.as_mut_ptr(),
                        (*su).badflags,
                        d.characters,
                    );
                    p = cword.as_mut_ptr();
                }
                suggest_list::add(
                    list,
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
        finish_list(h, su);
    }
}
/// Try finding suggestions by recognizing specific situations.
unsafe fn try_special(h: &DriveHost, su: *mut SugInfo) {
    unsafe {
        let sound = &*h.sound;
        let list = &*sound.list;
        let d = suggest_list::dict(list);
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
            characters::reovim_spell_make_case(
                fbad,
                word.as_mut_ptr(),
                (*su).badflags,
                d.characters,
            );
            *fbad.add(len) = c;
            // Give a soundalike score of 0, compute the score as if deleting one character.
            suggest_list::add(
                list,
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
unsafe fn try_change(h: &DriveHost, su: *mut SugInfo) {
    unsafe {
        let sound = &*h.sound;
        let list = &*sound.list;
        let d = suggest_list::dict(list);
        let c = suggest_list::chars(list);
        let mut fword = [0u8; MAXWLEN]; // copy of the bad word, case-folded
        // We make a copy of the case-folded bad word, so that we can modify it to find
        // matches (esp. REP items). Append some more text, changing chars after the bad
        // word may help.
        let folded = bytes((*su).fbadword.as_ptr());
        let n = folded.len();
        fword[..n].copy_from_slice(folded);
        let p = (*su).badptr.add((*su).badlen as usize);
        characters::reovim_spell_casefold(
            *c.window,
            p,
            bytes(p).len() as i32,
            fword.as_mut_ptr().add(n),
            (MAXWLEN - n) as i32,
            d.characters,
        );
        // Make sure the resulting text is not longer than the original text.
        let n = bytes((*su).badptr).len();
        if n < MAXWLEN {
            fword[n] = 0;
        }
        let langs = suggest_list::win_langs(list);
        for lpi in 0..(*langs).len {
            let lp = (*langs).data.cast::<LangP>().add(lpi as usize);
            // If reloading a spell file fails it's still in the list but everything has been
            // cleared.
            if (*(*lp).slang).sl_fbyts.is_null() {
                continue;
            }
            // Try it for this language. Will add possible suggestions.
            suggest_walk::walk(
                sound.walk,
                su,
                lp,
                fword.as_mut_ptr(),
                false,
                sound.profiled,
            );
        }
    }
}
/// Find suggestions for the internal method indicated by the 'spellsuggest' flags.
unsafe fn suggest_intern(h: &DriveHost, su: *mut SugInfo, interactive: bool) {
    unsafe {
        let sound = &*h.sound;
        let list = &*sound.list;
        let nav = suggest_list::nav(list);
        let flags = *h.sps_flags;
        // Load the .sug file(s) that are available and not done yet.
        sugload::reovim_spell_sugload_files(h.sugload);
        // 1. Try special cases, such as repeating a word: "the the" -> "the". Set a maximum
        // score to limit the combination of operations that is tried.
        try_special(h, su);
        // 2. Try inserting/deleting/swapping/changing a letter, use REP entries or split up
        // the word in two.
        try_change(h, su);
        // For the resulting top-scorers compute the sound-a-like score.
        if flags & SPS_DOUBLE != 0 {
            suggest_list::score_comp_sal(list, su);
        }
        // 3. Try finding sound-a-like words.
        if flags & SPS_FAST == 0 {
            if flags & SPS_BEST != 0 {
                // Adjust the word score for the suggestions found so far for how they sound
                // like.
                suggest_list::rescore(list, su);
            }
            // While going through the soundfold tree "su_maxscore" is the score for the
            // soundfold word, limits the changes that are being tried, and "su_sfmaxscore"
            // the rescored score, which is set by cleanup_suggestions() to the lowest score
            // that will be accepted. First round with small changes; enlarge the limit when
            // the number of suggestions is still under the cleanup count.
            suggest_sound::prep(sound);
            (*su).sfmaxscore = SCORE_MAXINIT * 3;
            for (round, max) in SCORE_SFMAX.iter().enumerate() {
                if round > 0 && (*su).ga.len >= suggest_list::clean_count(&*su) {
                    break;
                }
                (*su).maxscore = *max;
                suggest_sound::try_soundalike(sound, su);
            }
            (*su).maxscore = (*su).sfmaxscore;
            suggest_sound::finish(sound);
        }

        // When CTRL-C was hit while searching do show the results. Only clear got_int when
        // using a command, not for spellsuggest().
        input_os::reovim_os_breakcheck(nav.input);
        if interactive && *h.got_int {
            input_buffer::reovim_plain_vgetc((*nav.input).buffers);
            *h.got_int = false;
        }

        if flags & SPS_DOUBLE == 0 && (*su).ga.len != 0 {
            if flags & SPS_BEST != 0 {
                // Adjust the word score for how it sounds like.
                suggest_list::rescore(list, su);
            }
            finish_list(h, su);
        }
    }
}

/// # Safety
/// Host is the Native suggestion driver Host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sugdrive_check_sps(host: *const DriveHost) -> i32 {
    unsafe { check_sps(&*host) }
}
/// # Safety
/// `su` is the live suggestion search record and `expr` a NUL-terminated expression.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_expr(
    su: *mut SugInfo,
    expr: *mut u8,
    host: *const DriveHost,
) {
    unsafe { suggest_expr(&*host, su, expr) }
}
/// # Safety
/// `su` is the live suggestion search record and `fname` a NUL-terminated name.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_file(
    su: *mut SugInfo,
    fname: *const u8,
    host: *const DriveHost,
) {
    unsafe { suggest_file(&*host, su, fname) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_intern(
    su: *mut SugInfo,
    interactive: bool,
    host: *const DriveHost,
) {
    unsafe { suggest_intern(&*host, su, interactive) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_special(
    su: *mut SugInfo,
    host: *const DriveHost,
) {
    unsafe { try_special(&*host, su) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_change(
    su: *mut SugInfo,
    host: *const DriveHost,
) {
    unsafe { try_change(&*host, su) }
}

const WF_ONECAP: i32 = 0x02;
const SCORE_ICASE: i32 = 52;
/// Set while a 'spellsuggest' expression runs, to avoid recursion.
static EXPR_BUSY: AtomicBool = AtomicBool::new(false);

#[repr(C)]
pub struct FindHost {
    pub drive: *const DriveHost,
    pub timeout: *mut i32,
}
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
pub(super) unsafe fn find_suggest(
    h: &FindHost,
    badptr: *mut u8,
    badlen: i32,
    su: *mut SugInfo,
    maxcount: i32,
    banbadword: bool,
    need_cap: bool,
    interactive: bool,
) {
    unsafe {
        let drive = &*h.drive;
        let sound = &*drive.sound;
        let list = &*sound.list;
        let sc = &*list.score;
        let nav = suggest_list::nav(list);
        let d = suggest_list::dict(list);
        let c = suggest_list::chars(list);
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
            let mut attr = nav.attribute_count;
            let len = lookup::reovim_spell_lookup_check(
                *c.window,
                badptr,
                &mut attr,
                ptr::null_mut(),
                false,
                nav.lookup,
            ) as i32;
            flagged = attr != nav.attribute_count;
            len
        };
        (*su).maxcount = maxcount;
        (*su).maxscore = SCORE_MAXINIT;
        (*su).badlen = (*su).badlen.min(MAXWLEN as i32 - 1);
        let len = (*su).badlen as usize;
        ptr::copy_nonoverlapping(badptr, (*su).badword.as_mut_ptr(), len);
        (*su).badword[len] = 0;
        characters::reovim_spell_casefold(
            *c.window,
            badptr,
            (*su).badlen,
            (*su).fbadword.as_mut_ptr(),
            MAXWLEN as i32,
            d.characters,
        );
        // TODO(vim): make sure su_badword and su_fbadword always end with NUL.
        (*su).fbadword[len] = 0;

        // get caps flags for bad word
        (*su).badflags = suggest_score::badword_captype(sc, badptr, badptr.add(len));
        if need_cap {
            (*su).badflags |= WF_ONECAP;
        }

        // Find the default language for sound folding. We simply use the first one in
        // 'spelllang' that supports sound folding. That's good for when using multiple
        // languages for Western languages, although it doesn't work well for mixing with
        // Chinese, for example.
        let buf_langs = (*c.buffer).cast::<u8>().add(d.offsets[1]).cast::<GArray>();
        for i in 0..(*buf_langs).len {
            let lp = (*buf_langs).data.cast::<LangP>().add(i as usize);
            if !(*lp).sallang.is_null() {
                (*su).sallang = (*lp).sallang;
                break;
            }
        }
        // Soundfold the bad word with the default sound folding, so that we don't have to do
        // this many times.
        if !(*su).sallang.is_null() {
            phonetic::reovim_spell_phonetic_fold(
                (*su).sallang,
                (*su).fbadword.as_mut_ptr(),
                true,
                (*su).sal_badword.as_mut_ptr(),
                d,
            );
        }

        // If the word is not capitalised and spell_check() doesn't complain, then it is only
        // bad because of the missing capital. Suggest the capitalised word.
        if !suggest_score::isupper(sc, utf8::reovim_utf_ptr2char(badptr)) && !flagged {
            characters::reovim_spell_make_case(
                (*su).badword.as_mut_ptr(),
                buf.as_mut_ptr(),
                WF_ONECAP,
                d.characters,
            );
            suggest_list::add(
                list,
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
            suggest_list::add_banned(list, su, (*su).badword.as_ptr());
        }

        // Make a copy of 'spellsuggest', because the expression may change it.
        let sps_copy = bytes(*drive.sps).to_vec();
        let mut sps_copy = [sps_copy, vec![0]].concat();
        // Loop over the items in 'spellsuggest'.
        let mut p = sps_copy.as_mut_ptr();
        while *p != 0 {
            options::reovim_copy_option_part(
                &mut p,
                buf.as_mut_ptr(),
                MAXPATHL,
                c",".as_ptr().cast_mut().cast(),
                c.options,
            );
            let item = bytes(buf.as_ptr());
            if item.starts_with(b"expr:") {
                // Evaluate an expression. Skip this when called recursively, when using
                // spellsuggest() in the expression.
                if !EXPR_BUSY.swap(true, Ordering::Relaxed) {
                    suggest_expr(drive, su, buf.as_mut_ptr().add(5));
                    EXPR_BUSY.store(false, Ordering::Relaxed);
                }
            } else if item.starts_with(b"file:") {
                // Use list of suggestions in a file.
                suggest_file(drive, su, buf.as_ptr().add(5));
            } else if item.starts_with(b"timeout:") {
                *h.timeout = atoi(&item[8..]);
            } else if !did_intern {
                // Use internal method once.
                suggest_intern(drive, su, interactive);
                if *drive.sps_flags & SPS_DOUBLE != 0 {
                    do_combine = true;
                }
                did_intern = true;
            }
        }

        if do_combine {
            // Combine the two list of suggestions. This must be done last, because sorting
            // changes the order again.
            suggest_list::score_combine(list, su);
        }
    }
}
/// Get up to `maxcount` suggestions for `word` as a list of allocated strings.
unsafe fn suggest_list_of(
    h: &FindHost,
    gap: *mut GArray,
    word: *mut u8,
    maxcount: i32,
    need_cap: bool,
    interactive: bool,
) {
    unsafe {
        let sound = &*(*h.drive).sound;
        let list = &*sound.list;
        let mut sug = mem::zeroed::<SugInfo>();
        find_suggest(h, word, 0, &mut sug, maxcount, false, need_cap, interactive);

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
        suggest_list::find_cleanup(list, &mut sug);
    }
}
/// # Safety
/// `badptr` is NUL-terminated text and `su` points at storage for a `suginfo_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_find(
    badptr: *mut u8,
    badlen: i32,
    su: *mut SugInfo,
    maxcount: i32,
    banbadword: bool,
    need_cap: bool,
    interactive: bool,
    host: *const FindHost,
) {
    unsafe {
        find_suggest(
            &*host,
            badptr,
            badlen,
            su,
            maxcount,
            banbadword,
            need_cap,
            interactive,
        )
    }
}
/// # Safety
/// `gap` is an uninitialized `garray_T` and `word` NUL-terminated text.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugdrive_list(
    gap: *mut GArray,
    word: *mut u8,
    maxcount: i32,
    need_cap: bool,
    interactive: bool,
    host: *const FindHost,
) {
    unsafe { suggest_list_of(&*host, gap, word, maxcount, need_cap, interactive) }
}
