//! Tree-sitter language and filetype registry.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Default built-in filetype-to-language mappings matching upstream Neovim
/// plus common language aliases.
const DEFAULT_MAPPINGS: &[(&str, &str)] = &[
    ("help", "vimdoc"),
    ("checkhealth", "vimdoc"),
    ("sh", "bash"),
    ("bash", "bash"),
    ("c", "c"),
    ("cpp", "cpp"),
    ("lua", "lua"),
    ("vim", "vim"),
    ("vimdoc", "vimdoc"),
    ("query", "query"),
    ("markdown", "markdown"),
    ("markdown_inline", "markdown_inline"),
    ("rust", "rust"),
    ("python", "python"),
    ("javascript", "javascript"),
    ("typescript", "typescript"),
    ("json", "json"),
];

/// Pure-Rust registry mapping filetypes to Tree-sitter parser language names
/// and tracking parser shared-library paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageRegistry {
    ft_to_lang: BTreeMap<String, String>,
    parser_paths: BTreeMap<String, PathBuf>,
}

impl Default for LanguageRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl LanguageRegistry {
    /// Creates a registry populated with the built-in filetype-to-language aliases.
    pub fn new() -> Self {
        let mut ft_to_lang = BTreeMap::new();
        for &(ft, lang) in DEFAULT_MAPPINGS {
            ft_to_lang.insert(ft.to_string(), lang.to_string());
        }
        Self {
            ft_to_lang,
            parser_paths: BTreeMap::new(),
        }
    }

    /// Creates an empty registry with no pre-populated aliases.
    pub fn empty() -> Self {
        Self {
            ft_to_lang: BTreeMap::new(),
            parser_paths: BTreeMap::new(),
        }
    }

    /// Registers parser `lang` for each non-empty filetype in `filetypes`.
    /// Existing mappings for other filetypes pointing to `lang` are preserved.
    pub fn register(&mut self, lang: &str, filetypes: &[&str]) {
        for &ft in filetypes {
            if !ft.is_empty() {
                self.ft_to_lang.insert(ft.to_string(), lang.to_string());
            }
        }
    }

    /// Resolves the parser language name for `filetype`.
    ///
    /// Matches upstream `vim.treesitter.language.get_lang`:
    /// - Empty filetype returns `None`.
    /// - Exact registered mapping wins.
    /// - Composite filetypes like `html.glimmer` fall back to the main filetype
    ///   before the first `.`.
    /// - Unregistered non-empty filetypes default to themselves.
    pub fn get_lang(&self, filetype: &str) -> Option<String> {
        if filetype.is_empty() {
            return None;
        }
        if let Some(lang) = self.ft_to_lang.get(filetype) {
            return Some(lang.clone());
        }
        let main_ft = filetype.split('.').next().unwrap_or("");
        if main_ft.is_empty() {
            return None;
        }
        Some(
            self.ft_to_lang
                .get(main_ft)
                .cloned()
                .unwrap_or_else(|| main_ft.to_string()),
        )
    }

    /// Returns all filetypes associated with parser `lang`.
    ///
    /// Always includes `lang` itself first, followed by any distinct filetypes
    /// registered to `lang` in deterministic order.
    pub fn get_filetypes(&self, lang: &str) -> Vec<String> {
        let mut result = vec![lang.to_string()];
        for (ft, mapped_lang) in &self.ft_to_lang {
            if mapped_lang == lang && ft != lang {
                result.push(ft.clone());
            }
        }
        result
    }

    /// Registers a parser library path for `lang` (normalized to lowercase).
    pub fn add_parser(&mut self, lang: &str, path: PathBuf) {
        self.parser_paths.insert(lang.to_ascii_lowercase(), path);
    }

    /// Returns the registered parser path for `lang` (case-insensitive).
    pub fn parser_path(&self, lang: &str) -> Option<PathBuf> {
        self.parser_paths.get(&lang.to_ascii_lowercase()).cloned()
    }

    /// Returns true if a parser path has been registered for `lang`.
    pub fn has_parser(&self, lang: &str) -> bool {
        self.parser_paths.contains_key(&lang.to_ascii_lowercase())
    }

    /// Clears all filetype mappings and registered parser paths.
    pub fn clear(&mut self) {
        self.ft_to_lang.clear();
        self.parser_paths.clear();
    }
}

thread_local! {
    static LANGUAGE_REGISTRY: RefCell<LanguageRegistry> = RefCell::new(LanguageRegistry::new());
}

/// Registers `lang` for `filetypes` in the thread-local registry.
pub fn register(lang: &str, filetypes: &[&str]) {
    LANGUAGE_REGISTRY.with(|reg| reg.borrow_mut().register(lang, filetypes));
}

/// Resolves the language name for `filetype` using the thread-local registry.
pub fn get_lang(filetype: &str) -> Option<String> {
    LANGUAGE_REGISTRY.with(|reg| reg.borrow().get_lang(filetype))
}

/// Returns all filetypes mapped to `lang` in the thread-local registry.
pub fn get_filetypes(lang: &str) -> Vec<String> {
    LANGUAGE_REGISTRY.with(|reg| reg.borrow().get_filetypes(lang))
}

/// Registers a parser library path for `lang` in the thread-local registry.
pub fn add_parser(lang: &str, path: PathBuf) {
    LANGUAGE_REGISTRY.with(|reg| reg.borrow_mut().add_parser(lang, path));
}

/// Returns the parser library path for `lang` from the thread-local registry.
pub fn parser_path(lang: &str) -> Option<PathBuf> {
    LANGUAGE_REGISTRY.with(|reg| reg.borrow().parser_path(lang))
}

/// Clears the thread-local registry.
pub fn clear() {
    LANGUAGE_REGISTRY.with(|reg| reg.borrow_mut().clear());
}

/// Resets the thread-local registry back to built-in defaults.
pub fn reset_defaults() {
    LANGUAGE_REGISTRY.with(|reg| *reg.borrow_mut() = LanguageRegistry::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_aliases_match_upstream() {
        let reg = LanguageRegistry::new();
        assert_eq!(reg.get_lang("help").as_deref(), Some("vimdoc"));
        assert_eq!(reg.get_lang("checkhealth").as_deref(), Some("vimdoc"));
        assert_eq!(reg.get_lang("sh").as_deref(), Some("bash"));
        assert_eq!(reg.get_lang("rust").as_deref(), Some("rust"));
        assert_eq!(reg.get_lang("lua").as_deref(), Some("lua"));
        assert_eq!(reg.get_lang("c").as_deref(), Some("c"));
        assert_eq!(reg.get_lang("cpp").as_deref(), Some("cpp"));
        assert_eq!(reg.get_lang("python").as_deref(), Some("python"));
        assert_eq!(reg.get_lang("javascript").as_deref(), Some("javascript"));
        assert_eq!(reg.get_lang("typescript").as_deref(), Some("typescript"));
        assert_eq!(reg.get_lang("json").as_deref(), Some("json"));
        assert_eq!(reg.get_lang("markdown").as_deref(), Some("markdown"));
        assert_eq!(
            reg.get_lang("markdown_inline").as_deref(),
            Some("markdown_inline")
        );
        assert_eq!(reg.get_lang(""), None);
    }

    #[test]
    fn composite_filetype_and_unregistered_fallback() {
        let mut reg = LanguageRegistry::new();
        assert_eq!(reg.get_lang("html.glimmer").as_deref(), Some("html"));
        assert_eq!(reg.get_lang("sh.custom").as_deref(), Some("bash"));
        assert_eq!(reg.get_lang("zig").as_deref(), Some("zig"));

        reg.register("glimmer", &["html.glimmer"]);
        assert_eq!(reg.get_lang("html.glimmer").as_deref(), Some("glimmer"));
    }

    #[test]
    fn register_and_get_filetypes() {
        let mut reg = LanguageRegistry::new();
        reg.register("markdown", &["mdx", "quarto", ""]);
        let fts = reg.get_filetypes("markdown");
        assert_eq!(fts, vec!["markdown", "mdx", "quarto"]);

        let vimdoc_fts = reg.get_filetypes("vimdoc");
        assert_eq!(vimdoc_fts, vec!["vimdoc", "checkhealth", "help"]);
    }

    #[test]
    fn parser_paths_are_case_insensitive_and_clearable() {
        let mut reg = LanguageRegistry::new();
        let path = PathBuf::from("/usr/lib/parser/rust.so");
        reg.add_parser("Rust", path.clone());
        assert!(reg.has_parser("rust"));
        assert_eq!(reg.parser_path("RUST"), Some(path));

        reg.clear();
        assert!(!reg.has_parser("rust"));
        assert_eq!(reg.parser_path("rust"), None);
        assert_eq!(reg.get_lang("help").as_deref(), Some("help"));
    }

    #[test]
    fn thread_local_facade_roundtrip() {
        reset_defaults();
        assert_eq!(get_lang("help").as_deref(), Some("vimdoc"));
        register("toml", &["cargo_toml"]);
        assert_eq!(get_lang("cargo_toml").as_deref(), Some("toml"));
        add_parser("toml", PathBuf::from("/tmp/toml.so"));
        assert_eq!(parser_path("toml"), Some(PathBuf::from("/tmp/toml.so")));
        clear();
        assert_eq!(parser_path("toml"), None);
        reset_defaults();
    }
}
