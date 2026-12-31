#!/usr/bin/env python3
"""Verify Rust mpack port against committed C-captured golden fixtures.

Covers all three mpack paths:
1. vim.mpack (lmpack) + msgpackdump/msgpackparse (value/decode/msgpack.rs) via corpus.lua.
2. --embed RPC framing (event/unpacker.rs + packer) with unsplit, 1-byte, and
   prime-chunked request streams, checking byte-exact response equality.
"""
import argparse
import difflib
import json
import platform
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "tests/fixtures/vendored/mpack"
CORPUS = FIXTURES / "corpus.lua"
GOLDEN_TXT = FIXTURES / "golden.txt"
RPC_GOLDEN = FIXTURES / "rpc_golden.json"


# Minimal pure-Python MessagePack encoder for fixed RPC request frames (no msgpack dep).
def mp_enc(obj):
    if obj is None:
        return b"\xc0"
    if isinstance(obj, bool):
        return b"\xc3" if obj else b"\xc2"
    if isinstance(obj, int):
        if 0 <= obj <= 127:
            return bytes([obj])
        if -32 <= obj < 0:
            return struct.pack("b", obj)
        if 0 <= obj <= 0xFF:
            return b"\xcc" + struct.pack(">B", obj)
        if 0 <= obj <= 0xFFFF:
            return b"\xcd" + struct.pack(">H", obj)
        if 0 <= obj <= 0xFFFFFFFF:
            return b"\xce" + struct.pack(">I", obj)
        if -128 <= obj <= 127:
            return b"\xd0" + struct.pack(">b", obj)
        if -32768 <= obj <= 32767:
            return b"\xd1" + struct.pack(">h", obj)
        if -2147483648 <= obj <= 2147483647:
            return b"\xd2" + struct.pack(">i", obj)
        return b"\xd3" + struct.pack(">q", obj)
    if isinstance(obj, float):
        return b"\xcb" + struct.pack(">d", obj)
    if isinstance(obj, str):
        b = obj.encode("utf-8")
        n = len(b)
        if n <= 31:
            return bytes([0xA0 | n]) + b
        if n <= 0xFF:
            return b"\xd9" + struct.pack(">B", n) + b
        if n <= 0xFFFF:
            return b"\xda" + struct.pack(">H", n) + b
        return b"\xdb" + struct.pack(">I", n) + b
    if isinstance(obj, (list, tuple)):
        n = len(obj)
        hdr = (
            bytes([0x90 | n]) if n <= 15
            else b"\xdc" + struct.pack(">H", n) if n <= 0xFFFF
            else b"\xdd" + struct.pack(">I", n)
        )
        return hdr + b"".join(mp_enc(x) for x in obj)
    if isinstance(obj, dict):
        n = len(obj)
        hdr = bytes([0x80 | n]) if n <= 15 else b"\xde" + struct.pack(">H", n)
        return hdr + b"".join(mp_enc(k) + mp_enc(v) for k, v in obj.items())
    raise TypeError(type(obj))


def build_rpc_stream():
    """Fixed sequence of RPC requests + a notification exercising unpacker/packer."""
    frames = [
        [0, 1, "nvim_eval", ["1 + 2"]],
        [0, 2, "nvim_buf_set_lines", [0, 0, -1, False, ["hello", "한글🙂", "line 3"]]],
        [0, 3, "nvim_buf_get_lines", [0, 0, -1, False]],
        [2, "nvim_set_var", ["w2_mpack_var", {"n": -32769, "f": 0.5, "b": True, "z": None}]],
        [0, 4, "nvim_get_var", ["w2_mpack_var"]],
        [0, 5, "nvim_exec_lua", ["return { -128, -129, 65536, 'ok', vim.NIL, { k = 'v' } }", []]],
        [0, 6, "nvim_eval", ["nonexistent_var_for_err"]],
        [2, "nvim_command", ["qa!"]],
    ]
    return b"".join(mp_enc(f) for f in frames)


def run_corpus(binary):
    env = editor_env(binary)
    env.pop("VIM", None)
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-l", str(CORPUS)],
        env=env,
        capture_output=True,
        timeout=30,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"corpus failed (rc={proc.returncode}):\nstderr={proc.stderr.decode(errors='replace')}"
        )
    return proc.stdout.decode("utf-8")


def run_rpc_chunked(binary, payload, chunk_sizes):
    env = editor_env(binary)
    env.pop("VIM", None)
    proc = subprocess.Popen(
        [str(binary), "--clean", "--embed", "--headless"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
    )
    pos = 0
    idx = 0
    while pos < len(payload):
        step = chunk_sizes[idx % len(chunk_sizes)]
        idx += 1
        proc.stdin.write(payload[pos : pos + step])
        proc.stdin.flush()
        pos += step
    stdout = proc.stdout.read()
    stderr = proc.stderr.read()
    proc.stdin.close()
    rc = proc.wait(timeout=30)
    if rc != 0:
        raise RuntimeError(f"embed RPC failed (rc={rc}): {stderr.decode(errors='replace')}")
    return stdout


def capture_rpc(binary):
    payload = build_rpc_stream()
    unsplit = run_rpc_chunked(binary, payload, [len(payload)])
    one_byte = run_rpc_chunked(binary, payload, [1])
    prime = run_rpc_chunked(binary, payload, [3, 7, 13])
    if one_byte != unsplit:
        raise AssertionError(
            f"1-byte split RPC output differs from unsplit: {one_byte.hex()} != {unsplit.hex()}"
        )
    if prime != unsplit:
        raise AssertionError(
            f"prime-chunked RPC output differs from unsplit: {prime.hex()} != {unsplit.hex()}"
        )
    return {"request_hex": payload.hex(), "response_hex": unsplit.hex()}


LIFECYCLE_LUA = r"""
-- Verify __gc and luaL_ref/luaL_unref lifecycle for Unpacker, Packer, Session:
-- 1. Callbacks/handlers stay alive across GC while userdata is reachable.
-- 2. After userdata is dropped and GC runs, weak-value references to ext tables,
--    ext callbacks, is_bin callbacks, and session request data are all collected.
local weak = setmetatable({}, { __mode = 'v' })
local ExtMT = {}

-- Phase 1: live userdata keeps callbacks valid across forced GC cycles
local live_u, live_p, live_s
do
  local u_cb = function(code, s) return code .. ':' .. s end
  local p_cb = function(o) return 5, o.v end
  local bin_cb = function(s) return #s == 3 end
  local req_tag = { marker = 'live_req' }
  live_u = vim.mpack.Unpacker({ ext = { [5] = u_cb } })
  live_p = vim.mpack.Packer({ ext = { [ExtMT] = p_cb }, is_bin = bin_cb })
  live_s = vim.mpack.Session({ unpack = live_u })
  weak.live_u_cb = u_cb
  weak.live_p_cb = p_cb
  weak.live_bin_cb = bin_cb
  weak.live_req_tag = req_tag
  local req_hdr = live_s:request(req_tag)
  assert(#req_hdr > 0)
end
collectgarbage('collect')
collectgarbage('collect')
assert(weak.live_u_cb ~= nil, 'live Unpacker ext callback collected prematurely')
assert(weak.live_p_cb ~= nil, 'live Packer ext callback collected prematurely')
assert(weak.live_bin_cb ~= nil, 'live Packer is_bin callback collected prematurely')
assert(weak.live_req_tag ~= nil, 'live Session request data collected prematurely')
local packed_ext = live_p(setmetatable({ v = 'abc' }, ExtMT))
assert(live_u(packed_ext) == '5:abc', 'live ext round-trip failed after GC')
-- Drop live instances and verify full collection
-- (live_s -> live_u -> ext table -> live_u_cb requires 3 GC passes to chain-finalize)
live_s = nil
live_u = nil
live_p = nil
collectgarbage('collect')
collectgarbage('collect')
collectgarbage('collect')
assert(weak.live_u_cb == nil, 'Unpacker ext callback leaked after __gc')
assert(weak.live_p_cb == nil, 'Packer ext callback leaked after __gc')
assert(weak.live_bin_cb == nil, 'Packer is_bin callback leaked after __gc')
assert(weak.live_req_tag == nil, 'Session request data leaked after __gc')

-- Phase 2: 300 iterations of create/use/drop + GC, assert zero leaked refs
local tracked = setmetatable({}, { __mode = 'v' })
for i = 1, 300 do
  local cb_u = function(c, s) return c + #s end
  local cb_p = function(o) return 2, o.x end
  local cb_b = function(_) return false end
  local tag = { id = i }
  local u = vim.mpack.Unpacker({ ext = { [2] = cb_u } })
  local p = vim.mpack.Packer({ ext = { [ExtMT] = cb_p }, is_bin = cb_b })
  local s = vim.mpack.Session({ unpack = u })
  local hdr = s:request(tag)
  local body = p(setmetatable({ x = 'xy' }, ExtMT))
  assert(u(body) == 4)
  assert(#hdr > 0)
  tracked['u' .. i] = cb_u
  tracked['p' .. i] = cb_p
  tracked['b' .. i] = cb_b
  tracked['t' .. i] = tag
end
collectgarbage('collect')
collectgarbage('collect')
collectgarbage('collect')
local remaining = 0
for _ in pairs(tracked) do
  remaining = remaining + 1
end
assert(remaining == 0, 'leaked ' .. remaining .. ' Lua refs after 300 GC cycles')

-- Phase 3: safety edge cases (large negative float, reuse after __gc, 4GiB str32 header)
do
  local enc = vim.mpack.encode(-18446744073709549568)
  local hex = (enc:gsub('.', function(c) return string.format('%02x', c:byte()) end))
  assert(hex == 'cbc3efffffffffffff', 'unexpected encode for -18446744073709549568: ' .. hex)

  local u = vim.mpack.Unpacker()
  local p = vim.mpack.Packer()
  local s = vim.mpack.Session()
  getmetatable(u).__gc(u)
  getmetatable(p).__gc(p)
  getmetatable(s).__gc(s)
  local ok_u = pcall(u, '\1')
  local ok_p = pcall(p, 1)
  local ok_s = pcall(s.receive, s, '\1')
  assert(not ok_u and not ok_p and not ok_s, 'use after __gc must raise Lua error')

  local ok_big, err_big = pcall(vim.mpack.decode, '\xdb\xff\xff\xff\xff')
  assert(not ok_big and tostring(err_big):find('incomplete', 1, true),
    '4GiB truncated str32 must fail cleanly without OOM abort: ' .. tostring(err_big))
end
io.write('lifecycle_ok\n')
"""


def run_lifecycle(binary):
    env = editor_env(binary)
    env.pop("VIM", None)
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False, encoding="utf-8") as tmp:
        tmp.write(LIFECYCLE_LUA)
        script_path = Path(tmp.name)
    try:
        proc = subprocess.run(
            [str(binary), "--clean", "--headless", "-l", str(script_path)],
            env=env,
            capture_output=True,
            timeout=30,
            check=False,
        )
    finally:
        script_path.unlink(missing_ok=True)
    if proc.returncode != 0 or proc.stdout.decode("utf-8").strip() != "lifecycle_ok":
        raise RuntimeError(
            f"lifecycle check failed (rc={proc.returncode}):\n"
            f"stdout={proc.stdout.decode(errors='replace')}\n"
            f"stderr={proc.stderr.decode(errors='replace')}"
        )


def default_binary():
    candidate = ROOT / "build/reovim/bin/nvim"
    if candidate.is_file():
        return candidate
    return ROOT / "rvim"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=default_binary())
    parser.add_argument("--capture", action="store_true", help="Record golden fixtures from C build (one-time)")
    args = parser.parse_args()

    corpus_out = run_corpus(args.binary)
    rpc_out = capture_rpc(args.binary)

    if args.capture:
        GOLDEN_TXT.write_text(corpus_out, encoding="utf-8")
        RPC_GOLDEN.write_text(json.dumps(rpc_out, indent=2) + "\n", encoding="utf-8")
        print(f"captured {GOLDEN_TXT} ({len(corpus_out.splitlines())} lines) and {RPC_GOLDEN}")
        return

    expected_txt = GOLDEN_TXT.read_text(encoding="utf-8")
    if platform.machine() in ("x86_64", "AMD64"):
        # 0/0 is a NaN with the sign bit there, in nvim too.
        expected_txt = expected_txt.replace("float.nan: cb7ff8", "float.nan: cbfff8")
    if corpus_out != expected_txt:
        diff = "".join(difflib.unified_diff(
            expected_txt.splitlines(True), corpus_out.splitlines(True),
            fromfile="golden.txt", tofile="actual",
        ))
        sys.stderr.write(diff)
        raise SystemExit("mpack corpus output differs from golden.txt")

    expected_rpc = json.loads(RPC_GOLDEN.read_text(encoding="utf-8"))
    if rpc_out != expected_rpc:
        raise SystemExit(
            f"RPC output differs from rpc_golden.json:\n"
            f"  expected={expected_rpc['response_hex']}\n"
            f"  actual  ={rpc_out['response_hex']}"
        )

    run_lifecycle(args.binary)
    print("port_mpack_verify: ok (corpus + unsplit/1-byte/prime-split RPC + __gc/ref lifecycle match golden)")


if __name__ == "__main__":
    main()
