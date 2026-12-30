//! The clipboard of the tests: a file for each selection, and one that lists every write.
use crate::{Clipboard, Selection};
use std::{fs, io::Write, path::PathBuf};

pub(crate) struct Files(PathBuf);

impl Files {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self(directory)
    }

    fn file(&self, selection: Selection) -> PathBuf {
        self.0.join(match selection {
            Selection::Clipboard => "clipboard",
            Selection::Primary => "primary",
        })
    }
}

impl Clipboard for Files {
    fn write(&mut self, selection: Selection, text: &str) -> Result<(), String> {
        let written = || {
            fs::create_dir_all(&self.0)?;
            fs::write(self.file(selection), text)?;
            let mut log = fs::File::options()
                .create(true)
                .append(true)
                .open(self.0.join("writes"))?;
            writeln!(log, "{selection:?} {}", text.len())
        };
        written().map_err(|error| error.to_string())
    }

    fn read(&mut self, selection: Selection) -> Result<Option<String>, String> {
        Ok(fs::read_to_string(self.file(selection)).ok())
    }
}
