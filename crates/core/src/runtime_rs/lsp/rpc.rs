//! JSON-RPC framing, messages and request bookkeeping (`rpc.lua`).

use std::collections::HashMap;

use super::json::{Json, JsonMap};

/// `vim.lsp.protocol.ErrorCodes`.
pub(crate) const ERROR_CODES: &[(&str, i64)] = &[
    ("ParseError", -32700),
    ("InvalidRequest", -32600),
    ("MethodNotFound", -32601),
    ("InvalidParams", -32602),
    ("InternalError", -32603),
    ("ServerNotInitialized", -32002),
    ("UnknownErrorCode", -32001),
    ("RequestCancelled", -32800),
    ("ContentModified", -32801),
    ("ServerCancelled", -32802),
    ("RequestFailed", -32803),
];

pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
pub(crate) const INTERNAL_ERROR: i64 = -32603;
pub(crate) const REQUEST_CANCELLED: i64 = -32800;

pub(crate) fn error_code_name(code: i64) -> Option<&'static str> {
    ERROR_CODES
        .iter()
        .find(|(_, c)| *c == code)
        .map(|(n, _)| *n)
}

/// `vim.lsp.client_errors`: `rpc.lua` kinds 1..=7 plus the four `lsp.lua` adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClientErrorKind {
    InvalidServerMessage = 1,
    InvalidServerJson = 2,
    NoResultCallbackFound = 3,
    ReadError = 4,
    NotificationHandlerError = 5,
    ServerRequestHandlerError = 6,
    ServerResultCallbackError = 7,
    BeforeInitCallbackError = 8,
    OnInitCallbackError = 9,
    OnAttachError = 10,
    OnExitCallbackError = 11,
}

impl ClientErrorKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::InvalidServerMessage => "INVALID_SERVER_MESSAGE",
            Self::InvalidServerJson => "INVALID_SERVER_JSON",
            Self::NoResultCallbackFound => "NO_RESULT_CALLBACK_FOUND",
            Self::ReadError => "READ_ERROR",
            Self::NotificationHandlerError => "NOTIFICATION_HANDLER_ERROR",
            Self::ServerRequestHandlerError => "SERVER_REQUEST_HANDLER_ERROR",
            Self::ServerResultCallbackError => "SERVER_RESULT_CALLBACK_ERROR",
            Self::BeforeInitCallbackError => "BEFORE_INIT_CALLBACK_ERROR",
            Self::OnInitCallbackError => "ON_INIT_CALLBACK_ERROR",
            Self::OnAttachError => "ON_ATTACH_ERROR",
            Self::OnExitCallbackError => "ON_EXIT_CALLBACK_ERROR",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RequestId {
    Int(i64),
    Str(String),
}

impl RequestId {
    fn into_json(self) -> Json {
        match self {
            RequestId::Int(n) => Json::Int(n),
            RequestId::Str(s) => Json::Str(s),
        }
    }

    fn from_json(value: &Json) -> Option<RequestId> {
        match value {
            Json::Int(n) => Some(RequestId::Int(*n)),
            Json::Str(s) => Some(RequestId::Str(s.clone())),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ResponseError {
    pub(crate) code: i64,
    pub(crate) message: String,
    pub(crate) data: Option<Json>,
}

impl ResponseError {
    /// `vim.lsp.rpc.rpc_response_error`: the message defaults to the code name.
    pub(crate) fn new(code: i64, message: Option<String>) -> ResponseError {
        let name = error_code_name(code).unwrap_or("UnknownErrorCode");
        ResponseError {
            code,
            message: message.unwrap_or_else(|| name.to_string()),
            data: None,
        }
    }

    pub(crate) fn to_json(&self) -> Json {
        self.clone().into_json()
    }

    fn into_json(self) -> Json {
        let mut map = vec![
            ("code".to_string(), Json::Int(self.code)),
            ("message".to_string(), Json::Str(self.message)),
        ];
        if let Some(data) = self.data {
            map.push(("data".to_string(), data));
        }
        Json::Object(map)
    }

    fn from_json(value: &Json) -> Option<ResponseError> {
        let Json::Object(_) = value else {
            return None;
        };
        let code = match value.get("code") {
            Some(Json::Int(n)) => *n,
            Some(Json::Float(f)) => *f as i64,
            _ => 0,
        };
        Some(ResponseError {
            code,
            message: value
                .get("message")
                .and_then(Json::as_str)
                .unwrap_or_default()
                .to_string(),
            data: value.get("data").cloned(),
        })
    }
}

/// One decoded JSON-RPC message. `params: None` means the key was absent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Message {
    Request {
        id: RequestId,
        method: String,
        params: Option<Json>,
    },
    Notification {
        method: String,
        params: Option<Json>,
    },
    /// `Ok(Json::Null)` is a `result: null` reply.
    Response {
        id: RequestId,
        result: Result<Json, ResponseError>,
    },
}

fn take_field(pairs: &mut Vec<(String, Json)>, key: &str) -> Option<Json> {
    let idx = pairs.iter().position(|(k, _)| k == key)?;
    Some(pairs.swap_remove(idx).1)
}

impl Message {
    /// Classifies a decoded body the way `Client:handle_body` does.
    /// `Err` hands the value back for `INVALID_SERVER_MESSAGE`.
    pub(crate) fn from_json(value: Json) -> Result<Message, Json> {
        let Json::Object(_) = &value else {
            return Err(value);
        };
        let has_method = value.get("method").and_then(Json::as_str).is_some();
        let has_id = value.get("id").is_some_and(|id| !id.is_null());
        if has_method && has_id {
            let Some(id) = value.get("id").and_then(RequestId::from_json) else {
                return Err(value);
            };
            let Json::Object(mut pairs) = value else {
                unreachable!()
            };
            let method = match take_field(&mut pairs, "method") {
                Some(Json::Str(s)) => s,
                _ => unreachable!(),
            };
            let params = take_field(&mut pairs, "params");
            return Ok(Message::Request { id, method, params });
        }
        if has_id {
            let is_ok = match (value.get("result"), value.get("error")) {
                (Some(_), None) => true,
                (None, Some(error)) if !error.is_null() => false,
                _ => return Err(value),
            };
            let Some(id) = value.get("id").and_then(RequestId::from_json) else {
                return Err(value);
            };
            if is_ok {
                let Json::Object(mut pairs) = value else {
                    unreachable!()
                };
                let result = take_field(&mut pairs, "result").expect("checked Some");
                return Ok(Message::Response {
                    id,
                    result: Ok(result),
                });
            }
            let Some(error) = value.get("error").and_then(ResponseError::from_json) else {
                return Err(value);
            };
            return Ok(Message::Response {
                id,
                result: Err(error),
            });
        }
        if value.get("id").is_some_and(Json::is_null) {
            return Err(value);
        }
        if has_method {
            let Json::Object(mut pairs) = value else {
                unreachable!()
            };
            let method = match take_field(&mut pairs, "method") {
                Some(Json::Str(s)) => s,
                _ => unreachable!(),
            };
            let params = take_field(&mut pairs, "params");
            return Ok(Message::Notification { method, params });
        }
        Err(value)
    }

    pub(crate) fn to_json(&self) -> Json {
        self.clone().into_json()
    }

    fn into_json(self) -> Json {
        let mut map: JsonMap = vec![("jsonrpc".to_string(), Json::Str("2.0".into()))];
        match self {
            Message::Request { id, method, params } => {
                map.push(("id".to_string(), id.into_json()));
                map.push(("method".to_string(), Json::Str(method)));
                if let Some(params) = params {
                    map.push(("params".to_string(), params));
                }
            }
            Message::Notification { method, params } => {
                map.push(("method".to_string(), Json::Str(method)));
                if let Some(params) = params {
                    map.push(("params".to_string(), params));
                }
            }
            Message::Response { id, result } => {
                map.push(("id".to_string(), id.into_json()));
                match result {
                    Ok(result) => map.push(("result".to_string(), result)),
                    Err(err) => map.push(("error".to_string(), err.into_json())),
                }
            }
        }
        Json::Object(map)
    }

    /// The message as `Content-Length` framed bytes.
    pub(crate) fn framed(self) -> Framed {
        Framed::json(&self.into_json())
    }
}

/// Test hook: document-sized copies made on the outgoing path (full text built,
/// params cloned, body encoded, frame assembled, LspNotify data converted).
pub(crate) static TEXT_COPIES: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

pub(crate) fn count_copy(n: u64) {
    TEXT_COPIES.fetch_add(n, core::sync::atomic::Ordering::Relaxed);
}

/// Writes `{"copies":N}` to `$RVI_LSP_SEND_STATS` at exit (test hook).
pub fn dump_send_stats() {
    if let Ok(path) = std::env::var("RVI_LSP_SEND_STATS")
        && !path.is_empty()
    {
        let copies = TEXT_COPIES.load(core::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"copies\":{copies}}}\n"));
    }
}

/// Room left in front of an encoded body for its `Content-Length` header.
const HEADER_ROOM: usize = "Content-Length: 18446744073709551615\r\n\r\n".len();

/// A framed message: header and body in one buffer, encoded in place.
pub(crate) struct Framed {
    buf: String,
    start: usize,
}

impl Framed {
    /// Encodes `value` once, after room for the header, then writes the header in front.
    pub(crate) fn json(value: &Json) -> Self {
        Self::build(&mut |out| value.encode_into(out))
    }

    /// A notification framed from borrowed params (no `Message`, no params copy).
    pub(crate) fn notification(method: &str, params: Option<&Json>) -> Self {
        Self::build(&mut |out| {
            out.push_str("{\"jsonrpc\":\"2.0\",\"method\":");
            Json::encode_str_into(method, out);
            if let Some(params) = params {
                out.push_str(",\"params\":");
                params.encode_into(out);
            }
            out.push('}');
        })
    }

    fn build(encode: &mut dyn FnMut(&mut String)) -> Self {
        count_copy(1);
        let mut buf = String::with_capacity(HEADER_ROOM + 256);
        buf.push_str(&" ".repeat(HEADER_ROOM));
        encode(&mut buf);
        let header = format!("Content-Length: {}\r\n\r\n", buf.len() - HEADER_ROOM);
        let start = HEADER_ROOM - header.len();
        buf.replace_range(start..HEADER_ROOM, &header);
        Self { buf, start }
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.buf.as_bytes()[self.start..]
    }
}

/// `format_message_with_content_length`.
pub(crate) fn frame(body: &str) -> Vec<u8> {
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FrameError {
    NoContentLength(String),
    BadContentLength(String),
}

/// Incremental reader for `Content-Length` framed bodies (`request_parser_loop`).
/// After a header error it yields nothing more, like upstream's dead coroutine.
#[derive(Default)]
pub(crate) struct Framer {
    buf: Vec<u8>,
    /// Bytes before `start` are consumed; compacted once per `feed`.
    start: usize,
    pending_len: Option<usize>,
    dead: bool,
}

impl Framer {
    /// Feeds one chunk and returns every body it completed, in order.
    /// An `Err` is always last.
    pub(crate) fn feed(&mut self, chunk: &[u8]) -> Vec<Result<Vec<u8>, FrameError>> {
        let mut out = Vec::new();
        if self.dead {
            return out;
        }
        self.buf.extend_from_slice(chunk);
        loop {
            let len = match self.pending_len {
                Some(len) => len,
                None => {
                    let Some(end) = find(&self.buf[self.start..], b"\r\n\r\n") else {
                        break;
                    };
                    let header = &self.buf[self.start..self.start + end + 2];
                    let parsed = content_length(header);
                    self.start += end + 4;
                    match parsed {
                        Ok(len) => len,
                        Err(err) => {
                            self.dead = true;
                            out.push(Err(err));
                            break;
                        }
                    }
                }
            };
            if self.buf.len() - self.start < len {
                self.pending_len = Some(len);
                break;
            }
            self.pending_len = None;
            out.push(Ok(self.buf[self.start..self.start + len].to_vec()));
            self.start += len;
        }
        // One compaction per chunk instead of a memmove per message.
        self.buf.drain(..self.start);
        self.start = 0;
        out
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// `get_content_length`: lines that are not `Content-Length` are skipped,
/// the name is case-insensitive and the value must end in `\r\n`.
fn content_length(header: &[u8]) -> Result<usize, FrameError> {
    const NAME: &[u8] = b"content-length";
    let is_ows = |b: &u8| *b == b' ' || *b == b'\t';
    for line in header.split_inclusive(|&b| b == b'\n') {
        let rest = &line[line.iter().take_while(|b| is_ows(b)).count()..];
        if rest.len() <= NAME.len()
            || !rest[..NAME.len()].eq_ignore_ascii_case(NAME)
            || rest[NAME.len()] != b':'
        {
            continue;
        }
        let value = &rest[NAME.len() + 1..];
        let value = &value[value.iter().take_while(|b| is_ows(b)).count()..];
        let Some(value) = value.strip_suffix(b"\r\n") else {
            break;
        };
        let raw = String::from_utf8_lossy(value).into_owned();
        let digits = raw.trim_matches([' ', '\t']);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(FrameError::BadContentLength(raw));
        }
        // An absurd length waits forever, as upstream's does.
        return Ok(digits.parse::<usize>().unwrap_or(usize::MAX));
    }
    Err(FrameError::NoContentLength(
        String::from_utf8_lossy(header).into_owned(),
    ))
}

/// What the owner must do with one framed body, decided by `RpcClient::on_body`.
#[derive(Debug)]
pub(crate) enum Incoming<C> {
    Request {
        id: RequestId,
        method: String,
        params: Option<Json>,
    },
    Notification {
        method: String,
        params: Option<Json>,
    },
    /// A reply to one of our requests; its callback was taken out of the table.
    /// `Ok(None)` is `result: null`.
    Reply {
        id: i64,
        result: Result<Option<Json>, ResponseError>,
        callback: C,
    },
    /// A `RequestCancelled` error: the callback is dropped, never run.
    CancelAck { id: i64 },
    /// A reply whose callback is gone (`NO_RESULT_CALLBACK_FOUND`).
    Orphan { id: i64, message: Json },
    /// `detail` is what `on_error` receives: the decode error text or the value.
    Invalid { kind: ClientErrorKind, detail: Json },
}

/// Request id counter and pending-callback table of one connection.
/// `C` is whatever the owner wants back when the reply arrives.
pub(crate) struct RpcClient<C> {
    message_index: i64,
    callbacks: HashMap<i64, C>,
}

impl<C> Default for RpcClient<C> {
    fn default() -> Self {
        RpcClient {
            message_index: 0,
            callbacks: HashMap::new(),
        }
    }
}

impl<C> RpcClient<C> {
    /// Allocates the next id. Upstream bumps the index even when the send then fails.
    pub(crate) fn next_id(&mut self) -> i64 {
        self.message_index += 1;
        self.message_index
    }

    pub(crate) fn register(&mut self, id: i64, callback: C) {
        self.callbacks.insert(id, callback);
    }

    pub(crate) fn on_body(&mut self, body: &[u8]) -> Incoming<C> {
        let decoded = match Json::parse(body) {
            Ok(value) => value,
            Err(err) => {
                return Incoming::Invalid {
                    kind: ClientErrorKind::InvalidServerJson,
                    detail: Json::Str(format!("{} at offset {}", err.message, err.offset)),
                };
            }
        };
        if super::log::enabled(super::state::LogLevel::Debug) {
            super::log::debug(&["rpc.receive".into(), (&decoded).into()]);
        }
        match Message::from_json(decoded) {
            Ok(Message::Request { id, method, params }) => Incoming::Request { id, method, params },
            Ok(Message::Notification { method, params }) => {
                Incoming::Notification { method, params }
            }
            Ok(Message::Response {
                id: RequestId::Int(id),
                result,
            }) => {
                if matches!(&result, Err(err) if err.code == REQUEST_CANCELLED) {
                    if super::log::enabled(super::state::LogLevel::Debug)
                        && let Ok(decoded) = Json::parse(body)
                    {
                        super::log::debug(&["Received cancellation ack".into(), (&decoded).into()]);
                    }
                    self.callbacks.remove(&id);
                    return Incoming::CancelAck { id };
                }
                match self.callbacks.remove(&id) {
                    Some(callback) => Incoming::Reply {
                        id,
                        result: result.map(|r| (!r.is_null()).then_some(r)),
                        callback,
                    },
                    None => Incoming::Orphan {
                        id,
                        message: Json::parse(body).unwrap_or_else(|_| {
                            Message::Response {
                                id: RequestId::Int(id),
                                result,
                            }
                            .to_json()
                        }),
                    },
                }
            }
            // We only send integer ids, so a string reply id is malformed.
            Ok(Message::Response { .. }) => Incoming::Invalid {
                kind: ClientErrorKind::InvalidServerMessage,
                detail: Json::Str("response id is not an integer".to_string()),
            },
            Err(value) => Incoming::Invalid {
                kind: ClientErrorKind::InvalidServerMessage,
                detail: value,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bodies(framer: &mut Framer, chunk: &[u8]) -> Vec<Result<String, FrameError>> {
        framer
            .feed(chunk)
            .into_iter()
            .map(|r| r.map(|b| String::from_utf8(b).unwrap()))
            .collect()
    }

    #[test]
    fn framer_handles_split_and_batched_chunks() {
        let mut stream = frame(r#"{"a":1}"#);
        stream.extend(frame(r#"{"b":"한"}"#));
        stream.extend(frame("{}"));
        for split in 1..stream.len() {
            let mut framer = Framer::default();
            let mut got = Vec::new();
            for chunk in stream.chunks(split) {
                got.extend(bodies(&mut framer, chunk));
            }
            assert_eq!(
                got,
                vec![
                    Ok(r#"{"a":1}"#.to_string()),
                    Ok(r#"{"b":"한"}"#.to_string()),
                    Ok("{}".to_string())
                ],
                "chunk size {split}"
            );
        }
    }

    #[test]
    fn framer_accepts_upstream_header_variants() {
        let mut framer = Framer::default();
        let chunk = b"server log line\ncontent-length:  2  \r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{}";
        assert_eq!(bodies(&mut framer, chunk), vec![Ok("{}".to_string())]);
        let chunk = b"Content-Type: x\r\n CONTENT-LENGTH:\t3\r\n\r\n[1]";
        assert_eq!(bodies(&mut framer, chunk), vec![Ok("[1]".to_string())]);
    }

    #[test]
    fn framer_reports_bad_headers_and_stops() {
        for (header, want) in [
            (&b"Content-Length: abc\r\n\r\n{}"[..], "abc"),
            (b"Content-Length: -5\r\n\r\n{}", "-5"),
            (b"Content-Length: 5 5\r\n\r\n{}", "5 5"),
        ] {
            let mut framer = Framer::default();
            assert_eq!(
                bodies(&mut framer, header),
                vec![Err(FrameError::BadContentLength(want.to_string()))]
            );
            assert!(bodies(&mut framer, &frame("{}")).is_empty());
        }
        let mut framer = Framer::default();
        let got = bodies(&mut framer, b"Foo: bar\r\n\r\n{}");
        assert!(matches!(
            got.as_slice(),
            [Err(FrameError::NoContentLength(_))]
        ));
    }

    #[test]
    fn framer_yields_bodies_before_an_error() {
        let mut stream = frame("{}");
        stream.extend_from_slice(b"Content-Length: x\r\n\r\n");
        let mut framer = Framer::default();
        let got = bodies(&mut framer, &stream);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Ok("{}".to_string()));
        assert!(got[1].is_err());
    }

    #[test]
    fn classifies_messages_like_handle_body() {
        let parse = |s: &str| Message::from_json(Json::parse(s.as_bytes()).unwrap());
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":"s1","method":"workspace/configuration","params":{}}"#),
            Ok(Message::Request {
                id: RequestId::Str("s1".into()),
                method: "workspace/configuration".into(),
                params: Some(Json::Object(vec![])),
            })
        );
        assert_eq!(
            parse(r#"{"id":1,"result":null}"#),
            Ok(Message::Response {
                id: RequestId::Int(1),
                result: Ok(Json::Null)
            })
        );
        assert!(matches!(
            parse(r#"{"id":2,"error":{"code":-32601,"message":"x","data":[1]}}"#),
            Ok(Message::Response {
                result: Err(ResponseError { code: -32601, .. }),
                ..
            })
        ));
        assert!(matches!(
            parse(r#"{"method":"window/logMessage"}"#),
            Ok(Message::Notification { .. })
        ));
        for bad in [
            r#"{"method":"m","id":null}"#,
            r#"{"id":1,"result":1,"error":{"code":1}}"#,
            r#"{"id":1,"result":null,"error":null}"#,
            r#"{"id":1,"error":null}"#,
            r#"{"id":1}"#,
            r#"{"id":null,"result":1}"#,
            r#"[1]"#,
            r#"{}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rpc_client_routes_replies_and_cancel_acks() {
        let mut rpc: RpcClient<&str> = RpcClient::default();
        let a = rpc.next_id();
        let b = rpc.next_id();
        rpc.register(a, "a");
        rpc.register(b, "b");
        let reply = rpc.on_body(br#"{"jsonrpc":"2.0","id":1,"result":null}"#);
        assert!(matches!(
            reply,
            Incoming::Reply {
                id: 1,
                result: Ok(None),
                callback: "a"
            }
        ));
        let ack = rpc.on_body(br#"{"id":2,"error":{"code":-32800,"message":"c"}}"#);
        assert!(matches!(ack, Incoming::CancelAck { id: 2 }));
        let late = rpc.on_body(br#"{"id":2,"result":5}"#);
        assert!(matches!(late, Incoming::Orphan { id: 2, .. }));
        assert!(matches!(
            rpc.on_body(b"{bad"),
            Incoming::Invalid {
                kind: ClientErrorKind::InvalidServerJson,
                ..
            }
        ));
    }

    #[test]
    fn borrowed_notification_frames_like_message() {
        let params = Json::Object(vec![("a".into(), Json::Str("한\n".into()))]);
        for p in [None, Some(&params)] {
            let msg = Message::Notification {
                method: "x/y".into(),
                params: p.cloned(),
            };
            assert_eq!(
                Framed::notification("x/y", p).as_bytes(),
                msg.framed().as_bytes()
            );
        }
    }

    #[test]
    fn encodes_messages_with_content_length() {
        let msg = Message::Notification {
            method: "exit".into(),
            params: None,
        };
        assert_eq!(
            msg.framed().as_bytes().to_vec(),
            b"Content-Length: 33\r\n\r\n{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_vec()
        );
        let err = Message::Response {
            id: RequestId::Str("s".into()),
            result: Err(ResponseError::new(METHOD_NOT_FOUND, None)),
        };
        assert_eq!(
            err.to_json().encode(),
            r#"{"jsonrpc":"2.0","id":"s","error":{"code":-32601,"message":"MethodNotFound"}}"#
        );
        assert_eq!(frame("한").len(), "Content-Length: 3\r\n\r\n".len() + 3);
    }

    #[test]
    fn error_code_table_matches_protocol_lua() {
        assert_eq!(error_code_name(-32800), Some("RequestCancelled"));
        assert_eq!(error_code_name(-32603), Some("InternalError"));
        assert_eq!(error_code_name(1), None);
        assert_eq!(ERROR_CODES.len(), 11);
    }
}
