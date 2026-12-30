use super::*;
use crate::{
    call,
    testing::{Sandbox, State, assert_same, state_of},
};
use std::{
    os::unix::fs::{PermissionsExt as _, symlink},
    time::{Duration, SystemTime},
};

struct Project {
    sandbox: Sandbox,
    root: PathBuf,
}

/// Every file and link outside of `.git`: the name, the permissions and the content or target.
type Files = Vec<(String, u32, Vec<u8>)>;

impl Project {
    fn new() -> Self {
        let sandbox = Sandbox::new();
        let root = sandbox.git_project();
        Self { sandbox, root }
    }

    fn plain() -> Self {
        let sandbox = Sandbox::new();
        let root = sandbox.folder("plain");
        Self { sandbox, root }
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn text(&self, name: &str) -> Vec<u8> {
        fs::read(self.root.join(name)).unwrap()
    }

    fn mode(&self, name: &str, mode: u32) {
        fs::set_permissions(self.root.join(name), fs::Permissions::from_mode(mode)).unwrap();
    }

    fn remove(&self, name: &str) {
        fs::remove_file(self.root.join(name)).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        self.sandbox.git(&self.root, args)
    }

    fn status(&self) -> String {
        // Not the index: this would write it.
        self.git(&["--no-optional-locks", "status", "--porcelain", "-uall"])
    }

    fn files(&self) -> Files {
        let mut all = Files::new();
        let mut todo = vec![self.root.clone()];
        while let Some(dir) = todo.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let data = path.symlink_metadata().unwrap();
                let name = path.strip_prefix(&self.root).unwrap().to_str().unwrap();
                if data.is_dir() {
                    if name != ".git" {
                        todo.push(path);
                    }
                    continue;
                }
                let (mode, content) = if data.is_symlink() {
                    (0, bytes_of(&fs::read_link(&path).unwrap()).to_vec())
                } else {
                    let mode = data.permissions().mode() & 0o7777;
                    (mode, fs::read(&path).unwrap())
                };
                all.push((name.to_owned(), mode, content));
            }
        }
        all.sort();
        all
    }

    fn call(&self, op: &str, more: Vec<(&str, Value)>) -> Result<Value, String> {
        let root = self.root.to_str().unwrap();
        let mut args = vec![
            ("path".to_owned(), root.into()),
            ("cwd".to_owned(), root.into()),
        ];
        args.extend(more.into_iter().map(|(key, value)| (key.to_owned(), value)));
        call(&self.sandbox.context, op, &Value::Map(args))
    }

    fn paths(&self, names: &[&str]) -> Value {
        let paths = names
            .iter()
            .map(|name| self.root.join(name).to_str().unwrap().into());
        Value::List(paths.collect())
    }

    fn record(&self) -> u64 {
        let point = self
            .call("restore.record", vec![("label", "test".into())])
            .unwrap();
        point.number("id").unwrap()
    }

    fn restore(&self, id: u64, more: Vec<(&str, Value)>) -> Done {
        let mut args = vec![("id", id.into())];
        args.extend(more);
        let result = self.call("restore.restore", args).unwrap();
        let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
        let skipped = result.items("skipped").iter().map(|skipped| {
            let (file, reason) = (skipped.bytes("file"), skipped.bytes("reason"));
            (text(file.unwrap()), text(reason.unwrap()))
        });
        Done {
            undo: result.number("undo").unwrap(),
            written: result.strings("written").into_iter().map(text).collect(),
            removed: result.strings("removed").into_iter().map(text).collect(),
            skipped: skipped.collect(),
        }
    }

    fn store(&self) -> PathBuf {
        let project = crate::project::Project::find(&self.sandbox.context, &self.root, None);
        project.unwrap().restore()
    }
}

#[derive(Debug)]
struct Done {
    undo: u64,
    written: Vec<String>,
    removed: Vec<String>,
    skipped: Vec<(String, String)>,
}

fn skipped(file: &str, reason: &str) -> Vec<(String, String)> {
    vec![(file.to_owned(), reason.to_owned())]
}

/// A repository in which every kind of file is in every state.
fn project() -> Project {
    let project = Project::new();
    project.git(&["config", "filter.up.clean", "tr a-z A-Z"]);
    project.git(&["config", "filter.up.smudge", "cat"]);
    project.write(
        ".gitattributes",
        "*.auto text=auto\n*.up filter=up\n*.id ident\n*.bin -text\n",
    );
    project.write(".gitignore", "ignored*\n");
    for name in [
        "clean", "changed", "staged", "both", "gone", "dir/a", "dir/b", "run", "ü n\nx",
    ] {
        project.write(name, format!("{name} 1\n"));
    }
    project.write("lf.auto", "a\nb\n");
    project.write("crlf.auto", "a\r\nb\r\n");
    project.write("x.bin", "a\r\n");
    project.write("x.up", "lower\n");
    project.write("x.id", "$Id$\n");
    project.mode("run", 0o755);
    symlink("clean", project.root.join("link")).unwrap();
    project.sandbox.commit_all(&project.root);
    project.write("x.id", "$Id: something else $\n");
    project.git(&["add", "x.id"]);
    project.write("changed", "changed 2\n");
    project.write("staged", "staged 2\n");
    project.write("both", "both 2\n");
    project.git(&["add", "staged", "both"]);
    project.write("both", "both 3\n");
    project.remove("gone");
    project.write("new/file", "new\n");
    project.write(".env", "secret\n");
    project.mode(".env", 0o600);
    project.mode("dir/b", 0o640);
    project.write("ignored", "ignored 1\n");
    symlink("nowhere", project.root.join("broken")).unwrap();
    project
}

/// What an agent can do to it.
fn damage(project: &Project) {
    for name in [
        "clean",
        "changed",
        "both",
        "ü n\nx",
        "lf.auto",
        "crlf.auto",
        "x.bin",
        "x.up",
        "x.id",
    ] {
        project.write(name, "damage\n");
    }
    project.write("gone", "back\n");
    project.remove("dir/a");
    project.write("dir/a/inside", "a folder now\n");
    project.write("added/deep/file", "added\n");
    project.remove("new/file");
    fs::remove_dir(project.root.join("new")).unwrap();
    project.write("new", "a file now\n");
    project.remove("link");
    project.write("link", "a file now\n");
    project.remove("broken");
    symlink("clean", project.root.join("broken")).unwrap();
    project.mode("run", 0o644);
    project.mode(".env", 0o644);
    project.write("ignored", "ignored 2\n");
}

#[test]
fn everything_comes_back_and_the_repository_is_not_touched() {
    let project = project();
    let (files, status) = (project.files(), project.status());
    let repository = state_of(&project.root.join(".git"));
    let id = project.record();
    assert_eq!(project.files(), files);
    damage(&project);
    let damaged = project.files();
    let done = project.restore(id, vec![]);
    assert_eq!(done.skipped, []);
    let recorded = |files: &Files| -> Files {
        let files = files.iter().filter(|(name, ..)| name != "ignored");
        files.cloned().collect()
    };
    assert_eq!(recorded(&project.files()), recorded(&files));
    assert_eq!(project.text("ignored"), b"ignored 2\n");
    assert_eq!(project.status(), status);
    assert!(
        !project.root.join("added").exists(),
        "the folders are gone too"
    );
    assert!(done.removed.contains(&"added/deep/file".to_owned()));
    assert!(done.written.contains(&"run".to_owned()));
    assert!(
        !done.written.contains(&"staged".to_owned()),
        "it was not changed"
    );

    let undone = project.restore(done.undo, vec![]);
    assert_eq!(undone.skipped, []);
    assert_eq!(project.files(), damaged);
    project.restore(undone.undo, vec![]);
    assert_eq!(recorded(&project.files()), recorded(&files));
    assert_same(
        &repository,
        &state_of(&project.root.join(".git")),
        "the repository",
    );
}

#[test]
fn a_change_in_the_second_of_git_add_is_seen() {
    let project = Project::new();
    // Same size, and the time of the index is not later than the one of the file.
    for round in 0..20 {
        project.write("a", format!("{round:03}\n"));
        project.git(&["add", "a"]);
        let text = format!("{:03}\n", round + 500);
        project.write("a", &text);
        let id = project.record();
        project.write("a", "x\n");
        project.restore(id, vec![]);
        assert_eq!(project.text("a"), text.as_bytes());
    }
}

#[test]
fn one_file_comes_back_alone() {
    let project = project();
    let id = project.record();
    damage(&project);
    let done = project.restore(id, vec![("files", project.paths(&["changed"]))]);
    assert_eq!(
        (done.written, done.removed),
        (vec!["changed".to_owned()], vec![])
    );
    let done = project.restore(id, vec![("files", project.paths(&["added/deep/file"]))]);
    assert_eq!(
        (done.written, done.removed),
        (vec![], vec!["added/deep/file".to_owned()])
    );
    assert_eq!(project.text("clean"), b"damage\n");
}

#[test]
fn a_file_with_unsaved_changes_stays() {
    let project = project();
    let id = project.record();
    project.write("clean", "damage\n");
    project.write("changed", "damage\n");
    project.write("added", "added\n");
    let unsaved = project.paths(&["clean", "added", "staged"]);
    let done = project.restore(id, vec![("unsaved", unsaved)]);
    assert_eq!(
        (done.written, done.removed.len()),
        (vec!["changed".to_owned()], 0)
    );
    let names: Vec<_> = done.skipped.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["added", "clean"]);
}

#[test]
fn what_is_not_recorded_is_listed_and_not_touched() {
    let project = Project::new();
    let large = vec![b'x'; LARGEST as usize + 1];
    project.write("small", "1");
    project.write("large", &large);
    project.write("just", &large[1..]);
    project.sandbox.commit_all(&project.root);
    let other = project.sandbox.folder("other");
    project.git(&["init", "-q", other.to_str().unwrap()]);
    fs::write(other.join("x"), "x").unwrap();
    project.sandbox.commit_all(&other);
    let add = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "--quiet",
        "add",
    ];
    project.git(&[&add[..], &[other.to_str().unwrap(), "sub"]].concat());
    fs::create_dir(project.root.join("nested")).unwrap();
    project
        .sandbox
        .git(&project.root.join("nested"), &["init", "-q"]);
    project.write("nested/x", "x");
    let point = project.call("restore.record", vec![]).unwrap();
    let left: Vec<_> = point
        .items("left_out")
        .iter()
        .map(|left| left.bytes("file"))
        .collect();
    assert_eq!(left, [Ok(&b"large"[..]), Ok(b"nested"), Ok(b"sub")]);
    let id = point.number("id").unwrap();
    project.write("large", "2");
    project.write("small", &large);
    project.write("just", "2");
    project.write("sub/x", "y");
    project.write("nested/x", "y");
    let done = project.restore(id, vec![]);
    assert_eq!(done.written, ["just"]);
    let names: Vec<_> = done.skipped.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["large", "nested", "small", "sub"]);
    assert!(project.text("just") == large[1..]);
    assert!(project.text("small") == large, "it would be lost");
}

#[test]
fn what_the_old_rules_ignore_is_not_removed() {
    let project = Project::new();
    project.write(".gitignore", "build\n");
    project.write("a", "1");
    project.write("build/x", "result");
    project.sandbox.commit_all(&project.root);
    let id = project.record();
    project.write(".gitignore", "");
    project.write("b", "new");
    let done = project.restore(id, vec![]);
    assert_eq!(
        (done.written, done.removed),
        (vec![".gitignore".into()], vec!["b".into()])
    );
    assert_eq!(
        done.skipped,
        skipped("build/x", "ignored by Git at that time")
    );
    // And what is ignored now is not written over.
    project.write(".gitignore", "a\n");
    project.git(&["update-index", "--force-remove", "a"]);
    project.write("a", "of nobody");
    let done = project.restore(id, vec![("files", project.paths(&["a"]))]);
    assert_eq!(
        done.skipped,
        skipped("a", "a file that is not recorded is in its place")
    );
    assert_eq!(project.text("a"), b"of nobody");
}

type SetUp = fn(&Project);

const UNUSUAL: [(&str, SetUp); 7] = [
    ("no commit", |project| project.write("a", "1")),
    ("no index", |project| {
        project.sandbox.commit_all(&project.root);
        project.remove(".git/index");
    }),
    ("a conflict", |project| {
        project.sandbox.commit_all(&project.root);
        let entry = project.git(&["ls-files", "-s", "a"]);
        let object = entry.split(' ').nth(1).unwrap();
        let stages = [1, 2, 3].map(|stage| format!("100644 {object} {stage}\ta\n"));
        let none = format!("0 {}\ta\n", "0".repeat(40));
        fs::write(project.root.join(".git/stages"), none + &stages.concat()).unwrap();
        let alias = "alias.set=!git update-index --index-info <.git/stages";
        project.git(&["-c", alias, "set"]);
        assert!(project.status().contains("UU a"), "{}", project.status());
    }),
    ("files that Git is not to look at", |project| {
        project.write("c", "1\n");
        project.sandbox.commit_all(&project.root);
        project.git(&["update-index", "--assume-unchanged", "a"]);
        project.git(&["update-index", "--skip-worktree", "c"]);
        project.write("a", "2\n");
        project.write("c", "2\n");
    }),
    ("a split index", |project| {
        project.sandbox.commit_all(&project.root);
        project.git(&["update-index", "--split-index"]);
        project.write("a", "2\n");
    }),
    ("a sparse index", |project| {
        project.write("in/x", "1");
        project.write("out/deep/x", "1");
        project.sandbox.commit_all(&project.root);
        project.git(&["sparse-checkout", "set", "--cone", "--sparse-index", "in"]);
        assert!(!project.root.join("out").exists());
    }),
    ("automatic line ends", |project| {
        project.git(&["config", "core.autocrlf", "true"]);
        project.write("c", "1\r\n2\r\n");
        project.sandbox.commit_all(&project.root);
    }),
];

/// The repository. Git sets the time of the shared part of a split index whenever it reads it, also for `git status`.
fn unchanged(project: &Project) -> State {
    let mut all = state_of(&project.root.join(".git"));
    for (path, _, time) in &mut all {
        if path.to_str().unwrap().contains("/sharedindex.") {
            *time = SystemTime::UNIX_EPOCH;
        }
    }
    all
}

#[test]
fn unusual_repositories_are_recorded() {
    for (name, set_up) in UNUSUAL {
        let project = Project::new();
        project.write("a", "1\n");
        project.write("b", "1\n");
        set_up(&project);
        let (files, status) = (project.files(), project.status());
        let repository = unchanged(&project);
        let id = project.record();
        for (file, ..) in &files {
            project.write(file, "damage");
        }
        project.write("added", "added");
        let done = project.restore(id, vec![]);
        assert_eq!(done.skipped, [], "{name}");
        assert_eq!(
            (project.files(), project.status()),
            (files, status),
            "{name}"
        );
        assert_same(&repository, &unchanged(&project), name);
    }
}

#[test]
fn a_commit_of_the_agent_does_not_matter() {
    let project = Project::new();
    project.write("a", "1\n");
    project.sandbox.commit_all(&project.root);
    project.write("a", "2\n");
    let id = project.record();
    project.write("a", "3\n");
    project.write("b", "3\n");
    project.sandbox.commit_all(&project.root);
    let head = project.git(&["rev-parse", "HEAD"]);
    let done = project.restore(id, vec![]);
    assert_eq!(
        (done.written, done.removed),
        (vec!["a".into()], vec!["b".into()])
    );
    assert_eq!(project.text("a"), b"2\n");
    assert_eq!(project.git(&["rev-parse", "HEAD"]), head);
}

#[test]
fn without_git_only_the_given_files_are_recorded() {
    let project = Project::plain();
    project.write("a", "1");
    project.write("b", "1");
    project.write("dir/c", "1");
    let files = project.paths(&["a", "dir/c", "not there"]);
    let point = project
        .call("restore.record", vec![("files", files)])
        .unwrap();
    for name in ["a", "b", "not there"] {
        project.write(name, "2");
    }
    project.remove("dir/c");
    let done = project.restore(point.number("id").unwrap(), vec![]);
    assert_eq!(
        (done.written, done.removed.len()),
        (vec!["a".into(), "dir/c".into()], 0)
    );
    assert_eq!(project.text("b"), b"2");
    project.restore(done.undo, vec![]);
    assert_eq!(project.text("a"), b"2");
}

#[test]
fn changes_and_contents_are_told() {
    let project = project();
    let id = project.record();
    let changes = || {
        let result = project
            .call("restore.changes", vec![("id", id.into())])
            .unwrap();
        let text =
            |value: &Value, key| String::from_utf8(value.bytes(key).unwrap().to_vec()).unwrap();
        let changes = result.items("changes").iter();
        changes
            .map(|change| (text(change, "file"), text(change, "status")))
            .collect::<Vec<_>>()
    };
    assert_eq!(changes(), []);
    project.write("clean", "2");
    project.write("added", "2");
    project.remove("changed");
    project.mode("run", 0o600);
    let want = [
        ("added", "added"),
        ("changed", "deleted"),
        ("clean", "modified"),
        ("run", "modified"),
    ];
    assert_eq!(
        changes(),
        want.map(|(file, status)| (file.to_owned(), status.to_owned()))
    );
    let read = |name: &str| {
        let file = project.root.join(name);
        let file = file.to_str().unwrap().into();
        project
            .call("restore.read", vec![("id", id.into()), ("file", file)])
            .unwrap()
    };
    assert_eq!(read("clean").bytes("content"), Ok(&b"clean 1\n"[..]));
    assert_eq!(read("changed").bytes("content"), Ok(&b"changed 2\n"[..]));
    assert_eq!(read("crlf.auto").bytes("content"), Ok(&b"a\r\nb\r\n"[..]));
    assert!(read("link").is_set("link"));
    assert_eq!(read("added").opt_bytes("content"), None);
}

#[test]
fn points_end_after_14_days_and_others_keep_their_objects() {
    let project = Project::new();
    let points = || -> Vec<u64> {
        let list = project.call("restore.list", vec![]).unwrap();
        let points = list.items("points").iter();
        points.map(|point| point.number("id").unwrap()).collect()
    };
    project.write("same", "kept\n");
    project.write("old", "secret\n");
    let old = project.record();
    let dir = project.store();
    let objects = || -> Vec<PathBuf> {
        let files = state_of(&dir).into_iter().map(|(path, ..)| path);
        files
            .filter(|path| path.to_str().unwrap().contains("/objects/"))
            .collect()
    };
    let past = SystemTime::now() - Duration::from_secs(15 * 24 * 60 * 60);
    for path in objects() {
        // Git makes its objects read-only, and the owner may set the time all the same.
        fs::File::open(path).unwrap().set_modified(past).unwrap();
    }
    project.remove("old");
    let new = project.record();
    assert_eq!(points(), [new, old]);
    let aged = old - 15 * 24 * 60 * 60 * 1000;
    fs::rename(
        dir.join(format!("{old}.point")),
        dir.join(format!("{aged}.point")),
    )
    .unwrap();
    fs::write(dir.join("not ours"), "x").unwrap();
    // Another project ends them too.
    let other = project.sandbox.folder("plain");
    let args = map([("path", other.to_str().unwrap().into())]);
    call(&project.sandbox.context, "restore.record", &args).unwrap();
    assert!(!dir.join(format!("{aged}.point")).exists());
    assert_eq!(points(), [new]);
    assert!(dir.join("not ours").exists());
    assert_eq!(objects().len(), 2, "the file \"same\" and the tree");
    project.write("same", "damage\n");
    assert_eq!(project.restore(new, vec![]).written, ["same"]);
    assert_eq!(project.text("same"), b"kept\n");
}

#[test]
fn a_recording_that_fails_is_no_point() {
    let project = Project::new();
    project.write("a", "1\n");
    project.sandbox.commit_all(&project.root);
    project.record();
    let objects = project.store().join("git-sha1/objects");
    let mode = |mode| fs::set_permissions(&objects, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    project.write("new", "content that needs a new folder\n");
    let failed = project.call("restore.record", vec![]);
    mode(0o700);
    let is_told = |error: &String| error.starts_with("git update-index");
    assert!(failed.as_ref().is_err_and(is_told), "{failed:?}");
    let list = project.call("restore.list", vec![]).unwrap();
    assert_eq!(list.items("points").len(), 1);
    let left = fs::read_dir(project.store()).unwrap().flatten();
    let left = left.filter(|entry| entry.file_name().to_str().unwrap().starts_with("tmp-"));
    assert_eq!(left.count(), 0);
}

#[test]
fn an_object_that_the_user_removed_is_missed_alone() {
    let project = Project::new();
    project.write("a", "1\n");
    project.write("b", "1b\n");
    project.git(&["add", "a", "b"]);
    // Later than the files, so that they are not read again.
    let later = SystemTime::now() + Duration::from_secs(10);
    let index = fs::File::open(project.root.join(".git/index")).unwrap();
    index.set_modified(later).unwrap();
    let id = project.record();
    let object = project.git(&["rev-parse", ":a"]);
    let (group, rest) = object.trim().split_at(2);
    project.remove(&format!(".git/objects/{group}/{rest}"));
    // Other sizes: Git may know times in whole seconds only, and the index is "later" than this too.
    project.write("a", "second\n");
    project.write("b", "2\n");
    let done = project.restore(id, vec![]);
    assert_eq!(
        (done.written, done.skipped),
        (vec!["b".into()], skipped("a", files::GONE))
    );
}

#[test]
fn nothing_unknown_is_written_over() {
    let project = Project::new();
    project.write("a", "1");
    project.write("dir/x", "1");
    let outside = project.sandbox.folder("outside");
    fs::write(outside.join("x"), "outside").unwrap();
    symlink(&outside, project.root.join("way")).unwrap();
    let seen = |name: &str| {
        let data = project.root.join(name).symlink_metadata().unwrap();
        (name.as_bytes().to_vec(), Stamp::of(&data))
    };
    let seen = HashMap::from([seen("a"), seen("dir/x")]);
    let entry = Entry {
        kind: Kind::File,
        permissions: 0o644,
        object: Vec::new(),
    };
    let mut work = files::Work::new(&project.root, &seen);
    project.write("a", "changed");
    project.write("other", "unknown");
    for name in ["a", "other", "way/x", "way", "dir"] {
        work.write(name.as_bytes(), &entry, b"new");
        work.remove(name.as_bytes());
        work.set_permissions(name.as_bytes(), 0o600);
    }
    assert_eq!(
        (work.written.len(), work.removed.len(), work.skipped.len()),
        (0, 0, 5)
    );
    assert_eq!(fs::read(outside.join("x")).unwrap(), b"outside");
    work.write(b"dir/x", &entry, b"new");
    assert_eq!(work.written, [b"dir/x"]);
}

#[test]
fn only_the_user_can_look_into_the_store() {
    let project = Project::new();
    project.write("a", "1");
    let id = project.record();
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    let dir = project.store();
    assert_eq!((mode(&dir), mode(dir.parent().unwrap())), (0o700, 0o700));
    assert_eq!(mode(&dir.join(format!("{id}.point"))), 0o600);
}
