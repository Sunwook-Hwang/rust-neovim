//! Patterns that are matched in a text that is not in the editor (`regex_engine/held.rs`), as threads do
//! for a search. The test lives here because this crate has the functions for `\i` and `\p`.
extern crate reovim_expr;
use reovim_state::regex::{
    MultiMatch, Pos, Program,
    held::{HeldLines, NoResult, Searcher, SharedProgram},
};

struct Lines(Vec<&'static str>);

impl HeldLines for Lines {
    fn line(&self, number: i32) -> Option<&[u8]> {
        let index = usize::try_from(number - 1).ok()?;
        self.0.get(index).map(|line| line.as_bytes())
    }

    fn count(&self) -> i32 {
        self.0.len() as i32
    }
}

const MAGIC: i32 = 1;

/// Only the thread of the editor compiles, so one test at a time does.
static COMPILER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `pattern` for the engine with this number, also when threads may not have it.
fn compile(pattern: &str, engine: u8) -> (Program, SharedProgram) {
    let pattern = std::ffi::CString::new(format!("\\%#={engine}{pattern}")).unwrap();
    reovim_base::option_values::MAXMEMPATTERN.set(1000);
    let program = {
        let _alone = COMPILER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Program::compile(&pattern, MAGIC).unwrap()
    };
    let shared = SharedProgram::of(&program);
    (program, shared)
}

fn find(
    shared: &SharedProgram,
    lines: &Lines,
    line: i32,
    col: i32,
) -> Result<(i32, Pos, Pos), NoResult> {
    let mut found = MultiMatch::new(None, 0);
    let touched = Searcher::new(shared, lines, [0, 0x07ff_fffe_87ff_fffe, 0, 0])
        .find(&mut found, line, col)?;
    Ok((touched, found.start[0], found.end[0]))
}

/// Every kind of item that a pattern can have (`:help pattern-overview`). The scan of the program says
/// which of them ask the editor, and so does the match itself.
#[test]
fn the_scan_finds_all_that_asks_the_editor() {
    let asks = [
        r"\%#", r"\%V", r"\%'m", r"\%<'m", r"\%>'m", r"\%3v", r"\%<3v", r"\%>3v",
    ];
    let free = [
        "a",
        "^a",
        "a$",
        r"a\_^",
        r"a\_$",
        ".",
        r"\_.",
        r"\<",
        r"\>",
        r"a\zs",
        r"a\ze",
        r"\%^",
        r"\%$",
        r"\%1l",
        r"\%<9l",
        r"\%>0l",
        r"\%1c",
        r"\%<9c",
        r"\%>0c",
        r"\i",
        r"\I",
        r"\k",
        r"\K",
        r"\f",
        r"\F",
        r"\p",
        r"\P",
        r"\s",
        r"\S",
        r"\d",
        r"\D",
        r"\x",
        r"\X",
        r"\o",
        r"\O",
        r"\w",
        r"\W",
        r"\h",
        r"\H",
        r"\a",
        r"\A",
        r"\l",
        r"\L",
        r"\u",
        r"\U",
        r"\_i",
        r"\_k",
        r"\_f",
        r"\_p",
        r"\_s",
        r"\_d",
        r"\_x",
        r"\_w",
        r"\_[ab]",
        r"\e",
        r"\t",
        r"\r",
        r"\b",
        r"\n",
        "[ab]",
        "[^ab]",
        r"[[:alpha:]]",
        r"[[:keyword:]]",
        r"[[:fname:]]",
        r"\%[ab]",
        r"\%d97",
        r"\%x61",
        r"\%u0061",
        r"\%U00000061",
        r"\%o141",
        r"\%C",
        r"a\Z",
        r"\ca",
        r"\Ca",
        "a*",
        r"a\+",
        r"a\=",
        r"a\{1,2}",
        r"a\{-1,}",
        r"\(ab\)\{1,2}",
        r"\(a\)\@>",
        r"\(a\)\@=",
        r"\(b\)\@!",
        r"\(b\)\@<=",
        r"\(b\)\@<!",
        r"\(b\)\@3<=",
        r"\(b\)\@3<!",
        r"a\|b",
        r"a.\&ab",
        r"\(a\)\1",
        r"\%(a\)",
    ];
    let lines = Lines(vec!["ab1 cd", "second"]);
    for engine in [1, 2] {
        for (atoms, asks) in [(&asks[..], true), (&free[..], false)] {
            for atom in atoms {
                let (program, shared) = compile(atom, engine);
                assert_eq!(program.share().is_none(), asks, "{atom} {engine}");
                let result = find(&shared, &lines, 1, 0);
                assert_eq!(result.is_err(), asks, "{atom} {engine}: {result:?}");
            }
        }
    }
}

#[test]
fn a_match_goes_over_lines_and_ends_with_the_text() {
    let lines = Lines(vec!["one", "two", "", "end"]);
    for engine in [1, 2] {
        let (_, shared) = compile(r"o\n\_.\{-}nd$", engine);
        let place = |line, col| Pos { line, col };
        assert_eq!(
            find(&shared, &lines, 2, 0),
            Ok((3, place(0, 2), place(2, 3)))
        );
        assert_eq!(find(&shared, &lines, 3, 0).unwrap().0, 0);
        assert_eq!(find(&shared, &lines, 2, 9).unwrap().0, 0);
        let (_, last) = compile(r"d\%$", engine);
        assert_eq!(find(&last, &lines, 4, 0).unwrap().0, 1);
        assert_eq!(find(&last, &lines, 1, 0).unwrap().0, 0);
        let (_, behind) = compile(r"\(^\n\)\@<=e", engine);
        assert_eq!(find(&behind, &lines, 4, 0).unwrap().0, 1);
    }
}

#[test]
fn a_searcher_gives_up_after_a_while() {
    let line: &'static str = "a".repeat(9000).leak();
    let lines = Lines(vec![line]);
    for engine in [1, 2] {
        let (_, shared) = compile(r"\(b.*\)\@<=\a", engine);
        assert_eq!(find(&shared, &lines, 1, 0), Err(NoResult::TooLong));
    }
}

/// What the results of a program with state of its own would not be.
#[test]
fn threads_share_a_program() {
    let lines = Lines(vec!["foo(bar) baz", "x 12-34", "abab abab"]);
    for engine in [1, 2] {
        let (_, shared) = compile(r"\(\w\w\)\1\|\(foo\)\@<=(\w\+\|\d\+\ze-", engine);
        let alone: Vec<_> = (1..4).map(|line| find(&shared, &lines, line, 0)).collect();
        assert!(
            alone
                .iter()
                .all(|found| found.is_ok_and(|found| found.0 == 1))
        );
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        for line in 1..4 {
                            assert_eq!(find(&shared, &lines, line, 0), alone[line as usize - 1]);
                        }
                    }
                });
            }
        });
    }
}

/// `worker_pool::map` gives its threads as much stack as this one has.
#[test]
fn a_deep_pattern_fits_in_the_stack_of_a_helper() {
    let lines = Lines(vec!["aaaaaaaaaaaaaaaa"]);
    let deep = [
        format!("{}a{}", r"\%(".repeat(900), r"\)*".repeat(900)),
        r"a\=".repeat(4900),
        r"a\|".repeat(4900) + "b",
    ];
    let deep: Vec<_> = deep.iter().map(|pattern| compile(pattern, 2).1).collect();
    std::thread::scope(|scope| {
        let threads = std::thread::Builder::new().stack_size(8 << 20);
        threads
            .spawn_scoped(scope, || {
                for shared in &deep {
                    let _ = find(shared, &lines, 1, 0);
                }
            })
            .unwrap();
    });
}
