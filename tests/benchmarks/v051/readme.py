#!/usr/bin/env python3
"""Write the chart and the tables of the README from docs/benchmarks/v051.json.

readme.py          write docs/benchmarks/v051.svg and the generated blocks of README.md
readme.py --check  fail if either differs from the data
"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
DATA = json.loads((ROOT / "docs/benchmarks/v051.json").read_text())
SVG, README = ROOT / "docs/benchmarks/v051.svg", ROOT / "README.md"

GROUPS = {
    "Start": {
        "start_empty": "Without a file",
        "start_2k": "File of 2,000 lines",
        "start_20k": "File of 20,000 lines",
        "start_worktrees": "Git repository with 10 worktrees",
    },
    "Keys and scrolling": {
        "key_normal": "Key in normal mode",
        "key_insert": "Typing a character",
        "scroll": "Scrolling plain text",
        "scroll_ts": "Scrolling Lua with Tree-sitter highlighting",
    },
    "Keys while 20 files change": {
        "busy_key_normal": "Key in normal mode",
        "busy_key_insert": "Typing a character",
    },
    "Opening a large file": {"open_1mb": "1 MB", "open_10mb": "10 MB", "open_50mb": "50 MB"},
    "Commands": {
        "search_300k": "Search in 300,000 lines",
        "sub_300k": "`:%s` in 300,000 lines",
        "yank_put": "Yank and put 500 lines",
        "undo_redo_1k": "Undo and redo 1,000 changes",
        "lsp_complete_3k": "Completion with 3,000 language server entries",
        "quickfix_20k": "Filling and opening a quickfix list of 20,000 entries",
        "term_10mb": "10 MB of output in `:terminal`",
    },
}
CARDS = {
    "start_2k": "Start with a file of 2,000 lines",
    "open_50mb": "Open a file of 50 MB",
    "key_normal": "Key in normal mode",
    "key_insert": "Typing a character",
    "search_300k": "Search in 300,000 lines",
    "sub_300k": ":%s in 300,000 lines",
    "lsp_complete_3k": "Completion with 3,000 entries",
    "term_10mb": "10 MB of output in :terminal",
}


def number(value: float) -> str:
    return f"{value:.0f}" if value >= 99.95 else f"{value:.1f}" if value >= 9.995 else f"{value:.2f}"


def change(row: dict) -> str:
    percent = round((row["new"]["p50"] / row["nvim"]["p50"] - 1) * 100)
    return f"{percent:+d}%".replace("-", "−")


def table(config: str) -> str:
    rows = DATA["configs"][config]
    lines = ["| Milliseconds, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** | v0.5.1 vs Neovim |",
             "| :--- | ---: | ---: | ---: | ---: |"]
    for group, names in GROUPS.items():
        lines.append(f"| **{group}** | | | | |")
        for name, label in names.items():
            row = rows[name]
            lines.append(f"| {label} | {number(row['nvim']['p50'])} | {number(row['v050']['p50'])} "
                         f"| {number(row['new']['p50'])} | {change(row)} |")
    return "\n".join(lines)


def memory() -> str:
    lines = ["| MiB, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** | v0.5.1 vs Neovim |",
             "| :--- | ---: | ---: | ---: | ---: |"]
    for config, label in (("user", "With a large configuration"), ("clean", "Without a configuration")):
        row = DATA["configs"][config]["mem_100_cycles"]
        lines.append(f"| {label} | {number(row['nvim']['p50'])} | {number(row['v050']['p50'])} "
                     f"| {number(row['new']['p50'])} | {change(row)} |")
    return "\n".join(lines)


def load() -> str:
    rows = DATA["configs"]["user"]
    lines = ["| Milliseconds, lower is better | Neovim 0.12.6 | **rust-neovim v0.5.1** |", "| :--- | ---: | ---: |"]
    for name, label in (("busy_key_normal", "Key in normal mode"), ("busy_key_insert", "Typing a character")):
        for part, words in (("p50", "median"), ("p99", "slowest 1%")):
            lines.append(f"| {label}, {words} | {number(rows[name]['nvim'][part])} | {number(rows[name]['new'][part])} |")
    return "\n".join(lines)


def bar(y: int, name: str, value: float, longest: float, css: str) -> str:
    width = max(4.0, 226 * value / longest)
    return (f'<text x="16" y="{y + 11}">{name}</text>'
            f'<path class="{css}" d="M106,{y}h{width - 4:.1f}a4,4 0 0 1 4,4v4a4,4 0 0 1 -4,4h-{width - 4:.1f}z"/>'
            f'<text class="value" x="414" y="{y + 11}">{number(value)} ms</text>')


def svg() -> str:
    rows, cards, spoken = DATA["configs"]["user"], [], []
    for i, (name, title) in enumerate(CARDS.items()):
        new, nvim = rows[name]["new"]["p50"], rows[name]["nvim"]["p50"]
        spoken.append(f"{title}: rust-neovim {number(new)} ms, Neovim {number(nvim)} ms.")
        cards.append(f'<g transform="translate({16 + (i % 2) * 442} {74 + (i // 2) * 106})">'
                     f'<rect class="card" width="430" height="94" rx="8"/>'
                     f'<text class="title" x="16" y="27">{title}</text>'
                     f'<text class="change" x="414" y="27">{change(rows[name])}</text>'
                     + bar(43, "rust-neovim", new, max(new, nvim), "rvim") + bar(67, "Neovim", nvim, max(new, nvim), "nvim") + "</g>")
    height = 74 + (len(CARDS) + 1) // 2 * 106 + 4
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="904" height="{height}" viewBox="0 0 904 {height}" role="img" aria-labelledby="t d">
<!-- GENERATED by tests/benchmarks/v051/readme.py from v051.json -->
<title id="t">rust-neovim v0.5.1 and Neovim 0.12.6 with a large configuration</title>
<desc id="d">Medians, lower is better. {" ".join(spoken)}</desc>
<style>
:root{{--back:#fff;--text:#1f2328;--muted:#59636e;--card:#f6f8fa;--rvim:#257de0;--nvim:#818b98}}
@media(prefers-color-scheme:dark){{:root{{--back:#0d1117;--text:#e6edf3;--muted:#9198a1;--card:#161b22;--rvim:#338ced;--nvim:#768390}}}}
text{{fill:var(--text);font:14px -apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;font-variant-numeric:tabular-nums}}
.head{{font-size:17px;font-weight:600}} .title{{font-size:15px;font-weight:600}}
.note,.change{{fill:var(--muted)}} .value,.change,.right{{text-anchor:end}}
.card{{fill:var(--card)}} .rvim{{fill:var(--rvim)}} .nvim{{fill:var(--nvim)}}
</style>
<rect width="904" height="{height}" rx="10" fill="var(--back)"/>
<text class="head" x="16" y="34">rust-neovim v0.5.1 and Neovim 0.12.6</text>
<text class="note" x="16" y="57">With a large configuration and Tree-sitter highlighting</text>
<text class="note right" x="888" y="57">Median, lower is better</text>
{chr(10).join(cards)}
</svg>
'''


def readme(text: str) -> str:
    for block, body in (("load", load()), ("configured", table("user")), ("clean", table("clean")), ("one_cpu", table("clean_one_cpu")),
                        ("memory", memory())):
        start, end = f"<!-- GENERATED {block}: tests/benchmarks/v051/readme.py -->\n\n", f"\n\n<!-- END {block} -->"
        before, rest = text.split(start)
        text = before + start + body + end + rest.split(end, 1)[1]
    return text


def main() -> int:
    wanted = {SVG: svg(), README: readme(README.read_text(encoding="utf-8"))}
    if "--check" not in sys.argv:
        for path, text in wanted.items():
            path.write_text(text, encoding="utf-8")
        return 0
    stale = [p.name for p, text in wanted.items() if not p.is_file() or p.read_text(encoding="utf-8") != text]
    if stale:
        print(f"FAIL: {', '.join(stale)} differs from docs/benchmarks/v051.json: run tests/benchmarks/v051/readme.py", file=sys.stderr)
    return 1 if stale else 0


if __name__ == "__main__":
    raise SystemExit(main())
