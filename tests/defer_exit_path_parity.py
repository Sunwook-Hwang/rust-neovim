#!/usr/bin/env python3
"""#641: what a function entered with an interrupt pending runs, and :defer on every exit path.

A compiled function body started with the interrupt of its caller still set ran all its lines; nvim
skips every line. Seen first with :defer (`defer Clean()` + `interrupt()`), the same in
`[interrupt(), G()]`. Every way out of a function x what the deferred functions see and run, started
from typed keys, a caught call and the command line of the editor; one process per case.
Usage: defer_exit_path_parity.py RVIM [NVIM_ORACLE]
"""
import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

PRELUDE = r"""
let g:log = []
func! Note(what)
  let g:log += [a:what]
  let g:log += [v:exception]
  return 1
endfunc
func! Clean()
  let g:log += ['clean1']
  let g:log += ['clean2']
endfunc
func! CleanTry()
  try
    call Note('cleantry')
  catch
    call Note('cleancatch')
  finally
    call Note('cleanfinally')
  endtry
endfunc
func! CleanLoop()
  for i in range(2)
    if i == 0 | continue | endif
    call Note('loop' .. i)
  endfor
  let n = 0
  while n < 2
    let n += 1
  endwhile
  call Note('n' .. n)
endfunc
func! CleanBar()
  call Note('bar1') | call Note('bar2')
endfunc
func! CleanEmpty()
endfunc
func! CleanReturn()
  return Note('cleanreturn')
endfunc
func! CleanAbort() abort
  call Note('cleanabort')
  call NoSuchFunction()
  call Note('cleanabort2')
endfunc
func! CleanError()
  call Note('cleanerror')
  call NoSuchFunction()
  call Note('cleanerror2')
endfunc
func! CleanThrow()
  call Note('cleanthrow')
  throw 'fromdefer'
endfunc
func! CleanNested()
  defer Note('nested')
  call Note('cleannested')
endfunc
func! CleanInterrupt()
  call Note('cleaninterrupt')
  call interrupt()
  call Note('cleaninterrupt2')
endfunc
let g:Lambda = {-> Note('lambda')}
"""

DEFERRED = ['Clean()', 'CleanTry()', 'CleanLoop()', 'CleanBar()', 'CleanEmpty()', 'CleanReturn()',
            'CleanAbort()', 'CleanError()', 'CleanThrow()', 'CleanNested()', 'CleanInterrupt()',
            'g:Lambda()', "add(g:log, 'builtin')", 'interrupt()', "Note('arg')"]

# Name -> (attribute of the function, its lines after the `:defer`).
EXITS = {
    'end': ('', ["call Note('body')"]),
    'return': ('', ["return Note('ret')"]),
    'error': ('', ['call NoSuchFunction()', "call Note('body')"]),
    'error abort': (' abort', ['call NoSuchFunction()', "call Note('body')"]),
    'throw': ('', ["throw 'oops'"]),
    'interrupt': ('', ['call interrupt()', "call Note('body')"]),
    'interrupt abort': (' abort', ['call interrupt()', "call Note('body')"]),
    'interrupt return': ('', ['return interrupt()']),
    'interrupt in try': ('', ['try', 'call interrupt()', 'finally', "call Note('fin')", 'endtry',
                              "call Note('body')"]),
    'interrupt caught': ('', ['try', 'call interrupt()', 'catch', "call Note('caught')", 'endtry',
                              "call Note('body')"]),
    'throw in try': ('', ['try', "throw 'oops'", 'finally', "call Note('fin')", 'endtry']),
    'return in try': ('', ['try', 'return 1', 'finally', "call Note('fin')", 'endtry']),
    'quit': ('', ['qa!', "call Note('body')"]),
}

# Functions entered with an interrupt pending, without :defer.
PLAIN = {
    'list': ["let g:x = [interrupt(), Note('second'), CleanTry()]"],
    'operand': ["let g:x = interrupt() + Note('second')"],
    'argument': ["call Note(interrupt() .. 'x')"],
    'if': ['if interrupt() + Note("if")', "call Note('then')", 'else', "call Note('else')", 'endif'],
    'while': ['while interrupt() == 0', "call Note('loop')", 'endwhile'],
    'for': ['for i in [interrupt(), 2]', "call Note('loop')", 'endfor'],
    'map': ["let g:x = map([1, 2], {_, v -> interrupt() + Note('map')})"],
    'map funcref': ["let g:x = map([1, interrupt()], {_, v -> CleanReturn()})"],
    'execute': ["let g:x = [interrupt(), execute('call Note(\"exe\")')]"],
    'sort': ["let g:x = [interrupt(), sort([2, 1], {a, b -> [Note('cmp'), a - b][1]})]"],
    'call': ["let g:x = [interrupt(), call('CleanReturn', [])]"],
    'try': ['try', "let g:x = [interrupt(), Note('second')]", 'catch', "call Note('caught')",
            'finally', "call Note('fin')", 'endtry'],
}

START = {
    'keys': "vim.api.nvim_feedkeys(':call F()\\r', 'tx', false)",
    'caught': "vim.api.nvim_feedkeys(':call Caught()\\r', 'tx', false)",
    'exec2': "R.exec = tostring(select(2, pcall(vim.api.nvim_exec2, 'call F()', {}))):gsub('^.-:%d+: ', '')",
    'call': "R.call = vim.inspect({ pcall(vim.fn.F) })",
    'expr': "vim.api.nvim_feedkeys(':let g:value = string([F(), Note(\"after\")])\\r', 'tx', false)",
}

RUN = r"""
R = {}
local function save()
  R.log = vim.g.log
  R.x = vim.inspect(vim.g.x)
  R.value = vim.g.value
  vim.fn.writefile({ vim.json.encode(R) }, 'result')
end
vim.api.nvim_create_autocmd('VimLeave', { callback = function() R.leave = true save() end })
vim.cmd('source functions.vim')
%s
pcall(vim.cmd, 'let g:z = 1')
R.messages = vim.api.nvim_exec2('messages', { output = true }).output
save()
os.exit(0)
"""


def function(name, attribute, lines):
    return '\n'.join([f'func! {name}(){attribute}', *lines, 'endfunc', ''])


def cases():
    caught = function('Caught', '', ['try', 'call F()', "call Note('noerror')", 'catch',
                                     "call Note('outer')", 'finally', "call Note('outerfin')", 'endtry',
                                     "call Note('end')"])
    for exit_name, (attribute, lines) in EXITS.items():
        for deferred in DEFERRED:
            for start in ('keys', 'caught'):
                body = ["defer Note('first')", f'defer {deferred}', *lines]
                yield f'{exit_name} | {deferred} | {start}', function('F', attribute, body) + caught, start
        for start in ('exec2', 'call', 'expr'):
            yield (f'{exit_name} | Clean | {start}',
                   function('F', attribute, ['defer Clean()', *lines]) + caught, start)
        # The deferred call belongs to the caller of the function that ends in this way.
        yield (f'{exit_name} | outer frame', function('Inner', attribute, ['defer Clean()', *lines])
               + function('F', '', ["defer Note('outer')", 'call Inner()', "call Note('back')"]) + caught,
               'keys')
        # `:defer` inside `:try`, with the way out inside it too.
        yield (f'{exit_name} | in try', function('F', attribute, ['try', 'defer CleanTry()', *lines,
                                                                 'finally', "call Note('f')", 'endtry'])
               + caught, 'keys')
    for name, lines in PLAIN.items():
        for start in START:
            yield f'plain {name} | {start}', function('F', '', [*lines, "call Note('last')"]) + caught, start
    yield ('finish in a sourced file', "call writefile(['call G()', 'finish', 'call Note(1)'], 'sub.vim')\n"
           + function('G', '', ['defer Clean()', 'finish', "call Note('body')"])
           + function('F', '', ['defer CleanTry()', 'source sub.vim', "call Note('body')"]), 'keys')


def run(editor, case):
    _, script, start = case
    with tempfile.TemporaryDirectory(prefix='defer-exit-') as directory:
        root = Path(directory)
        (root / 'functions.vim').write_text(PRELUDE + script)
        (root / 'run.lua').write_text(RUN % START[start])
        process = subprocess.run([editor, '--clean', '--headless', '-n', '-i', 'NONE', '-c', 'luafile run.lua'],
                                 cwd=root, env=editor_env(editor), stdin=subprocess.DEVNULL,
                                 capture_output=True, timeout=60)
        result = root / 'result'
        text = result.read_text().replace(root.name, 'DIR') if result.exists() else '"no result"'
        return json.loads(text), process.returncode


def main():
    subject = str(Path(sys.argv[1]).resolve())
    oracle = sys.argv[2] if len(sys.argv) > 2 else oracle_path()
    if oracle is None:
        sys.exit('no nvim to compare with')
    rows = list(cases())
    with ThreadPoolExecutor(8) as pool:
        ours = pool.map(lambda case: run(subject, case), rows)
        theirs = pool.map(lambda case: run(oracle, case), rows)
        different = [(case[0], a, b) for case, a, b in zip(rows, ours, theirs) if a != b]
    for name, a, b in different[:20]:
        print(f'DIFF {name}\n  rvim {a}\n  nvim {b}')
    print(f'defer exit paths: {len(rows)} cases, {len(different)} differ from nvim')
    assert len({json.dumps(case[1]) for case in rows}) > 200
    sys.exit(bool(different))


if __name__ == '__main__':
    main()
