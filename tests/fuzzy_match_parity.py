#!/usr/bin/env python3
"""Fuzzy matching gives what Neovim 0.12.6 gives, everywhere it is used.

matchfuzzy() and matchfuzzypos() run over ASCII, Hangul, composing characters, bytes that are no UTF-8
and very long texts, with every option and with arguments they refuse. 'text_cb' adds to the list, ends
in an error or gives no text. The same texts go through 'wildoptions' and 'completeopt' with "fuzzy",
CTRL-X CTRL-L, :vimgrep with the "f" flag, and a callback of each kind that an option or a timer keeps.
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parent.parent
from _editor_env import editor_env, oracle_path  # noqa: E402

PROBE = r"""
let g:out = []
func Text(d)
  return get(a:d, 't', 'foo')
endfunc
func Try(name, code)
  let v:errmsg = ''
  try
    let l:r = eval(a:code)
  catch
    let l:r = v:exception
  endtry
  call add(g:out, [a:name, string(l:r), v:errmsg])
endfunc
func Lines()
  return ['foobar foo_long 한글 한국어', '한글 입력기 foo', 'Foo bar baz', "bad \xff foo bytes", g:e .. 'clair écran', repeat('long foo ', 120), '', 'x']
endfunc
func Keys(keys)
  enew!
  call setline(1, Lines())
  call cursor(line('$'), 1)
  call feedkeys(a:keys, 'xt')
  let l:r = [getline('.'), line('$'), get(g:, 'seen', [])]
  let g:seen = []
  return l:r
endfunc
let g:e = "e\u0301"
let g:texts = ['foobar', 'foo bar', 'FooBar', 'fob', 'f_o_o', 'barfoo', '', ' ', 'foo', 'Foo', 'xfoo/bar.txt',
      \ '한글 입력기', '한국어', '글한', 'ㅎㅏㄴ', '한글', 'éclair', g:e .. 'clair', 'e' .. repeat("\u0301", 7) .. 'x',
      \ "\u0301foo", "foo\xffbar", "\xed\x95", "\xffoo", "f\xe3\x81o", "a\tb foo", "foo\nbar", 'ÀÉ', 'İstanbul',
      \ '👨‍👩‍👧 foo', '٠١ سلام', repeat('x', 1023) .. 'foo', repeat('x', 1024) .. 'foo', repeat('한', 1030),
      \ repeat('ab', 9000), 7, 1.5, v:true, v:null, [], ['foo'], {}, {'k': 'foo'}, function('len')]
let g:pats = ['foo', 'f b', 'fb', 'FOO', 'bar foo', '', ' ', '  foo ', '한', '한 글', '글', 'ㅎ', 'é', 'e', g:e, "\u0301",
      \ "\xff", "\xed\x95", "o\xff", 'x', 'ab', repeat('ab', 600), repeat('한', 1025), 'İ', 'i', '👨', '👩', 'س', "a\tb", 'zzz']
"--- all texts
for g:p in g:pats
  for g:o in [{}, {'matchseq': 1}, {'limit': 2}, {'limit': 0, 'matchseq': 0}, {'limit': -1}]
    call Try('mf', 'matchfuzzy(g:texts, g:p, g:o)')
    call Try('pos', 'matchfuzzypos(g:texts, g:p, g:o)')
  endfor
  call Try('two', 'matchfuzzy(g:texts, g:p)')
endfor
"--- dictionaries
let g:dicts = map(copy(g:texts), '{"t": v:val, "id": v:key}') + [{'id': 'none'}, 'foo', v:null, {}]
for g:p in ['foo', '한', '7', 'e', '1', '', "\xff"]
  for g:o in ['{"key": "t"}', '{"key": "t", "limit": 3, "matchseq": 1}', '{"key": "id"}', '{"key": "none"}',
        \ '{"text_cb": "Text"}', '{"text_cb": {d -> get(d, "t", "")}}', '{"text_cb": function("Text"), "limit": 1}',
        \ '{"text_cb": function("get", [{"x": "foo"}, "x"])}', '{"key": "t", "text_cb": {d -> "foo"}}']
    call Try('dict ' .. g:o, 'matchfuzzy(g:dicts, g:p, ' .. g:o .. ')')
    call Try('dictpos ' .. g:o, 'matchfuzzypos(g:dicts, g:p, ' .. g:o .. ')')
  endfor
endfor
" Arguments that are refused.
for g:c in ['"x", "a"', '{}, "a"', 'v:null, "a"', 'v:_null_list, "a"', '[], "a"', '["a"], v:_null_string', '["a"], 1',
      \ '["a"], []', '["a"], {}', '["a"], v:null', '["a"], 1.5', '["a"], function("len")', '["a"], "a", 1', '["a"], "a", []', '["a"], "a", v:_null_dict',
      \ '["a"], "a", {"key": 1}', '["a"], "a", {"key": ""}', '["a"], "a", {"key": []}', '["a"], "a", {"key": {}}',
      \ '["a"], "a", {"key": v:_null_string}', '["a"], "a", {"key": function("len")}', '["a"], "a", {"text_cb": 1}',
      \ '["a"], "a", {"text_cb": ""}', '["a"], "a", {"text_cb": []}', '[{}], "a", {"text_cb": "NoSuch"}', '[{}], "a", {"text_cb": v:null}',
      \ '["a"], "a", {"limit": "1"}', '["a"], "a", {"limit": 1.5}', '["a"], "a", {"limit": []}', '["a"], "a", {"text_cb": "Text", "limit": "x"}',
      \ '["a"], "a", {"matchseq": []}', '["a"]', '["a"], "a", {}, 1']
  call Try('mf ' .. g:c, 'matchfuzzy(' .. g:c .. ')')
  call Try('pos ' .. g:c, 'matchfuzzypos(' .. g:c .. ')')
endfor
"--- callbacks
" The callback adds to the list, fails, or gives no String. (nvim crashes when it takes an item out:
" list_walk_parity.py has that.)
func Grow(d)
  if len(g:l) < 9 | call add(g:l, {'t': 'new foo ' .. len(g:l)}) | endif
  return a:d.t
endfunc
func Edit(d)
  let a:d.t ..= '!'
  return a:d.t
endfunc
func Fail(d)
  if a:d.t =~ 'b' | throw 'no ' .. a:d.t | endif
  return a:d.t
endfunc
func Nest(d)
  return get(matchfuzzy([a:d.t, 'foo'], 'f'), 0, '')
endfunc
for g:f in (empty($WITHOUT_GROW) ? ['Grow'] : []) + ['Edit', 'Fail', 'Nest', '{d -> 1}', '{d -> []}', '{d -> d}', '{-> "foo"}', '{d -> NoSuch(d)}', '{d -> v:_null_string}']
  let g:l = map(['foo', 'foobar', 'fob', 'xfoo', 'f o o'], '{"t": v:val}')
  let g:cb = g:f[0] ==# '{' ? eval(g:f) : g:f
  call Try('cb ' .. g:f, 'matchfuzzypos(g:l, "fo", {"text_cb": g:cb})')
  call Try('cb left ' .. g:f, 'g:l')
endfor
" A dictionary function, a partial and v:lua as callback.
let g:self = {'k': 't'}
func g:self.get(d) dict
  return get(a:d, self.k, '')
endfunc
lua function Lt(d) return d.t end
lua function Lnone() end
let g:l = map(['foo', 'foobar', 'fob'], '{"t": v:val}')
for g:f in ['g:self.get', 'function(g:self.get, g:self)', 'function("v:lua.Lt")', '"v:lua.Lt"', '"v:lua.Lnone"', '"v:lua."', '"v:lua.no.such"', '"len"', '"toupper"']
  call Try('kind ' .. g:f, 'matchfuzzy(g:l, "fo", {"text_cb": ' .. g:f .. '})')
endfor

"--- editor
" The command line, the words and lines of Insert mode, and :vimgrep.
set wildoptions=fuzzy
for g:p in ['foldop', 'fdo', 'colo', '한', "\xff", '', 'cmpopt']
  for g:k in ['command', 'option', 'function', 'color', 'event', 'buffer', 'highlight']
    call Try(g:k, 'getcompletion(g:p, g:k)[:20]')
  endfor
endfor
func Seen()
  let l:i = complete_info(['items', 'selected'])
  call add(g:seen, [map(l:i.items, 'v:val.word[:40]'), l:i.selected])
  return ''
endfunc
let g:seen = []
for g:co in ['menuone,fuzzy', 'menuone,noinsert,fuzzy', 'menuone,noselect,fuzzy,nosort', 'menuone,longest,fuzzy']
  let &completeopt = g:co
  for g:p in ['fb', 'foo', '한', 'e', '']
    for g:k in ["\<C-N>", "\<C-P>", "\<C-X>\<C-L>", "\<C-X>\<C-N>"]
      call Try(join([g:co, g:p, keytrans(g:k)]), 'Keys("S" .. g:p .. g:k .. "\<C-R>=Seen()\<CR>\<C-N>\<C-R>=Seen()\<CR>o\<C-R>=Seen()\<CR>\<Esc>")')
    endfor
  endfor
endfor
set completeopt&
call writefile(Lines() + ['foo foo foo', 'fxoxo foo'], 'grep.txt')
for g:p in ['foo', 'f b', '한', '글', "\xff", 'zzz', 'e', repeat('long foo ', 100)]
  for g:fl in ['f', 'gf', 'gfj']
    let v:errmsg = ''
    call setqflist([])
    try
      exe 'vimgrep /' .. g:p .. '/' .. g:fl .. ' grep.txt'
    catch
    endtry
    call add(g:out, ['vimgrep ' .. g:p[:20] .. g:fl, string(map(getqflist(), '[v:val.lnum, v:val.col, v:val.end_col, v:val.text[:30]]')), v:errmsg])
  endfor
endfor

"--- kept
" The callbacks that options, timers and dictionaries keep: one that replaces itself while it runs.
let g:log = []
func Op(type)
  call add(g:log, ['op', a:type])
  set operatorfunc=Op2
endfunc
func Op2(type)
  call add(g:log, ['op2', a:type])
  set operatorfunc=
endfunc
func Tick(id)
  call add(g:log, ['tick'])
  call timer_stop(a:id)
endfunc
func Watch(d, k, v)
  call add(g:log, ['watch', a:k, a:v])
  silent! call dictwatcherdel(g:d, '*', 'Watch')
endfunc
func Tags(p, f, i)
  call add(g:log, ['tags', a:p, a:f])
  set tagfunc=
  return [{'name': a:p, 'filename': 'grep.txt', 'cmd': '1'}]
endfunc
func Find(p, c)
  call add(g:log, ['find', a:p, a:c])
  set findfunc=
  return ['grep.txt']
endfunc
func Omni(s, b)
  call add(g:log, ['omni', a:s, a:b])
  set omnifunc=
  return a:s ? 0 : ['omniword']
endfunc
func Qf(i)
  call add(g:log, ['qf', a:i.start_idx, a:i.end_idx])
  set quickfixtextfunc=
  return map(getqflist(), '"line " .. v:key')
endfunc
func Deep(id)
  let g:depth += 1
  call matchfuzzy([{}], 'a', {'text_cb': 'Deep'})
endfunc
call writefile(['foo'], 'grep.txt')
lua function Lnone() end
set operatorfunc=Op
call Try('opfunc', 'Keys("g@lg@lg@l")')
for g:f in ['len', '{t -> add(g:log, t)}', "function('add', [g:log])", 'v:lua.Lnone', 'NoSuch', 'function("NoSuch")', '{x -> ']
  let v:errmsg = ''
  silent! let &operatorfunc = g:f
  let g:set = v:errmsg
  call Try('opfunc ' .. g:f, '[g:set, Keys("g@l")]')
endfor
let g:d = {}
call dictwatcheradd(g:d, '*', 'Watch')
let g:d.a = 1
let g:d.a = 2
call timer_start(1, 'Tick', {'repeat': 3})
sleep 30m
set tagfunc=Tags
call Try('tagfunc', 'taglist("foo")')
call Try('tagfunc gone', 'taglist("foo")')
set findfunc=Find
call Try('findfunc', '[execute("find gr"), expand("%:t")]')
set omnifunc=Omni
call Try('omnifunc', 'Keys("Sab\<C-X>\<C-O>\<Esc>")')
call setqflist([{'text': 'a'}, {'text': 'b'}])
set quickfixtextfunc=Qf
copen
call add(g:out, ['qftf', string(getline(1, '$')), ''])
cclose
let g:depth = 0
call Try('deep', 'Deep(0)')
call add(g:out, ['log', string(g:log), string(g:depth)])
"""
END = r"""
call writefile(map(g:out, 'json_encode(map(v:val, "strtrans(v:val)"))'), $PARITY_OUT)
qa!
"""


# What nvim answers on macOS.
GROWN = [
    ["cb Grow", "[[{'t': 'foo'}, {'t': 'fob'}, {'t': 'foobar'}, {'t': 'new foo 5'}, {'t': 'new foo 6'}, {'t': 'new foo 7'}, "
     "{'t': 'new foo 8'}, {'t': 'f o o'}, {'t': 'xfoo'}], [[0, 1], [0, 1], [0, 1], [4, 5], [4, 5], [4, 5], [4, 5], [0, 2], "
     "[1, 2]], [1895, 1895, 1880, 1765, 1765, 1765, 1765, 1680, 990]]", ""],
    ["cb left Grow", "[{'t': 'foo'}, {'t': 'foobar'}, {'t': 'fob'}, {'t': 'xfoo'}, {'t': 'f o o'}, {'t': 'new foo 5'}, "
     "{'t': 'new foo 6'}, {'t': 'new foo 7'}, {'t': 'new foo 8'}]", ""],
]  # fmt: skip


def run(binary: Path, cwd: Path, script: str, **extra: str) -> list:
    cwd.mkdir()
    probe = cwd / "probe.vim"
    probe.write_text(script, encoding="utf-8")
    out = cwd / "out.json"
    command = [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)]
    with subprocess.Popen(
        command, env=editor_env(binary, cwd, PARITY_OUT=str(out), **extra), cwd=cwd, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    ) as editor:
        try:
            editor.wait(timeout=240)
        except subprocess.TimeoutExpired:
            editor.kill()
            editor.wait()
    if not out.exists():
        return [["no output", editor.returncode, ""]]
    return [json.loads(line) for line in out.read_text(encoding="utf-8").splitlines()]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    start, *parts = PROBE.split('"--- ')
    answers = failures = 0
    for part in parts:
        name = part.split("\n", 1)[0]
        script = f'{start}"{part}{END}'
        with TemporaryDirectory(prefix="fuzzy-match-") as directory:
            got = run(binary, Path(directory) / "rvim", script)
            want = run(Path(oracle_path()), Path(directory) / "nvim", script, WITHOUT_GROW="1")
            if name == "callbacks":
                print("fuzzy_match_parity: 2 answers of rvim are compared with recorded ones of nvim on macOS: a callback makes "
                      "the list longer, which moves the items that nvim still reads, and it can end there")
                at = next(row for row, answer in enumerate(got) if answer[0] == "cb Grow")
                want[at:at] = GROWN
        bad = [(a, b) for a, b in zip(got, want) if a != b]
        for a, b in bad[:8]:
            print(f"{a[0]}\n  rvim {str(a[1:])[:400]}\n  nvim {str(b[1:])[:400]}")
        if len(got) != len(want) or bad or len(want) < 10:
            print(f"FAIL {name}: {len(bad)} answers differ, {len(got)} of {len(want)} answers")
            failures += 1
        answers += len(want)
    print(f"{'FAIL' if failures else 'PASS'} fuzzy_match_parity: {answers} answers")
    return int(failures > 0)


if __name__ == "__main__":
    raise SystemExit(main())
