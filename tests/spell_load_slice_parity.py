#!/usr/bin/env python3
"""RS-074: spell (.spl) and suggestion (.sug) files are read once and parsed from a byte slice.

1. Code check: spell/file_read.rs and spell/sugload.rs make no per-byte libc
   `getc` calls and keep no `ungetc`; the word-tree reader `node` walks the
   tree with an explicit stack instead of calling itself.
2. Parity with nvim on the same files:
   - runtime/spell/en.utf-8.spl with spelllang=en and en_us: spellbadword() and
     spellsuggest() over good, bad, rare, local and capitalization words, and
     the positions `]s` visits in a buffer.
   - Two small dictionaries built by nvim's :mkspell (one with SAL, one with
     SOFO) that fill the prefix tree, compound rules, REP, MAP, common words
     and a .sug file: the same checks plus 'spellsuggest' best and double.
   - Truncated and damaged copies of the .spl and .sug: the error messages
     and the spell results after the failed load.

Usage: spell_load_slice_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean, NVIM_APPNAME=nvim through lua_env)
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _mode_harness import lua_env  # noqa: E402
from _editor_env import editor_env, oracle_path

AFF = """SET utf-8
NAME rs074 test dictionary
VERSION 1
MIDWORD '-
KEP =
RAR ?
BAD !
COMMON the hello world
REP 3
REP f ph
REP ph f
REP ie ei
MAP 2
MAP aàáâ
MAP eèéê
COMPOUNDFLAG c
COMPOUNDMIN 2
PFX I N 1
PFX I 0 in .
PFX P Y 2
PFX P 0 re [^r]
PFX P 0 un .
SFX S Y 2
SFX S 0 s [^s]
SFX S 0 es s
"""

SAL = """SAL followup 1
SAL collapse_result 1
SAL remove_accents 1
SAL PH F
SAL CK K
SAL C(EIY) S
SAL C K
SAL Q K
SAL X KS
SAL A ""
SAL E ""
SAL I ""
SAL O ""
SAL U ""
SAL Y ""
"""

SOFO = """SOFOFROM abcdefghijklmnopqrstuvwxyzàáâèéê
SOFOTO   ebctefghejklnnepkrstevvkeseeeeee
"""

DIC = """22
hello
world/S
build/PS
active/IS
foot/c
ball/c
Paris
London
Kept/=
rare/?
bad/!
foo-bar
the
phone/S
receive
believe
cat/S
dog/S
house/S
tree/S
word/S
spell/S
"""

WORDS = ["hello", "Hello", "HELLO", "hELLO", "helo", "wrold", "worlds", "rebuild", "unbuild",
         "rrebuild", "inactive", "active", "football", "ballfoot", "foot", "paris", "Paris",
         "kept", "Kept", "rare", "bad", "foo-bar", "fone", "recieve", "beleive", "cats", "dogs",
         "houses", "tres", "wurd", "spels", "teh", "quick", "brown", "fox", "colour", "color",
         "english", "English", "ENGLISH", "accomodate", "definately", "seperate", "the", "a",
         "isn't", "dont", "naïve", "café", "x"]

TEXT = ["helo wrold the quick brown fox", "teh english colour of seperate rare bad words",
        "Paris paris HELLO hELLO accomodate", "foot football ballfoot rebuild rrebuild"]

PROBE = r"""
let s:res = {}
let s:words = json_decode($RS074_WORDS)
let s:text = json_decode($RS074_TEXT)
execute 'set rtp^=' . fnameescape($RS074_DIR)
set nowrapscan
function! s:errors()
  return filter(split(execute('messages'), "\n"), 'v:val =~# "^E\\d\\+:"')
endfunction
function! s:load(lang)
  messages clear
  let v:errmsg = ''
  execute 'setlocal spell spelllang=' . a:lang
  return [s:errors(), &l:spelllang, v:errmsg]
endfunction
function! s:check(key, lang, sug)
  let s:res['load ' . a:key] = s:load(a:lang)
  let s:res['bad ' . a:key] = map(copy(s:words), 'spellbadword(v:val)')
  if a:sug
    messages clear
    for l:sps in ['best', 'double', 'fast']
      let &spellsuggest = l:sps
      let s:res['sug ' . l:sps . ' ' . a:key] = map(filter(copy(s:words), 'spellbadword(v:val)[0] !=# ""'),
            \ '[v:val, spellsuggest(v:val, 6)]')
    endfor
    set spellsuggest&
    let s:res['sug errors ' . a:key] = s:errors()
  endif
  enew!
  call setline(1, s:text)
  call cursor(1, 1)
  let l:seen = [getpos('.')[1:2]]
  for l:i in range(40)
    let l:before = getpos('.')
    silent! normal! ]s
    if getpos('.') == l:before
      break
    endif
    call add(l:seen, getpos('.')[1:2])
  endfor
  let s:res[']s ' . a:key] = l:seen
endfunction
call s:check('en', 'en', 1)
call s:check('en_us', 'en_us', 0)
call s:check('sal', 'tsal', 1)
call s:check('sofo', 'tsofo', 1)
for s:c in split($RS074_CASES, ',')
  call s:check(s:c, s:c, s:c =~# '^s')
endfor
call writefile([json_encode(s:res)], $RS074_OUT)
qa!
"""


def _spell_source(name):
    moved = ROOT / "crates" / "text" / "src" / f"spell_{name}"
    if moved.is_file():
        return moved
    return ROOT / "crates" / "core" / "src" / "spell" / name


def code_problems():
    problems = []
    for name in ("file_read.rs", "sugload.rs"):
        text = _spell_source(name).read_text(encoding="utf-8")
        if re.search(r"(?<![.\w])getc\(", text):
            problems.append(f"{name} still reads with libc getc one byte at a time")
        if re.search(r"(?<![.\w])ungetc\(", text):
            problems.append(f"{name} still pushes bytes back with ungetc")
    text = _spell_source("file_read.rs").read_text(encoding="utf-8")
    body = re.search(r"\n(?:unsafe )?fn node\(.*?\n\}\n", text, re.S)
    if not body:
        problems.append("node not found in spell/file_read.rs")
    elif re.search(r"(?<![.\w])node\(", body.group(0).split("{", 1)[1]):
        problems.append("node reads the word tree by calling itself, not with an explicit stack")
    return problems


def build_dicts(nvim, tmp):
    """Build the test dictionaries with nvim's :mkspell, so both editors read the same bytes."""
    src = Path(tmp) / "src"
    spell = Path(tmp) / "rtp" / "spell"
    src.mkdir()
    spell.mkdir(parents=True)
    for lang, extra in (("tsal", SAL), ("tsofo", SOFO)):
        (src / f"{lang}.aff").write_text(AFF + extra, encoding="utf-8")
        (src / f"{lang}.dic").write_text(DIC, encoding="utf-8")
        out = spell / f"{lang}.utf-8.spl"
        env = editor_env(nvim)
        subprocess.run([nvim, "--clean", "--headless", "-i", "NONE", "-n", "-c",
                        f"silent mkspell! {out} {src / lang}", "-c", "qa!"],
                       env=env, capture_output=True, timeout=120, check=True, stdin=subprocess.DEVNULL)
        if not out.exists() or not out.with_suffix(".sug").exists():
            raise SystemExit(f"FAIL: nvim :mkspell did not write {out} and its .sug")
    return spell


def damaged_cases(spell):
    """Write truncated and damaged copies; names starting with 's' carry a bad .sug."""
    spl = (spell / "tsal.utf-8.spl").read_bytes()
    sug = (spell / "tsal.utf-8.sug").read_bytes()
    cases = []
    cuts = sorted({0, 5, 8, 9, 12, len(spl) // 4, len(spl) // 2, len(spl) * 3 // 4, len(spl) - 3,
                   len(spl) - 1})
    for i, cut in enumerate(cuts):
        (spell / f"ct{i}.utf-8.spl").write_bytes(spl[:cut])
        cases.append(f"ct{i}")
    damaged = {
        "cmagic": b"VIMspelX" + spl[8:],
        "cold": spl[:8] + bytes([49]) + spl[9:],
        "cnew": spl[:8] + bytes([51]) + spl[9:],
        "csection": spl[:9] + bytes([200, 1, 0, 0, 0, 0]) + spl[9:],
        "cskip": spl[:9] + bytes([200, 0, 0, 0, 0, 3, 1, 2, 3]) + spl[9:],
        "ctree": spl[:-40] + bytes([0, 0, 0, 0xFF]) + spl[-36:],
        "ctail": spl + b"\x00\x01",
    }
    for name, data in damaged.items():
        (spell / f"{name}.utf-8.spl").write_bytes(data)
        cases.append(name)
    sug_cases = {
        "sgood": sug,
        "smagic": b"VIMsuX" + sug[6:],
        "sold": sug[:6] + bytes([0]) + sug[7:],
        "snew": sug[:6] + bytes([2]) + sug[7:],
        "stime": sug[:7] + bytes([sug[7] ^ 1]) + sug[8:],
        "scut1": sug[:20],
        "scut2": sug[:len(sug) // 2],
        "scut3": sug[:-1],
        "sempty": b"",
    }
    for name, data in sug_cases.items():
        (spell / f"{name}.utf-8.spl").write_bytes(spl)
        (spell / f"{name}.utf-8.sug").write_bytes(data)
        cases.append(name)
    return cases


def probe(binary, tmp, label, vimruntime, cases):
    out = Path(tmp) / f"{label}.json"
    script = Path(tmp) / "probe.vim"
    script.write_text(PROBE, encoding="utf-8")
    env = lua_env()
    env.update(RS074_OUT=str(out), RS074_DIR=str(Path(tmp) / "rtp"), RS074_CASES=",".join(cases),
               RS074_WORDS=json.dumps(WORDS), RS074_TEXT=json.dumps(TEXT))
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    else:
        env.pop("VIMRUNTIME", None)
    proc = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
                          env=env, capture_output=True, text=True, timeout=180, stdin=subprocess.DEVNULL)
    if not out.exists():
        raise SystemExit(f"FAIL: {label} wrote no result (exit {proc.returncode})\n{proc.stdout}{proc.stderr}")
    return proc.returncode, json.loads(out.read_text(encoding="utf-8"))


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
    nvim = oracle_path()
    if not nvim:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    failed = False
    for problem in code_problems():
        print(f"RS-074 code: {problem}", file=sys.stderr)
        failed = True
    runtime = os.environ.get("VIMRUNTIME") or str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs074-") as tmp:
        cases = damaged_cases(build_dicts(nvim, tmp))
        rc, got = probe(rvi, tmp, "rvi", runtime, cases)
        _, ref = probe(nvim, tmp, "nvim", None, cases)
    if rc != 0:
        print(f"RS-074: rvi exited {rc}", file=sys.stderr)
        failed = True
    checks = {
        "bad en": lambda v: v and v[0] == ["", ""] and ["helo", "bad"] in v,
        "load en": lambda v: v and v[1] == "en",
        "load sal": lambda v: v and v[1] == "tsal" and "E" not in v[0],
        "sug best sal": lambda v: bool(v) and any(s for _, s in v),
        "load ct0": lambda v: v and v[0] == ["E757: This does not look like a spell file"],
        "load ct3": lambda v: v and v[0] == ["E758: Truncated spell file"],
        "load csection": lambda v: v and v[0] == ["E770: Unsupported section in spell file"],
        "sug errors smagic": lambda v: v and v[0].startswith("E778:"),
        "sug errors scut2": lambda v: v and v[0].startswith("E782:"),
    }
    for key, ok in checks.items():
        if not ok(ref.get(key)):
            print(f"RS-074: nvim {key} = {ref.get(key)!r}; probe broken", file=sys.stderr)
            failed = True
    for key in sorted(set(ref) | set(got)):
        if got.get(key) != ref.get(key):
            a, b = repr(got.get(key)), repr(ref.get(key))
            print(f"RS-074 MISMATCH {key}:\n  rvi  {a[:400]}\n  nvim {b[:400]}", file=sys.stderr)
            failed = True
    if failed:
        print("FAIL: spell_load_slice_parity")
        return 1
    print(f"PASS: spell_load_slice_parity ({len(ref)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
