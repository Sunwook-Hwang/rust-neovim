//! UI-client controllers own sequencing and borrow RPC/TUI/OS services.
#[path = "ui_client_retired.rs"]
pub(crate) mod retired;
use crate::event::unpacker::GridEvent;
use crate::event::{channel, packer::Item, socket};
use crate::input::tui::stream::send;
use crate::script::api_own::ApiOwned;
use crate::{
    api::helpers::{array_items, dict_pairs, string_bytes},
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString},
    event_args::{self, ApiValue, Arg},
    highlight::{HlAttrs, core::dictionary::KeyHighlight},
};
use core::cell::RefCell;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use reovim_base::editor_globals;
use std::ffi::{CStr, CString};

/// Safe Rust runtime state for UI client TUI/restart bookkeeping, replacing all 7 raw `SyncCell`
/// globals in `ui_client_retired.rs`.
struct UiClientState {
    tui_width: i32,
    tui_height: i32,
    tui_term: CString,
    tui_rgb: bool,
    /// The arguments of the last "restart" event, until the old server is gone.
    pending_restart: Option<ApiOwned<ApiArray>>,
}

impl UiClientState {
    fn new() -> Self {
        Self {
            tui_width: 0,
            tui_height: 0,
            tui_term: CString::default(),
            tui_rgb: false,
            pending_restart: None,
        }
    }

    fn set_size(&mut self, width: i32, height: i32) {
        self.tui_width = width;
        self.tui_height = height;
    }

    fn set_started(&mut self, width: i32, height: i32, term: CString, rgb: bool) {
        self.tui_width = width;
        self.tui_height = height;
        self.tui_term = term;
        self.tui_rgb = rgb;
    }

    fn attach_params(&self) -> (i32, i32, CString, bool) {
        (
            self.tui_width,
            self.tui_height,
            self.tui_term.clone(),
            self.tui_rgb,
        )
    }
}

std::thread_local! {
    static CLIENT_STATE: RefCell<UiClientState> = RefCell::new(UiClientState::new());
}

#[inline]
fn with_client_state<R>(f: impl FnOnce(&mut UiClientState) -> R) -> R {
    CLIENT_STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The width and height of a `grid_resize` event: `[grid, width, height]`, all integers.
fn grid_size(args: &ApiArray) -> Option<(i64, i64)> {
    match event_args::leading(args) {
        Some([Arg::Int(_), Arg::Int(width), Arg::Int(height)]) => Some((width, height)),
        _ => None,
    }
}

/// Pure Safe Rust span calculation for `raw_line` events (`(end_col, clear_col)`).
fn raw_line_span(start_col: i32, column: i32, clear: i32) -> (i64, i64) {
    let end = i64::from(start_col.wrapping_add(column));
    let clear_end = end + i64::from(clear);
    (end, clear_end)
}

/// The first argument of an event whose first argument must be text.
fn leading_text(args: &ApiArray) -> Option<&ApiString> {
    match ApiValue::decode(array_items(args).first()?) {
        Some(ApiValue::String(text)) => Some(text),
        _ => None,
    }
}

/// The server is this binary (`start_server` spawned it with `--embed`), so it
/// understands rvi-only UI options. Cleared when `:connect` switches servers.
static OWN_SERVER: AtomicBool = AtomicBool::new(false);
/// The last `nvim_ui_attach` asked for `rvi_ascii_runs`, so `grid_line` cells may
/// carry `[text, attr, 0]` runs that the unpacker expands byte by byte.
static ASCII_RUNS: AtomicBool = AtomicBool::new(false);

pub(crate) fn ascii_runs_negotiated() -> bool {
    ASCII_RUNS.load(Relaxed)
}
pub use crate::value::abi_types::UiClientHandler as Handler;
fn empty_key_highlight() -> KeyHighlight {
    KeyHighlight::default()
}

/// A value of the version table, which has no lists.
fn version_item(value: &ApiObject) -> Item<'_> {
    match ApiValue::decode(value) {
        Some(ApiValue::Boolean(value)) => Item::Boolean(value),
        Some(ApiValue::Integer(value)) => Item::Integer(value),
        Some(ApiValue::String(value)) => Item::Text(string_bytes(value)),
        _ => Item::Nil,
    }
}

/// Extracts the `"version"` map from `api_metadata()` into msgpack items, or `None` if malformed.
fn metadata_version_items(metadata: &ApiObject) -> Option<Vec<(&[u8], Item<'_>)>> {
    let ApiValue::Dict(entries) = ApiValue::decode(metadata)? else {
        return None;
    };
    let entry = dict_pairs(entries)
        .iter()
        .find(|entry| string_bytes(&entry.key) == b"version")?;
    let ApiValue::Dict(version) = ApiValue::decode(&entry.value)? else {
        return None;
    };
    Some(
        dict_pairs(version)
            .iter()
            .map(|pair| (string_bytes(&pair.key), version_item(&pair.value)))
            .collect(),
    )
}

fn attach(width: i32, height: i32, term: Option<&CStr>, rgb: bool) {
    let mut opts: Vec<(&[u8], Item<'_>)> = vec![
        (b"rgb", Item::Boolean(rgb)),
        (b"ext_linegrid", Item::Boolean(true)),
        (b"ext_termcolors", Item::Boolean(true)),
    ];
    let ascii_runs = OWN_SERVER.load(Relaxed);
    ASCII_RUNS.store(ascii_runs, Relaxed);
    if ascii_runs {
        opts.push((b"rvi_ascii_runs", Item::Boolean(true)));
        opts.push((b"rvim_clipboard", Item::Boolean(true)));
    }
    if let Some(term) = term {
        opts.push((b"term_name", Item::Text(term.to_bytes())));
    }
    opts.extend([
        (
            b"term_colors".as_slice(),
            Item::Integer(editor_globals::t_colors().into()),
        ),
        (b"stdin_tty", Item::Boolean(editor_globals::stdin_isatty())),
        (
            b"stdout_tty",
            Item::Boolean(editor_globals::stdout_isatty()),
        ),
    ]);
    if editor_globals::ui_client_forward_stdin() {
        opts.push((b"stdin_fd", Item::Integer(3)));
        editor_globals::set_ui_client_forward_stdin(false);
    }
    send(
        c"nvim_ui_attach",
        &[
            Item::Integer(width.into()),
            Item::Integer(height.into()),
            Item::Map(&opts),
        ],
    );
    editor_globals::set_ui_client_attached(true);
    crate::profile::startup::show_message(c"nvim_ui_attach", None);
    if !ascii_runs {
        // Another server can be an nvim, which refuses an unknown option here without refusing the screen.
        send(
            c"nvim_ui_set_option",
            &[Item::Text(b"rvim_clipboard"), Item::Boolean(true)],
        );
    }
    let m = crate::api::incoming::reovim_api_direct_api_metadata();
    let version = metadata_version_items(&m).unwrap_or_else(|| {
        retired::reovim_ui_client_log(0, Some("api_metadata"), None, 0);
        Vec::new()
    });
    let info = [
        (b"website".as_slice(), Item::Text(b"https://neovim.io")),
        (b"license", Item::Text(b"Apache 2")),
        (b"pid", Item::Integer(std::process::id().into())),
    ];
    send(
        c"nvim_set_client_info",
        &[
            Item::Text(b"nvim-tui"),
            Item::Map(&version),
            Item::Text(b"ui"),
            Item::List(&[]),
            Item::Map(&info),
        ],
    );
    crate::profile::startup::show_message(c"nvim_set_client_info", None);
}
pub fn reovim_ui_client_start_server(exepath: &CStr, args: &[CString]) -> u64 {
    let Some((name, rest)) = args.split_first() else {
        return 0;
    };
    let argv = core::iter::once(name.clone())
        .chain([c"--embed".to_owned()])
        .chain(rest.iter().cloned())
        .collect();
    let channel = retired::reovim_ui_client_start_job(argv, exepath.to_owned());
    if channel == 0 {
        return 0;
    }
    OWN_SERVER.store(true, Relaxed);
    if reovim_base::editor_globals::ui_client_forward_stdin() {
        let tty = reovim_base::editor_globals::stderr_isatty();
        retired::reovim_ui_client_replace_stdin(if tty { 2 } else { 1 });
    }
    channel
}
fn resize(args: ApiArray) {
    let Some((width, height)) = grid_size(&args) else {
        retired::reovim_ui_client_log(0, Some("grid_resize"), None, 0);
        return;
    };
    crate::tui::with_active(|tui| tui.grid_resize(width, height));
    if editor_globals::grid_line_buf_size() < width as usize {
        editor_globals::set_grid_line_buf_size(width as usize);
    }
}
fn attributes(d: ApiDict, rgb: bool) -> HlAttrs {
    let mut err = ApiError::NONE;
    let mut key = empty_key_highlight();
    let mut url = false;
    if !retired::reovim_ui_client_parse_highlight(d, &mut key, &mut err, &mut url) {
        return HlAttrs {
            rgb_ae_attr: 0,
            cterm_ae_attr: 0,
            rgb_fg_color: -1,
            rgb_bg_color: -1,
            rgb_sp_color: -1,
            cterm_fg_color: 0,
            cterm_bg_color: 0,
            hl_blend: -1,
            url: -1,
        };
    }
    let mut attrs =
        crate::highlight::core::dictionary::dict2hlattrs(&key, rgb, None, None, &mut err);
    if url {
        attrs.url =
            crate::script::api_value::text_or_null(&key.url).map_or(-1, crate::tui::add_url);
    }
    attrs
}
/// `bytes` up to the NUL.
fn text_of(bytes: &[u8]) -> &[u8] {
    bytes.split(|&b| b == 0).next().unwrap_or_default()
}
/// Connects to the server at `address`, a text with its NUL.
fn connect_event(address: Vec<u8>) {
    match connect_to(text_of(&address)) {
        Ok(channel) => use_channel(channel, 3),
        Err(error) => {
            log_connect_error(1, text_of(&address), error);
            reovim_base::editor_globals::set_ui_client_exit_status(1);
            retired::os_exit(1);
        }
    }
}
fn connect_to(address: &[u8]) -> Result<u64, &'static CStr> {
    crate::event::channel::retired::channel_connect(
        crate::event::socket::is_tcp_address(address),
        &CString::new(address).unwrap_or_default(),
        true,
        Default::default(),
        50,
    )
}
fn log_connect_error(kind: i32, address: &[u8], error: &CStr) {
    retired::reovim_ui_client_log(
        kind,
        Some(&String::from_utf8_lossy(address)),
        Some(&error.to_string_lossy()),
        0,
    );
}
/// Attaches the UI to the server of `channel`; `kind` is the message of the log.
fn use_channel(channel: u64, kind: i32) {
    reovim_base::editor_globals::set_ui_client_channel_id(channel);
    let (width, height, term, rgb) = with_client_state(|s| s.attach_params());
    attach(width, height, Some(&term), rgb);
    retired::reovim_ui_client_log(kind, None, None, channel);
}
fn restart() {
    let Some(args) = with_client_state(|state| state.pending_restart.take()) else {
        return;
    };
    if let Some(text) = leading_text(args.get()) {
        let address = text_of(string_bytes(text));
        match connect_to(address) {
            Ok(channel) => use_channel(channel, 4),
            Err(error) => log_connect_error(2, address, error),
        }
    } else {
        retired::reovim_ui_client_log(0, Some("restart"), None, 0);
    }
}
fn run() -> ! {
    let crate::tui::Started {
        width,
        height,
        term,
        rgb,
    } = crate::tui::start();
    attach(width, height, Some(&term), rgb);
    with_client_state(|s| s.set_started(width, height, term, rgb));
    if std::env::var_os("__NVIM_TEST_LOG").is_some_and(|v| !v.is_empty()) {
        retired::reovim_ui_client_log(5, None, None, 0);
    }
    crate::profile::reovim_startup_finish();
    loop {
        retired::reovim_ui_client_process_events();
    }
}
pub fn reovim_ui_client_attach(width: i32, height: i32, term: Option<&CStr>, rgb: bool) {
    attach(width, height, term, rgb);
}
pub fn reovim_ui_client_detach() {
    send(c"nvim_ui_detach", &[]);
    editor_globals::set_ui_client_attached(false);
}
pub fn reovim_ui_client_run() -> ! {
    run()
}
pub fn reovim_ui_client_stop() {
    reovim_base::editor_globals::set_ui_client_attached(false);
    if crate::tui::with_active(|tui| !tui.is_stopped()) == Some(true) {
        crate::tui::stop();
    }
}
pub fn reovim_ui_client_set_size(width: i32, height: i32) {
    if editor_globals::ui_client_attached() {
        let args = [Item::Integer(width.into()), Item::Integer(height.into())];
        send(c"nvim_ui_try_resize", &args);
    }
    with_client_state(|s| s.set_size(width, height));
}
/// The handler of the redraw event `name`. Without a function when there is no such event.
pub fn reovim_ui_client_get_redraw_handler(name: &[u8]) -> Handler {
    usize::try_from(retired::ui_client_handler_hash_bytes(name)).map_or(
        Handler { function: None },
        |hash| Handler {
            function: Some(retired::EVENT_HANDLERS[hash]),
        },
    )
}
pub extern "C" fn reovim_handle_ui_client_redraw(
    _channel: u64,
    _args: ApiArray,
    _arena: Option<&mut crate::allocation::Arena>,
    error: &mut ApiError,
) -> ApiObject {
    crate::api::helpers::set_error(error, 1, b"'redraw' cannot be sent as a request");
    ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
pub fn reovim_ui_client_dict2hlattrs(d: ApiDict, rgb: bool) -> HlAttrs {
    attributes(d, rgb)
}
pub extern "C" fn reovim_ui_client_event_grid_resize(args: ApiArray) {
    resize(args);
}
pub extern "C" fn reovim_ui_client_event_grid_line(args: ApiArray) {
    // `unpacker::read_redraw` routes `grid_line` directly to `reovim_ui_client_event_raw_line`;
    // log an error instead of aborting if a caller invokes the table entry directly.
    let _ = args;
    retired::reovim_ui_client_log(0, Some("grid_line"), None, 0);
}
/// Draw the cells that a `grid_line` event carried.
pub fn reovim_ui_client_event_raw_line(line: &GridEvent) {
    let [_, row, start] = line.args;
    let cells = line.row.cells();
    let (_, clear) = raw_line_span(start, cells.len() as i32, line.clear);
    crate::tui::with_active(|tui| {
        tui.raw_line(row, start, clear as i32, line.attr, line.wrap, cells)
    });
}
pub extern "C" fn reovim_ui_client_event_connect(args: ApiArray) {
    let Some(text) = leading_text(&args) else {
        retired::reovim_ui_client_log(6, Some("connect"), None, 0);
        return;
    };
    OWN_SERVER.store(false, Relaxed);
    retired::reovim_ui_client_enqueue_connect(string_bytes(text));
    reovim_base::editor_globals::set_ui_client_channel_id(u64::MAX);
}
pub extern "C" fn reovim_ui_client_event_restart(args: ApiArray) {
    let restart = Some(ApiOwned::<ApiArray>::copy_of(&args));
    let old = with_client_state(|state| core::mem::replace(&mut state.pending_restart, restart));
    drop(old);
}
pub fn reovim_ui_client_attach_to_restarted_server() {
    restart();
}
pub extern "C" fn reovim_ui_client_event_error_exit(args: ApiArray) {
    let Some([Arg::Int(status)]) = event_args::leading(&args) else {
        retired::reovim_ui_client_log(0, Some("error_exit"), None, 0);
        return;
    };
    reovim_base::editor_globals::set_ui_client_error_exit(status as i32);
}
pub fn reovim_ui_client_free_all_mem() {
    crate::tui::free_all_mem();
}
#[cfg(test)]
mod tests {
    use super::*;

    fn integer(n: i64) -> ApiObject {
        ApiObject {
            kind: 2,
            data: ApiData { integer: n },
        }
    }

    /// A string object that borrows `text`, which must outlive it.
    const fn text(text: &CStr) -> ApiObject {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: text.as_ptr().cast_mut().cast(),
                    size: text.count_bytes(),
                },
            },
        }
    }

    #[test]
    fn ui_client_state_lifecycle() {
        let mut s = UiClientState::new();
        s.set_started(120, 40, c"xterm-256color".to_owned(), true);
        assert_eq!(s.attach_params().0, 120);
        assert_eq!(s.attach_params().1, 40);
        assert!(s.attach_params().3);

        s.set_size(100, 30);
        assert_eq!((s.tui_width, s.tui_height), (100, 30));
    }

    #[test]
    fn event_arguments_are_checked_by_count_and_type() {
        let event = |objects: &mut [ApiObject]| ApiArray {
            size: objects.len(),
            capacity: objects.len(),
            items: objects.as_mut_ptr(),
        };
        let name = text(c"addr");
        let mut size = [integer(1), integer(80), integer(24)];
        assert_eq!(grid_size(&event(&mut size)), Some((80, 24)));
        assert_eq!(grid_size(&event(&mut size[..2])), None);
        size[1] = name;
        assert_eq!(grid_size(&event(&mut size)), None);

        assert_eq!(
            leading_text(&event(&mut [name])).map(string_bytes),
            Some(&b"addr"[..])
        );
        assert!(leading_text(&event(&mut [integer(1)])).is_none());
        assert!(leading_text(&event(&mut [])).is_none());
    }

    #[test]
    fn raw_line_span_ends_after_the_cleared_cells() {
        assert_eq!(raw_line_span(5, 10, 4), (15, 19));
    }

    #[test]
    fn empty_constructors() {
        let key = super::empty_key_highlight();
        assert_eq!(key.present, 0);
        assert!(!key.bold);
        assert!(key.url.data.is_null());
    }

    #[test]
    fn metadata_version_items_extracts_version_or_returns_none() {
        let key = |s: &CStr| ApiString {
            data: s.as_ptr().cast_mut().cast(),
            size: s.count_bytes(),
        };
        let mut version_pairs = [
            ApiPair {
                key: key(c"major"),
                value: integer(0),
            },
            ApiPair {
                key: key(c"minor"),
                value: integer(12),
            },
        ];
        let version_dict = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: version_pairs.len(),
                    capacity: version_pairs.len(),
                    items: version_pairs.as_mut_ptr(),
                },
            },
        };
        let mut root_pairs = [ApiPair {
            key: key(c"version"),
            value: version_dict,
        }];
        let root_dict = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: root_pairs.len(),
                    capacity: root_pairs.len(),
                    items: root_pairs.as_mut_ptr(),
                },
            },
        };
        let items = metadata_version_items(&root_dict).expect("valid version dict");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, b"major");
        assert_eq!(items[1].0, b"minor");

        assert!(metadata_version_items(&integer(1)).is_none());
        let empty_dict = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: 0,
                    capacity: 0,
                    items: core::ptr::null_mut(),
                },
            },
        };
        assert!(metadata_version_items(&empty_dict).is_none());
    }
}
