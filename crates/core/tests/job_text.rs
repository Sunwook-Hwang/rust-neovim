//! The `jobstart()` text of `:terminal`. The test lives here because the unit test binary of
//! `reovim-command` does not link without the crates above it.
use reovim_command::command::job_text::{escape, quote_words};

#[test]
fn job_words_are_escaped_and_cut() {
    assert_eq!(escape(br#"a"b\c"#), br#"a\"b\\c"#);
    assert_eq!(quote_words(&[]), b"");
    assert_eq!(
        quote_words(&[b"zsh".to_vec(), b"-l".to_vec()]),
        br#""zsh","-l""#
    );
    let long = vec![b'x'; 600];
    assert_eq!(quote_words(&[long, b"y".to_vec()]).len(), 510);
}
