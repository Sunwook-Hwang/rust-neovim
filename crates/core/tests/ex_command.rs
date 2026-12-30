//! `ExCommand`, the typed Ex command of `reovim-features`. The tests live here because the unit test
//! binary of that crate does not link without the crates above it.
use reovim_features::ex_command::{ExCommand, Exarg};

fn exarg() -> Exarg {
    Exarg::new()
}

#[test]
fn text_is_empty_without_an_argument_and_a_line_needs_a_nul() {
    let mut raw = exarg();
    assert!(ExCommand::with_line(&mut raw, b"tabn".to_vec(), 4).is_none());
    assert!(ExCommand::with_line(&mut raw, b"tabn\0".to_vec(), 6).is_none());
    let line = b"tabn\0".to_vec();
    let command = ExCommand::with_line(&mut raw, line, 4).unwrap();
    assert_eq!((command.cmd(), command.arg()), (&b"tabn"[..], &b""[..]));
}

#[test]
fn splitting_the_argument_ends_it_and_locates_the_next_command() {
    let mut raw = exarg();
    let line = b"isearch 2/pat/|echo\0".to_vec();
    let mut command = ExCommand::with_line(&mut raw, line, 8).unwrap();
    command.advance_arg(2);
    assert_eq!(command.arg(), b"pat/|echo");
    assert_eq!(command.split_arg_at(3), b"|echo");
    assert_eq!(
        (command.arg(), command.cmd()),
        (&b"pat"[..], &b"isearch 2/pat"[..])
    );
    command.set_next_after_split(Some(1));
    assert_eq!(command.next_text(), Some(c"echo"));
    command.set_next_in_arg(None);
    assert!(!command.has_next());
}

#[test]
#[should_panic(expected = "count <= self.arg().len()")]
fn advancing_past_the_argument_panics() {
    let mut raw = exarg();
    let line = b"a\0b\0".to_vec();
    ExCommand::with_line(&mut raw, line, 0)
        .unwrap()
        .advance_arg(2);
}

#[test]
fn another_text_stands_in_for_the_argument_and_the_typed_one_comes_back() {
    let mut raw = exarg();
    let line = b"find x.c\0".to_vec();
    let mut command = ExCommand::with_line(&mut raw, line, 5).unwrap();
    let seen = command.with_arg(b"src/x.c", |command| {
        assert_eq!(command.cmd(), b"find x.c");
        command.arg().to_vec()
    });
    assert_eq!((&seen[..], command.arg()), (&b"src/x.c"[..], &b"x.c"[..]));
}

#[test]
fn a_command_without_its_line_has_nothing_before_it() {
    let mut raw = exarg();
    let line = b"tabn\0".to_vec();
    let command = ExCommand::with_line(&mut raw, line, 4).unwrap();
    assert_eq!(command.text_before_cmd(), None);
}

#[test]
fn a_next_command_in_borrowed_text_ends_with_that_text() {
    let mut raw = exarg();
    let line = b"edit x\0".to_vec();
    let mut command = ExCommand::with_line(&mut raw, line, 5).unwrap();
    command.with_arg(b"y|echo", |command| {
        command.set_next_in_arg(Some(2));
        assert_eq!(command.take_next_line().as_deref(), Some(&b"echo"[..]));
        command.set_next_in_arg(Some(2));
    });
    assert!(!command.has_next());
    assert_eq!(command.arg(), b"x");
}

#[test]
fn lines_are_taken_from_the_text_after_the_command_until_it_ends() {
    let mut raw = exarg();
    let line = b"append\0first\n\nlast\0".to_vec();
    let mut command = ExCommand::with_line(&mut raw, line, 6).unwrap();
    assert_eq!(command.take_next_line(), None);
    command.set_next_after_split(Some(0));
    let taken: Vec<_> = std::iter::from_fn(|| command.take_next_line()).collect();
    assert_eq!(taken, [b"first".to_vec(), Vec::new(), b"last".to_vec()]);
}

#[test]
fn the_argument_returns_to_its_start_and_the_name_can_change() {
    let mut raw = exarg();
    let line = b"next a b\0".to_vec();
    let mut command = ExCommand::with_line(&mut raw, line, 5).unwrap();
    let rest = command.restoring_arg(|command| {
        command.advance_arg(2);
        command.arg().to_vec()
    });
    command.set_cmd_byte(b's');
    assert_eq!((&rest[..], command.arg()), (&b"b"[..], &b"a b"[..]));
    assert_eq!(command.cmd(), b"sext a b");
}

#[test]
#[should_panic(expected = "byte 0 is past the text")]
fn a_missing_command_name_cannot_change() {
    let mut raw = exarg();
    ExCommand::with_line(&mut raw, vec![0], 0)
        .unwrap()
        .set_cmd_byte(b's');
}

#[test]
fn a_replaced_part_of_the_argument_moves_what_is_behind_it() {
    let mut raw = exarg();
    let mut command = ExCommand::with_line(&mut raw, b"edit % x|echo\0".to_vec(), 5).unwrap();
    command.end_arg_before_next(3);
    command.replace_in_arg(0, 1, b"long/name");
    assert_eq!(command.arg(), b"long/name x");
    assert_eq!(command.cmd(), b"edit long/name x");
    assert_eq!(command.next_text(), Some(c"echo"));
    command.replace_in_arg(0, 9, b"");
    assert_eq!(
        (command.arg(), command.next_text()),
        (&b" x"[..], Some(c"echo"))
    );
}

#[test]
fn the_words_of_an_argument_follow_a_replacement() {
    let mut raw = exarg();
    let words = vec![5..6, 7..8];
    raw.set_line_of_words(b"edit % x\0".to_vec(), 0, 5, Some(words));
    let mut command = ExCommand::new(&mut raw, None, None);
    command.replace_in_arg(0, 1, b"ab");
    // Like in Neovim the word that holds the change keeps its length.
    let words: Vec<_> = command.words().unwrap().map(<[u8]>::to_vec).collect();
    assert_eq!(words, [b"a".to_vec(), b"x".to_vec()]);
    command.replace_line(b"make x");
    assert_eq!(
        (command.arg(), command.line()),
        (&b"make x"[..], &b"make x"[..])
    );
    assert!(!command.has_words());
}

#[test]
fn a_backslash_before_a_separator_is_taken_out_of_the_line() {
    let mut raw = exarg();
    let mut command = ExCommand::with_line(&mut raw, b"x a\\|b\0".to_vec(), 2).unwrap();
    assert!(!command.drop_backslash_before(1));
    assert!(command.drop_backslash_before(2));
    assert_eq!((command.arg(), command.cmd()), (&b"a|b"[..], &b"x a|b"[..]));
}

#[test]
fn a_text_that_stands_in_for_the_command_is_told_from_a_typed_one() {
    let mut raw = exarg();
    let mut command = ExCommand::with_line(&mut raw, b"+\0".to_vec(), 1).unwrap();
    assert!(!command.is_at_constant(0));
    command.set_cmd_constant(c"+");
    assert_eq!(command.cmd(), b"+");
    command.advance_cmd(1, None);
    assert!(command.is_at_constant(1));
}

#[test]
fn the_end_of_the_next_command_stays_known_through_every_edit() {
    let line = |edit: &dyn Fn(&mut ExCommand<'_>)| {
        let mut raw = exarg();
        let text = b"edit a\\|b % |echo|x\0".to_vec();
        let mut command = ExCommand::with_line(&mut raw, text, 5).unwrap();
        edit(&mut command);
        let (text, next, end) = raw.take_line();
        let (next, end) = (next.unwrap(), end.unwrap());
        assert_eq!((text[end], text[next..end].contains(&0)), (0, false));
        text[next..end].to_vec()
    };
    let cut = |command: &mut ExCommand<'_>, at| command.end_arg_before_next(at);
    assert_eq!(line(&|command| cut(command, 7)), b"echo|x");
    assert_eq!(
        line(&|command| {
            assert!(command.drop_backslash_before(2));
            cut(command, 6);
            command.trim_arg_end();
            assert_eq!(command.arg(), b"a|b %");
            command.replace_in_arg(4, 1, b"name");
            assert_eq!(command.arg(), b"a|b name");
            command.set_cmd_constant(c"+");
        }),
        b"echo|x"
    );
    assert_eq!(
        line(&|command| {
            command.drop_arg_byte(1);
            command.edit_arg(|text| {
                text[2] = 0;
                ((), 3)
            });
            assert_eq!(command.arg(), b" % |echo|x");
            cut(command, 3);
        }),
        b"echo|x"
    );
}
