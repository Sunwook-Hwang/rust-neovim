//! Folders for the tests: nothing of the user is read or written.

use crate::context::Context;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
    time::SystemTime,
};

pub(crate) struct Sandbox {
    dir: PathBuf,
    pub context: Context,
}

impl Sandbox {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "rvim-review-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().canonicalize().unwrap().join(name);
        fs::create_dir(&dir).unwrap();
        let env = |name: &str, value: PathBuf| (name.into(), value.into_os_string());
        let context = Context::with_env(vec![
            env("HOME", dir.join("home")),
            env("XDG_STATE_HOME", dir.join("state")),
            env("GIT_CONFIG_NOSYSTEM", "1".into()),
            env("PATH", std::env::var_os("PATH").unwrap().into()),
        ]);
        let sandbox = Self { dir, context };
        sandbox.folder("home");
        sandbox
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(&path).unwrap();
        path
    }

    /// An empty repository.
    pub fn git_project(&self) -> PathBuf {
        let root = self.folder("project");
        self.git(&root, &["init", "-q", "-b", "main"]);
        root
    }

    pub fn git(&self, root: &Path, args: &[&str]) -> String {
        let output = Command::new(self.context.program("git").unwrap())
            .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
            // It would go on in the repository after the command.
            .args(["-c", "maintenance.auto=false"])
            .args(args)
            .current_dir(root)
            .env_clear()
            .envs(self.context.env().iter().cloned())
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    pub fn commit_all(&self, root: &Path) {
        self.git(root, &["add", "-A"]);
        self.git(root, &["commit", "-q", "-m", "x"]);
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Tells which files are not the same.
pub(crate) fn assert_same(before: &State, after: &State, what: &str) {
    let other = before.iter().filter(|file| !after.contains(file));
    let other = other.chain(after.iter().filter(|file| !before.contains(file)));
    let other: Vec<_> = other.map(|(path, _, time)| (path, time)).collect();
    assert!(other.is_empty(), "{what}: {other:?}");
}

pub(crate) type State = Vec<(PathBuf, Vec<u8>, SystemTime)>;

/// Every file below `dir` with its content and time.
pub(crate) fn state_of(dir: &Path) -> State {
    let mut all = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let time = path.metadata().unwrap().modified().unwrap();
                all.push((path.clone(), fs::read(&path).unwrap(), time));
            }
        }
    }
    all.sort();
    all
}
