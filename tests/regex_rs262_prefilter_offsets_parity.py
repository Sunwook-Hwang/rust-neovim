#!/usr/bin/env python3
"""RS-262: the 2/3-byte first-byte prefilter must find a match at every byte offset.

The prefilter scans in vector-sized chunks, so a match can sit before, on or after a chunk
edge. Lines of length 1..80 with the match placed at every offset are searched with patterns
whose first-byte set has 2 bytes (`\\cq`) and 3 bytes (`[xzQ]k`, `\\(Qk\\|xb\\|zc\\)`), and
every match position must equal official nvim's.
"""

import json, os, subprocess, sys, tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

LUA = r"""
local lines = {}
for len = 1, 80 do
  for off = 0, len - 2 do
    lines[#lines + 1] = string.rep('-', off) .. 'Qk' .. string.rep('-', len - off - 2)
    lines[#lines + 1] = string.rep('.', off) .. 'zc' .. string.rep('.', len - off - 2)
  end
end
for off = 0, 72, 7 do
  lines[#lines + 1] = string.rep('-', off) .. 'Kz' .. string.rep('-', 74 - off)
  lines[#lines + 1] = string.rep('-', off) .. '\195\169kz' .. string.rep('-', 74 - off)
end
lines[#lines + 1] = 'no hit here at all ' .. string.rep('-', 60)
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
local function find_all(pat)
  vim.fn.cursor(1, 1)
  local hits, flags = {}, 'cW'
  while true do
    local p = vim.fn.searchpos(pat, flags)
    if p[1] == 0 then break end
    hits[#hits + 1] = p[1] * 1000 + p[2]
    flags = 'W'
  end
  return hits
end
local res = {
  ic2 = find_all([[\cqk]]),
  ick = find_all([[\ckz]]),
  cls3 = find_all([[[xzQ]k]]),
  alt3 = find_all([[\(Qk\|xb\|zc\)]]),
}
local f = io.open(os.getenv('OUT_JSON'), 'w')
f:write(vim.json.encode(res))
f:close()
vim.cmd('qa!')
"""


def run(binary: str, env: dict, script: Path, out: Path) -> dict:
    e = dict(env, OUT_JSON=str(out))
    subprocess.run([binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", str(script)],
                   env=e, check=True, timeout=120, capture_output=True)
    return json.loads(out.read_text())


def main() -> int:
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <rvi-binary> [nvim-binary]", file=sys.stderr)
        return 2
    rvi = sys.argv[1]
    nvim = sys.argv[2] if len(sys.argv) >= 3 else oracle_path()
    with tempfile.TemporaryDirectory(prefix="rvi-rs262-") as tmp:
        script = Path(tmp) / "probe.lua"
        script.write_text(LUA)
        rvi_env = dict(os.environ)
        rvi_env.setdefault("VIMRUNTIME", str(ROOT / "runtime"))
        got = run(rvi, rvi_env, script, Path(tmp) / "rvi.json")
        n = sum(range(0, 80))  # one Qk and one zc line per (len, off) pair
        nk = len(range(0, 73, 7)) * 2  # Kz + non-ASCII prefix before kz
        assert len(got["ic2"]) == n, f"ic2: {len(got['ic2'])} matches, want {n}"
        assert len(got["ick"]) == nk, f"ick: {len(got['ick'])} matches, want {nk}"
        assert len(got["cls3"]) == n, f"cls3: {len(got['cls3'])} matches, want {n}"
        assert len(got["alt3"]) == 2 * n, f"alt3: {len(got['alt3'])} matches, want {2 * n}"
        print(f"  PASS prefilter_offsets ({n} lines per pattern family)")
        if nvim:
            env = editor_env(rvi)
            exp = run(nvim, env, script, Path(tmp) / "nvim.json")
            assert got == exp, "match positions differ from official nvim"
            print("  PASS prefilter_offsets_match_nvim")
    print("ALL RS-262 PREFILTER OFFSET TESTS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
