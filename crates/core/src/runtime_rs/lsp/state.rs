//! Configs, enabled servers and running clients (`lsp.lua`).
//!
//! One thread-local [`LspState`] owns everything. Closures handed to the
//! loop capture a `ClientId` or `Bufnr` only and re-enter through `with`.
//! Rule: never hold the state borrow while calling a user callback, firing
//! an autocmd, or calling an [`EditorPort`] method that can fire one. The
//! read-only port queries (`buf_*`, `cwd`, `current_buf`) may be called
//! under the borrow; they must not re-enter this module.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use super::ClientId;
use super::client::{
    BufDoc, Client, ClientConfig, Command, Handler, HandlerContext, HandlerOutcome, Reply,
    RequestInfo, RequestKind, ReuseClient, RootDir, RootMarkers, StopMode, uri_from_bufname,
    validate_encoding,
};
use super::json::Json;
use super::rpc::{
    ClientErrorKind, INTERNAL_ERROR, Incoming, METHOD_NOT_FOUND, RequestId, ResponseError,
};
use super::transport::{Cmd, ReadEvent, SpawnSpec, Spawner, Transport};
use crate::script::Object;

/// A buffer handle as the editor API numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Bufnr(pub(crate) i32);

/// `vim.log.levels`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LogLevel {
    Trace = 0,
    Debug = 1,
    Info = 2,
    Warn = 3,
    Error = 4,
    Off = 5,
}

pub(crate) type FormatChoice = Rc<dyn Fn(&Object) -> String>;
pub(crate) type Choose = Box<dyn FnOnce(Option<(Object, usize)>)>;

/// What the client needs from the editor. The real impl wraps the buffer
/// API, autocmds and D's loop; tests use a fake.
pub(crate) trait EditorPort {
    fn current_buf(&self) -> Bufnr;
    fn buf_is_valid(&self, buf: Bufnr) -> bool;
    fn buf_is_loaded(&self, buf: Bufnr) -> bool;
    /// `nvim_buf_get_name`: absolute path, a `scheme:` name, or "".
    fn buf_name(&self, buf: Bufnr) -> String;
    fn buf_lines(&self, buf: Bufnr) -> Vec<String>;
    /// The buffer's lines joined by `line_ending`, built without a line vector.
    fn buf_text(&self, buf: Bufnr, line_ending: &str) -> String {
        self.buf_lines(buf).join(line_ending)
    }
    /// Whether any autocmd is defined for `event` (events with none can skip
    /// building their data).
    fn has_autocmds(&self, _event: &str) -> bool {
        true
    }
    /// Reads 0-based `[start, end)` lines without copying the rest of the buffer.
    fn buf_lines_range(&self, buf: Bufnr, start: usize, end: usize) -> Vec<String> {
        let all = self.buf_lines(buf);
        let lo = start.min(all.len());
        let hi = end.min(all.len());
        if lo >= hi {
            Vec::new()
        } else {
            all[lo..hi].to_vec()
        }
    }
    /// Reads a single 0-based line without copying the rest of the buffer.
    fn buf_line(&self, buf: Bufnr, line_0based: usize) -> Option<String> {
        self.buf_lines_range(buf, line_0based, line_0based.saturating_add(1))
            .pop()
    }
    /// Borrows a sorted, deduplicated set of 0-based lines without allocating
    /// per-line `String`s on the native `memline` fast path.
    fn visit_buf_lines(&self, buf: Bufnr, lines_0based: &[u32], visit: &mut dyn FnMut(u32, &[u8])) {
        for &lnum in lines_0based {
            if let Some(line) = self.buf_line(buf, lnum as usize) {
                visit(lnum, line.as_bytes());
            }
        }
    }
    fn filetype(&self, buf: Bufnr) -> String;
    fn buftype(&self, buf: Bufnr) -> String;
    /// Line ending of `'fileformat'`: "\n", "\r\n" or "\r".
    fn line_ending(&self, buf: Bufnr) -> &'static str;
    /// `'eol'`.
    fn eol(&self, buf: Bufnr) -> bool;
    /// `is_empty_or_default(bufnr, option)` from `lsp.lua`.
    fn buf_option_is_empty_or_default(&self, _buf: Bufnr, _name: &str) -> bool {
        false
    }
    /// Sets a string buffer-local option via `nvim_set_option_value(name, value, { buf })`.
    fn set_buf_option_str(&self, _buf: Bufnr, _name: &str, _value: &str) {}
    /// Sets a buffer-local keymap if the buffer does not already define a buffer-local mapping for `(mode, lhs)`.
    fn set_buf_keymap_if_unmapped(
        &self,
        _buf: Bufnr,
        _mode: &str,
        _lhs: &str,
        _rhs: &str,
        _desc: &str,
    ) {
    }
    /// Batched version of [`set_buf_keymap_if_unmapped`] so `RealEditor` queries existing
    /// buffer keymaps once per distinct mode instead of once per mapping.
    fn set_buf_keymaps_if_unmapped(&self, buf: Bufnr, entries: &[(&str, &str, &str, &str)]) {
        for &(mode, lhs, rhs, desc) in entries {
            self.set_buf_keymap_if_unmapped(buf, mode, lhs, rhs, desc);
        }
    }
    fn cwd(&self) -> PathBuf;
    fn executable(&self, command: &str) -> bool;
    /// `stdpath('log')`.
    fn stdpath_log(&self) -> String;
    /// `nvim_exec_autocmds(event, { buf, modeline = false, data })`. May re-enter.
    fn exec_autocmds(&self, event: &str, buf: Option<Bufnr>, data: Json);
    fn exec_autocmds_pattern(&self, event: &str, pattern: Option<&str>, data: Json);
    fn create_namespace(&self, name: &str) -> u32;
    fn select(
        &self,
        items: Vec<Object>,
        prompt: &str,
        kind: &str,
        format: FormatChoice,
        on_choice: Choose,
    ) -> Result<(), String>;
    fn open_external(&self, uri: &str) -> Result<(), Option<String>>;
    fn redraw(&self);
    /// `vim.notify(msg, level)`; `None` passes a nil level. May re-enter.
    fn notify(&self, msg: &str, level: Option<LogLevel>);
    /// `vim.in_fast_event()`.
    fn in_fast_event(&self) -> bool;
    /// `nvim_echo({{msg}}, true, {err = true})`.
    fn echo_err(&self, msg: &str);
    /// `vim.schedule`.
    fn schedule(&self, f: Box<dyn FnOnce()>);
    /// `vim.defer_fn`.
    fn defer(&self, ms: u64, f: Box<dyn FnOnce()>);
    /// Creates (or deletes) the `nvim.lsp.enable` FileType autocmd, whose
    /// callback calls [`on_filetype`].
    fn set_enable_autocmd(&self, on: bool);
    /// `doautoall nvim.lsp.enable FileType` when `v:vim_did_enter` or
    /// `did_filetype()`; otherwise nothing.
    fn redo_filetype_autocmds(&self);
    /// `buf_attach` in `lsp.lua`: the `nvim.lsp.b_<buf>_save` BufWritePre /
    /// BufWritePost autocmds (calling [`on_buf_write_pre`] /
    /// [`on_buf_write_post`]) and an `nvim_buf_attach` listener with
    /// `utf_sizes` calling [`on_lines`], [`on_reload`] and [`on_buf_detach`].
    fn attach_buffer(&self, buf: Bufnr);
    fn attach_pull_diagnostics(&self, buf: Bufnr) -> Result<(), String>;
    /// A one-shot `uv` timer whose callback is `vim.schedule_wrap`ped.
    /// The returned closure stops and closes it.
    fn start_timer(&self, ms: u64, f: Box<dyn FnOnce()>) -> CancelTimer;
    /// `vim.wait(ms, cond, interval)`: `Ok(true)` when `cond` held,
    /// `Err(-1 | -2 | -3)` for timeout, interrupted, error.
    fn wait(&self, ms: u64, interval: u64, cond: &mut dyn FnMut() -> bool) -> Result<bool, i32>;
}

/// Stops and closes a timer from [`EditorPort::start_timer`].
pub(crate) type CancelTimer = Box<dyn FnOnce()>;

struct LspState {
    editor: Rc<dyn EditorPort>,
    spawner: Rc<dyn Spawner>,
    configs: BTreeMap<String, ClientConfig>,
    enabled: BTreeSet<String>,
    clients: BTreeMap<ClientId, Client>,
    client_index: u32,
    /// `vim.lsp.util.buf_versions`.
    buf_versions: HashMap<Bufnr, i64>,
    /// Overrides of `vim.lsp.handlers`.
    handlers: HashMap<String, Handler>,
    timer_generation: u64,
    /// `attached_buffers` of `lsp.lua`: buffers with listeners installed.
    listened: BTreeSet<Bufnr>,
    /// The `uri` each `buf_attach` captured.
    listened_uri: HashMap<Bufnr, String>,
    /// `vim.lsp.commands`.
    commands: HashMap<String, Command>,
}

thread_local! {
    static STATE: RefCell<Option<LspState>> = const { RefCell::new(None) };
}

/// Installs the editor and process seams. Replaces any previous state.
pub(crate) fn install(editor: Rc<dyn EditorPort>, spawner: Rc<dyn Spawner>) {
    let log_dir = editor.stdpath_log();
    mkdir_p(&log_dir);
    super::log::install(editor.clone(), joinpath(&log_dir, "lsp.log"));
    STATE.with(|s| {
        *s.borrow_mut() = Some(LspState {
            editor,
            spawner,
            configs: BTreeMap::new(),
            enabled: BTreeSet::new(),
            clients: BTreeMap::new(),
            client_index: 0,
            buf_versions: HashMap::new(),
            handlers: HashMap::new(),
            timer_generation: 0,
            listened: BTreeSet::new(),
            listened_uri: HashMap::new(),
            commands: HashMap::new(),
        });
    });
}

/// `vim.fn.mkdir(dir, 'p')`.
fn mkdir_p(dir: &str) {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o755);
    let _ = builder.create(dir);
}

/// `vim.fs.joinpath(a, b)`.
fn joinpath(a: &str, b: &str) -> String {
    let joined = [a, b]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("/");
    let joined = if cfg!(windows) {
        joined.replace('\\', "/")
    } else {
        joined
    };
    let mut out = String::with_capacity(joined.len());
    for c in joined.chars() {
        if c == '/' && out.ends_with('/') {
            continue;
        }
        out.push(c);
    }
    out
}

pub(crate) fn is_installed() -> bool {
    STATE.with_borrow(Option::is_some)
}

/// Whether the state is borrowed right now (a caller is inside `with`).
pub(crate) fn is_busy() -> bool {
    STATE.with(|s| s.try_borrow_mut().is_err())
}

fn with<R>(f: impl FnOnce(&mut LspState) -> R) -> R {
    STATE.with(|s| f(s.borrow_mut().as_mut().expect("lsp state is installed")))
}

fn with_client<R>(id: ClientId, f: impl FnOnce(&mut Client) -> R) -> Option<R> {
    with(|s| s.clients.get_mut(&id).map(f))
}

/// Read access to a client for the facade. `f` must not call out.
pub(crate) fn with_client_ref<R>(id: ClientId, f: impl FnOnce(&Client) -> R) -> Option<R> {
    with(|s| s.clients.get(&id).map(f))
}

pub(crate) fn record_progress(
    id: ClientId,
    mut params: Json,
    create: bool,
) -> Option<(Json, Option<String>)> {
    with_client(id, |c| {
        let mut kind = None;
        if !create && let Json::Object(fields) = &mut params {
            let token = fields
                .iter()
                .find(|(key, _)| key == "token")
                .map(|(_, token)| token.clone());
            if let (Some(token), Some((_, Json::Object(value)))) =
                (token, fields.iter_mut().find(|(key, _)| key == "value"))
            {
                kind = value
                    .iter()
                    .find(|(key, _)| key == "kind")
                    .and_then(|(_, value)| value.as_str())
                    .map(str::to_owned);
                let index = c.progress_titles.iter().position(|(key, _)| *key == token);
                if kind.as_deref() == Some("begin") {
                    if let Some(index) = index {
                        c.progress_titles.remove(index);
                    }
                    if let Some((_, title)) = value.iter().find(|(key, _)| key == "title") {
                        c.progress_titles.push((token, title.clone()));
                    }
                } else {
                    value.retain(|(key, _)| key != "title");
                    if let Some(index) = index {
                        let title = c.progress_titles[index].1.clone();
                        value.push(("title".into(), title));
                        if kind.as_deref() == Some("end") {
                            c.progress_titles.remove(index);
                        }
                    }
                }
            }
        }
        if c.progress.len() == 50 {
            c.progress.pop_front();
        }
        c.progress.push_back(params.clone());
        (params, kind)
    })
}

pub(crate) fn extend_completion_triggers(id: ClientId, chars: Vec<String>) -> Result<(), String> {
    with_client(id, |client| {
        let Json::Object(capabilities) = &mut client.server_capabilities else {
            return Err("missing completionProvider".into());
        };
        let provider = capabilities
            .iter_mut()
            .find(|(key, _)| key == "completionProvider");
        let Some((_, Json::Object(provider))) = provider else {
            return Err("missing completionProvider".into());
        };
        let triggers = match provider
            .iter()
            .position(|(key, _)| key == "triggerCharacters")
        {
            Some(index) => &mut provider[index].1,
            None => {
                provider.push(("triggerCharacters".into(), Json::Array(vec![])));
                &mut provider
                    .last_mut()
                    .expect("triggerCharacters just inserted")
                    .1
            }
        };
        let Json::Array(triggers) = triggers else {
            return Err("triggerCharacters must be an array".into());
        };
        for ch in chars.into_iter().map(Json::Str) {
            if !triggers.contains(&ch) {
                triggers.push(ch);
            }
        }
        Ok(())
    })
    .unwrap_or_else(|| Err("invalid client ID".into()))
}

pub(crate) fn editor() -> Rc<dyn EditorPort> {
    with(|s| s.editor.clone())
}

// ---------------------------------------------------------------- configs

fn validate_config_name(name: &str) -> Result<(), String> {
    if name != "*" && name.contains('*') {
        return Err("name: LSP config name cannot contain wildcard (\"*\")".to_string());
    }
    Ok(())
}

/// `vim.lsp.config(name, cfg)`: deep-extends the stored config.
pub(crate) fn config(name: &str, cfg: &ClientConfig) -> Result<(), String> {
    validate_config_name(name)?;
    with(|s| s.configs.entry(name.to_string()).or_default().extend(cfg));
    Ok(())
}

/// `vim.lsp.config[name]`: `'*'` defaults, then the named config.
/// Runtime-path `lsp/<name>.lua` configs are not consulted.
pub(crate) fn resolved_config(name: &str) -> Result<Option<ClientConfig>, String> {
    validate_config_name(name)?;
    Ok(with(|s| {
        let star = s.configs.get("*").cloned().unwrap_or_default();
        if name == "*" {
            return Some(star);
        }
        let own = s.configs.get(name)?;
        let mut resolved = star;
        resolved.extend(own);
        resolved.name = Some(name.to_string());
        Some(resolved)
    }))
}

pub(crate) fn is_enabled(name: &str) -> bool {
    with(|s| s.enabled.contains(name))
}

/// `vim.lsp.enable(names, enable)`.
pub(crate) fn enable(names: &[&str], enable: bool) -> Result<(), String> {
    for name in names {
        if name.contains('*') {
            return Err("LSP config name cannot contain wildcard (\"*\")".to_string());
        }
        if enable {
            resolved_config(name)?;
        }
    }
    let any_enabled = with(|s| {
        for name in names {
            if enable {
                s.enabled.insert(name.to_string());
            } else {
                s.enabled.remove(*name);
            }
        }
        !s.enabled.is_empty()
    });
    let ed = editor();
    ed.set_enable_autocmd(any_enabled);
    if enable {
        if any_enabled {
            ed.redo_filetype_autocmds();
        }
    } else {
        for name in names {
            let filter = ClientFilter {
                name: Some(name.to_string()),
                ..Default::default()
            };
            for id in get_clients(&filter) {
                let timeout = with_client(id, |c| c.exit_timeout);
                stop(id, timeout);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ConfigFilter {
    pub(crate) enabled: Option<bool>,
    pub(crate) filetype: Option<String>,
}

/// `vim.lsp.get_configs(filter)`, sorted by name.
pub(crate) fn get_configs(filter: &ConfigFilter) -> Vec<ClientConfig> {
    let names: Vec<String> = with(|s| {
        if filter.enabled == Some(true) {
            s.enabled.iter().cloned().collect()
        } else {
            s.configs.keys().filter(|n| *n != "*").cloned().collect()
        }
    });
    names
        .iter()
        .filter_map(|name| resolved_config(name).ok().flatten())
        .filter(|config| {
            let name = config.name.as_deref().unwrap_or_default();
            (filter.enabled != Some(false) || !is_enabled(name))
                && filter.filetype.as_ref().is_none_or(|ft| {
                    config
                        .filetypes
                        .as_ref()
                        .is_some_and(|fts| fts.contains(ft))
                })
        })
        .collect()
}

// ---------------------------------------------------------------- start

/// `can_start` (`lsp.lua`). Upstream also logs invalid configs to the LSP
/// log; there is no LSP log here yet.
fn can_start(buf: Bufnr, config: &ClientConfig) -> bool {
    let ed = editor();
    if let Some(filetypes) = &config.filetypes
        && !filetypes.contains(&ed.filetype(buf))
    {
        return false;
    }
    match &config.cmd {
        Some(Cmd::Argv(argv)) => argv.first().is_some_and(|c| ed.executable(c)),
        Some(Cmd::Connect(_)) => true,
        None => false,
    }
}

/// Lexical `vim.fs.normalize` of an absolute path.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `vim.fs.root(buf, markers)`.
pub(crate) fn fs_root(buf: Bufnr, markers: &RootMarkers) -> Option<String> {
    let ed = editor();
    let cwd = ed.cwd();
    let path = if ed.buftype(buf).is_empty() {
        PathBuf::from(ed.buf_name(buf))
    } else {
        cwd.clone()
    };
    let start = normalize(&cwd.join(path));
    for group in markers {
        for dir in start.ancestors() {
            for name in group {
                let candidate = dir.join(name);
                if candidate.exists() {
                    let parent = candidate.parent().unwrap_or(dir);
                    return Some(normalize(&cwd.join(parent)).to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

#[derive(Clone, Default)]
pub(crate) struct StartOpts {
    pub(crate) bufnr: Option<Bufnr>,
    pub(crate) reuse_client: Option<ReuseClient>,
    /// `attach = false` returns the client without attaching.
    pub(crate) no_attach: bool,
    pub(crate) silent: bool,
    pub(crate) root_markers: Option<RootMarkers>,
}

/// `reuse_client_default`.
fn reuse_client_default(id: ClientId, config: &ClientConfig) -> bool {
    with(|s| {
        let Some(client) = s.clients.get(&id) else {
            return false;
        };
        if Some(&client.name) != config.name.as_ref() || client.is_stopped() {
            return false;
        }
        let wanted = config.folders().unwrap_or_default();
        if wanted.is_empty() {
            return client.config.folders().unwrap_or_default().is_empty();
        }
        let have = client.workspace_folders.as_deref().unwrap_or_default();
        wanted.iter().all(|w| have.iter().any(|h| h.uri == w.uri))
    })
}

/// `vim.lsp.start(config, opts)`.
pub(crate) fn start(config: &ClientConfig, opts: &StartOpts) -> Option<ClientId> {
    let ed = editor();
    let buf = opts.bufnr.unwrap_or_else(|| ed.current_buf());
    let mut config = config.clone();
    if config.root_dir.is_none()
        && let Some(markers) = &opts.root_markers
    {
        config.root_dir = fs_root(buf, markers).map(RootDir::Path);
    }
    if config.root_dir.is_none()
        && config.workspace_folders.as_ref().is_none_or(Vec::is_empty)
        && config.workspace_required == Some(true)
    {
        return None;
    }
    let ids: Vec<ClientId> = with(|s| s.clients.keys().copied().collect());
    for id in ids {
        let reuse = match &opts.reuse_client {
            Some(reuse) => reuse(id, &config, buf),
            None => reuse_client_default(id, &config),
        };
        if reuse {
            if opts.no_attach {
                return Some(id);
            }
            return buf_attach_client(buf, id).then_some(id);
        }
    }
    let id = match create_and_init_client(config) {
        Ok(id) => id,
        Err(err) => {
            if !opts.silent {
                ed.notify(&err, Some(LogLevel::Warn));
            }
            return None;
        }
    };
    if opts.no_attach {
        return Some(id);
    }
    buf_attach_client(buf, id).then_some(id)
}

fn inspect_argv(argv: &[String]) -> String {
    let items: Vec<String> = argv.iter().map(|a| format!("{a:?}")).collect();
    format!("{{ {} }}", items.join(", "))
}

/// `Client.create` + `Client:initialize`.
fn create_and_init_client(config: ClientConfig) -> Result<ClientId, String> {
    if let Some(cwd) = &config.cmd_cwd
        && !cwd.is_dir()
    {
        return Err(format!(
            "cmd_cwd: expected directory, got {}",
            cwd.display()
        ));
    }
    let id = with(|s| {
        s.client_index += 1;
        ClientId(s.client_index)
    });
    validate_encoding(config.offset_encoding.as_deref())?;
    let transport: Box<dyn Transport> = match &config.cmd {
        Some(Cmd::Argv(argv)) => {
            let env = match &config.cmd_env {
                Some(Json::Object(map)) => Some(
                    map.iter()
                        .map(|(k, v)| {
                            (
                                k.clone(),
                                v.as_str().map_or_else(|| v.encode(), str::to_string),
                            )
                        })
                        .collect(),
                ),
                _ => None,
            };
            let spec = SpawnSpec {
                argv: argv.clone(),
                cwd: config.cmd_cwd.clone(),
                env,
                detached: config.detached.unwrap_or(!cfg!(windows)),
            };
            let spawner = with(|s| s.spawner.clone());
            spawner.spawn(id, &spec).map_err(|err| {
                let suffix = if err.contains("ENOENT") || err.contains("No such file") {
                    ". The language server is either not installed, missing from PATH, or not executable.".to_string()
                } else {
                    format!(" with error message: {err}")
                };
                format!(
                    "Spawning language server with cmd: `{}` failed{suffix}",
                    inspect_argv(argv)
                )
            })?
        }
        Some(Cmd::Connect(connect)) => connect(id)?,
        None => return Err("cmd: expected table, got nil".to_string()),
    };
    let client = Client::new(id, config, transport)?;
    with(|s| s.clients.insert(id, client));
    initialize(id);
    Ok(id)
}

/// `Client:initialize`.
fn initialize(id: ClientId) {
    let Some((params, before_init, config)) = with_client(id, |c| {
        (
            c.init_params(std::process::id(), env!("CARGO_PKG_VERSION")),
            c.config.before_init.clone(),
            c.config.clone(),
        )
    }) else {
        return;
    };
    let settings = match before_init.map(|callback| callback(&params, &config)) {
        Some(Ok(settings)) => settings,
        Some(Err(err)) => {
            write_error(
                id,
                ClientErrorKind::BeforeInitCallbackError,
                &Json::Str(err),
            );
            None
        }
        None => None,
    };
    with_client(id, |c| {
        if let Some(settings) = settings {
            c.config.settings = Some(settings.clone());
            c.settings = settings;
        }
        c.rpc_request("initialize", Some(params), Reply::Initialize)
    });
}

fn initialize_reply(id: ClientId, result: Result<Option<Json>, ResponseError>) {
    let result_json = result.clone().ok().flatten().unwrap_or(Json::Null);
    let outcome = with_client(id, |c| {
        c.on_initialize_result(result).map(|()| {
            let reattach: Vec<Bufnr> = c.attached_buffers.keys().copied().collect();
            (reattach, c.config.on_init.clone().unwrap_or_default())
        })
    });
    let (reattach, on_init) = match outcome {
        Some(Ok(v)) => v,
        Some(Err(err)) => {
            return on_error(
                id,
                ClientErrorKind::ServerResultCallbackError,
                &Json::Str(err),
            );
        }
        None => return,
    };
    for cb in on_init {
        if let Err(err) = cb(id, &result_json) {
            write_error(id, ClientErrorKind::OnInitCallbackError, &Json::Str(err));
        }
    }
    for buf in reattach {
        if with_client(id, |c| c.attached_buffers.contains_key(&buf)) == Some(true) {
            client_on_attach(id, buf);
        }
    }
}

// ---------------------------------------------------------------- attach

#[path = "state_attach.rs"]
mod attach;
pub(crate) use attach::*;

// ---------------------------------------------------------------- queries

#[derive(Clone, Debug, Default)]
pub(crate) struct ClientFilter {
    pub(crate) id: Option<ClientId>,
    pub(crate) bufnr: Option<Bufnr>,
    pub(crate) name: Option<String>,
    pub(crate) method: Option<String>,
    /// `_uninitialized = true`.
    pub(crate) uninitialized: bool,
}

/// `vim.lsp.get_clients(filter)`, in id order.
pub(crate) fn get_clients(filter: &ClientFilter) -> Vec<ClientId> {
    let candidates: Vec<ClientId> = with(|s| {
        s.clients
            .values()
            .filter(|c| {
                filter.id.is_none_or(|id| c.id == id)
                    && filter
                        .bufnr
                        .is_none_or(|b| c.attached_buffers.contains_key(&b))
                    && filter.name.as_ref().is_none_or(|n| *n == c.name)
                    && (filter.uninitialized || c.initialized)
            })
            .map(|c| c.id)
            .collect()
    });
    match &filter.method {
        Some(method) => candidates
            .into_iter()
            .filter(|id| supports_method(*id, method, filter.bufnr))
            .collect(),
        None => candidates,
    }
}

pub(crate) fn get_client_by_id(id: ClientId) -> Option<ClientId> {
    with(|s| s.clients.contains_key(&id).then_some(id))
}

/// `Client:supports_method(method, bufnr)`.
pub(crate) fn supports_method(id: ClientId, method: &str, bufnr: Option<Bufnr>) -> bool {
    let buf = bufnr.unwrap_or_else(|| editor().current_buf());
    let doc = buf_doc(id, buf);
    with_client(id, |c| c.supports_method(method, &doc)) == Some(true)
}

pub(crate) fn is_stopped(id: ClientId) -> bool {
    with_client(id, |c| c.is_stopped()).unwrap_or(true)
}

/// Overrides (or restores) a `vim.lsp.handlers` entry.
pub(crate) fn set_handler(method: &str, handler: Option<Handler>) {
    with(|s| match handler {
        Some(h) => s.handlers.insert(method.to_string(), h),
        None => s.handlers.remove(method),
    });
}

/// `client.handlers[method] or vim.lsp.handlers[method]`.
pub(crate) fn resolve_handler(id: ClientId, method: &str) -> Option<Handler> {
    with(|s| {
        s.clients
            .get(&id)
            .and_then(|c| c.handlers.get(method).cloned())
            .or_else(|| s.handlers.get(method).cloned())
    })
    .or_else(|| super::handlers::default_handler(method))
}

/// `util.buf_versions[buf]`, 0 when unset.
pub(crate) fn buf_version(buf: Bufnr) -> i64 {
    with(|s| s.buf_versions.get(&buf).copied().unwrap_or(0))
}

/// `client.settings = settings`.
pub(crate) fn set_settings(id: ClientId, settings: Json) {
    with_client(id, |c| c.settings = settings);
}

#[path = "state_requests.rs"]
mod requests;
use requests::complete_request;
pub(crate) use requests::*;

/// The LSP `VimLeavePre` hook waits for transports to close.
pub(crate) fn shutdown() {
    let clients = get_clients(&ClientFilter {
        uninitialized: true,
        ..ClientFilter::default()
    });
    let mut timeout = 0;
    for &id in &clients {
        let mode = with_client_ref(id, |c| c.exit_timeout);
        if let Some(StopMode::ForceAfter(ms)) = mode {
            timeout = timeout.max(ms);
        }
        stop(id, mode);
    }
    let ed = editor();
    let warning = (timeout > 100).then(|| {
        ed.start_timer(
            100,
            Box::new(move || {
                let _ = super::api::call(
                    "nvim_echo",
                    &[
                        Object::Array(vec![Object::Array(vec![
                            Object::Str(format!(
                                "Waiting {}s for LSP exit (Press Ctrl-C to force exit)",
                                timeout as f64 / 1000.0
                            )),
                            Object::Str("WarningMsg".into()),
                        ])]),
                        Object::Bool(true),
                        Object::Dict(vec![]),
                    ],
                );
            }),
        )
    });
    let _ = ed.wait(timeout, 10, &mut || {
        clients
            .iter()
            .all(|&id| with_client_ref(id, |client| client.transport.is_closing()).unwrap_or(true))
    });
    if let Some(cancel) = warning {
        cancel();
    }
    // Any LSP client still alive after the VimLeavePre wait must be terminated so
    // `runtime_rs::uv::teardown_processes` reaps it before `os_exit` instead of
    // leaving an orphaned server writing into `XDG_CACHE_HOME`.
    terminate_remaining();
}

/// Terminate any LSP client transports still open during `reovim_event_teardown`
/// (including clients spawned by scheduled callbacks drained after `VimLeavePre`).
pub(crate) fn terminate_remaining() {
    if !is_installed() {
        return;
    }
    for id in get_clients(&ClientFilter {
        uninitialized: true,
        ..ClientFilter::default()
    }) {
        with_client(id, |client| {
            if !client.transport.is_closing() {
                client.transport.terminate();
            }
        });
    }
}

/// `Client:stop(force)`.
pub(crate) fn stop(id: ClientId, force: Option<StopMode>) {
    enum Next {
        Done,
        Shutdown(Option<(u64, u64)>),
    }
    let next = with(|s| {
        let generation = s.timer_generation + 1;
        let Some(c) = s.clients.get_mut(&id) else {
            return Next::Done;
        };
        let force = force.unwrap_or(c.exit_timeout);
        if c.transport.is_closing() {
            return Next::Done;
        }
        c.is_stopping = true;
        if force == StopMode::Force || !c.initialized || c.graceful_shutdown_failed {
            c.transport.terminate();
            return Next::Done;
        }
        let timer = match force {
            StopMode::ForceAfter(ms) => {
                c.shutdown_timer = Some(generation);
                s.timer_generation = generation;
                Some((ms, generation))
            }
            _ => None,
        };
        Next::Shutdown(timer)
    });
    let Next::Shutdown(timer) = next else {
        return;
    };
    if let Some((ms, generation)) = timer {
        editor().defer(
            ms,
            Box::new(move || {
                let due = with_client(id, |c| {
                    let due = c.shutdown_timer == Some(generation);
                    if due {
                        c.shutdown_timer = None;
                    }
                    due
                });
                if due == Some(true) {
                    stop(id, Some(StopMode::Force));
                }
            }),
        );
    }
    with_client(id, |c| c.rpc_request("shutdown", None, Reply::Shutdown));
}

fn shutdown_reply(id: ClientId, result: Result<Option<Json>, ResponseError>) {
    with_client(id, |c| match result {
        Ok(_) => {
            c.rpc_notify("exit", None);
        }
        Err(_) => {
            c.transport.terminate();
            c.graceful_shutdown_failed = true;
        }
    });
}

// ---------------------------------------------------------------- transport events

#[path = "state_events.rs"]
mod events;
use events::{on_error, write_error};
pub(crate) use events::{on_exit, on_read};

#[cfg(test)]
#[path = "state_test_support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
