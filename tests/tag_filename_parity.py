#!/usr/bin/env python3
"""The file a tag names: wildcards, backticks, absolute and relative names, with and without 'tagrelative'.

taglist() shows the name counted from the tags file; :tag also expands its wildcards and opens it.
Each name runs on the editor under test and on Neovim 0.12.6, and the answers must be equal.
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parent.parent
from _editor_env import editor_env, oracle_path  # noqa: E402

PROBE = r"""
local f, cwd = vim.fn, vim.uv.cwd()
f.mkdir('sub/deep', 'p')
local names = {
  'one.txt', './one.txt', '../one.txt', 'deep/../one.txt', './deep/./x.txt', 'sub/one.txt', 'on?.txt', 'o*.txt',
  'deep/[x].txt', '*.none', 'a b.txt', 'a\\ b.txt', 'a`b.txt', '$NAME.txt', '~none/x', '..', '.', 'deep', 'deep/',
  cwd .. '/one.txt', cwd .. '/sub/../on?.txt', cwd .. '//sub//one.txt', '\u{65e5}\u{672c}.txt', 'e\u{301}?.txt',
  ('long/'):rep(150) .. 'x', ('d/../'):rep(40) .. 'one.txt',
}
for _, path in ipairs({ 'one.txt', 'sub/one.txt', 'sub/deep/x.txt', 'sub/a b.txt', 'sub/a`b.txt', 'a b.txt', 'one2.txt' }) do
  f.writefile({ 'first', 'second' }, path)
end
local lines = {}
for i, name in ipairs(names) do lines[i] = ('t%03d\t%s\t2'):format(i, name) end
f.writefile(lines, 'sub/tags')
f.writefile(lines, 'tags')
local function short(name) return (name:gsub(vim.pesc(cwd), 'CWD')) end
local out = {}
for _, tagrelative in ipairs({ true, false }) do
  vim.o.tagrelative = tagrelative
  for _, tags in ipairs({ 'tags', './tags', 'sub/tags', cwd .. '/sub/tags', 'sub/deep/../tags' }) do
    vim.o.tags = tags
    for i, name in ipairs(names) do
      local tag = ('t%03d'):format(i)
      vim.cmd('silent! %bwipe!')
      local listed = vim.tbl_map(function(t) return short(t.filename) end, f.taglist('^' .. tag .. '$'))
      local ok, err = pcall(vim.cmd, 'silent tag ' .. tag)
      out[#out + 1] = { short(name), tags == 'sub/tags', listed, ok, ok and '' or short(err), short(f.bufname()), f.line('.') }
    end
  end
end
io.write(vim.json.encode(out))
"""


def run(binary):
    with TemporaryDirectory(prefix="tag-filename-") as tmp:
        home, work = Path(tmp).resolve() / "home", Path(tmp).resolve() / "work"
        home.mkdir(), work.mkdir()
        script = home / "probe.lua"
        script.write_text(PROBE, encoding="utf-8")
        done = subprocess.run(
            [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-l", str(script)],
            cwd=work, env=editor_env(binary, home, NAME="one"), capture_output=True, text=True, timeout=60,
        )
        assert done.returncode == 0, f"{binary}: rc {done.returncode} {done.stderr[-400:]}"
        return json.loads(done.stdout)


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    got, want = run(binary), run(oracle_path())
    different = [(a, b) for a, b in zip(got, want, strict=True) if a != b]
    for a, b in different[:10]:
        print(f"  rvim {a}\n  nvim {b}")
    assert not different, f"{len(different)} of {len(want)} tags differ"
    print(f"PASS: tag_filename_parity ({len(want)} tags)")


if __name__ == "__main__":
    main()
