//! The environment and the time of a request. A worker must not read the environment of the process, which the
//! editor may change at the same time.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub struct Context {
    env: Vec<(OsString, OsString)>,
}

impl Context {
    /// The environment as it is now. For the main thread.
    pub fn current() -> Self {
        Self {
            env: std::env::vars_os().collect(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_env(env: Vec<(OsString, OsString)>) -> Self {
        Self { env }
    }

    pub(crate) fn env(&self) -> &[(OsString, OsString)] {
        &self.env
    }

    /// The value of a variable that is set and not empty.
    fn var(&self, name: &str) -> Option<&OsStr> {
        self.env
            .iter()
            .find(|(key, value)| {
                !value.is_empty()
                    && if cfg!(windows) {
                        key.eq_ignore_ascii_case(name)
                    } else {
                        key == name
                    }
            })
            .map(|(_, value)| value.as_os_str())
    }

    /// Where the comments of every project are. $NVIM_APPNAME does not count: it chooses a configuration, and the
    /// terminal of an agent, where `rvim --comments` runs, may not have it.
    pub(crate) fn state_dir(&self) -> Result<PathBuf, String> {
        let absolute = |name| {
            self.var(name)
                .map(Path::new)
                .filter(|path| path.is_absolute())
        };
        if let Some(dir) = absolute("XDG_STATE_HOME") {
            return Ok(dir.join("rvim"));
        }
        if cfg!(windows) {
            absolute("LOCALAPPDATA").map(|dir| dir.join("rvim-data"))
        } else {
            absolute("HOME").map(|dir| dir.join(".local/state/rvim"))
        }
        .ok_or_else(|| "there is no state folder: $HOME is not set".to_owned())
    }

    /// The program `name` of $PATH.
    pub(crate) fn program(&self, name: &str) -> Option<PathBuf> {
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        std::env::split_paths(self.var("PATH")?)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(&name))
            .find(|path| is_program(path))
    }
}

fn is_program(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    let runs = std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runs = true;
    metadata.is_file() && runs
}

/// Seconds since 1970.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}
