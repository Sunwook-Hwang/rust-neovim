//! The parts alone, and then all of them against a file, a buffer and a clock that are only values.
use reovim_base::text::FileFormat;
use reovim_storage::live::{
    diff::{Change, changes, common_ends, merge},
    look::{Found, Look, Stamp},
    state::{BufferNow, DOUBT, FileState, Millis, Shown, Step, Ticket},
    text::{Decoded, Encoding, Facts, OwnedText, Reading, Text, decode},
};
use std::sync::Arc;

const PLAIN: Facts = Facts {
    ends_with_newline: true,
    has_bom: false,
    is_empty: false,
};

fn text(lines: &[&str]) -> Text {
    Text::Owned(OwnedText::from_lines(lines, PLAIN))
}

fn reading(format: FileFormat) -> Reading {
    Reading {
        format,
        encoding: Encoding::Utf8,
        is_binary: false,
        detects_format: true,
    }
}

fn decoded(bytes: &[u8], format: FileFormat) -> Option<Text> {
    match decode(bytes.to_vec(), &reading(format), None) {
        Decoded::Lines(lines) => Some(Text::Owned(lines)),
        _ => None,
    }
}

fn lines_of(text: &Text) -> Vec<Vec<u8>> {
    text.lines().map(<[u8]>::to_vec).collect()
}

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end as u64) as usize
    }
}

#[test]
fn bytes_become_the_lines_of_a_buffer() {
    let lines = |bytes: &[u8], format| {
        let text = decoded(bytes, format).unwrap();
        (lines_of(&text), text.facts())
    };
    let owned = |lines: &[&[u8]]| lines.iter().map(|line| line.to_vec()).collect::<Vec<_>>();
    let no_newline = Facts {
        ends_with_newline: false,
        ..PLAIN
    };
    assert_eq!(
        lines(b"a\nb\n", FileFormat::Unix),
        (owned(&[b"a", b"b"]), PLAIN)
    );
    assert_eq!(
        lines(b"a\nb", FileFormat::Unix),
        (owned(&[b"a", b"b"]), no_newline)
    );
    assert_eq!(lines(b"\n", FileFormat::Unix), (owned(&[b""]), PLAIN));
    let empty = Facts {
        is_empty: true,
        ..PLAIN
    };
    assert_eq!(lines(b"", FileFormat::Unix), (owned(&[b""]), empty));
    assert_eq!(lines(b"a\0b\n", FileFormat::Unix).0, owned(&[b"a\nb"]));
    assert_eq!(
        lines(b"a\r\nb\r\n", FileFormat::Dos).0,
        owned(&[b"a", b"b"])
    );
    // Forced to `dos`, nvim takes a line without CR as well.
    assert_eq!(
        lines(b"a\r\nb\nc\r\n", FileFormat::Dos).0,
        owned(&[b"a", b"b", b"c"])
    );
    assert_eq!(
        lines(b"a\r\nb\n", FileFormat::Unix).0,
        owned(&[b"a\r", b"b"])
    );
    let bom = Facts {
        has_bom: true,
        ..PLAIN
    };
    assert_eq!(
        lines(b"\xef\xbb\xbfa\n", FileFormat::Unix),
        (owned(&[b"a"]), bom)
    );
}

#[test]
fn what_is_not_read_as_before() {
    let kind = |bytes: &[u8], reading: &Reading, before: Option<&Text>| match decode(
        bytes.to_vec(),
        reading,
        before,
    ) {
        Decoded::Lines(_) => "lines",
        Decoded::Cut => "cut",
        Decoded::Reader => "reader",
        Decoded::OtherFormat => "other",
        Decoded::Whole => "whole",
    };
    let (unix, dos) = (reading(FileFormat::Unix), reading(FileFormat::Dos));
    assert_eq!(kind("가".as_bytes(), &unix, None), "lines");
    assert_eq!(kind(&"가".as_bytes()[..2], &unix, None), "cut");
    assert_eq!(kind(b"\xb0\xa1\n", &unix, None), "other");
    let raw = Text::Owned(OwnedText::from_lines([b"\xb0\xa1"], PLAIN));
    assert_eq!(kind(b"\xb0\xa2\n", &unix, Some(&raw)), "lines");
    assert_eq!(kind(b"a\r\nb\r\n", &unix, Some(&text(&["a"]))), "other");
    assert_eq!(kind(b"a\r\nb\r\n", &unix, Some(&text(&["a\r"]))), "lines");
    assert_eq!(kind(b"a\nb\n", &dos, None), "other");
    assert_eq!(kind(b"a\r\n\x1a", &dos, None), "reader");
    assert_eq!(kind(b"a\r", &reading(FileFormat::Mac), None), "reader");
    let with = |encoding| Reading {
        encoding,
        ..unix.clone()
    };
    assert_eq!(kind(b"a\0b\0", &with(Encoding::Wide), None), "reader");
    assert_eq!(kind(b"ab\n", &with(Encoding::Wide), None), "other");
    assert_eq!(kind(b"ab\n", &with(Encoding::Other), None), "reader");
    assert_eq!(kind(b"\xb0\xa1\n", &with(Encoding::Other), None), "reader");
    assert_eq!(
        kind("가\n".as_bytes(), &with(Encoding::Other), None),
        "other"
    );
    let binary = Reading {
        is_binary: true,
        ..unix.clone()
    };
    assert_eq!(kind(b"a\n", &binary, None), "whole");
}

/// The lines of `old` with `changes` done to them, from the last one to the first as the editor does it.
fn applied(old: &Text, new: &Text, changes: &[Change]) -> Vec<Vec<u8>> {
    let mut lines = lines_of(old);
    for change in changes.iter().rev() {
        let (gone, come) = (change.old.len(), change.new.len());
        assert!(gone == come || gone == 0 || come == 0, "{change:?}");
        lines.splice(
            change.old.clone(),
            change.new.clone().map(|at| new.line(at).to_vec()),
        );
    }
    lines
}

fn some_text(random: &mut Random, longest: usize) -> Vec<String> {
    let count = 1 + random.below(longest);
    (0..count)
        .map(|_| match random.below(4) {
            0 => String::new(),
            1 => "}".into(),
            _ => format!("line {}", random.below(longest)),
        })
        .collect()
}

fn edited(random: &mut Random, lines: &mut Vec<String>) {
    let at = random.below(lines.len() + 1);
    match random.below(4) {
        0 if at < lines.len() => lines[at] = format!("edited {}", random.below(1000)),
        1 => {
            let end = (at + random.below(6)).min(lines.len());
            lines.drain(at..end);
        }
        2 if at < lines.len() => lines[at].push_str("한글"),
        _ => {
            let new: Vec<_> = (0..=random.below(5))
                .map(|_| format!("new {}", random.below(1000)))
                .collect();
            lines.splice(at..at, new);
        }
    }
    // A buffer always has a line.
    if lines.is_empty() {
        lines.push(String::new());
    }
}

fn of_strings(lines: &[String]) -> Text {
    Text::Owned(OwnedText::from_lines(lines, PLAIN))
}

#[test]
fn changes_make_the_new_text_of_the_old_one() {
    let mut random = Random(0x51_2026);
    for round in 0..3000 {
        let mut lines = some_text(&mut random, if round % 10 == 0 { 300 } else { 12 });
        let old = of_strings(&lines);
        if round % 7 == 0 {
            lines = some_text(&mut random, 20);
        }
        for _ in 0..random.below(5) {
            edited(&mut random, &mut lines);
        }
        let new = of_strings(&lines);
        let changes = changes(&old, &new).expect("a diff");
        assert_eq!(
            applied(&old, &new, &changes),
            lines_of(&new),
            "round {round}"
        );
    }
}

#[test]
fn an_edited_line_is_found_among_added_ones() {
    let old = text(&["a", "let x = compute(1);", "z"]);
    let new = text(&["a", "// why", "// how", "let x = compute(2);", "z"]);
    let pair = |old: usize, new: usize| Change {
        old: old..old + 1,
        new: new..new + 1,
    };
    let added = Change {
        old: 1..1,
        new: 1..3,
    };
    assert_eq!(changes(&old, &new).unwrap(), [added, pair(1, 3)]);
    assert_eq!(changes(&old, &old).unwrap(), []);
}

#[test]
fn common_ends_keep_characters_whole() {
    assert_eq!(common_ends(b"abcd", b"abXd"), (2, 1));
    assert_eq!(common_ends(b"aa", b"aaa"), (2, 0));
    // 가 is ea b0 80 and 각 is ea b0 81; 갰 ends like 가 does not.
    assert_eq!(common_ends("x가y".as_bytes(), "x각y".as_bytes()), (1, 1));
    assert_eq!(common_ends("한".as_bytes(), "한글".as_bytes()), (3, 0));
    assert_eq!(
        common_ends("\u{ac00}".as_bytes(), "\u{b000}".as_bytes()),
        (0, 0)
    );
}

#[test]
fn a_merge_takes_both_sides_and_marks_what_both_changed() {
    let base = text(&["1", "2", "3", "4", "5", "6"]);
    let merged = |mine: &[&str], file: &[&str]| {
        let merged = merge(&base, &text(mine), &text(file)).unwrap();
        let lines: Vec<_> = merged.text.lines().map(String::from_utf8_lossy).collect();
        (lines.join(" "), merged.conflicts)
    };
    let same = ["1", "2", "3", "4", "5", "6"];
    assert_eq!(
        merged(&["1", "me", "3", "4", "5", "6"], &same).0,
        "1 me 3 4 5 6"
    );
    assert_eq!(
        merged(
            &["1", "me", "3", "4", "5", "6"],
            &["1", "2", "3", "4", "ai", "ai", "6"]
        ),
        ("1 me 3 4 ai ai 6".into(), 0)
    );
    assert_eq!(
        merged(
            &["1", "me", "3", "4", "5", "6"],
            &["1", "ai", "3", "4", "5"]
        ),
        (
            "1 <<<<<<< buffer me ======= ai >>>>>>> file 3 4 5".into(),
            1
        )
    );
    // The same change on both sides is no conflict.
    let both = ["1", "x", "3", "4", "5", "6"];
    assert_eq!(merged(&both, &both), ("1 x 3 4 5 6".into(), 0));
    // Without lines on one side.
    assert_eq!(merged(&["1", "4", "5", "6"], &same), ("1 4 5 6".into(), 0));
    assert_eq!(
        merged(
            &["0", "1", "2", "3", "4", "5", "6"],
            &["1", "2", "3", "4", "5", "6", "7"]
        ),
        ("0 1 2 3 4 5 6 7".into(), 0)
    );
}

#[test]
fn a_merge_of_random_edits_has_every_line_of_both_sides() {
    let mut random = Random(77);
    for _ in 0..1000 {
        let base = some_text(&mut random, 30);
        let (mut mine, mut file) = (base.clone(), base.clone());
        edited(&mut random, &mut mine);
        edited(&mut random, &mut file);
        let texts = [&base, &mine, &file].map(|lines| of_strings(lines));
        let merged = merge(&texts[0], &texts[1], &texts[2]).unwrap();
        let has = |line: &String| merged.text.lines().any(|it| it == line.as_bytes());
        for line in mine.iter().chain(&file) {
            assert!(base.contains(line) || has(line), "{line} is lost");
        }
        if mine == base {
            assert!(merged.conflicts == 0 && merged.text.is_same(&texts[2]));
        }
        if file == base {
            assert!(merged.conflicts == 0 && merged.text.is_same(&texts[1]));
        }
    }
}

/// An editor with one buffer and one file.
struct World {
    now: Millis,
    file: Option<(Vec<String>, u64)>,
    /// Each write is another version of the file.
    writes: u64,
    buffer: Vec<String>,
    tick: u64,
    is_modified: bool,
    base: Arc<Text>,
    state: FileState,
    look: Option<(Ticket, u64, Look, Millis)>,
    due: Option<Millis>,
    /// The text that the user made last, which nothing but the user may change.
    own: Option<Vec<String>>,
    applied: usize,
    conflicts: usize,
}

fn size_of(lines: &[String]) -> u64 {
    lines.iter().map(|line| line.len() as u64 + 1).sum()
}

impl World {
    fn new(lines: Vec<String>) -> Self {
        Self {
            now: 0,
            state: FileState::new(Some(size_of(&lines))),
            base: Arc::new(of_strings(&lines)),
            file: Some((lines.clone(), 0)),
            writes: 0,
            buffer: lines,
            tick: 0,
            is_modified: false,
            look: None,
            due: None,
            own: None,
            applied: 0,
            conflicts: 0,
        }
    }

    fn write(&mut self, lines: Option<Vec<String>>) {
        self.writes += 1;
        self.file = lines.map(|lines| (lines, self.writes));
        if self.state.touched() {
            self.due = Some(self.now);
        }
    }

    fn stamp(&self, lines: &[String], version: u64) -> Stamp {
        Stamp {
            seconds: version.cast_signed(),
            nanos: 0,
            size: size_of(lines),
            mode: 0,
            inode: 0,
        }
    }

    fn begin_look(&mut self, random: &mut Random) {
        let ticket = self.state.begin();
        let look = match &self.file {
            None => Look {
                found: Found::Missing,
                file: None,
                changes: None,
            },
            Some((lines, version)) => Look::of_lines(
                self.stamp(lines, *version),
                of_strings(lines),
                Some(&self.base),
                &of_strings(&self.buffer),
            ),
        };
        let ends = self.now + random.below(30) as Millis;
        self.look = Some((ticket, self.tick, look, ends));
    }

    fn in_step(&mut self) {
        self.base = Arc::new(of_strings(&self.buffer));
        self.state.moved(Some(size_of(&self.buffer)));
        self.is_modified = false;
        self.own = None;
    }

    fn end_look(&mut self) {
        let (ticket, tick, look, _) = self.look.take().unwrap();
        let again = self.state.end();
        let buffer = BufferNow {
            is_modified: self.is_modified,
            is_as_compared: tick == self.tick,
        };
        let step = self.state.looked(ticket, look.found, buffer, self.now);
        self.due = again.then_some(self.now);
        match step {
            Step::Nothing | Step::TakeStamp(_) => {}
            Step::LookIn(ms) => self.due = Some(self.now + ms),
            Step::Agree(_) => self.in_step(),
            Step::Apply(_) => {
                assert!(!self.is_modified, "own edits are overwritten");
                let file = look.file.unwrap();
                let lines = applied(&of_strings(&self.buffer), &file, &look.changes.unwrap());
                self.buffer = (lines.into_iter())
                    .map(|line| String::from_utf8(line).unwrap())
                    .collect();
                self.tick += 1;
                self.applied += 1;
                self.in_step();
            }
            Step::Show { .. } => self.conflicts += 1,
            Step::Read(_) | Step::Reload { .. } => unreachable!(),
        }
    }

    fn pass(&mut self, random: &mut Random, until: Millis) {
        loop {
            let ends = self.look.as_ref().map(|look| look.3);
            let next = ends.into_iter().chain(self.due).min();
            let Some(next) = next.filter(|&next| next <= until) else {
                self.now = until;
                return;
            };
            self.now = self.now.max(next);
            if ends == Some(next) {
                self.end_look();
            } else {
                self.due = None;
                if self.state.touched() {
                    self.begin_look(random);
                }
            }
        }
    }

    fn check(&self, what: &str) {
        if let Some(own) = &self.own {
            assert_eq!(&self.buffer, own, "{what}: the text of the user");
        }
        match &self.file {
            None => assert_eq!(self.state.shown(), Shown::Gone, "{what}: gone"),
            Some((lines, _)) if *lines == self.buffer => {
                assert_eq!(self.state.shown(), Shown::Nothing, "{what}: in step");
            }
            Some((lines, _)) => {
                // Own edits, and the file is as it was: that is no conflict.
                let is_base = self.base.is_same(&of_strings(lines));
                assert!(self.is_modified, "{what}: another text without a word");
                let shown = if is_base {
                    Shown::Nothing
                } else {
                    Shown::Conflict
                };
                assert_eq!(self.state.shown(), shown, "{what}");
            }
        }
    }
}

#[test]
fn a_change_from_outside_never_costs_an_own_edit() {
    let (mut applied, mut conflicts) = (0, 0);
    for seed in 1..=400 {
        let mut random = Random(seed * 0x9e37_79b9);
        let random = &mut random;
        let mut world = World::new(some_text(random, 30));
        for round in 0..30 {
            for _ in 0..=random.below(5) {
                let mut lines = match &world.file {
                    Some((lines, _)) => lines.clone(),
                    None => some_text(random, 30),
                };
                match random.below(10) {
                    // The agent: a new file, one written in pieces, a removed one, only another time.
                    0..=2 => {
                        edited(random, &mut lines);
                        world.write(Some(lines));
                    }
                    3 | 4 => {
                        edited(random, &mut lines);
                        for end in [0, lines.len() / 2, lines.len()] {
                            world.write(Some(lines[..end].to_vec()));
                            let pause = world.now + random.below(DOUBT as usize - 100) as Millis;
                            world.pass(random, pause);
                        }
                    }
                    5 => {
                        world.write(None);
                        if random.below(3) > 0 {
                            let pause = world.now + random.below(200) as Millis;
                            world.pass(random, pause);
                            world.write(Some(lines));
                        }
                    }
                    6 => world.write(world.file.as_ref().map(|(lines, _)| lines.clone())),
                    // The user: an edit, a write.
                    7 | 8 => {
                        edited(random, &mut world.buffer);
                        world.tick += 1;
                        world.is_modified = true;
                        world.own = Some(world.buffer.clone());
                        world.due.get_or_insert(world.now);
                    }
                    _ => {
                        world.write(Some(world.buffer.clone()));
                        world.in_step();
                    }
                }
                let pause = world.now + random.below(120) as Millis;
                world.pass(random, pause);
            }
            let settled = world.now + 1000;
            world.pass(random, settled);
            world.check(&format!("seed {seed}, round {round}"));
        }
        if world.applied == 0 || world.conflicts == 0 {
            println!(
                "seed {seed}: {} applied, {} conflicts, {} edits, {} writes",
                world.applied, world.conflicts, world.tick, world.writes
            );
        }
        applied += world.applied;
        conflicts += world.conflicts;
    }
    println!("{applied} changes applied, {conflicts} conflicts shown");
    assert!(applied > 2000 && conflicts > 1000);
}

#[test]
fn a_file_that_is_written_in_pieces_is_taken_when_it_is_whole() {
    let mut random = Random(5);
    let lines: Vec<_> = (0..1000).map(|n| format!("line {n}")).collect();
    let mut world = World::new(lines.clone());
    let mut new = lines.clone();
    new.insert(500, "new".into());
    for end in [0, 300, 700] {
        world.write(Some(new[..end].to_vec()));
        for _ in 0..2 {
            assert!(world.buffer == lines, "{end} lines are written");
            let pause = world.now + 100;
            world.pass(&mut random, pause);
        }
    }
    world.write(Some(new.clone()));
    let pause = world.now + 200;
    world.pass(&mut random, pause);
    assert!(world.buffer == new && world.applied == 1);
}

#[test]
fn a_file_that_gets_shorter_all_the_time_is_shown_once_a_second() {
    let mut random = Random(6);
    let mut lines: Vec<_> = (0..1000).map(|n| format!("line {n}")).collect();
    let mut world = World::new(lines.clone());
    for turn in 1..=50 {
        lines.truncate(1000 - turn);
        world.write(Some(lines.clone()));
        let pause = world.now + 100;
        world.pass(&mut random, pause);
        assert!(
            world.buffer.len() <= 1000 - turn + 11,
            "{} lines after {turn} changes",
            world.buffer.len()
        );
    }
    assert!((4..=6).contains(&world.applied));
}

#[test]
fn a_file_that_the_system_cannot_read_now_is_looked_at_again() {
    let mut state = FileState::new(Some(10));
    let buffer = BufferNow {
        is_modified: false,
        is_as_compared: true,
    };
    let mut look = |found| {
        let ticket = state.begin();
        state.end();
        state.looked(ticket, found, buffer, 0)
    };
    assert_eq!(look(Found::Failed), Step::LookIn(500));
    assert_eq!(look(Found::Unreadable), Step::Nothing);
}

#[test]
fn the_log_says_where_texts_part_and_not_what_they_say() {
    let one = text(&["same", "secret=1"]);
    assert_eq!(one.difference(&text(&["same", "secret=1"])), None);
    let told = one.difference(&text(&["same", "secret=22"])).unwrap();
    assert_eq!(
        told,
        "line 2 of 2 and 2, from byte 7 on, 8 and 9 bytes long"
    );
    let told = one.difference(&text(&["same"])).unwrap();
    assert!(told.starts_with("line 2 of 2 and 1, from byte 0 on"));
    let empty = decoded(b"", FileFormat::Unix).unwrap();
    assert!(empty.difference(&text(&[""])).unwrap().contains("is_empty"));
}
