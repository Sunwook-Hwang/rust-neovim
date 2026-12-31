"""Verify autocmd pre-scan fast reject preserves exact dispatch, augroup, and BufWipeout parity."""

from pathlib import Path
import json
import subprocess
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME = ROOT / "runtime"

LUA_PROBE = r"""
local log = {}
local function rec(tag, val)
  log[#log + 1] = { tag, val }
end

-- Create a secondary buffer with buffer-local autocmds on hot events
local b1 = vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_lines(b1, 0, -1, false, { "hello world", "second line" })

local b2 = vim.api.nvim_create_buf(true, true)
local b3 = vim.api.nvim_create_buf(true, true)

local g_other = vim.api.nvim_create_augroup("PrescanOther", { clear = true })
local g_target = vim.api.nvim_create_augroup("PrescanTarget", { clear = true })

vim.api.nvim_create_autocmd({ "CursorMoved", "CursorMovedI", "TextChanged", "TextChangedI" }, {
  buffer = b2,
  callback = function(ev)
    rec("b2:" .. ev.event, ev.buf)
  end,
})

vim.api.nvim_create_autocmd("User", {
  group = g_other,
  pattern = "Ping",
  callback = function(ev)
    rec("other_group", ev.match)
  end,
})

vim.api.nvim_create_autocmd("User", {
  group = g_target,
  pattern = "Ping",
  callback = function(ev)
    rec("target_group", ev.match)
  end,
})

vim.api.nvim_create_autocmd("BufWipeout", {
  buffer = b3,
  callback = function(ev)
    rec("wipe_b3", ev.buf)
  end,
})

-- 1. Move cursor and edit in b1 (only b2 has buffer-local CursorMoved/TextChanged):
--    pre-scan fast rejects; no callbacks should fire.
vim.api.nvim_win_set_cursor(0, { 1, 3 })
vim.cmd("normal! lll")
vim.api.nvim_buf_set_lines(b1, 0, 1, false, { "hello edited" })
rec("after_b1_edits", #log)

-- 2. Trigger group-filtered doautocmd (matching and non-matching groups).
vim.cmd("doautocmd PrescanOther User Ping")
vim.cmd("doautocmd PrescanTarget User Ping")
vim.cmd("doautocmd User Ping")

-- 3. Switch to b2 and trigger its buffer-local CursorMoved/TextChanged.
vim.api.nvim_set_current_buf(b2)
vim.api.nvim_buf_set_lines(b2, 0, -1, false, { "b2 line 1", "b2 line 2" })
vim.cmd("doautocmd CursorMoved")
vim.cmd("doautocmd TextChanged")

-- 4. Wipe b2 (buffer-local autocmd cleanup must still run even if BufWipeout has only b3).
vim.api.nvim_set_current_buf(b1)
vim.cmd("bwipeout! " .. b2)
local remaining_b2 = 0
for _, ac in ipairs(vim.api.nvim_get_autocmds({ event = "CursorMoved" })) do
  if ac.buffer == b2 then
    remaining_b2 = remaining_b2 + 1
  end
end
rec("remaining_cursormoved_after_b2_wipe", remaining_b2)

-- 5. Wipe b3 (its BufWipeout autocmd must fire).
vim.cmd("bwipeout! " .. b3)

-- 6. Global pattern (buffer == 0) still fires on b1.
vim.api.nvim_create_autocmd("CursorMoved", {
  pattern = "*",
  callback = function(ev)
    rec("global_cm", ev.buf == b1 and 1 or 0)
  end,
})
vim.cmd("doautocmd CursorMoved")

vim.fn.writefile({ vim.json.encode(log) }, vim.env.AUTOCMD_VERIFY_OUT)
"""


def run_probe(binary: Path) -> list:
    with (
        tempfile.NamedTemporaryFile(suffix=".lua", mode="w", delete=False) as lf,
        tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tf,
    ):
        lf.write(LUA_PROBE)
        lua_path = Path(lf.name)
        out_path = Path(tf.name)
    try:
        res = subprocess.run(
            [
                str(binary),
                "--clean",
                "--headless",
                "-u",
                "NONE",
                "-i",
                "NONE",
                "-l",
                str(lua_path),
            ],
            env=editor_env(binary, VIMRUNTIME=str(RUNTIME), AUTOCMD_VERIFY_OUT=str(out_path)),
            capture_output=True,
            text=True,
            timeout=30,
        )
        assert res.returncode == 0, f"{binary} failed:\n{res.stderr}"
        return json.loads(out_path.read_text())
    finally:
        lua_path.unlink(missing_ok=True)
        out_path.unlink(missing_ok=True)


def main() -> None:
    assert BIN.exists(), f"missing binary: {BIN}"
    got = run_probe(BIN)
    assert ["after_b1_edits", 0] in got, got
    assert ["remaining_cursormoved_after_b2_wipe", 0] in got, got
    assert any(item[0] == "wipe_b3" for item in got), got
    assert any(item[0] == "global_cm" and item[1] == 1 for item in got), got
    baseline = ROOT / "build/baseline/bin/nvim"
    if baseline.exists():
        exp = run_probe(baseline)
        assert got == exp, f"reovim != baseline:\ngot={got}\nexp={exp}"
        print(f"autocmd_prescan_verify: ok ({len(got)} events, reovim == baseline)")
    else:
        print(f"autocmd_prescan_verify: ok ({len(got)} events)")


if __name__ == "__main__":
    main()
