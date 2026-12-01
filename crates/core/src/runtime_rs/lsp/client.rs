//! One language server client (`client.lua`).
//!
//! `Client` holds the data and the logic that never calls out (wire sends,
//! capability checks, registrations, request bookkeeping). Everything that
//! fires autocmds or runs user callbacks lives in `state.rs`, which calls out
//! only after releasing the state borrow.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

use super::json::Json;
use super::protocol::{self, tbl_get, truthy};
use super::rpc::{ClientErrorKind, Framer, Message, RequestId, ResponseError, RpcClient};
use super::state::Bufnr;
use super::transport::{Cmd, Transport};
use super::{ClientId, OffsetEncoding};

/// What a handler (Lua `fun(err, result, ctx)`) returned.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum HandlerOutcome {
    /// Returned nothing (`nil, nil`).
    Nothing,
    Result(Json),
    Error(ResponseError),
    SelectMessageAction {
        message: String,
        actions: Vec<Json>,
    },
    /// The handler raised; upstream's `pcall` caught this message.
    Failed(String),
}

/// `lsp.HandlerContext`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HandlerContext {
    pub(crate) method: String,
    pub(crate) client_id: ClientId,
    pub(crate) request_id: Option<i64>,
    pub(crate) bufnr: Option<Bufnr>,
    pub(crate) params: Option<Json>,
    pub(crate) version: Option<i64>,
}

pub(crate) type Handler =
    Rc<dyn Fn(Option<&ResponseError>, Option<&Json>, &HandlerContext) -> HandlerOutcome>;
pub(crate) type OnInit = Rc<dyn Fn(ClientId, &Json) -> Result<(), String>>;
pub(crate) type OnAttach = Rc<dyn Fn(ClientId, Bufnr) -> Result<(), String>>;
pub(crate) type OnExit = Rc<dyn Fn(i64, i32, ClientId) -> Result<(), String>>;
pub(crate) type OnError = Rc<dyn Fn(ClientErrorKind, &Json) -> Result<(), String>>;
pub(crate) type BeforeInit = Rc<dyn Fn(&Json, &ClientConfig) -> Result<Option<Json>, String>>;
pub(crate) type GetLanguageId = Rc<dyn Fn(Bufnr, &str) -> String>;
pub(crate) type ReuseClient = Rc<dyn Fn(ClientId, &ClientConfig, Bufnr) -> bool>;
/// A `client.commands` / `vim.lsp.commands` entry: `fun(command, ctx)`.
pub(crate) type Command = Rc<dyn Fn(&Json, &HandlerContext) -> Result<(), String>>;

/// `vim.lsp.Client.Flags`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ClientFlags {
    pub(crate) allow_incremental_sync: Option<bool>,
    pub(crate) debounce_text_changes: Option<u64>,
}

/// `exit_timeout` and the `force` argument of `Client:stop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum StopMode {
    /// `false`: shutdown + exit, never force.
    #[default]
    Graceful,
    /// `true`: terminate now.
    Force,
    /// A number: shutdown + exit, force after this many ms.
    ForceAfter(u64),
}

/// `vim.lsp.Config`'s root markers: each entry is a group of names with
/// equal priority (a string is a group of one).
pub(crate) type RootMarkers = Vec<Vec<String>>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WorkspaceFolder {
    pub(crate) uri: String,
    pub(crate) name: String,
}

impl WorkspaceFolder {
    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("uri".into(), Json::Str(self.uri.clone())),
            ("name".into(), Json::Str(self.name.clone())),
        ])
    }
}

pub(crate) type OnDir = Rc<dyn Fn(Option<String>)>;
pub(crate) type ResolveRoot = Rc<dyn Fn(Bufnr, OnDir) -> Result<(), String>>;

#[derive(Clone)]
pub(crate) enum RootDir {
    Path(String),
    Fn(ResolveRoot),
}

impl RootDir {
    pub(crate) fn path(&self) -> Option<&str> {
        match self {
            Self::Path(path) => Some(path),
            Self::Fn(_) => None,
        }
    }
}

/// `vim.lsp.Config` / `vim.lsp.ClientConfig`. `None` means the key is absent,
/// so [`ClientConfig::extend`] can follow `vim.tbl_deep_extend('force')`.
#[derive(Clone, Default)]
pub(crate) struct ClientConfig {
    pub(crate) name: Option<String>,
    pub(crate) cmd: Option<Cmd>,
    pub(crate) cmd_cwd: Option<PathBuf>,
    /// A Lua table of strings, merged by key.
    pub(crate) cmd_env: Option<Json>,
    pub(crate) detached: Option<bool>,
    pub(crate) filetypes: Option<Vec<String>>,
    pub(crate) root_markers: Option<RootMarkers>,
    pub(crate) root_dir: Option<RootDir>,
    pub(crate) workspace_folders: Option<Vec<WorkspaceFolder>>,
    pub(crate) workspace_required: Option<bool>,
    pub(crate) settings: Option<Json>,
    pub(crate) init_options: Option<Json>,
    pub(crate) capabilities: Option<Json>,
    pub(crate) handlers: Option<HashMap<String, Handler>>,
    pub(crate) offset_encoding: Option<String>,
    pub(crate) trace: Option<String>,
    pub(crate) exit_timeout: Option<StopMode>,
    pub(crate) before_init: Option<BeforeInit>,
    pub(crate) on_init: Option<Vec<OnInit>>,
    pub(crate) on_attach: Option<Vec<OnAttach>>,
    pub(crate) on_exit: Option<Vec<OnExit>>,
    pub(crate) on_error: Option<OnError>,
    pub(crate) get_language_id: Option<GetLanguageId>,
    pub(crate) reuse_client: Option<ReuseClient>,
    pub(crate) flags: Option<ClientFlags>,
    pub(crate) commands: Option<HashMap<String, Command>>,
    pub(crate) script_options: Option<crate::script::Object>,
}

/// `vim.tbl_deep_extend('force', base, over)` on wire values: tables that
/// are dicts (or empty) merge key by key, anything else is replaced.
pub(crate) fn deep_extend(base: &Json, over: &Json) -> Json {
    let can_merge = |v: &Json| match v {
        Json::Object(_) => true,
        Json::Array(items) => items.is_empty(),
        _ => false,
    };
    if !(can_merge(base) && can_merge(over)) {
        return over.clone();
    }
    let mut out = match base {
        Json::Object(map) => map.clone(),
        _ => Vec::new(),
    };
    if let Json::Object(map) = over {
        for (key, value) in map {
            match out.iter_mut().find(|(k, _)| k == key) {
                Some((_, slot)) if can_merge(slot) && can_merge(value) => {
                    *slot = deep_extend(slot, value);
                }
                Some((_, slot)) => *slot = value.clone(),
                None => out.push((key.clone(), value.clone())),
            }
        }
    }
    // A Lua table with no keys encodes as `[]` unless it started as a dict.
    if out.is_empty() && !matches!(base, Json::Object(_)) && !matches!(over, Json::Object(_)) {
        return Json::Array(Vec::new());
    }
    Json::Object(out)
}

fn extend_opt(base: &mut Option<Json>, over: &Option<Json>) {
    if let Some(over) = over {
        *base = Some(match base {
            Some(base) => deep_extend(base, over),
            None => deep_extend(&Json::Array(Vec::new()), over),
        });
    }
}

fn merge_script_options(
    base: &crate::script::Object,
    over: &crate::script::Object,
) -> crate::script::Object {
    use crate::script::Object;
    let (Object::Dict(base), Object::Dict(over)) = (base, over) else {
        return over.clone();
    };
    let mut current = base.clone();
    for (key, value) in over {
        if let Some((_, slot)) = current.iter_mut().find(|(k, _)| k == key) {
            *slot = merge_script_options(slot, value);
        } else {
            current.push((key.clone(), value.clone()));
        }
    }
    Object::Dict(current)
}

impl ClientConfig {
    /// `vim.tbl_deep_extend('force', self, other)`.
    pub(crate) fn extend(&mut self, other: &ClientConfig) {
        macro_rules! force {
            ($($field:ident),*) => {$(
                if other.$field.is_some() {
                    self.$field = other.$field.clone();
                }
            )*};
        }
        force!(
            name,
            cmd,
            cmd_cwd,
            detached,
            filetypes,
            root_markers,
            root_dir,
            workspace_folders,
            workspace_required,
            offset_encoding,
            trace,
            exit_timeout,
            before_init,
            on_init,
            on_attach,
            on_exit,
            on_error,
            get_language_id,
            reuse_client
        );
        if let Some(over) = &other.script_options {
            self.script_options = Some(match &self.script_options {
                Some(base) => merge_script_options(base, over),
                None => over.clone(),
            });
        }
        if let Some(over) = &other.flags {
            let flags = self.flags.get_or_insert_with(ClientFlags::default);
            if over.allow_incremental_sync.is_some() {
                flags.allow_incremental_sync = over.allow_incremental_sync;
            }
            if over.debounce_text_changes.is_some() {
                flags.debounce_text_changes = over.debounce_text_changes;
            }
        }
        if let Some(over) = &other.commands {
            let commands = self.commands.get_or_insert_with(HashMap::new);
            for (name, f) in over {
                commands.insert(name.clone(), f.clone());
            }
        }
        extend_opt(&mut self.cmd_env, &other.cmd_env);
        extend_opt(&mut self.settings, &other.settings);
        extend_opt(&mut self.init_options, &other.init_options);
        extend_opt(&mut self.capabilities, &other.capabilities);
        if let Some(over) = &other.handlers {
            let handlers = self.handlers.get_or_insert_with(HashMap::new);
            for (method, handler) in over {
                handlers.insert(method.clone(), handler.clone());
            }
        }
    }

    /// `lsp._get_workspace_folders(config.workspace_folders or config.root_dir)`.
    pub(crate) fn folders(&self) -> Option<Vec<WorkspaceFolder>> {
        if let Some(folders) = &self.workspace_folders {
            return Some(folders.clone());
        }
        self.root_dir.as_ref().and_then(RootDir::path).map(|dir| {
            vec![WorkspaceFolder {
                uri: uri_from_fname(dir),
                name: dir.to_owned(),
            }]
        })
    }
}

/// Why a reply is awaited; resolved by the owner when it arrives.
pub(crate) enum Reply {
    Initialize,
    Shutdown,
    Handler {
        handler: Handler,
        ctx: HandlerContext,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestKind {
    Pending,
    Cancel,
}

impl RequestKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            RequestKind::Pending => "pending",
            RequestKind::Cancel => "cancel",
        }
    }
}

/// An entry of `client.requests`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RequestInfo {
    pub(crate) kind: RequestKind,
    pub(crate) bufnr: Bufnr,
    pub(crate) method: String,
}

/// What `_get_registrations` needs to know about a buffer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BufDoc {
    pub(crate) language: String,
    pub(crate) uri: String,
}

pub(crate) struct Client {
    pub(crate) id: ClientId,
    pub(crate) name: String,
    pub(crate) config: ClientConfig,
    pub(crate) handlers: HashMap<String, Handler>,
    pub(crate) offset_encoding: OffsetEncoding,
    pub(crate) requests: BTreeMap<i64, RequestInfo>,
    /// Buffer -> language id it was opened with.
    pub(crate) attached_buffers: BTreeMap<Bufnr, String>,
    pub(crate) progress: VecDeque<Json>,
    pub(crate) progress_titles: Vec<(Json, Json)>,
    pub(crate) server_capabilities: Json,
    pub(crate) server_info: Option<Json>,
    pub(crate) registrations: BTreeMap<String, Vec<Json>>,
    pub(crate) settings: Json,
    pub(crate) capabilities: Json,
    pub(crate) workspace_folders: Option<Vec<WorkspaceFolder>>,
    pub(crate) root_dir: Option<String>,
    pub(crate) exit_timeout: StopMode,
    pub(crate) trace: &'static str,
    pub(crate) initialized: bool,
    pub(crate) is_stopping: bool,
    pub(crate) graceful_shutdown_failed: bool,
    /// `client.request = f` monkeypatch (see `state::set_request_overrides`).
    pub(crate) request_override: Option<super::state::RequestOverride>,
    /// `client.cancel_request = f` monkeypatch.
    pub(crate) cancel_override: Option<super::state::CancelOverride>,
    /// Generation of the pending `exit_timeout` force-stop timer.
    pub(crate) shutdown_timer: Option<u64>,
    pub(crate) rpc: RpcClient<Reply>,
    pub(crate) framer: Framer,
    pub(crate) transport: Box<dyn Transport>,
}

/// `validate_encoding`.
pub(crate) fn validate_encoding(encoding: Option<&str>) -> Result<OffsetEncoding, String> {
    let Some(encoding) = encoding else {
        return Ok(OffsetEncoding::Utf16);
    };
    let normalized = match encoding.to_lowercase().as_str() {
        "utf-8" | "utf8" => Some(OffsetEncoding::Utf8),
        "utf-16" | "utf16" => Some(OffsetEncoding::Utf16),
        "utf-32" | "utf32" => Some(OffsetEncoding::Utf32),
        _ => None,
    };
    normalized.ok_or_else(|| {
        format!(
            "Invalid position encoding \"{encoding}\". Must be one of: 'utf-8', 'utf-16', 'utf-32'"
        )
    })
}

/// `get_name`.
pub(crate) fn client_name(id: ClientId, config: &ClientConfig) -> String {
    if let Some(name) = &config.name {
        return name.clone();
    }
    if let Some(Cmd::Argv(argv)) = &config.cmd
        && let Some(first) = argv.first()
    {
        return first.rsplit('/').next().unwrap_or(first).to_string();
    }
    id.0.to_string()
}

impl Client {
    /// `Client.create` minus starting the RPC (the caller owns the spawn).
    pub(crate) fn new(
        id: ClientId,
        config: ClientConfig,
        transport: Box<dyn Transport>,
    ) -> Result<Client, String> {
        let offset_encoding = validate_encoding(config.offset_encoding.as_deref())?;
        let capabilities = match &config.capabilities {
            Some(caps) => deep_extend(&protocol::make_client_capabilities(), caps),
            None => protocol::make_client_capabilities(),
        };
        let trace = match config.trace.as_deref() {
            Some("messages") => "messages",
            Some("verbose") => "verbose",
            _ => "off",
        };
        Ok(Client {
            id,
            name: client_name(id, &config),
            handlers: config.handlers.clone().unwrap_or_default(),
            offset_encoding,
            requests: BTreeMap::new(),
            attached_buffers: BTreeMap::new(),
            progress: VecDeque::with_capacity(50),
            progress_titles: Vec::new(),
            server_capabilities: Json::Array(Vec::new()),
            server_info: None,
            registrations: BTreeMap::new(),
            settings: config.settings.clone().unwrap_or(Json::Array(Vec::new())),
            capabilities,
            workspace_folders: config.folders(),
            root_dir: config
                .root_dir
                .as_ref()
                .and_then(RootDir::path)
                .map(str::to_owned),
            exit_timeout: config.exit_timeout.unwrap_or_default(),
            trace,
            initialized: false,
            is_stopping: false,
            graceful_shutdown_failed: false,
            request_override: None,
            cancel_override: None,
            shutdown_timer: None,
            rpc: RpcClient::default(),
            framer: Framer::default(),
            transport,
            config,
        })
    }

    /// `Client:encode_and_send`.
    fn send(&mut self, message: Message) -> bool {
        if super::log::enabled(super::state::LogLevel::Debug) {
            log_send(&message);
        }
        if self.transport.is_closing() {
            return false;
        }
        self.transport.write(message.framed().as_bytes());
        true
    }

    /// `rpc.request`: returns the id when the request went out.
    pub(crate) fn rpc_request(
        &mut self,
        method: &str,
        params: Option<Json>,
        reply: Reply,
    ) -> Option<i64> {
        let id = self.rpc.next_id();
        let sent = self.send(Message::Request {
            id: RequestId::Int(id),
            method: method.to_string(),
            params,
        });
        if !sent {
            return None;
        }
        self.rpc.register(id, reply);
        Some(id)
    }

    /// `rpc.notify`.
    pub(crate) fn rpc_notify(&mut self, method: &str, params: Option<&Json>) -> bool {
        if super::log::enabled(super::state::LogLevel::Debug) {
            log_send(&Message::Notification {
                method: method.to_string(),
                params: params.cloned(),
            });
        }
        if self.transport.is_closing() {
            return false;
        }
        self.transport
            .write(super::rpc::Framed::notification(method, params).as_bytes());
        true
    }

    /// `Client:send_response`.
    pub(crate) fn send_response(
        &mut self,
        id: RequestId,
        result: Result<Json, ResponseError>,
    ) -> bool {
        self.send(Message::Response { id, result })
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.transport.is_closing() || self.is_stopping
    }

    /// The `initialize` params `Client:initialize` builds, before `before_init`.
    pub(crate) fn init_params(&self, pid: u32, version: &str) -> Json {
        let (root_uri, root_path) = match self.workspace_folders.as_ref().and_then(|f| f.first()) {
            Some(first) => (
                Json::Str(first.uri.clone()),
                Json::Str(uri_to_fname(&first.uri)),
            ),
            None => (Json::Null, Json::Null),
        };
        let folders = match &self.workspace_folders {
            Some(folders) => Json::Array(folders.iter().map(WorkspaceFolder::to_json).collect()),
            None => Json::Null,
        };
        let mut params = vec![
            ("processId".to_string(), Json::Int(i64::from(pid))),
            (
                "clientInfo".to_string(),
                Json::Object(vec![
                    ("name".into(), Json::Str("Neovim".into())),
                    ("version".into(), Json::Str(version.to_string())),
                ]),
            ),
            ("rootPath".to_string(), root_path),
            ("rootUri".to_string(), root_uri),
            ("workspaceFolders".to_string(), folders),
        ];
        if let Some(options) = &self.config.init_options {
            params.push(("initializationOptions".to_string(), options.clone()));
        }
        params.push(("capabilities".to_string(), self.capabilities.clone()));
        params.push(("trace".to_string(), Json::Str(self.trace.to_string())));
        params.push(("workDoneToken".to_string(), Json::Str("1".into())));
        Json::Object(params)
    }

    /// The part of the `initialize` reply callback that runs before `on_init`.
    /// `Err` is the message upstream's failed `assert` raises.
    pub(crate) fn on_initialize_result(
        &mut self,
        result: Result<Option<Json>, ResponseError>,
    ) -> Result<(), String> {
        let result = match result {
            Err(err) => return Err(format_rpc_error(&err)),
            Ok(None) => return Err("server sent empty result".to_string()),
            Ok(Some(result)) => result,
        };
        self.rpc_notify("initialized", Some(&Json::Object(Vec::new())));
        self.initialized = true;
        let caps = result
            .get("capabilities")
            .cloned()
            .ok_or("initialize result doesn't contain capabilities")?;
        self.server_capabilities = protocol::resolve_capabilities(caps)?;
        self.process_static_registrations();
        if let Some(encoding) = self
            .server_capabilities
            .get("positionEncoding")
            .and_then(Json::as_str)
            .and_then(super::OffsetEncoding::from_name)
        {
            self.offset_encoding = encoding;
        }
        self.server_info = result.get("serverInfo").cloned();
        if table_nonempty(&self.settings) {
            let params = Json::Object(vec![("settings".into(), self.settings.clone())]);
            self.rpc_notify("workspace/didChangeConfiguration", Some(&params));
        }
        Ok(())
    }

    fn process_static_registrations(&mut self) {
        let mut regs = Vec::new();
        for method in protocol::STATIC_REGISTRATION_METHODS {
            let Some(path) = protocol::request_name_to_server_capability(method) else {
                continue;
            };
            let Some(cap) = self.server_capabilities.get(path[0]) else {
                continue;
            };
            if !truthy(cap.get("id")) || !self.supports_registration(method) {
                continue;
            }
            regs.push(Json::Object(vec![
                ("id".into(), cap.get("id").cloned().unwrap_or(Json::Null)),
                ("method".into(), Json::Str(method.to_string())),
                ("registerOptions".into(), cap.clone()),
            ]));
        }
        if !regs.is_empty() {
            self.register_dynamic(&regs);
        }
    }

    /// `Client:_registration_provider`.
    fn registration_provider(method: &str) -> String {
        protocol::request_name_to_server_capability(method)
            .map(|path| path[0].to_string())
            .unwrap_or_else(|| method.to_string())
    }

    /// `Client:_supports_registration`.
    pub(crate) fn supports_registration(&self, method: &str) -> bool {
        if protocol::method_has_no_registration_options(method) {
            return true;
        }
        let provider = Self::registration_provider(method);
        let Some(path) = protocol::provider_to_client_registration(&provider) else {
            return true;
        };
        match tbl_get(&self.capabilities, path) {
            Some(cap @ Json::Object(_)) => truthy(cap.get("dynamicRegistration")),
            _ => false,
        }
    }

    /// `Client:_register_dynamic`.
    pub(crate) fn register_dynamic(&mut self, registrations: &[Json]) {
        self.unregister_dynamic(registrations);
        for reg in registrations {
            let method = reg.get("method").and_then(Json::as_str).unwrap_or_default();
            self.registrations
                .entry(Self::registration_provider(method))
                .or_default()
                .push(reg.clone());
        }
    }

    /// `Client:_unregister_dynamic`.
    pub(crate) fn unregister_dynamic(&mut self, unregistrations: &[Json]) {
        for unreg in unregistrations {
            let method = unreg
                .get("method")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(regs) = self
                .registrations
                .get_mut(&Self::registration_provider(method))
            else {
                continue;
            };
            if let Some(i) = regs.iter().position(|r| r.get("id") == unreg.get("id")) {
                regs.remove(i);
            }
        }
    }

    /// `Client:_get_registrations`. `doc` describes the buffer; it is only
    /// read when a registration has a document selector.
    pub(crate) fn get_registrations(&self, provider: &str, doc: &BufDoc) -> Option<Vec<&Json>> {
        let mut matched = Vec::new();
        for reg in self.registrations.get(provider).into_iter().flatten() {
            let selector = reg
                .get("registerOptions")
                .and_then(|o| o.get("documentSelector"))
                .filter(|s| !s.is_null());
            let Some(selector) = selector else {
                matched.push(reg);
                continue;
            };
            for filter in selector.as_array().unwrap_or_default() {
                let language_ok = filter
                    .get("language")
                    .and_then(Json::as_str)
                    .is_none_or(|lang| lang == doc.language);
                let scheme_ok = filter
                    .get("scheme")
                    .and_then(Json::as_str)
                    .is_none_or(|scheme| doc.uri.starts_with(&format!("{scheme}:")));
                let pattern_ok = filter.get("pattern").and_then(Json::as_str).is_none(); // E-7: the B matcher needs a crate-visible export.
                if language_ok && scheme_ok && pattern_ok {
                    matched.push(reg);
                }
            }
        }
        (!matched.is_empty()).then_some(matched)
    }

    /// `Client:_provider_foreach(method, fn)`: the capability values `fn`
    /// would receive, in call order.
    pub(crate) fn provider_foreach(&self, method: &str, doc: &BufDoc) -> Vec<Json> {
        let provider = Self::registration_provider(method);
        let required = protocol::request_name_to_server_capability(method);
        let sub: Vec<&str> = required
            .as_ref()
            .filter(|path| path.len() > 1)
            .map(|path| path[1..].to_vec())
            .unwrap_or_default();
        let mut out = Vec::new();
        match self.get_registrations(&provider, doc) {
            None => {
                if let Some(static_reg) = tbl_get(&self.server_capabilities, &[provider.as_str()])
                    && truthy(Some(static_reg))
                    && (sub.is_empty() || truthy(tbl_get(static_reg, &sub)))
                {
                    out.push(static_reg.clone());
                }
            }
            Some(regs) => {
                for reg in regs {
                    let mut keys = vec!["registerOptions"];
                    keys.extend_from_slice(&sub);
                    if sub.is_empty() || truthy(tbl_get(reg, &keys)) {
                        out.push(
                            reg.get("registerOptions")
                                .filter(|o| truthy(Some(o)))
                                .cloned()
                                .unwrap_or(Json::Object(Vec::new())),
                        );
                    }
                }
            }
        }
        out
    }

    /// `Client:supports_method`.
    pub(crate) fn supports_method(&self, method: &str, doc: &BufDoc) -> bool {
        let required = protocol::request_name_to_server_capability(method);
        let is_self_mapping = required
            .as_ref()
            .is_some_and(|path| path.len() == 1 && path[0] == method);
        if let Some(path) = &required
            && !is_self_mapping
            && truthy(tbl_get(&self.server_capabilities, path))
        {
            return true;
        }
        let provider = Self::registration_provider(method);
        let regs = self.get_registrations(&provider, doc);
        if protocol::method_supports_dynamic_registration(method) && regs.is_none() {
            return false;
        }
        if let Some(regs) = regs {
            for reg in regs {
                let reg_method = reg.get("method").and_then(Json::as_str).unwrap_or_default();
                match &required {
                    Some(path) if path.len() > 1 => {
                        let mut keys = vec!["registerOptions"];
                        keys.extend_from_slice(&path[1..]);
                        if truthy(tbl_get(reg, &keys)) {
                            return self.supports_registration(reg_method);
                        }
                        if protocol::method_has_no_registration_options(method) {
                            return true;
                        }
                    }
                    _ => return self.supports_registration(reg_method),
                }
            }
            return false;
        }
        if required.is_none()
            && self
                .registrations
                .get(method)
                .is_some_and(|r| !r.is_empty())
        {
            return false;
        }
        required.is_none() || is_self_mapping
    }

    /// Built-in server-request handlers this module can answer itself
    /// (`handlers.lua` RSC entries that only touch client state). `None`
    /// means no built-in handler exists for `method`.
    pub(crate) fn builtin_server_request(
        &mut self,
        method: &str,
        params: Option<&Json>,
    ) -> Option<HandlerOutcome> {
        let params = params.unwrap_or(&Json::Null);
        Some(match method {
            "workspace/configuration" => {
                let Some(items) = params.get("items").and_then(Json::as_array) else {
                    return Some(HandlerOutcome::Result(Json::Array(Vec::new())));
                };
                let values = items
                    .iter()
                    .map(|item| match item.get("section").and_then(Json::as_str) {
                        Some(section) => {
                            let keys: Vec<&str> = section.split('.').collect();
                            match tbl_get(&self.settings, &keys) {
                                Some(value) => value.clone(),
                                None if section.is_empty() => self.settings.clone(),
                                None => Json::Null,
                            }
                        }
                        None => self.settings.clone(),
                    })
                    .collect();
                HandlerOutcome::Result(Json::Array(values))
            }
            "workspace/workspaceFolders" => HandlerOutcome::Result(match &self.workspace_folders {
                Some(folders) => {
                    Json::Array(folders.iter().map(WorkspaceFolder::to_json).collect())
                }
                None => Json::Null,
            }),
            "client/registerCapability" => {
                let regs = params
                    .get("registrations")
                    .and_then(Json::as_array)
                    .unwrap_or_default()
                    .to_vec();
                self.register_dynamic(&regs);
                HandlerOutcome::Result(Json::Null)
            }
            "client/unregisterCapability" => {
                let unregs = params
                    .get("unregisterations")
                    .and_then(Json::as_array)
                    .unwrap_or_default()
                    .to_vec();
                self.unregister_dynamic(&unregs);
                HandlerOutcome::Result(Json::Null)
            }
            _ => return None,
        })
    }
}

fn document_matches(pattern: &str, uri: &str) -> bool {
    #[cfg(feature = "steel")]
    {
        crate::steel::api::util::glob_match(pattern, &uri_to_fname(uri))
    }
    #[cfg(not(feature = "steel"))]
    {
        let _ = (pattern, uri);
        false
    }
}

/// `next(tbl) ~= nil` for a Lua table that arrived as JSON.
fn table_nonempty(value: &Json) -> bool {
    match value {
        Json::Object(map) => !map.is_empty(),
        Json::Array(items) => !items.is_empty(),
        _ => false,
    }
}

/// `vim.lsp.rpc.format_rpc_error`.
pub(crate) fn format_rpc_error(err: &ResponseError) -> String {
    let code = match super::rpc::error_code_name(err.code) {
        Some(name) => format!("code_name = {name},"),
        None => format!("code_name = unknown, code = {},", err.code),
    };
    let mut text = format!("RPC[Error] {code} message = {}", lua_quote(&err.message));
    if let Some(data) = &err.data {
        text.push_str(" data = ");
        text.push_str(&super::inspect::inspect(data, "\n", "  "));
    }
    text
}

/// Lua's `string.format('%q', s)`.
pub(crate) fn lua_quote(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = vec![b'"'];
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            0 if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) => {
                out.extend_from_slice(b"\\000")
            }
            0 => out.extend_from_slice(b"\\0"),
            _ => out.push(b),
        }
    }
    out.push(b'"');
    String::from_utf8_lossy(&out).into_owned()
}

/// `vim.uri_from_fname` (non-Windows paths).
pub(crate) fn uri_from_fname(path: &str) -> String {
    let mut out = String::from("file://");
    for &b in path.as_bytes() {
        let keep = b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/".contains(&b);
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02x}"));
        }
    }
    out
}

/// `vim.uri_from_bufnr` given the buffer name: names with a scheme pass through.
pub(crate) fn uri_from_bufname(name: &str) -> String {
    let scheme_len = name
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || b"+.-".contains(b))
        .count();
    let has_scheme = scheme_len > 0
        && name.as_bytes()[0].is_ascii_alphabetic()
        && name.as_bytes().get(scheme_len) == Some(&b':');
    if has_scheme {
        name.to_string()
    } else {
        uri_from_fname(name)
    }
}

/// `vim.uri_to_fname` for `file:` URIs; other schemes pass through.
pub(crate) fn uri_to_fname(uri: &str) -> String {
    let Some(rest) = uri.strip_prefix("file:") else {
        return uri.to_string();
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = rest.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            decoded.push(b);
            i += 3;
            continue;
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let path = String::from_utf8_lossy(&decoded).into_owned();
    format!("/{}", path.trim_start_matches('/'))
}

/// The `rpc.send` debug log line (only with 'debug' LSP logging).
#[cold]
#[inline(never)]
fn log_send(message: &Message) {
    super::log::debug(&["rpc.send".into(), (&message.to_json()).into()]);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::runtime_rs::lsp::transport::test_support::{MemoryTransport, MemoryWire};

    fn client(config: ClientConfig) -> (Client, Rc<RefCell<MemoryWire>>) {
        let wire = Rc::new(RefCell::new(MemoryWire::default()));
        let c = Client::new(ClientId(1), config, Box::new(MemoryTransport(wire.clone()))).unwrap();
        (c, wire)
    }

    fn doc() -> BufDoc {
        BufDoc {
            language: "lua".into(),
            uri: "file:///a.lua".into(),
        }
    }

    fn json(s: &str) -> Json {
        Json::parse(s.as_bytes()).unwrap()
    }

    #[test]
    fn deep_extend_merges_dicts_and_replaces_lists() {
        let base = json(r#"{"a":{"x":1,"l":[1,2]},"b":[1],"e":[]}"#);
        let over = json(r#"{"a":{"y":2,"l":[3]},"b":[],"e":{"k":1}}"#);
        assert_eq!(
            deep_extend(&base, &over),
            json(r#"{"a":{"x":1,"l":[3],"y":2},"b":[],"e":{"k":1}}"#)
        );
        assert_eq!(
            deep_extend(&Json::Array(vec![]), &Json::Array(vec![])),
            Json::Array(vec![])
        );
    }

    #[test]
    fn config_extend_follows_tbl_deep_extend() {
        let mut base = ClientConfig {
            filetypes: Some(vec!["a".into(), "b".into()]),
            settings: Some(json(r#"{"x":{"y":1}}"#)),
            ..Default::default()
        };
        base.extend(&ClientConfig {
            filetypes: Some(vec!["c".into()]),
            settings: Some(json(r#"{"x":{"z":2}}"#)),
            ..Default::default()
        });
        assert_eq!(base.filetypes, Some(vec!["c".to_string()]));
        assert_eq!(base.settings, Some(json(r#"{"x":{"y":1,"z":2}}"#)));
    }

    #[test]
    fn encodings_and_names_validate_like_client_lua() {
        assert_eq!(validate_encoding(Some("UTF8")), Ok(OffsetEncoding::Utf8));
        assert_eq!(validate_encoding(None), Ok(OffsetEncoding::Utf16));
        assert!(validate_encoding(Some("latin1")).is_err());
        let argv = ClientConfig {
            cmd: Some(Cmd::Argv(vec!["/usr/bin/clangd".into()])),
            ..Default::default()
        };
        assert_eq!(client_name(ClientId(3), &argv), "clangd");
        assert_eq!(client_name(ClientId(3), &ClientConfig::default()), "3");
    }

    #[test]
    fn uris_round_trip_like_vim_uri() {
        assert_eq!(
            uri_from_fname("/tmp/a b/한.txt"),
            "file:///tmp/a%20b/%ed%95%9c.txt"
        );
        assert_eq!(
            uri_to_fname("file:///tmp/a%20b/%ed%95%9c.txt"),
            "/tmp/a b/한.txt"
        );
        assert_eq!(uri_from_bufname("jdt://x/y"), "jdt://x/y");
        assert_eq!(uri_from_bufname(""), "file://");
    }

    #[test]
    fn initialize_reply_negotiates_and_sends_configuration() {
        let (mut c, wire) = client(ClientConfig {
            settings: Some(json(r#"{"a":1}"#)),
            ..Default::default()
        });
        let result = json(
            r#"{"capabilities":{"positionEncoding":"utf-8","hoverProvider":true,"textDocumentSync":2}}"#,
        );
        c.on_initialize_result(Ok(Some(result))).unwrap();
        assert!(c.initialized);
        assert_eq!(c.offset_encoding, OffsetEncoding::Utf8);
        let sent = wire.borrow_mut().take_messages();
        let methods: Vec<_> = sent
            .iter()
            .map(|m| m.get("method").and_then(Json::as_str).unwrap().to_string())
            .collect();
        assert_eq!(methods, ["initialized", "workspace/didChangeConfiguration"]);
        assert_eq!(sent[0].get("params"), Some(&Json::Object(vec![])));
        assert!(c.supports_method("textDocument/hover", &doc()));
        assert!(c.supports_method("textDocument/didOpen", &doc()));
        assert!(!c.supports_method("textDocument/definition", &doc()));
        assert!(c.supports_method("workspace/configuration", &doc()));
        assert!(c.supports_method("fake/method", &doc()));
    }

    #[test]
    fn dynamic_registrations_drive_supports_method() {
        let (mut c, _wire) = client(ClientConfig::default());
        c.on_initialize_result(Ok(Some(json(r#"{"capabilities":{}}"#))))
            .unwrap();
        assert!(!c.supports_method("textDocument/formatting", &doc()));
        let params = json(
            r#"{"registrations":[{"id":"f","method":"textDocument/formatting","registerOptions":{"documentSelector":[{"language":"lua"}]}}]}"#,
        );
        assert_eq!(
            c.builtin_server_request("client/registerCapability", Some(&params)),
            Some(HandlerOutcome::Result(Json::Null))
        );
        assert!(c.supports_method("textDocument/formatting", &doc()));
        let other = BufDoc {
            language: "c".into(),
            uri: "file:///a.c".into(),
        };
        assert!(!c.supports_method("textDocument/formatting", &other));
        let unreg = json(r#"{"unregisterations":[{"id":"f","method":"textDocument/formatting"}]}"#);
        c.builtin_server_request("client/unregisterCapability", Some(&unreg));
        assert!(!c.supports_method("textDocument/formatting", &doc()));
    }

    #[test]
    fn workspace_configuration_looks_up_sections() {
        let (mut c, _wire) = client(ClientConfig {
            settings: Some(json(r#"{"a":{"b":7}}"#)),
            ..Default::default()
        });
        let params = json(r#"{"items":[{"section":"a.b"},{"section":"nope"},{"section":""},{}]}"#);
        assert_eq!(
            c.builtin_server_request("workspace/configuration", Some(&params)),
            Some(HandlerOutcome::Result(json(
                r#"[7,null,{"a":{"b":7}},{"a":{"b":7}}]"#
            )))
        );
        assert_eq!(
            c.builtin_server_request("workspace/configuration", Some(&json("{}"))),
            Some(HandlerOutcome::Result(json("[]")))
        );
    }

    #[test]
    fn format_rpc_error_matches_rpc_lua() {
        let err = ResponseError::new(-32601, Some("no \"x\"\n".into()));
        assert_eq!(
            format_rpc_error(&err),
            "RPC[Error] code_name = MethodNotFound, message = \"no \\\"x\\\"\\\n\""
        );
        let err = ResponseError::new(5, Some("한".into()));
        assert_eq!(
            format_rpc_error(&err),
            "RPC[Error] code_name = unknown, code = 5, message = \"한\""
        );
        let mut err = ResponseError::new(-32603, Some("boom".into()));
        err.data = Some(Json::Object(vec![("a".into(), Json::Int(1))]));
        assert_eq!(
            format_rpc_error(&err),
            "RPC[Error] code_name = InternalError, message = \"boom\" data = {\n  a = 1\n}"
        );
    }
}
