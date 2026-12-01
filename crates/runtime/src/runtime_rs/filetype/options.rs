//! Rust port of `upstream/neovim/runtime/lua/vim/filetype/options.lua`.
//!
//! Caches filetype-scoped option values (`vim.filetype.get_option`) and invalidates
//! entries when the number of `FileType` autocmds changes or any non-`$VIMRUNTIME`
//! `ftplugin/` file is added, removed, or modified.

use std::collections::HashMap;

/// Option value returned by `vim.filetype.get_option`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionVal {
    Str(String),
    Int(i64),
    Bool(bool),
}

/// Host callbacks required by [`FtOptionCache`].
pub trait OptionHost {
    /// Total number of `FileType` autocommands currently registered.
    fn filetype_autocmd_count(&self) -> usize;

    /// Returns matching runtime files for the given `ftplugin/...` glob patterns.
    fn get_ftplugin_runtime(&self, patterns: &[String]) -> Vec<String>;

    /// Returns `$VIMRUNTIME` if set. Files under `$VIMRUNTIME` are assumed static.
    fn vimruntime(&self) -> Option<String>;

    /// Returns file modification time in nanoseconds since epoch, if readable.
    fn file_mtime_ns(&self, path: &str) -> Option<i128>;

    /// Evaluates `nvim_get_option_value(option, { filetype = filetype })`.
    fn get_option_value(&self, option: &str, filetype: &str) -> Option<OptionVal>;
}

/// Cache for `vim.filetype.get_option(filetype, option)`.
#[derive(Debug, Default)]
pub struct FtOptionCache {
    /// `filetype -> (ftplugin_path -> mtime_ns)`
    ftplugin_cache: HashMap<String, HashMap<String, Option<i128>>>,
    /// Total number of `FileType` autocmds observed on the last update.
    ft_autocmd_num: Option<usize>,
    /// `filetype -> (option_name -> cached_value)`
    ft_option_cache: HashMap<String, HashMap<String, OptionVal>>,
}

impl FtOptionCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.ftplugin_cache.clear();
        self.ft_autocmd_num = None;
        self.ft_option_cache.clear();
    }

    fn get_ftplugin_runtime(filetype: &str, host: &dyn OptionHost) -> Vec<String> {
        let patterns = vec![
            format!("ftplugin/{filetype}.vim"),
            format!("ftplugin/{filetype}_*.vim"),
            format!("ftplugin/{filetype}/*.vim"),
            format!("ftplugin/{filetype}.lua"),
            format!("ftplugin/{filetype}_*.lua"),
            format!("ftplugin/{filetype}/*.lua"),
        ];
        let files = host.get_ftplugin_runtime(&patterns);
        let vimruntime = host.vimruntime();
        files
            .into_iter()
            .filter(|f| {
                if let Some(ref vr) = vimruntime {
                    !f.starts_with(vr.as_str())
                } else {
                    true
                }
            })
            .collect()
    }

    fn update_cache(&mut self, filetype: &str, host: &dyn OptionHost) {
        let new_ftautos = host.filetype_autocmd_count();
        if self.ft_autocmd_num != Some(new_ftautos) {
            self.ft_option_cache.remove(filetype);
            self.ft_autocmd_num = Some(new_ftautos);
        }

        let files = Self::get_ftplugin_runtime(filetype, host);
        let plugin_entry = self.ftplugin_cache.entry(filetype.to_owned()).or_default();

        if files.len() != plugin_entry.len() {
            self.ft_option_cache.remove(filetype);
            plugin_entry.clear();
        }

        for f in files {
            let mtime = host.file_mtime_ns(&f);
            if plugin_entry.get(&f).copied() != Some(mtime) {
                self.ft_option_cache.remove(filetype);
                plugin_entry.insert(f, mtime);
            }
        }
    }

    /// Returns the cached default option value for `(filetype, option)`, querying
    /// `host` on cache miss or invalidation.
    pub fn get_option(
        &mut self,
        filetype: &str,
        option: &str,
        host: &dyn OptionHost,
    ) -> Option<OptionVal> {
        self.update_cache(filetype, host);

        if let Some(val) = self
            .ft_option_cache
            .get(filetype)
            .and_then(|opts| opts.get(option))
        {
            return Some(val.clone());
        }

        let val = host.get_option_value(option, filetype)?;
        self.ft_option_cache
            .entry(filetype.to_owned())
            .or_default()
            .insert(option.to_owned(), val.clone());
        Some(val)
    }
}
