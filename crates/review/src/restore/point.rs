//! The file of one restore point, and the end of old ones.

use super::{KEPT, LeftOut};
use crate::{
    context::{Context, now},
    project::{failed, private_file},
    records::{Record, decode, encode},
};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const ENDING: &str = "point";

#[derive(Debug, Default)]
pub(super) struct Point {
    /// When it was recorded, in milliseconds since 1970, and later than every other point of the project. A number is
    /// never used again.
    pub id: u64,
    pub time: u64,
    pub label: Vec<u8>,
    /// The point to which the project was brought back right after this one.
    pub undoes: Option<u64>,
    /// The commit that was checked out.
    pub head: Vec<u8>,
    /// Whether it has all files of a Git repository, or only some of a folder.
    pub is_git: bool,
    pub tree: Vec<u8>,
    /// The permissions of files that Git does not tell: other than 0644 and 0755.
    pub modes: BTreeMap<Vec<u8>, u32>,
    pub left_out: LeftOut,
}

fn path(dir: &Path, id: u64) -> PathBuf {
    dir.join(format!("{id}.{ENDING}"))
}

/// The points in a folder, the oldest first.
pub(super) fn ids(dir: &Path) -> Vec<u64> {
    let names = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut ids: Vec<u64> = names
        .filter_map(|entry| {
            let name = entry.file_name();
            name.to_str()?
                .strip_suffix(ENDING)?
                .strip_suffix('.')?
                .parse()
                .ok()
        })
        .collect();
    ids.sort_unstable();
    ids
}

fn text(number: u64) -> Vec<u8> {
    number.to_string().into_bytes()
}

fn number(text: &[u8]) -> Option<u64> {
    str::from_utf8(text).ok()?.parse().ok()
}

impl Point {
    /// Gives the point its number and writes it. The objects are there already.
    pub fn save(&mut self, dir: &Path) -> Result<(), String> {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let time = since.map_or(0, |since| since.as_millis() as u64);
        self.id = ids(dir).last().map_or(time, |last| time.max(last + 1));
        let mut records: Vec<Record> = vec![vec![
            b"point".to_vec(),
            text(self.time),
            self.label.clone(),
            self.undoes.map(text).unwrap_or_default(),
            self.head.clone(),
            text(self.is_git.into()),
            self.tree.clone(),
        ]];
        let modes = self.modes.iter();
        records.extend(
            modes.map(|(file, &mode)| vec![b"mode".to_vec(), file.clone(), text(mode.into())]),
        );
        let left_out = self.left_out.iter();
        records.extend(left_out.map(|(file, reason)| {
            vec![b"left".to_vec(), file.clone(), reason.clone().into_bytes()]
        }));
        records.push(vec![b"end".to_vec(), text(records.len() as u64)]);
        let mut content = Vec::new();
        records
            .iter()
            .for_each(|record| encode(record, &mut content));

        let new = dir.join("new");
        let mut file = private_file(&new, OpenOptions::new().write(true).truncate(true))?;
        let path = path(dir, self.id);
        file.write_all(&content)
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&new, &path))
            .map_err(|error| failed("cannot write", &path, &error))
    }

    pub fn load(dir: &Path, id: u64) -> Result<Self, String> {
        let content = fs::read(path(dir, id))
            .map_err(|error| format!("there is no restore point {id}: {error}"))?;
        Self::of(id, &decode(&content))
            .ok_or_else(|| format!("the restore point {id} cannot be read"))
    }

    fn of(id: u64, records: &[Record]) -> Option<Self> {
        let [first, rest @ .., end] = records else {
            return None;
        };
        if *end != [b"end".to_vec(), text(records.len() as u64 - 1)] {
            return None;
        }
        let [name, time, label, undoes, head, is_git, tree] = first.as_slice() else {
            return None;
        };
        if name != b"point" {
            return None;
        }
        let mut point = Self {
            id,
            time: number(time)?,
            label: label.clone(),
            undoes: number(undoes),
            head: head.clone(),
            is_git: is_git == b"1",
            tree: tree.clone(),
            ..Self::default()
        };
        for record in rest {
            let [kind, file, value] = record.as_slice() else {
                return None;
            };
            if kind == b"mode" {
                let mode = number(value)?.try_into().ok()?;
                point.modes.insert(file.clone(), mode);
            } else {
                let reason = String::from_utf8_lossy(value).into_owned();
                point.left_out.insert(file.clone(), reason);
            }
        }
        Some(point)
    }
}

/// Removes the points of every project that are older than [`KEPT`], and the objects that no point needs. `own` is
/// the folder whose lock the caller has; other folders that are in use are left for the next time.
pub(super) fn expire(context: &Context, own: &Path) -> Result<(), String> {
    let all = context.state_dir()?.join("restore");
    for folder in fs::read_dir(all).into_iter().flatten().flatten() {
        let dir = folder.path();
        let is_old = |id: u64| id / 1000 + KEPT < now();
        if !ids(&dir).first().is_some_and(|&id| is_old(id)) {
            continue;
        }
        let lock = File::open(dir.join("lock"));
        if dir != own && !lock.as_ref().is_ok_and(|lock| lock.try_lock().is_ok()) {
            continue;
        }
        for id in ids(&dir).into_iter().filter(|&id| is_old(id)) {
            let _ = fs::remove_file(path(&dir, id));
        }
        remove_old_objects(&dir);
    }
    Ok(())
}

/// Git sets the time of an object that it would write again. So the objects of a point are not older than the point.
fn remove_old_objects(dir: &Path) {
    let first = ids(dir).first().map_or(now(), |id| id / 1000);
    let oldest = UNIX_EPOCH + Duration::from_secs(first.saturating_sub(60 * 60));
    let inside = |dir: PathBuf| fs::read_dir(dir).into_iter().flatten().flatten();
    let is_hash = |name: &std::ffi::OsStr, length: fn(usize) -> bool| {
        let name = name.as_encoded_bytes();
        length(name.len()) && name.iter().all(u8::is_ascii_hexdigit)
    };
    for own in inside(dir.to_path_buf()) {
        if !own.file_name().as_encoded_bytes().starts_with(b"git-") {
            continue;
        }
        for group in inside(own.path().join("objects")) {
            if !is_hash(&group.file_name(), |length| length == 2) {
                continue;
            }
            for object in inside(group.path()) {
                let time = object.metadata().and_then(|data| data.modified());
                if is_hash(&object.file_name(), |length| length >= 38)
                    && time.is_ok_and(|time| time < oldest)
                {
                    let _ = fs::remove_file(object.path());
                }
            }
        }
    }
}
