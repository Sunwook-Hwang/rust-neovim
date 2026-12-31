#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for what small and large LSP messages mean: numbers beyond int32 and
int64, odd or invalid JSON, publishDiagnostics with missing or unusual fields, and positions
given to vim.diagnostic.set() that are not an int32. rvim parses a message of 32 KB or more on
another thread; the result, and the error, must be the one of vim.json.decode() and its handler.

usage: lsp_large_message_values_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

VALUES = [
    "0", "-0", "1", "-1", "1.0", "1.5", "-1.5e3", "1E+2", "2147483647", "2147483648", "4294967295", "-2147483649",
    "9007199254740993", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809",
    "18446744073709551615", "123456789012345678901234567890", "1e400", "-1e400", "1e-400", "0.1", "01", "1.", ".5", "+1", "-",
    "NaN", "nan", "Infinity", "-Infinity", "0x10", "true", "false", "null", "tru", "[]", "{}", "[1,]", "[1 2]", '{"a":1,}',
    '{"a":1,"a":2}', '{"a":null,"b":[null,1]}', '{"1":1,"2":2}', '{"":1}', '"\\u00e9\\ud83d\\ude00"', '"\\ud83d"', '"\\udc00x"',
    '"\\u0000x"', '"a\\/b\\b\\f\\n\\r\\t"', '"\\x"', '"tab\there"', '"caf\u00e9"', "[" * 60 + "]" * 60, "[" * 70 + "]" * 70,
    "[" * 1001 + "]" * 1001, "/* c */ 1", "",
]


def diagnostic(line: str = "0", character: str = "0", end_line: str = "0", end_character: str = "1", more: str = "") -> str:
    return (
        f'{{"range":{{"start":{{"line":{line},"character":{character}}},'
        f'"end":{{"line":{end_line},"character":{end_character}}}}},"message":"m"{more}}}'
    )


NUMBERS = ["2", "-1", "1.5", "70", "2147483647", "2147483648", "4294967295", "9223372036854775808", "1e10", "null", '"1"']
PUBLISH = [
    "{%s}", '{%s,"diagnostics":null}', '{%s,"diagnostics":{}}', '{%s,"diagnostics":[]}', '{%s,"diagnostics":[1]}',
    '{%s,"version":null,"diagnostics":[' + diagnostic() + "]}", '{%s,"version":9223372036854775808,"diagnostics":[' + diagnostic() + "]}",
    '{%s,"diagnostics":[{"message":"no range"}]}', '{%s,"diagnostics":[{"range":{"start":{"line":0,"character":0}},"message":"m"}]}',
    *('{%s,"diagnostics":[' + diagnostic(**{field: number}) + "]}" for field in ("line", "character", "end_line", "end_character") for number in NUMBERS),
    *('{%s,"diagnostics":[' + diagnostic(more=more) + "]}" for more in (
        ',"severity":2', ',"severity":0', ',"severity":5', ',"severity":null', ',"severity":1.5', ',"severity":4294967297', ',"code":4294967295',
        ',"code":9223372036854775808', ',"code":1.5', ',"code":"x"', ',"code":null', ',"source":null', ',"source":"s"', ',"tags":[1,2]', ',"tags":[3]',
        ',"tags":null', ',"data":{"n":9223372036854775808}', ',"relatedInformation":[]', ',"message":1', ',"message":null', ',"unknown":1',
    )),
]

PROBE = r"""
local out = {}
local function trim(text)
  return (tostring(text):gsub('\nstack traceback.*', ''):gsub('[^%s"]*lua/vim/', 'vim/'):gsub(':%d+:', ':N:'))
end
local function start(path) return { '/bin/sh', '-c', 'cat "$0"; exec cat >/dev/null', path } end
-- What a notification's params are, and the error of a message that is not JSON.
local count = 0
for _, path in ipairs(vim.fn.sort(vim.fn.glob('value-*', false, true))) do
  local got
  local rpc = vim.lsp.rpc.start(start(path), {
    notification = function(_, params) got = got or vim.inspect(params.value) end,
    server_request = function() end, on_exit = function() end,
    on_error = function(code, err) got = got or ('error %s %s'):format(code, trim(vim.inspect(err)):sub(1, 200)) end,
  })
  vim.wait(5000, function() return got ~= nil end, 2)
  out[#out + 1] = { path, got or 'nothing' }
  rpc.terminate()
end
vim.api.nvim_buf_set_name(0, vim.env.HOME .. '/file.txt')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two', 'three', 'four' })
local function diagnostics()
  local all = {}
  for _, options in ipairs({ {}, { lnum = 0 }, { severity = { min = 2 } } }) do all[#all + 1] = { pcall(vim.diagnostic.get, 0, options) } end
  return trim(vim.inspect(all):gsub('namespace = %d+', 'namespace = N'))
end
for _, path in ipairs(vim.fn.sort(vim.fn.glob('publish-*', false, true))) do
  local done, failed
  vim.cmd('messages clear')
  local id = vim.lsp.start({ name = path, cmd = start(path), handlers = { ['test/done'] = function() done = true end },
    on_error = function(code, err) failed = ('error %s %s'):format(code, trim(vim.inspect(err)):sub(1, 200)) end })
  vim.wait(5000, function() return done end, 2)
  vim.wait(5)
  local messages = trim(vim.fn.execute('messages'))
  out[#out + 1] = { path, { diagnostics(), failed or 'no error', done or false, messages } }
  vim.lsp.get_client_by_id(id):stop(true)
  vim.wait(2000, function() return vim.lsp.get_client_by_id(id) == nil end, 2)
  vim.diagnostic.reset()
end
-- The same positions through vim.diagnostic.set().
local namespace = vim.api.nvim_create_namespace('set')
for _, number in ipairs({ 2, -1, 1.5, 70, 2147483647, 2147483648, 4294967295, 1e300, -1e300, 1 / 0 }) do
  for _, field in ipairs({ 'lnum', 'col', 'end_lnum', 'end_col' }) do
    local item = { lnum = 0, message = 'm', [field] = number }
    local ok, err = pcall(vim.diagnostic.set, namespace, 0, { item })
    out[#out + 1] = { ('set %s=%s'):format(field, number), { ok or trim(err), diagnostics() } }
    vim.diagnostic.reset(namespace)
  end
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
"""


def message(body: str) -> bytes:
    raw = body.encode("utf-8")
    return b"Content-Length: %d\r\n\r\n" % len(raw) + raw


def run(binary: Path, home: Path) -> list:
    home.mkdir()
    (home / "probe.lua").write_text(PROBE, encoding="utf-8")
    for size, pad in (("small", 0), ("large", 40000)):
        for index, value in enumerate(VALUES):
            body = f'{{"jsonrpc":"2.0","method":"test/value","params":{{"pad":"{"x" * pad}","value":{value}}}}}'
            (home / f"value-{index:02}-{size}").write_bytes(message(body))
        for index, params in enumerate(PUBLISH):
            uri = f'"uri":"file://{home}/file.txt"'
            body = f'{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{params % uri}{" " * pad}}}'
            (home / f"publish-{index:02}-{size}").write_bytes(
                message('{"jsonrpc":"2.0","id":1,"result":{"capabilities":{}}}') + message(body)
                + message('{"jsonrpc":"2.0","method":"test/done","params":{}}')
            )
    out = home / "out.json"
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-c", "luafile probe.lua", "-c", "qa!"],
        env=editor_env(binary, home, OUT=str(out)), cwd=home, capture_output=True, text=True, timeout=400,
    )
    if not out.is_file():
        raise SystemExit(f"{binary}: no result\n{result.stderr[-2000:]}")
    return json.loads(out.read_text(encoding="utf-8").replace(json.dumps(str(home))[1:-1], "<home>"))


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="lsp-large-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
    assert [name for name, _ in want] == [name for name, _ in got]
    failed = [(name, nvim, rvim) for (name, nvim), (_, rvim) in zip(want, got) if nvim != rvim]
    for name, nvim, rvim in failed[:40]:
        kind, _, rest = name.partition("-")
        shown = {"value": VALUES, "publish": PUBLISH}.get(kind, [name])[int(rest[:2]) if rest else 0]
        print(f"{name} {shown[:120]}\n  nvim {nvim}\n  rvim {rvim}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} cases differ")
    print(f"PASS: {len(want)} cases mean the same")


if __name__ == "__main__":
    main()
