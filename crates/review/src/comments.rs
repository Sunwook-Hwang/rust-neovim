//! The comments of the user on the code of a project, and where that code is now.

pub(crate) mod cli;
mod log;
mod place;
mod renames;

use crate::{
    context::{Context, now},
    project::{Project, path_of},
    records::Record,
    value::{Value, map},
};
use log::Log;
use place::{Anchor, Text};
use std::{collections::BTreeMap, fs, io, ops::Range, path::PathBuf};

/// The user writes a draft and sends it. Then an answer comes, and the user decides that it is resolved. That the
/// code was changed follows from the code itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Draft,
    Sent,
    Answered,
    Resolved,
}

#[derive(Clone, Debug)]
struct Reply {
    time: u64,
    by: Vec<u8>,
    text: Vec<u8>,
}

#[derive(Clone, Debug)]
struct Comment {
    id: u64,
    created: u64,
    /// From the root of the project on.
    file: Vec<u8>,
    /// Where the code was seen the last time, counted from 0.
    lines: Range<usize>,
    text: Vec<u8>,
    /// The code that the comment is about: as it was when the comment was sent, before that as it is.
    first: Anchor,
    /// The code as it was seen the last time.
    last: Anchor,
    session: Vec<u8>,
    batch: Option<u64>,
    replies: Vec<Reply>,
    state: State,
}

impl Comment {
    fn is_changed(&self) -> bool {
        self.state != State::Draft && self.first.code != self.last.code
    }

    fn state_name(&self) -> &'static str {
        match self.state {
            State::Draft => "draft",
            State::Sent if self.is_changed() => "changed",
            State::Sent => "sent",
            State::Answered => "answered",
            State::Resolved => "resolved",
        }
    }

    /// `is_found` says whether the code was found; None if nobody looked.
    fn value(&self, is_found: Option<bool>) -> Value {
        let some = |text: &[u8]| (!text.is_empty()).then(|| text.to_vec());
        let replies = self.replies.iter().map(|reply| {
            map([
                ("by", reply.by.as_slice().into()),
                ("text", reply.text.as_slice().into()),
                ("time", reply.time.into()),
            ])
        });
        map([
            ("id", self.id.into()),
            ("file", self.file.as_slice().into()),
            ("first", (self.lines.start as u64 + 1).into()),
            ("last", (self.lines.end as u64).into()),
            ("found", is_found.into()),
            ("state", self.state_name().into()),
            ("changed", self.is_changed().into()),
            ("text", self.text.as_slice().into()),
            ("code", self.first.code.as_slice().into()),
            ("current", self.last.code.as_slice().into()),
            ("session", some(&self.session).into()),
            ("batch", self.batch.into()),
            ("created", self.created.into()),
            ("replies", Value::List(replies.collect())),
        ])
    }
}

/// The comments that the records of a file make.
#[derive(Default)]
struct Comments {
    all: Vec<Comment>,
    last_id: u64,
    last_batch: u64,
}

fn number(field: &[u8]) -> Option<u64> {
    str::from_utf8(field).ok()?.parse().ok()
}

fn field(number: u64) -> Vec<u8> {
    number.to_string().into_bytes()
}

impl Comments {
    fn read(log: &Log) -> Result<Self, String> {
        Ok(Self::of(&log.read()?))
    }

    fn of(records: &[Record]) -> Self {
        let mut comments = Self::default();
        for record in records {
            // Another version of rvim may have written what this one does not know.
            let _ = comments.apply(record);
        }
        comments
    }

    fn get(&self, id: u64) -> Result<&Comment, String> {
        self.all
            .iter()
            .find(|comment| comment.id == id)
            .ok_or_else(|| format!("there is no comment c{id}"))
    }

    /// Adds what `record` says; None if it says nothing that is understood.
    fn apply(&mut self, record: &Record) -> Option<()> {
        let [op, time, id, rest @ ..] = record.as_slice() else {
            return None;
        };
        let (time, id) = (number(time)?, number(id)?);
        if op == b"new" {
            let [file, start, end, text, session, code, before, after] = rest else {
                return None;
            };
            let anchor = Anchor {
                code: code.clone(),
                before: before.clone(),
                after: after.clone(),
            };
            self.last_id = self.last_id.max(id);
            self.all.push(Comment {
                id,
                created: time,
                file: file.clone(),
                lines: number(start)? as usize..number(end)? as usize,
                text: text.clone(),
                first: anchor.clone(),
                last: anchor,
                session: session.clone(),
                batch: None,
                replies: Vec::new(),
                state: State::Draft,
            });
            return Some(());
        }
        let at = self.all.iter().position(|comment| comment.id == id)?;
        let comment = &mut self.all[at];
        match (op.as_slice(), rest) {
            (b"text", [text]) => comment.text.clone_from(text),
            (b"session", [session]) => comment.session.clone_from(session),
            (b"place", [file, start, end, code, before, after]) => {
                comment.lines = number(start)? as usize..number(end)? as usize;
                comment.file.clone_from(file);
                comment.last = Anchor {
                    code: code.clone(),
                    before: before.clone(),
                    after: after.clone(),
                };
                if comment.state == State::Draft {
                    comment.first = comment.last.clone();
                }
            }
            (b"sent", [batch, session]) => {
                comment.batch = Some(number(batch)?);
                self.last_batch = self.last_batch.max(number(batch)?);
                comment.session.clone_from(session);
                comment.first = comment.last.clone();
                comment.state = State::Sent;
            }
            (b"reply", [by, text]) => {
                comment.replies.push(Reply {
                    time,
                    by: by.clone(),
                    text: text.clone(),
                });
                // What the user adds is no answer, and an answer to a resolved comment does not open it again.
                if by != USER && comment.state == State::Sent {
                    comment.state = State::Answered;
                }
            }
            (b"resolved", []) => comment.state = State::Resolved,
            (b"reopened", []) => {
                comment.state = match comment.batch {
                    None => State::Draft,
                    Some(_) if comment.replies.iter().any(|reply| reply.by != USER) => {
                        State::Answered
                    }
                    Some(_) => State::Sent,
                };
            }
            (b"deleted", []) => {
                self.all.remove(at);
            }
            _ => return None,
        }
        Some(())
    }
}

/// Who wrote a reply.
const USER: &[u8] = b"user";
const AGENT: &[u8] = b"agent";

fn record(op: &str, id: u64, fields: impl IntoIterator<Item = Vec<u8>>) -> Record {
    let mut record = vec![op.into(), field(now()), field(id)];
    record.extend(fields);
    record
}

fn place_record(id: u64, file: &[u8], lines: &Range<usize>, anchor: Anchor) -> Record {
    let place = [
        file.to_vec(),
        field(lines.start as u64),
        field(lines.end as u64),
        anchor.code,
        anchor.before,
        anchor.after,
    ];
    record("place", id, place)
}

/// The project that the arguments `path` and `cwd` name, and its comments.
fn project_of(context: &Context, args: &Value) -> Result<(Project, Log, PathBuf), String> {
    let path = path_of(args.bytes("path")?)?.into_owned();
    let cwd = args.opt_bytes("cwd").map(path_of).transpose()?;
    let project = Project::find(context, &path, cwd.as_deref())?;
    let log = Log::new(project.comments());
    Ok((project, log, path))
}

fn result(project: &Project, log: &Log, comments: Vec<Value>) -> Value {
    map([
        ("root", crate::project::bytes_of(&project.root)[..].into()),
        ("log", crate::project::bytes_of(log.path())[..].into()),
        ("comments", Value::List(comments)),
    ])
}

/// The comments of a project as they were written. Looks into no other file.
pub(crate) fn list(context: &Context, args: &Value) -> Result<Value, String> {
    let (project, log, path) = project_of(context, args)?;
    let comments = Comments::read(&log)?;
    let only = if args.is_set("of_file") {
        Some(project.relative(&path)?)
    } else {
        None
    };
    let all = comments
        .all
        .iter()
        .filter(|comment| only.as_ref().is_none_or(|file| comment.file == *file))
        .map(|comment| comment.value(None))
        .collect();
    Ok(result(&project, &log, all))
}

/// The range that the arguments `first` and `last` name, which count from 1, both included.
fn range_of(args: &Value) -> Result<Range<usize>, String> {
    let (first, last) = (args.number("first")?, args.number("last")?);
    if first == 0 || last < first {
        return Err(format!("there are no lines {first} to {last}"));
    }
    Ok(first as usize - 1..last as usize)
}

/// Writes the changes of the list `changes`: all of them, or none if one is not possible. The result has the
/// comments that they left, and the number of the batch if one was sent.
pub(crate) fn change(context: &Context, args: &Value) -> Result<Value, String> {
    let (project, log, path) = project_of(context, args)?;
    let time = field(now());
    let (all, ids, batch) = log.update(|records| {
        let mut comments = Comments::of(&records);
        let mut new = Vec::new();
        let mut ids = Vec::new();
        let batch = comments.last_batch + 1;
        let mut is_sent = false;
        for change in args.items("changes") {
            let op = change.bytes("op")?;
            let id = if op == b"new" {
                comments.last_id + 1
            } else {
                comments.get(change.number("id")?)?.id
            };
            let state = comments.get(id).map(|comment| comment.state);
            let anchor = || -> Result<Anchor, String> {
                Ok(Anchor {
                    code: change.bytes("code")?.to_vec(),
                    before: change.bytes("before")?.to_vec(),
                    after: change.bytes("after")?.to_vec(),
                })
            };
            let mut record = match op {
                b"new" => {
                    let lines = range_of(change)?;
                    let anchor = anchor()?;
                    let session = change.opt_bytes("session").unwrap_or_default();
                    let fields = [
                        project.relative(&path)?,
                        field(lines.start as u64),
                        field(lines.end as u64),
                        change.bytes("text")?.to_vec(),
                        session.to_vec(),
                        anchor.code,
                        anchor.before,
                        anchor.after,
                    ];
                    record("new", id, fields)
                }
                b"place" => {
                    let (lines, anchor) = (range_of(change)?, anchor()?);
                    let known = comments.get(id)?;
                    if (&known.lines, &known.last) == (&lines, &anchor) {
                        ids.push(id);
                        continue;
                    }
                    place_record(id, &known.file, &lines, anchor)
                }
                b"text" if state != Ok(State::Draft) => {
                    return Err(format!("c{id} was sent; add a reply to it"));
                }
                b"text" => record("text", id, [change.bytes("text")?.to_vec()]),
                b"session" => record("session", id, [change.bytes("session")?.to_vec()]),
                b"sent" if state == Ok(State::Resolved) => {
                    return Err(format!("c{id} is resolved"));
                }
                b"sent" => {
                    is_sent = true;
                    let session = change.bytes("session")?.to_vec();
                    record("sent", id, [field(batch), session])
                }
                b"reply" => {
                    let by = change.opt_bytes("by").unwrap_or(USER).to_vec();
                    record("reply", id, [by, change.bytes("text")?.to_vec()])
                }
                b"resolved" | b"reopened" | b"deleted" => {
                    record(&String::from_utf8_lossy(op), id, [])
                }
                _ => {
                    return Err(format!("no such change: {}", String::from_utf8_lossy(op)));
                }
            };
            // One time for all of them.
            record[1].clone_from(&time);
            comments
                .apply(&record)
                .ok_or_else(|| format!("c{id}: the change says nothing"))?;
            new.push(record);
            ids.push(id);
        }
        Ok((new, (comments.all, ids, is_sent.then_some(batch))))
    })?;
    let mut left = Vec::new();
    let mut seen = Vec::new();
    for id in ids {
        if let Some(comment) = all.iter().find(|comment| comment.id == id)
            && !seen.contains(&id)
        {
            seen.push(id);
            left.push(comment.value(None));
        }
    }
    let Value::Map(mut result) = result(&project, &log, left) else {
        unreachable!("a result is a map");
    };
    if let Some(batch) = batch {
        result.push(("batch".to_owned(), batch.into()));
    }
    Ok(Value::Map(result))
}

/// The comments of the file `path` and where they are in `lines`, the text of its buffer.
pub(crate) fn find(context: &Context, args: &Value) -> Result<Value, String> {
    let (project, log, path) = project_of(context, args)?;
    let file = project.relative(&path)?;
    let mut comments = Comments::read(&log)?.all;
    comments.retain(|comment| comment.file == file);
    let mut found = Vec::new();
    if !comments.is_empty() {
        let text = Text::new(args.bytes("lines")?);
        for comment in &mut comments {
            found.push(see(comment, &text));
        }
    }
    let values = comments.iter().zip(found);
    let values = values.map(|(comment, found)| comment.value(Some(found)));
    Ok(result(&project, &log, values.collect()))
}

/// Looks for the code of `comment` in the text of its file, and remembers where it is and how it looks now.
fn see(comment: &mut Comment, text: &Text) -> bool {
    let Some(place) = text.place(&comment.last, &comment.first) else {
        return false;
    };
    comment.last = text.anchor(&place.lines);
    comment.lines = place.lines;
    if comment.state == State::Draft {
        comment.first = comment.last.clone();
    }
    true
}

/// Finds the code of `comments` in the files on the disk. Files that are gone are looked for with Git. The
/// comments then have the new places; the result says of which the code was found, and of which the file could not
/// be read (None).
fn see_all(context: &Context, project: &Project, comments: &mut [Comment]) -> Vec<Option<bool>> {
    let mut result = vec![Some(false); comments.len()];
    let mut files: BTreeMap<Vec<u8>, Vec<usize>> = BTreeMap::new();
    for (at, comment) in comments.iter().enumerate() {
        files.entry(comment.file.clone()).or_default().push(at);
    }
    for (mut file, group) in files {
        let read = |file: &[u8]| path_of(file).map(|name| fs::read(project.root.join(name)));
        let is_gone = |read: &Result<io::Result<Vec<u8>>, String>| {
            matches!(read, Ok(Err(error)) if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ))
        };
        let mut text = read(&file);
        if is_gone(&text) {
            let new = renames::new_name(context, project, &file);
            if let Ok(Some(new)) = new {
                text = read(&new);
                file = new;
            }
        }
        match text {
            Ok(Ok(text)) => {
                let text = Text::new(&text);
                for at in group {
                    if see(&mut comments[at], &text) {
                        comments[at].file.clone_from(&file);
                        result[at] = Some(true);
                    }
                }
            }
            ref text if is_gone(text) => (),
            // Nobody may read it, or it is a folder now: that says nothing about the code.
            _ => group.iter().for_each(|&at| result[at] = None),
        }
    }
    result
}

/// The comments of a project and where their code is in the files on the disk. Leaves out the files `open`, whose
/// buffers know better. Remembers new places if `save` is set.
pub(crate) fn locate(context: &Context, args: &Value) -> Result<Value, String> {
    let (project, log, _) = project_of(context, args)?;
    let open: Vec<Vec<u8>> = args
        .strings("open")
        .into_iter()
        .filter_map(|path| project.relative(&path_of(path).ok()?).ok())
        .collect();
    let old = Comments::read(&log)?.all;
    let mut comments = old.clone();
    comments.retain(|comment| !open.contains(&comment.file));
    let found = see_all(context, &project, &mut comments);
    if args.is_set("save") {
        let moved: Vec<&Comment> = comments
            .iter()
            .zip(&found)
            .filter(|(new, found)| {
                **found == Some(true)
                    && old.iter().any(|old| {
                        old.id == new.id
                            && (&old.file, &old.lines, &old.last)
                                != (&new.file, &new.lines, &new.last)
                    })
            })
            .map(|(comment, _)| comment)
            .collect();
        if !moved.is_empty() {
            save_places(&log, &old, &moved)?;
        }
    }
    let values = comments.iter().zip(found);
    let values = values.map(|(comment, found)| comment.value(found));
    Ok(result(&project, &log, values.collect()))
}

/// Writes new places, but not over one that another process wrote after `old` was read.
fn save_places(log: &Log, old: &[Comment], moved: &[&Comment]) -> Result<(), String> {
    log.update(|records| {
        let now = Comments::of(&records);
        let is_as_before = |id: u64| {
            let before = old.iter().find(|comment| comment.id == id);
            let now = now.get(id).ok();
            now.zip(before).is_some_and(|(now, before)| {
                (&now.file, &now.lines, &now.last, now.batch)
                    == (&before.file, &before.lines, &before.last, before.batch)
            })
        };
        let new = moved
            .iter()
            .filter(|comment| is_as_before(comment.id))
            .map(|new| place_record(new.id, &new.file, &new.lines, new.last.clone()))
            .collect();
        Ok((new, ()))
    })
}

#[cfg(test)]
mod tests;
