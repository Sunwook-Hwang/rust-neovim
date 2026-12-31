#!/usr/bin/env python3
# make-test: skip (launched as a subprocess by tests/benchmarks/v051/rows.py)
"""Fast stdlib-only fake LSP server serving 3,000 completion items for T-BENCH."""

from __future__ import annotations

import json
import os
import sys
import time

WORDS = [
    p + s
    for p in (
        "get", "set", "make", "find", "update", "parse",
        "buffer", "window", "cursor", "line", "merge", "render",
    )
    for s in (
        "_value", "_index", "_range", "_name", "_state", "_count",
        "Item", "Handle", "List", "Map",
    )
]


def build_items(count: int) -> bytes:
    items = [
        {
            "label": f"{WORDS[i % len(WORDS)]}{i}",
            "kind": 1 + (i % 25),
            "detail": f"fn({WORDS[(i * 7) % len(WORDS)]}: usize) -> Result<(), Error>",
            "sortText": f"{(i * 7919) % 100003:08x}",
            "insertTextFormat": 1,
            "data": {"id": i, "path": f"crate::module{i % 40}"},
        }
        for i in range(count)
    ]
    return json.dumps({"isIncomplete": True, "items": items}, separators=(",", ":")).encode("utf-8")


def send_raw(out, payload: bytes) -> None:
    out.write(f"Content-Length: {len(payload)}\r\n\r\n".encode("ascii"))
    out.write(payload)
    out.flush()


def reply(req_id, body_bytes: bytes) -> bytes:
    return b'{"jsonrpc":"2.0","id":' + json.dumps(req_id).encode("utf-8") + b',"result":' + body_bytes + b"}"


def main() -> int:
    count = int(os.environ.get("FL_ITEMS", "3000"))
    delay_s = float(os.environ.get("FL_DELAY", "0"))
    items_json = build_items(count)
    inp = sys.stdin.buffer
    out = sys.stdout.buffer
    caps = json.dumps(
        {
            "capabilities": {
                "textDocumentSync": {"openClose": True, "change": 2, "save": True},
                "completionProvider": {
                    "triggerCharacters": [".", ":"],
                    "resolveProvider": False,
                },
            },
            "serverInfo": {"name": "v051-bench-fake-lsp"},
        },
        separators=(",", ":"),
    ).encode("utf-8")

    while True:
        length = 0
        while True:
            line = inp.readline()
            if not line:
                return 0
            if line in (b"\r\n", b"\n"):
                break
            if line.lower().startswith(b"content-length:"):
                length = int(line.split(b":", 1)[1].strip())
        if length <= 0:
            continue
        raw = inp.read(length)
        if len(raw) < length:
            return 0
        msg = json.loads(raw)
        method = msg.get("method")
        req_id = msg.get("id")
        if method == "initialize":
            send_raw(out, reply(req_id, caps))
        elif method == "textDocument/completion":
            if delay_s > 0:
                time.sleep(delay_s)
            send_raw(out, reply(req_id, items_json))
        elif method == "shutdown":
            send_raw(out, reply(req_id, b"null"))
        elif method == "exit":
            return 0
        elif req_id is not None:
            send_raw(out, reply(req_id, b"null"))


if __name__ == "__main__":
    raise SystemExit(main())
