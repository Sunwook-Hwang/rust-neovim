#!/usr/bin/env python3
"""Diagnostics and completion items with missing, null or wrong fields, as nvim 0.12.6.

nvim raises an error for some of them. The diagnostics shown before then stay and follow the text,
also when the message is large enough for rvim to parse it on a worker thread.

Usage: lsp_malformed_items_parity.py [rvi-binary]
"""

from __future__ import annotations

import itertools
import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]
SERVER = r"""
import json, sys
source, sink = sys.stdin.buffer, sys.stdout.buffer
cases = json.load(open("cases.json"))
def send(message, pad=0):
    body = json.dumps({"jsonrpc": "2.0"} | message).encode()
    body = body[:-1] + b" " * pad + body[-1:]
    sink.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sink.flush()
while True:
    size = 0
    while (line := source.readline()) != b"\r\n":
        if not line:
            sys.exit()
        size = int(line.split(b":")[1])
    message = json.loads(source.read(size))
    method, number, params = message["method"], message.get("id"), message.get("params")
    if method == "initialize":
        send({"id": number, "result": {"capabilities": {}}})
    elif method == "exit":
        sys.exit()
    elif method == "test/publish":
        payload = dict(cases["publish"][params["case"]])
        payload.setdefault("uri", params["uri"])
        send({"method": "textDocument/publishDiagnostics", "params": payload}, params["pad"])
        send({"id": number, "result": 1})
    elif method == "test/items":
        send({"id": number, "result": cases["items"]})
    elif number is not None:
        send({"id": number, "result": None})
"""
CASES = r"""
vim.o.swapfile = false
local out = io.open('results', 'w')
local function note(...) out:write(vim.json.encode({...}), '\n') end
local function plain(message) return (tostring(message):gsub('\n?stack traceback.*', ''):gsub('[^%s"]*%.lua:%d+: ', ''):gsub('shared:%d+: ', '')) end
-- Without the addresses of tables, and with a table that is there twice as two tables.
local function show(value) return (vim.inspect(vim.deepcopy(value, true)):gsub('0x%x+', '0x')) end
local id = assert(vim.lsp.start({name = 'fake', cmd = {vim.env.TEST_PYTHON, '-IS', 'server.py'}}))
local client = vim.lsp.get_client_by_id(id)
assert(vim.wait(20000, function() return client.initialized end, 5))
local function ask(method, params)
  local answer
  assert(client:request(method, params, function(_, result) answer = {result} end))
  assert(vim.wait(20000, function() return answer end, 1), method)
  return answer[1]
end

local changed
vim.api.nvim_create_autocmd('DiagnosticChanged', {callback = function(args)
  changed[#changed + 1] = vim.tbl_map(function(d) return d.message end, args.data.diagnostics)
end})
local sizes = vim.json.decode(io.open('sizes.json'):read('*a'))
for case = 0, sizes.publish - 1 do
  for _, pad in ipairs({0, 40000}) do
    changed = {}
    local buf = vim.api.nvim_create_buf(true, false)
    vim.api.nvim_set_current_buf(buf)
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, {'abc', 'def', 'ghi', 'jkl'})
    vim.api.nvim_buf_set_name(buf, vim.fn.getcwd() .. '/' .. case .. '.' .. pad)
    local uri = vim.uri_from_bufnr(buf)
    ask('test/publish', {case = 0, uri = uri, pad = pad})
    vim.api.nvim_buf_set_lines(buf, 0, 0, false, {'first'})
    vim.v.errmsg = ''
    Publish = function() ask('test/publish', {case = case, uri = uri, pad = pad}) end
    vim.cmd('silent! lua Publish()') -- An error that is shown holds the editor for a second.
    local err = plain(vim.v.errmsg)
    vim.api.nvim_buf_set_lines(buf, 0, 0, false, {'second'})
    local marks = {}
    for name, ns in vim.spairs(vim.api.nvim_get_namespaces()) do
      if name:find('diagnostic', 1, true) then
        for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(buf, ns, 0, -1, {details = true})) do
          marks[#marks + 1] = ('%s %d:%d-%d:%d'):format(name, mark[2], mark[3], mark[4].end_row or -1, mark[4].end_col or -1)
        end
      end
    end
    local jumps = {}
    for i = 1, 3 do
      local ok, e = pcall(vim.diagnostic.jump, {count = 1})
      jumps[i] = {ok, not ok and plain(e) or 0, vim.api.nvim_win_get_cursor(0)}
    end
    note('publish ' .. case .. ' ' .. pad, err, show(vim.diagnostic.get(buf)), changed, marks, jumps)
    vim.cmd('bwipeout!')
  end
end

local notified
vim.notify = function(message) notified = notified .. message end
local all = ask('test/items', {})
for _, options in ipairs({'menu', 'menu,fuzzy', 'menu,fuzzy,nosort'}) do
  vim.o.completeopt = options
  for _, case in ipairs({{'', true, true}, {'fo', true, true}, {'Fo', true, true}, {'fo', false, false}, {'.', true, true}, {'f o', true, true}}) do
    local prefix = case[1]
    vim.o.ignorecase, vim.o.smartcase = case[2], case[3]
    for number, items in ipairs(all) do
      for _, start in ipairs({false, 1}) do
        notified = ''
        local ok, result = pcall(vim.lsp.completion._lsp_to_complete_items, vim.deepcopy(items), prefix, id, start or nil, '  foo bar', 0, 'utf-16')
        note(('items %d %s %q %s'):format(number, options, prefix, tostring(start)), ok, ok and show(result) or plain(result), notified)
      end
    end
  end
end
out:close()
vim.cmd('qa!')
"""


def places(start: tuple, end: tuple) -> dict:
    return {"start": {"line": start[0], "character": start[1]}, "end": {"line": end[0], "character": end[1]}}


def publish_cases() -> list:
    good = {"range": places((1, 1), (1, 2)), "message": "one"}
    second = {"range": places((3, 0), (3, 2)), "message": "two", "tags": [1], "severity": 2, "source": "s", "code": 7}
    cases = [{"diagnostics": [good, second]}, {"diagnostics": []}, {"diagnostics": [second]}]
    wrong = {
        "tags": [None, 1, "x", [], [None], [3], [1, 2], ["1"], {}, True, False],
        "message": [None, 5, "", [], {"value": "x"}],
        "severity": [None, 0, 9, 1.5, "Error", "x", []],
        "source": [None, 3, []],
        "code": [None, 1.5, "c", []],
        "range": [None, {}, 1, {"start": good["range"]["start"]}, {"end": good["range"]["end"]}, {"start": None, "end": None},
                  places((0, 0), (0, 0)), places((2, 1), (0, 0)), places((9, 9), (9, 12)), places((1, 0), (3, 0)), places((2, 2), (1, 1)),
                  places((-1, 0), (0, 1)), places((0, -1), (0, -1)), places((0.5, 0), (1, 1)), places((None, 0), (1, 1)), places((0, 0), ("1", 1))],
        "data": [None, {"a": [None]}],
        "relatedInformation": [None, [], [None]],
    }
    for field, values in wrong.items():
        bad = [good | {field: value} for value in values] + [{k: v for k, v in good.items() if k != field}]
        cases += [{"diagnostics": [second, item]} for item in bad]
    cases += [{"diagnostics": value} for value in (None, {}, 1, [None], [1], [[]], [good, None])]
    return cases + [{}, {"diagnostics": [good], "version": None}, {"diagnostics": [good], "uri": None}]


def item_cases() -> list:
    lists = [None, 1, True, False, [], [None], [1], [2, 1], {}]
    texts = [None, 5, True, False, "", "foo", "Fo\nx", [], {}]
    place, end = {"line": 0, "character": 4}, {"line": 0, "character": 5}
    edits = [None, 1, "x", {}, {"newText": "foo"}, {"newText": None}, {"newText": 5}, {"newText": "foo", "range": None},
             {"newText": "foo", "range": {}}, {"newText": "foo", "range": {"start": place, "end": end}},
             {"range": {"start": place, "end": end}}, {"newText": "foo", "insert": {"start": place, "end": end}},
             {"newText": "foo", "insert": None}, {"newText": "foo", "range": {"start": None}}]
    wrong = {
        "tags": lists, "label": texts, "filterText": texts, "insertText": texts, "sortText": texts, "detail": texts,
        "documentation": texts + [{"value": None}, {"value": "v"}], "deprecated": [None, True, False, 0], "textEdit": edits,
        "kind": [None, 1, 16, 99, "Text", 1.5, []], "insertTextFormat": [None, 1, 2, "x"],
        "labelDetails": [None, 1, "x", {}, {"detail": None}, {"detail": 5}, {"detail": "d", "description": None}, {"description": 5}],
    }
    good = [{"label": "foo"}, {"label": "Fob", "kind": 3, "insertText": "fob()"}]
    cases = [None, [], {}, {"items": []}, {"items": good}, good, [None], [good[0], None], ["foo"], [5], {"isIncomplete": True}]
    for field, values in wrong.items():
        for value in values:
            item = {"label": "foo", field: value}
            cases += [[item], good + [item], [item | {"insertTextFormat": 2, "insertText": "fo${1:x}"}]]
    for (a, first), (b, second) in itertools.combinations(wrong.items(), 2):
        cases += [good + [{"label": "foo", a: first[0], b: value}] for value in second[:5]]
    return [case for case in cases if case is not None]


def run(binary: Path) -> list:
    with same_directory() as home:
        cases = {"publish": publish_cases(), "items": item_cases()}
        (home / "cases.lua").write_text(CASES, encoding="utf-8")
        (home / "server.py").write_text(SERVER, encoding="utf-8")
        (home / "cases.json").write_text(json.dumps(cases), encoding="utf-8")
        (home / "sizes.json").write_text(json.dumps({k: len(v) for k, v in cases.items()}), encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", "luafile cases.lua", "-c", "cquit"]
        done = subprocess.run(command, cwd=home, env=editor_env(binary, home, TEST_PYTHON=sys.executable),
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300)
        results = home / "results"
        assert done.returncode == 0 and results.exists(), (binary, done.returncode, done.stderr[-900:])
        return [json.loads(line) for line in results.read_text(encoding="utf-8").splitlines()]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(Path(pinned_nvim())), run(rvi)
    assert len(want) > 5000, len(want)
    bad = [(w[0], g[1:], w[1:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} cases differ from nvim ({len(got)} in rvim)")
    print(f"PASS: {len(want)} cases equal nvim")


if __name__ == "__main__":
    main()
