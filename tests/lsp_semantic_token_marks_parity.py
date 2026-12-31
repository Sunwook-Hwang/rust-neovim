#!/usr/bin/env python3
"""Which semantic tokens of a language server get highlighted, and how, as nvim 0.12.6.

Tokens over several lines, in closed folds that open and close, in windows that scroll and split,
with every kind of modifier mask, and with an LspTokenUpdate autocommand or a call of get_at_pos()
in between. After each step the extmarks are compared.

Usage: lsp_semantic_token_marks_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]
SERVER = r"""
import json, sys
source, sink = sys.stdin.buffer, sys.stdout.buffer
capabilities, answers = json.loads(sys.argv[1]), {}
def send(message):
    body = json.dumps({"jsonrpc": "2.0"} | message).encode()
    sink.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sink.flush()
while True:
    size = 0
    while (line := source.readline()) != b"\r\n":
        if not line:
            sys.exit()
        size = int(line.split(b":")[1])
    message = json.loads(source.read(size))
    method, number = message["method"], message.get("id")
    if method == "initialize":
        send({"id": number, "result": {"capabilities": capabilities}})
    elif method == "exit":
        sys.exit()
    elif method == "test/set":
        answers = message["params"]
    elif number is not None:
        kind = method.rsplit("/", 1)[-1]
        send({"id": number, "result": {"data": answers[kind]} if kind in answers else None})
"""
CASES = r"""
vim.o.swapfile = false
vim.o.lines, vim.o.columns = 14, 60
local out = io.open('results', 'w')
local case = ''
local function note(what, ...) out:write(vim.json.encode({case .. ' ' .. what, ...}), '\n') end
local seed = 1
local function random(n) seed = (seed * 16807) % 2147483647 return seed % n end
local function names(prefix, n) local list = {} for i = 0, n - 1 do list[i + 1] = prefix .. i end return list end

local function start(name, types, modifiers, encoding, range)
  local provider = {full = true, range = range, legend = {tokenTypes = types, tokenModifiers = modifiers}}
  local capabilities = {positionEncoding = encoding, textDocumentSync = {openClose = true, change = 1}, semanticTokensProvider = provider}
  local id = assert(vim.lsp.start({name = name, cmd = {vim.env.TEST_PYTHON, '-IS', 'server.py', vim.json.encode(capabilities)}}, {attach = false}))
  local client = vim.lsp.get_client_by_id(id)
  assert(vim.wait(20000, function() return client.initialized end, 5))
  return client
end
local number = 0
local function open(client, lines, data, before)
  number = number + 1
  vim.cmd('silent! only!')
  vim.cmd('enew!')
  local buf = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_name(buf, vim.fn.getcwd() .. '/' .. number)
  vim.bo.filetype = 'foo'
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  if before then before() end
  client:notify('test/set', type(data[1]) == 'number' and {full = data} or data)
  vim.lsp.buf_attach_client(buf, client.id)
  return buf
end
local function current(client, buf)
  local highlighter = vim.lsp.semantic_tokens.__STHighlighter.active[buf]
  return highlighter and highlighter.client_state[client.id].current_result or {}
end
local function answered(client, buf)
  assert(vim.wait(20000, function() return current(client, buf).tokens and vim.lsp.util.buf_versions[buf] == current(client, buf).version end, 2), case)
end
local function marks(client, buf, what)
  vim.cmd('redraw!')
  local ns = vim.api.nvim_get_namespaces()['nvim.lsp.semantic_tokens:' .. client.id]
  local list = {}
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(buf, ns, 0, -1, {details = true})) do
    local d = mark[4]
    list[#list + 1] = ('%d:%d-%d:%d %s %s'):format(mark[2], mark[3], d.end_row, d.end_col, tostring(d.hl_group), tostring(d.priority))
  end
  table.sort(list) -- The order of the modifiers of a token is that of a Lua table.
  note(what, list)
end
local function at(buf, row, col)
  local list = vim.deepcopy(vim.lsp.semantic_tokens.get_at_pos(buf, row, col) or {})
  for _, token in ipairs(list) do token.modifiers = table.concat(vim.fn.sort(vim.tbl_keys(token.modifiers)), ',') end
  return list
end

-- Modifier masks, for legends of several lengths.
local lines = {'one two three', 'four', 'five six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve'}
for _, count in ipairs({0, 1, 2, 30, 31, 32, 33, 40}) do
  local client = start('masks' .. count, names('t', 2), names('m', count), 'utf-16')
  for _, mask in ipairs({0, 1, 2, 3, 2 ^ 29, 2 ^ 30, 2 ^ 30 + 1, 2 ^ 31, 2 ^ 31 + 1, 2 ^ 31 + 2 ^ 30, 2 ^ 32 - 1, 2 ^ 32, 2 ^ 32 + 5, -1, 1.5}) do
    if mask == math.floor(mask) and (count >= 32 or mask < 2 ^ count) then
      case = ('modifiers %d mask %.0f'):format(count, mask)
      local buf = open(client, lines, {0, 0, 3, 1, mask, 1, 1, 2, 0, 0, 1, 0, 2, 5, mask})
      answered(client, buf)
      marks(client, buf, 'marks')
      note('at', at(buf, 0, 1), at(buf, 2, 0))
    end
  end
  client:stop(true)
end
local client = start('twice', {'a', 'b', 'a'}, {'x', 'y', 'x', 'z', 'y'}, 'utf-16')
for mask = 0, 31 do
  case = 'names twice ' .. mask
  local buf = open(client, lines, {0, 0, 3, 2, mask, 0, 0, 3, 0, mask, 0, 0, 3, 0, mask})
  answered(client, buf)
  marks(client, buf, 'marks')
  note('at', at(buf, 0, 1))
end
client:stop(true)

-- Names that are no highlight group: a message for each extmark.
client = start('names', {'a', 'b c', 'é', 'a/b', '1'}, {'x', 'y z', '-'}, 'utf-16')
for kind = 0, 4 do
  case = 'names ' .. kind
  vim.cmd('messages clear')
  local buf = open(client, lines, {0, 0, 3, kind, 0, 1, 0, 3, kind, 7, 1, 0, 3, kind, 2, 1, 0, 2, 0, 1})
  answered(client, buf)
  marks(client, buf, 'marks')
  note('messages', vim.api.nvim_exec2('messages', {output = true}).output)
end
client:stop(true)

-- Tokens over several lines and random steps.
local words = {'abc', 'héé', '😀x', '가나', '', 'long line of text'}
local function text(n)
  local list = {}
  for i = 1, n do list[i] = words[random(#words) + 1] .. words[random(#words) + 1] end
  return list
end
local function tokens(n)
  local data = {}
  for _ = 1, n do
    vim.list_extend(data, {random(3) == 0 and random(4) or random(2), random(6), random(5) == 0 and random(40) or random(5), random(4), random(4)})
  end
  return data
end
local steps = {
  function() vim.cmd('normal! zM') end, function() vim.cmd('normal! zR') end,
  function() vim.cmd('normal! za') end, function() vim.cmd('silent! normal! zj') end,
  function() vim.cmd('normal! ' .. (random(vim.fn.line('$')) + 1) .. 'G') end,
  function() vim.cmd('normal! ' .. (random(vim.fn.line('$')) + 1) .. 'Gzt') end,
  function() vim.cmd('normal! \5') end, function() vim.cmd('normal! \25') end,
  function() vim.cmd('normal! \6') end, function() vim.cmd('normal! gg') end,
  function() local a = random(vim.fn.line('$')) + 1 vim.cmd(('%d,%dfold'):format(a, math.min(a + random(6), vim.fn.line('$')))) end,
  function() vim.cmd(#vim.api.nvim_tabpage_list_wins(0) > 1 and 'close' or 'split') end,
  function() vim.cmd('wincmd w') end,
  function() vim.wo.foldtext = vim.wo.foldtext == '' and 'foldtext()' or '' end,
}
for _, encoding in ipairs({'utf-8', 'utf-16', 'utf-32'}) do
  client = start('steps ' .. encoding, names('t', 3), names('m', 2), encoding)
  for round = 1, 30 do
    case = ('%s %d'):format(encoding, round)
    local n = random(40) + 5
    local buf = open(client, text(n), tokens(random(50) + 1), function()
      if round % 5 == 0 then vim.bo.fileformat = 'dos' end
      vim.wo.foldmethod = 'manual'
      vim.wo.foldtext = round % 2 == 0 and '' or 'foldtext()'
      for _ = 1, random(4) do steps[11]() end
    end)
    answered(client, buf)
    marks(client, buf, 'first')
    local watcher
    for step = 1, 14 do
      local what = random(#steps) + 1
      pcall(steps[what]) -- No fold here, or one window only.
      marks(client, buf, step .. ' did ' .. what)
      if step == 8 and round % 3 == 0 then
        note('at', at(buf, random(n), random(5)), at(buf, random(n), 0))
      elseif step == 9 and round % 4 == 0 then
        local seen = {}
        watcher = vim.api.nvim_create_autocmd('LspTokenUpdate', {buffer = buf, callback = function(args)
          local token = args.data.token
          seen[#seen + 1] = {token.line, token.start_col, token.end_line, token.end_col, token.type}
        end})
        steps[2]()
        marks(client, buf, 'watched')
        note('seen', seen)
      elseif step == 10 and round % 6 == 0 then
        -- Until the server answers, the tokens are those of the text before.
        vim.api.nvim_buf_set_lines(buf, 0, 2, false, {'x', 'y'})
        note('at after a change', at(buf, 0, 1), at(buf, 1, 0), at(buf, 3, 0))
        marks(client, buf, 'changed')
        answered(client, buf)
        marks(client, buf, 'answered')
      end
    end
    if watcher then vim.api.nvim_del_autocmd(watcher) end
  end
  client:stop(true)
end

-- A server that answers for the visible lines and for the whole text: both results stay.
client = start('range', names('t', 3), names('m', 2), 'utf-16', true)
for round = 1, 8 do
  case = 'range ' .. round
  local all = tokens(60)
  local buf = open(client, text(60), {full = all, range = vim.list_slice(all, 1, 5 * (round * 5 - 4))})
  assert(vim.wait(20000, function()
    local state = vim.lsp.semantic_tokens.__STHighlighter.active[buf]
    state = state and state.client_state[client.id]
    return state and state.has_full_result and not state.active_range_request.request_id
  end, 2), case)
  marks(client, buf, 'first')
  for step = 1, 4 do
    steps[step == 2 and 9 or 6]()
    marks(client, buf, 'scrolled')
  end
end
out:close()
vim.cmd('qa!')
"""


def run(binary: Path) -> list:
    with same_directory() as home:
        (home / "cases.lua").write_text(CASES, encoding="utf-8")
        (home / "server.py").write_text(SERVER, encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", "luafile cases.lua", "-c", "cquit"]
        done = subprocess.run(command, cwd=home, env=editor_env(binary, home, TEST_PYTHON=sys.executable),
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300)
        results = home / "results"
        assert done.returncode == 0 and results.exists(), (binary, done.returncode, done.stderr[-900:])
        return [json.loads(line) for line in results.read_text(encoding="utf-8").splitlines()]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(Path(pinned_nvim())), run(rvi)
    assert len(want) > 1500, len(want)
    bad = [(w[0], g[1:], w[1:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} steps differ from nvim ({len(got)} in rvim)")
    print(f"PASS: {len(want)} steps equal nvim")


if __name__ == "__main__":
    main()
