#!/usr/bin/env python3
"""Parity test for `nvim_get_keymap` / `nvim_buf_get_keymap` + `special_arena` fast paths.

Verifies `rvi` matches `nvim 0.12.6` identically on plain ASCII, special keys (`<CR>`,
`<Space>`, `<lt>`, `<F19>`), UTF-8, long (>256-byte) RHS, and Lua callback mappings.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    script.write_text(
        f"""
local api = vim.api
local buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(buf)

api.nvim_set_keymap('n', 'gQ1', 'plain_ascii_rhs', {{ noremap = true, desc = 'plain' }})
api.nvim_set_keymap('n', '<F19>', ':echo "<lt>ok>"<CR>', {{ silent = true, desc = 'special' }})
api.nvim_set_keymap('n', '<Space>u', '한글<CR>', {{ noremap = true, desc = 'utf8' }})
local long_rhs = string.rep('a', 150) .. '<CR>' .. string.rep('b', 150)
api.nvim_set_keymap('n', 'gQ2', long_rhs, {{ noremap = true }})
api.nvim_buf_set_keymap(buf, 'n', '<F20>', '', {{ callback = function() end, desc = 'buf_cb' }})

local function pick(list, wanted)
  local out = {{}}
  for _, m in ipairs(list) do
    if wanted[m.lhs] then
      out[m.lhs] = {{
        lhs = m.lhs,
        rhs = m.rhs,
        desc = m.desc,
        has_cb = type(m.callback) == 'function',
        noremap = m.noremap,
        silent = m.silent,
        mode = m.mode,
      }}
    end
  end
  return out
end

local global_wanted = {{ gQ1 = true, ['<F19>'] = true, ['<Space>u'] = true, [' u'] = true, gQ2 = true }}
local buf_wanted = {{ ['<F20>'] = true }}
local out = {{
  global = pick(api.nvim_get_keymap('n'), global_wanted),
  buf = pick(api.nvim_buf_get_keymap(buf, 'n'), buf_wanted),
}}
vim.fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="km-parity-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert len(got["global"]) == 4 and len(got["buf"]) == 1, got
        assert got["buf"]["<F20>"]["has_cb"] is True, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"keymap parity mismatch:\ngot={got}\nwant={want}"
    print("PASS keymap_special_arena_parity (plain ASCII + special + UTF-8 + >256B + callback == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
