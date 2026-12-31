use super::*;
use crate::{
    call,
    testing::{Sandbox, state_of},
};

struct Project {
    sandbox: Sandbox,
    root: PathBuf,
}

const TEXT: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";

impl Project {
    /// A repository with the committed files `a.txt` and `b.txt`.
    fn new() -> Self {
        let sandbox = Sandbox::new();
        let root = sandbox.git_project();
        let project = Self { sandbox, root };
        project.write("a.txt", TEXT);
        project.write("b.txt", "other\n");
        project.sandbox.commit_all(&project.root);
        project
    }

    fn write(&self, name: &str, text: &str) {
        fs::create_dir_all(self.root.join(name).parent().unwrap()).unwrap();
        fs::write(self.root.join(name), text).unwrap();
    }

    fn call(&self, op: &str, name: &str, more: Vec<(&str, Value)>) -> Result<Value, String> {
        let path = self.root.join(name);
        let mut args = vec![("path".to_owned(), path.to_str().unwrap().into())];
        args.extend(more.into_iter().map(|(key, value)| (key.to_owned(), value)));
        call(&self.sandbox.context, op, &Value::Map(args))
    }

    fn change(&self, name: &str, changes: Vec<Value>) -> Result<Value, String> {
        self.call(
            "comments.change",
            name,
            vec![("changes", Value::List(changes))],
        )
    }

    /// A comment on the line `line` of the file on the disk, counted from 1.
    fn comment(&self, name: &str, line: usize, text: &str) -> u64 {
        let content = fs::read(self.root.join(name)).unwrap();
        let anchor = Text::new(&content).anchor(&(line - 1..line));
        let new = map([
            ("op", "new".into()),
            ("first", (line as u64).into()),
            ("last", (line as u64).into()),
            ("code", anchor.code.into()),
            ("before", anchor.before.into()),
            ("after", anchor.after.into()),
            ("text", text.into()),
        ]);
        let result = self.change(name, vec![new]).unwrap();
        result.items("comments")[0].number("id").unwrap()
    }

    fn simple(&self, op: &str, id: u64, more: Vec<(&str, &str)>) -> Result<Value, String> {
        let mut change = vec![("op".to_owned(), op.into()), ("id".to_owned(), id.into())];
        let more = more.into_iter();
        change.extend(more.map(|(key, value)| (key.to_owned(), value.into())));
        self.change("", vec![Value::Map(change)])
    }

    /// The file, line and state of the only comment, as `comments.locate` finds them.
    fn located(&self, save: bool) -> (String, Option<u64>, String) {
        let result = self.call("comments.locate", "", vec![("save", save.into())]);
        let result = result.unwrap();
        let [comment] = result.items("comments") else {
            panic!("not one comment: {result:?}");
        };
        let text = |key| String::from_utf8(comment.bytes(key).unwrap().to_vec()).unwrap();
        let line = comment
            .is_set("found")
            .then(|| comment.number("first").unwrap());
        (text("file"), line, text("state"))
    }

    fn at(&self) -> (String, Option<u64>) {
        let (file, line, _) = self.located(false);
        (file, line)
    }
}

fn place(file: &str, line: u64) -> (String, Option<u64>) {
    (file.to_owned(), Some(line))
}

fn lost(file: &str) -> (String, Option<u64>) {
    (file.to_owned(), None)
}

#[test]
fn a_comment_goes_from_a_draft_to_resolved() {
    let project = Project::new();
    let id = project.comment("a.txt", 4, "why?");
    let state = || project.located(false).2;
    assert_eq!((id, state().as_str()), (1, "draft"));
    project
        .simple("text", id, vec![("text", "why not?")])
        .unwrap();
    let sent = project.simple("sent", id, vec![("session", "s1")]).unwrap();
    assert_eq!(sent.number("batch"), Ok(1));
    let comment = &sent.items("comments")[0];
    assert_eq!(comment.bytes("text"), Ok(&b"why not?"[..]));
    assert_eq!(comment.bytes("session"), Ok(&b"s1"[..]));
    assert_eq!(state(), "sent");
    assert!(project.simple("text", id, vec![("text", "late")]).is_err());
    project.write("a.txt", &TEXT.replace("four", "4\n4b"));
    assert_eq!(
        project.located(false),
        ("a.txt".into(), Some(4), "changed".into())
    );
    project.write("a.txt", TEXT);
    assert_eq!(state(), "sent");
    project
        .simple("reply", id, vec![("text", "well?")])
        .unwrap();
    assert_eq!(state(), "sent", "the user does not answer");
    let answer = vec![("text", "so"), ("by", "agent")];
    project.simple("reply", id, answer.clone()).unwrap();
    assert_eq!(state(), "answered");
    project.simple("resolved", id, vec![]).unwrap();
    project.simple("reply", id, answer).unwrap();
    assert_eq!(state(), "resolved", "only the user opens it again");
    assert!(project.simple("sent", id, vec![("session", "s1")]).is_err());
    project.simple("reopened", id, vec![]).unwrap();
    assert_eq!(state(), "answered");
    let again = project.simple("sent", id, vec![("session", "s2")]).unwrap();
    assert_eq!((again.number("batch"), state().as_str()), (Ok(2), "sent"));
    project.simple("deleted", id, vec![]).unwrap();
    assert!(project.simple("deleted", id, vec![]).is_err());
    assert_eq!(
        project.comment("a.txt", 1, "next"),
        2,
        "a number is not used again"
    );
}

#[test]
fn all_changes_are_written_or_none() {
    let project = Project::new();
    let id = project.comment("a.txt", 4, "x");
    let op = |op: &str, id: u64| map([("op", op.into()), ("id", id.into()), ("text", "y".into())]);
    assert!(
        project
            .change("", vec![op("text", id), op("text", 99)])
            .is_err()
    );
    assert!(
        project
            .change("", vec![op("text", id), op("nonsense", id)])
            .is_err()
    );
    let list = project.call("comments.list", "", vec![]).unwrap();
    assert_eq!(list.items("comments")[0].bytes("text"), Ok(&b"x"[..]));
}

#[test]
fn a_comment_follows_its_line_in_a_file_that_is_not_open() {
    let project = Project::new();
    project.comment("a.txt", 4, "x");
    assert_eq!(project.at(), place("a.txt", 4));
    project.write("a.txt", &format!("new\nnew\n{TEXT}"));
    assert_eq!(project.at(), place("a.txt", 6));
    project.write("a.txt", "four\none\ntwo\nthree\nfive\nsix\nseven\n");
    assert_eq!(project.at(), place("a.txt", 1), "it was moved");
    project.write("a.txt", "one\ntwo\nthree\nfive\nsix\nseven\n");
    assert_eq!(project.at(), lost("a.txt"), "it was deleted");
    project.write("a.txt", &format!("{TEXT}x\nfour\n"));
    assert_eq!(project.at(), place("a.txt", 4), "the lines around decide");
    project.write("a.txt", &format!("{TEXT}{TEXT}"));
    assert_eq!(project.at(), lost("a.txt"), "both are equal");
}

#[test]
fn a_saved_place_is_the_start_of_the_next_search() {
    let project = Project::new();
    let id = project.comment("a.txt", 4, "x");
    project.simple("sent", id, vec![("session", "s")]).unwrap();
    project.write("a.txt", "one\ntwo\nthree\nFOUR\nfive\nsix\nseven\n");
    assert_eq!(project.located(true).1, Some(4));
    // Without the first place nothing of the first text is left.
    project.write("a.txt", "x\ny\nFOUR\nz\n");
    assert_eq!(
        project.located(false),
        ("a.txt".into(), Some(3), "changed".into())
    );
    let log = |project: &Project| {
        let list = project.call("comments.list", "", vec![]).unwrap();
        fs::read(path_of(list.bytes("log").unwrap()).unwrap())
            .unwrap()
            .len()
    };
    let size = log(&project);
    project.located(false);
    assert_eq!(log(&project), size, "only `save` writes");
    project.located(true);
    let saved = log(&project);
    assert!(saved > size);
    project.located(true);
    assert_eq!(log(&project), saved, "nothing moved");
}

#[test]
fn a_file_that_was_renamed_is_found() {
    let project = Project::new();
    project.comment("a.txt", 4, "x");
    let rename = |from: &str, to: &str| {
        fs::create_dir_all(project.root.join(to).parent().unwrap()).unwrap();
        fs::rename(project.root.join(from), project.root.join(to)).unwrap();
    };
    rename("a.txt", "dir/c d.txt");
    assert_eq!(project.at(), place("dir/c d.txt", 4), "not staged");
    project.write("dir/c d.txt", &format!("new\n{TEXT}"));
    assert_eq!(project.at(), place("dir/c d.txt", 5), "and changed");
    project.sandbox.git(&project.root, &["add", "-A"]);
    assert_eq!(project.at(), place("dir/c d.txt", 5), "staged");
    project.sandbox.commit_all(&project.root);
    assert_eq!(project.at(), place("dir/c d.txt", 5), "committed");
    rename("dir/c d.txt", "e.txt");
    project.sandbox.commit_all(&project.root);
    assert_eq!(project.at(), place("e.txt", 5), "twice");
    rename("e.txt", "f.txt");
    assert_eq!(project.at(), place("f.txt", 5), "and not committed");
    fs::remove_file(project.root.join("f.txt")).unwrap();
    assert_eq!(project.at(), lost("a.txt"), "removed in the end");
    project.sandbox.commit_all(&project.root);
    assert_eq!(project.at(), lost("a.txt"));
}

#[test]
fn a_file_with_two_new_names_is_lost() {
    let project = Project::new();
    project.comment("a.txt", 4, "x");
    fs::copy(project.root.join("a.txt"), project.root.join("c.txt")).unwrap();
    fs::rename(project.root.join("a.txt"), project.root.join("d.txt")).unwrap();
    assert_eq!(project.at(), lost("a.txt"));
}

#[test]
fn looking_for_a_new_name_does_not_touch_the_repository() {
    let project = Project::new();
    project.comment("a.txt", 4, "x");
    fs::rename(project.root.join("a.txt"), project.root.join("c.txt")).unwrap();
    project.write("untracked.txt", "u\n");
    let before = state_of(&project.root);
    assert_eq!(project.located(true).0, "c.txt");
    assert!(before == state_of(&project.root));
    let left = fs::read_dir(project.sandbox.path("state/rvim/comments")).unwrap();
    assert_eq!(left.count(), 2, "one log and its lock");
}

#[test]
fn a_buffer_decides_over_the_file() {
    let project = Project::new();
    project.comment("a.txt", 4, "x");
    project.comment("b.txt", 1, "y");
    let lines = ("lines", Value::from("new\none\ntwo\nthree\nfour\n"));
    let found = project.call("comments.find", "a.txt", vec![lines]).unwrap();
    let [comment] = found.items("comments") else {
        panic!("{found:?}");
    };
    assert_eq!(
        (comment.number("first"), comment.is_set("found")),
        (Ok(5), true)
    );
    let open = Value::List(vec![project.root.join("a.txt").to_str().unwrap().into()]);
    let rest = project
        .call("comments.locate", "", vec![("open", open)])
        .unwrap();
    assert_eq!(rest.items("comments").len(), 1);
    assert_eq!(rest.items("comments")[0].bytes("file"), Ok(&b"b.txt"[..]));
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_not_lost() {
    let project = Project::new();
    project.comment("a.txt", 4, "x");
    fs::remove_file(project.root.join("a.txt")).unwrap();
    fs::create_dir(project.root.join("a.txt")).unwrap();
    let result = project.call("comments.locate", "", vec![]).unwrap();
    assert_eq!(result.items("comments")[0].get("found"), None);
}
