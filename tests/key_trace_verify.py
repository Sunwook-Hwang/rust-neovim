#!/usr/bin/env python3
"""Verify opt-in per-key stage timestamp tracing (W3#2): default off, env-gated on."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"
ANALYZE = ROOT / "scripts/key_trace_analyze.py"

LUA_TYPING_DRIVER = r"""
vim.bo.filetype = 'lua'
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'local a = 1', '' })
vim.treesitter.start(0, 'lua')
vim.api.nvim_win_set_cursor(0, { 2, 0 })
local esc = vim.api.nvim_replace_termcodes('<Esc>', true, false, true)
vim.api.nvim_feedkeys('ilocal x = 42' .. esc, 'tx', false)
vim.cmd('redraw!')
if vim.fn.getline(2) ~= 'local x = 42' then
  vim.cmd('cquit 1')
end
"""


def main() -> None:
    if not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        print("key_trace_verify: skipped (no build/reovim/bin/nvim)")
        return

    with tempfile.TemporaryDirectory(prefix="rvi-key-trace-test-") as tmp:
        trace_off = Path(tmp) / "should_not_exist.jsonl"
        env_off = {
            k: v for k, v in os.environ.items() if k != "REOVIM_KEY_TRACE"
        } | {"VIMRUNTIME": str(RUNTIME_DIR), "HOME": tmp}
        proc_off = subprocess.run(
            [str(NVIM_BIN), "--clean", "--headless", "-c", f"lua {LUA_TYPING_DRIVER}", "-c", "qa!"],
            env=env_off,
            capture_output=True,
            text=True,
            timeout=20,
        )
        assert proc_off.returncode == 0, proc_off.stderr
        assert not trace_off.exists()

        trace_on = Path(tmp) / "trace.jsonl"
        env_on = env_off | {"REOVIM_KEY_TRACE": str(trace_on)}
        proc_on = subprocess.run(
            [str(NVIM_BIN), "--clean", "--headless", "-c", f"lua {LUA_TYPING_DRIVER}", "-c", "qa!"],
            env=env_on,
            capture_output=True,
            text=True,
            timeout=20,
        )
        assert proc_on.returncode == 0, proc_on.stderr
        assert trace_on.is_file(), "expected REOVIM_KEY_TRACE JSONL file to be written on exit"
        records = [json.loads(line) for line in trace_on.read_text().splitlines() if line.strip()]
        assert len(records) >= 1, f"expected >= 1 trace record, got {len(records)}"
        assert any(r["edit_ns"] > 0 for r in records), records
        assert any(r["on_bytes_n"] > 0 for r in records), records
        assert any(r["ts_parse_n"] > 0 for r in records), records

        report_json = Path(tmp) / "report.json"
        analyze = subprocess.run(
            [sys.executable, str(ANALYZE), "--trace", str(trace_on), "--json", str(report_json)],
            capture_output=True,
            text=True,
            timeout=20,
        )
        assert analyze.returncode == 0, analyze.stderr
        report = json.loads(report_json.read_text())
        assert report["edit_records"] >= 1, report

    print("key_trace_verify: ok")


if __name__ == "__main__":
    main()
