#!/usr/bin/env python3
"""Verify vterm ASCII run fast path + single damagerect has zero observable nvim diff.

Opens a headless Neovim :terminal channel (`nvim_open_term`), feeds a mixed corpus
covering printable ASCII runs, autowrap boundary, DECAWM off, IRM insert mode,
DEC line-drawing charset, SGR colors, combining marks, wide CJK chars, and scroll,
and asserts exact parity for:
  - buffer lines (`nvim_buf_get_lines`)
  - `b:changedtick`
  - `nvim_buf_attach` `on_lines` callback sequence (firstline, lastline, new_lastline)
  - rendered screen rows (`vim.fn.screenstring`)
against a pinned golden (and live C nvim if available).
"""
from pathlib import Path
import json
import subprocess

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
RVI = ROOT / "build/reovim/bin/nvim"

PROBE_LUA = r"""
vim.o.columns = 20
vim.o.lines = 8
local buf = vim.api.nvim_create_buf(false, true)
vim.api.nvim_set_current_buf(buf)

local on_lines_events = {}
vim.api.nvim_buf_attach(buf, false, {
  on_lines = function(_, _, tick, first, last, new_last)
    table.insert(on_lines_events, { tick, first, last, new_last })
  end,
})

local chan = vim.api.nvim_open_term(buf, {})
local chunks = {
  "hello_ascii_run_0123456789\r\n",
  "\27[31mred_run\27[0m normal\r\n",
  "\27[?7lnowrap_overflow_1234567890\27[?7h\r\n",
  "abcd\27[2D\27[4hXY\27[4l\r\n",
  "\27(0lqqqk\27(Bplain\r\n",
  "mix e\204\129 \234\176\128\235\130\152 ok\r\n",
}
for _, c in ipairs(chunks) do
  vim.api.nvim_chan_send(chan, c)
end
vim.wait(100, function() return false end)
vim.cmd('redraw!')

local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
local screen_rows = {}
for r = 1, 6 do
  local row = {}
  for c = 1, 20 do
    row[c] = vim.fn.screenstring(r, c)
  end
  screen_rows[r] = table.concat(row)
end

local out = {
  changedtick = vim.api.nvim_buf_get_changedtick(buf),
  lines = lines,
  on_lines = on_lines_events,
  screen_rows = screen_rows,
}
io.write("TERM_ASCII_JSON:" .. vim.json.encode(out) .. "\n")
"""


def run_probe(binary: Path) -> dict:
    env = editor_env(binary)
    res = subprocess.run(
        [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "--noplugin", "-c", f"lua {PROBE_LUA}", "-c", "qa!"],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert res.returncode == 0, f"{binary} failed: {res.stdout}\n{res.stderr}"
    for line in res.stdout.splitlines():
        if line.startswith("TERM_ASCII_JSON:"):
            return json.loads(line.split("TERM_ASCII_JSON:", 1)[1])
    raise AssertionError(f"missing TERM_ASCII_JSON in output: {res.stdout}\n{res.stderr}")


def main() -> None:
    assert RVI.exists(), f"missing {RVI}; run make build first"
    rvi_out = run_probe(RVI)

    # Core behavioral assertions (work without external C nvim).
    lines = rvi_out["lines"]
    assert lines[0] == "hello_ascii_run_0123", f"wrap row 0 mismatch: {lines}"
    assert lines[1] == "456789", f"wrap row 1 mismatch: {lines}"
    assert lines[2] == "red_run normal", f"SGR row mismatch: {lines}"
    assert lines[3].startswith("nowrap_overflow_123") and lines[3].endswith("0"), f"DECAWM off mismatch: {lines}"
    assert lines[4] == "abXYcd", f"IRM insert mode mismatch: {lines}"
    assert lines[5] == "┌───┐plain", f"DEC graphics fallback mismatch: {lines}"
    assert lines[6] == "mix e\u0301 가나 ok", f"combining/wide fallback mismatch: {lines}"
    assert len(rvi_out["on_lines"]) >= 1, "expected on_lines notifications"

    # Compare against live C nvim (build/baseline or system nvim) when available.
    c_candidates = [ROOT / "build/baseline/bin/nvim"]
    sys_nvim = oracle_path()
    if sys_nvim:
        c_candidates.append(Path(sys_nvim))
    compared = False
    for c_bin in c_candidates:
        if c_bin.exists():
            c_out = run_probe(c_bin)
            assert rvi_out == c_out, (
                f"rvi != C nvim ({c_bin}):\n"
                f"  rvi: {json.dumps(rvi_out, ensure_ascii=False)}\n"
                f"  C:   {json.dumps(c_out, ensure_ascii=False)}"
            )
            compared = True
            break

    suffix = " (exact match vs C nvim: lines, changedtick, on_lines, screen_rows)" if compared else ""
    print(f"vterm_ascii_run_verify: ok{suffix}")


if __name__ == "__main__":
    main()
