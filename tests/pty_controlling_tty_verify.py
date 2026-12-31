#!/usr/bin/env python3
"""Differential test: terminal jobstart({term=true}) controlling tty (/dev/tty) and window-width PTY sizing."""
from pathlib import Path
import os
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "build/baseline/bin/nvim"
CANDIDATE = ROOT / "target/release/rvi"
RUNTIME = ROOT / "runtime"


def run_probe(exe: Path, lua_path: Path) -> str:
    env = os.environ | {"VIMRUNTIME": str(RUNTIME)}
    proc = subprocess.run(
        [
            str(exe),
            "--headless",
            "--clean",
            "-u",
            "NONE",
            "-i",
            "NONE",
            "--cmd",
            "set columns=160 lines=40",
            "-S",
            str(lua_path),
        ],
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
        check=False,
    )
    assert proc.returncode == 0, f"{exe} failed ({proc.returncode}): {proc.stdout}\n{proc.stderr}"
    return proc.stdout.strip()


def main() -> None:
    if sys.platform == "win32":
        print("pty_controlling_tty_verify: skip (unix only)")
        return
    if not CANDIDATE.is_file():
        print(f"pty_controlling_tty_verify: skip (missing {CANDIDATE})")
        return

    with tempfile.TemporaryDirectory(prefix="rvi-pty-ctty-") as td:
        probe = Path(td) / "probe.py"
        probe.write_text(
            "import fcntl, os, struct, termios\n"
            "r, c, _, _ = struct.unpack('HHHH', fcntl.ioctl(1, termios.TIOCGWINSZ, b'\\0'*8))\n"
            "fd = os.open('/dev/tty', os.O_RDWR)\n"
            "tr, tc, _, _ = struct.unpack('HHHH', fcntl.ioctl(fd, termios.TIOCGWINSZ, b'\\0'*8))\n"
            "os.close(fd)\n"
            "print(f'CTTY_OK stdout={r}x{c} tty={tr}x{tc}')\n"
        )
        has_zsh = Path("/bin/zsh").is_file()
        zsh_full = (
            f"""
local zsh_exec_cmd = {{'/bin/zsh', '-c', 'exec "$@"', 'ctty-zsh', {sys.executable!r}, {str(probe)!r}}}
vim.cmd('enew')
local r1_zsh = run_job(vim.api.nvim_get_current_win(), zsh_exec_cmd)
"""
            if has_zsh
            else ""
        )
        zsh_float = (
            """
local buf3 = vim.api.nvim_create_buf(false, true)
local fwin3 = vim.api.nvim_open_win(buf3, true, {
  relative = 'editor', row = 2, col = 5, width = 140, height = 30, style = 'minimal', border = 'rounded'
})
local r2_zsh = run_job(fwin3, zsh_exec_cmd)
io.write(r1_zsh .. '\\n' .. r2_zsh .. '\\n')
"""
            if has_zsh
            else ""
        )
        lua = Path(td) / "run.lua"
        lua.write_text(
            f"""
local function run_job(win, cmd)
  local done = false
  local out = {{}}
  vim.fn.jobstart(cmd, {{
    term = true,
    on_stdout = function(_, data)
      for _, l in ipairs(data) do
        -- The CR at the end of a line comes with it or in a piece of its own.
        l = l:gsub('\\r', '')
        if l ~= '' then table.insert(out, l) end
      end
    end,
    on_exit = function(_, code)
      table.insert(out, 'EXIT=' .. tostring(code))
      done = true
    end,
  }})
  vim.wait(4000, function() return done end)
  return string.format('WIN=%dx%d %s', vim.api.nvim_win_get_height(win), vim.api.nvim_win_get_width(win), table.concat(out, ' '))
end

local direct_cmd = {{{sys.executable!r}, {str(probe)!r}}}
local sh_exec_cmd = {{'sh', '-c', 'exec "$@" < /dev/null', 'ctty-probe', {sys.executable!r}, {str(probe)!r}}}

vim.cmd('enew')
local r1 = run_job(vim.api.nvim_get_current_win(), direct_cmd)
vim.cmd('enew')
local r1_sh = run_job(vim.api.nvim_get_current_win(), sh_exec_cmd)
{zsh_full}
local buf = vim.api.nvim_create_buf(false, true)
local fwin = vim.api.nvim_open_win(buf, true, {{
  relative = 'editor', row = 2, col = 5, width = 140, height = 30, style = 'minimal', border = 'rounded'
}})
local r2 = run_job(fwin, direct_cmd)
local buf2 = vim.api.nvim_create_buf(false, true)
local fwin2 = vim.api.nvim_open_win(buf2, true, {{
  relative = 'editor', row = 2, col = 5, width = 140, height = 30, style = 'minimal', border = 'rounded'
}})
local r2_sh = run_job(fwin2, sh_exec_cmd)
io.write(r1 .. '\\n' .. r1_sh .. '\\n' .. r2 .. '\\n' .. r2_sh .. '\\n')
{zsh_float}
vim.cmd('qa!')
"""
        )

        expected_per_win = 3 if has_zsh else 2
        cand = run_probe(CANDIDATE, lua)
        assert cand.count("CTTY_OK stdout=38x160 tty=38x160") == expected_per_win, f"full-window probes failed: {cand!r}"
        assert cand.count("CTTY_OK stdout=30x140 tty=30x140") == expected_per_win, f"float-window probes failed: {cand!r}"
        assert cand.count("EXIT=0") == expected_per_win * 2, f"expected EXIT=0 {expected_per_win * 2} times: {cand!r}"

        if BASELINE.is_file():
            base = run_probe(BASELINE, lua)
            assert cand == base, f"diff vs baseline:\n  baseline:  {base!r}\n  candidate: {cand!r}"

        # Verify bash-sensitive env vars (SHELLOPTS, IFS, POSIXLY_CORRECT, unset SHLVL)
        # are preserved without mutation across /bin/zsh terminal jobs.
        if has_zsh:
            env_lua = Path(td) / "env_parity.lua"
            env_lua.write_text(
                f"""
local function run_term(cmd, env)
  local done, out = false, {{}}
  vim.cmd('enew')
  vim.fn.jobstart(cmd, {{
    term = true,
    env = env,
    clear_env = true,
    on_stdout = function(_, data)
      for _, l in ipairs(data) do
        -- The CR at the end of a line comes with it or in a piece of its own.
        l = l:gsub('\\r', '')
        if l ~= '' then table.insert(out, l) end
      end
    end,
    on_exit = function(_, code)
      table.insert(out, 'EXIT=' .. tostring(code))
      done = true
    end,
  }})
  vim.wait(4000, function() return done end)
  return table.concat(out, ' ')
end

local r_shellopts = run_term(
  {{'/bin/zsh', '-c', [[/bin/bash -c 'echo SHELLOPTS=$SHELLOPTS']]}},
  {{ PATH = '/usr/bin:/bin', SHELLOPTS = 'errexit', HOME = '/tmp' }}
)
local r_posix = run_term(
  {{'/bin/zsh', '-c', [[/bin/bash -c 'echo POSIX_OK=$POSIXLY_CORRECT']]}},
  {{ PATH = '/usr/bin:/bin', POSIXLY_CORRECT = '1', HOME = '/tmp' }}
)
local r_ifs_shlvl = run_term(
  {{{sys.executable!r}, '-c', 'import os; print("IFS=" + repr(os.environ.get("IFS")), "SHLVL=" + repr(os.environ.get("SHLVL")))'}},
  {{ PATH = '/usr/bin:/bin', IFS = ',', HOME = '/tmp' }}
)
io.write(r_shellopts .. '\\n' .. r_posix .. '\\n' .. r_ifs_shlvl .. '\\n')
vim.cmd('qa!')
"""
            )
            env_cand = run_probe(CANDIDATE, env_lua)
            assert "errexit" in env_cand and "privileged" not in env_cand, f"SHELLOPTS mutated: {env_cand!r}"
            assert "readonly variable" not in env_cand and "POSIX_OK=1" in env_cand, f"POSIXLY_CORRECT failed: {env_cand!r}"
            assert "IFS=','" in env_cand and "SHLVL=None" in env_cand, f"IFS/SHLVL mutated: {env_cand!r}"
            if BASELINE.is_file():
                env_base = run_probe(BASELINE, env_lua)
                assert env_cand == env_base, f"env diff vs baseline:\n  baseline:  {env_base!r}\n  candidate: {env_cand!r}"

    print("pty_controlling_tty_verify: ok (reovim == baseline)")


if __name__ == "__main__":
    main()
