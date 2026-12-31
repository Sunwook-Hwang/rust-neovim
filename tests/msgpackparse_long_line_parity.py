#!/usr/bin/env python3
"""msgpackparse() of a List gives what nvim gives, and its time grows with the length of a line only once.

The List is read in parts of 4096 bytes. rvim measured the whole line again for each part: a String of
64 MB took 47 s, in nvim 0.5 s.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
let s:out = []
func s:Add(name, list)
  try
    let r = string(msgpackparse(a:list))
  catch
    let r = v:exception
  endtry
  call add(s:out, a:name .. ' ' .. len(r) .. ' ' .. sha256(r) .. ' ' .. r[:80])
endfunc
for s:n in [0, 1, 31, 32, 255, 256, 4080] + range(4085, 4102) + range(8180, 8200) + [65535, 65536, 200000]
  for s:text in [repeat('a', s:n), repeat("ab\n", s:n / 3), repeat("\n", s:n)]
    let s:dump = msgpackdump([1, s:text, {'k': [s:text, v:null]}, 1.5])
    call s:Add('text ' .. s:n, s:dump)
    call s:Add('short ' .. s:n, s:dump[:-2] + [s:dump[-1][:-3]])
    call s:Add('more ' .. s:n, s:dump + ['', 'x'])
    call s:Add('number ' .. s:n, s:dump + [5])
    call s:Add('list ' .. s:n, [s:dump[0], []] + s:dump[1:])
    call s:Add('null ' .. s:n, s:dump + [v:_null_string, v:_null_string])
    call s:Add('twice ' .. s:n, s:dump + s:dump)
  endfor
endfor
for s:list in [[], [''], [v:_null_string], ['', ''], [1], ["\xc1"], ["\xd9"], ["\xd9\x05abc"], [v:_null_string, 'a'], repeat(['a'], 3000), repeat([''], 9000)]
  call s:Add('other', s:list)
endfor
call writefile(s:out, 'out')
let s:dump = msgpackdump([repeat('a', 67108864)])
let s:start = reltime()
call msgpackparse(s:dump)
call writefile([string(reltimefloat(reltime(s:start)))], 'time')
qa!
"""


def run(binary: str) -> tuple[list[str], float]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.vim").write_text(SCRIPT)
        subprocess.run(
            [binary, "--clean", "-i", "NONE", "-n", "--headless", "-S", "t.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=200,
        )  # fmt: skip
        return (home / "out").read_text(errors="replace").splitlines(), float((home / "time").read_text())


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    (ours, our_time), (theirs, their_time) = run(rvim), run(str(oracle_path()))
    assert len(ours) == len(theirs) > 900, (len(ours), len(theirs))
    failures = [(o, t) for o, t in zip(ours, theirs) if o != t]
    if our_time > 4 * their_time + 4:
        failures.append((f"64 MB: {our_time:.1f} s", f"{their_time:.1f} s"))
    for got, want in failures[:10]:
        print(f"FAIL\n  rvim {got}\n  nvim {want}")
    print(f"msgpackparse() of a List: {len(theirs)} lists, {len(failures)} differ, 64 MB: {our_time:.2f} s, nvim {their_time:.2f} s")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
