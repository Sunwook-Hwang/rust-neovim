//! Restore points: the files of a project as they were at a moment, and the way back.
//!
//! Git keeps them, but not in the repository of the user. In the state folder is a Git folder of its own with its own
//! objects, and a copy of the user's index is the start of a temporary one, so that files that did not change since
//! `git add` are not read. Their content stays in the objects of the user's repository; everything else is written to
//! the own ones. The user's index, objects, branches and commits are only read.
//!
//! Content is recorded as it is in the files, not as Git would commit it: no line ends are changed and no filter runs.

mod files;
mod point;

use crate::{
    context::{Context, now},
    git::{Git, records},
    project::{Project, bytes_of, failed, lock, path_of, private_folder},
    value::{Value, map},
};
use files::{Entry, Kind, Stamp};
use point::Point;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

/// How long to wait for another process that records or restores this project. No editor waits: this is a thread.
const PATIENCE: Duration = Duration::from_secs(60);
/// A larger file is not recorded.
const LARGEST: u64 = 10 << 20;
/// How long a point is kept, in seconds.
const KEPT: u64 = 14 * 24 * 60 * 60;

const TOO_LARGE: &str = "larger than 10 MiB, not recorded";
const OTHER_REPOSITORY: &str = "a repository of its own, not recorded";

/// What is known about a file name: why it was left out.
type LeftOut = BTreeMap<Vec<u8>, String>;
type Entries = BTreeMap<Vec<u8>, Entry>;
/// The files of a project. A tracked one has its entry in the index, "100644 <object> 0", and whether Git is not to
/// look at the file.
type Listed = BTreeMap<Vec<u8>, Option<(Vec<u8>, bool)>>;
/// The entry and the name of a tracked file.
type Tracked<'n> = (&'n [u8], &'n [u8]);

/// The points of one project. Nobody else writes them while this exists.
struct Store {
    project: Project,
    dir: PathBuf,
    /// Git for the repository of the user, or for nothing if there is none.
    users: Git,
    /// The objects of the user's repository.
    objects: Option<PathBuf>,
    index: Option<PathBuf>,
    /// The Git folder of the points.
    own: PathBuf,
    hash_length: usize,
    _lock: fs::File,
}

/// What a moment looks like, and the files as they were found.
struct Moment {
    point: Point,
    seen: HashMap<Vec<u8>, Stamp>,
}

impl Store {
    fn open(context: &Context, args: &Value) -> Result<Self, String> {
        let path = path_of(args.bytes("path")?)?.into_owned();
        let cwd = args.opt_bytes("cwd").map(path_of).transpose()?;
        let project = Project::find(context, &path, cwd.as_deref())?;
        let dir = project.restore();
        private_folder(&dir)?;
        let lock = lock(&dir.join("lock"), PATIENCE)?;
        let users = Git::new(context, &project.root)?;
        let mut format = "sha1".to_owned();
        let (mut objects, mut index) = (None, None);
        if project.is_git {
            let ask = [
                "rev-parse",
                "--path-format=absolute",
                "--show-object-format",
            ];
            let ask = [&ask[..], &["--git-path", "objects", "--git-path", "index"]].concat();
            let answer = users.run(&ask, b"")?;
            let mut lines = answer.split(|&byte| byte == b'\n');
            let mut next = || lines.next().unwrap_or_default();
            format = String::from_utf8_lossy(next()).into_owned();
            objects = Some(path_of(next())?.into_owned());
            index = Some(path_of(next())?.into_owned());
        }
        let own = dir.join(format!("git-{format}"));
        let store = Self {
            project,
            dir,
            users,
            objects,
            index,
            own,
            hash_length: if format == "sha256" { 64 } else { 40 },
            _lock: lock,
        };
        store.prepare(&format)?;
        Ok(store)
    }

    /// Makes the Git folder of the points if there is none. Its settings are above those of the user, and its
    /// attributes above those of the project.
    fn prepare(&self, format: &str) -> Result<(), String> {
        let attributes = self.own.join("info/attributes");
        if attributes.exists() {
            return Ok(());
        }
        let format = format!("--object-format={format}");
        let init = ["init", "-q", "--bare", "--template=", &format].map(OsStr::new);
        self.users
            .run(&[&init[..], &[self.own.as_os_str()]].concat(), b"")?;
        for (key, value) in [
            ("core.bare", "false"),
            ("core.autocrlf", "false"),
            ("core.splitIndex", "false"),
            ("core.untrackedCache", "false"),
            ("core.looseCompression", "1"),
            // No program of the user runs with the settings of this folder.
            ("core.hooksPath", "/dev/null"),
        ] {
            self.git()?.run(&["config", key, value], b"")?;
        }
        private_folder(&self.own.join("info"))?;
        // Last: this file says that all was done.
        let none = "* !text !eol !crlf !ident !filter !working-tree-encoding\n";
        fs::write(&attributes, none).map_err(|error| failed("cannot write", &attributes, &error))
    }

    /// Git for the points. It does not see the objects of the user: it would change the time of those that it writes
    /// again.
    fn git(&self) -> Result<Git, String> {
        Ok(self
            .users
            .clone()
            .with("GIT_DIR", &self.own)
            .with("GIT_WORK_TREE", &self.project.root))
    }

    /// The same for reading, with the objects of the user.
    fn reader(&self) -> Result<Git, String> {
        let git = self.git()?;
        Ok(match &self.objects {
            Some(objects) => git.with(
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                crate::git::quoted(objects)?,
            ),
            None => git,
        })
    }

    /// The files of the project that Git knows or would add, with the entry of the index and whether that entry
    /// says that the file is not to be looked at.
    fn listed(&self) -> Result<Listed, String> {
        let mut all = BTreeMap::new();
        let others = ["ls-files", "-z", "--others", "--exclude-standard"];
        for name in records(&self.users.run(&others, b"")?) {
            all.insert(name.to_vec(), None);
        }
        // A sparse index has whole folders that are not on the disk. Without `--sparse`, which an old Git does not know,
        // Git would write their trees again into the repository.
        let tracked = ["ls-files", "-z", "-s", "-v", "--sparse"];
        let tracked = self
            .users
            .run(&tracked, b"")
            .or_else(|_| self.users.run(&tracked[..4], b""))?;
        // "H 100644 <object> 0\t<name>"
        for line in records(&tracked) {
            let Some(tab) = line.iter().position(|&byte| byte == b'\t') else {
                continue;
            };
            let (entry, name) = (&line[..tab], &line[tab + 1..]);
            if let [tag, b' ', entry @ ..] = entry
                && !entry.starts_with(b"040000")
            {
                all.insert(name.to_vec(), Some((entry.to_vec(), *tag != b'H')));
            }
        }
        Ok(all)
    }

    /// Records the files as they are. Without Git these are `files`.
    fn moment(&self, files: &[Vec<u8>]) -> Result<Moment, String> {
        let listed = if self.project.is_git {
            self.listed()?
        } else {
            files.iter().map(|file| (file.clone(), None)).collect()
        };
        let mut moment = Moment {
            point: Point {
                time: now(),
                is_git: self.project.is_git,
                ..Point::default()
            },
            seen: HashMap::new(),
        };
        // What the index must not hold, what it holds and must read again, and what it gets from the files.
        let (mut out, mut again, mut names) = (Vec::new(), Vec::new(), Vec::new());
        for (name, entry) in &listed {
            let path = self.project.root.join(path_of(name)?);
            let is_repository = name.ends_with(b"/")
                || entry
                    .as_ref()
                    .is_some_and(|(entry, _)| entry.starts_with(b"160000"));
            let data = path.symlink_metadata().ok();
            // It is gone, or a folder took its place, whose files have names of their own.
            let is_gone = data.as_ref().is_none_or(|data| data.is_dir());
            let reason = match &data {
                _ if is_repository => Some(OTHER_REPOSITORY),
                Some(data) if !is_gone => files::not_recorded(data),
                _ => None,
            };
            if let Some(reason) = reason {
                let name = name.strip_suffix(b"/").unwrap_or(name);
                moment.point.left_out.insert(name.to_vec(), reason.into());
                out.push(name);
            } else if is_gone {
                out.push(name);
            } else if let Some(data) = data {
                moment.seen.insert(name.clone(), Stamp::of(&data));
                let mode = files::permissions(&data);
                if !data.is_symlink() && !matches!(mode, 0o644 | 0o755) {
                    moment.point.modes.insert(name.clone(), mode);
                }
                names.push(name.as_slice());
                if let Some((entry, true)) = entry {
                    again.push((entry.as_slice(), name.as_slice()));
                }
            }
        }
        if self.project.is_git {
            let tracked: Vec<Tracked> = names
                .iter()
                .filter_map(|&name| Some((listed[name].as_ref()?.0.as_slice(), name)))
                .collect();
            again.extend(self.converted(&tracked)?);
            let head = self
                .users
                .run(&["rev-parse", "--verify", "-q", "HEAD"], b"");
            moment.point.head = head.unwrap_or_default().trim_ascii_end().to_vec();
        }
        // An entry that is set anew has no time of a file, so the file is read again.
        let mut entries = Vec::new();
        for name in out {
            entries.extend(format!("0 {}\t", "0".repeat(self.hash_length)).bytes());
            entries.extend(name);
            entries.push(0);
        }
        for (entry, name) in again {
            // Without the stage: a conflict ends here, and the file is what counts.
            let entry = entry.rsplitn(2, |&byte| byte == b' ').last();
            entries.extend(entry.unwrap_or_default());
            entries.push(b'\t');
            entries.extend(name);
            entries.push(0);
        }
        let names = names.iter().flat_map(|name| [*name, b"\0"]);
        let names = names.collect::<Vec<_>>().concat();
        // The user's index can be of a kind that only their repository can read, such as a split one.
        let tree = match &self.index {
            Some(index) => self
                .tree(Some(index), &entries, &names)
                .or_else(|_| self.tree(None, b"", &names)),
            None => self.tree(None, b"", &names),
        };
        moment.point.tree = tree?;
        Ok(moment)
    }

    /// Writes the files `names` and gives the name of their tree. `seed` is the index to start from.
    fn tree(&self, seed: Option<&Path>, entries: &[u8], names: &[u8]) -> Result<Vec<u8>, String> {
        let scratch = Scratch::new(&self.dir)?;
        let index = scratch.0.join("index");
        if let Some(seed) = seed {
            files::copy_with_time(seed, &index)?;
        }
        let git = self.git()?.with("GIT_INDEX_FILE", &index);
        if !entries.is_empty() {
            git.run(&["update-index", "-z", "--index-info"], entries)?;
        }
        let update = [
            "update-index",
            "-z",
            "--add",
            "--remove",
            "--replace",
            "--stdin",
        ];
        git.run(&update, names)?;
        // The objects of the user are missing here, which is right.
        let tree = git.run(&["write-tree", "--missing-ok"], b"")?;
        let tree = String::from_utf8_lossy(tree.trim_ascii_end()).into_owned();
        // Trees are taken from the index if it knows them. A point that cannot be read would be none.
        self.reader()?.run(&["ls-tree", "-r", "-z", &tree], b"")?;
        Ok(tree.into_bytes())
    }

    /// Which of the tracked files Git would not commit as they are. For these the index holds something else than
    /// the file. Conversions of line ends count only for a file that has a CR LF.
    fn converted<'n>(&self, tracked: &[Tracked<'n>]) -> Result<Vec<Tracked<'n>>, String> {
        let autocrlf = self.users.run(&["config", "--get", "core.autocrlf"], b"");
        let autocrlf = autocrlf.unwrap_or_default();
        let is_automatic = !matches!(
            autocrlf.trim_ascii(),
            b"" | b"false" | b"no" | b"off" | b"0"
        );
        let names = tracked.iter().flat_map(|(_, name)| [*name, b"\0"]);
        let names = names.collect::<Vec<_>>().concat();
        let ask = [
            "check-attr",
            "-z",
            "--stdin",
            "filter",
            "ident",
            "working-tree-encoding",
        ];
        let ask = [&ask[..], &["text", "crlf", "eol"]].concat();
        let answer = self.users.run(&ask, &names)?;
        let mut values = answer.split(|&byte| byte == 0).skip(2).step_by(3);
        let mut found = Vec::new();
        for &(entry, name) in tracked {
            let mut next = || {
                let value = values.next().unwrap_or_default();
                (
                    !matches!(value, b"unspecified" | b"unset"),
                    value == b"unspecified",
                )
            };
            let [filter, ident, encoding, text, crlf, eol] = [(); 6].map(|()| next());
            let is_text = text.0 || crlf.0 || eol.0 || (is_automatic && text.1 && crlf.1);
            let is_other = filter.0 || ident.0 || encoding.0;
            if is_other || (is_text && self.has_crlf(name)?) {
                found.push((entry, name));
            }
        }
        Ok(found)
    }

    fn has_crlf(&self, name: &[u8]) -> Result<bool, String> {
        let path = self.project.root.join(path_of(name)?);
        // A link has no lines. A file that cannot be read now is read again by Git, which then says so.
        if path
            .symlink_metadata()
            .map_or(true, |data| data.is_symlink())
        {
            return Ok(false);
        }
        Ok(fs::read(path).map_or(true, |text| text.windows(2).any(|two| two == b"\r\n")))
    }

    /// The files of a point.
    fn entries(&self, point: &Point) -> Result<Entries, String> {
        let tree = String::from_utf8_lossy(&point.tree).into_owned();
        let output = self.reader()?.run(&["ls-tree", "-r", "-z", &tree], b"")?;
        let mut entries = Entries::new();
        for line in records(&output) {
            // "100644 blob <object>\t<name>"
            let mut parts = line.splitn(2, |&byte| byte == b'\t');
            let (Some(entry), Some(name)) = (parts.next(), parts.next()) else {
                continue;
            };
            let mut entry = entry.split(|&byte| byte == b' ');
            let (Some(mode), Some(object)) = (entry.next(), entry.nth(1)) else {
                continue;
            };
            let (kind, permissions) = match mode {
                b"120000" => (Kind::Link, 0),
                b"100755" => (Kind::File, 0o755),
                _ => (Kind::File, 0o644),
            };
            let permissions = point.modes.get(name).copied().unwrap_or(permissions);
            let entry = Entry {
                kind,
                permissions,
                object: object.to_vec(),
            };
            entries.insert(name.to_vec(), entry);
        }
        Ok(entries)
    }

    /// The sizes of objects; those that are gone have none.
    fn sizes(&self, objects: &[&[u8]]) -> Result<Vec<Option<u64>>, String> {
        let mut input = objects.join(&b'\n');
        input.push(b'\n');
        let ask = ["cat-file", "--batch-check=%(objectsize)"];
        let output = self.reader()?.run(&ask, &input)?;
        let lines = output.split(|&byte| byte == b'\n').take(objects.len());
        Ok(lines
            .map(|line| str::from_utf8(line).ok()?.parse().ok())
            .collect())
    }

    /// The content of objects that are there.
    fn contents(&self, objects: &[&[u8]]) -> Result<Vec<Vec<u8>>, String> {
        let mut input = objects.join(&b'\n');
        input.push(b'\n');
        let output = self
            .reader()?
            .run(&["cat-file", "--batch=%(objectsize)"], &input)?;
        let mut rest = output.as_slice();
        let mut contents = Vec::new();
        for _ in objects {
            let content = rest.iter().position(|&byte| byte == b'\n').and_then(|end| {
                let size: usize = str::from_utf8(&rest[..end]).ok()?.parse().ok()?;
                let content = rest.get(end + 1..end + 1 + size)?;
                rest = rest.get(end + size + 2..)?;
                Some(content.to_vec())
            });
            contents.push(content.ok_or("git cat-file: an object is missing")?);
        }
        Ok(contents)
    }

    /// The recorded files that differ between two points: the name, before, after.
    fn differences<'e>(
        from: &'e Entries,
        to: &'e Entries,
    ) -> Vec<(&'e [u8], Option<&'e Entry>, Option<&'e Entry>)> {
        let names: BTreeSet<&Vec<u8>> = from.keys().chain(to.keys()).collect();
        names
            .into_iter()
            .map(|name| (name.as_slice(), from.get(name), to.get(name)))
            .filter(|(_, from, to)| from != to)
            .collect()
    }
}

/// A folder of the store that is gone when this value is. What a killed process left is removed with the next one:
/// the lock says that nobody uses it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(dir: &Path) -> Result<Self, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        files::remove_scratch(dir);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("tmp-{}-{number}", std::process::id()));
        private_folder(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn left_out(all: &LeftOut) -> Value {
    let all = all.iter().map(|(file, reason)| {
        map([
            ("file", file.as_slice().into()),
            ("reason", reason.as_str().into()),
        ])
    });
    Value::List(all.collect())
}

fn number(id: u64) -> Value {
    Value::Int(id as i64)
}

fn described(point: &Point) -> Value {
    let some = |text: &[u8]| (!text.is_empty()).then(|| text.to_vec());
    map([
        ("id", number(point.id)),
        ("time", point.time.into()),
        ("label", some(&point.label).into()),
        ("undoes", point.undoes.map_or(Value::Nil, number)),
        ("head", some(&point.head).into()),
        ("left_out", left_out(&point.left_out)),
    ])
}

/// The name of a file from the root of the project on. It is given like that too, or as an absolute path.
fn name_of(store: &Store, file: &[u8]) -> Result<Vec<u8>, String> {
    let path = store.project.root.join(path_of(file)?);
    store.project.relative(&path)
}

/// The names in the list `key`. Files of other projects are left out.
fn names(store: &Store, args: &Value, key: &str) -> Vec<Vec<u8>> {
    let all = args.strings(key).into_iter();
    all.filter_map(|name| name_of(store, name).ok()).collect()
}

/// Records the project now.
pub(crate) fn record(context: &Context, args: &Value) -> Result<Value, String> {
    let store = Store::open(context, args)?;
    let _ = point::expire(context, &store.dir);
    let mut point = store.moment(&names(&store, args, "files"))?.point;
    point.label = args.opt_bytes("label").unwrap_or_default().to_vec();
    point.save(&store.dir)?;
    Ok(described(&point))
}

/// The points of the project, the newest first.
pub(crate) fn list(context: &Context, args: &Value) -> Result<Value, String> {
    let store = Store::open(context, args)?;
    let _ = point::expire(context, &store.dir);
    let points = point::ids(&store.dir).into_iter().rev();
    // One that cannot be read is no point: there is nothing to go back to.
    let points = points.filter_map(|id| Point::load(&store.dir, id).ok());
    let points = points.map(|point| described(&point)).collect();
    Ok(map([
        ("root", bytes_of(&store.project.root)[..].into()),
        ("points", Value::List(points)),
    ]))
}

/// The files that are not as they were at a point.
pub(crate) fn changes(context: &Context, args: &Value) -> Result<Value, String> {
    let store = Store::open(context, args)?;
    let point = Point::load(&store.dir, args.number("id")?)?;
    let then = store.entries(&point)?;
    let mut files = names(&store, args, "files");
    files.extend(then.keys().cloned());
    let moment = store.moment(&files)?;
    let now = store.entries(&moment.point)?;
    let left =
        |name: &[u8]| point.left_out.contains_key(name) || moment.point.left_out.contains_key(name);
    let changes = Store::differences(&then, &now)
        .into_iter()
        .filter(|(name, then, _)| !left(name) && (point.is_git || then.is_some()))
        .map(|(name, then, now)| {
            let status = match (then, now) {
                (None, _) => "added",
                (_, None) => "deleted",
                _ => "modified",
            };
            map([("file", name.into()), ("status", status.into())])
        });
    let mut all = point.left_out.clone();
    all.extend(moment.point.left_out.clone());
    Ok(map([
        ("root", bytes_of(&store.project.root)[..].into()),
        ("changes", Value::List(changes.collect())),
        ("left_out", left_out(&all)),
    ]))
}

/// The content of the file `file` at a point; without `content` if there was none.
pub(crate) fn read(context: &Context, args: &Value) -> Result<Value, String> {
    let store = Store::open(context, args)?;
    let point = Point::load(&store.dir, args.number("id")?)?;
    let file = name_of(&store, args.bytes("file")?)?;
    if let Some(reason) = point.left_out.get(&file) {
        return Err(format!("{}: {reason}", String::from_utf8_lossy(&file)));
    }
    let entries = store.entries(&point)?;
    let Some(entry) = entries.get(&file) else {
        return Ok(Value::Map(Vec::new()));
    };
    if store.sizes(&[&entry.object])? == [None] {
        return Err(files::GONE.to_owned());
    }
    let content = store.contents(&[&entry.object])?.pop();
    Ok(map([
        ("content", content.into()),
        ("link", (entry.kind == Kind::Link).into()),
    ]))
}

/// Brings the project, or only the files of the list `files`, back to a point. Records it before, so that this can be
/// undone. The files `unsaved` are open with changes and stay as they are.
pub(crate) fn restore(context: &Context, args: &Value) -> Result<Value, String> {
    let store = Store::open(context, args)?;
    let id = args.number("id")?;
    let point = Point::load(&store.dir, id)?;
    let then = store.entries(&point)?;
    let mut given = names(&store, args, "open");
    given.extend(then.keys().cloned());
    let mut moment = store.moment(&given)?;
    moment.point.undoes = Some(id);
    moment.point.save(&store.dir)?;
    let now = store.entries(&moment.point)?;
    let wanted = args.get("files").map(|_| names(&store, args, "files"));
    let unsaved = names(&store, args, "unsaved");

    let mut work = files::Work::new(&store.project.root, &moment.seen);
    let mut remove = Vec::new();
    let mut write = Vec::new();
    let is_wanted = |name: &[u8]| {
        wanted
            .as_ref()
            .is_none_or(|wanted| wanted.iter().any(|file| file == name))
    };
    for (name, from, to) in Store::differences(&now, &then) {
        // Without Git nobody knows which other files belong to the project.
        if !is_wanted(name) || (!point.is_git && to.is_none()) {
            continue;
        }
        let reason = point.left_out.get(name).or(moment.point.left_out.get(name));
        if let Some(reason) = reason {
            work.skip(name, reason);
        } else if unsaved.iter().any(|file| file == name) {
            work.skip(name, "a buffer has changes that are not saved");
        } else if let Some(to) = to {
            write.push((name, from, to));
        } else {
            remove.push(name);
        }
    }
    // What was too large at both moments may differ too, and nobody knows.
    for (name, reason) in point.left_out.iter().chain(&moment.point.left_out) {
        if is_wanted(name) {
            work.skip(name, reason);
        }
    }
    // A file that the old rules ignore does not belong to the point, and is not removed.
    let (rules, write): (Vec<_>, Vec<_>) = write
        .into_iter()
        .partition(|(name, ..)| *name == b".gitignore" || name.ends_with(b"/.gitignore"));
    write_all(&store, &mut work, &rules)?;
    if !remove.is_empty() {
        let listed = store.listed()?;
        for name in remove {
            if listed.contains_key(name) {
                work.remove(name);
            } else {
                work.skip(name, "ignored by Git at that time");
            }
        }
    }
    write_all(&store, &mut work, &write)?;
    let list = |names: Vec<Vec<u8>>| Value::List(names.into_iter().map(Into::into).collect());
    Ok(map([
        ("root", bytes_of(&store.project.root)[..].into()),
        ("undo", number(moment.point.id)),
        ("written", list(work.written)),
        ("removed", list(work.removed)),
        ("skipped", left_out(&work.skipped)),
    ]))
}

type Write<'e> = (&'e [u8], Option<&'e Entry>, &'e Entry);

/// Writes files with the content that they had. Some at a time, as all of them may not fit into the memory.
fn write_all(store: &Store, work: &mut files::Work, all: &[Write]) -> Result<(), String> {
    const AT_ONCE: u64 = 32 << 20;
    if all.is_empty() {
        return Ok(());
    }
    let objects: Vec<&[u8]> = all.iter().map(|(.., to)| to.object.as_slice()).collect();
    let mut left = Vec::new();
    for (&(name, from, to), size) in all.iter().zip(store.sizes(&objects)?) {
        match size {
            _ if from.is_some_and(|from| from.object == to.object && from.kind == to.kind) => {
                work.set_permissions(name, to.permissions);
            }
            Some(size) => left.push((name, to, size)),
            None => work.skip(name, files::GONE),
        }
    }
    let mut left = left.as_slice();
    while !left.is_empty() {
        let mut sum = 0;
        let count = left.iter().take_while(|(.., size)| {
            sum += size;
            sum <= AT_ONCE
        });
        let (some, more) = left.split_at(count.count().max(1));
        let objects: Vec<&[u8]> = some.iter().map(|(_, to, _)| to.object.as_slice()).collect();
        for ((name, to, _), content) in some.iter().zip(store.contents(&objects)?) {
            work.write(name, to, &content);
        }
        left = more;
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests;
