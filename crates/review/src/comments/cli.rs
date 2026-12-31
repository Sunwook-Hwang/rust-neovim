//! `rvim --comments`: the comments for a program or a person without the editor. The working folder says which
//! project it is.

use super::{AGENT, Comment, Comments, State, project_of, record, result, see_all};
use crate::{
    context::Context,
    value::{Value, map},
};
use std::{
    fmt::Write as _,
    io::{self, Write as _},
    path::Path,
};

const USAGE: &str = "\
Usage: rvim --comments [list] [--json] [--batch <number>]
       rvim --comments reply <number> <text>

Shows the comments of the user on the code of the project in the working directory,
or adds an answer to one of them.

  --json    As JSON
  --batch   Only the comments that were sent with this number
";

/// Does what the arguments behind `--comments` say and returns the exit status.
pub fn run(args: &[String]) -> i32 {
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(error) => {
            eprintln!("rvim: no working directory: {error}");
            return 1;
        }
    };
    let (status, out, error) = answer(&Context::current(), &cwd, args);
    if let Some(error) = error {
        eprintln!("rvim: {error}");
    }
    // The reader may be gone, as `head` is.
    match io::stdout().write_all(out.as_bytes()) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => 1,
        _ => status,
    }
}

/// The exit status, the output and the message of an error.
fn answer(context: &Context, cwd: &Path, args: &[String]) -> (i32, String, Option<String>) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["-h" | "--help", ..] => return (0, USAGE.to_owned(), None),
        ["reply", id, first, ref more @ ..] => {
            let mut text = first.to_owned();
            for word in more {
                text.push(' ');
                text.push_str(word);
            }
            return match reply(context, cwd, id, &text) {
                Ok(out) => (0, out, None),
                Err(error) => (1, String::new(), Some(error)),
            };
        }
        _ => (),
    }
    let mut options = args.iter().skip(usize::from(args.first() == Some(&"list")));
    let mut is_json = false;
    let mut batch = None;
    while let Some(&option) = options.next() {
        match option {
            "--json" => is_json = true,
            "--batch" if batch.is_none() => {
                batch = options.next().and_then(|number| number.parse().ok());
                if batch.is_none() {
                    let error = "--batch: the number of a batch is missing".to_owned();
                    return (2, String::new(), Some(error));
                }
            }
            _ => {
                let error = format!("--comments: not understood: {option}\n\n{USAGE}");
                return (2, String::new(), Some(error));
            }
        }
    }
    match list(context, cwd, batch, is_json) {
        Ok(out) => (0, out, None),
        Err(error) => (1, String::new(), Some(error)),
    }
}

fn here(cwd: &Path) -> Value {
    let cwd = crate::project::bytes_of(cwd).into_owned();
    map([("path", cwd.clone().into()), ("cwd", cwd.into())])
}

fn list(
    context: &Context,
    cwd: &Path,
    batch: Option<u64>,
    is_json: bool,
) -> Result<String, String> {
    let (project, log, _) = project_of(context, &here(cwd))?;
    let mut comments = Comments::read(&log)?.all;
    if batch.is_some() {
        comments.retain(|comment| comment.batch == batch);
    }
    let found = see_all(context, &project, &mut comments);
    let all = comments.iter().zip(found);
    if is_json {
        let values = all.map(|(comment, found)| comment.value(found)).collect();
        return Ok(result(&project, &log, values).json() + "\n");
    }
    let mut out = String::new();
    for (comment, found) in all {
        if !out.is_empty() {
            out.push('\n');
        }
        show(&mut out, comment, found);
    }
    if out.is_empty() {
        out = format!("no comments in {}\n", project.root.display());
    }
    Ok(printable(&out))
}

fn show(out: &mut String, comment: &Comment, found: Option<bool>) {
    let (first, last) = (comment.lines.start + 1, comment.lines.end);
    let _ = write!(
        out,
        "[c{}] {}",
        comment.id,
        String::from_utf8_lossy(&comment.file)
    );
    if found != Some(false) {
        let _ = write!(out, ":{first}");
        if last > first {
            let _ = write!(out, "-{last}");
        }
    }
    let _ = write!(out, " ({}", comment.state_name());
    if comment.state == State::Answered && comment.is_changed() {
        out.push_str(", code changed");
    }
    out.push_str(match found {
        Some(true) => ")\n",
        Some(false) => ", position lost)\n",
        None => ", file not readable)\n",
    });
    // The code that the user wrote about: at a lost position nothing else says what is meant.
    let code = String::from_utf8_lossy(&comment.first.code);
    code.lines().for_each(|line| {
        let _ = writeln!(out, "> {line}");
    });
    let _ = writeln!(out, "{}", String::from_utf8_lossy(&comment.text).trim_end());
    for reply in &comment.replies {
        let text = String::from_utf8_lossy(&reply.text);
        let by = String::from_utf8_lossy(&reply.by);
        let _ = writeln!(out, "  {by}: {}", text.trim_end().replace('\n', "\n    "));
    }
}

/// Without letters that a terminal would obey.
fn printable(text: &str) -> String {
    text.chars()
        .filter(|&letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
        .collect()
}

fn reply(context: &Context, cwd: &Path, id: &str, text: &str) -> Result<String, String> {
    let number = id.strip_prefix('c').unwrap_or(id).parse();
    let number: u64 = number.map_err(|_| format!("{id} is not the number of a comment"))?;
    if text.trim().is_empty() {
        return Err("the reply is empty".to_owned());
    }
    let (project, log, _) = project_of(context, &here(cwd))?;
    let missing = |_| {
        format!(
            "there is no comment c{number} in {}",
            project.root.display()
        )
    };
    // Before anything is written: a wrong folder must not get a file of its own.
    Comments::read(&log)?.get(number).map_err(missing)?;
    log.update(|records| {
        Comments::of(&records).get(number).map_err(missing)?;
        let fields = [AGENT.to_vec(), text.as_bytes().to_vec()];
        Ok((vec![record("reply", number, fields)], ()))
    })?;
    Ok(format!("c{number}: the reply was added\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{call, testing::Sandbox};

    fn run(sandbox: &Sandbox, args: &[&str]) -> (i32, String, Option<String>) {
        let args: Vec<_> = args.iter().map(ToString::to_string).collect();
        answer(&sandbox.context, &sandbox.path("project/sub"), &args)
    }

    fn project() -> Sandbox {
        let sandbox = Sandbox::new();
        let root = sandbox.git_project();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("a.rs"), "1\n2\nlet x;\n4\n").unwrap();
        let change = map([
            ("op", "new".into()),
            ("first", Value::Int(3)),
            ("last", Value::Int(3)),
            ("code", "let x;\n".into()),
            ("before", "1\n2\n".into()),
            ("after", "4\n".into()),
            ("text", "why\u{1b}[2J?".into()),
        ]);
        let path = path_text(&root.join("a.rs"));
        let args = map([
            ("path", path.as_str().into()),
            ("changes", Value::List(vec![change])),
        ]);
        call(&sandbox.context, "comments.change", &args).unwrap();
        sandbox
    }

    fn path_text(path: &Path) -> String {
        path.to_str().unwrap().to_owned()
    }

    #[test]
    fn it_lists_and_answers_from_a_folder_of_the_project() {
        let sandbox = project();
        let (status, out, error) = run(&sandbox, &[]);
        assert_eq!((status, error), (0, None));
        assert_eq!(out, "[c1] a.rs:3 (draft)\n> let x;\nwhy[2J?\n");
        let said = run(&sandbox, &["reply", "c1", "because", "it\nis"]);
        assert_eq!(said, (0, "c1: the reply was added\n".to_owned(), None));
        let (_, out, _) = run(&sandbox, &["list"]);
        assert!(
            out.ends_with("why[2J?\n  agent: because it\n    is\n"),
            "{out}"
        );
        let (_, out, _) = run(&sandbox, &["--json"]);
        for part in [
            "\"id\":1",
            "\"found\":true",
            "why\\u001b[2J?",
            "\"by\":\"agent\"",
        ] {
            assert!(out.contains(part), "{part} in {out}");
        }
    }

    #[test]
    fn a_lost_position_is_not_shown_as_one() {
        let sandbox = project();
        std::fs::write(sandbox.path("project/a.rs"), "other\n").unwrap();
        let (_, out, _) = run(&sandbox, &[]);
        assert!(
            out.starts_with("[c1] a.rs (draft, position lost)\n> let x;\n"),
            "{out}"
        );
    }

    #[test]
    fn errors_have_a_status_and_write_nothing() {
        let sandbox = project();
        for (args, status) in [
            (&["reply", "c9", "x"][..], 1),
            (&["reply", "cx", "x"], 1),
            (&["reply", "c1", " "], 1),
            (&["reply", "c1"], 2),
            (&["--batch"], 2),
            (&["--batch", "x"], 2),
            (&["resolve", "c1"], 2),
        ] {
            let (got, out, error) = run(&sandbox, args);
            assert_eq!(
                (got, out.as_str(), error.is_some()),
                (status, "", true),
                "{args:?}"
            );
        }
        let elsewhere = sandbox.folder("elsewhere");
        let args = ["reply", "c1", "x"].map(String::from);
        assert_eq!(answer(&sandbox.context, &elsewhere, &args).0, 1);
        let logs = std::fs::read_dir(sandbox.path("state/rvim/comments")).unwrap();
        assert_eq!(logs.count(), 2, "one log and its lock");
    }
}
