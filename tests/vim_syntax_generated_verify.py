#!/usr/bin/env python3
"""The names that syntax/vim.vim colours (#736), and the check that no runtime file is missing in a package.

The package had no syntax/vim/generated.vim: commands, options, functions and events in Vim scripts had no colours.

1. runtime/syntax/vim/generated.vim is what scripts/gen_vim_syntax.lua makes now (--check).
2. It is the file of the pinned Neovim, but for the first line (the GENERATED marker).
3. Commands, options, functions and events have their groups in a Vim script.
4. scripts/check_package_runtime.py takes a complete runtime and names a missing, an empty and a foreign file.

Usage: vim_syntax_generated_verify.py [rvi-binary]
"""
from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path, runtime_for

ROOT = Path(__file__).resolve().parents[1]
GENERATED = "syntax/vim/generated.vim"
LINES = {
    "bnext": "vimCommand", "wincmd l": "vimWincmd", "set |pumborder=bold": "vimOption", "set |number": "vimOption",
    "call |nvim_buf_get_lines()": "vimFuncName", "call |search('x')": "vimFuncName", "autocmd |LspAttach * echo": "nvimAutoEvent",
    "autocmd |BufEnter * echo": "vimAutoEvent", "echo v:|throwpoint": "vimVimVarName", "highlight PmenuSel guifg=red": "vimHighlight",
}


def run(binary: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run([str(binary), "--clean", "--headless", "-n", "-i", "NONE", *args], env=editor_env(binary),
                          capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)


def colours(binary: Path) -> list[str]:
    errors = []
    with tempfile.TemporaryDirectory() as directory:
        script = Path(directory) / "probe.lua"
        names = "{" + ",".join(f"[==[{line}]==]" for line in LINES) + "}"
        script.write_text(f"""vim.cmd('syntax on')
for _, line in ipairs({names}) do
  local column = (line:find('|', 1, true) or 1)
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {{ (line:gsub('|', '')) }})
  vim.cmd('setlocal syntax=vim')
  io.stdout:write(vim.fn.synIDattr(vim.fn.synID(1, column, 1), 'name') .. '\\n')
end
""")
        proc = run(binary, "-S", str(script), "+qa!")
    for (line, group), got in zip(LINES.items(), proc.stdout.splitlines() + [f"nothing ({proc.stderr[-200:]})"] * len(LINES)):
        if got != group:
            errors.append(f"{binary.name}: {line!r} has the group {got}, not {group}")
    return errors


def package_check() -> list[str]:
    sys.path.insert(0, str(ROOT / "scripts"))
    from check_package_runtime import GENERATED as ADDED, runtime_file_errors

    with tempfile.TemporaryDirectory() as directory:
        runtime = Path(directory) / "runtime"
        shutil.copytree(ROOT / "runtime", runtime)
        for rel in ADDED:
            if not (runtime / rel).exists():
                (runtime / rel).parent.mkdir(parents=True, exist_ok=True)
                (runtime / rel).write_text("made by the package step\n")
        complete = runtime_file_errors(runtime)
        (runtime / GENERATED).unlink()
        (runtime / "syntax/lua.vim").unlink()
        (runtime / "doc/tags").write_text("")
        (runtime / "syntax/lua.vim.orig").write_text("x")
        broken = runtime_file_errors(runtime)
    want = ["missing: syntax/lua.vim", f"missing: {GENERATED}", "empty: doc/tags", "not expected: syntax/lua.vim.orig"]
    return [f"complete runtime: {error}" for error in complete] + ([] if broken == want else [f"broken runtime gives {broken}, not {want}"])


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    check = run(binary, "-l", str(ROOT / "scripts/gen_vim_syntax.lua"), "--check")
    errors = [] if check.returncode == 0 else [check.stderr.strip() or check.stdout.strip()]
    errors += colours(binary) + package_check()
    oracle = oracle_path()
    if oracle:
        marker, _, ours = (ROOT / "runtime" / GENERATED).read_text().partition("\n")
        if "GENERATED" not in marker or ours != (runtime_for(oracle) / GENERATED).read_text():
            errors.append(f"runtime/{GENERATED} differs from the one of {oracle}")
        errors += colours(Path(oracle))
    print("vim_syntax_generated_verify: " + ("FAIL\n  " + "\n  ".join(errors) if errors else "ok" + ("" if oracle else " (no oracle)")))
    return bool(errors)


if __name__ == "__main__":
    sys.exit(main())
