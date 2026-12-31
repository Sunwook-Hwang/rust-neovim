#!/usr/bin/env python3
"""Insert-mode completion and search() loops visit every match of a buffer (#188).

1. Parity: over the completion modes, 'complete' sources, 'completeopt' values and case options, the
   match list with its order, the selection, the menu state and the inserted text equal nvim 0.12.6's,
   in buffers long enough for block scans, with matches near, far and across scan windows. search()
   loops over the same buffers find the same positions.
2. Scaling: from 5000 to 20000 lines the retired instructions grow at most 5x (macOS counts them).
usage: ins_compl_scan_matrix_parity.py <editor>
"""
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

PRELUDE = r'''
set noswapfile undolevels=100 nomore hidden completeopt=menu
let g:out = {}
let g:rec = []
func Rec() abort
  let l:i = complete_info(['mode', 'pum_visible', 'items', 'selected'])
  let l:w = map(copy(l:i.items), {_, v -> join([v.word, v.abbr, v.menu, v.kind, v.info], '|')})
  call add(g:rec, [l:i.mode, l:i.pum_visible, l:i.selected, len(l:w), sha256(join(l:w, "\n")), l:w[:3], l:w[-3:], getline('.'), col('.')])
endfunc
ino <F5> <Cmd>call Rec()<CR>
func Compl(name, setup, keys) abort
  let g:rec = []
  let v:errmsg = ''
  try
    exe a:setup
    call feedkeys(a:keys, 'x')
  catch
    call add(g:rec, v:exception)
  endtry
  let g:out[a:name] = [g:rec, getline('.'), v:errmsg]
  silent! u
  set cpt& cot=menu ic& scs& inf& dict& tsr& nospell ws&
endfunc
func Loop(name, pat, flags, stop) abort
  call cursor(a:flags =~# 'b' ? line('$') : 1, 1)
  let l:hits = []
  while len(l:hits) < 4000
    let l:p = searchpos(a:pat, a:flags, a:stop)
    if l:p[0] == 0 || (len(l:hits) && l:p == l:hits[0]) | break | endif
    call add(l:hits, l:p)
  endwhile
  let g:out[a:name] = [len(l:hits), sha256(string(l:hits)), l:hits[:4], l:hits[-4:]]
endfunc
func User(findstart, base) abort
  return a:findstart ? 0 : map(range(300), "'alpha' . v:val % 250")
endfunc
set completefunc=User omnifunc=User
let &include = '^\s*#\s*include'
let &define = '^\s*#\s*define'
'''
# One word per line; unique words; matches at distances around the scan windows.
BUFFERS = {
    'same': "'alpha beta(' . i . ') gamma, delta a.b \"epsilon\" zeta' . (i % 97)",
    'unique': "'alpha' . (i / 3) . ' beta(' . i . ') Alpine' . (i / 9)",
    'sparse': "index([0,7,8,9,10,70,73,74,330,331,1500,1501,1599], i) >= 0 ? 'alpha' . i . ' ALPha' : 'nothing ' . (i % 7)",
    'mixed': "i % 211 == 5 ? 'alphé' . i . ' älpha ALPS' : i % 499 == 3 ? 'x alp-hat' : ''",
}
KEYS = {
    'n': r'\<C-n>\<F5>\<C-n>\<F5>\<C-n>\<F5>\<C-p>\<F5>', 'p': r'\<C-p>\<F5>\<C-p>\<F5>\<C-p>\<F5>\<C-n>\<F5>',
    'typed': r'\<C-n>\<F5>h\<F5>a\<F5>1\<F5>\<BS>\<F5>\<C-e>\<F5>',
}
LEADERS = {'alp': 'alp', 'ALP': 'ALP', 'empty': '', 'none': 'qqq'}


def script(files):
    lines = [PRELUDE]

    def case(name, setup, keys):
        lines.append(f'call Compl({json.dumps(name)}, {json.dumps(setup)}, "{keys}")')
    for buf, text in BUFFERS.items():
        lines.append(f'enew! | file {buf} | call setline(1, map(range(1600), {{i, _ -> {text}}})) | let &ul = &ul')
        for lead, typed in LEADERS.items():
            for k, seq in KEYS.items():
                for at in ('Go', '800Go'):
                    case(f'{buf} {lead} {k} {at}', '', f'{at}{typed}{seq}\\<Esc>')
        for opt in ('ic', 'ic scs', 'ic inf', 'ic scs inf', 'nows', 'cot=menuone,noselect', 'cot=menu,noinsert',
                    'cot=menu,fuzzy', 'cot=menu,longest', 'cot=menu,fuzzy,longest', 'cot=menu,popup', 'cot=menu,nearest', 'cot=',
                    'cpt=.', 'cpt=w', 'cpt=b', 'cpt=u', 'cpt=.^5', 'cpt=.,b,u'):
            for k in ('n', 'p', 'typed'):
                for typed in ('alp', 'ALP'):
                    case(f'{buf} set {opt} {k} {typed}', f'set {opt}', f'800Go{typed}{KEYS[k]}\\<Esc>')
        for sub in ('\\<C-n>', '\\<C-p>', '\\<C-l>', '\\<C-u>', '\\<C-o>', '\\<C-v>', 's', '\\<C-r>'):
            case(f'{buf} ctrl-x {sub[-2:]}', '', f'800Goalp\\<C-x>{sub}\\<F5>{sub}\\<F5>\\<C-n>\\<F5>\\<Esc>')
        case(f'{buf} ctrl-x adding', '', r'800Goalp\<C-n>\<C-x>\<C-n>\<F5>\<C-x>\<C-n>\<F5>\<Esc>')
        for pat in ('alpha', r'\<alp\k\+', 'alph', r'\calpha', 'é', r'alpha\d*$', '^alpha', r'\v(alpha|gamma)', 'qqq'):
            for flags in ('W', 'bW', 'w', 'bw', 'cW', 'zW', 'eW', 'nW'):
                for stop in ((0, 750) if flags in ('W', 'bW') else (0,)):
                    lines.append(f"call Loop({json.dumps(f'{buf} search {pat} {flags} {stop}')}, '{pat}', '{flags}', {stop})")
    lines.append('enew!')
    for k, seq in (('dict', r'\<C-x>\<C-k>'), ('thes', r'\<C-x>\<C-t>'), ('inc', r'\<C-x>\<C-i>'), ('def', r'\<C-x>\<C-d>'),
                   ('tag', r'\<C-x>\<C-]>'), ('file', r'\<C-x>\<C-f>')):
        case(f'files {k}', f'set dict={files}/d.txt tsr={files}/d.txt tags={files}/tags path={files} '
             '| call setline(1, "#include \\"i.h\\"")', f'Go{"" if k == "file" else "alpha1"}{seq}\\<F5>\\<C-n>\\<F5>\\<Esc>')
    for flag in (f'k{files}/d.txt', f's{files}/d.txt', 'i', 'd', 't', ']', 'f', 'o', 'F'):
        case(f'files cpt={flag[0]}', f'set cpt={flag} path={files} tags={files}/tags | call setline(1, "#include \\"i.h\\"")',
             f'Goalpha1{KEYS["n"]}\\<Esc>')
    lines.append("call writefile([json_encode(g:out)], 'out')")
    return '\n'.join(lines)


def results(binary, files):
    home = Path(tempfile.mkdtemp(prefix='compl-scan-')).resolve()
    (home / 's.vim').write_text(script(files))
    p = subprocess.run([binary, '--headless', '--clean', '-n', '-S', 's.vim', '-c', 'qa!'], cwd=home, timeout=400,
                       env=editor_env(binary, home, LANG='en_US.UTF-8'), stdin=subprocess.DEVNULL, capture_output=True, text=True)
    assert (home / 'out').exists(), (str(binary), p.stderr[-2000:])
    return json.loads((home / 'out').read_text())


def instructions(binary, lines, work):
    home = Path(tempfile.mkdtemp(prefix='compl-scale-')).resolve()
    text = BUFFERS['same']
    (home / 's.vim').write_text(f'set noswapfile undolevels=100\ncall setline(1, map(range({lines}), {{i, _ -> {text}}}))\n{work}\n')
    p = subprocess.run(['/usr/bin/time', '-l', binary, '--headless', '--clean', '-n', '-S', 's.vim', '-c', 'qa!'], cwd=home,
                       timeout=400, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, text=True)
    found = re.search(r'(\d+)\s+instructions retired', p.stderr)
    assert found, p.stderr[-500:]
    return int(found[1])


SCALING = {
    'CTRL-N': r'exe "norm! Goalp\<C-n>\<C-n>\<C-e>"', 'CTRL-P': r'exe "norm! Goalp\<C-p>\<C-p>\<C-e>"',
    'CTRL-N ignorecase': r'set ic | exe "norm! Goalp\<C-n>\<C-n>\<C-e>"',
    'CTRL-X CTRL-P': r'exe "norm! Goalp\<C-x>\<C-p>\<C-e>"', 'CTRL-X CTRL-L': r'exe "norm! Goalp\<C-x>\<C-l>\<C-e>"',
    'search()': 'while search("alpha", "W") | endwhile', 'search() back': '$ | while search("alpha", "bW") | endwhile',
}


def main():
    binary, oracle = Path(sys.argv[1]).resolve(), Path(oracle_path()).resolve()
    files = Path(tempfile.mkdtemp(prefix='compl-files-')).resolve()
    (files / 'd.txt').write_text(''.join(f'alpha{i % 700} other{i} alphabet\n' for i in range(3000)))
    (files / 'i.h').write_text(''.join(f'#define alpha1def{i} {i}\nint alpha1inc{i};\n' for i in range(1500)))
    (files / 'tags').write_text(''.join(sorted(f'alpha{i:04}\td.txt\t{i + 1}\n' for i in range(3000))))
    want, got = results(oracle, files), results(binary, files)
    assert list(want) == list(got) and len(want) > 700, (len(want), len(got))
    bad = [name for name in want if want[name] != got[name]]
    for name in bad[:12]:
        print(f'{name}\n  nvim {json.dumps(want[name])[:700]}\n  rvim {json.dumps(got[name])[:700]}')
    slow = []
    if sys.platform == 'darwin':
        for name, work in SCALING.items():
            cost = [instructions(binary, n, work) - instructions(binary, n, '') for n in (5000, 20000)]
            print(f'{name}: {cost[0] / 1e6:.0f}M -> {cost[1] / 1e6:.0f}M instructions ({cost[1] / cost[0]:.1f}x)')
            if cost[1] > 5 * cost[0]:
                slow.append(name)
    print(f'ins_compl_scan_matrix_parity: {len(want)} cases, {len(bad)} differ; more than linear: {slow}')
    sys.exit(bool(bad or slow))


if __name__ == '__main__':
    main()
