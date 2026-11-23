//! The `z=` command: find the bad word under the cursor, list the suggestions, let the user
//! pick one and replace the word.
use super::suggest_drive::{self, FindHost};
use super::suggest_list::{self, SugInfo, Suggest};
use core::{ffi::CStr, mem, ptr};

const MAXWLEN: usize = 254;
const IOSIZE: usize = 1025;
const SPS_BEST: i32 = 1;
const SPS_DOUBLE: i32 = 4;
const M_NO_SPELL: i32 = 1;
const M_NO_SUGGESTIONS: i32 = 2;
const M_ONLY: i32 = 3;
const M_HEADER: i32 = 4;
const M_REPLACES: i32 = 5;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pos {
    pub lnum: i32,
    pub col: i32,
    pub coladd: i32,
}
#[repr(C)]
pub struct CommandHost {
    pub find: *const FindHost,
    pub cursor: unsafe extern "C" fn() -> *mut Pos,
    pub spell_get: unsafe extern "C" fn() -> i32,
    pub spell_set: unsafe extern "C" fn(i32),
    pub parse_spelllang: unsafe extern "C-unwind" fn(),
    pub no_spelllang: unsafe extern "C" fn() -> bool,
    /// `(kind, number, text)`
    pub message: unsafe extern "C-unwind" fn(i32, i32, *const u8),
    pub visual_active: unsafe extern "C" fn() -> bool,
    pub visual: unsafe extern "C" fn() -> *const Pos,
    pub beep_spell: unsafe extern "C" fn(),
    pub end_visual: unsafe extern "C-unwind" fn(),
    pub line_len: unsafe extern "C" fn() -> i32,
    pub line_ptr: unsafe extern "C" fn() -> *mut u8,
    /// Move to the next badly spelled word; 0 when there is none.
    pub move_to_bad: unsafe extern "C-unwind" fn() -> usize,
    pub is_word: unsafe extern "C" fn(*const u8) -> bool,
    pub beep_flush: unsafe extern "C" fn(),
    pub need_cap: unsafe extern "C-unwind" fn() -> bool,
    pub rows: unsafe extern "C" fn() -> i32,
    pub msg_kind: unsafe extern "C" fn(),
    /// Start the list; returns whether messages are shown right-to-left.
    pub list_begin: unsafe extern "C" fn() -> bool,
    pub msg_puts: unsafe extern "C-unwind" fn(*const u8),
    pub header_end: unsafe extern "C-unwind" fn(),
    pub msg_newline: unsafe extern "C-unwind" fn(),
    pub rl_mirror: unsafe extern "C" fn(*mut u8),
    pub verbose: unsafe extern "C" fn() -> i64,
    pub msg_advance: unsafe extern "C-unwind" fn(i32),
    pub ext_messages: unsafe extern "C" fn() -> bool,
    /// Ask for a number; sets the flag when the mouse was used.
    pub prompt: unsafe extern "C-unwind" fn(*mut bool) -> i32,
    pub mouse_rows_up: unsafe extern "C" fn() -> i32,
    pub list_end: unsafe extern "C" fn(i32),
    pub msg_scroll: *mut i32,
    pub save_cursor: unsafe extern "C-unwind" fn() -> bool,
    pub set_repl: unsafe extern "C" fn(*const u8, usize, *const u8),
    pub redo: unsafe extern "C" fn(*const u8, i32),
    pub replace_line: unsafe extern "C-unwind" fn(i32, *mut u8),
    pub inserted_bytes: unsafe extern "C-unwind" fn(i32, i32, i32, i32),
}
unsafe fn bytes<'a>(s: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(s.cast()).to_bytes() }
}
/// Show the numbered list of suggestions and return the number the user picked.
unsafe fn choose(h: &CommandHost, sug: &SugInfo, msg_scroll_save: i32) -> i32 {
    unsafe {
        let drive = &*(*h.find).drive;
        let sps_flags = *drive.sps_flags;
        // When 'rightleft' is set the list is drawn right-left.
        let rl = (h.list_begin)();
        // List the suggestions.
        (h.message)(M_HEADER, sug.badlen, sug.badptr);
        (h.header_end)();
        *h.msg_scroll = 1;
        let count = sug.ga.len;
        let mut text = Vec::with_capacity(IOSIZE);
        let put = |h: &CommandHost, text: &mut Vec<u8>, mirror_from: Option<usize>| {
            text.truncate(IOSIZE - 1);
            text.push(0);
            if let Some(from) = mirror_from {
                (h.rl_mirror)(text.as_mut_ptr().add(from));
            }
            (h.msg_puts)(text.as_ptr());
            text.clear();
        };
        for i in 0..count {
            let stp = &*sug.ga.data.cast::<Suggest>().add(i as usize);
            // The suggested word may replace only part of the bad word, add the not replaced
            // part. But only when it's not getting too long.
            let word = bytes(stp.word);
            let mut wcopy = word[..word.len().min(MAXWLEN)].to_vec();
            let el = sug.badlen - stp.orglen;
            if el > 0 && stp.wordlen + el <= MAXWLEN as i32 {
                wcopy.truncate(stp.wordlen as usize);
                let rest =
                    core::slice::from_raw_parts(sug.badptr.add(stp.orglen as usize), el as usize);
                wcopy.extend_from_slice(rest);
            }
            if let Some(nul) = wcopy.iter().position(|b| *b == 0) {
                wcopy.truncate(nul);
            }
            text.extend_from_slice(format!("{:2}", i + 1).as_bytes());
            put(h, &mut text, rl.then_some(0));
            text.extend_from_slice(b" \"");
            text.extend_from_slice(&wcopy);
            text.push(b'"');
            put(h, &mut text, None);

            // The word may replace more than "su_badlen".
            if sug.badlen < stp.orglen {
                (h.message)(M_REPLACES, stp.orglen, sug.badptr);
            }
            if (h.verbose)() > 0 {
                // Add the score.
                let line = if sps_flags & (SPS_DOUBLE | SPS_BEST) != 0 {
                    format!(
                        " ({}{} - {})",
                        if stp.salscore { "s " } else { "" },
                        stp.score,
                        stp.altscore
                    )
                } else {
                    format!(" ({})", stp.score)
                };
                text.extend_from_slice(line.as_bytes());
                // skip the space when mirroring
                (h.msg_advance)(30);
                put(h, &mut text, rl.then_some(1));
            }
            if !(h.ext_messages)() || i < count - 1 {
                (h.msg_newline)();
            }
        }
        // Ask for choice.
        let mut mouse_used = false;
        let mut selected = (h.prompt)(&mut mouse_used);
        if mouse_used {
            selected = count + 1 - (h.mouse_rows_up)();
        }
        (h.list_end)(msg_scroll_save);
        selected
    }
}
/// "z=": find the badly spelled word under or after the cursor, ask the user for a
/// replacement (or take suggestion `count`) and make it.
unsafe fn suggest(h: &CommandHost, count: i32) {
    unsafe {
        let find = &*h.find;
        let drive = &*find.drive;
        let sound = &*drive.sound;
        let list = &*sound.list;
        let prev_cursor = *(h.cursor)();
        let mut badlen = 0;
        let msg_scroll_save = *h.msg_scroll;
        let wo_spell_save = (h.spell_get)();

        'skip: {
            if wo_spell_save == 0 {
                (h.parse_spelllang)();
                (h.spell_set)(1);
            }
            if (h.no_spelllang)() {
                (h.message)(M_NO_SPELL, 0, ptr::null());
                break 'skip;
            }

            if (h.visual_active)() {
                // Use the Visually selected text as the bad word. But reject a multi-line
                // selection.
                let visual = *(h.visual)();
                if (*(h.cursor)()).lnum != visual.lnum {
                    (h.beep_spell)();
                    break 'skip;
                }
                badlen = (*(h.cursor)()).col - visual.col;
                if badlen < 0 {
                    badlen = -badlen;
                } else {
                    (*(h.cursor)()).col = visual.col;
                }
                badlen += 1;
                (h.end_visual)();
                // make sure we don't include the NUL at the end of the line
                badlen = badlen.min((h.line_len)() - (*(h.cursor)()).col);
            } else if (h.move_to_bad)() == 0 || (*(h.cursor)()).col > prev_cursor.col {
                // Find the start of the badly spelled word. No bad word or it starts after
                // the cursor: use the word under the cursor.
                *(h.cursor)() = prev_cursor;
                let curline = (h.line_ptr)();
                let mut p = curline.add((*(h.cursor)()).col as usize);
                // Backup to before start of word.
                while p > curline && (h.is_word)(p) {
                    p = p.sub((list.head_off)(curline, p.sub(1)) as usize + 1);
                }
                // Forward to start of word.
                while *p != 0 && !(h.is_word)(p) {
                    p = p.add(((*list.score).char_len)(p) as usize);
                }
                if !(h.is_word)(p) {
                    // No word found.
                    (h.beep_flush)();
                    break 'skip;
                }
                (*(h.cursor)()).col = p.offset_from(curline) as i32;
            }

            // Get the word and its length. Figure out if the word should be capitalised.
            let need_cap = (h.need_cap)();

            // Make a copy of current line since autocommands may free the line.
            let len = (h.line_len)() as usize;
            let line = (sound.malloc)(len + 1);
            ptr::copy_nonoverlapping((h.line_ptr)(), line, len);
            *line.add(len) = 0;
            *find.timeout = 5000;

            // Get the list of suggestions. Limit to 'lines' - 2 or the number in
            // 'spellsuggest', whatever is smaller.
            let mut sug = mem::zeroed::<SugInfo>();
            let limit = (*drive.sps_limit).min((h.rows)() - 2);
            suggest_drive::find_suggest(
                find,
                line.add((*(h.cursor)()).col as usize),
                badlen,
                &mut sug,
                limit,
                true,
                need_cap,
                true,
            );

            let mut selected = count;
            (h.msg_kind)();
            if sug.ga.len <= 0 {
                (h.message)(M_NO_SUGGESTIONS, 0, ptr::null());
            } else if count > 0 {
                if count > sug.ga.len {
                    (h.message)(M_ONLY, sug.ga.len, ptr::null());
                }
            } else {
                selected = choose(h, &sug, msg_scroll_save);
            }

            if selected > 0 && selected <= sug.ga.len && (h.save_cursor)() {
                // Save the from and to text for :spellrepall.
                let stp = *sug.ga.data.cast::<Suggest>().add(selected as usize - 1);
                let word = bytes(stp.word);
                let after = sug.badptr.add(stp.orglen as usize);
                if sug.badlen > stp.orglen {
                    // Replacing less than "su_badlen", append the remainder to repl_to.
                    let rest = bytes(after);
                    let rest = &rest[..rest.len().min((sug.badlen - stp.orglen) as usize)];
                    let mut to = [word, rest].concat();
                    to.truncate(IOSIZE - 1);
                    to.push(0);
                    (h.set_repl)(sug.badptr, sug.badlen as usize, to.as_ptr());
                } else {
                    // Replacing su_badlen or more, use the whole word.
                    (h.set_repl)(sug.badptr, stp.orglen as usize, stp.word);
                }

                // Replace the word.
                let line_len = bytes(line).len();
                let p = (sound.malloc)(line_len - stp.orglen as usize + stp.wordlen as usize + 1);
                let c = sug.badptr.offset_from(line) as usize;
                ptr::copy(line, p, c);
                ptr::copy_nonoverlapping(word.as_ptr(), p.add(c), word.len() + 1);
                let tail = bytes(after);
                ptr::copy_nonoverlapping(tail.as_ptr(), p.add(c + word.len()), tail.len() + 1);

                // For redo we use a change-word command.
                (h.redo)(p.add(c), stp.wordlen + sug.badlen - stp.orglen);

                (h.replace_line)((*(h.cursor)()).lnum, p);
                (*(h.cursor)()).col = c as i32;
                (h.inserted_bytes)((*(h.cursor)()).lnum, c as i32, stp.orglen, stp.wordlen);
            } else {
                *(h.cursor)() = prev_cursor;
            }

            suggest_list::find_cleanup(list, &mut sug);
            (list.free)(line.cast());
        }
        (h.spell_set)(wo_spell_save);
    }
}
/// # Safety
/// Host is the Native `z=` command Host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugcommand(count: i32, host: *const CommandHost) {
    unsafe { suggest(&*host, count) }
}
