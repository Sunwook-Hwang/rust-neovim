//! Rust port of `upstream/neovim/runtime/lua/vim/filetype.lua`.
//!
//! Provides the full 7-step Neovim filetype detection registry (`FiletypeRegistry`),
//! pure-Rust Lua pattern engine (`lua_pat`), content & ambiguous-extension detectors
//! (`detect`), option cache (`options`), and generated static tables (`tables`).

pub mod detect;
pub mod lua_pat;
pub mod options;
#[cfg(feature = "steel")]
pub(crate) mod steel;
pub mod tables;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use detect::{PatternRule, RuleAction, SeqStep};

/// Typed global or buffer variable value used by filetype detectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalVal {
    Str(String),
    Int(i64),
    Bool(bool),
}

impl GlobalVal {
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Int(_) | Self::Str(_) => true,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn into_string(self) -> Option<String> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// Side effect returned alongside a detected filetype (corresponding to the
/// `on_detect(bufnr)` closure in `vim.filetype.match`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BufferEffect {
    SetBufVar { name: String, value: GlobalVal },
    UnsetBufVar { name: String },
    CallModula2SetDialect { dialect: String, extension: String },
}

/// Result of [`FiletypeRegistry::match_filetype`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiletypeMatch {
    pub filetype: String,
    pub effects: Vec<BufferEffect>,
    pub is_fallback: bool,
}

/// Read-only view of buffer lines (1-based indexing matching `vim.filetype._getline`).
pub trait BufferLines {
    /// Total number of lines in the buffer.
    fn line_count(&self) -> usize;

    /// Returns a single line. Positive `lnum` is 1-based; negative `lnum` counts
    /// from the end (`-1` is the last line).
    fn get_line(&self, lnum: isize) -> Option<String>;

    /// Returns an inclusive 1-based range `[start, end]`, or `[start, line_count]` if `end` is `None`.
    fn get_lines(&self, start_1based: usize, end_1based: Option<usize>) -> Vec<String> {
        let count = self.line_count();
        if count == 0 || start_1based == 0 || start_1based > count {
            return Vec::new();
        }
        let end = end_1based.unwrap_or(count).min(count);
        if end < start_1based {
            return Vec::new();
        }
        (start_1based..=end)
            .filter_map(|i| self.get_line(i as isize))
            .collect()
    }
}

impl BufferLines for &[String] {
    fn line_count(&self) -> usize {
        self.len()
    }

    fn get_line(&self, lnum: isize) -> Option<String> {
        let idx = resolve_lnum(self.len(), lnum)?;
        self.get(idx).cloned()
    }
}

impl BufferLines for Vec<String> {
    fn line_count(&self) -> usize {
        self.len()
    }

    fn get_line(&self, lnum: isize) -> Option<String> {
        self.as_slice().get_line(lnum)
    }
}

impl BufferLines for &[&str] {
    fn line_count(&self) -> usize {
        self.len()
    }

    fn get_line(&self, lnum: isize) -> Option<String> {
        let idx = resolve_lnum(self.len(), lnum)?;
        self.get(idx).map(|s| (*s).to_owned())
    }
}

impl<const N: usize> BufferLines for [&str; N] {
    fn line_count(&self) -> usize {
        N
    }

    fn get_line(&self, lnum: isize) -> Option<String> {
        let idx = resolve_lnum(N, lnum)?;
        self.get(idx).map(|s| (*s).to_owned())
    }
}

fn resolve_lnum(len: usize, lnum: isize) -> Option<usize> {
    if len == 0 || lnum == 0 {
        return None;
    }
    if lnum > 0 {
        let idx = (lnum - 1) as usize;
        (idx < len).then_some(idx)
    } else {
        let offset = lnum.unsigned_abs();
        (offset <= len).then(|| len - offset)
    }
}

/// Host environment callbacks required during filetype detection.
pub trait FiletypeHost {
    fn get_global(&self, _name: &str) -> Option<GlobalVal> {
        None
    }

    fn get_buf_var(&self, _name: &str) -> Option<GlobalVal> {
        None
    }

    fn get_env(&self, _name: &str) -> Option<String> {
        None
    }

    fn shell_option(&self) -> String {
        String::new()
    }

    fn did_filetype(&self) -> bool {
        false
    }

    fn abspath(&self, path: &str) -> String {
        path.to_owned()
    }

    fn fs_stat_exists(&self, _path: &str) -> bool {
        false
    }

    fn is_executable(&self, _path: &str) -> bool {
        false
    }

    fn is_readable(&self, _path: &str) -> bool {
        false
    }

    fn read_file(&self, _path: &str) -> Option<Vec<String>> {
        None
    }

    fn dir_has_extension(&self, _dir: &str, _ext: &str, _max_depth: usize) -> bool {
        false
    }

    /// Evaluates a Vim regex (used for `g:ft_ignore_pat` in `starsetf` and `detect.shell`).
    /// Defaults to Lua pattern matching when no Vim regex engine is attached.
    fn vim_regex_match(&self, pattern: &str, text: &str) -> bool {
        lua_pat::find(text, pattern).is_some()
    }
}

/// Default no-op host useful for pure filename/content detection and tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultFiletypeHost;

impl FiletypeHost for DefaultFiletypeHost {}

/// User callback signature for dynamic rules registered via [`FiletypeRegistry::add_rules`].
pub type UserRuleFn = Arc<
    dyn Fn(&str, Option<&dyn BufferLines>, &[String], &dyn FiletypeHost) -> Option<FiletypeMatch>
        + Send
        + Sync,
>;

/// A user-registered filetype rule (static string or callback).
#[derive(Clone)]
pub enum UserRule {
    Static(String),
    Fn(UserRuleFn),
}

/// A user-registered pattern rule with priority.
#[derive(Clone)]
pub struct UserPatternRule {
    pub pattern: String,
    pub rule: UserRule,
    pub priority: i32,
}

/// Batch of user rules passed to [`FiletypeRegistry::add_rules`].
#[derive(Default, Clone)]
pub struct AddRulesSpec {
    pub extension: Vec<(String, UserRule)>,
    pub filename: Vec<(String, UserRule)>,
    pub pattern: Vec<UserPatternRule>,
}

#[derive(Clone)]
struct CompiledUserPattern {
    pattern: String,
    has_env: bool,
    has_slash: bool,
    rule: UserRule,
    priority: i32,
    order: usize,
}

/// Stateful filetype detection registry combining static built-in tables with
/// user-registered overrides from `vim.filetype.add()`.
#[derive(Default, Clone)]
pub struct FiletypeRegistry {
    user_extension: HashMap<String, UserRule>,
    user_filename: HashMap<String, UserRule>,
    user_pattern_pos: Vec<CompiledUserPattern>,
    user_pattern_neg: Vec<CompiledUserPattern>,
    next_user_order: usize,
}

impl FiletypeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers new filetype rules (mirrors `vim.filetype.add()`).
    pub fn add_rules(&mut self, spec: AddRulesSpec, host: &dyn FiletypeHost) {
        for (ext, rule) in spec.extension {
            self.user_extension.insert(ext, rule);
        }
        for (fname, rule) in spec.filename {
            let norm = normalize_path(&fname, false, host);
            self.user_filename.insert(norm, rule);
        }
        if !spec.pattern.is_empty() {
            for pat_rule in spec.pattern {
                // User patterns are implicitly anchored (`^...$`) as in filetype.lua L3020.
                let anchored = format!("^{}$", normalize_path(&pat_rule.pattern, true, host));
                let has_env = lua_pat::find(&anchored, "%$%b{}").is_some();
                let has_slash = anchored.contains('/');
                let compiled = CompiledUserPattern {
                    pattern: anchored.clone(),
                    has_env,
                    has_slash,
                    rule: pat_rule.rule,
                    priority: pat_rule.priority,
                    order: self.next_user_order,
                };
                self.next_user_order += 1;

                // Replace any existing user pattern with the same anchored key.
                self.user_pattern_pos.retain(|p| p.pattern != anchored);
                self.user_pattern_neg.retain(|p| p.pattern != anchored);

                if compiled.priority >= 0 {
                    self.user_pattern_pos.push(compiled);
                } else {
                    self.user_pattern_neg.push(compiled);
                }
            }
            self.user_pattern_pos
                .sort_unstable_by(|a, b| b.priority.cmp(&a.priority).then(a.order.cmp(&b.order)));
            self.user_pattern_neg
                .sort_unstable_by(|a, b| b.priority.cmp(&a.priority).then(a.order.cmp(&b.order)));
        }
    }

    /// Runs the 7-step Neovim filetype detection algorithm (`filetype.lua` L3219-3308).
    pub fn match_filetype(
        &self,
        path: Option<&str>,
        buf_lines: Option<&dyn BufferLines>,
        host: &dyn FiletypeHost,
    ) -> Option<FiletypeMatch> {
        if let Some(raw_name) = path {
            let name = normalize_path(raw_name, false, host);
            let abs = normalize_path(&host.abspath(&name), false, host);

            // Step 1: Full path in `filename`
            if let Some(m) = self.match_filename_key(&abs, &abs, buf_lines, host) {
                return Some(m);
            }

            let tail = name.rsplit('/').next().unwrap_or(&name);

            // Step 2: Basename in `filename`
            if let Some(m) = self.match_filename_key(tail, &abs, buf_lines, host) {
                return Some(m);
            }

            // Step 3: Patterns with non-negative priority
            let mut parent_cache = vec![None; tables::PATTERN_PARENTS.len()];
            if let Some(m) = self.match_patterns(
                &name,
                &abs,
                tail,
                tables::PATTERN_POS,
                &self.user_pattern_pos,
                &mut parent_cache,
                buf_lines,
                host,
            ) {
                return Some(m);
            }

            // Step 4: Extension lookup (`name:match('%.([^.]-)$') or ''`)
            let ext = lua_pat::match_first(&name, "%.([^.]-)$").unwrap_or_default();
            if let Some(m) = self.match_extension_key(&ext, &abs, buf_lines, host) {
                return Some(m);
            }

            // Step 5: Patterns with negative priority
            if let Some(m) = self.match_patterns(
                &name,
                &abs,
                tail,
                tables::PATTERN_NEG,
                &self.user_pattern_neg,
                &mut parent_cache,
                buf_lines,
                host,
            ) {
                return Some(m);
            }
        }

        // Step 6: Content-based detection (`detect.match_contents`)
        if let Some(buf) = buf_lines {
            let count = buf.line_count();
            let contents = if count > 101 {
                let mut lines = buf.get_lines(1, Some(100));
                if let Some(last) = buf.get_line(-1) {
                    lines.push(last);
                }
                lines
            } else {
                buf.get_lines(1, None)
            };

            let is_empty_buf =
                contents.is_empty() || (contents.len() == 1 && contents[0].is_empty());
            if !is_empty_buf {
                let norm_name = path.map(|p| normalize_path(p, false, host));
                let matched =
                    detect::match_contents(&contents, norm_name.as_deref(), host, |ext| {
                        let p = norm_name.as_deref().unwrap_or("");
                        self.match_extension_key(ext, p, Some(buf), host)
                    });
                if matched.is_some() {
                    return matched;
                }
            }
        }

        // Step 7: Generic `conf` fallback
        if let (Some(raw_name), Some(buf)) = (path, buf_lines) {
            let name = normalize_path(raw_name, false, host);
            if let Some(mut m) = detect::detect_conf(&name, Some(buf), host) {
                m.is_fallback = true;
                return Some(m);
            }
        }

        None
    }

    /// Matches only user-registered rules (`filetype.add` extension, filename,
    /// and pattern entries), skipping built-in tables and content fallback.
    #[cfg(feature = "steel")]
    pub fn match_user_filetype(
        &self,
        filename: Option<&str>,
        buf_lines: Option<&dyn BufferLines>,
        host: &dyn FiletypeHost,
    ) -> Option<FiletypeMatch> {
        let raw_name = filename.filter(|s| !s.is_empty())?;
        let abs = normalize_path(raw_name, false, host);
        let name = abs.clone();

        if let Some(user_rule) = self.user_filename.get(&abs)
            && let Some(m) = dispatch_user_rule(user_rule, &abs, buf_lines, &[], host)
        {
            return Some(m);
        }

        let tail = name.rsplit('/').next().unwrap_or(&name);
        if let Some(user_rule) = self.user_filename.get(tail)
            && let Some(m) = dispatch_user_rule(user_rule, &abs, buf_lines, &[], host)
        {
            return Some(m);
        }

        let mut parent_cache = vec![None; tables::PATTERN_PARENTS.len()];
        if let Some(m) = self.match_patterns(
            &name,
            &abs,
            tail,
            &[],
            &self.user_pattern_pos,
            &mut parent_cache,
            buf_lines,
            host,
        ) {
            return Some(m);
        }

        let ext = lua_pat::match_first(&name, "%.([^.]-)$").unwrap_or_default();
        if let Some(user_rule) = self.user_extension.get(&ext)
            && let Some(m) = dispatch_user_rule(user_rule, &abs, buf_lines, &[], host)
        {
            return Some(m);
        }

        self.match_patterns(
            &name,
            &abs,
            tail,
            &[],
            &self.user_pattern_neg,
            &mut parent_cache,
            buf_lines,
            host,
        )
    }

    /// Collects all known static filetype names from built-in tables, user rules,
    /// and any extra runtime completions.
    pub fn known_filetypes(&self, extra_completions: &[String]) -> BTreeSet<String> {
        let mut known = BTreeSet::new();
        for ft in extra_completions {
            known.insert(ft.clone());
        }
        let mut collect_action = |action: RuleAction| match action {
            RuleAction::Static(ft) | RuleAction::StarSetfStatic(ft) => {
                known.insert(ft.to_owned());
            }
            RuleAction::Line1 {
                on_match, on_miss, ..
            } => {
                if let Some(ft) = on_match {
                    known.insert(ft.to_owned());
                }
                if let Some(ft) = on_miss {
                    known.insert(ft.to_owned());
                }
            }
            RuleAction::Seq(steps) => {
                for step in steps {
                    if let SeqStep::Static(ft) = step {
                        known.insert((*ft).to_owned());
                    }
                }
            }
            RuleAction::Detect(_) | RuleAction::StarSetfDetect(_) | RuleAction::NoExt => {}
        };

        for (_, action) in tables::EXTENSION_RULES {
            collect_action(*action);
        }
        for (_, action) in tables::FILENAME_RULES {
            collect_action(*action);
        }
        for rule in tables::PATTERN_POS.iter().chain(tables::PATTERN_NEG.iter()) {
            collect_action(rule.action);
        }
        for rule in self
            .user_extension
            .values()
            .chain(self.user_filename.values())
        {
            if let UserRule::Static(ft) = rule {
                known.insert(ft.clone());
            }
        }
        for pat in self
            .user_pattern_pos
            .iter()
            .chain(self.user_pattern_neg.iter())
        {
            if let UserRule::Static(ft) = &pat.rule {
                known.insert(ft.clone());
            }
        }
        known
    }

    fn match_filename_key(
        &self,
        key: &str,
        abs_path: &str,
        buf: Option<&dyn BufferLines>,
        host: &dyn FiletypeHost,
    ) -> Option<FiletypeMatch> {
        if let Some(user_rule) = self.user_filename.get(key) {
            return dispatch_user_rule(user_rule, abs_path, buf, &[], host);
        }
        if let Ok(idx) = tables::FILENAME_RULES.binary_search_by_key(&key, |(k, _)| *k) {
            return self.dispatch_action(tables::FILENAME_RULES[idx].1, abs_path, buf, host);
        }
        None
    }

    fn match_extension_key(
        &self,
        ext: &str,
        abs_path: &str,
        buf: Option<&dyn BufferLines>,
        host: &dyn FiletypeHost,
    ) -> Option<FiletypeMatch> {
        if let Some(user_rule) = self.user_extension.get(ext) {
            return dispatch_user_rule(user_rule, abs_path, buf, &[], host);
        }
        if let Ok(idx) = tables::EXTENSION_RULES.binary_search_by_key(&ext, |(k, _)| *k) {
            return self.dispatch_action(tables::EXTENSION_RULES[idx].1, abs_path, buf, host);
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn match_patterns(
        &self,
        name: &str,
        abs_path: &str,
        tail: &str,
        builtin: &[PatternRule],
        user: &[CompiledUserPattern],
        parent_cache: &mut [Option<bool>],
        buf: Option<&dyn BufferLines>,
        host: &dyn FiletypeHost,
    ) -> Option<FiletypeMatch> {
        // Merge-walk `user` and `builtin` in descending priority order (user wins ties).
        let mut bi = 0usize;
        let mut ui = 0usize;

        while bi < builtin.len() || ui < user.len() {
            let take_user = match (user.get(ui), builtin.get(bi)) {
                (Some(u), Some(b)) => u.priority >= b.priority,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };

            if take_user {
                let u = &user[ui];
                ui += 1;
                let mut caps = None;
                if match_single_pattern(
                    name,
                    abs_path,
                    tail,
                    &u.pattern,
                    u.has_env,
                    u.has_slash,
                    false,
                    host,
                    &mut |hay, pat| {
                        caps = lua_pat::captures(hay, pat);
                        caps.is_some()
                    },
                ) && let Some(m) =
                    dispatch_user_rule(&u.rule, abs_path, buf, caps.as_deref().unwrap_or(&[]), host)
                {
                    return Some(m);
                }
            } else {
                let b = &builtin[bi];
                bi += 1;
                let pidx = b.parent_idx as usize;
                let parent_matched = match parent_cache[pidx] {
                    Some(v) => v,
                    None => {
                        let parent = &tables::PATTERN_PARENTS[pidx];
                        let matched = match_single_pattern(
                            name,
                            abs_path,
                            tail,
                            parent.pattern,
                            parent.has_env,
                            parent.has_slash,
                            true,
                            host,
                            &mut builtin_pattern_hits,
                        );
                        parent_cache[pidx] = Some(matched);
                        matched
                    }
                };
                if parent_matched
                    && match_single_pattern(
                        name,
                        abs_path,
                        tail,
                        b.pattern,
                        b.has_env,
                        b.has_slash,
                        false,
                        host,
                        &mut builtin_pattern_hits,
                    )
                    && let Some(m) = self.dispatch_action(b.action, abs_path, buf, host)
                {
                    return Some(m);
                }
            }
        }
        None
    }

    fn dispatch_action(
        &self,
        action: RuleAction,
        path: &str,
        buf: Option<&dyn BufferLines>,
        host: &dyn FiletypeHost,
    ) -> Option<FiletypeMatch> {
        match action {
            RuleAction::Static(ft) => Some(FiletypeMatch {
                filetype: ft.to_owned(),
                effects: Vec::new(),
                is_fallback: false,
            }),
            RuleAction::Detect(func) => detect::dispatch_detect(func, path, buf, host, self),
            RuleAction::NoExt => detect::detect_noext(path, buf, host, self),
            RuleAction::Line1 {
                pat,
                on_match,
                on_miss,
            } => {
                let line1 = buf.and_then(|b| b.get_line(1)).unwrap_or_default();
                let chosen = if lua_pat::find(&line1, pat).is_some() {
                    on_match
                } else {
                    on_miss
                };
                chosen.map(|ft| FiletypeMatch {
                    filetype: ft.to_owned(),
                    effects: Vec::new(),
                    is_fallback: false,
                })
            }
            RuleAction::Seq(steps) => {
                for step in steps {
                    match *step {
                        SeqStep::Static(ft) => {
                            return Some(FiletypeMatch {
                                filetype: ft.to_owned(),
                                effects: Vec::new(),
                                is_fallback: false,
                            });
                        }
                        SeqStep::Detect(func) => {
                            if let Some(m) = detect::dispatch_detect(func, path, buf, host, self) {
                                return Some(m);
                            }
                        }
                    }
                }
                None
            }
            RuleAction::StarSetfStatic(ft) => {
                if is_ignored_by_ft_ignore_pat(path, host) {
                    return None;
                }
                Some(FiletypeMatch {
                    filetype: ft.to_owned(),
                    effects: Vec::new(),
                    is_fallback: false,
                })
            }
            RuleAction::StarSetfDetect(func) => {
                let res = detect::dispatch_detect(func, path, buf, host, self)?;
                if is_ignored_by_ft_ignore_pat(path, host) {
                    return None;
                }
                Some(res)
            }
        }
    }
}

fn dispatch_user_rule(
    rule: &UserRule,
    path: &str,
    buf: Option<&dyn BufferLines>,
    captures: &[String],
    host: &dyn FiletypeHost,
) -> Option<FiletypeMatch> {
    match rule {
        UserRule::Static(ft) => Some(FiletypeMatch {
            filetype: ft.clone(),
            effects: Vec::new(),
            is_fallback: false,
        }),
        UserRule::Fn(func) => func(path, buf, captures, host),
    }
}

fn is_ignored_by_ft_ignore_pat(path: &str, host: &dyn FiletypeHost) -> bool {
    match host.get_global("ft_ignore_pat") {
        Some(GlobalVal::Str(pat)) if !pat.is_empty() => host.vim_regex_match(&pat, path),
        _ => false,
    }
}

fn normalize_path(path: &str, as_pattern: bool, host: &dyn FiletypeHost) -> String {
    let normal = path.replace('\\', "/");
    if let Some(rest) = normal.strip_prefix('~')
        && let Some(home) = host.get_env("HOME")
    {
        let home_norm = home.replace('\\', "/");
        if as_pattern {
            return format!("{}{rest}", lua_pat::pesc(&home_norm));
        }
        return format!("{home_norm}{rest}");
    }
    normal
}

fn expand_envvar_pattern(pat: &str, host: &dyn FiletypeHost) -> Option<String> {
    let mut missing = false;
    let expanded = lua_pat::gsub_with(pat, "%${(%S-)}", None, |_whole, caps| {
        let var = caps.first().map(String::as_str).unwrap_or("");
        match host.get_env(var) {
            Some(val) => lua_pat::pesc(&val),
            None => {
                missing = true;
                String::new()
            }
        }
    });
    if missing { None } else { Some(expanded) }
}

/// A `${VAR}` pattern with the env values it was last expanded with (RS-032).
struct EnvPattern {
    pat: String,
    vars: Vec<String>,
    vals: Option<Vec<Option<String>>>,
    expanded: Option<String>,
}

thread_local! {
    static ENV_PATTERNS: RefCell<Vec<EnvPattern>> = const { RefCell::new(Vec::new()) };
}

/// [`expand_envvar_pattern`], redone only when the value of one of the pattern's variables
/// changed since the last call for that pattern. `host.get_env` does not re-enter filetype
/// detection, so the cache stays borrowed across it.
fn expand_envvar_pattern_cached(pat: &str, host: &dyn FiletypeHost) -> Option<String> {
    ENV_PATTERNS.with_borrow_mut(|cache| {
        let idx = cache.iter().position(|e| e.pat == pat).unwrap_or_else(|| {
            let mut vars = Vec::new();
            lua_pat::gsub_with(pat, "%${(%S-)}", None, |_whole, caps| {
                vars.push(caps.first().cloned().unwrap_or_default());
                String::new()
            });
            cache.push(EnvPattern {
                pat: pat.to_owned(),
                vars,
                vals: None,
                expanded: None,
            });
            cache.len() - 1
        });
        let e = &mut cache[idx];
        let vals: Vec<Option<String>> = e.vars.iter().map(|v| host.get_env(v)).collect();
        if e.vals.as_ref() != Some(&vals) {
            e.expanded = expand_envvar_pattern(pat, host);
            e.vals = Some(vals);
        }
        e.expanded.clone()
    })
}

static LITERAL_CHECKS: AtomicU64 = AtomicU64::new(0);
static INTERPRETED_CHECKS: AtomicU64 = AtomicU64::new(0);

/// Writes the RS-032 pattern-check counters to `RVI_FILETYPE_STATS_PATH`.
#[cfg(feature = "steel")]
pub fn dump_filetype_stats() {
    if let Ok(path) = std::env::var("RVI_FILETYPE_STATS_PATH")
        && !path.is_empty()
    {
        let literal = LITERAL_CHECKS.load(Ordering::Relaxed);
        let interp = INTERPRETED_CHECKS.load(Ordering::Relaxed);
        let _ = std::fs::write(
            &path,
            format!("{{\"literal_checks\":{literal},\"interpreted_checks\":{interp}}}\n"),
        );
    }
}

/// Whether a built-in rule pattern matches one candidate. Built-in rules never read captures,
/// so literal patterns skip the interpreter and nothing is allocated.
fn builtin_pattern_hits(hay: &str, pat: &str) -> bool {
    match lua_pat::literal_find(hay, pat) {
        Some(hit) => {
            LITERAL_CHECKS.fetch_add(1, Ordering::Relaxed);
            hit
        }
        None => {
            INTERPRETED_CHECKS.fetch_add(1, Ordering::Relaxed);
            lua_pat::find(hay, pat).is_some()
        }
    }
}

/// Runs `matcher` over the candidate strings in `filetype.lua` `match_pattern` order, after
/// `${VAR}` expansion.
#[allow(clippy::too_many_arguments)]
fn match_single_pattern(
    name: &str,
    abs_path: &str,
    tail: &str,
    pat: &str,
    has_env: bool,
    mut has_slash: bool,
    try_all_candidates: bool,
    host: &dyn FiletypeHost,
    matcher: &mut dyn FnMut(&str, &str) -> bool,
) -> bool {
    let expanded_owned;
    let effective_pat = if has_env {
        let Some(expanded) = expand_envvar_pattern_cached(pat, host) else {
            return false;
        };
        expanded_owned = expanded;
        has_slash = has_slash || expanded_owned.contains('/');
        expanded_owned.as_str()
    } else {
        pat
    };

    if try_all_candidates {
        return matcher(abs_path, effective_pat)
            || matcher(name, effective_pat)
            || matcher(tail, effective_pat);
    }

    if has_slash {
        return matcher(name, effective_pat) || matcher(abs_path, effective_pat);
    }

    matcher(tail, effective_pat)
}

#[cfg(test)]
mod tests;
