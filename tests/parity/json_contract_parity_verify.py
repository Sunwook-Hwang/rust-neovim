#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.json: [] vs {} vs null on decode and re-encode, vim.empty_dict, nested arrays,
the luanil.object option, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local J = vim.json
local cases = {
  empty_array_vs_empty_object_vs_null = function()
    local nilv = J.decode("null")
    return { J.encode(J.decode("[]")), J.encode(J.decode("{}")), J.encode(vim.empty_dict()),
             nilv == vim.NIL, J.encode(nilv) }
  end,
  nested_arrays = function()
    local v = J.decode('{"items":[{"tags":["a","b"],"empty":[]},{}]}')
    return { J.encode(J.decode(J.encode(v))), #v.items, v.items[1].tags[1], v.items[1].tags[2], #v.items[1].empty }
  end,
  luanil_object = function()
    local src = '{"a":null,"b":1,"nested":{"x":null,"y":2}}'
    local keep, drop = J.decode(src), J.decode(src, { luanil = { object = true } })
    return { keep.a == vim.NIL, keep.b, drop.a == nil, drop.b, drop.nested.x == nil, drop.nested.y }
  end,
  encode_list = function()
    return { J.encode({}), J.encode({ 1, 2, 3 }), J.encode(vim.empty_dict()) }
  end,
}
local out = {}
for name, fn in pairs(cases) do
  local ok, res = pcall(fn)
  out[name] = ok and res or { error = tostring(res) }
end
vim.fn.writefile({ J.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    want = ["[]", "{}", "{}", True, "null"]
    v = got.get("empty_array_vs_empty_object_vs_null")
    return [] if v == want else [f"rvim []/{{}}/null: expected {want}, got {v}"]


def parse_objects(res: dict) -> dict:
    # LuaJIT seeds its table hash per start (Neovim too), so encoded object key order varies run to
    # run; compare the round-trip as parsed JSON. []/{}/null texts above stay compared as text.
    res = dict(res)
    rt = list(res["nested_arrays"])
    rt[0] = json.loads(rt[0])
    res["nested_arrays"] = rt
    return res


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check, normalize=parse_objects))
