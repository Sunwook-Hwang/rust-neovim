#!/usr/bin/env python3
"""Tag lookups in sorted, case-folded, unsorted, damaged and very long tags files (#571).

Every kind of file is searched for whole names, starts of names and patterns, with each 'tagcase',
with and without 'tagbsearch', alone and together with other files in 'tags'. Tags, their order and
the errors must be those of Neovim 0.12.6.

Cost: a lookup in a sorted file reads a few places of it. The instructions and the memory of the
editor must not grow with the file; rvim read the whole file, for each lookup when it was over 16 MB.

    tag_file_search_parity.py <editor binary>
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path
from _work_meter import LUA_WORK, available

SIZES = (20_000, 100_000, 500_000)
NAMES = [f"{word}{end}" for word in ("alpha", "Alpha", "ALPHA", "beta", "Beta", "gamma", "Zed", "zed", "_x", "a", "A", "~t")
         for end in ("", "", "_one", "_Two", "2", "é")] + [f"fill{n:03d}" for n in range(150)]
HEADER = "!_TAG_FILE_SORTED\t{}\t/how/\n"


def lines(names, long=()):
    """A tags file line for each name; those at an index in `long` get a search pattern of that length."""
    long = dict(long)
    return [f"{name}\tf{at % 7}.c\t/^{name} {at}{'x' * long.get(at, 0)}$/;\"\tf\tline:{at}\n" for at, name in enumerate(names)]


def write_files(work):
    exact, fold = lines(sorted(NAMES, key=str.encode)), lines(sorted(NAMES, key=lambda name: name.upper().encode()))
    mixed = lines(NAMES[::-1])
    very_long = lines(sorted(NAMES, key=str.encode), {3: 480, 20: 510, 21: 1100, 90: 5000, 140: 70_000, 221: 9000})
    files = {
        "sorted": HEADER.format(1) + "".join(exact),
        "folded": HEADER.format(2) + "".join(fold),
        "unsorted": HEADER.format(0) + "".join(mixed),
        "claims-sorted": HEADER.format(1) + "".join(mixed),
        "claims-folded": HEADER.format(2) + "".join(exact),
        "no-header": "".join(exact),
        "no-header-unsorted": "".join(mixed),
        "odd-header": HEADER.format("x") + "".join(exact),
        "headers": HEADER.format(1) + "!_TAG_PROGRAM_NAME\tctags\t//\n!_TAG_FILE_ENCODING\tlatin1\t//\n" + "".join(exact),
        "long-lines": HEADER.format(1) + "".join(very_long),
        "long-lines-unsorted": HEADER.format(0) + "".join(very_long[::-1]),
        "blank-lines": HEADER.format(1) + "\n  \n\n".join(exact) + "\n\n",
        "crlf": HEADER.format(1) + "".join(exact).replace("\n", "\r\n"),
        "no-last-newline": HEADER.format(1) + "".join(exact).rstrip("\n"),
        "one-line": exact[0],
        "damaged": HEADER.format(1) + "".join(exact[:120]) + "no tab here\n" + "".join(exact[120:]),
        "damaged-unsorted": HEADER.format(0) + "".join(mixed[:120]) + "no tab here\n" + "".join(mixed[120:]),
        "only-header": HEADER.format(1),
        "empty": "",
    }
    for name, text in files.items():
        (work / name).write_bytes(text.encode())
    (work / "directory").mkdir()
    single = [*files, "directory", "missing"]
    return [*single, "sorted,unsorted,folded", "missing,folded,directory,long-lines", "empty,missing", "claims-sorted,sorted"]


PARITY = r"""
local f, out = vim.fn, {}
local patterns = { '^alpha$', '^Alpha$', '^ALPHA2$', '^zed$', '^a$', '^A', '^al', '^fill07', '^fill149$', '^_x', '^none$', [[^\~t]],
  'pha', 'a.*o', [[\cbeta]], [[^\CBeta]], '^alphaé$', '.' }
local function run(what, ...)
  vim.v.errmsg = ''
  local ok, value = pcall(...)
  if type(value) == 'table' then
    value = vim.tbl_map(function(t) return type(t) == 'table' and { t.name, t.filename, t.cmd:sub(1, 60), #t.cmd, t.line } or t end, value)
  end
  out[#out + 1] = { what, ok, value or '', vim.v.errmsg }
end
vim.o.hidden = true
for _, tags in ipairs(vim.json.decode(vim.env.TAGS)) do
  vim.o.tags = tags
  for _, bsearch in ipairs({ true, false }) do
    vim.o.tagbsearch = bsearch
    for _, case in ipairs({ 'followic', 'followic ic', 'ignore', 'match', 'smart', 'followscs ic scs' }) do
      vim.o.tagcase, vim.o.ignorecase, vim.o.smartcase = case:match('%a+'), case:find(' ic') ~= nil, case:find(' scs') ~= nil
      local where = table.concat({ tags, bsearch and 'tagbsearch' or 'notagbsearch', case }, ' ')
      for _, pattern in ipairs(patterns) do run(where .. ' taglist ' .. pattern, f.taglist, pattern) end
      for _, start in ipairs({ 'al', 'Be', 'fill14', 'nope' }) do run(where .. ' complete ' .. start, f.getcompletion, start, 'tag') end
      for _, name in ipairs({ 'alpha', 'Zed_Two', 'none' }) do
        run(where .. ' :tselect ' .. name, function()
          vim.cmd('silent! 1tag ' .. name)
          return { f.bufname(), tostring(vim.v.errmsg) }
        end)
      end
    end
  end
end
io.write(vim.json.encode(out))
"""

COST = LUA_WORK + r"""
local f = vim.fn
local function peak() return vim.uv.getrusage().maxrss end
local out, count, peak0 = {}, tonumber(vim.env.COUNT), peak()
vim.o.tags = vim.env.TAGS
local function measure(what, lookup)
  collectgarbage()
  local work0, found = work(), 0
  for i = 1, 20 do found = found + lookup(('tag%07d'):format(math.floor(count * i / 21))) end
  out[#out + 1] = { what, work() - work0, peak() - peak0, found }
end
f.taglist('^warm$')
measure('taglist() of a name', function(name) return #f.taglist('^' .. name .. '$') end)
measure('taglist() of a start', function(name) return #f.taglist('^' .. name:sub(1, -2)) end)
measure('completion', function(name) return #f.getcompletion(name:sub(1, -2), 'tag') end)
measure(':tag', function(name) vim.cmd('silent! tag ' .. name) return f.taglist('^' .. name .. '$')[1].name == name and 1 or 0 end)
io.write(vim.json.encode(out))
"""


def run(binary, tmp, script, **extra):
    home = Path(tmp) / f"home-{Path(binary).stat().st_ino}"
    home.mkdir(exist_ok=True)
    probe = home / "probe.lua"
    probe.write_text(script, encoding="utf-8")
    done = subprocess.run(
        [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-l", str(probe)],
        cwd=Path(tmp) / "work", env=editor_env(binary, home, **extra), capture_output=True, text=True, timeout=120,
    )
    assert done.returncode == 0, f"{binary}: rc {done.returncode} {done.stderr[-400:]}"
    return json.loads(done.stdout)


def check_parity(binary, tmp):
    tags = json.dumps(write_files(Path(tmp) / "work"))
    got, want = run(binary, tmp, PARITY, TAGS=tags), run(oracle_path(), tmp, PARITY, TAGS=tags)
    different = [(a, b) for a, b in zip(got, want, strict=True) if a != b]
    for a, b in different[:10]:
        print(f"  rvim {str(a)[:600]}\n  nvim {str(b)[:600]}")
    assert not different, f"{len(different)} of {len(want)} lookups differ"
    assert sum(bool(row[2]) for row in want) > len(want) // 2, "most lookups must find something"
    return len(want)


def check_cost(binary, tmp):
    results = {}
    for count in SIZES:
        tags = Path(tmp) / "work" / f"big-{count}"
        with tags.open("w", encoding="ascii") as out:
            out.write(HEADER.format(1))
            out.writelines(f"tag{n:07d}\tf{n % 50}.c\t/^int tag{n:07d}(/;\"\tf\n" for n in range(count))
        for editor in (binary, oracle_path()):
            for what, work, memory, found in run(editor, tmp, COST, TAGS=str(tags), COUNT=str(count)):
                results.setdefault(what, {}).setdefault(str(editor), []).append((work, memory / 1024, found))
        tags.unlink()
    failed = False
    for what, by_editor in results.items():
        got, want = by_editor[str(binary)], by_editor[str(oracle_path())]
        assert [row[2] for row in got] == [row[2] for row in want], f"{what}: {got} {want}"
        assert all(row[2] >= 20 for row in got), f"{what}: tags not found: {got}"
        growth, memory = got[-1][0] / max(got[0][0], 0.001), max(row[1] for row in got)
        bad = memory > 6 or available() and growth > 2
        failed |= bad
        print(
            f"  {'FAIL' if bad else 'ok'} {what}, {SIZES} tags: " + ", ".join(f"{row[0]:.2f}" for row in got) + "M instructions (nvim "
            + ", ".join(f"{row[0]:.2f}" for row in want) + f"), peak memory +{memory:.1f} MB (nvim +{max(row[1] for row in want):.1f})"
        )
    assert not failed, "a lookup in a sorted tags file costs more in a larger file"


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    with TemporaryDirectory(prefix="tag-file-search-") as tmp:
        (Path(tmp) / "work").mkdir()
        lookups = check_parity(binary, tmp)
        check_cost(binary, tmp)
    print(f"PASS: tag_file_search_parity ({lookups} lookups)")


if __name__ == "__main__":
    main()
