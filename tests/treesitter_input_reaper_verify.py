#!/usr/bin/env python3
"""Tree-sitter reads its input as in nvim, a line and 256 bytes at most at a time; the reaper of trees."""
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
TS_RS = ROOT / "crates/lua/src/lua/treesitter.rs"
TS_FFI_RS = ROOT / "crates/core/src/ffi/treesitter.rs"
TS_RETIRED_RS = ROOT / "crates/lua/src/lua/treesitter_retired.rs"
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"


def verify_source_contracts() -> None:
    ts_src = TS_RS.read_text() + "\n" + TS_FFI_RS.read_text()
    retired_src = TS_RETIRED_RS.read_text() + "\n" + TS_FFI_RS.read_text()

    assert "fn line_chunk(" in ts_src, "a read of the input gives a part of one line"
    assert "pack_lines" not in ts_src, "a read of several lines stays wrong after an edit with a wrong size (#770)"
    assert "memchr::memchr" in ts_src or "libc_ext::memchr" in ts_src, (
        "expected memchr-based embedded-NL translation"
    )
    assert "reaper_delete_tree" in ts_src, "reovim_ts_tree_gc must route through reaper_delete_tree"

    assert "INPUT_BUFFER_SIZE: usize = 256" in retired_src, "expected the 256-byte buffer of nvim"
    assert "reaper_drain(false)" in retired_src, "tslua_remove_lang must drain reaper before unload"


def verify_live_treesitter_parse_and_gc() -> None:
    if not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        return

    lua_script = r"""
local buf = vim.api.nvim_create_buf(false, true)
-- A Lua buffer with a line that takes many reads, >4200 bytes.
local lines = {}
for i = 1, 180 do
  lines[#lines + 1] = string.format('local value_%d = "한글🙂 %d"', i, i)
end
lines[#lines + 1] = 'local long_str = "' .. string.rep('a', 4200) .. '"'
lines[#lines + 1] = 'return value_1, long_str'
vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)

local ok, parser = pcall(vim.treesitter.get_parser, buf, 'lua')
if not ok or not parser then
  -- Skip live check only if lua parser is unavailable in this environment.
  vim.cmd('qa!')
end

local trees = parser:parse(true)
assert(trees and trees[1], 'initial parse failed')
local root = trees[1]:root()
assert(not root:has_error(), 'unexpected parse error: ' .. root:sexpr())
local sr, _, er, _ = root:range()
assert(sr == 0 and er >= #lines - 1, string.format('unexpected root range: %d..%d vs %d', sr, er, #lines))

-- Verify embedded NUL (stored as '\n' in memline) is translated to '\0' rather than splitting lines.
local nul_buf = vim.api.nvim_create_buf(false, true)
vim.api.nvim_buf_set_lines(nul_buf, 0, -1, false, { 'local s = "a' .. string.char(0) .. 'b"' })
local nul_parser = vim.treesitter.get_parser(nul_buf, 'lua')
local nul_root = nul_parser:parse(true)[1]:root()
local nsr, _, ner, _ = nul_root:range()
assert(nsr == 0 and ner <= 1, string.format('embedded NUL must not split line: %d..%d', nsr, ner))
vim.api.nvim_buf_delete(nul_buf, { force = true })

-- Repeatedly mutate and re-parse + trigger GC sweeps to stress the async TSTree reaper.
for i = 1, 80 do
  local ch = (i % 2 == 0) and 'X' or 'Y'
  vim.api.nvim_buf_set_lines(buf, 4, 5, false, { 'local value_5 = "' .. ch .. '"' })
  local t = parser:parse(true)
  assert(t and t[1] and not t[1]:root():has_error(), 'parse failed on iter ' .. i)
  if i % 20 == 0 then
    collectgarbage('collect')
  end
end

vim.api.nvim_buf_delete(buf, { force = true })
collectgarbage('collect')
vim.cmd('qa!')
"""
    env = editor_env(NVIM_BIN, VIMRUNTIME=str(RUNTIME_DIR))
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(lua_script)
        script_path = Path(tf.name)
    try:
        proc = subprocess.run(
            [str(NVIM_BIN), "--headless", "-u", "NONE", "-i", "NONE", "-n", "-l", str(script_path)],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
    finally:
        script_path.unlink(missing_ok=True)
    if proc.returncode != 0:
        sys.stderr.write(f"stdout:\n{proc.stdout}\nstderr:\n{proc.stderr}\n")
        raise SystemExit(f"live treesitter parse/gc verification failed (rc={proc.returncode})")


def main() -> None:
    verify_source_contracts()
    verify_live_treesitter_parse_and_gc()
    print("treesitter_input_reaper_verify: ok")


if __name__ == "__main__":
    main()
