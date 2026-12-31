#!/usr/bin/env python3
"""`:help`, `:helpclose`, `:helptags` and the completion of help subjects do what nvim does.

Compared after every command: the messages and errors, the windows with their options and cursor, the alternate
file, the tag stack, the buffers, the events, and the tags files that `:helptags` wrote."""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local api, fn, cmd, out = vim.api, vim.fn, vim.cmd, {}
local top = fn.getcwd()
cmd 'filetype off'
local _ = vim.inspect, vim.base64
vim.o.more, vim.o.swapfile, vim.o.columns, vim.o.lines = false, false, 120, 40
local function write(name, lines)
  fn.mkdir(fn.fnamemodify(name, ':h'), 'p')
  fn.writefile(lines, name)
end
local many = {}
for i = 1, 420 do many[i] = ('text *many-%03d* and *Many%dmore*'):format(i, i) end
write('rt/doc/help.txt', { '*help.txt* the start', '', '*start-topic* *Quick* *quick* text', ' *indented*', 'x*notatag*', '*a b* *pipe|d* *bar*',
  'the *star*', '*:star* *g?* *cpo-star* */\\\\bar* */\\\\star* *slash/tag* *back\\slash*', '*CTRL-V_x* *i_CTRL-V* *{subject}* *\'option\'* *func()* *E999*', 'example: >',
  '  *inside-example*', '*after-example*', 'example: >lua', '\t*inside-lua*', '<  *closed*', 'not example>', '  *still-tag*' })
write('rt/doc/help.frx', { '*help.txt* le debut', '*start-topic* sujet', '*seulement* francais' })
write('rt/doc/other.txt', { '*other.txt*', '*start-other* text', '*other-topic*', ('x'):rep(1015) .. ' *cut-off* *beyond*', '*long-after*', ('*%s*'):format(('t'):rep(1100)) })
write('rt/doc/sub/deep.txt', { '*deep.txt*', '*deep-topic*' })
write('rt/doc/many.txt', many)
write('rt2/doc/plugin.txt', { '*plugin.txt*  For testing', '*start-topic* again', '*plugin-topic*' })
write('dup/a.txt', { '*same* *one* *same*', '*x* *y*' })
write('dup/b.txt', { '*same* text', '*y*' })
write('langs/a.txt', { '*a* *b*' })
write('langs/a.dex', { '*a* *c*' })
write('langs/a.FRX', { '*a* *d*' })
write('langs/a.1xx', { '*bad*' })
write('empty/readme.md', { '*nothing*' })
write('notags/a.txt', { 'no tags here' })
write('crlf/a.txt', { '*crlf*\r', 'text\r', '*two* *three*\r' })
write('nul/a.txt', { '*before* \n *after*', '*next*' })
write('locked/a.txt', { '*locked*' })
write('hidden/a.txt', { '*seen*' })
write('hidden/b.txt', { '*unseen*' })
write('with space/a.txt', { '*space*' })
write('plain', { 'a file' })
write('f1', { 'one start-topic', 'two |bar| three', 'nosuchword', 'help-word "quoted"' })
fn.setfperm('locked', 'r-xr-xr-x')
fn.setfperm('hidden/b.txt', '---------')
-- Without $VIMRUNTIME: `:helptags ALL` would write there.
vim.o.runtimepath = top .. '/rt,' .. top .. '/rt2'
vim.o.helpfile = top .. '/rt/doc/help.txt'
local events = {}
api.nvim_create_autocmd({ 'WinNew', 'WinEnter', 'WinLeave', 'WinClosed', 'BufEnter', 'BufLeave', 'BufWinEnter', 'BufReadPost', 'BufDelete', 'BufWipeout', 'BufHidden', 'FileType', 'TabEnter', 'TabLeave' }, { callback = function(e)
  events[#events + 1] = e.event .. ':' .. fn.fnamemodify(e.file, ':t')
end })
local function short(text) return (tostring(text):gsub(vim.pesc(top), 'TOP'):gsub('/private', '')) end
local function windows()
  local all = {}
  for tab, page in ipairs(api.nvim_list_tabpages()) do
    for _, win in ipairs(api.nvim_tabpage_list_wins(page)) do
      local buf, w = api.nvim_win_get_buf(win), vim.wo[win]
      local b = vim.bo[buf]
      all[#all + 1] = { tab, short(api.nvim_buf_get_name(buf)), api.nvim_win_get_cursor(win), api.nvim_win_get_width(win), api.nvim_win_get_height(win),
        api.nvim_win_get_position(win), win == api.nvim_get_current_win(), b.buftype, b.filetype, b.modifiable, b.readonly, b.buflisted, b.tabstop, b.binary, b.iskeyword,
        w.list, w.number, w.foldmethod, w.spell, w.diff, w.scrollbind, w.foldenable, api.nvim_buf_line_count(buf) }
    end
  end
  local stack = {}
  for _, i in ipairs(fn.gettagstack().items) do stack[#stack + 1] = { i.tagname, i.from[2], i.from[3], i.matchnr } end
  return { all, short(fn.bufname('#')), #api.nvim_list_bufs(), stack, api.nvim_get_mode().mode, vim.v.errmsg }
end
local function reset(before)
  vim.o.helplang, vim.o.splitbelow, vim.o.helpheight, vim.o.ignorecase, vim.o.hidden = 'en', false, 20, false, true
  vim.o.helpfile = top .. '/rt/doc/help.txt'
  cmd 'silent! tabonly! | silent! only! | silent! %bwipeout!'
  cmd('edit ' .. top .. '/f1')
  cmd 'setlocal number list spell scrollbind'
  if before ~= '' then cmd(before) end
end

-- Each command runs twice: the first error becomes an exception, and with `silent!` every message is recorded.
local function run(name, before, text)
  for _, how in ipairs { 'exec', 'silent!' } do
    reset(before)
    vim.g.log, events, vim.v.errmsg = {}, {}, ''
    local ok, result = pcall(function()
      return how == 'exec' and api.nvim_exec2(text, { output = true }).output or fn.execute(text, 'silent!')
    end)
    result = short(result):gsub('^%S*t%.lua:%d+: ', ''):gsub('script %S*t%.lua', 'script'):gsub('at %S*t%.lua', 'at')
    out[#out + 1] = vim.inspect({ name, text:sub(1, 80), how, ok, result, vim.g.log, events, windows() }, { newline = ' ', indent = '' })
  end
end

-- :helptags, and what it wrote
local function tags_of(dir)
  local files = {}
  for _, f in ipairs(fn.glob(dir .. '/tags*', true, true)) do files[#files + 1] = { short(f), short(table.concat(fn.readfile(f, 'b'), '\n')) } end
  return files
end
local long = ('d/'):rep(2050)
for _, line in ipairs { 'helptags rt/doc', 'helptags rt2/doc', 'helptags dup', 'helptags dup/', 'helptags langs', 'helptags ++t langs', 'helptags ++t   langs', 'helptags ++tlangs', 'helptags ++t',
  'helptags empty', 'helptags notags', 'helptags ++t notags', 'helptags crlf', 'helptags nul', 'helptags hidden', 'helptags locked', 'helptags with\\ space', 'helptags with space',
  'helptags plain', 'helptags nosuchdir', 'helptags', 'helptags ' .. long, 'helptags l*s', 'helptags {dup,langs}', 'helptags $NOVAR/x', 'helptags dup | let g:log = [1]', 'silent! helptags nosuchdir | let g:log = [2]',
  'silent helptags dup', 'helptags ALL', 'helptags ++t ALL', 'helptags all', 'helptags ALLX', 'verbose helptags ALL', '2helptags dup', 'helptags! dup' } do
  run('helptags', '', line)
  out[#out + 1] = vim.inspect { line:sub(1, 60), tags_of 'rt/doc', tags_of 'rt2/doc', tags_of 'dup', tags_of 'langs', tags_of 'notags', tags_of 'crlf', tags_of 'nul', tags_of 'hidden', tags_of 'empty', tags_of 'locked', tags_of 'with space' }
end
for _, name in ipairs { 'locked/tags' } do write('ro/a.txt', { '*ro*' }) write('ro/tags', { 'old' }) fn.setfperm('ro/tags', 'r--r--r--') end
run('read-only tags file', '', 'helptags ro')
vim.o.runtimepath = top .. '/ro/..,' .. vim.o.runtimepath
write('doc/a.txt', { '*in-cwd*' })
fn.writefile({ 'old' }, 'doc/tags')
fn.setfperm('doc/tags', 'r--r--r--')
run('ALL skips a tags file it cannot write', '', 'helptags ALL')
fn.delete('doc', 'rf')

-- :help
local places = {
  '', 'help other-topic', 'help other-topic | wincmd p', 'help other-topic | wincmd p | vsplit | vsplit', 'help other-topic | tabnew', 'vsplit | vsplit', 'vsplit | vsplit | set splitbelow',
  'help other-topic | helpclose', 'help other-topic | hide', 'enew | setlocal buftype=nofile', 'set helplang=fr', 'set helplang=fr,de', 'set helplang=', 'set helpheight=0', 'set helpheight=9', 'set nohidden | set modified',
  'set ignorecase', 'help other-topic | edit f1', 'help bar | help quick | help Quick', 'let w = nvim_open_win(0, 0, #{relative: "editor", row: 1, col: 1, width: 20, height: 5})',
  'help other-topic | call nvim_win_set_config(0, #{relative: "editor", row: 1, col: 1, width: 40, height: 9, focusable: v:false}) | wincmd p',
  'help other-topic | call nvim_win_set_config(0, #{relative: "editor", row: 1, col: 1, width: 40, height: 9, hide: v:true}) | wincmd p',
}
local short_list = { 'help', 'help start-topic', 'help start-topic@fr', 'help nosuch', 'helpclose', 'tab help bar', 'vertical help bar', 'help! bar', 'helpclose!' }
for _, place in ipairs(places) do
  for _, line in ipairs(short_list) do
    run(place, place, line)
  end
end
for _, line in ipairs { 'help start-topic@en', 'help start-topic@EN', 'help start-topic@FR', 'help start-topic@de', 'help seulement', 'help seulement@fr', 'help seulement@en', 'help start-topic@f', 'help @fr', 'help @', 'help x@fr@en',
  'help start', 'help Start', 'help topic', 'help quick', 'help Quick', 'help QUICK', 'help star', 'help *', 'help :*', 'help g?', 'help cpo-*', 'help /\\*', 'help /\\bar', 'help slash/tag', 'help back\\slash', 'help |', 'help |bar', 'help ||bar',
  'help bar|', 'help bar||', 'help bar |', 'help bar | let g:log = [1]', 'help bar|let g:log = [2]', 'help bar\nlet g:log = [3]', 'help bar\r let g:log = [4]', 'help nosuch | let g:log = [5]', 'silent! help nosuch | let g:log = [6]',
  'help pipe|d', 'help bar  ', 'help bar\\ ', 'help bar\\  ', 'help  bar', 'help "bar', 'help bar "comment', 'help CTRL-V x', 'help ^Vx', 'help i^V', 'help i_CTRL-V', 'help {subject}', "help 'option'", 'help option', 'help func(', 'help func()', 'help E999',
  'help many', 'help many-4*', 'help deep-topic', 'help inside-example', 'help after-example', 'help inside-lua', 'help closed', 'help still-tag', 'help cut-off', 'help beyond', 'help long-after', 'help [', 'help ~', 'help ' .. ('t'):rep(1100), 'help ' .. ('z'):rep(5000),
  'help bar@', 'help é', 'help \128', 'help ttt*', 'help s*t', 'help st.rt', 'help plugin-topic', 'help plugin.txt', 'help help.txt@fr',
  'help!', 'call cursor(2, 6) | help!', 'call cursor(3, 1) | help!', 'call cursor(4, 1) | help!', '%d _ | help!', 'help! nosuch', 'help! start-topic@fr', 'help! start-topic', 'help start-topic@fr | help start-topic', 'help start-topic@fr | help! start-topic', 'help start-topic@fr | help! seulement', 'help start-topic@fr | help! quick', 'set helplang=fr | help start-topic@en | help! start-topic', 'set helplang=en | help start-topic@fr | help! start-topic', 'help start-topic@fr | help! help.txt',
  'if 0 | help bar | endif | let g:log = [7]', 'if 0 | help! | endif | let g:log = [8]', 'help bar | help quick | helpclose', 'topleft help bar', 'botright help bar', 'belowright help bar', 'aboveleft vertical help bar', '0tab help bar', 'keepalt help bar',
  'keepjumps help bar', 'silent help bar', 'verbose help bar', '5verbose help bar', '5verbose help start-topic@fr', '9verbose help! nosuch', 'noautocmd help bar', 'hide help bar', 'help bar | pop', 'help bar | tag quick', 'help start | tnext', '3help bar', 'help bar | wincmd p | help quick', 'execute "normal! \\<F1>"', 'exusage', 'viusage',
  'set helpfile=/nonexistent | help bar', 'set helpfile= | help bar', 'help bar | set helpfile=/nonexistent | help quick', 'set helpfile=/nonexistent | help! bar', 'set winfixheight | help bar', '5split | help bar', 'set winheight=30 | help bar',
  'set textwidth=0 | setlocal nomodifiable | help bar', 'autocmd BufEnter help.txt ++once throw "stop"', 'help bar', 'autocmd WinNew * ++once throw "no"', 'help bar', 'autocmd BufReadPost *.txt ++once wincmd p', 'help other-topic', 'autocmd WinEnter * ++once only', 'help other-topic',
  'sandbox help bar', 'set cmdwinheight=3 | call feedkeys("q::help bar\\<CR>", "xt")', 'try | help nosuch | catch | let g:log = [v:exception] | endtry', 'help bar | %s/a/b/', 'windo help bar' } do
  run('help', '', line)
end
vim.o.runtimepath = top .. '/nothing'
run('no tags file', '', 'help bar')
run('no tags file', '', 'help')
run('no tags file', '', 'help bar@fr')
run('no tags file', '', 'helptags ALL')
vim.o.runtimepath = top .. '/rt,' .. top .. '/rt2'

-- the completion of subjects
for _, lang in ipairs { 'en', '', 'fr', 'de', 'fr,en' } do
  vim.o.helplang = lang
  for _, word in ipairs { '', 'start', 'start-topic', 'start-topic@', 'start-topic@f', 'quick', 'Quick', 'many', 'seul', 'help', 'nosuch', '*', '|', 'b*r', "'o", ':', 'g?', '/', '\\', 'CTRL', '[', 'a', 'E9', ('z'):rep(1200) } do
    out[#out + 1] = vim.inspect({ lang, word:sub(1, 40), fn.getcompletion(word, 'help') }, { newline = ' ', indent = '' })
  end
end
fn.setfperm('locked', 'rwxr-xr-x')
fn.setfperm('hidden/b.txt', 'rw-r--r--')
fn.writefile({ vim.json.encode(vim.tbl_map(function(s) return vim.base64.encode(s) end, out)) }, vim.env.OUT)
cmd 'qa!'
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    out = home / "out"
    (home / "t.lua").write_text(LUA, encoding="utf-8")
    done = subprocess.run(
        [str(binary), "-u", "NONE", "-i", "NONE", "-n", "--headless", "-S", "t.lua", "-c", "cquit"],
        env=editor_env(binary, home, OUT=str(out)),
        cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=240,
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-1500:]}")
    import base64
    return [base64.b64decode(item).decode("utf-8", "replace") for item in json.loads(out.read_text(encoding="utf-8"))]


def difference(got: str, want: str) -> str:
    at = next((i for i, (g, w) in enumerate(zip(got, want)) if g != w), min(len(got), len(want)))
    start = max(0, at - 120)
    return f"case: {got[:110]}\n  got:  ..{got[start:at + 200]}\n  nvim: ..{want[start:at + 200]}"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    with tempfile.TemporaryDirectory(prefix="help-commands-") as name:
        work = Path(name).resolve()
        got, want = run(binary, work / "side-a"), run(pinned_nvim(), work / "side-b")
    failures = [difference(g, w) for g, w in zip(got, want, strict=True) if g != w]
    if failures:
        raise SystemExit("FAIL help_commands_parity\n" + "\n".join(failures[:8]) + f"\n{len(failures)} of {len(got)} failures")
    print(f"PASS help_commands_parity ({len(got)} results)")


if __name__ == "__main__":
    main()
