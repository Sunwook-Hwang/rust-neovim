"""Verify vim.mpack Lua-stack encode/decode/streaming/deep-nesting/error/RPC/ShaDa parity against baseline Neovim."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME = ROOT / "runtime"

LUA_PROBE = r"""
local out = {}

-- 1. Nested arrays, maps, empty dicts, NIL, integer boundaries, floats, binary/UTF-8 strings
local int_bounds = {
  0, 1, 127, 128, 255, 256, 65535, 65536,
  2147483647, 4294967295, 9007199254740992,
  -1, -32, -33, -128, -129, -32768, -32769,
  -2147483648, -9007199254740992, 0.5, -1.25e20,
}
local complex = {
  ints = int_bounds,
  arr = { true, false, vim.mpack.NIL, "", "hello\0world", "한글🚀" },
  empty_arr = {},
  empty_map = vim.empty_dict(),
  nested = {
    a = { b = { c = { d = { 10, 20, 30 } } } },
    k1 = "v1",
    k2 = vim.mpack.NIL,
  },
}
local enc = vim.mpack.encode(complex)
local dec = vim.mpack.decode(enc)
out.ints_match = vim.deep_equal(dec.ints, int_bounds)
out.complex_arr = {
  dec.arr[1], dec.arr[2], dec.arr[3] == vim.mpack.NIL,
  dec.arr[4], #dec.arr[5], dec.arr[6],
}
out.empty_arr_is_not_dict = getmetatable(dec.empty_arr) == nil
out.empty_map_is_dict = getmetatable(dec.empty_map) == getmetatable(vim.empty_dict())
out.nested_leaf = dec.nested.a.b.c.d[3]
out.nested_k2_nil = dec.nested.k2 == vim.mpack.NIL

-- 2. Map with non-string (table) key + cyclic table -> NIL
local cyc = { name = "root" }
cyc.self = cyc
local dec_cyc = vim.mpack.decode(vim.mpack.encode(cyc))
out.cycle_is_nil = (dec_cyc.name == "root") and (dec_cyc.self == vim.mpack.NIL)

local tbl_key_map = { [{ 1, 2 }] = { "val", 99 } }
local dec_tkm = vim.mpack.decode(vim.mpack.encode(tbl_key_map))
local ksum, v2 = 0, 0
for k, v in pairs(dec_tkm) do
  ksum = k[1] + k[2]
  v2 = v[2]
end
out.table_key_map = { ksum, v2 }

-- 3. Depth limits: encode/decode (max_depth=32) + Packer/Unpacker deep nesting (3,000 & 10,000 levels)
local function make_nested_arr(depth, leaf)
  local t = leaf
  for _ = 1, depth do t = { t } end
  return t
end
local function unwrap_nested_arr(t, depth)
  local cur = t
  for _ = 1, depth do cur = cur[1] end
  return cur
end

local ok30, enc30 = pcall(vim.mpack.encode, make_nested_arr(30, 7))
local ok30d = ok30 and pcall(vim.mpack.decode, enc30)
local ok31s, err31s = pcall(vim.mpack.encode, make_nested_arr(31, "x"))
local ok31i, enc31i = pcall(vim.mpack.encode, make_nested_arr(31, 7))
local ok32i, err32i = pcall(vim.mpack.encode, make_nested_arr(32, 7))
out.depth_encode = {
  ok30, ok30d,
  ok31s, err31s and err31s:gsub("^.-:%d+: ", "") or "",
  ok31i, ok31i and pcall(vim.mpack.decode, enc31i) or false,
  ok32i, err32i and err32i:gsub("^.-:%d+: ", "") or "",
}

-- Deep nesting via Packer/Unpacker (unlimited depth, exercises Lua stack growth & fallback)
local deep_packer = vim.mpack.Packer()
local deep_unpacker = vim.mpack.Unpacker()
local d3000 = make_nested_arr(3000, "leaf3k")
local b3000 = deep_packer(d3000)
local u3000 = deep_unpacker(b3000)
out.deep_3000 = unwrap_nested_arr(u3000, 3000)

local d10000 = make_nested_arr(10000, 10001)
local b10000 = deep_packer(d10000)
local u10000 = deep_unpacker(b10000)
out.deep_10000 = unwrap_nested_arr(u10000, 10000)

-- Also deep nested maps (2 slots per level: table + key)
local m3000 = "mleaf"
for i = 1, 3000 do m3000 = { k = m3000 } end
local mb3000 = deep_packer(m3000)
local mu3000 = deep_unpacker(mb3000)
local mcur = mu3000
for _ = 1, 3000 do mcur = mcur.k end
out.deep_map_3000 = mcur

-- 4. Streaming Unpacker fuzz: arbitrary split cuts over concatenated stream + reuse after MPACK_ERROR
local stream_objs = {
  { a = 1, b = { "two", vim.mpack.NIL, vim.empty_dict(), {} } },
  "standalone_str",
  42,
  { nested = { x = { y = -999 } } },
}
local concat_parts = {}
for i, o in ipairs(stream_objs) do
  concat_parts[i] = vim.mpack.encode(o)
end
local full_stream = table.concat(concat_parts)

local seed = 1337
local function next_rand(n)
  seed = (seed * 1103515245 + 12345) % 2147483648
  return (seed % n) + 1
end

local fuzz_ok = 0
for _ = 1, 40 do
  local up = vim.mpack.Unpacker()
  local pos = 1
  local decoded = {}
  while pos <= #full_stream do
    local cut = next_rand(17)
    local chunk = full_stream:sub(pos, math.min(#full_stream, pos + cut - 1))
    local cpos = 1
    while cpos <= #chunk do
      local v, np = up(chunk, cpos)
      if v ~= nil then
        decoded[#decoded + 1] = v
      end
      cpos = np
    end
    pos = pos + cut
  end
  assert(#decoded == #stream_objs, "decoded count mismatch")
  assert(decoded[1].a == 1 and decoded[1].b[2] == vim.mpack.NIL)
  assert(getmetatable(decoded[1].b[3]) == getmetatable(vim.empty_dict()))
  assert(getmetatable(decoded[1].b[4]) == nil)
  assert(decoded[2] == "standalone_str" and decoded[3] == 42 and decoded[4].nested.x.y == -999)
  fuzz_ok = fuzz_ok + 1
end
out.stream_fuzz_ok = fuzz_ok

-- Reuse streaming Unpacker after MPACK_ERROR mid-container
local err_up = vim.mpack.Unpacker()
local ok_mid, err_mid = pcall(err_up, "\x92\x01\xc1")
local rec_val, rec_pos = err_up("\x02")
out.reuse_after_err = {
  ok_mid,
  err_mid and err_mid:gsub("^.-:%d+: ", "") or "",
  rec_val,
  rec_pos,
}

-- 5. Custom Packer/Unpacker with ext (0, 7, 127) + is_bin function + ext errors
local mt0, mt7, mt127, mt_bad_type, mt_bad_str = {}, {}, {}, {}, {}
local packer = vim.mpack.Packer({
  ext = {
    [mt0] = function(o) return 0, "E0:" .. o.v end,
    [mt7] = function(o) return 7, "E7:" .. o.v end,
    [mt127] = function(o) return 127, "E127:" .. o.v end,
    [mt_bad_type] = function(_) return 128, "bad" end,
    [mt_bad_str] = function(_) return 1, 999 end,
  },
  is_bin = function(s) return s:sub(1, 3) == "BIN" end,
})
local unpacker = vim.mpack.Unpacker({
  ext = {
    [0] = function(t, s) return { t, s } end,
    [7] = function(t, s) return { t, s } end,
    [127] = function(t, s) return { t, s } end,
  },
})
local packed_ext = packer({
  setmetatable({ v = "a" }, mt0),
  setmetatable({ v = "b" }, mt7),
  setmetatable({ v = "c" }, mt127),
  "BIN123",
  "STR456",
})
out.ext_roundtrip = unpacker(packed_ext)

local function strip_loc(err)
  return err and err:gsub("^.-:%d+: ", "") or ""
end
local ok_bt, err_bt = pcall(packer, setmetatable({}, mt_bad_type))
local ok_bs, err_bs = pcall(packer, setmetatable({}, mt_bad_str))
local ok_fn, err_fn = pcall(vim.mpack.encode, function() end)
local ok_inc, err_inc = pcall(vim.mpack.decode, enc:sub(1, #enc - 2))
local ok_tr, err_tr = pcall(vim.mpack.decode, enc .. "\0")
local ok_inv, err_inv = pcall(vim.mpack.decode, "\xc1")
out.exact_errors = {
  { ok_bt, strip_loc(err_bt) },
  { ok_bs, strip_loc(err_bs) },
  { ok_fn, strip_loc(err_fn) },
  { ok_inc, strip_loc(err_inc) },
  { ok_tr, strip_loc(err_tr) },
  { ok_inv, strip_loc(err_inv) },
}

-- 6. Session RPC request/reply/notify + partial streaming receive
local s1 = vim.mpack.Session({ unpack = vim.mpack.Unpacker() })
local s2 = vim.mpack.Session({ unpack = vim.mpack.Unpacker() })
local req_bytes = s1:request("my_cb") .. vim.mpack.encode("ping") .. vim.mpack.encode({ 1, 2 })
-- Feed req_bytes in 2 partial chunks
local half = math.floor(#req_bytes / 2)
local t_a = s2:receive(req_bytes:sub(1, half))
local rtype, rid, rmethod, rargs = s2:receive(req_bytes:sub(half + 1))
local rep_bytes = s2:reply(rid) .. vim.mpack.encode(vim.mpack.NIL) .. vim.mpack.encode("pong")
local ptype, pcb, perr, pres = s1:receive(rep_bytes)
local not_bytes = s1:notify() .. vim.mpack.encode("evt") .. vim.mpack.encode({ ok = true })
local ntype, nid, nmethod, nargs = s2:receive(not_bytes)
out.session = {
  t_a == nil,
  rtype, rid, rmethod, rargs[2],
  ptype, pcb, perr == vim.mpack.NIL, pres,
  ntype, nid == nil, nmethod, nargs.ok,
}

-- 7. ShaDa regression (:wshada! / :rshada! round-trip)
local shada_file = vim.env.MPACK_SHADA_PATH
vim.g.SHADA_TEST_VAL = { k = "mpack_shada", n = 12345 }
vim.fn.setreg("a", "shada_reg_payload\n")
vim.cmd("wshada! " .. shada_file)
vim.g.SHADA_TEST_VAL = nil
vim.fn.setreg("a", "")
vim.cmd("rshada! " .. shada_file)
out.shada = {
  vim.g.SHADA_TEST_VAL,
  vim.fn.getreg("a"),
}

vim.fn.writefile({ vim.json.encode(out) }, vim.env.MPACK_VERIFY_OUT)
"""


def run_probe(nvim_bin: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        probe_path = tmp / "probe.lua"
        out_path = tmp / "out.json"
        shada_path = tmp / "test.shada"
        probe_path.write_text(LUA_PROBE, encoding="utf-8")
        env = editor_env(nvim_bin)
        env["MPACK_VERIFY_OUT"] = str(out_path)
        env["MPACK_SHADA_PATH"] = str(shada_path)
        if runtime is not None and runtime.exists():
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run(
            [str(nvim_bin), "--clean", "-u", "NONE", "--headless", "-l", str(probe_path)],
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{nvim_bin} failed (rc={proc.returncode}):\nstdout: {proc.stdout}\nstderr: {proc.stderr}"
            )
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=BIN)
    parser.add_argument("--baseline", type=Path, default=None)
    args = parser.parse_args()

    got = run_probe(args.bin, RUNTIME)
    assert got["ints_match"] is True
    assert got["empty_arr_is_not_dict"] is True
    assert got["empty_map_is_dict"] is True
    assert got["cycle_is_nil"] is True
    assert got["deep_3000"] == "leaf3k"
    assert got["deep_10000"] == 10001
    assert got["deep_map_3000"] == "mleaf"
    assert got["stream_fuzz_ok"] == 40
    assert got["reuse_after_err"][0] is False
    assert got["reuse_after_err"][2] == [1, 2]

    if args.baseline is not None:
        exp = run_probe(args.baseline, None)
        for key in sorted(exp.keys()):
            assert got.get(key) == exp[key], (
                f"parity mismatch on {key}:\n  got={got.get(key)}\n  exp={exp[key]}"
            )
        print("mpack_lua_stack_verify: OK (differential parity with baseline)")
    else:
        print("mpack_lua_stack_verify: OK")


if __name__ == "__main__":
    main()
