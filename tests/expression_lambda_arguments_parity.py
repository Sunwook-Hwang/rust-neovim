#!/usr/bin/env python3
"""nvim_parse_expression() gives the tree, the error and the colours of nvim 0.12.6 for braces, commas and arrows
in every order, and an answer where nvim itself crashes (#766).

Behind a dictionary or a lambda in the arguments of a lambda ("{a,{}x") the parser was still reading arguments, but
had lost the lambda they belong to: the end of rvim, and a segmentation fault in nvim. The command line colours what
is typed after CTRL-R =, so typing that ended the editor.
Both ended as well at an open brace in a name ("a{b") and at an operator behind a wrong bracket (",},").
"""

import itertools
import json
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

TOKENS = ["{", "}", "a", ",", "->", "[", "]", "+", " "]
PARTS = 6
CRASHERS = ["{a,{}x", "{a,{},", "{a,{}->", "{a,{}->b}", "{a,b,{}x", "{a,{b->c}}", "{a,{b->c},d->e}", "{a,{}}->"]
CRASHERS += ["a{b", "a{b}{c", ",},", "->]->", "[(a{b"]
SCRIPT = r"""
local out = io.open('out', 'w')
for _, text in ipairs(vim.json.decode(io.open('texts'):read('*a'))) do
  local tree = vim.api.nvim_parse_expression(text, '', true)
  local err = tree.error and tree.error.message or 'no error'
  out:write(vim.fn.sha256(vim.inspect(tree)):sub(1, 12), ' ', err, '\n')
  if vim.env.LVALUES then
    vim.api.nvim_parse_expression(text, 'l', true)
  end
end
out:write('end\n')
out:close()
"""


def nvim_answers(tokens: tuple[str, ...]) -> bool:
    """nvim ends at many a closing bracket without its opening one, at an open brace behind a name, and at
    the texts of #766."""
    opened, previous = [], ""
    for token in tokens:
        if token in "{[":
            opened.append((token, previous))
        elif token in "}]" and (not opened or opened.pop()[0] != {"}": "{", "]": "["}[token]):
            return False
        previous = previous if token == " " else token
    in_name = any(token == "{" and before and before in "a}]" for token, before in opened)
    return not in_name and not re.search("{ *a? *,.*{", "".join(tokens))


def run(binary: str, texts: list[str], **variables: str) -> list[str]:
    """The digest of the answer and the error for each text."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "rows.lua").write_text(SCRIPT)
        (home / "texts").write_text(json.dumps(texts))
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-l", "rows.lua"], cwd=home,
            env=editor_env(binary, home, **variables), stdin=subprocess.DEVNULL, capture_output=True, timeout=100,
        )  # fmt: skip
        rows = (home / "out").read_text().split("\n")[:-1]
        if done.returncode or rows[-1:] != ["end"]:
            return [f"the editor ended with {done.returncode} {done.stderr[-200:]!r}"] * len(texts)
        return rows[:-1]


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    rows = [row for length in range(1, 6) for row in itertools.product(TOKENS, repeat=length)]
    texts = ["".join(row) for row in rows if nvim_answers(row)]
    others = ["".join(row) for row in rows if not nvim_answers(row)]
    with ThreadPoolExecutor(PARTS) as pool:

        def sweep(binary: str, texts: list[str], **variables: str) -> dict[str, str]:
            parts = [texts[part::PARTS] for part in range(PARTS)]
            answers = pool.map(lambda part: run(binary, part, **variables), parts)
            return {text: row for part, rows in zip(parts, answers) for text, row in zip(part, rows)}

        ours = sweep(rvim, texts, LVALUES="1")
        alone = sweep(rvim, others + CRASHERS, LVALUES="1")
        theirs = sweep(str(oracle_path()), texts)
    failures = [f"{text!r}\n  rvim {ours[text]}\n  nvim {theirs[text]}" for text in texts if ours[text] != theirs[text]]
    failures += [f"{text!r}: {row}" for text, row in alone.items() if row.startswith("the editor")]
    failures += [f"{text!r}: {alone[text]}" for text in CRASHERS if "E15: " not in alone[text]]
    for failure in failures[:8]:
        print("FAIL", failure)
    print(f"expressions with braces: {len(texts)} as in nvim, {len(alone)} answered, {len(failures)} failures")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
