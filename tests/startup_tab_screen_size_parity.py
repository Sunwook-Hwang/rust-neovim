#!/usr/bin/env python3
"""A tab page that is entered while starting up, after 'columns' changed in another one, keeps its
old width until it is entered again, so its windows are wider than the screen. Drawing them must
stay inside the screen rows: rvim aborted, nvim writes the rest of a line into the next row.

Window sizes are compared with the nvim 0.12.6 oracle; the text on the screen and the `grid_line`
events a UI gets are checked for staying in their row.

    startup_tab_screen_size_parity.py <editor binary>
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _nvim_oracle import wrong_rows
from embed_input_flush_parity import EmbedSession

STATE = r"""
local sizes, text = {}, {}
for _, tab in ipairs(vim.api.nvim_list_tabpages()) do
  local wins = {}
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(tab)) do
    local i = vim.fn.getwininfo(win)[1]
    wins[#wins + 1] = ('%dx%d@%d,%d'):format(i.width, i.height, i.winrow, i.wincol)
  end
  sizes[#sizes + 1] = table.concat(wins, ' ')
end
for row = 1, vim.o.lines do
  local cells = {}
  for col = 1, vim.o.columns do cells[col] = vim.fn.screenstring(row, col) end
  text[row] = table.concat(cells)
end
"""
LAYOUTS = {
    "one": "",
    "vsplit": "vsplit",
    "splits": "vsplit|vsplit|split",
    "rightleft": "vsplit|set rightleft",
    "float": "lua vim.api.nvim_open_win(0,false,{relative='editor',row=2,col=50,width=25,height=5})",
    "diff": "diffthis|vnew|diffthis",
}
CHANGES = ("set columns=70", "set columns=12", "set columns=60 lines=18 showtabline=0", "set columns=90")
FINISH = {"enter": "tabnext|redraw", "close": "tabclose|redraw", "back": "tabnext|redraw!|tabnext|redraw!"}
STARTUP = (("-c", "one", 0, "enter"), ("-c", "splits", 0, "close"), ("--cmd", "vsplit", 0, "back")) + tuple(
    ("-c", layout, change, "enter") for layout in LAYOUTS for change in range(len(CHANGES))
)
UI = tuple(
    (layout, multigrid, late)
    for layout in ("vsplit", "rightleft")
    for multigrid in (False, True)
    for late in ((), (["nvim_ui_try_resize", 60, 20], ["nvim_command", "tabnext"]), (["nvim_command", "tabclose"],))
)


def headless(binary: Path, home: Path, case: tuple[str, str, int, str]) -> tuple[str, list[str]]:
    flag, layout, change, finish = case
    lines = ["silent edit f.txt", *LAYOUTS[layout].split("|"), "tabnew", CHANGES[change], *FINISH[finish].split("|")]
    commands = "".join(f"vim.cmd({json.dumps(line)})\n" for line in lines if line)
    end = "io.stdout:write('@@', vim.json.encode({sizes, text}), '\\n')\n"
    after = "vim.schedule(function() vim.cmd('tabnext') vim.cmd('tabnext')\n" + STATE + end + "vim.cmd('qa!') end)\n"
    with tempfile.NamedTemporaryFile("w", suffix=".lua", dir=home) as lua:
        lua.write(f"do {commands} end do {STATE}{end} end\n")
        lua.write(f"vim.api.nvim_create_autocmd('VimEnter', {{callback=function() {after} end}})\n")
        lua.flush()
        command = [binary, "--clean", "-n", "--headless", "-i", "NONE", flag, f"luafile {lua.name}"]
        done = subprocess.run(
            command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60, check=False,
        )
    output = done.stdout.decode("utf-8", "replace")
    dumps = [json.loads(line[2:]) for line in output.splitlines() if line.startswith("@@")]
    if done.returncode != 0 or len(dumps) != 2:
        return f"exit status {done.returncode}: {output[-400:]}", []
    return json.dumps([dump[0] for dump in dumps]), dumps[0][1]


def overflow(batches: list) -> list[str]:
    """The `grid_line` events that go past the last column of their grid."""
    width: dict[int, int] = {}
    wrong = []
    for name, *calls in (event for batch in batches for event in batch):
        for call in calls:
            if name == "grid_resize":
                width[call[0]] = call[1]
            elif name == "grid_line":
                grid, row, col, cells = call[:4]
                end = col + sum(cell[2] if len(cell) > 2 else 1 for cell in cells)
                if end > width[grid]:
                    wrong.append(f"grid {grid} row {row}: cells {col}..{end} of {width[grid]}")
    return wrong


def attached(binary: Path, home: Path, case: tuple) -> tuple[str, list[str]]:
    layout, multigrid, late = case
    lines = ("silent edit f.txt", LAYOUTS[layout], "tabnew", CHANGES[0], "tabnext", "redraw")
    command = [str(binary), "--embed", "--clean", "-n", "-i", "NONE", "-c", f"cd {home}|" + "|".join(lines)]
    editor = EmbedSession(command, editor_env(binary, home), capture_redraw=True)
    try:
        editor.request("nvim_ui_attach", [100, 30, {"rgb": True, "ext_linegrid": True, "ext_multigrid": multigrid}])
        for method, *arguments in late:
            editor.request(method, arguments)
        editor.request("nvim_command", ["redraw"])
        sizes = editor.request("nvim_exec_lua", [STATE + "return sizes", []])
        return json.dumps(sizes), overflow(editor.redraw_events)
    except Exception as error:  # an editor that is gone answers no request
        return f"{type(error).__name__}: {error}", []
    finally:
        editor.close()


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary, oracle = Path(sys.argv[1]).resolve(), Path(oracle_path())
    failures = []
    with tempfile.TemporaryDirectory() as directory, ThreadPoolExecutor(3) as pool:
        home = Path(directory).resolve()
        line = " ".join(["abcdefghi"] * 10)
        (home / "f.txt").write_text("".join(f"{i % 10} {line}\n" for i in range(40)), encoding="utf-8")
        for run, cases in ((headless, STARTUP), (attached, UI)):
            ours = list(pool.map(lambda case: run(binary, home, case), cases))
            theirs = list(pool.map(lambda case: run(oracle, home, case), cases))
            want, got = ([sizes for sizes, _ in side] for side in (theirs, ours))
            why = "nvim writes behind its memory there, and glibc ends it"
            wrong = wrong_rows(f"startup_tab_screen_size_parity {run.__name__}", want, got, why)
            for row, (case, (sizes, detail), expected) in enumerate(zip(cases, ours, want)):
                if row in wrong:
                    failures.append(f"{case}: window sizes\n  oracle {expected}\n  got    {sizes}")
                if run is attached and detail:
                    failures.append(f"{case}: {detail[:3]}")
                if run is headless and case == ("-c", "one", 0, "enter") and binary != oracle:
                    # an 80 columns wide window wraps each line after 80 cells, 70 of them on the screen
                    text = f"0 {line}"
                    want = [text[:70], text[80:].ljust(70)]
                    if detail[1:3] != want:
                        failures.append(f"{case}: text rows {detail[1:3]}, want {want}")
    for failure in failures:
        print("FAIL", failure)
    print(f"{len(STARTUP) + len(UI)} cases, {len(failures)} failures")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
