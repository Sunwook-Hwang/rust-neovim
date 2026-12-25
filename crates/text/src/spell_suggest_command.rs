//! The `z=` command: find the bad word under the cursor, list the suggestions, let the user
//! pick one and replace the word.
use crate::spell_affix::{semsg_fmt, smsg_fmt};
use crate::spell_characters as characters;
use crate::spell_dictionary;
use crate::spell_language::parse;
use crate::spell_navigation as navigation;
use crate::spell_suggest_drive::{self as suggest_drive, sps_limit};
use crate::spell_suggest_list::{self as suggest_list, SugInfo, Suggest};
use crate::spell_suggest_sound::sps_flags;
use crate::spell_suggest_walk::spell_suggest_timeout;
use crate::spell_window::SpellBlock;
use crate::upcalls::{
    reovim_upcall_l2_undo_msg_ext_set_kind as msg_ext_set_kind,
    reovim_upcall_l3_out_msg_putchar as msg_putchar,
    reovim_upcall_l3_sugcmd_apply_replace as sugcmd_apply_replace,
    reovim_upcall_l3_sugcmd_choose_begin as sugcmd_choose_begin,
    reovim_upcall_l3_sugcmd_choose_prompt as sugcmd_choose_prompt,
    reovim_upcall_l3_sugcmd_cursor_line as sugcmd_cursor_line,
    reovim_upcall_l3_sugcmd_msg_advance as sugcmd_msg_advance,
    reovim_upcall_l3_sugcmd_msg_puts as sugcmd_msg_puts,
    reovim_upcall_l3_sugcmd_msg_state as sugcmd_msg_state,
    reovim_upcall_l3_sugcmd_undo_save_cursor as sugcmd_undo_save_cursor,
    reovim_upcall_l3_sugcmd_visual_select as sugcmd_visual_select,
    reovim_upcall_l5i_buf_beep_flush as sugcmd_beep_flush, reovim_upcall_l6u_has as ui_has,
};
use core::{ptr, sync::atomic::Ordering};
use reovim_base::{
    Position, allocation, live_state, text,
    typed_refs::{LiveWindowMut, win},
};
use std::ffi::{CStr, CString};

const MAXWLEN: usize = 254;
const IOSIZE: usize = 1025;
const SPS_BEST: i32 = 1;
const SPS_DOUBLE: i32 = 4;
const FORWARD: i32 = 1;
const SMT_ALL: i32 = 0;

/// Show the numbered list of suggestions and return the number the user picked.
fn choose(sug: &SugInfo, msg_scroll_save: i32, verbose_level: i32) -> i32 {
    // SAFETY: `sug` holds valid suggestion entries and `badptr`.
    unsafe {
        let flags = sps_flags.load(Ordering::Relaxed);
        let bad_ptr = if sug.badline.is_empty() {
            c"".as_ptr().cast()
        } else {
            sug.badline.as_ptr()
        };
        let rl = sugcmd_choose_begin(sug.badlen, bad_ptr);
        let badline = sug.badline_bytes();
        let count = sug.ga.len();
        let mut text = Vec::with_capacity(IOSIZE);
        let put = |text: &mut Vec<u8>, mirror_from: Option<usize>| {
            text.truncate(IOSIZE - 1);
            text.push(0);
            if let Some(from) = mirror_from {
                text::reovim_text_reverse(text.as_mut_ptr().add(from), ptr::null_mut());
            }
            sugcmd_msg_puts(
                core::ffi::CStr::from_bytes_until_nul(text)
                    .unwrap_or(c"")
                    .to_bytes(),
            );
            text.clear();
        };
        for (i, stp) in sug.ga.iter().enumerate() {
            let word = stp.word_bytes();
            let mut wcopy = word[..word.len().min(MAXWLEN)].to_vec();
            let el = sug.badlen - stp.orglen;
            if el > 0 && stp.wordlen + el <= MAXWLEN as i32 {
                wcopy.truncate(stp.wordlen as usize);
                let rest = badline
                    .get(stp.orglen.max(0) as usize..)
                    .and_then(|s| s.get(..el as usize))
                    .unwrap_or(&[]);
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
                let replaced = badline.iter().take(stp.orglen.max(0) as usize);
                text.extend_from_slice(b" < \"");
                text.extend(replaced.take_while(|&&b| b != 0));
                text.push(b'"');
                put(&mut text, None);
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
            if !ui_has(4) || i != count - 1 {
                msg_putchar(i32::from(b'\n'));
            }
        }
        sugcmd_choose_prompt(count as i32, msg_scroll_save)
    }
}

fn curwin<'a>() -> LiveWindowMut<'a> {
    live_state::current_window_mut().expect("curwin is set")
}

fn set_cursor_col(col: usize) {
    let mut window = curwin();
    let cursor = window.read(win::CURSOR);
    let col = col as i32;
    window.write(win::CURSOR, Position { col, ..cursor });
}

/// A copy of the cursor line, which autocommands can free.
fn cursor_line() -> CString {
    // SAFETY: the current line is NUL-terminated.
    let line = unsafe { CStr::from_ptr(sugcmd_cursor_line(ptr::null_mut()).cast()) };
    line.to_owned()
}

/// The start of the word at `col`, or of the first one behind it.
fn word_at(line: &CStr, col: usize) -> Option<usize> {
    let bytes = line.to_bytes();
    let arabic = characters::arabic_shaping();
    let is_word = |at: usize| {
        let rest = bytes.get(at..).unwrap_or_default();
        characters::is_word_char_curwin(characters::decode_first_char(rest).1)
    };
    let mut at = col;
    while at > 0 && is_word(at) {
        at = navigation::char_before(line, at);
    }
    while at < bytes.len() && !is_word(at) {
        at += characters::cluster_len_spell(&bytes[at..], arabic).max(1);
    }
    is_word(at).then_some(at)
}

/// Puts the cursor on the word to replace: the Visual area, the bad word at the cursor, or else the
/// word under or after it. Returns the length in bytes of a Visual area, zero for a word.
fn select_word(old_cursor: Position) -> Option<i32> {
    let mut badlen = 0;
    let cursor = curwin().field_ptr(win::CURSOR);
    // SAFETY: `cursor` is the cursor of the live current window; the call moves it and ends Visual
    // mode, which does not close the window.
    let selected =
        unsafe { sugcmd_visual_select(old_cursor.line, &raw mut (*cursor).col, &mut badlen) };
    if selected != 0 {
        return (selected > 0).then_some(badlen);
    }
    let found = navigation::move_to(curwin(), FORWARD, SMT_ALL, true, ptr::null_mut());
    if found == 0 || curwin().read(win::CURSOR).col > old_cursor.col {
        // No bad word, or it starts after the cursor.
        curwin().write(win::CURSOR, old_cursor);
        let Some(col) = word_at(&cursor_line(), old_cursor.col as usize) else {
            sugcmd_beep_flush();
            return None;
        };
        set_cursor_col(col);
    }
    Some(0)
}

/// Remembers what `:spellrepall` repeats: `suggestion` for the first bytes of `sug.badline`.
fn set_repl_pair(sug: &SugInfo, suggestion: &Suggest) {
    let badline = sug.badline_bytes();
    let word = suggestion.word_bytes();
    let orglen = suggestion.orglen.max(0);
    // The suggestion can be for a part of the bad word: the rest stays.
    let end = |len: i32| badline.len().min(len as usize);
    let kept = &badline[end(orglen)..end(sug.badlen.max(orglen))];
    let mut to = [word, kept].concat();
    if !kept.is_empty() {
        to.truncate(IOSIZE - 1);
    }
    spell_dictionary::set_repl_pair(&badline[..end(sug.badlen.max(orglen))], &to);
}

/// Replaces the bad word at `col` of `line`, the current line, with `suggestion`.
fn replace(line: &CStr, col: usize, sug: &SugInfo, suggestion: &Suggest) {
    set_repl_pair(sug, suggestion);
    let (before, bad) = line.to_bytes().split_at(col);
    let after = bad.get(suggestion.orglen as usize..).unwrap_or_default();
    let new_line = [before, suggestion.word_bytes(), after].concat();
    set_cursor_col(col);
    // SAFETY: the copy is NUL-terminated, and the call takes it over as the text of the line.
    unsafe {
        sugcmd_apply_replace(
            curwin().read(win::CURSOR).line,
            allocation::reovim_xmemdupz(new_line.as_ptr().cast(), new_line.len()).cast(),
            col as i32,
            suggestion.wordlen + sug.badlen - suggestion.orglen,
            suggestion.orglen,
            suggestion.wordlen,
        );
    }
}

/// Lists the suggestions for the word at the cursor, or takes number `count`, and replaces the word.
fn suggest_word(count: i32, badlen: i32, old_cursor: Position, messages: MessageState) {
    let cursor = curwin().read(win::CURSOR);
    let need_cap = navigation::needs_cap(curwin().as_ref(), cursor.line, cursor.col);
    let line = cursor_line();
    let col = (cursor.col as usize).min(line.count_bytes());
    let mut sug = SugInfo::default();
    spell_suggest_timeout.store(5000, Ordering::Relaxed);
    let limit = sps_limit.load(Ordering::Relaxed).min(messages.rows - 2);
    suggest_drive::find_suggest(
        &line.as_c_str()[col..],
        badlen,
        &mut sug,
        limit,
        true,
        need_cap,
        true,
    );

    let mut selected = count;
    let sug_count = sug.ga.len() as i32;
    msg_ext_set_kind(reovim_base::message_kind::MessageKind::Confirm);
    if sug_count <= 0 {
        smsg_fmt(0, b"No suggestions", &[]);
    } else if count > sug_count {
        smsg_fmt(0, format!("Only {sug_count} suggestions").as_bytes(), &[]);
    } else if count <= 0 {
        selected = choose(&sug, messages.scroll, messages.verbose);
    }

    let suggestion = usize::try_from(selected - 1)
        .ok()
        .and_then(|i| sug.ga.get(i));
    match suggestion.filter(|_| sugcmd_undo_save_cursor()) {
        Some(suggestion) => replace(&line, col, &sug, suggestion),
        None => curwin().write(win::CURSOR, old_cursor),
    }
    suggest_list::find_cleanup(&mut sug);
}

#[derive(Clone, Copy, Default)]
struct MessageState {
    scroll: i32,
    rows: i32,
    verbose: i32,
}

/// "z=": find the badly spelled word under or after the cursor, ask the user for a
/// replacement (or take suggestion `count`) and make it.
fn suggest_at_cursor(count: i32) {
    let old_cursor = curwin().read(win::CURSOR);
    let mut messages = MessageState::default();
    // SAFETY: the out parameters are writable.
    unsafe {
        sugcmd_msg_state(
            &mut messages.scroll,
            &mut messages.rows,
            &mut messages.verbose,
        );
    }
    let old_spell = curwin().read(win::SPELL);
    if old_spell == 0 {
        parse(curwin().as_ref());
        // The current window again: an autocommand can have changed it, and nvim does the same.
        curwin().write(win::SPELL, 1);
    }
    if SpellBlock::current().spelllang().is_empty() {
        semsg_fmt(b"E756: Spell checking is not possible", &[]);
    } else if let Some(badlen) = select_word(old_cursor) {
        suggest_word(count, badlen, old_cursor, messages);
    }
    curwin().write(win::SPELL, old_spell);
}

/// # Safety
/// Live editor state satisfies the `z=` command contract.
pub unsafe extern "C-unwind" fn suggest(count: i32) {
    suggest_at_cursor(count);
}

pub use self::suggest as reovim_spell_sugcommand;
