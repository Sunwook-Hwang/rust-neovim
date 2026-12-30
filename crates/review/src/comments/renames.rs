//! The new name of a file that is gone, as Git detects it.

use crate::{
    context::Context,
    git::{Git, quoted, records},
    project::{Project, failed, path_of},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

/// How many times a file can have been renamed in the commits.
const MOST: usize = 50;

/// None if Git knows no new name, or more than one. The result is the name of a file that exists.
pub(super) fn new_name(
    context: &Context,
    project: &Project,
    file: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    if !project.is_git {
        return Ok(None);
    }
    let git = Git::new(context, &project.root)?;
    let mut name = file.to_vec();
    for _ in 0..MOST {
        let new = if git
            .run(&["ls-tree", "-z", "HEAD", "--", text(&name)?], b"")?
            .is_empty()
        {
            in_the_commits(&git, &name)?
        } else {
            in_the_folder(context, project, &git, &name)?
        };
        let Some(new) = new else {
            return Ok(None);
        };
        if project.root.join(path_of(&new)?).is_file() {
            return Ok(Some(new));
        }
        name = new;
    }
    Ok(None)
}

/// A name as an argument.
fn text(name: &[u8]) -> Result<&str, String> {
    str::from_utf8(name).map_err(|_| "the name of the file is not UTF-8".to_owned())
}

/// The new name of `old` in an output of `--name-status -z` that shows renames and copies. With two new names
/// nobody can tell which one it is.
fn only_target(output: &[u8], old: &[u8]) -> Option<Vec<u8>> {
    let mut fields = records(output);
    let mut found = None;
    while let (Some(_), Some(from), Some(to)) = (fields.next(), fields.next(), fields.next()) {
        if from == old && found.replace(to.to_vec()).is_some() {
            return None;
        }
    }
    found
}

/// The commit that removed `name` may have added it under another one.
fn in_the_commits(git: &Git, name: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let name = text(name)?;
    let log = [
        "log",
        "-1",
        "--no-renames",
        "--diff-filter=D",
        "--format=%H",
        "HEAD",
        "--",
        name,
    ];
    let commit = git.run(&log, b"")?;
    let commit = String::from_utf8_lossy(&commit).trim().to_owned();
    if commit.is_empty() {
        return Ok(None);
    }
    let show = [
        "show",
        "--format=",
        "-z",
        "--name-status",
        "-C",
        "--diff-filter=RC",
        &commit,
        "--",
    ];
    Ok(only_target(&git.run(&show, b"")?, name.as_bytes()))
}

/// The file is in the last commit and not in the folder: compares it with the files that the commit does not have.
fn in_the_folder(
    context: &Context,
    project: &Project,
    git: &Git,
    name: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    let mut new = git.run(&["ls-files", "-z", "--others", "--exclude-standard"], b"")?;
    new.extend(git.run(
        &[
            "diff",
            "-z",
            "--cached",
            "--no-renames",
            "--name-only",
            "--diff-filter=A",
            "HEAD",
            "--",
        ],
        b"",
    )?);
    // Git gives a folder with a repository of its own as one name with a slash.
    let new: Vec<&[u8]> = records(&new)
        .filter(|name| {
            !name.ends_with(b"/")
                && path_of(name).is_ok_and(|name| project.root.join(name).is_file())
        })
        .collect();
    if new.is_empty() {
        return Ok(None);
    }
    // An index with these files alone. It and what is written with it are not in the repository.
    let scratch = Scratch::new(context)?;
    let objects = git.run(
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ],
        b"",
    )?;
    let objects = path_of(objects.trim_ascii_end())?.into_owned();
    let own = Git::new(context, &project.root)?
        .with("GIT_INDEX_FILE", scratch.0.join("index"))
        .with("GIT_OBJECT_DIRECTORY", scratch.0.join("objects"))
        .with("GIT_ALTERNATE_OBJECT_DIRECTORIES", quoted(&objects)?);
    let entry = git.run(&["ls-tree", "-z", "HEAD", "--", text(name)?], b"")?;
    own.run(&["update-index", "-z", "--index-info"], &entry)?;
    let mut list = new.join(&0);
    list.push(0);
    own.run(
        &[
            "add",
            "--intent-to-add",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ],
        &list,
    )?;
    let diff = own.run(
        &["diff", "-z", "--name-status", "-C", "--diff-filter=RC"],
        b"",
    )?;
    Ok(only_target(&diff, name))
}

/// A folder in the state folder that is gone when this value is.
struct Scratch(PathBuf);

impl Scratch {
    fn new(context: &Context) -> Result<Self, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("tmp-{}-{number}", std::process::id());
        let path = context.state_dir()?.join("comments").join(name);
        crate::project::private_folder(&path)?;
        let objects = path.join("objects");
        fs::create_dir_all(&objects).map_err(|error| failed("cannot make", &objects, &error))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_new_names_are_none() {
        let output = |parts: &[&str]| parts.join("\0") + "\0";
        let one = output(&["R100", "a", "b", "R090", "c", "d"]);
        assert_eq!(only_target(one.as_bytes(), b"a"), Some(b"b".to_vec()));
        assert_eq!(only_target(one.as_bytes(), b"b"), None);
        let two = output(&["C100", "a", "b", "R100", "a", "c"]);
        assert_eq!(only_target(two.as_bytes(), b"a"), None);
    }
}
