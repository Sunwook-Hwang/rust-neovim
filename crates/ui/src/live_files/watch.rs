//! Tells which files may have changed.
//!
//! Linux and Windows tell it for a folder and all that is in it. macOS does that with seconds of delay (`fseventsd`), and
//! ending such a watch can block; there each file has a watch of its own (kqueue), which is told at once. What has no
//! watch, because it is not there yet, is on another computer or is one of too many, has its times compared now and then.
#![forbid(unsafe_code)]

use crate::storage::live::look::{self, Stamp};
use crate::{
    event::loop_state,
    runtime_rs::uv::{
        fs_event::{FsWatchId, watch_path, watch_stop},
        timer_once,
    },
};
use reovim_base::worker_pool::{CancelToken, Lane, pool};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{CStr, CString, OsStr},
    path::{Path, PathBuf},
    sync::Arc,
};

/// The number of a buffer.
type Number = i32;

const WATCHES_FILES: bool = cfg!(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
));
/// A watch of a file keeps it open, and macOS gives a program 256 files unless told otherwise.
const MAX_FILE_WATCHES: usize = 64;
const COMPARE_EVERY: u64 = 500;
/// The same for files of other computers.
const COMPARE_FAR_EVERY: u64 = 2000;

#[derive(Default)]
struct Watches {
    /// By the path of a folder, or of a file where files are watched.
    running: BTreeMap<PathBuf, FsWatchId>,
    followed: BTreeMap<Number, Followed>,
    is_comparing: bool,
}

struct Followed {
    path: Arc<Path>,
    /// The file, and the one that it links to.
    places: Vec<PathBuf>,
    /// Its times are compared, because nothing or not enough is told about it.
    is_compared: bool,
    is_far: bool,
    /// The version that a look saw last, and whose file is watched.
    last: Option<Stamp>,
    /// The version that a comparison told of last.
    told: Option<Stamp>,
}

thread_local! {
    static WATCHES: RefCell<Watches> = RefCell::default();
}

/// The version that was seen last, and how the next one becomes known. For whoever looks for a fault.
pub(super) fn describe(number: Number) -> Option<String> {
    WATCHES.with_borrow(|watches| {
        let followed = watches.followed.get(&number)?;
        let is_watched = (followed.places.iter())
            .all(|place| target(place).is_some_and(|it| watches.running.contains_key(it)));
        let last = followed.last.map_or("none".into(), |it| {
            format!("{}.{:09} {} {}", it.seconds, it.nanos, it.size, it.inode)
        });
        let watched = if is_watched { ", watched" } else { "" };
        let compared = if followed.is_compared {
            ", compared"
        } else {
            ""
        };
        Some(format!("{last}{watched}{compared}"))
    })
}

fn text_of_path(path: &Path) -> Option<CString> {
    CString::new(path.as_os_str().as_encoded_bytes()).ok()
}

/// What is watched for the file `place`.
fn target(place: &Path) -> Option<&Path> {
    if WATCHES_FILES {
        Some(place)
    } else {
        place.parent()
    }
}

/// Watches the file of a buffer from now on. `stamp` is the version that it has.
pub(super) fn follow(number: Number, path: &Arc<Path>, stamp: Option<Stamp>) {
    stop(number);
    let mut places = vec![path.to_path_buf()];
    if let Ok(real) = std::fs::canonicalize(path)
        && real != **path
    {
        places.push(real);
    }
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink());
    let is_far = is_far(path);
    let mut is_told = stamp.is_some() || !WATCHES_FILES;
    for place in &places {
        is_told &= target(place).is_some_and(start);
    }
    // A watch of the file does not tell when the link goes to another one.
    let is_compared = !is_told || is_far || WATCHES_FILES && is_link;
    WATCHES.with_borrow_mut(|watches| {
        let followed = Followed {
            path: path.clone(),
            places,
            is_compared,
            is_far,
            last: stamp,
            told: stamp,
        };
        watches.followed.insert(number, followed);
    });
    if is_compared {
        compare_later();
    }
    if WATCHES_FILES && !is_far {
        compare_once_watched(number);
    }
}

/// libuv gives the watch of a file to the system when it waits for events the next time, not before. Nobody tells of
/// what is written until then, so the times are compared once more after that.
fn compare_once_watched(number: Number) {
    let compare = move || {
        loop_state::queue(move || {
            let is_other = WATCHES.with_borrow(|watches| {
                let followed = watches.followed.get(&number)?;
                Some(look::stamp(&followed.path).ok() != followed.last)
            });
            if is_other == Some(true) {
                super::told(number, std::time::Instant::now());
            }
        });
    };
    // A timer can end in the round of the loop that it began in, without a wait. One that begins in a timer can not.
    let after_wait = move || {
        if timer_once(0, compare).is_err() {
            compare();
        }
    };
    if timer_once(0, after_wait).is_err() {
        after_wait();
    }
}

/// A look found this version of the file, or none. Whether it has to look once more, because another file may have taken
/// the place of the watched one unseen.
pub(super) fn seen(number: Number, stamp: Option<Stamp>) -> bool {
    let is_other = WATCHES.with_borrow_mut(|watches| {
        let followed = watches.followed.get_mut(&number)?;
        let inode = |stamp: Option<Stamp>| stamp.map(|stamp| stamp.inode);
        followed.told = stamp;
        let was = inode(core::mem::replace(&mut followed.last, stamp));
        let is_other = was != inode(stamp) && (WATCHES_FILES || was.is_none());
        is_other.then(|| followed.path.clone())
    });
    let Some(path) = is_other else {
        return false;
    };
    let others = end_watches_of(number);
    follow(number, &path, stamp);
    // Their watch was the same one: something can have happened while there was none.
    let now = std::time::Instant::now();
    loop_state::queue(move || others.into_iter().for_each(|other| super::told(other, now)));
    look::stamp(&path).ok() != stamp
}

/// Ends the watches of a file, also those that are for other files too, which are returned: the folder or the file that
/// they watch can be another one now.
fn end_watches_of(number: Number) -> Vec<Number> {
    let mut others = Vec::new();
    let ended: Vec<_> = WATCHES.with_borrow_mut(|watches| {
        let Some(followed) = watches.followed.get(&number) else {
            return Vec::new();
        };
        let targets: Vec<PathBuf> = (followed.places.iter())
            .filter_map(|place| target(place).map(Path::to_path_buf))
            .collect();
        let is_shared = |other: &Followed| {
            (other.places.iter())
                .filter_map(|place| target(place))
                .any(|own| targets.iter().any(|target| target == own))
        };
        others.extend(
            (watches.followed.iter())
                .filter(|&(&other, followed)| other != number && is_shared(followed))
                .map(|(&other, _)| other),
        );
        (targets.iter())
            .filter_map(|target| watches.running.remove(target))
            .collect()
    });
    ended.into_iter().for_each(watch_stop);
    others
}

pub(super) fn stop(number: Number) {
    let ended: Vec<_> = WATCHES.with_borrow_mut(|watches| {
        let Some(gone) = watches.followed.remove(&number) else {
            return Vec::new();
        };
        let is_used = |target: &Path| {
            (watches.followed.values())
                .flat_map(|followed| &followed.places)
                .any(|place| self::target(place) == Some(target))
        };
        (gone.places.iter())
            .filter_map(|place| target(place))
            .filter(|target| !is_used(target))
            .filter_map(|target| watches.running.remove(target))
            .collect()
    });
    ended.into_iter().for_each(watch_stop);
}

/// Starts the watch of `target` if there is none. False when there is none after that.
fn start(target: &Path) -> bool {
    let is_there = |watches: &mut Watches| {
        let is_running = watches.running.contains_key(target);
        (is_running, watches.running.len())
    };
    let (is_running, count) = WATCHES.with_borrow_mut(is_there);
    if is_running {
        return true;
    }
    if WATCHES_FILES && count >= MAX_FILE_WATCHES {
        return false;
    }
    // A folder can have taken the place of the file, and its watch would be one of `fseventsd`.
    if WATCHES_FILES && !target.is_file() {
        return false;
    }
    let Some(text) = text_of_path(target) else {
        return false;
    };
    let watched = target.to_path_buf();
    let Ok(id) = watch_path(&text, move |name| told(&watched, name)) else {
        return false;
    };
    WATCHES.with_borrow_mut(|watches| watches.running.insert(target.to_path_buf(), id));
    true
}

/// Something happened in or to `target`. Runs between two events of the editor.
fn told(target: &Path, name: Option<&CStr>) {
    let numbers: Vec<Number> = WATCHES.with_borrow(|watches| {
        (watches.followed.iter())
            .filter(|(_, followed)| {
                (followed.places.iter()).any(|place| {
                    self::target(place) == Some(target) && is_about(place, target, name)
                })
            })
            .map(|(&number, _)| number)
            .collect()
    });
    if !numbers.is_empty() {
        let now = std::time::Instant::now();
        loop_state::queue(move || {
            for number in numbers {
                super::told(number, now);
            }
        });
    }
}

/// Whether an event for `name` in the folder `target` can be about the file `place`.
fn is_about(place: &Path, target: &Path, name: Option<&CStr>) -> bool {
    let Some(name) = name.filter(|_| !WATCHES_FILES) else {
        return true;
    };
    let name = name.to_bytes();
    let is = |file: Option<&OsStr>| {
        file.is_some_and(|file| {
            let file = file.as_encoded_bytes();
            // Upper and lower case can be the same, and there is more than one way to write an accent.
            file.eq_ignore_ascii_case(name) || !file.is_ascii() && !name.is_ascii()
        })
    };
    // The name of the folder itself: it was moved or deleted.
    is(place.file_name()) || is(target.file_name())
}

fn compare_later() {
    let wait = WATCHES.with_borrow_mut(|watches| {
        let compared = watches.followed.values().filter(|it| it.is_compared);
        let wait = compared
            .map(|it| {
                if it.is_far {
                    COMPARE_FAR_EVERY
                } else {
                    COMPARE_EVERY
                }
            })
            .min()
            .filter(|_| !watches.is_comparing);
        watches.is_comparing |= wait.is_some();
        wait
    });
    if let Some(wait) = wait
        && timer_once(wait, compare).is_err()
    {
        WATCHES.with_borrow_mut(|watches| watches.is_comparing = false);
    }
}

/// Compares the times in a worker: a file system of another computer may not answer.
fn compare() {
    let files: Vec<_> = WATCHES.with_borrow(|watches| {
        (watches.followed.iter())
            .filter(|(_, it)| it.is_compared)
            .map(|(&number, it)| (number, it.path.clone(), it.told))
            .collect()
    });
    let work = move |_: &CancelToken| -> Vec<(Number, Option<Stamp>)> {
        (files.into_iter())
            .filter_map(|(number, path, last)| {
                let now = look::stamp(&path).ok();
                (now != last).then_some((number, now))
            })
            .collect()
    };
    pool().submit(Lane::Background, &CancelToken::new(), work, |changed| {
        loop_state::defer(move || {
            let changed = changed.unwrap_or_default();
            WATCHES.with_borrow_mut(|watches| {
                watches.is_comparing = false;
                for (number, stamp) in &changed {
                    if let Some(followed) = watches.followed.get_mut(number) {
                        followed.told = *stamp;
                    }
                }
            });
            let now = std::time::Instant::now();
            for (number, _) in changed {
                super::told(number, now);
            }
            compare_later();
        });
    });
}

/// Whether another computer has the file, whose changes nobody tells.
#[cfg(target_os = "linux")]
fn is_far(path: &Path) -> bool {
    use std::sync::OnceLock;
    static FAR: OnceLock<Vec<(PathBuf, bool)>> = OnceLock::new();
    const KINDS: [&str; 12] = [
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "smbfs",
        "9p",
        "afs",
        "ceph",
        "lustre",
        "glusterfs",
        "virtiofs",
        "vboxsf",
    ];
    let mounts = FAR.get_or_init(|| {
        let text = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        (text.lines())
            .filter_map(|line| {
                let mut words = line.split(' ').skip(1);
                let folder = words.next()?.replace("\\040", " ");
                let kind = words.next()?;
                let is_far = KINDS.contains(&kind) || kind.starts_with("fuse.");
                Some((PathBuf::from(folder), is_far))
            })
            .collect()
    });
    (mounts.iter())
        .filter(|(folder, _)| path.starts_with(folder))
        .max_by_key(|(folder, _)| folder.as_os_str().len())
        .is_some_and(|(_, is_far)| *is_far)
}

/// A file on another volume than that of the system and of the home folder. It can be a disk of this computer as well,
/// for which comparing the times is only not needed.
#[cfg(all(unix, not(target_os = "linux")))]
fn is_far(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let volume = |path: &Path| std::fs::metadata(path).ok().map(|meta| meta.dev());
    let Some(own) = path.parent().and_then(volume) else {
        return false;
    };
    !["/", "/System/Volumes/Data"]
        .iter()
        .any(|local| volume(Path::new(local)) == Some(own))
}

#[cfg(not(unix))]
fn is_far(path: &Path) -> bool {
    path.as_os_str().as_encoded_bytes().starts_with(b"\\\\")
}
