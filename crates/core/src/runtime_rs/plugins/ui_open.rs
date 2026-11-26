//! Pure-Rust replacement for `vim.ui.open` and `vim.ui._get_urls`
//! (`upstream/neovim/runtime/lua/vim/ui.lua`).
//!
//! Provides platform command resolution for opening files/URLs, `~` and
//! environment variable path expansion, and URL extraction with balanced
//! delimiter trimming.

use std::env;
use std::path::Path;

/// Target platform used to select the default system open handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Unix,
}

impl Platform {
    /// Returns the compile-time platform for the current host.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// Options for [`build_open_command`] and [`open_command_for_host`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenOpts {
    /// Custom command argv prefix overriding platform handler detection.
    pub cmd: Option<Vec<String>>,
}

/// Resolved command invocation returned for opening a path or URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCommand {
    /// Full argv (`program` followed by arguments, ending with the target path/URL).
    pub argv: Vec<String>,
    /// Whether the spawned process should be detached from the editor.
    pub detach: bool,
    /// Whether stdout/stderr should be suppressed (true for `xdg-open`).
    pub suppress_stdio: bool,
}

/// A URL span extracted from a line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlMatch {
    pub url: String,
    /// Inclusive byte offset in the source line.
    pub start: usize,
    /// Exclusive byte offset in the source line.
    pub end: usize,
}

const NO_HANDLER_ERR: &str =
    "vim.ui.open: no handler found (tried: wslview, explorer.exe, xdg-open, lemonade)";

/// Returns `true` if `path` looks like a URI (`%w+:` in upstream `ui.lua`).
pub fn is_uri(path: &str) -> bool {
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            if i > start && i < bytes.len() && bytes[i] == b':' {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Expands leading `~` and `$VAR` / `${VAR}` environment variables in a filesystem path.
///
/// Mirrors `vim.fs.normalize` expansion semantics used by `vim.ui.open`:
/// - URIs (matching `%w+:`) are returned unchanged.
/// - Leading `~` or `~/...` expands via `HOME` (falling back to `USERPROFILE`).
/// - `$NAME` and `${NAME}` expand when present in `env`; missing variables are left literal.
/// - Redundant consecutive slashes are collapsed (preserving a leading `//` UNC prefix).
pub fn normalize_target<F>(path: &str, env_lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    if is_uri(path) {
        return path.to_string();
    }

    let tilde_expanded = if path == "~" || path.starts_with("~/") || path.starts_with("~\\") {
        let home = env_lookup("HOME").or_else(|| env_lookup("USERPROFILE"));
        if let Some(home) = home {
            let rest = &path[1..];
            format!("{}{}", home.trim_end_matches(['/', '\\']), rest)
        } else {
            path.to_string()
        }
    } else {
        path.to_string()
    };

    let env_expanded = expand_env_vars(&tilde_expanded, &env_lookup);
    collapse_slashes(&env_expanded)
}

fn expand_env_vars<F>(input: &str, env_lookup: &F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                if let Some(rel_close) = input[i + 2..].find('}') {
                    let name = &input[i + 2..i + 2 + rel_close];
                    if is_valid_env_name(name) {
                        if let Some(val) = env_lookup(name) {
                            out.push_str(&val);
                        } else {
                            out.push_str(&input[i..i + 2 + rel_close + 1]);
                        }
                        i += 2 + rel_close + 1;
                        continue;
                    }
                }
            } else if i + 1 < bytes.len() && is_env_start(bytes[i + 1]) {
                let start = i + 1;
                let mut end = start + 1;
                while end < bytes.len() && is_env_cont(bytes[end]) {
                    end += 1;
                }
                let name = &input[start..end];
                if let Some(val) = env_lookup(name) {
                    out.push_str(&val);
                } else {
                    out.push_str(&input[i..end]);
                }
                i = end;
                continue;
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn is_env_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_env_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_valid_env_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty() && is_env_start(bytes[0]) && bytes[1..].iter().all(|&b| is_env_cont(b))
}

fn collapse_slashes(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let normalized = path.replace('\\', "/");
    let preserve_unc = normalized.starts_with("//") && !normalized.starts_with("///");
    let mut out = String::with_capacity(normalized.len());
    let mut prev_slash = false;

    for (idx, ch) in normalized.chars().enumerate() {
        if ch == '/' {
            if !prev_slash || (preserve_unc && idx == 1) {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }

    if out.len() > 1 && out.ends_with('/') && !(preserve_unc && out == "//") {
        out.pop();
    }
    out
}

/// Selects the system handler argv prefix for the given platform.
///
/// Mirrors upstream `vim.ui._get_open_cmd()`:
/// - macOS: `["open"]`
/// - Windows: `["cmd.exe", "/c", "start", ""]`
/// - Unix/Linux/WSL: probes `xdg-open`, `wslview`, `explorer.exe`, `lemonade` in order.
pub fn get_open_cmd<F>(platform: Platform, is_executable: F) -> Result<Vec<String>, String>
where
    F: Fn(&str) -> bool,
{
    match platform {
        Platform::MacOs => Ok(vec!["open".to_string()]),
        Platform::Windows => Ok(vec![
            "cmd.exe".to_string(),
            "/c".to_string(),
            "start".to_string(),
            String::new(),
        ]),
        Platform::Unix => {
            if is_executable("xdg-open") {
                Ok(vec!["xdg-open".to_string()])
            } else if is_executable("wslview") {
                Ok(vec!["wslview".to_string()])
            } else if is_executable("explorer.exe") {
                Ok(vec!["explorer.exe".to_string()])
            } else if is_executable("lemonade") {
                Ok(vec!["lemonade".to_string(), "open".to_string()])
            } else {
                Err(NO_HANDLER_ERR.to_string())
            }
        }
    }
}

/// Builds the full [`OpenCommand`] for `path` with explicit platform, env, and executable probes.
pub fn build_open_command<E, X>(
    path: &str,
    opts: &OpenOpts,
    platform: Platform,
    env_lookup: E,
    is_executable: X,
) -> Result<OpenCommand, String>
where
    E: Fn(&str) -> Option<String>,
    X: Fn(&str) -> bool,
{
    let target = normalize_target(path, env_lookup);

    if let Some(custom) = &opts.cmd {
        if custom.is_empty() {
            return Err("vim.ui.open: custom cmd must not be empty".to_string());
        }
        let mut argv = custom.clone();
        argv.push(target);
        return Ok(OpenCommand {
            argv,
            detach: true,
            suppress_stdio: false,
        });
    }

    let mut argv = get_open_cmd(platform, is_executable)?;
    let suppress_stdio = argv.first().map(String::as_str) == Some("xdg-open");
    argv.push(target);

    Ok(OpenCommand {
        argv,
        detach: true,
        suppress_stdio,
    })
}

/// Builds the [`OpenCommand`] using the current host platform, environment, and `PATH`.
pub fn open_command_for_host(path: &str, opts: &OpenOpts) -> Result<OpenCommand, String> {
    build_open_command(
        path,
        opts,
        Platform::current(),
        |key| env::var(key).ok(),
        is_executable_in_path,
    )
}

fn is_executable_in_path(program: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return true;
        }
    }
    false
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Extracts all URLs found in `line`, trimming trailing punctuation and
/// unbalanced closing brackets/parentheses while preserving balanced pairs.
pub fn extract_urls_from_line(line: &str) -> Vec<UrlMatch> {
    let mut matches = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if let Some(scheme_end) = match_url_scheme(line, i) {
            let mut end = scheme_end;
            while end < bytes.len() && !is_url_stop(bytes[end]) {
                end += 1;
            }
            let raw = &line[i..end];
            let trimmed = trim_url_tail(raw);
            if trimmed.len() > scheme_end - i {
                let trimmed_end = i + trimmed.len();
                matches.push(UrlMatch {
                    url: trimmed.to_string(),
                    start: i,
                    end: trimmed_end,
                });
                i = trimmed_end;
                continue;
            }
        }
        i += 1;
    }

    matches
}

/// Returns candidate URLs at byte column `col` in `line`, mirroring `vim.ui._get_urls()`.
///
/// Priority:
/// 1. Any `extra_urls` provided by LSP document links, extmarks, or treesitter metadata.
/// 2. Any URL in `line` whose span covers `col`.
/// 3. Fallback `<cfile>`-like filename token under `col` (if non-empty).
pub fn get_urls_at(line: &str, col: usize, extra_urls: &[String]) -> Vec<String> {
    if !extra_urls.is_empty() {
        return extra_urls.to_vec();
    }

    let line_urls: Vec<String> = extract_urls_from_line(line)
        .into_iter()
        .filter(|m| col >= m.start && col < m.end)
        .map(|m| m.url)
        .collect();
    if !line_urls.is_empty() {
        return line_urls;
    }

    if let Some(cfile) = extract_cfile_at(line, col) {
        return vec![cfile];
    }

    Vec::new()
}

/// Matches a URL scheme starting at byte index `start` (must be preceded by a non-scheme char).
///
/// Recognizes `scheme://` (e.g. `https://`, `http://`, `file://`, `ssh://`, `ftp://`)
/// and `mailto:`.
fn match_url_scheme(line: &str, start: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        return None;
    }
    if !bytes[start].is_ascii_alphabetic() {
        return None;
    }

    let mut i = start + 1;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'+' | b'-' | b'.'))
    {
        i += 1;
    }

    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }

    let scheme = &line[start..i];
    if line[i..].starts_with("://") {
        return Some(i + 3);
    }
    if scheme.eq_ignore_ascii_case("mailto") && i + 1 < bytes.len() && !is_url_stop(bytes[i + 1]) {
        return Some(i + 1);
    }
    None
}

fn is_url_stop(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b'<' | b'>' | b'`')
}

/// Trims trailing sentence punctuation and unbalanced closing delimiters (`)`, `]`, `}`)
/// from a candidate URL.
pub fn trim_url_tail(raw: &str) -> &str {
    let mut s = raw;
    loop {
        let Some(last) = s.chars().last() else {
            break;
        };

        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?') {
            s = &s[..s.len() - last.len_utf8()];
            continue;
        }

        if let Some(open) = matching_open(last) {
            let opens = s.chars().filter(|&c| c == open).count();
            let closes = s.chars().filter(|&c| c == last).count();
            if closes > opens {
                s = &s[..s.len() - last.len_utf8()];
                continue;
            }
        }

        break;
    }
    s
}

fn matching_open(close: char) -> Option<char> {
    match close {
        ')' => Some('('),
        ']' => Some('['),
        '}' => Some('{'),
        _ => None,
    }
}

fn extract_cfile_at(line: &str, col: usize) -> Option<String> {
    let bytes = line.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut idx = col.min(bytes.len().saturating_sub(1));
    if !is_cfile_byte(bytes[idx]) {
        // Scan forward for next filename char on the line, matching Vim's `<cfile>`.
        while idx < bytes.len() && !is_cfile_byte(bytes[idx]) {
            idx += 1;
        }
        if idx >= bytes.len() {
            return None;
        }
    }

    let mut start = idx;
    while start > 0 && is_cfile_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < bytes.len() && is_cfile_byte(bytes[end]) {
        end += 1;
    }

    let token = &line[start..end];
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

fn is_cfile_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'/' | b'\\' | b'.' | b'-' | b'_' | b'~' | b'@' | b'+' | b':' | b'#' | b'%' | b'$'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_env(key: &str) -> Option<String> {
        match key {
            "HOME" => Some("/Users/alice".to_string()),
            "VIMRUNTIME" => Some("/usr/local/share/nvim/runtime".to_string()),
            "PROJECT" => Some("rust-neovim".to_string()),
            _ => None,
        }
    }

    #[test]
    fn platform_cmd_macos() {
        let cmd = get_open_cmd(Platform::MacOs, |_| false).unwrap();
        assert_eq!(cmd, vec!["open"]);
    }

    #[test]
    fn platform_cmd_windows() {
        let cmd = get_open_cmd(Platform::Windows, |_| false).unwrap();
        assert_eq!(cmd, vec!["cmd.exe", "/c", "start", ""]);
    }

    #[test]
    fn platform_cmd_linux_xdg_open() {
        let cmd = get_open_cmd(Platform::Unix, |p| p == "xdg-open").unwrap();
        assert_eq!(cmd, vec!["xdg-open"]);
    }

    #[test]
    fn platform_cmd_wsl_fallback_order() {
        let cmd = get_open_cmd(Platform::Unix, |p| p == "wslview" || p == "explorer.exe").unwrap();
        assert_eq!(cmd, vec!["wslview"]);

        let cmd = get_open_cmd(Platform::Unix, |p| p == "explorer.exe").unwrap();
        assert_eq!(cmd, vec!["explorer.exe"]);

        let cmd = get_open_cmd(Platform::Unix, |p| p == "lemonade").unwrap();
        assert_eq!(cmd, vec!["lemonade", "open"]);
    }

    #[test]
    fn platform_cmd_none_found_returns_error() {
        let err = get_open_cmd(Platform::Unix, |_| false).unwrap_err();
        assert_eq!(err, NO_HANDLER_ERR);
    }

    #[test]
    fn build_command_suppresses_stdio_only_for_xdg_open() {
        let xdg = build_open_command(
            "https://neovim.io/",
            &OpenOpts::default(),
            Platform::Unix,
            mock_env,
            |p| p == "xdg-open",
        )
        .unwrap();
        assert_eq!(xdg.argv, vec!["xdg-open", "https://neovim.io/"]);
        assert!(xdg.detach);
        assert!(xdg.suppress_stdio);

        let mac = build_open_command(
            "https://neovim.io/",
            &OpenOpts::default(),
            Platform::MacOs,
            mock_env,
            |_| false,
        )
        .unwrap();
        assert_eq!(mac.argv, vec!["open", "https://neovim.io/"]);
        assert!(mac.detach);
        assert!(!mac.suppress_stdio);
    }

    #[test]
    fn build_command_custom_cmd_override() {
        let opts = OpenOpts {
            cmd: Some(vec!["osurl".to_string(), "--browser".to_string()]),
        };
        let cmd = build_open_command(
            "gh#neovim/neovim!29490",
            &opts,
            Platform::Unix,
            mock_env,
            |_| false,
        )
        .unwrap();
        assert_eq!(
            cmd.argv,
            vec!["osurl", "--browser", "gh#neovim/neovim!29490"]
        );
        assert!(cmd.detach);
        assert!(!cmd.suppress_stdio);
    }

    #[test]
    fn normalize_expands_tilde_and_env_vars() {
        assert_eq!(
            normalize_target("~/docs/file.md", mock_env),
            "/Users/alice/docs/file.md"
        );
        assert_eq!(normalize_target("~", mock_env), "/Users/alice");
        assert_eq!(
            normalize_target("$VIMRUNTIME/doc/index.txt", mock_env),
            "/usr/local/share/nvim/runtime/doc/index.txt"
        );
        assert_eq!(
            normalize_target("~/${PROJECT}/README.md", mock_env),
            "/Users/alice/rust-neovim/README.md"
        );
        assert_eq!(
            normalize_target("$UNKNOWN_VAR/foo", mock_env),
            "$UNKNOWN_VAR/foo"
        );
    }

    #[test]
    fn normalize_leaves_uris_untouched() {
        assert!(is_uri("https://neovim.io/"));
        assert!(is_uri("mailto:dev@neovim.io"));
        assert!(!is_uri("~/path/to/file"));
        assert_eq!(
            normalize_target("https://example.com/$VIMRUNTIME", mock_env),
            "https://example.com/$VIMRUNTIME"
        );
    }

    #[test]
    fn extract_urls_preserves_balanced_parens_and_brackets() {
        let line = "See (https://en.wikipedia.org/wiki/Rust_(programming_language)) and [https://example.com/a[1]].";
        let urls = extract_urls_from_line(line);
        assert_eq!(urls.len(), 2);
        assert_eq!(
            urls[0].url,
            "https://en.wikipedia.org/wiki/Rust_(programming_language)"
        );
        assert_eq!(urls[1].url, "https://example.com/a[1]");
    }

    #[test]
    fn extract_urls_trims_trailing_punctuation_and_markdown_link() {
        let line = "Check [Neovim](https://neovim.io/doc/user/), or mailto:user@example.com.";
        let urls = extract_urls_from_line(line);
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0].url, "https://neovim.io/doc/user/");
        assert_eq!(urls[1].url, "mailto:user@example.com");
    }

    #[test]
    fn get_urls_at_prefers_extra_urls_then_url_then_cfile() {
        let line = "open https://neovim.io/ or ./notes.md";
        assert_eq!(
            get_urls_at(line, 10, &["https://lsp.example/doc".to_string()]),
            vec!["https://lsp.example/doc"]
        );
        assert_eq!(get_urls_at(line, 10, &[]), vec!["https://neovim.io/"]);
        assert_eq!(get_urls_at(line, 30, &[]), vec!["./notes.md"]);
    }
}
