//! The backtracking engine walks the program by position and a lent line by column.
// The notice of the backtracking engine in Neovim's regexp.c, from which this file is translated:
//
// Backtracking regular expression implementation.
//
// NOTICE:
//
// This is NOT the original regular expression code as written by Henry
// Spencer.  This code has been modified specifically for use with the VIM
// editor, and should not be used separately from Vim.  If you want a good
// regular expression library, get the original code.  The copyright notice
// that follows is from the original.
//
// END NOTICE
//
//      Copyright (c) 1986 by University of Toronto.
//      Written by Henry Spencer.  Not derived from licensed software.
//
//      Permission is granted to anyone to use this software for any
//      purpose on any computer system, and to redistribute it freely,
//      subject to the following restrictions:
//
//      1. The author is not responsible for the consequences of use of
//              this software, no matter how awful, even if they arise
//              from defects in it.
//
//      2. The origin of this software must not be misrepresented, either
//              by explicit claim or by omission.
//
//      3. Altered versions must be plainly marked as such, and must not
//              be misrepresented as being the original software.
//
// Beware that some of this code is subtly aware of the way operator
// precedence is structured in regular expressions.  Serious changes in
// regular-expression syntax might require a total rethink.
//
// Changes have been made by Tony Andrews, Olaf 'Rhialto' Seibert, Robert
// Webb, Ciaran McCreesh and Bram Moolenaar.
// Named character class support added by Walter Briscoe (1998 Jul 01)

use super::super::{Brace, RegStack};
use super::*;
use reovim_base::editor_globals::got_int;

// What became of a node or of what a node on the stack waited for.
const FAIL: i32 = 1;
const CONT: i32 = 2;
const BREAK: i32 = 3;
const MATCHED: i32 = 4;
const NO: i32 = 5;
/// The node took the end of the line: the one behind it goes on in the next line.
const NEXT_LINE: i32 = 6;

/// What `run` can not do while the line is lent to it, because it reads another line, runs code of
/// the user or shows a message. The caller does it and runs on.
#[derive(Default)]
pub(super) enum Need {
    /// Nothing: the execution is over.
    #[default]
    Nothing,
    /// The line that the match has gone to.
    Line,
    /// The line behind this one.
    NextLine,
    /// The line that the match has gone to, at its end.
    LineEnd,
    /// The line that the match has gone to, one character before its place there.
    CharacterBefore,
    /// A look at what the user does.
    Poll,
    /// The next line for a repeat, which has matched this often.
    Repeat(i32),
    /// The length of the text at the input that the back-reference matches, whose group is not only
    /// in this line, or `OTHER_TEXT`.
    BackReference,
    /// Whether the input is where the node wants it to a mark.
    Mark,
    /// Whether the input is in the Visual block.
    Visual,
    /// The message of a program that can not be right. This try has failed.
    Damaged(&'static core::ffi::CStr),
    /// The message of a stack that outgrew 'maxmempattern'. This try has failed.
    TooMuchMemory,
}

/// Where `run` goes on.
#[derive(Clone, Copy)]
enum Phase {
    /// With what is known of the program.
    Begin,
    /// With a try at the start column, or the next one where a match can start.
    Try,
    /// After a try.
    Tried { matched: bool },
    /// With a look at what the user does before the next node.
    Look,
    /// At the node.
    Node,
    /// At the node, which has its answer.
    Answered,
    /// With the topmost item of the stack.
    Unwind,
    /// With the repeat on top of the stack, `moved` when it has taken one step already.
    Star { moved: bool },
    /// With the look-behind on top of the stack, which is tried from the input on.
    Behind,
}

/// An execution of a program.
struct Frame<'p> {
    prog: &'p BtProgram,
    /// See `Program::required`.
    required: &'p Cell<i32>,
    stack: RegStack,
    /// The column that the match is tried from.
    start: i32,
    /// The node, 0 for none: a program starts with its magic number.
    scan: usize,
    status: i32,
    phase: Phase,
    /// The answer to what `run` needed last.
    answer: Option<i32>,
    /// How many nodes and tries there were since the last look at the deadline.
    nodes: i32,
    tries: i32,
    /// The least and the most that the `\{}` of one item takes that is matched next.
    simple_limits: (i64, i64),
}

/// Executes `prog` from column `col` on: the number of lines of the match, 0 for none.
pub(in crate::regex_engine) fn bt_regexec_both(
    rex: &mut Rex<'_>,
    prog: &BtProgram,
    required: &Cell<i32>,
    col: i32,
) -> i32 {
    if rex.multi && rex.first < 1 {
        super::super::siemsg_str("E38: Null argument");
        return 0;
    }
    let mut frame = Frame {
        prog,
        required,
        stack: super::super::take_regstack(),
        start: col,
        scan: 0,
        status: NO,
        phase: Phase::Begin,
        answer: None,
        nodes: 0,
        tries: 0,
        simple_limits: (0, 0),
    };
    loop {
        match with_line(rex, |rex, line| frame.run(rex, line)) {
            Need::Nothing => break,
            Need::Line => {}
            Need::NextLine => to_next_line(rex),
            Need::LineEnd => {
                rex.col = line_len(rex, rex.line_number);
                reg_breakcheck(rex);
            }
            Need::CharacterBefore => with_line(rex, |rex, line| {
                rex.col = reovim_base::mbyte::previous_start(line, rex.col as usize) as i32;
            }),
            Need::Poll => super::super::poll(rex),
            Need::Repeat(count) => {
                to_next_line(rex);
                frame.answer = Some(count);
            }
            Need::BackReference => {
                let group = usize::from(prog.code[frame.scan] - 100);
                let (start, end) = (rex.start[group], rex.end[group]);
                frame.answer = Some(match_over_lines(rex, start, end).unwrap_or(OTHER_TEXT));
            }
            Need::Mark => {
                let name = i32::from(prog.code[frame.scan + 3]);
                let wanted = match prog.code[frame.scan + 4] {
                    b'<' => core::cmp::Ordering::Greater,
                    b'>' => core::cmp::Ordering::Less,
                    _ => core::cmp::Ordering::Equal,
                };
                frame.answer = Some(i32::from(mark_order(rex, name) == Some(wanted)));
            }
            Need::Visual => {
                let col = rex.col;
                frame.answer = Some(i32::from(match visual_place(rex, col) {
                    VisualPlace::Outside => false,
                    VisualPlace::Inside => true,
                    VisualPlace::Block(block) => in_visual_block(rex, col, &block),
                }));
            }
            Need::Damaged(_) | Need::TooMuchMemory if !rex.may_ask_editor() => {}
            Need::Damaged(message) => super::super::internal_message(message),
            Need::TooMuchMemory => {
                super::super::emsg_cstr(c"E363: Pattern uses more memory than 'maxmempattern'");
            }
        }
        if rex.is_given_up() {
            break;
        }
    }
    let (col, matched) = (
        frame.start,
        matches!(frame.phase, Phase::Tried { matched: true }),
    );
    super::super::keep_regstack(frame.stack);
    if !matched {
        return 0;
    }
    cleanup_subexpr(rex);
    if rex.start[0].line < 0 {
        rex.start[0] = Pos { line: 0, col };
    }
    if rex.end[0].line < 0 {
        rex.end[0] = rex.place();
    } else {
        rex.line_number = rex.end[0].line;
    }
    super::super::set_ext_out(None);
    if prog.zgroups {
        cleanup_zsubexpr(rex);
        let places = (0..10).map(|i| {
            let place = |end| super::super::zsub_get_pos(end, i);
            (i, place(false), place(true))
        });
        super::super::keep_syntax_groups(rex, places);
    }
    let lines = 1 + rex.line_number;
    let (start, end) = (rex.start[0], rex.end[0]);
    if end.line < start.line || (end.line == start.line && end.col < start.col) {
        rex.end[0] = start;
    }
    *rex.match_col = col;
    lines
}

/// The starts or the ends of the groups.
fn captures<'r>(rex: &'r mut Rex<'_>, end: bool) -> &'r mut [Pos; 10] {
    if end { rex.end } else { rex.start }
}
fn save_capture(rex: &mut Rex<'_>, item: &mut RegItem, z: bool, end: bool, n: usize) {
    let here = rex.place();
    item.saved.pos = if z {
        super::super::zsub_swap_pos(end, n, here)
    } else {
        core::mem::replace(&mut captures(rex, end)[n], here)
    };
}
fn restore_capture(rex: &mut Rex<'_>, item: &RegItem) {
    let (z, end) = (matches!(item.state, 3 | 4), matches!(item.state, 2 | 4));
    let n = item.no as usize;
    if z {
        super::super::zsub_set_pos(end, n, item.saved.pos);
    } else {
        captures(rex, end)[n] = item.saved.pos;
    }
}
/// The number that is stored at `at`.
#[inline]
fn limit(code: &[u8], at: usize) -> i64 {
    i64::from(u32::from_be_bytes([
        code[at],
        code[at + 1],
        code[at + 2],
        code[at + 3],
    ]))
}
/// The node behind the one at `scan`, 0 for none.
#[inline]
fn next_node(code: &[u8], scan: usize) -> usize {
    super::super::bt_code_link(code, scan).unwrap_or(0)
}

/// Where an execution that leaves the line for `need` goes on, if not with a new try.
fn phase_after(need: &Need, phase: Phase) -> Phase {
    match need {
        Need::Damaged(_) | Need::TooMuchMemory => Phase::Tried { matched: false },
        _ => phase,
    }
}

impl Frame<'_> {
    /// Matches in `line`, which is that of `rex`, until something else is needed or the execution is
    /// over. The match may go to another line, but nothing looks at the text of that before it is
    /// lent.
    fn run(&mut self, rex: &mut Rex<'_>, line: &[u8]) -> Need {
        let mut phase = self.phase;
        let need = self.run_from(&mut phase, rex, line);
        self.phase = phase;
        need
    }

    /// [`Self::run`] with the phase in a place of its own, so that most of the steps from one to the next
    /// are jumps.
    #[inline(always)]
    fn run_from(&mut self, phase: &mut Phase, rex: &mut Rex<'_>, line: &[u8]) -> Need {
        let code = &*self.prog.code;
        let lent = rex.line_number;
        loop {
            match *phase {
                Phase::Begin => {
                    if !self.may_match(rex, line) {
                        return Need::Nothing;
                    }
                    *phase = Phase::Try;
                }
                Phase::Try => {
                    if !self.go_to_start(rex, line) {
                        return Need::Nothing;
                    }
                    rex.col = self.start;
                    rex.clear = 1;
                    rex.clear_z = i32::from(self.prog.zgroups);
                    self.stack.reset();
                    self.scan = 1;
                    self.nodes = 0;
                    *phase = Phase::Look;
                }
                Phase::Tried { matched } => {
                    if matched || self.prog.anchored {
                        return Need::Nothing;
                    }
                    if lent != 0 || rex.line_number != 0 {
                        rex.line_number = 0;
                        return Need::Line;
                    }
                    let text = text_at(line, self.start);
                    if text.is_empty() {
                        return Need::Nothing;
                    }
                    self.start = int_length(self.start as usize + first_cluster(text));
                    if rex.deadline.is_some() {
                        self.tries += 1;
                        if self.tries == 20 {
                            self.tries = 0;
                            if super::super::did_time_out(rex) {
                                return Need::Nothing;
                            }
                        }
                    }
                    *phase = Phase::Try;
                }
                Phase::Look => {
                    *phase = Phase::Node;
                    if poll_due(rex) {
                        return Need::Poll;
                    }
                }
                _ if rex.line_number != lent => return Need::Line,
                Phase::Node | Phase::Answered => {
                    let mut answered = matches!(*phase, Phase::Answered);
                    self.status = loop {
                        if got_int() || self.scan == 0 {
                            break FAIL;
                        }
                        if rex.deadline.is_some() && !answered {
                            self.nodes += 1;
                            if self.nodes == 100 {
                                self.nodes = 0;
                                if super::super::did_time_out(rex) {
                                    break FAIL;
                                }
                            }
                        }
                        answered = false;
                        let mut next = next_node(code, self.scan);
                        match self.step(rex, line, &mut next) {
                            Ok(CONT) => self.scan = next,
                            Ok(NEXT_LINE) => {
                                self.scan = next;
                                *phase = Phase::Node;
                                return Need::NextLine;
                            }
                            Ok(status) => break status,
                            Err(need) => {
                                *phase = phase_after(&need, Phase::Answered);
                                return need;
                            }
                        }
                    };
                    self.answer = None;
                    *phase = Phase::Unwind;
                }
                Phase::Unwind | Phase::Star { .. } | Phase::Behind => {
                    let item = if self.status == FAIL {
                        None
                    } else {
                        self.stack.top()
                    };
                    let Some(mut item) = item else {
                        let matched = self.status == MATCHED;
                        *phase = Phase::Tried { matched };
                        if self.scan == 0 {
                            return Need::Damaged(c"E44: Corrupted regexp program");
                        }
                        continue;
                    };
                    self.phase = *phase;
                    match self.unwind(rex, line, &mut item) {
                        // The item stays for what is matched next.
                        Ok(true) => {
                            self.stack.set_top(item);
                            *phase = Phase::Look;
                        }
                        Ok(false) => {
                            self.stack.pop();
                            *phase = if self.status == CONT {
                                Phase::Look
                            } else {
                                Phase::Unwind
                            };
                        }
                        Err(need) => {
                            *phase = phase_after(&need, self.phase);
                            return need;
                        }
                    }
                }
            }
        }
    }

    /// Whether the line can have a match as far as a look at the program tells.
    fn may_match(&self, rex: &Rex<'_>, line: &[u8]) -> bool {
        let prog = self.prog;
        if rex.maxcol > 0 && self.start >= rex.maxcol {
            return false;
        }
        if let Some(must) = prog.must {
            let must = literal(&prog.code, must);
            let c = utf8::decode_with_length_slice(must).1;
            let mut from = self.start;
            loop {
                let Some(at) = find_start(rex, line, c, from) else {
                    return false;
                };
                let text = text_at(line, at);
                if let Some(length) = same_text(rex, text, must, self.required.get()) {
                    self.required.set(length);
                    break;
                }
                from = at + first_cluster(text) as i32;
            }
        }
        if !prog.anchored {
            return true;
        }
        let c = utf8::decode_with_length_slice(text_at(line, self.start)).1;
        let start = prog.start;
        start == 0
            || start == c
            || (rex.ic
                && (super::super::fold(start) == super::super::fold(c)
                    || (c < 255
                        && start < 255
                        && super::super::case_lower(start) == super::super::case_lower(c))))
    }

    /// Goes to the next column where a match can start.
    fn go_to_start(&mut self, rex: &Rex<'_>, line: &[u8]) -> bool {
        if self.prog.anchored {
            return true;
        }
        if got_int() {
            return false;
        }
        if self.prog.start != 0 {
            let Some(at) = find_start(rex, line, self.prog.start, self.start) else {
                return false;
            };
            self.start = at;
        }
        rex.maxcol <= 0 || self.start < rex.maxcol
    }

    fn push(&mut self, item: RegItem) -> Result<(), Need> {
        if self.stack.push(item, super::super::maxmem_value()) {
            Ok(())
        } else {
            Err(Need::TooMuchMemory)
        }
    }

    /// Matches the node at `self.scan`. `next` is the node that follows it.
    fn step(&mut self, rex: &mut Rex<'_>, line: &[u8], next: &mut usize) -> Result<i32, Need> {
        let code = &*self.prog.code;
        let scan = self.scan;
        let operand = scan + 3;
        let multi = rex.multi;
        let text = text_at(line, rex.col);
        // The end of the line is the character NUL, which the bytes C0 80 are too: only a byte that
        // starts a longer character has to be decoded.
        let current = || match text.first() {
            None => 0,
            Some(&byte @ ..0xc0) => i32::from(byte),
            _ => utf8::decode_with_length_slice(text).1,
        };
        let raw = i32::from(code[scan]);
        let newline = (50..=78).contains(&raw);
        if newline && takes_line_end(rex) && text.is_empty() {
            return Ok(NEXT_LINE);
        }
        if rex.linebreak && newline && text.first() == Some(&b'\n') {
            rex.col += first_cluster(text) as i32;
            return Ok(CONT);
        }
        let op = if newline { raw - 30 } else { raw };
        let continue_if = |holds: bool| Ok(if holds { CONT } else { NO });
        match op {
            1 => return continue_if(rex.col == 0),
            2 => return continue_if(current() == 0),
            201 => {
                return continue_if(
                    rex.line_number == 0 && rex.col == 0 && (!multi || rex.first <= 1),
                );
            }
            202 => return continue_if(rex.line_number == rex.maxline && current() == 0),
            203 => {
                let here = (rex.line_number + rex.first, rex.col);
                return continue_if(rex.cursor().is_some_and(|p| (p.line, p.col) == here));
            }
            207 => {
                let Some(there) = self.answer.take() else {
                    return Err(Need::Mark);
                };
                return continue_if(there != 0);
            }
            208 => {
                let inside = match self.answer.take() {
                    Some(inside) => inside != 0,
                    None => match visual_place(rex, rex.col) {
                        VisualPlace::Outside => false,
                        VisualPlace::Inside => true,
                        VisualPlace::Block(_) => return Err(Need::Visual),
                    },
                };
                return continue_if(inside);
            }
            204 => {
                let number = (rex.line_number + rex.first) as u32;
                return continue_if(multi && re_num_cmp(number, &code[scan..]) != 0);
            }
            205 => return continue_if(re_num_cmp(rex.col as u32 + 1, &code[scan..]) != 0),
            206 => {
                let cells = rex
                    .live_window()
                    .and_then(|window| Some((window, window.buffer()?)))
                    .map_or(0, |(window, buffer)| {
                        cells_before(rex, window, buffer, line)
                    });
                return continue_if(re_num_cmp(cells as u32 + 1, &code[scan..]) != 0);
            }
            15 => {
                let class = rex.class(text);
                return continue_if(
                    current() != 0 && class > 1 && previous_class(rex, line) != class,
                );
            }
            16 => {
                let previous = previous_class(rex, line);
                return continue_if(
                    rex.col > 0 && !matches!(previous, 0 | 1) && rex.class(text) != previous,
                );
            }
            20 | 23..=48 => {
                let (len, c) = utf8::decode_with_length_slice(text);
                let digit = text.first().is_some_and(u8::is_ascii_digit);
                let accepted = match op {
                    20 => c != 0,
                    23 | 24 => super::super::is_ident(c) && (op == 23 || !digit),
                    25 | 26 => rex.is_keyword(c) && (op == 25 || !digit),
                    27 | 28 => crate::regex_engine::reovim_regex_is_file(c) && (op == 27 || !digit),
                    29 | 30 => super::super::is_print(c) && (op == 29 || !digit),
                    31 => matches!(c, 9 | 32),
                    32 => c != 0 && !matches!(c, 9 | 32),
                    _ => {
                        let mask = [1, 2, 4, 8, 16, 32, 64, 128][((op - 33) / 2) as usize];
                        if c == 0 || !(0..256).contains(&c) {
                            op % 2 == 0 && c != 0
                        } else {
                            let yes = i32::from(super::super::class_tab_at(c as u8)) & mask != 0;
                            if op % 2 == 1 { yes } else { !yes }
                        }
                    }
                };
                if accepted {
                    rex.col += cluster_len(text, (len, c)) as i32;
                }
                return continue_if(accepted);
            }
            5 => {
                let first = code[operand];
                if first != text.first().copied().unwrap_or(0) && !rex.ic {
                    return Ok(NO);
                }
                if first != 0 {
                    let length = if code[operand + 1] == 0 && !rex.ic {
                        Some(1)
                    } else {
                        let wanted = literal(code, operand);
                        same_text(rex, wanted, text, wanted.len() as i32)
                    };
                    let Some(length) = length else {
                        return Ok(NO);
                    };
                    if text.get(length as usize).is_some_and(|&byte| byte >= 128)
                        && !rex.icombine
                        && code[*next] != 209
                        && compose_slice(text, text_at(text, length), &mut 0, arabic_enabled())
                    {
                        return Ok(NO);
                    }
                    rex.col += length;
                }
            }
            21 | 22 => {
                let set = literal(code, operand);
                let (len, c) = utf8::decode_with_length_slice(text);
                let found = || find_char_known_len_slice(set, rex.ic, c, arabic_enabled());
                if c == 0 || found().is_none() == (op == 21) {
                    return Ok(NO);
                }
                // The composing characters behind the first one of the set.
                let base = utf8::decode_with_length_slice(set).0;
                let composing = &set[base..first_cluster(set).max(base)];
                if !text_at(text, len as i32).starts_with(composing) {
                    return Ok(NO);
                }
                rex.col += (len + composing.len()) as i32;
            }
            200 => {
                let wanted = literal(code, operand);
                let length = first_cluster(wanted);
                if length < 2 {
                    return Ok(NO);
                }
                let ch = utf8::decode_with_length_slice(wanted).1;
                if legacy_composing(ch) {
                    let mut at = 0;
                    while at < text.len() {
                        let rest = &text[at..];
                        let (len, input) = utf8::decode_with_length_slice(rest);
                        if !legacy_composing(input) {
                            if at > 0 {
                                break;
                            }
                        } else if ch == input {
                            rex.col += (at + first_cluster(rest)) as i32;
                            return Ok(MATCHED);
                        }
                        at += len;
                    }
                    return Ok(NO);
                }
                let Some(length) = same_text(rex, wanted, text, length as i32) else {
                    return Ok(NO);
                };
                rex.col += length;
            }
            209 => {
                let mut at = 0;
                loop {
                    let (len, c) = utf8::decode_with_length_slice(&text[at..]);
                    if !legacy_composing(c) {
                        break;
                    }
                    at += len;
                }
                rex.col += at as i32;
            }
            NOTHING => {}
            BACK => {
                let existing = self.stack.backs.find_saved(scan);
                if existing.is_some_and(|(_, saved)| reg_save_equal(rex, &saved)) {
                    return Ok(NO);
                }
                let saved = reg_save(rex, &self.stack.backs);
                let index = existing.map(|(i, _)| i);
                self.stack.backs.set_or_push(index, scan, saved);
            }
            80..=99 | 111..=119 | 121..=129 => {
                let z = op >= 110;
                let end = if z { op >= 120 } else { op >= 90 };
                let group = (op % 10) as usize;
                if z {
                    cleanup_zsubexpr(rex);
                } else {
                    cleanup_subexpr(rex);
                }
                let state = 1 + i32::from(end) + 2 * i32::from(z);
                let mut item = RegItem::new(state, scan);
                item.no = group as i16;
                save_capture(rex, &mut item, z, end, group);
                self.push(item)?;
            }
            NOPEN | NCLOSE => self.push(RegItem::new(0, scan))?,
            101..=109 => {
                cleanup_subexpr(rex);
                let group = (op - 100) as usize;
                let (start, end) = (rex.start[group], rex.end[group]);
                let length = match self.answer.take() {
                    Some(length) => (length != OTHER_TEXT).then_some(length),
                    None if start.line < 0 || end.line < 0 => Some(0),
                    None if start.line == rex.line_number && end.line == rex.line_number => {
                        same_text(rex, text_at(line, start.col), text, end.col - start.col)
                    }
                    None => return Err(Need::BackReference),
                };
                let Some(length) = length else {
                    return Ok(NO);
                };
                rex.col += length;
            }
            131..=139 => {
                if !rex.may_ask_editor() {
                    return Ok(NO);
                }
                cleanup_zsubexpr(rex);
                let groups = super::super::ext_in();
                let group = groups.as_deref().and_then(|g| g.group((op - 130) as usize));
                if let Some(wanted) = group {
                    let wanted = wanted.to_bytes();
                    let Some(length) = same_text(rex, wanted, text, wanted.len() as i32) else {
                        return Ok(NO);
                    };
                    rex.col += length;
                }
            }
            BRANCH => {
                if i32::from(code[*next]) == BRANCH {
                    self.push(RegItem::new(5, scan))?;
                    return Ok(BREAK);
                }
                *next = operand;
            }
            BRACE_LIMITS => {
                let (min, max) = (limit(code, operand), limit(code, operand + 4));
                let n = i32::from(code[*next]);
                if n == BRACE_SIMPLE {
                    self.simple_limits = (min, max);
                } else if (140..150).contains(&n) {
                    self.stack
                        .start_brace((n - 140) as usize, Brace { min, max, count: 0 });
                } else {
                    return Err(Need::Damaged(c"BRACE_LIMITS"));
                }
            }
            140..=149 => {
                let i = (op - 140) as usize;
                let brace = &mut self.stack.braces[i];
                brace.count += 1;
                let Brace { min, max, count } = *brace;
                let state = if count <= min.min(max) {
                    6
                } else if min <= max && count <= max {
                    7
                } else if min > max && count <= min {
                    8
                } else {
                    -1
                };
                if state >= 0 {
                    let mut item = RegItem::new(state, scan);
                    if state != 8 {
                        item.no = i as i16;
                        *next = operand;
                    }
                    item.saved = reg_save(rex, &self.stack.backs);
                    self.push(item)?;
                }
            }
            BRACE_SIMPLE | STAR | PLUS => {
                let literal_next = i32::from(code[*next]) == 5;
                let first = if literal_next {
                    i32::from(code[*next + 3])
                } else {
                    0
                };
                let folded = if literal_next && rex.ic {
                    if super::super::is_upper(first) {
                        super::super::case_lower(first)
                    } else {
                        super::super::case_upper(first)
                    }
                } else {
                    first
                };
                let (min, max) = match op {
                    BRACE_SIMPLE => self.simple_limits,
                    STAR => (0, 32767i64 << 16),
                    _ => (1, 32767i64 << 16),
                };
                let done = self.answer.take().unwrap_or(0);
                let most = i32::try_from(max).unwrap_or(i32::MAX);
                let count = i64::from(regrepeat(rex, line, &code[operand..], done, most)?);
                if got_int() {
                    return Ok(FAIL);
                }
                if count < min.min(max) {
                    return Ok(NO);
                }
                let star = super::super::Star {
                    next: first,
                    folded,
                    count,
                    min,
                    max,
                };
                let item = RegItem::new(if min <= max { 12 } else { 13 }, scan);
                let maxmem = super::super::maxmem_value();
                if !self.stack.push_star(item, star, maxmem) {
                    return Err(Need::TooMuchMemory);
                }
                return Ok(BREAK);
            }
            NOMATCH | MATCH | SUBPAT => {
                let mut item = RegItem::new(9, scan);
                item.no = op as i16;
                item.saved = reg_save(rex, &self.stack.backs);
                self.push(item)?;
                *next = operand;
            }
            BEHIND | NOBEHIND => {
                let mut behind = Behind::zeroed();
                save_subexpr(rex, &mut behind);
                let mut item = RegItem::new(10, scan);
                item.no = op as i16;
                item.saved = reg_save(rex, &self.stack.backs);
                let maxmem = super::super::maxmem_value();
                if !self.stack.push_behind(item, behind, maxmem) {
                    return Err(Need::TooMuchMemory);
                }
            }
            BHPOS => {
                return continue_if(reg_save_equal(rex, &super::super::behind_pos_get()));
            }
            18 => {
                let c = current();
                if c == 0 && takes_line_end(rex) {
                    return Ok(NEXT_LINE);
                }
                if c != 10 || !rex.linebreak {
                    return Ok(NO);
                }
                rex.col += first_cluster(text) as i32;
            }
            END => return Ok(MATCHED),
            _ => return Err(Need::Damaged(c"E44: Corrupted regexp program")),
        }
        Ok(CONT)
    }

    /// Goes on with `item`, the topmost one of the stack, after what it waited for ended with
    /// `self.status`. Whether the item stays there; it waits for what is at `self.scan` then.
    fn unwind(&mut self, rex: &mut Rex<'_>, line: &[u8], item: &mut RegItem) -> Result<bool, Need> {
        let code = &*self.prog.code;
        let status = self.status;
        match item.state {
            0 => self.scan = item.scan,
            1..=4 => {
                if status == NO {
                    restore_capture(rex, item);
                }
                self.scan = item.scan;
            }
            5 => {
                if status == MATCHED {
                    self.scan = item.scan;
                    return Ok(false);
                }
                if status != BREAK {
                    reg_restore(rex, &mut self.stack.backs, &item.saved);
                    self.scan = item.scan;
                }
                if self.scan != 0 && i32::from(code[self.scan]) == BRANCH {
                    item.scan = next_node(code, self.scan);
                    item.saved = reg_save(rex, &self.stack.backs);
                    self.scan += 3;
                    return Ok(true);
                }
                self.status = NO;
                self.scan = item.scan;
            }
            6 | 7 => {
                self.scan = item.scan;
                if status == NO {
                    reg_restore(rex, &mut self.stack.backs, &item.saved);
                    self.stack.braces[item.no as usize].count -= 1;
                    if item.state == 7 {
                        self.status = CONT;
                    }
                }
                if self.status == CONT && item.state == 7 {
                    self.scan = next_node(code, self.scan);
                }
            }
            8 => {
                self.scan = item.scan;
                if status == NO {
                    reg_restore(rex, &mut self.stack.backs, &item.saved);
                    self.scan += 3;
                    self.status = CONT;
                }
            }
            9 => {
                let unwanted = if i32::from(item.no) == NOMATCH {
                    MATCHED
                } else {
                    NO
                };
                self.scan = item.scan;
                if status == unwanted {
                    self.status = NO;
                } else {
                    self.status = CONT;
                    if i32::from(item.no) != SUBPAT {
                        reg_restore(rex, &mut self.stack.backs, &item.saved);
                    }
                    self.scan = next_node(code, self.scan);
                }
            }
            10 => {
                let after = reg_save(rex, &self.stack.backs);
                if status == NO {
                    self.scan = item.scan;
                } else if let Some(behind) = self.stack.top_behind() {
                    behind.after = after;
                    behind.behind = super::super::behind_pos_get();
                    super::super::behind_pos_set(item.saved);
                    item.state = 11;
                    reg_restore(rex, &mut self.stack.backs, &item.saved);
                    self.scan = item.scan + 7;
                    return Ok(true);
                }
            }
            11 => return self.look_behind(rex, line, item),
            12 | 13 => return self.repeat_differently(rex, line, item),
            _ => return Err(Need::Damaged(c"E44: Corrupted regexp program")),
        }
        Ok(false)
    }

    /// Tries a look-behind from one character further back, unless it matched up to where it was
    /// needed.
    fn look_behind(
        &mut self,
        rex: &mut Rex<'_>,
        line: &[u8],
        item: &mut RegItem,
    ) -> Result<bool, Need> {
        let target = super::super::behind_pos_get();
        let place = if matches!(self.phase, Phase::Behind) {
            Some(rex.place())
        } else if self.status == MATCHED && reg_save_equal(rex, &target) {
            let Some(behind) = self.stack.top_behind() else {
                return Err(Need::Damaged(c"E44: Corrupted regexp program"));
            };
            super::super::behind_pos_set(behind.behind);
            if i32::from(item.no) == BEHIND {
                let after = behind.after;
                reg_restore(rex, &mut self.stack.backs, &after);
            } else {
                self.status = NO;
                restore_subexpr(rex, behind);
            }
            self.scan = item.scan;
            return Ok(false);
        } else {
            let limit = limit(&self.prog.code, item.scan + 3);
            match place_before(rex, line, item.saved.pos, target.pos, limit) {
                Ok(place) => place,
                Err(need) => {
                    self.phase = Phase::Behind;
                    return Err(need);
                }
            }
        };
        let Some(behind) = self.stack.top_behind() else {
            return Err(Need::Damaged(c"E44: Corrupted regexp program"));
        };
        if let Some(place) = place {
            item.saved.pos = place;
            self.scan = item.scan + 7;
            if self.status == MATCHED {
                self.status = NO;
                restore_subexpr(rex, behind);
            }
            reg_restore(rex, &mut self.stack.backs, &item.saved);
            return Ok(true);
        }
        super::super::behind_pos_set(behind.behind);
        if i32::from(item.no) == NOBEHIND {
            let after = behind.after;
            reg_restore(rex, &mut self.stack.backs, &after);
            self.status = MATCHED;
        } else if self.status == MATCHED {
            self.status = NO;
            restore_subexpr(rex, behind);
        }
        self.scan = item.scan;
        Ok(false)
    }

    /// Lets a repeat match once less, or once more when it takes as few as it can, until what
    /// follows it can match.
    fn repeat_differently(
        &mut self,
        rex: &mut Rex<'_>,
        line: &[u8],
        item: &mut RegItem,
    ) -> Result<bool, Need> {
        let code = &*self.prog.code;
        self.scan = item.scan;
        if self.status == MATCHED {
            return Ok(false);
        }
        let mut moved = matches!(self.phase, Phase::Star { moved: true });
        if matches!(self.phase, Phase::Unwind) && self.status != BREAK {
            let lent = rex.line_number;
            reg_restore(rex, &mut self.stack.backs, &item.saved);
            if rex.line_number != lent {
                self.phase = Phase::Star { moved: false };
                return Err(Need::Line);
            }
        }
        let Some(star) = self.stack.top_star() else {
            return Err(Need::Damaged(c"E44: Corrupted regexp program"));
        };
        loop {
            if self.status == BREAK {
                self.status = NO;
            } else {
                if moved {
                    moved = false;
                } else if item.state == 12 {
                    star.count -= 1;
                    if star.count < star.min {
                        break;
                    }
                    if rex.col <= 0 {
                        if rex.line_number == 0 {
                            break;
                        }
                        rex.line_number -= 1;
                        self.phase = Phase::Star { moved: true };
                        return Err(Need::LineEnd);
                    }
                    rex.col = reovim_base::mbyte::previous_start(line, rex.col as usize) as i32;
                } else {
                    if star.count == star.min {
                        break;
                    }
                    let done = self.answer.take().unwrap_or(0);
                    match regrepeat(rex, line, &code[item.scan + 3..], done, 1) {
                        Ok(0) => break,
                        Ok(_) => star.count += 1,
                        Err(need) => {
                            self.phase = Phase::Star { moved: false };
                            return Err(need);
                        }
                    }
                }
                if got_int() {
                    break;
                }
            }
            let first = i32::from(byte_at(line, rex.col));
            if star.next == 0 || first == star.next || first == star.folded {
                item.saved = reg_save(rex, &self.stack.backs);
                self.scan = next_node(code, item.scan);
                self.status = CONT;
                return Ok(true);
            }
        }
        self.status = NO;
        Ok(false)
    }
}

/// The place one character before `from`, for a look-behind that has to end at `target` and may
/// start `limit` bytes before it at most when that is not 0. In another line only a caller that has
/// no line finds it.
fn place_before(
    rex: &mut Rex<'_>,
    line: &[u8],
    from: Pos,
    target: Pos,
    limit: i64,
) -> Result<Option<Pos>, Need> {
    if !rex.multi {
        if from.col <= 0 {
            return Ok(None);
        }
        let col = reovim_base::mbyte::previous_start(line, from.col as usize) as i32;
        let near = limit <= 0 || i64::from(target.col - col) <= limit;
        return Ok(near.then_some(Pos { col, ..from }));
    }
    // nvim takes the length of the line where the last try ended.
    let end = if from.line < target.line {
        line.len() as i32
    } else {
        target.col
    };
    if limit > 0 && i64::from(end - from.col) >= limit {
        return Ok(None);
    }
    if from.col <= 0 {
        if from.line < target.line || rex.first + from.line <= 1 {
            return Ok(None);
        }
        rex.line_number = from.line - 1;
        return Err(Need::LineEnd);
    }
    if from.line != rex.line_number {
        rex.line_number = from.line;
        rex.col = from.col;
        return Err(Need::CharacterBefore);
    }
    let col = reovim_base::mbyte::previous_start(line, from.col as usize) as i32;
    Ok(Some(Pos { col, ..from }))
}
