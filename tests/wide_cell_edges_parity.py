#!/usr/bin/env python3
"""Characters of two cells at every edge of a window, in the TUI and in the grid an UI gets.

The TUI draws the changed parts of the screen together at the end of a redraw. The text can have
moved since a part was marked, so that the part now starts or ends in the middle of a double-width
character; the rest of the line was then drawn one column off and stayed so.

Generated redraws change the text, the options, the splits and floating windows, several at once:
wide, ambiguous, combining and `setcellwidths()` characters come to lie on the separator, the screen
edge, a float's border, the number, sign and fold columns, wrapped and not, with 'list' and conceal.
The screen after each must be the one of nvim 0.12.6.

Usage: wide_cell_edges_parity.py [rvi-binary]
"""
from __future__ import annotations

import random
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import oracle_path
from _ui_screen import Screen, report
from tui_grid_cells_parity import drive

ROOT = Path(__file__).resolve().parents[1]
# The terminal is a window of 33 rows.
ROWS, COLUMNS = 33, 43
PIECES = ["가나다", "漢字", "x", "ab", "é", "e\u0301", "가\u0301", "😀", "👩\u200d👩\u200d👧", "αβ", "─", "※", "\u2460", " ", "\t", "\x01", "ｱ", "\u200b", "Ａ"]
SETUP = (
    "set laststatus=3 noruler noshowcmd noshowmode noswapfile shortmess+=F fillchars=vert:\\| foldcolumn=0 | "
    "hi A ctermbg=2 | hi B ctermfg=1 cterm=bold | "
    "call matchadd('A', '나\\|字\\|b') | call setcellwidths([[0x2460, 0x2460, 2]]) | call luaeval('rawset(_G, \"S\", {}) and 0')"
)


# Step N on the terminal: a short command, so that the command line stays one row.
STEP = SETUP + " | command! -nargs=1 S execute 'luafile <args>.lua' | let &statusline = printf('STEP%02d.%%{&columns}.', <args>) | echo ''"


def text(rng: random.Random) -> str:
    return "".join(rng.choice(PIECES) for _ in range(rng.randrange(1, 30)))


def quoted(words: str) -> str:
    return "'" + words.replace("\t", "\\t").replace("\x01", "\\1") + "'"


def lines(rng: random.Random, count: int) -> str:
    same = rng.random() < 0.4
    first = text(rng)
    return "{" + ",".join(quoted(first if same else text(rng)) for _ in range(count)) + "}"


def opened(rng: random.Random) -> str:
    border = rng.choice(["none", "single", "double", "shadow"])
    return (
        f"S.b = vim.api.nvim_create_buf(false, true) vim.api.nvim_buf_set_lines(S.b, 0, -1, false, {lines(rng, 3)}) "
        f"S.f = vim.api.nvim_open_win(S.b, false, {{relative='editor', row={rng.randrange(6)}, col={rng.randrange(-1, 42)}, "
        f"width={rng.randrange(1, 14)}, height={rng.randrange(1, 5)}, border='{border}', "
        f"style={rng.choice(['nil', quoted('minimal')])}, zindex={rng.choice([20, 50])}}})"
    )


def change(rng: random.Random) -> str:
    option = rng.choice(
        ["wrap", "nowrap", "number", "nonumber", "list", "nolist", "list listchars=tab:>-,precedes:<,extends:>",
         "signcolumn=yes", "signcolumn=no", "foldcolumn=1", "foldcolumn=0", "linebreak", "nolinebreak", "showbreak=>",
         "showbreak=", "cursorline", "nocursorline", "cursorcolumn", "nocursorcolumn", "colorcolumn=8,21", "colorcolumn=",
         "ambiwidth=double", "ambiwidth=single", "rightleft", "norightleft", "conceallevel=2", "winbar=가나x다", "winbar="]
    )
    return rng.choice([
        lambda: f"vim.api.nvim_buf_set_lines(0, 0, -1, false, {lines(rng, 14)})",
        lambda: "for i = 1, 12 do vim.fn.setline(i, 'x' .. vim.fn.getline(i)) end",
        lambda: "vim.cmd([[silent! keepjumps %s/^.//]])",
        lambda: f"vim.cmd('set {option}')",
        lambda: opened(rng),
        lambda: "vim.cmd('fclose!')",
        lambda: f"if vim.api.nvim_win_is_valid(S.f or -1) then vim.api.nvim_win_set_config(S.f, {{relative='editor', row={rng.randrange(5)}, col={rng.randrange(40)}}}) end",
        lambda: f"vim.cmd('vsplit | vertical resize {rng.randrange(1, 30)}')",
        lambda: f"vim.cmd('silent! vertical resize {rng.choice(['+1', '-1', '+2', '13', '20'])}')",
        lambda: "vim.cmd('split')",
        lambda: "vim.cmd('silent! only')",
        lambda: "vim.cmd('wincmd w')",
        lambda: f"vim.cmd('normal! {rng.choice(['zl', '2zl', 'zh', '3zl', '$', '0', 'gg', '2j', 'l'])}')",
        lambda: f"vim.cmd('normal! {rng.randrange(1, 4)}' .. vim.keycode('{rng.choice(['<C-e>', '<C-y>'])}'))",
        lambda: f"vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('v'), {rng.randrange(0, 3)}, 0, {{virt_text={{{{{quoted(text(rng)[:6])}, 'B'}}}}, "
                f"virt_text_pos='{rng.choice(['overlay', 'eol', 'right_align', 'inline'])}', strict=false}})",
        lambda: "vim.api.nvim_buf_clear_namespace(0, -1, 0, -1)",
    ])()


def scripts(seed: int, count: int) -> list[str]:
    rng = random.Random(seed)
    # The reported case first: closing a float over the separator while the text moves.
    made = [
        "vim.api.nvim_buf_set_lines(0,0,-1,false,vim.fn['repeat']({'가나다라마바사아자차카타'},8)) vim.cmd('set nowrap | vsplit | vertical resize 13') "
        "S.f = vim.api.nvim_open_win(vim.api.nvim_create_buf(false,true),false,{relative='editor',row=1,col=11,width=6,height=3})",
        "vim.api.nvim_buf_set_lines(0,0,-1,false,vim.fn['repeat']({'x가나다라마바사아자차카타'},8)) vim.cmd('fclose!')",
    ]
    for _ in range(count):
        parts = []
        for _ in range(rng.randrange(1, 5)):
            parts.append(f"pcall(function() {change(rng)} end)")
            if rng.random() < 0.3:
                parts.append("vim.cmd('redraw')")
        made.append(" ".join(parts))
    return made


def on_grid(binary: str, made: list[str]) -> list:
    """The rows an attached UI has after each step, typed as on the terminal."""
    drawn = []
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        screen = Screen(Path(binary), home, COLUMNS, ROWS, "")
        try:
            setup = STEP.replace("<args>.lua", f"{home}/<args>.lua")
            screen.draw("vim.cmd(...)", [setup])
            for number, script in enumerate(made, 1):
                (home / f"{number}.lua").write_text(script, encoding="utf-8")
                screen.draw("vim.api.nvim_input((':S %d\\r'):format(...))", [number])
                while f"STEP{number:02d}." not in screen.draw("return vim.o.statusline", [])[0]:
                    pass
                drawn.append([None, screen.draw("vim.cmd('redraw')", [])[1]])
        finally:
            screen.editor.close()
    return drawn


def on_terminal(binary: str, made: list[str]) -> list[dict]:
    files = {f"{number}.lua": script for number, script in enumerate(made, 1)} | {"text": "READY\n"}
    drawn = drive(binary, files, STEP, made, COLUMNS, 150, "S")
    late = [number for number, step in enumerate(drawn) if not step["done"]]
    assert not late, f"{binary}: never settled after step {late[0]}: {made[late[0]]}"
    return drawn


def shows(row: str, grid: list) -> bool:
    """Whether the terminal row has the characters of the grid row. A character that only the editor
    draws in two cells has a blank in the second one."""
    cells = [cell.rsplit("<", 1)[0] for cell in row.split(">|")]
    want = [text for text, _, count in grid for _ in range(count)]
    return all(cell == text or (text == "" and cell == " ") for cell, text in zip(cells, want, strict=True))


def terminal_faults(seed: int, made: list[str], want: list[dict], got: list[dict], grids: list) -> list[str]:
    faults = []
    for step, (a, b, (_, grid)) in enumerate(zip(want, got, grids, strict=True)):
        # When an event starts at the second cell of a character, nvim itself draws the rest of the row
        # one column off. The row that its grid has is right too.
        rows = [row for row, (x, y) in enumerate(zip(a["rows"], b["rows"], strict=True)) if x != y and not (row < len(grid) and shows(y, grid[row]))]
        if rows:
            faults.append(f"seed {seed}, step {step}, rows {rows}\n  nvim {a['rows'][rows[0]]}\n  got  {b['rows'][rows[0]]}\n  {made[step]}")
    return faults


def main() -> None:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve())
    seeds = [int(seed) for seed in sys.argv[2].split(",")] if len(sys.argv) > 2 else [1, 2, 7, 8]
    oracle = str(oracle_path())
    faults, grids, total = [], [], 0
    with ThreadPoolExecutor(4) as pool:
        for seed in seeds:
            made = scripts(seed, 45)
            jobs = [pool.submit(draw, editor, made) for draw in (on_grid, on_terminal) for editor in (oracle, binary)]
            nvim_grid, grid, nvim_terminal, terminal = (job.result() for job in jobs)
            grids += [(script, g, w) for script, g, w in zip(made, grid, nvim_grid, strict=True) if g != w]
            faults += terminal_faults(seed, made, nvim_terminal, terminal, nvim_grid)
            total += len(made)
    print("\n".join(faults[:5]))
    assert not faults, f"{len(faults)} of {total} terminal screens differ from nvim 0.12.6"
    report(grids, total)
    print(f"wide_cell_edges_parity: ok ({total} redraws on the terminal and on a grid match nvim 0.12.6)")


if __name__ == "__main__":
    main()
