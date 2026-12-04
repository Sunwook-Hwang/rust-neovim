//! The `z=` command: find the bad word under the cursor, list the suggestions, let the user
//! pick one and replace the word.
use crate::spell_characters::{self as characters, OFF_B_P_SPL, OFF_W_P_SPELL};
use crate::spell_dictionary::{repl_from, repl_to};
use crate::spell_language as language;
use crate::spell_navigation::{self as navigation, NavigationHost};
use crate::spell_suggest_drive::{self as suggest_drive, sps_limit};
use crate::spell_suggest_list::{self as suggest_list, SugInfo, Suggest};
use crate::spell_suggest_score as suggest_score;
use crate::spell_suggest_sound::sps_flags;
use crate::spell_suggest_walk::spell_suggest_timeout;
use crate::upcalls::{
    reovim_upcall_l3_curwin_ptr as curwin_ptr,
    reovim_upcall_l3_sugcmd_apply_replace as sugcmd_apply_replace,
    reovim_upcall_l3_sugcmd_beep_flush as sugcmd_beep_flush,
    reovim_upcall_l3_sugcmd_choose_begin as sugcmd_choose_begin,
    reovim_upcall_l3_sugcmd_choose_prompt as sugcmd_choose_prompt,
    reovim_upcall_l3_sugcmd_cursor_line as sugcmd_cursor_line,
    reovim_upcall_l3_sugcmd_message as reovim_spell_sugcommand_message,
    reovim_upcall_l3_sugcmd_msg_advance as sugcmd_msg_advance,
    reovim_upcall_l3_sugcmd_msg_newline as sugcmd_msg_newline,
    reovim_upcall_l3_sugcmd_msg_puts as sugcmd_msg_puts,
    reovim_upcall_l3_sugcmd_msg_state as sugcmd_msg_state,
    reovim_upcall_l3_sugcmd_set_confirm_kind as sugcmd_set_confirm_kind,
    reovim_upcall_l3_sugcmd_undo_save_cursor as sugcmd_undo_save_cursor,
    reovim_upcall_l3_sugcmd_visual_select as sugcmd_visual_select,
    reovim_upcall_l3_utf_head_off as utf_head_off,
};
use core::{ffi::CStr, mem, ptr};
use reovim_base::{allocation, text};

const MAXWLEN: usize = 254;
const IOSIZE: usize = 1025;
const SPS_BEST: i32 = 1;
const SPS_DOUBLE: i32 = 4;
const M_NO_SPELL: i32 = 1;
const M_NO_SUGGESTIONS: i32 = 2;
const M_ONLY: i32 = 3;
const M_REPLACES: i32 = 5;
const FORWARD: i32 = 1;
const SMT_ALL: i32 = 0;
const OFF_W_CURSOR: usize = 136;

const NAV_HOST: NavigationHost = NavigationHost(0);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pos {
    pub lnum: i32,
    pub col: i32,
    pub coladd: i32,
}

unsafe fn bytes<'a>(s: *const u8) -> &'a [u8] {
    // SAFETY: caller supplies a NUL-terminated C string pointer.
    unsafe { CStr::from_ptr(s.cast()).to_bytes() }
}

/// Show the numbered list of suggestions and return the number the user picked.
unsafe fn choose(sug: &SugInfo, msg_scroll_save: i32, verbose_level: i32) -> i32 {
    // SAFETY: `sug` holds valid suggestion entries and `badptr`.
    unsafe {
        let flags = sps_flags;
        let rl = sugcmd_choose_begin(sug.badlen, sug.badptr);
        let count = sug.ga.len;
        let mut text = Vec::with_capacity(IOSIZE);
        let put = |text: &mut Vec<u8>, mirror_from: Option<usize>| {
            text.truncate(IOSIZE - 1);
            text.push(0);
            if let Some(from) = mirror_from {
                text::reovim_text_reverse(text.as_mut_ptr().add(from), ptr::null_mut());
            }
            sugcmd_msg_puts(text.as_ptr());
            text.clear();
        };
        for i in 0..count {
            let stp = &*sug.ga.data.cast::<Suggest>().add(i as usize);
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
            put(&mut text, rl.then_some(0));
            text.extend_from_slice(b" \"");
            text.extend_from_slice(&wcopy);
            text.push(b'"');
            put(&mut text, None);

            if sug.badlen < stp.orglen {
                reovim_spell_sugcommand_message(M_REPLACES, stp.orglen, sug.badptr);
            }
            if verbose_level > 0 {
                let line = if flags & (SPS_DOUBLE | SPS_BEST) != 0 {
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
                sugcmd_msg_advance(30);
                put(&mut text, rl.then_some(1));
            }
            sugcmd_msg_newline(i == count - 1);
        }
        sugcmd_choose_prompt(count, msg_scroll_save)
    }
}

/// "z=": find the badly spelled word under or after the cursor, ask the user for a
/// replacement (or take suggestion `count`) and make it.
unsafe fn suggest(count: i32) {
    // SAFETY: live editor state satisfies the `z=` command contract.
    unsafe {
        let cursor = || (*curwin_ptr()).cast::<u8>().add(OFF_W_CURSOR).cast::<Pos>();
        let spell_slot = || {
            (*curwin_ptr())
                .cast::<u8>()
                .add(OFF_W_P_SPELL)
                .cast::<i32>()
        };
        let prev_cursor = *cursor();
        let mut badlen = 0;
        let mut msg_scroll_save = 0;
        let mut rows = 0;
        let mut verbose_level = 0;
        sugcmd_msg_state(&mut msg_scroll_save, &mut rows, &mut verbose_level);
        let wo_spell_save = *spell_slot();

        'skip: {
            if wo_spell_save == 0 {
                language::reovim_spell_language_parse_direct(*curwin_ptr());
                *spell_slot() = 1;
            }
            let spl = *characters::syntax(*curwin_ptr())
                .cast::<u8>()
                .add(OFF_B_P_SPL)
                .cast::<*const u8>();
            if *spl == 0 {
                reovim_spell_sugcommand_message(M_NO_SPELL, 0, ptr::null());
                break 'skip;
            }

            let vis = sugcmd_visual_select((*cursor()).lnum, &raw mut (*cursor()).col, &mut badlen);
            if vis < 0 {
                break 'skip;
            } else if vis == 0
                && (navigation::reovim_spell_navigation_move(
                    *curwin_ptr(),
                    FORWARD,
                    SMT_ALL,
                    true,
                    ptr::null_mut(),
                    &NAV_HOST,
                ) == 0
                    || (*cursor()).col > prev_cursor.col)
            {
                *cursor() = prev_cursor;
                let curline = sugcmd_cursor_line(ptr::null_mut());
                let mut p = curline.add((*cursor()).col as usize);
                while p > curline && characters::reovim_spell_isword_nmw(p, *curwin_ptr()) {
                    p = p.sub(utf_head_off(curline, p.sub(1)) as usize + 1);
                }
                while *p != 0 && !characters::reovim_spell_isword_nmw(p, *curwin_ptr()) {
                    p = p.add(suggest_score::char_len(p) as usize);
                }
                if !characters::reovim_spell_isword_nmw(p, *curwin_ptr()) {
                    sugcmd_beep_flush();
                    break 'skip;
                }
                (*cursor()).col = p.offset_from(curline) as i32;
            }

            let need_cap = navigation::reovim_spell_navigation_cap(
                *curwin_ptr(),
                (*cursor()).lnum,
                (*cursor()).col,
                &NAV_HOST,
            );

            let mut len = 0usize;
            let curline = sugcmd_cursor_line(&mut len);
            let line = allocation::xmalloc(len + 1).cast::<u8>();
            ptr::copy_nonoverlapping(curline, line, len);
            *line.add(len) = 0;
            spell_suggest_timeout = 5000;

            let mut sug = mem::zeroed::<SugInfo>();
            let limit = sps_limit.min(rows - 2);
            suggest_drive::find_suggest(
                line.add((*cursor()).col as usize),
                badlen,
                &mut sug,
                limit,
                true,
                need_cap,
                true,
            );

            let mut selected = count;
            sugcmd_set_confirm_kind();
            if sug.ga.len <= 0 {
                reovim_spell_sugcommand_message(M_NO_SUGGESTIONS, 0, ptr::null());
            } else if count > 0 {
                if count > sug.ga.len {
                    reovim_spell_sugcommand_message(M_ONLY, sug.ga.len, ptr::null());
                }
            } else {
                selected = choose(&sug, msg_scroll_save, verbose_level);
            }

            if selected > 0 && selected <= sug.ga.len && sugcmd_undo_save_cursor() {
                let stp = *sug.ga.data.cast::<Suggest>().add(selected as usize - 1);
                let word = bytes(stp.word);
                let after = sug.badptr.add(stp.orglen as usize);
                allocation::xfree(repl_from.cast());
                repl_from = ptr::null_mut();
                allocation::xfree(repl_to.cast());
                repl_to = ptr::null_mut();
                if sug.badlen > stp.orglen {
                    let rest = bytes(after);
                    let rest = &rest[..rest.len().min((sug.badlen - stp.orglen) as usize)];
                    let mut to = [word, rest].concat();
                    to.truncate(IOSIZE - 1);
                    to.push(0);
                    repl_from = allocation::xmemdupz(sug.badptr.cast(), sug.badlen as usize);
                    repl_to = allocation::xstrdup(to.as_ptr());
                } else {
                    repl_from = allocation::xmemdupz(sug.badptr.cast(), stp.orglen as usize);
                    repl_to = allocation::xstrdup(stp.word);
                }

                let line_len = bytes(line).len();
                let p =
                    allocation::xmalloc(line_len - stp.orglen as usize + stp.wordlen as usize + 1)
                        .cast::<u8>();
                let col = sug.badptr.offset_from(line) as usize;
                ptr::copy(line, p, col);
                ptr::copy_nonoverlapping(word.as_ptr(), p.add(col), word.len() + 1);
                let tail = bytes(after);
                ptr::copy_nonoverlapping(tail.as_ptr(), p.add(col + word.len()), tail.len() + 1);

                (*cursor()).col = col as i32;
                sugcmd_apply_replace(
                    (*cursor()).lnum,
                    p,
                    col as i32,
                    stp.wordlen + sug.badlen - stp.orglen,
                    stp.orglen,
                    stp.wordlen,
                );
            } else {
                *cursor() = prev_cursor;
            }

            suggest_list::find_cleanup(&mut sug);
            allocation::xfree(line.cast());
        }
        *spell_slot() = wo_spell_save;
    }
}

/// # Safety
/// Live editor state satisfies the `z=` command contract.
pub unsafe extern "C-unwind" fn reovim_spell_sugcommand(count: i32) {
    // SAFETY: caller upholds `suggest`'s live editor contract.
    unsafe { suggest(count) }
}
