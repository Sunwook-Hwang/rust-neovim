#!/usr/bin/env python3
"""WS-B2 differential parity test vs pinned Neovim 0.12.6:
1. `_convert_results` exact parity on fuzzy/prefix/nosort/
   ignorecase/smartcase/filterText/sortText/labelDetails/deprecated/tags/whitespace fallback.
2. JSON decode of >=32KB 5,000-item
   `textDocument/completion` responses, strict per-client FIFO ordering with trailing
   notifications, and `vim.json.decode` monkey-patch fallback.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parent.parent
ORACLE = pinned_nvim()

MOCK_LSP = r"""#!/usr/bin/env python3
import json, sys


def read_msg():
    clen = 0
    while True:
        ln = sys.stdin.buffer.readline()
        if not ln:
            return None
        if ln in (b"\r\n", b"\n"):
            break
        if ln.lower().startswith(b"content-length:"):
            clen = int(ln.split(b":", 1)[1].strip())
    if clen <= 0:
        return None
    return json.loads(sys.stdin.buffer.read(clen).decode("utf-8"))

def send_msg(obj):
    raw = json.dumps(obj, separators=(",", ":")).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    if method == "initialize":
        send_msg({
            "jsonrpc": "2.0",
            "id": mid,
            "result": {
                "capabilities": {
                    "textDocumentSync": 1,
                    "completionProvider": {"triggerCharacters": ["."]},
                }
            },
        })
    elif method == "textDocument/completion":
        items = [
            {
                "label": f"sym_{i:04d}",
                "kind": (i % 12) + 1,
                "detail": f"fn(x_{i % 7}: i32) -> f64",
                "documentation": f"Doc #{i} \u00e9 \"quoted\" \\slash",
                "filterText": f"sym_{i:04d}",
                "insertText": f"sym_{i:04d}",
                "data": {"idx": i, "ratio": 0.5, "flag": (i % 2 == 0), "empty": None, "empty_obj": {}},
            }
            for i in range(1500)
        ]
        send_msg({"jsonrpc": "2.0", "id": mid, "result": {"isIncomplete": False, "items": items}})
        # Trailing notification immediately after >=32KB completion response: must arrive AFTER response!
        send_msg({
            "jsonrpc": "2.0",
            "method": "window/logMessage",
            "params": {"type": 3, "message": "AFTER_COMPLETION_FIFO"},
        })
    elif method == "shutdown":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": None})
    elif method == "exit":
        break
"""


def run_probe(binary: Path, runtime: Path | None, mock_path: Path) -> dict:
    lua = f"""
local api = vim.api
local buf = api.nvim_get_current_buf()
api.nvim_buf_set_lines(buf, 0, -1, false, {{ 'local sym_00' }})

-- Part 1: _convert_results exact parity across fuzzy/prefix/nosort/edge cases
local mixed_items = {{
  {{ label = 'alpha_beta', kind = 3, detail = 'd1', sortText = '02', filterText = 'alpha_beta', labelDetails = {{ detail = '()', description = 'desc1' }} }},
  {{ label = 'AlphaGamma', kind = 2, detail = 'd2', sortText = '01', deprecated = true }},
  {{ label = 'beta_alpha', kind = 6, detail = 'd3', tags = {{ 1 }}, documentation = {{ kind = 'markdown', value = 'md doc' }} }},
  {{ label = 'zzz_nomatch', kind = 1, detail = 'd4' }},
  {{ label = 'textedit_srv', kind = 5, textEdit = {{ newText = 'textedit_srv', range = {{ start = {{ line = 0, character = 6 }}, ['end'] = {{ line = 0, character = 9 }} }} }} }},
  {{ label = 'foo bar baz', kind = 9, detail = 'space item' }},
}}
local res_obj = {{ isIncomplete = false, items = mixed_items }}

local function sig(list)
  local out = {{}}
  for i = 1, #list do
    local c = list[i]
    out[i] = table.concat({{
      tostring(c.word),
      tostring(c.abbr),
      tostring(c.kind),
      tostring(c.menu),
      tostring(c.info),
      tostring(c.abbr_hlgroup),
      tostring(c._fuzzy_score),
    }}, '|')
  end
  return out
end

vim.o.completeopt = 'menuone,noinsert,fuzzy'
local p_fuzzy = sig(vim.lsp.completion._convert_results('local ab', 0, 8, 1, 6, nil, res_obj, 'utf-16'))
local p_fuzzy_space = sig(vim.lsp.completion._convert_results('local f b', 0, 9, 1, 6, nil, res_obj, 'utf-16'))
local nil_ft_res = {{ isIncomplete = false, items = {{ {{ label = 'alpha_nil_ft', kind = 3, filterText = vim.NIL }} }} }}
local p_fuzzy_nil_ft = #vim.lsp.completion._convert_results('local alpha', 0, 11, 1, 6, nil, nil_ft_res, 'utf-16')
-- v0.4.1 #22: CompletionItem with __index metatable proxy must fall back to Lua instead of dropping candidates
local mt_item = setmetatable({{}}, {{ __index = {{ label = 'foobar_proxy', kind = 3 }} }})
local mt_res = {{ isIncomplete = false, items = {{ mt_item }} }}
local p_fuzzy_mt_proxy = sig(vim.lsp.completion._convert_results('local foo', 0, 9, 1, 6, nil, mt_res, 'utf-16'))

vim.o.completeopt = 'menuone,noinsert,fuzzy,nosort'
local p_fuzzy_nosort = sig(vim.lsp.completion._convert_results('local ab', 0, 8, 1, 6, nil, res_obj, 'utf-16'))

vim.o.completeopt = 'menuone,noinsert'
vim.o.ignorecase = true
vim.o.smartcase = true
local p_prefix_ic = sig(vim.lsp.completion._convert_results('local al', 0, 8, 1, 6, nil, res_obj, 'utf-16'))
local p_prefix_sc = sig(vim.lsp.completion._convert_results('local Al', 0, 8, 1, 6, nil, res_obj, 'utf-16'))

-- Part 2: Real LSP >=32KB completion response + FIFO ordering with trailing notification
local order = {{}}
local comp_count = 0
local comp_sample = {{}}
local ac, ab
local cid = vim.lsp.start({{
  name = 'wsb2-mock',
  cmd = {{ 'python3', {json.dumps(str(mock_path))} }},
  root_dir = vim.fn.getcwd(),
  handlers = {{
    ['window/logMessage'] = function(_, params)
      order[#order + 1] = 'log:' .. params.message
    end,
  }},
  on_attach = function(c, b) ac = c; ab = b end,
}})
assert(vim.wait(5000, function() return ac ~= nil end, 10), 'attach timeout')

ac:request('textDocument/completion', {{
  textDocument = {{ uri = vim.uri_from_bufnr(ab) }},
  position = {{ line = 0, character = 12 }},
}}, function(err, result)
  assert(err == nil, 'unexpected lsp err')
  order[#order + 1] = 'comp'
  local items = result and result.items or {{}}
  comp_count = #items
  if #items >= 1500 then
    local a, b, c = items[1], items[750], items[1500]
    comp_sample = {{
      {{ a.label, a.kind, a.documentation, a.data.idx, a.data.ratio, a.data.flag, a.data.empty == vim.NIL, getmetatable(a.data.empty_obj) == vim._empty_dict_mt, vim.json.encode(a.data.empty_obj) }},
      {{ b.label, b.kind, b.data.idx, b.data.flag }},
      {{ c.label, c.kind, c.data.idx, c.data.flag }},
    }}
  end
end, ab)

assert(vim.wait(5000, function() return #order >= 2 end, 10), 'completion/log timeout')
-- Snapshot Part 2 FIFO order before Part 3 sends a second completion request
-- (which also emits a trailing window/logMessage from the mock server).
local part2_order = vim.deepcopy(order)

-- Part 3: Monkey-patched vim.json.decode must still be invoked
local decode_hits = 0
local orig_decode = vim.json.decode
vim.json.decode = function(s, ...)
  decode_hits = decode_hits + 1
  return orig_decode(s, ...)
end
local got2 = false
ac:request('textDocument/completion', {{
  textDocument = {{ uri = vim.uri_from_bufnr(ab) }},
  position = {{ line = 0, character = 12 }},
}}, function() got2 = true end, ab)
assert(vim.wait(5000, function() return got2 end, 10), 'monkey-patch completion timeout')
vim.json.decode = orig_decode

pcall(vim.lsp.stop_client, cid, true)
print('PROBE_JSON=' .. vim.json.encode({{
  p_fuzzy = p_fuzzy,
  p_fuzzy_space = p_fuzzy_space,
  p_fuzzy_nil_ft = p_fuzzy_nil_ft,
  p_fuzzy_mt_proxy = p_fuzzy_mt_proxy,
  p_fuzzy_nosort = p_fuzzy_nosort,
  p_prefix_ic = p_prefix_ic,
  p_prefix_sc = p_prefix_sc,
  order = part2_order,
  comp_count = comp_count,
  comp_sample = comp_sample,
  monkey_decode_called = decode_hits >= 1,
}}))
vim.cmd('qa!')
"""
    with tempfile.TemporaryDirectory(prefix="wsb2-parity-") as td:
        tdp = Path(td)
        sample_file = tdp / "sample.lua"
        sample_file.write_text("local sym_00\n", encoding="utf-8")
        sf = tdp / "probe.lua"
        sf.write_text(
            "local _ok, _err = xpcall(function()\n"
            + lua
            + "\nend, debug.traceback)\n"
            + "if not _ok then io.stderr:write('LUA_ERR: ' .. tostring(_err) .. '\\n'); vim.cmd('cq!') end\n",
            encoding="utf-8",
        )
        env = editor_env(binary)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        p = subprocess.run(
            [
                str(binary),
                "--clean",
                "--headless",
                "-u",
                "NONE",
                "-i",
                "NONE",
                str(sample_file),
                "-S",
                str(sf),
            ],
            cwd=str(tdp),
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=20,
        )
        assert p.returncode == 0, f"{binary} failed rc={p.returncode}:\n{p.stderr}\n{p.stdout}"
        for line in (p.stderr + "\n" + p.stdout).splitlines():
            if line.startswith("PROBE_JSON="):
                return json.loads(line[len("PROBE_JSON=") :])
        raise AssertionError(f"missing PROBE_JSON in output:\n{p.stderr}\n{p.stdout}")


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <rvi-binary>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    assert ORACLE.exists(), f"missing oracle nvim at {ORACLE}"
    with tempfile.TemporaryDirectory(prefix="wsb2-mock-") as td:
        mock_path = Path(td) / "mock_lsp.py"
        mock_path.write_text(MOCK_LSP, encoding="utf-8")
        want = run_probe(ORACLE, None, mock_path)
        got = run_probe(rvi, ROOT / "runtime", mock_path)
    assert got == want, (
        f"WS-B2 parity mismatch:\ngot={json.dumps(got, indent=2)}\nwant={json.dumps(want, indent=2)}"
    )
    print("PASS ws2_lsp_completion_async_parity (exact match with nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
