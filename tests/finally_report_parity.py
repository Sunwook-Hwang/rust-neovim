"""What 'verbose' says when a :finally clause holds back, resumes or drops something, as nvim 0.12.6.

Usage: finally_report_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

# What the :try block does, and what the :finally clause does with it.
ACTS = {
    "break": "break", "continue": "continue", "finish": "finish", "return": "return",
    "value": "return 'text'", "list": "return [1, 'two', {'k': v:null}]", "long": "return repeat('x', 900)",
    "throw": "throw 'thrown 100%s'", "wide": "throw repeat('한', 300)", "error": "call Missing()",
    "command": "nosuchcommand", "echoerr": "echoerr 'e'", "interrupt": "throw 'Vim:Interrupt'", "nothing": "let x = 1",
}
ENDS = {"let": "let y = 1", **{name: ACTS[name] for name in ("break", "continue", "value", "throw", "error", "finish")}}


def script() -> str:
    lines = ["set nomore cmdheight=1 shortmess+=I"]
    for number, (act, end) in enumerate((act, end) for act in ACTS for end in ENDS):
        finish = "finish" in (act, end)
        body = ["for i in [1, 2]", "try", ACTS[act], "finally", ENDS[end], "endtry", "endfor"]
        if finish:
            lines.append(f"call writefile({body!r}, 'held{number}.vim')")
            run = f"source held{number}.vim"
        else:
            lines += [f"function! Held{number}()", *body, "endfunction"]
            run = f"call Held{number}()"
        lines += [
            f"let out = '{act}|{end}'",
            "try",
            f"redir => shown | silent 14verbose {run} | redir END",
            "catch", "redir END", "let shown ..= '|caught ' .. v:exception", "endtry",
            "let rows = filter(split(shown, '\\n'), {_, row -> row =~# 'pending\\|resumed\\|discarded\\|caught'})",
            "call writefile([out] + rows, 'out.txt', 'a')",
        ]
    return "\n".join([*lines, "qall!", ""])


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as name:
        home = Path(name)
        (home / "probe.vim").write_text(script().replace('"', "'"), encoding="utf-8")
        done = subprocess.run([binary, "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", "probe.vim"],
                              cwd=home, env=editor_env(binary, home), capture_output=True, timeout=120)
        out = home / "out.txt"
        assert out.exists(), f"{binary}: rc={done.returncode} {done.stderr[-600:]!r}"
        return out.read_text(errors="backslashreplace").replace(str(home.resolve()), "HOME").split("\n")


def main() -> int:
    ours = run(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi").resolve())
    theirs = run(pinned_nvim())
    reports = sum(word in row for row in theirs for word in ("made pending", " resumed", " discarded"))
    wrong = [(a, b) for a, b in zip(ours, theirs) if a != b]
    for a, b in wrong[:6]:
        print(f"rvim {a[:300]}\nnvim {b[:300]}")
    print(f"finally_report_parity: {len(theirs)} rows, {reports} reports, {len(wrong)} differ")
    return bool(wrong) or len(ours) != len(theirs) or reports < 60


if __name__ == "__main__":
    raise SystemExit(main())
