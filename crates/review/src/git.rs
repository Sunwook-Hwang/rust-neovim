//! Runs `git` for a project. The commands used here only read the repository of the user.

use crate::{
    context::Context,
    project::{bytes_of, path_of},
};
use std::{
    ffi::{OsStr, OsString},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The variables of Git that stay. The others say which repository, index or objects to use, and rvim may have been
/// started by a Git command, which sets them.
const KEPT: [&str; 4] = [
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_NOSYSTEM",
    "GIT_EXEC_PATH",
];

#[derive(Clone)]
pub(crate) struct Git {
    program: PathBuf,
    root: PathBuf,
    env: Vec<(OsString, OsString)>,
}

impl Git {
    pub fn new(context: &Context, root: &Path) -> Result<Self, String> {
        let program = context.program("git").ok_or("git is not installed")?;
        let mut env: Vec<_> = context
            .env()
            .iter()
            .filter(|(name, _)| {
                let name = name.as_encoded_bytes();
                !name.starts_with(b"GIT_") || KEPT.iter().any(|kept| kept.as_bytes() == name)
            })
            .cloned()
            .collect();
        for (name, value) in [
            // `git status` and others would write the index of the user.
            ("GIT_OPTIONAL_LOCKS", "0"),
            ("GIT_LITERAL_PATHSPECS", "1"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("LC_ALL", "C"),
        ] {
            env.push((name.into(), value.into()));
        }
        Ok(Self {
            program,
            root: root.to_path_buf(),
            env,
        })
    }

    /// The same with one more variable.
    pub fn with(mut self, name: &str, value: impl AsRef<OsStr>) -> Self {
        self.env.push((name.into(), value.as_ref().to_owned()));
        self
    }

    /// The output of a command, or what it said when it failed.
    pub fn run<S: AsRef<OsStr>>(&self, args: &[S], input: &[u8]) -> Result<Vec<u8>, String> {
        let name = args
            .first()
            .map(|arg| arg.as_ref().to_string_lossy().into_owned())
            .unwrap_or_default();
        let error = |error: std::io::Error| format!("git {name}: {error}");
        let mut child = Command::new(&self.program)
            // A file monitor would be a program that stays.
            .args(["-c", "core.fsmonitor=false"])
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(error)?;
        let stdin = child.stdin.take();
        let mut stderr = child.stderr.take();
        let mut said = Vec::new();
        // All three at once: a pipe that nobody empties stops the command.
        let output = std::thread::scope(|scope| {
            scope.spawn(move || {
                // A command that failed does not read to the end; its status tells.
                if let Some(mut stdin) = stdin {
                    let _ = stdin.write_all(input);
                }
            });
            scope.spawn(|| {
                if let Some(stderr) = &mut stderr {
                    let _ = stderr.read_to_end(&mut said);
                }
            });
            let mut output = Vec::new();
            match &mut child.stdout.take() {
                Some(stdout) => stdout.read_to_end(&mut output).map(|_| output),
                None => Ok(output),
            }
        });
        let status = child.wait().map_err(error)?;
        let output = output.map_err(error)?;
        if status.success() {
            return Ok(output);
        }
        let said = String::from_utf8_lossy(&said);
        let said = said.trim();
        Err(if said.is_empty() {
            format!("git {name}: {status}")
        } else {
            format!("git {name}: {said}")
        })
    }
}

/// The records of an output with `-z`.
pub(crate) fn records(output: &[u8]) -> impl Iterator<Item = &[u8]> {
    output
        .split(|&byte| byte == 0)
        .filter(|record| !record.is_empty())
}

/// A folder for GIT_ALTERNATE_OBJECT_DIRECTORIES, where a colon ends a name if it has no quotes.
pub(crate) fn quoted(path: &Path) -> Result<OsString, String> {
    let name = bytes_of(path);
    if cfg!(windows) || !name.iter().any(|byte| b":\"\\\n".contains(byte)) {
        return Ok(path.as_os_str().to_owned());
    }
    let mut out = b"\"".to_vec();
    for &byte in name.iter() {
        match byte {
            b'"' | b'\\' => out.extend([b'\\', byte]),
            b'\n' => out.extend(b"\\n"),
            _ => out.push(byte),
        }
    }
    out.push(b'"');
    Ok(path_of(&out)?.into_owned().into_os_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_folder_with_a_colon_is_quoted() {
        assert_eq!(quoted("/a/b".as_ref()).unwrap(), "/a/b");
        assert_eq!(quoted("/a:b\\".as_ref()).unwrap(), "\"/a:b\\\\\"");
    }
}
