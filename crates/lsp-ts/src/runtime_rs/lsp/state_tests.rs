use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use super::test_support::{FakeBuf, FakeEditor, run_scheduled};
use super::*;
use crate::runtime_rs::lsp::rpc::frame;
use crate::runtime_rs::lsp::transport::test_support::{
    MemoryTransport, MemoryWire, process_spawner, pump,
};

struct NoSpawn;
impl Spawner for NoSpawn {
    fn spawn(&self, _: ClientId, _: &SpawnSpec) -> Result<Box<dyn Transport>, String> {
        Err("ENOENT: no such file or directory".into())
    }
}

fn json(s: &str) -> Json {
    Json::parse(s.as_bytes()).unwrap()
}

fn memory_setup() -> (Rc<FakeEditor>, Rc<RefCell<MemoryWire>>, ClientConfig) {
    let ed = Rc::new(FakeEditor::default());
    ed.add_buf(
        1,
        FakeBuf {
            name: "/w/a.lua".into(),
            lines: vec!["x".into()],
            filetype: "lua".into(),
        },
    );
    install(ed.clone(), Rc::new(NoSpawn));
    let wire = Rc::new(RefCell::new(MemoryWire::default()));
    let w = wire.clone();
    let config = ClientConfig {
        name: Some("mem".into()),
        cmd: Some(Cmd::Connect(Rc::new(move |_| {
            Ok(Box::new(MemoryTransport(w.clone())) as Box<dyn Transport>)
        }))),
        root_dir: Some(RootDir::Path("/w".into())),
        ..Default::default()
    };
    (ed, wire, config)
}

fn server_says(id: ClientId, msg: &str) {
    on_read(id, ReadEvent::Data(frame(msg)));
    run_scheduled();
}

fn methods(wire: &Rc<RefCell<MemoryWire>>) -> Vec<String> {
    wire.borrow_mut()
        .take_messages()
        .iter()
        .map(|m| {
            m.get("method")
                .and_then(Json::as_str)
                .unwrap_or("<response>")
                .to_string()
        })
        .collect()
}

#[test]
fn config_merges_star_defaults_and_validates_names() {
    let (_ed, _wire, _) = memory_setup();
    config(
        "*",
        &ClientConfig {
            root_markers: Some(vec![vec![".git".into()]]),
            settings: Some(json(r#"{"a":{"x":1}}"#)),
            ..Default::default()
        },
    )
    .unwrap();
    config(
        "ls",
        &ClientConfig {
            filetypes: Some(vec!["lua".into()]),
            settings: Some(json(r#"{"a":{"y":2}}"#)),
            ..Default::default()
        },
    )
    .unwrap();
    config(
        "ls",
        &ClientConfig {
            settings: Some(json(r#"{"b":3}"#)),
            ..Default::default()
        },
    )
    .unwrap();
    let resolved = resolved_config("ls").unwrap().unwrap();
    assert_eq!(resolved.name.as_deref(), Some("ls"));
    assert_eq!(resolved.root_markers, Some(vec![vec![".git".to_string()]]));
    assert_eq!(
        resolved.settings,
        Some(json(r#"{"a":{"x":1,"y":2},"b":3}"#))
    );
    assert!(resolved_config("nope").unwrap().is_none());
    assert!(config("a*", &ClientConfig::default()).is_err());
    assert!(enable(&["x*"], true).is_err());

    enable(&["ls"], true).unwrap();
    assert!(is_enabled("ls"));
    let by_ft = |ft: &str| ConfigFilter {
        filetype: Some(ft.into()),
        ..Default::default()
    };
    assert_eq!(get_configs(&by_ft("lua")).len(), 1);
    assert_eq!(get_configs(&by_ft("c")).len(), 0);
    let disabled_only = ConfigFilter {
        enabled: Some(false),
        ..Default::default()
    };
    assert_eq!(get_configs(&disabled_only).len(), 0);
    enable(&["ls"], false).unwrap();
    assert!(!is_enabled("ls"));
}

#[test]
fn root_dir_follows_vim_fs_root() {
    let tmp = std::env::temp_dir().join(format!("lsp-rs-root-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("p/.git")).unwrap();
    std::fs::create_dir_all(tmp.join("p/q/r")).unwrap();
    std::fs::write(tmp.join("p/q/Cargo.toml"), "").unwrap();
    let ed = Rc::new(FakeEditor {
        cwd: tmp.clone(),
        ..Default::default()
    });
    ed.add_buf(
        1,
        FakeBuf {
            name: tmp.join("p/q/r/x.rs").to_string_lossy().into(),
            ..Default::default()
        },
    );
    install(ed, Rc::new(NoSpawn));
    let p = |s: &str| tmp.join(s).to_string_lossy().into_owned();
    assert_eq!(fs_root(Bufnr(1), &vec![vec![".git".into()]]), Some(p("p")));
    assert_eq!(
        fs_root(Bufnr(1), &vec![vec![".git".into(), "Cargo.toml".into()]]),
        Some(p("p/q"))
    );
    assert_eq!(
        fs_root(
            Bufnr(1),
            &vec![vec!["Cargo.toml".into()], vec![".git".into()]]
        ),
        Some(p("p/q"))
    );
    assert_eq!(fs_root(Bufnr(1), &vec![vec!["nope".into()]]), None);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn lifecycle_over_memory_transport() {
    let (ed, wire, cfg) = memory_setup();
    let id = start(&cfg, &StartOpts::default()).unwrap();
    assert_eq!(methods(&wire), ["initialize"]);
    assert!(!buf_is_attached(Bufnr(1), ClientId(99)));
    assert!(buf_is_attached(Bufnr(1), id));
    assert!(get_clients(&ClientFilter::default()).is_empty());
    server_says(
        id,
        r#"{"jsonrpc":"2.0","id":1,"result":{"capabilities":{"textDocumentSync":1,"hoverProvider":true}}}"#,
    );
    assert_eq!(methods(&wire), ["initialized", "textDocument/didOpen"]);
    assert_eq!(ed.events("LspAttach"), vec![json(r#"{"client_id":1}"#)]);
    assert_eq!(get_clients(&ClientFilter::default()), vec![id]);
    let hover = ClientFilter {
        method: Some("textDocument/hover".into()),
        ..Default::default()
    };
    assert_eq!(get_clients(&hover), vec![id]);
    let defn = ClientFilter {
        method: Some("textDocument/definition".into()),
        ..Default::default()
    };
    assert!(get_clients(&defn).is_empty());

    // Reuse: same name and root attaches the running client.
    ed.add_buf(
        2,
        FakeBuf {
            name: "/w/b.lua".into(),
            lines: vec![],
            filetype: "lua".into(),
        },
    );
    let opts = StartOpts {
        bufnr: Some(Bufnr(2)),
        ..Default::default()
    };
    assert_eq!(start(&cfg, &opts), Some(id));
    assert_eq!(methods(&wire), ["textDocument/didOpen"]);

    // Request, completion, LspRequest bookkeeping.
    let got = Rc::new(RefCell::new(None));
    let g = got.clone();
    let handler: Handler = Rc::new(move |err, result, ctx| {
        *g.borrow_mut() = Some((err.cloned(), result.cloned(), ctx.request_id));
        HandlerOutcome::Nothing
    });
    let rid = request(
        id,
        "textDocument/hover",
        Some(json("{}")),
        Some(handler),
        Some(Bufnr(1)),
    )
    .unwrap()
    .unwrap();
    assert_eq!(rid, 2);
    assert!(with_client_ref(id, |c| c.requests.contains_key(&2)).unwrap());
    server_says(id, r#"{"jsonrpc":"2.0","id":2,"result":{"contents":"hi"}}"#);
    assert_eq!(
        *got.borrow(),
        Some((None, Some(json(r#"{"contents":"hi"}"#)), Some(2)))
    );
    let kinds: Vec<_> = ed
        .events("LspRequest")
        .iter()
        .map(|d| d.get("request").unwrap().get("type").unwrap().clone())
        .collect();
    assert_eq!(
        kinds,
        [Json::Str("pending".into()), Json::Str("complete".into())]
    );

    // Cancel: $/cancelRequest goes out, the ack clears the entry, no callback.
    let called = Rc::new(Cell::new(false));
    let c2 = called.clone();
    let handler: Handler = Rc::new(move |_, _, _| {
        c2.set(true);
        HandlerOutcome::Nothing
    });
    methods(&wire);
    let rid = request(id, "fake/slow", None, Some(handler), None)
        .unwrap()
        .unwrap();
    assert!(cancel_request(id, rid));
    assert_eq!(methods(&wire), ["fake/slow", "$/cancelRequest"]);
    server_says(id, r#"{"id":3,"error":{"code":-32800,"message":"c"}}"#);
    assert!(!called.get());
    assert!(with_client_ref(id, |c| c.requests.is_empty()).unwrap());

    // Unknown server request -> MethodNotFound.
    server_says(id, r#"{"id":"s","method":"bogus/req","params":{}}"#);
    let reply = wire.borrow_mut().take_messages();
    assert_eq!(
        reply,
        vec![json(
            r#"{"jsonrpc":"2.0","id":"s","error":{"code":-32601,"message":"MethodNotFound"}}"#
        )]
    );

    // Detach sends didClose and LspDetach.
    buf_detach_client(Bufnr(2), id);
    assert_eq!(methods(&wire), ["textDocument/didClose"]);
    assert_eq!(ed.events("LspDetach").len(), 1);
    buf_detach_client(Bufnr(2), id);
    assert!(
        ed.messages
            .borrow()
            .last()
            .unwrap()
            .contains("Cannot detach")
    );

    // stop: shutdown, then exit on the reply.
    stop(id, None);
    assert!(is_stopped(id));
    assert_eq!(methods(&wire), ["shutdown"]);
    server_says(id, r#"{"id":4,"result":null}"#);
    assert_eq!(methods(&wire), ["exit"]);
    wire.borrow_mut().closing = true;
    on_exit(id, 0, 0);
    run_scheduled();
    assert!(get_client_by_id(id).is_none());
    assert!(
        ed.messages
            .borrow()
            .iter()
            .all(|m| !m.contains("quit with"))
    );
}

#[test]
fn stop_with_timeout_forces_after_deferred_timer() {
    let (ed, wire, mut cfg) = memory_setup();
    cfg.exit_timeout = Some(StopMode::ForceAfter(50));
    let id = start(&cfg, &StartOpts::default()).unwrap();
    server_says(id, r#"{"id":1,"result":{"capabilities":{}}}"#);
    stop(id, None);
    assert!(!wire.borrow().terminated);
    let (ms, fire) = ed.deferred.borrow_mut().pop().unwrap();
    assert_eq!(ms, 50);
    fire();
    assert!(wire.borrow().terminated);
}

#[test]
fn uninitialized_stop_terminates_and_errors_are_reported() {
    let (ed, wire, cfg) = memory_setup();
    let id = start(&cfg, &StartOpts::default()).unwrap();
    on_read(id, ReadEvent::Data(b"Content-Length: x\r\n\r\n".to_vec()));
    assert!(wire.borrow().terminated);
    assert!(
        ed.messages
            .borrow()
            .iter()
            .any(|m| m.contains("INVALID_SERVER_MESSAGE"))
    );
    wire.borrow_mut().terminated = false;
    stop(id, None);
    assert!(wire.borrow().terminated);
    on_exit(id, 1, 0);
    run_scheduled();
    let want = format!(
        "Client mem quit with exit code 1 and signal 0. Check log for errors: {}",
        crate::runtime_rs::lsp::log::get_filename()
    );
    assert!(want.ends_with("/rvi-lsp-test-log/lsp.log"));
    assert!(ed.messages.borrow().contains(&want));
}

#[test]
fn spawn_failure_is_notified() {
    let (ed, _wire, mut cfg) = memory_setup();
    cfg.cmd = Some(Cmd::Argv(vec!["no-such-ls".into()]));
    assert_eq!(start(&cfg, &StartOpts::default()), None);
    assert_eq!(
        ed.messages.borrow().last().unwrap(),
        "Spawning language server with cmd: `{ \"no-such-ls\" }` failed. The language server is either not installed, missing from PATH, or not executable."
    );
}

/// The wire differential's Rust half. `tests/lsp_rs_wire_verify.py` sets
/// `LSP_RS_WIRE_ROOT` and compares the trace with the C oracle's.
#[test]
fn wire_scenario_over_process_transport() {
    let root = match std::env::var("LSP_RS_WIRE_ROOT") {
        Ok(root) => PathBuf::from(root),
        Err(_) => {
            let root = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("lsp-rs-wire-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("proj/sub")).unwrap();
            std::fs::create_dir_all(root.join("proj/.fakeroot")).unwrap();
            std::fs::write(root.join("proj/sub/main.fake"), "hello\nworld\n").unwrap();
            root
        }
    };
    let trace = root.join("trace.jsonl");
    let _ = std::fs::remove_file(&trace);
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/lsp_rs/fake_server.py");
    let file = root.join("proj/sub/main.fake");

    let ed = Rc::new(FakeEditor {
        cwd: root.clone(),
        ..Default::default()
    });
    let text = std::fs::read_to_string(&file).unwrap();
    ed.add_buf(
        1,
        FakeBuf {
            name: file.to_string_lossy().into(),
            lines: text.lines().map(str::to_string).collect(),
            filetype: String::new(),
        },
    );
    let (spawner, rx) = process_spawner();
    install(ed.clone(), Rc::new(spawner));

    let ready = Rc::new(Cell::new(false));
    let r = ready.clone();
    let ready_handler: Handler = Rc::new(move |_, _, _| {
        r.set(true);
        HandlerOutcome::Nothing
    });
    config(
        "fake",
        &ClientConfig {
            cmd: Some(Cmd::Argv(vec![
                "python3".into(),
                server.to_string_lossy().into(),
                trace.to_string_lossy().into(),
            ])),
            filetypes: Some(vec!["fakelang".into()]),
            root_markers: Some(vec![vec![".fakeroot".into()]]),
            settings: Some(json(r#"{"fake":{"opt":1,"name":"x"}}"#)),
            init_options: Some(json(r#"{"flag":true}"#)),
            handlers: Some(HashMap::from([("fake/ready".to_string(), ready_handler)])),
            ..Default::default()
        },
    )
    .unwrap();
    enable(&["fake"], true).unwrap();
    ed.bufs.borrow_mut().get_mut(&1).unwrap().filetype = "fakelang".into();
    on_filetype(Bufnr(1));

    let timeout = Duration::from_secs(5);
    let attached = ClientFilter {
        bufnr: Some(Bufnr(1)),
        ..Default::default()
    };
    assert!(
        pump(&rx, timeout, || get_clients(&attached).len() == 1),
        "client"
    );
    let id = get_clients(&attached)[0];
    assert!(pump(&rx, timeout, || ready.get()), "ready");

    let uri = super::super::client::uri_from_fname(&file.to_string_lossy());
    let hover = Rc::new(RefCell::new(None));
    let h = hover.clone();
    let handler: Handler = Rc::new(move |_, result, _| {
        *h.borrow_mut() = result.cloned();
        HandlerOutcome::Nothing
    });
    let params = json(&format!(
        r#"{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":0,"character":1}}}}"#
    ));
    request(
        id,
        "textDocument/hover",
        Some(params),
        Some(handler),
        Some(Bufnr(1)),
    )
    .unwrap();
    assert!(pump(&rx, timeout, || hover.borrow().is_some()), "hover");

    let noop: Handler = Rc::new(|_, _, _| HandlerOutcome::Nothing);
    let slow = request(
        id,
        "fake/slow",
        Some(json(r#"{"n":1}"#)),
        Some(noop),
        Some(Bufnr(1)),
    )
    .unwrap()
    .unwrap();
    cancel_request(id, slow);
    assert!(
        pump(&rx, timeout, || with_client_ref(id, |c| c
            .requests
            .is_empty())
        .unwrap()),
        "cancel ack"
    );

    stop(id, None);
    assert!(
        pump(&rx, timeout, || get_client_by_id(id).is_none()),
        "exit"
    );

    let lines = std::fs::read_to_string(&trace).unwrap();
    let methods: Vec<String> = lines
        .lines()
        .map(|l| {
            let m = json(l);
            m.get("method")
                .and_then(Json::as_str)
                .map_or_else(|| "<response>".to_string(), str::to_string)
        })
        .collect();
    assert_eq!(
        methods,
        [
            "initialize",
            "initialized",
            "workspace/didChangeConfiguration",
            "textDocument/didOpen",
            "<response>",
            "textDocument/hover",
            "fake/slow",
            "$/cancelRequest",
            "shutdown",
            "exit"
        ]
    );
    if std::env::var("LSP_RS_WIRE_ROOT").is_err() {
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn filetype_waits_for_root_callback_before_starting_client() {
    let (_ed, wire, mut cfg) = memory_setup();
    let callback = Rc::new(RefCell::new(None::<crate::runtime_rs::lsp::client::OnDir>));
    let seen = callback.clone();
    cfg.root_dir = Some(RootDir::Fn(Rc::new(move |buf, on_dir| {
        assert_eq!(buf, Bufnr(1));
        *seen.borrow_mut() = Some(on_dir);
        Ok(())
    })));
    config("mem", &cfg).unwrap();
    enable(&["mem"], true).unwrap();

    on_filetype(Bufnr(1));
    assert!(methods(&wire).is_empty());
    let on_dir = callback.borrow_mut().take().unwrap();
    on_dir(Some("/deferred".into()));
    assert!(methods(&wire).is_empty());
    run_scheduled();

    let messages = wire.borrow_mut().take_messages();
    assert_eq!(messages.len(), 1);
    assert_eq!(
        messages[0].get("method").and_then(Json::as_str),
        Some("initialize")
    );
    let params = messages[0].get("params").unwrap();
    assert_eq!(
        params.get("rootUri").and_then(Json::as_str),
        Some("file:///deferred")
    );
}

#[test]
fn progress_notifications_keep_title_until_end() {
    let (ed, _, cfg) = memory_setup();
    let id = start(&cfg, &StartOpts::default()).unwrap();
    for (kind, title) in [
        ("begin", r#","title":"indexing""#),
        ("report", ""),
        ("end", ""),
        ("report", ""),
    ] {
        server_says(
            id,
            &format!(
                r#"{{"jsonrpc":"2.0","method":"$/progress","params":{{"token":"idx","value":{{"kind":"{kind}"{title}}}}}}}"#
            ),
        );
    }
    let events = ed.events("LspProgress");
    let titles = events
        .iter()
        .map(|event| {
            event
                .get("params")
                .and_then(|params| params.get("value"))
                .and_then(|value| value.get("title"))
                .and_then(Json::as_str)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        titles,
        [Some("indexing"), Some("indexing"), Some("indexing"), None]
    );
}

#[test]
fn request_flushes_changed_text_before_server_reads_it() {
    let (ed, wire, cfg) = memory_setup();
    let id = start(&cfg, &StartOpts::default()).unwrap();
    server_says(
        id,
        r#"{"jsonrpc":"2.0","id":1,"result":{"capabilities":{"textDocumentSync":{"openClose":true,"change":2}}}}"#,
    );
    wire.borrow_mut().take_messages();

    ed.bufs.borrow_mut().get_mut(&1).unwrap().lines = vec!["xy".into()];
    assert!(!on_lines(Bufnr(1), 9, 0, 1, 1));
    assert!(wire.borrow_mut().take_messages().is_empty());

    let done: Handler = Rc::new(|_, _, _| HandlerOutcome::Nothing);
    request(id, "fake/readText", None, Some(done), Some(Bufnr(1))).unwrap();
    let messages = wire.borrow_mut().take_messages();
    assert_eq!(messages.len(), 2);
    assert_eq!(
        messages[0].get("method").and_then(Json::as_str),
        Some("textDocument/didChange")
    );
    let params = messages[0].get("params").unwrap();
    assert_eq!(
        params.get("textDocument").unwrap().get("version"),
        Some(&Json::Int(9))
    );
    assert_eq!(
        messages[1].get("method").and_then(Json::as_str),
        Some("fake/readText")
    );
}

#[test]
fn server_message_action_replies_after_asynchronous_selection() {
    let (ed, wire, cfg) = memory_setup();
    let id = start(&cfg, &StartOpts::default()).unwrap();
    wire.borrow_mut().take_messages();
    server_says(
        id,
        r#"{"id":"question","method":"window/showMessageRequest","params":{"type":3,"message":"Select","actions":[{"title":"First"},{"title":"Second"}]}}"#,
    );
    assert!(wire.borrow_mut().take_messages().is_empty());

    let choose = ed.choices.borrow_mut().pop().unwrap();
    choose(Some((
        Object::Dict(vec![("title".into(), Object::Str("Second".into()))]),
        2,
    )));
    assert_eq!(
        wire.borrow_mut().take_messages(),
        [json(
            r#"{"jsonrpc":"2.0","id":"question","result":{"title":"Second"}}"#
        )]
    );
}

#[test]
fn rs027_incremental_sync_fetches_only_changed_range() {
    let (ed, wire, mut cfg) = memory_setup();
    let lines: Vec<String> = (0..1000).map(|i| format!("local v_{i} = {i}")).collect();
    ed.bufs.borrow_mut().get_mut(&1).unwrap().lines = lines;
    cfg.flags = Some(crate::runtime_rs::lsp::client::ClientFlags {
        debounce_text_changes: Some(0),
        ..Default::default()
    });
    let id = start(&cfg, &StartOpts::default()).unwrap();
    let init_id = wire.borrow_mut().take_messages()[0]
        .get("id")
        .unwrap()
        .as_i64()
        .unwrap();
    server_says(
        id,
        &format!(
            r#"{{"id":{init_id},"result":{{"capabilities":{{"textDocumentSync":{{"openClose":true,"change":2}}}}}}}}"#
        ),
    );
    wire.borrow_mut().take_messages();
    ed.lines_fetched.set(0);

    ed.bufs.borrow_mut().get_mut(&1).unwrap().lines[500] = "local v_500 = 9999".into();
    assert!(!on_lines(Bufnr(1), 2, 500, 501, 501));

    let fetched = ed.lines_fetched.get();
    assert!(
        fetched <= 1,
        "RS-027: expected incremental didChange to fetch only the 1 changed line, got {fetched}"
    );
    let messages = wire.borrow_mut().take_messages();
    assert_eq!(messages.len(), 1);
    assert_eq!(
        messages[0].get("method").and_then(Json::as_str),
        Some("textDocument/didChange")
    );
}
