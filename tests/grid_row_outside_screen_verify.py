"""Drawing a window that reaches below the screen grid is skipped, not fatal.

A script run with `nvim -l` executes before the screen is started. `:set lines`
there changes the number of screen rows without resizing the default grid, so a
tab page opened afterwards gets a window that is taller than the grid, and
`:redraw` then asks the grid to draw rows it does not have. The C editor leaves
those rows out. This test runs the same command sequences in the pinned C editor
and in the Rust editor, one process per case, and compares the exit status and
the state each one reports (window size and the first screen column).
"""
from pathlib import Path
import argparse, json, os, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--baseline-binary', type=Path, default=root/'build/baseline/bin/nvim')
args = parser.parse_args()

script = r'''
local report = {}
for _, command in ipairs(vim.json.decode(vim.env.REOVIM_CASE)) do
  local ok, message = pcall(vim.cmd, command)
  if not ok then report[#report + 1] = message end
end
local column = {}
for row = 1, 52 do column[row] = vim.fn.screenchar(row, 1) end
report[#report + 1] = {vim.o.lines, vim.o.columns, vim.fn.tabpagenr('$'), vim.fn.winnr('$'),
                       vim.fn.winheight(0), vim.fn.winwidth(0), vim.fn.line('w0'), vim.fn.line('w$'), column}
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
'''
cases = [
    ['redraw'],
    ['set lines=30', 'redraw'],
    ['set lines=30', 'tabnew', 'redraw'],
    ['set lines=40', 'tab split', 'redraw'],
    ['set lines=30', 'set showtabline=2', 'redraw'],
    ['set lines=30 laststatus=3', 'tabnew', 'vsplit', 'redraw'],
    ['set lines=50', 'tabnew', 'split', 'split', 'redraw', 'redrawstatus!'],
    ['set lines=30', 'tabnew', 'call setline(1, range(1, 100))', 'normal! G', 'redraw'],
    ['set lines=30', 'tabnew', 'set winbar=x number cursorline', 'redraw'],
    ['set lines=30', 'tabnew', 'redraw', 'set lines=24', 'redraw'],
    ['set lines=12', 'tabnew', 'redraw'],
]
def run(binary):
    rows = []
    for case in cases:
        with tempfile.TemporaryDirectory(dir=root/'build') as directory:
            Path(directory, 'case.lua').write_text(script)
            env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'TMPDIR': directory, 'LANG': 'en_US.UTF-8',
                   'VIMRUNTIME': str(root/'runtime'), 'NVIM_LOG_FILE': directory + '/log',
                   'REOVIM_CASE': json.dumps(case), 'REOVIM_REPORT': directory + '/report',
                   **{f'XDG_{name}_HOME': f'{directory}/{name.lower()}' for name in ('CONFIG', 'DATA', 'STATE', 'CACHE')}}
            result = subprocess.run([str(binary), '--headless', '-u', 'NONE', '-i', 'NONE', '-n', '-l', 'case.lua'],
                stdin=subprocess.DEVNULL, capture_output=True, text=True, env=env, cwd=directory, timeout=60)
            report = Path(directory, 'report')
            rows.append([case, result.returncode, json.loads(report.read_text()) if report.exists() else result.stderr[:200]])
    return rows
baseline, reovim = run(args.baseline_binary.resolve()), run(root/'build/reovim/bin/nvim')
differences = [(c, r) for c, r in zip(baseline, reovim) if c != r]
for c, r in differences[:12]:
    print('baseline:', c); print('reovim:  ', r)
if differences:
    raise SystemExit(f'grid row mismatch: {len(differences)} of {len(baseline)} cases')
assert all(row[1] == 0 for row in baseline), 'the C editor failed a case'
assert any(-1 in row[2][-1][-1] for row in baseline), 'no case left screen rows outside the grid'
print(f'{len(baseline)} tall-window redraw cases matched.')
