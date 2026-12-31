"""perf v3 scenarios. Each runs in a fresh editor that opened normal.lua and settled.

A scenario is `setup(ui) -> state` (untimed, then a settle) plus `round(ui, rec, state)`,
which the runner calls once as warmup and then ROUNDS times while it reads
footprint / instruction counters around every round. Inside a round:
- rec.key(op, ms)  key -> flush latency from UI.input (harness matching);
- rec.bulk(op, ms) in-editor wall time of a bulk operation (vim.uv.hrtime).
"""
import time

from harness import UI

ROUNDS = 4

FILES = {"normal.lua": 2000, "large.lua": 60000, "sub.lua": 20000}
CHURN_FILES, CHURN_LINES = 50, 200


def write_project(project):
    def body(lines):
        return "".join(f'local value_{i} = "한글🙂 {i}"\n' for i in range(lines))

    for name, lines in FILES.items():
        (project / name).write_text(body(lines))
    (project / "churn").mkdir()
    for i in range(CHURN_FILES):
        (project / "churn" / f"buf_{i:02d}.lua").write_text(body(CHURN_LINES))


class UI3(UI):
    """UI plus a 'rows' match target (any grid_line/grid_scroll touching window text rows)
    and startup timestamps. Needed where the cursor cell does not change (<C-d>, `n`)."""

    first_flush_ns = None

    def _handle(self, packet):
        if packet[:2] == [2, "redraw"]:
            if self.match and self.match != "seen" and self.match[0] == "rows":
                grid, first, last = self.match[1]
                for event, *updates in packet[2]:
                    if (event == "grid_line" and any(u[0] == grid and first <= u[1] <= last for u in updates)
                            or event == "grid_scroll" and any(u[0] == grid and u[1] <= last and u[2] > first
                                                              for u in updates)):
                        self.match = "seen"
                        break
            if self.first_flush_ns is None and any(e[0] == "flush" for e in packet[2]):
                self.first_flush_ns = time.perf_counter_ns()
        super()._handle(packet)


def timed(lua_body):
    return f"local __t = vim.uv.hrtime()\n{lua_body}\nreturn (vim.uv.hrtime() - __t) / 1e6"


def screen(ui, line, col=1):
    """(grid, row, col) 0-based screen cell of buffer position (1-based line/col)."""
    pos = ui.lua(f"return vim.fn.screenpos(vim.api.nvim_get_current_win(), {line}, {col})")
    assert pos["row"] > 0, f"line {line} not visible"
    return 1, pos["row"] - 1, pos["col"] - 1


def text_rows(ui):
    top, height = ui.lua("local w = vim.api.nvim_get_current_win(); "
                         "return {vim.fn.win_screenpos(w)[1] - 1, vim.api.nvim_win_get_height(w)}")
    return 1, top, top + height - 1


OPEN_LARGE = """
vim.cmd('edit large.lua')
assert(vim.b.nopack_large_file and vim.api.nvim_buf_line_count(0) == 60000, 'large.lua not guarded')
"""


# ---------------------------------------------------------------------------
# insert-mode typing in a tree-sitter Lua buffer
# ---------------------------------------------------------------------------
TYPED = "local alpha = beta + gamma * delta - epsilon / theta"  # no j (jk map) or , . ; < (undo maps)


def insert_setup(ui):
    ui.lua("local b = vim.api.nvim_get_current_buf(); "
           "assert(vim.bo.filetype == 'lua' and vim.treesitter.highlighter.active[b], 'tree-sitter not active')")


def insert_round(ui, rec, _):
    ui.lua("vim.api.nvim_buf_set_lines(0, 10, 10, false, {''}); vim.api.nvim_win_set_cursor(0, {11, 0}); "
           "vim.cmd('normal! zt'); vim.cmd('redraw')")
    grid, row, col = screen(ui, 11)
    ui.input("i" + TYPED[0], "cell", (grid, row, col), TYPED[0])  # mode switch: not recorded
    for i, char in enumerate(TYPED[1:], 1):
        if char == " ":
            ms, _ = ui.input(char, "cursor", (grid, row, col + i + 1))
        else:
            ms, _ = ui.input(char, "cell", (grid, row, col + i), char)
        rec.key("insert_char", ms)
    ui.input("<Esc>", "cursor", (grid, row, col + len(TYPED) - 1))
    ui.lua(f"assert(vim.fn.getline(11) == {TYPED!r}); vim.api.nvim_buf_set_lines(0, 10, 11, false, {{}})")


# ---------------------------------------------------------------------------
# j/k and <C-d>/<C-u> on a 60k-line file
# ---------------------------------------------------------------------------
def scroll_setup(ui):
    ui.lua(OPEN_LARGE + "vim.api.nvim_win_set_cursor(0, {30000, 0}); vim.cmd('normal! zz'); vim.cmd('redraw')")


def scroll_round(ui, rec, _):
    line = ui.lua("return vim.fn.line('.')")
    grid, row, col = screen(ui, line)
    for _ in range(50):
        rec.key("j_k", ui.input("j", "cursor", (grid, row + 1, col))[0])
        rec.key("j_k", ui.input("k", "cursor", (grid, row, col))[0])
    rows = text_rows(ui)
    top = ui.lua("return vim.fn.line('w0')")
    for _ in range(20):
        rec.key("ctrl_d_u", ui.input("<C-d>", "rows", rows)[0])
        rec.key("ctrl_d_u", ui.input("<C-u>", "rows", rows)[0])
    assert ui.lua("return vim.fn.line('w0')") == top, "<C-d>/<C-u> did not return to the same view"


# ---------------------------------------------------------------------------
# /pattern<CR> and n on the 60k-line file (pattern hits every 10000th line)
# ---------------------------------------------------------------------------
PATTERN = "0000 "  # matches `value_10000 = ...`, 20000, ... 50000
RESET = "vim.api.nvim_win_set_cursor(0, {1, 0}); vim.cmd('normal! zt'); vim.cmd('nohlsearch'); vim.cmd('redraw')"


def search_setup(ui):
    ui.lua(OPEN_LARGE + RESET)
    ui.call("nvim_input", f"/{PATTERN}<CR>")  # learn where the cursor lands from the reset view
    ui.call("nvim_eval", "1")
    ui.settle(0.3, quiet_ms=200)
    assert ui.lua("return vim.fn.line('.')") == 10001
    return screen(ui, 10001, ui.lua("return vim.fn.col('.')"))


def search_round(ui, rec, target):
    rows = text_rows(ui)
    for _ in range(10):
        ui.lua(RESET)
        rec.key("search_slash", ui.input(f"/{PATTERN}<CR>", "cursor", target)[0])
        for n in range(4):
            rec.key("search_n", ui.input("n", "rows", rows)[0])
        assert ui.lua("return vim.fn.line('.')") == 50001


# ---------------------------------------------------------------------------
# :%s on 20k lines (tree-sitter on) + undo, timed inside the editor
# ---------------------------------------------------------------------------
def substitute_setup(ui):
    ui.lua("vim.cmd('edit sub.lua'); assert(vim.api.nvim_buf_line_count(0) == 20000 and not vim.b.nopack_large_file)")


def substitute_round(ui, rec, _):
    for _ in range(2):
        rec.bulk("substitute", ui.lua(timed("vim.cmd('silent %s/value_/item_/g'); vim.cmd('redraw')")))
        assert ui.lua("return vim.fn.getline(20000)").startswith("local item_19999")
        rec.bulk("undo_all", ui.lua(timed("vim.cmd('silent undo'); vim.cmd('redraw')")))
        assert ui.lua("return vim.fn.getline(20000)").startswith("local value_19999")


# ---------------------------------------------------------------------------
# u / <C-r> key latency in the tree-sitter buffer
# ---------------------------------------------------------------------------
def undo_setup(ui):
    ui.lua("vim.api.nvim_win_set_cursor(0, {5, 2}); vim.cmd('normal! zt'); vim.cmd('normal! rX'); vim.cmd('redraw')")


def undo_round(ui, rec, _):
    pos = screen(ui, 5, 3)
    for _ in range(50):
        rec.key("undo", ui.input("u", "cell", pos, "c")[0])
        rec.key("redo", ui.input("<C-r>", "cell", pos, "X")[0])


# ---------------------------------------------------------------------------
# open / wipe the 60k-line file, and 50-buffer open/wipe churn
# ---------------------------------------------------------------------------
def open_large_round(ui, rec, _):
    for _ in range(3):
        rec.bulk("open_large", ui.lua(timed(OPEN_LARGE + "vim.cmd('redraw')")))
        ui.settle(0.3, quiet_ms=200)  # deferred guard work must not land in the wipe timing
        rec.bulk("wipe_large", ui.lua(timed("vim.cmd('buffer normal.lua'); vim.cmd('bwipeout! large.lua'); "
                                            "vim.cmd('redraw')")))
        ui.settle(0.3, quiet_ms=200)


CHURN = f"""
for i = 0, {CHURN_FILES - 1} do vim.cmd(string.format('silent hide edit churn/buf_%02d.lua', i)) end
vim.cmd('redraw')
"""
WIPE = """
vim.cmd('silent hide buffer normal.lua')
local keep = vim.api.nvim_get_current_buf()
for _, b in ipairs(vim.api.nvim_list_bufs()) do
  if b ~= keep then vim.api.nvim_buf_delete(b, {force = true}) end
end
vim.cmd('redraw')
assert(#vim.api.nvim_list_bufs() == 1)
"""


def churn_round(ui, rec, _):
    rec.bulk("open_50", ui.lua(timed(CHURN)))
    ui.settle(0.3, quiet_ms=200)
    rec.bulk("wipe_50", ui.lua(timed(WIPE)))


def noop(ui):
    pass


# ---------------------------------------------------------------------------
# long mixed session (30 rounds) for leak / drift detection
# ---------------------------------------------------------------------------
LONG_SESSION_ROUNDS = 30
LONG_TYPED = "local x = alpha + beta"  # avoids j (jk map) and , . ; < (undo maps)


def long_session_setup(ui):
    insert_setup(ui)
    return {"round": 0}


def long_session_round(ui, rec, state):
    # 1. Typing + undo/redo in tree-sitter buffer (normal.lua)
    ui.lua("vim.api.nvim_buf_set_lines(0, 10, 10, false, {''}); vim.api.nvim_win_set_cursor(0, {11, 0}); "
           "vim.cmd('normal! zt'); vim.cmd('redraw')")
    grid, row, col = screen(ui, 11)
    ui.input("i" + LONG_TYPED[0], "cell", (grid, row, col), LONG_TYPED[0])
    for i, char in enumerate(LONG_TYPED[1:], 1):
        if char == " ":
            ms, _ = ui.input(char, "cursor", (grid, row, col + i + 1))
        else:
            ms, _ = ui.input(char, "cell", (grid, row, col + i), char)
        rec.key("session_type", ms)
    ui.input("<Esc>", "cursor", (grid, row, col + len(LONG_TYPED) - 1))
    ui.lua(f"assert(vim.fn.getline(11) == {LONG_TYPED!r})")
    rec.bulk("session_undo_redo", ui.lua(timed(
        "vim.cmd('silent undo'); vim.cmd('silent redo'); vim.cmd('redraw')"
    )))
    ui.lua("vim.api.nvim_buf_set_lines(0, 10, 11, false, {})")

    # 2. Search in normal.lua
    rec.bulk("session_search", ui.lua(timed(
        "vim.api.nvim_win_set_cursor(0, {1, 0}); vim.fn.search('value_1000', 'w'); "
        "vim.fn.search('value_1500', 'w'); vim.cmd('nohlsearch'); vim.cmd('redraw')"
    )))

    # 3. Buffer open + :%s + undo + wipe (rotating churn files)
    idx = state["round"] % CHURN_FILES
    state["round"] += 1
    rec.bulk("session_buf_sub_wipe", ui.lua(timed(f"""
vim.cmd('silent edit churn/buf_{idx:02d}.lua')
vim.cmd('silent %s/value_/item_/g')
assert(vim.fn.getline({CHURN_LINES}):sub(1, 14) == 'local item_{CHURN_LINES - 1}')
vim.cmd('silent undo')
vim.cmd('redraw')
vim.cmd('silent buffer normal.lua')
vim.cmd('silent bwipeout! churn/buf_{idx:02d}.lua')
assert(#vim.api.nvim_list_bufs() == 1)
vim.cmd('redraw')
""")))


SCENARIOS = {
    "insert_ts": (insert_setup, insert_round),
    "scroll_large": (scroll_setup, scroll_round),
    "search_large": (search_setup, search_round),
    "substitute_20k": (substitute_setup, substitute_round),
    "undo_redo": (undo_setup, undo_round),
    "open_large": (noop, open_large_round),
    "buffer_churn": (noop, churn_round),
    "long_session": (long_session_setup, long_session_round),
}

DEFAULT_SCENARIOS = [name for name in SCENARIOS if name != "long_session"]
SCENARIO_ROUNDS = {"long_session": LONG_SESSION_ROUNDS}
