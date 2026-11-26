//! Spellfile download runtime plugin (`plugin/spellfile.lua` + `nvim/spellfile.lua`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{AutocmdSpec, HostValue, PluginHost};

pub(crate) const LOADED_VAR: &str = "loaded_spellfile_plugin";
pub(crate) const AUGROUP: &str = "nvim.spellfile";
pub(crate) const DEFAULT_URL: &str = "https://ftp.nluug.nl/pub/vim/runtime/spell";
pub(crate) const DEFAULT_TIMEOUT_MS: u64 = 15_000;

/// Configuration for downloading missing spellfiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpellfileConfig {
    pub url: String,
    pub timeout_ms: u64,
    pub confirm: bool,
}

impl Default for SpellfileConfig {
    fn default() -> Self {
        Self {
            url: DEFAULT_URL.to_string(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            confirm: true,
        }
    }
}

/// Session state for spellfile downloads, including attempted-language dedup.
#[derive(Debug, Default)]
pub(crate) struct SpellfileState {
    pub config: SpellfileConfig,
    pub done: HashSet<String>,
}

impl SpellfileState {
    pub(crate) fn dedup_key(lang: &str, encoding: &str) -> String {
        format!("{}.{encoding}", normalize_lang(lang))
    }

    pub(crate) fn is_attempted(&self, lang: &str, encoding: &str) -> bool {
        self.done.contains(&Self::dedup_key(lang, encoding))
    }

    pub(crate) fn mark_attempted(&mut self, lang: &str, encoding: &str) -> bool {
        self.done.insert(Self::dedup_key(lang, encoding))
    }
}

/// Download URLs for a normalized language code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpellfileUrls {
    pub utf8_spl: String,
    pub ascii_spl: String,
    pub utf8_sug: String,
}

/// Normalizes a spell language string (`"en-US,de"` -> `"en_us"`), matching
/// `lua/nvim/spellfile.lua`.
pub(crate) fn normalize_lang(lang: &str) -> String {
    let lowered = lang.to_ascii_lowercase().replace('-', "_");
    lowered
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .next()
        .unwrap_or("")
        .to_string()
}

/// Constructs the `.utf-8.spl`, `.ascii.spl`, and `.utf-8.sug` download URLs.
pub(crate) fn build_urls(base_url: &str, lang: &str) -> SpellfileUrls {
    let base = base_url.trim_end_matches('/');
    let code = normalize_lang(lang);
    SpellfileUrls {
        utf8_spl: format!("{base}/{code}.utf-8.spl"),
        ascii_spl: format!("{base}/{code}.ascii.spl"),
        utf8_sug: format!("{base}/{code}.utf-8.sug"),
    }
}

fn is_writable_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let Ok(meta) = fs::metadata(dir) else {
        return false;
    };
    if meta.permissions().readonly() {
        return false;
    }
    let probe = dir.join(format!(".reovim-spell-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Resolves the target directory for downloaded spellfiles:
/// 1. `stdpath('data')/site/spell` (created if absent and writable)
/// 2. First existing writable `<rtp>/spell` directory
pub(crate) fn resolve_spell_dir(data_dir: &Path, rtp_dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let primary = data_dir.join("site").join("spell");
    if !primary.exists() {
        let _ = fs::create_dir_all(&primary);
    }
    if is_writable_dir(&primary) {
        return Ok(primary);
    }

    for rtp in rtp_dirs {
        let candidate = rtp.join("spell");
        if is_writable_dir(&candidate) {
            return Ok(candidate);
        }
    }

    Err(format!(
        "cannot find a writable spell/ dir in runtimepath, and {} is not usable",
        primary.display()
    ))
}

/// Registers the `nvim.spellfile` augroup and `SpellFileMissing` autocmd unless
/// `g:loaded_spellfile_plugin` is already set.
pub(crate) fn register<H: PluginHost>(host: &mut H) -> bool {
    if host.get_global_var(LOADED_VAR).is_some() {
        return false;
    }
    host.set_global_var(LOADED_VAR, HostValue::Bool(true));

    host.create_augroup(AUGROUP, true);
    host.create_autocmd(AutocmdSpec {
        group: AUGROUP.to_string(),
        events: vec!["SpellFileMissing".to_string()],
        patterns: Vec::new(),
        buffer: None,
        nested: false,
        once: false,
        desc: Some("Download missing spell files when setting spelllang".to_string()),
        callback_id: "spellfile.get".to_string(),
    });

    true
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::super::test_support::MockPluginHost;
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "reovim-spellfile-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn register_respects_guard_and_creates_autocmd() {
        let mut host = MockPluginHost::default();
        assert!(register(&mut host));
        assert_eq!(host.get_global_var(LOADED_VAR), Some(HostValue::Bool(true)));
        assert_eq!(host.augroups, vec![(AUGROUP.to_string(), true)]);
        assert_eq!(host.autocmds.len(), 1);
        assert_eq!(host.autocmds[0].events, vec!["SpellFileMissing"]);

        assert!(!register(&mut host));
        assert_eq!(host.autocmds.len(), 1);
    }

    #[test]
    fn defaults_and_dedup_state() {
        let mut state = SpellfileState::default();
        assert_eq!(state.config.url, DEFAULT_URL);
        assert_eq!(state.config.timeout_ms, 15_000);
        assert!(state.config.confirm);

        assert!(!state.is_attempted("en-US", "utf-8"));
        assert!(state.mark_attempted("en-US", "utf-8"));
        assert!(state.is_attempted("en_us", "utf-8"));
        assert!(!state.mark_attempted("en_us", "utf-8"));
    }

    #[test]
    fn normalize_lang_and_build_urls() {
        assert_eq!(normalize_lang("en-US,de"), "en_us");
        assert_eq!(normalize_lang("fr_FR extra"), "fr_fr");

        let urls = build_urls("https://ftp.nluug.nl/pub/vim/runtime/spell/", "de-DE");
        assert_eq!(
            urls.utf8_spl,
            "https://ftp.nluug.nl/pub/vim/runtime/spell/de_de.utf-8.spl"
        );
        assert_eq!(
            urls.ascii_spl,
            "https://ftp.nluug.nl/pub/vim/runtime/spell/de_de.ascii.spl"
        );
        assert_eq!(
            urls.utf8_sug,
            "https://ftp.nluug.nl/pub/vim/runtime/spell/de_de.utf-8.sug"
        );
    }

    #[test]
    fn resolve_spell_dir_creates_primary_and_falls_back_to_rtp() {
        let root = unique_temp_dir("primary");
        let resolved = resolve_spell_dir(&root, &[]).expect("primary dir created");
        assert_eq!(resolved, root.join("site").join("spell"));
        assert!(resolved.is_dir());
        let _ = fs::remove_dir_all(&root);

        // Make primary unusable by placing a regular file at `site`.
        let fb_root = unique_temp_dir("fallback");
        fs::write(fb_root.join("site"), b"blocker").expect("write blocker file");
        let rtp_entry = fb_root.join("rtp1");
        let rtp_spell = rtp_entry.join("spell");
        fs::create_dir_all(&rtp_spell).expect("create rtp spell dir");

        let resolved = resolve_spell_dir(&fb_root, &[rtp_entry]).expect("rtp fallback");
        assert_eq!(resolved, rtp_spell);
        let _ = fs::remove_dir_all(&fb_root);
    }
}
