//! Where the clipboard is that the user looks at.

/// What the terminal does with clipboard text, as far as its name tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terminal {
    /// The most bytes of text it takes. Every one of them drops a longer text without a word.
    pub limit: Option<usize>,
    /// It never tells what is in its clipboard.
    pub silent: bool,
    /// This machine may have the clipboard of the user, but nothing here can tell.
    pub maybe_here: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The clipboard of this machine.
    System,
    /// The one of the machine where the terminal is, which only the terminal reaches.
    Terminal(Terminal),
}

/// herdr 0.9.5 (`MAX_CLIPBOARD_BYTES` of `ghostty-vt`), in bytes of text.
const HERDR: usize = 192 * 1024;
/// tmux 3.6 (`INPUT_BUF_DEFAULT_SIZE`): the whole sequence, whose text is base64.
const TMUX: usize = (1024 * 1024 - 64) / 4 * 3;
/// Ghostty 1.4 (`MAX_ALLOCATING_BUF`), as tmux.
const GHOSTTY: usize = (8 * 1024 * 1024 - 64) / 4 * 3;

/// A terminal without a known limit takes this much: no known one takes less.
pub const UNKNOWN_IS_SURE_OF: usize = HERDR;

/// The route for a process with the environment `var`, on a machine that has a clipboard if `here`.
pub fn route(var: impl Fn(&str) -> Option<String>) -> Route {
    decide(var, crate::there_is_one())
}

fn decide(var: impl Fn(&str) -> Option<String>, here: bool) -> Route {
    let set = |name| var(name).is_some_and(|value| !value.is_empty());
    let term = var("TERM").unwrap_or_default();
    let ssh = ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
        .into_iter()
        .any(set);
    // Its server can be older than the connection that looks at it, and then says nothing about it.
    let herdr = var("HERDR_ENV").is_some_and(|value| value == "1");
    if here && !ssh && !herdr {
        return Route::System;
    }
    let tmux = set("TMUX") || term.starts_with("tmux") || term.starts_with("screen");
    let ghostty =
        term == "xterm-ghostty" || var("TERM_PROGRAM").is_some_and(|name| name == "ghostty");
    // They can be inside each other: the smallest one counts.
    let limits = [(herdr, HERDR), (tmux, TMUX), (ghostty, GHOSTTY)];
    Route::Terminal(Terminal {
        limit: limits
            .iter()
            .filter(|(is, _)| *is)
            .map(|&(_, limit)| limit)
            .min(),
        silent: herdr,
        maybe_here: here && !ssh,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(names: &[(&str, &str)], here: bool) -> Route {
        decide(
            |name| {
                names
                    .iter()
                    .find(|(known, _)| *known == name)
                    .map(|(_, value)| (*value).to_owned())
            },
            here,
        )
    }

    fn terminal(route: Route) -> Terminal {
        match route {
            Route::Terminal(terminal) => terminal,
            Route::System => panic!("not the terminal"),
        }
    }

    #[test]
    fn a_local_editor_uses_the_clipboard_of_the_machine() {
        assert_eq!(with(&[("TERM", "xterm-ghostty")], true), Route::System);
        // tmux too: nobody looks at it from elsewhere, as far as it knows.
        assert_eq!(with(&[("TMUX", "/tmp/tmux,1,0")], true), Route::System);
        assert_eq!(with(&[("SSH_TTY", "")], true), Route::System);
    }

    #[test]
    fn a_remote_editor_and_one_without_a_clipboard_use_the_terminal() {
        for name in ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"] {
            let terminal = terminal(with(&[(name, "x"), ("TERM", "xterm-ghostty")], true));
            assert_eq!(terminal.limit, Some(GHOSTTY));
            assert!(!terminal.silent && !terminal.maybe_here);
        }
        let unknown = terminal(with(&[("TERM", "xterm-256color")], false));
        assert_eq!((unknown.limit, unknown.maybe_here), (None, false));
    }

    #[test]
    fn the_smallest_limit_on_the_way_counts() {
        let tmux = terminal(with(&[("SSH_TTY", "x"), ("TERM", "tmux-256color")], true));
        assert_eq!(tmux.limit, Some(TMUX));
        let both = [
            ("HERDR_ENV", "1"),
            ("TMUX", "x"),
            ("TERM_PROGRAM", "ghostty"),
        ];
        let herdr = terminal(with(&both, true));
        assert_eq!(herdr.limit, Some(HERDR));
        assert!(herdr.silent && herdr.maybe_here);
    }
}
