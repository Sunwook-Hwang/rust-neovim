//! Which project a path belongs to, and the files of a project in the state folder. They are for the user alone.

use crate::context::Context;
use std::{
    borrow::Cow,
    ffi::OsStr,
    fmt::Write as _,
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

/// How long to wait for another rvim that writes the same file. It needs milliseconds; one that was stopped must
/// not hold this one for ever.
pub(crate) const LOCK_TIME: Duration = Duration::from_secs(2);

/// An error with what was tried.
pub(crate) fn failed(what: &str, path: &Path, error: &io::Error) -> String {
    format!("{what} {}: {error}", path.display())
}

pub(crate) fn path_of(bytes: &[u8]) -> Result<Cow<'_, Path>, String> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        Ok(Path::new(OsStr::from_bytes(bytes)).into())
    }
    #[cfg(not(unix))]
    {
        let name = str::from_utf8(bytes).map_err(|_| "a file name is not UTF-8".to_owned())?;
        Ok(Path::new(OsStr::new(name)).into())
    }
}

pub(crate) fn bytes_of(path: &Path) -> Cow<'_, [u8]> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if cfg!(windows) && bytes.contains(&b'\\') {
        let forward = |byte: &u8| if *byte == b'\\' { b'/' } else { *byte };
        bytes.iter().map(forward).collect::<Vec<_>>().into()
    } else {
        bytes.into()
    }
}

pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Project {
    /// Absolute and without symbolic links.
    pub root: PathBuf,
    /// Whether the root is the working folder of a Git repository.
    pub is_git: bool,
    state: PathBuf,
}

impl Project {
    /// The project of `path`, which need not exist: the Git working folder around it. Without one it is the folder
    /// around it that has comments, else `cwd` if `path` is in there, else the folder of `path`.
    pub fn find(context: &Context, path: &Path, cwd: Option<&Path>) -> Result<Self, String> {
        let state = context.state_dir()?;
        let dir = existing_folder(path)?;
        let project = |root: &Path, is_git| Self {
            root: root.to_path_buf(),
            is_git,
            state: state.clone(),
        };
        if let Some(root) = dir
            .ancestors()
            .find(|dir| dir.join(".git").symlink_metadata().is_ok())
        {
            return Ok(project(root, true));
        }
        let known = dir
            .ancestors()
            .map(|root| project(root, false))
            .find(|project| project.comments().exists());
        Ok(known.unwrap_or_else(|| {
            let cwd = cwd.and_then(|cwd| cwd.canonicalize().ok());
            let root = cwd.filter(|cwd| dir.starts_with(cwd)).unwrap_or(dir);
            project(&root, false)
        }))
    }

    /// A name for the files of this project: one that a person knows, and a number that no other project has.
    fn key(&self) -> String {
        let name = self.root.file_name().unwrap_or(OsStr::new("root"));
        let mut key: String = name
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .take(40)
            .collect();
        let _ = write!(key, "-{:016x}", fnv1a(&bytes_of(&self.root)));
        key
    }

    pub fn comments(&self) -> PathBuf {
        self.state
            .join("comments")
            .join(format!("{}.log", self.key()))
    }

    /// The folder of the restore points.
    pub fn restore(&self) -> PathBuf {
        self.state.join("restore").join(self.key())
    }

    /// `path` from the root on, with `/` between the names. A file that is a symbolic link keeps its own name.
    pub fn relative(&self, path: &Path) -> Result<Vec<u8>, String> {
        let is_link = path.symlink_metadata().is_ok_and(|data| data.is_symlink());
        let whole = if is_link {
            None
        } else {
            path.canonicalize().ok()
        };
        let whole = match whole {
            Some(whole) => whole,
            None => {
                let dir = existing_folder(path)?;
                let given = std::path::absolute(path)
                    .map_err(|error| failed("cannot find", path, &error))?;
                // What does not exist cannot be a link, and has the name that was given.
                let missing: Vec<Component> = given
                    .ancestors()
                    .skip(1)
                    .find(|dir| dir.is_dir())
                    .and_then(|dir| given.strip_prefix(dir).ok())
                    .map(|rest| rest.components().collect())
                    .unwrap_or_default();
                dir.join(missing.iter().collect::<PathBuf>())
            }
        };
        let inside = whole.strip_prefix(&self.root);
        inside
            .map(|inside| bytes_of(inside).into_owned())
            .map_err(|_| format!("{} is not in {}", path.display(), self.root.display()))
    }
}

/// The deepest folder at or around `path` that exists, without symbolic links.
fn existing_folder(path: &Path) -> Result<PathBuf, String> {
    let path = std::path::absolute(path).map_err(|error| failed("cannot find", path, &error))?;
    path.ancestors()
        .find(|dir| dir.is_dir())
        .and_then(|dir| dir.canonicalize().ok())
        .ok_or_else(|| format!("no folder around {}", path.display()))
}

/// Makes a folder that only the user can look into.
pub(crate) fn private_folder(path: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(path)
        .map_err(|error| failed("cannot make", path, &error))?;
    restrict(path, 0o700)
}

/// Opens a file that only the user can read, and makes it if there is none.
pub(crate) fn private_file(path: &Path, options: &mut OpenOptions) -> Result<File, String> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    let file = options
        .create(true)
        .open(path)
        .map_err(|error| failed("cannot open", path, &error))?;
    restrict(path, 0o600)?;
    Ok(file)
}

/// Takes the permissions of others away, which a copy or an old umask may have left.
fn restrict(path: &Path, mode: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let old = path.metadata().map(|data| data.permissions().mode());
        if old.is_ok_and(|old| old & 0o777 != mode) {
            fs::set_permissions(path, fs::Permissions::from_mode(mode))
                .map_err(|error| failed("cannot protect", path, &error))?;
        }
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

/// Waits until no other process writes, but not longer than `patience`. The lock ends with the file that is returned, also when the process is
/// killed.
pub(crate) fn lock(path: &Path, patience: Duration) -> Result<File, String> {
    let file = private_file(path, OpenOptions::new().read(true).write(true))?;
    let end = Instant::now() + patience;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(format!("another process holds {}", path.display()));
            }
            Err(TryLockError::Error(error)) => return Err(failed("cannot lock", path, &error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Sandbox;

    #[test]
    fn the_project_is_the_git_folder_around_a_path() {
        let sandbox = Sandbox::new();
        let root = sandbox.git_project();
        fs::create_dir_all(root.join("a/b")).unwrap();
        for path in ["", "a/b", "a/b/missing.rs", "gone/too/x"] {
            let project = Project::find(&sandbox.context, &root.join(path), None).unwrap();
            assert_eq!((project.root.as_path(), project.is_git), (&*root, true));
        }
        let project = Project::find(&sandbox.context, &root, None).unwrap();
        let name = project.comments();
        assert!(name.starts_with(sandbox.path("state/rvim/comments")));
        assert_eq!(
            project.relative(&root.join("a/b/../x.rs")).unwrap(),
            b"a/x.rs"
        );
        assert_eq!(
            project.relative(&root.join("gone/x.rs")).unwrap(),
            b"gone/x.rs"
        );
        assert!(project.relative(&sandbox.path("other")).is_err());
    }

    #[test]
    fn without_git_the_working_directory_counts() {
        let sandbox = Sandbox::new();
        let plain = sandbox.folder("plain/inner");
        let outer = plain.parent().unwrap();
        let find = |cwd| {
            Project::find(&sandbox.context, &plain.join("x"), cwd)
                .unwrap()
                .root
        };
        assert_eq!(find(None), plain);
        assert_eq!(find(Some(outer)), outer);
        assert_eq!(find(Some(&sandbox.folder("elsewhere"))), plain);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_keeps_its_name_and_a_link_to_a_folder_does_not() {
        let sandbox = Sandbox::new();
        let root = sandbox.git_project();
        fs::create_dir(root.join("real")).unwrap();
        fs::write(root.join("real/x"), "").unwrap();
        std::os::unix::fs::symlink("real", root.join("dir")).unwrap();
        std::os::unix::fs::symlink("real/x", root.join("link")).unwrap();
        let project = Project::find(&sandbox.context, &root, None).unwrap();
        assert_eq!(project.relative(&root.join("link")).unwrap(), b"link");
        assert_eq!(project.relative(&root.join("dir/x")).unwrap(), b"real/x");
        assert_eq!(
            project.relative(&root.join("dir/new")).unwrap(),
            b"real/new"
        );
    }
}
