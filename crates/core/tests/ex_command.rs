//! `ExCommand`, the typed Ex command of `reovim-features`. The tests live here because the unit test
//! binary of that crate does not link without the crates above it.
use core::ptr;
use reovim_features::ex_command::{ExCommand, Exarg};

fn exarg() -> Exarg {
    Exarg {
        arg: ptr::null_mut(),
        args: ptr::null_mut(),
        arglens: ptr::null_mut(),
        argc: 0,
        nextcmd: ptr::null_mut(),
        cmd: ptr::null_mut(),
        cmdlinep: ptr::null_mut(),
        cmdline_tofree: ptr::null_mut(),
        cmdidx: 0,
        argt: 0,
        skip: 0,
        forceit: 0,
        addr_count: 0,
        line1: 0,
        line2: 0,
        addr_type: 0,
        flags: 0,
        do_ecmd_cmd: ptr::null_mut(),
        do_ecmd_lnum: 0,
        append: 0,
        usefilter: 0,
        amount: 0,
        regname: 0,
        force_bin: 0,
        read_edit: 0,
        mkdir_p: 0,
        force_ff: 0,
        force_enc: 0,
        bad_char: 0,
        useridx: 0,
        errmsg: ptr::null_mut(),
        ea_getline: ptr::null(),
        cookie: ptr::null_mut(),
        cstack: ptr::null_mut(),
    }
}

#[test]
fn text_is_empty_without_an_argument_and_a_line_needs_a_nul() {
    let mut raw = exarg();
    assert!(ExCommand::with_line(&mut raw, &mut b"tabn".to_vec(), 4).is_none());
    assert!(ExCommand::with_line(&mut raw, &mut b"tabn\0".to_vec(), 6).is_none());
    let mut line = *b"tabn\0";
    let command = ExCommand::with_line(&mut raw, &mut line, 4).unwrap();
    assert_eq!((command.cmd(), command.arg()), (&b"tabn"[..], &b""[..]));
}

#[test]
fn splitting_the_argument_ends_it_and_locates_the_next_command() {
    let mut raw = exarg();
    let mut line = *b"isearch 2/pat/|echo\0";
    let mut command = ExCommand::with_line(&mut raw, &mut line, 8).unwrap();
    command.advance_arg(2);
    assert_eq!(command.arg(), b"pat/|echo");
    assert_eq!(command.split_arg_at(3), b"|echo");
    assert_eq!(
        (command.arg(), command.cmd()),
        (&b"pat"[..], &b"isearch 2/pat"[..])
    );
    command.set_next_after_split(Some(1));
    let next = command.nextcmd as usize - command.cmd as usize;
    command.set_next_in_arg(None);
    assert!(command.nextcmd.is_null());
    assert_eq!(line[next..], *b"echo\0");
}

#[test]
#[should_panic(expected = "count <= self.arg().len()")]
fn advancing_past_the_argument_panics() {
    let mut raw = exarg();
    let mut line = *b"a\0b\0";
    ExCommand::with_line(&mut raw, &mut line, 0)
        .unwrap()
        .advance_arg(2);
}

#[test]
fn another_text_stands_in_for_the_argument_and_the_typed_one_comes_back() {
    let mut raw = exarg();
    let mut line = *b"find x.c\0";
    let mut command = ExCommand::with_line(&mut raw, &mut line, 5).unwrap();
    let mut found = *b"src/x.c\0";
    let seen = command.with_arg(&mut found, |command| {
        assert_eq!(command.cmd(), b"find x.c");
        command.arg().to_vec()
    });
    assert_eq!((&seen[..], command.arg()), (&b"src/x.c"[..], &b"x.c"[..]));
}

#[test]
fn a_command_without_its_line_has_nothing_before_it() {
    let mut raw = exarg();
    let mut line = *b"tabn\0";
    let command = ExCommand::with_line(&mut raw, &mut line, 4).unwrap();
    assert_eq!(command.text_before_cmd(), None);
}
