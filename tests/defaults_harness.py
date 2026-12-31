# mode: helper library (startup mode is enforced by callers via lua_env)
# make-test: skip (helper library)
"""Shared binary/runtime setup for the editor regressions."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def resolve_binary(argv: list[str]) -> Path:
    """Binary from `sys.argv`: `--bin PATH` or the first positional
    argument, else `build/reovim/bin/nvim` from `make build`."""
    args = argv[1:]
    if "--bin" in args and args.index("--bin") + 1 < len(args):
        given = args[args.index("--bin") + 1]
    else:
        given = next((a for a in args if not a.startswith("-")), None)
    binary = Path(given) if given else ROOT / "build/reovim/bin/nvim"
    binary = binary.resolve()
    if not binary.is_file():
        raise SystemExit(f"binary not found: {binary} (run `make build` or pass a path)")
    return binary


def upstream_runtime() -> Path:
    return ROOT / "runtime"


def _built_doc_tags() -> Path | None:
    for rel in (
        "build/reovim/runtime/doc/tags",
        "build/reovim-verify/runtime/doc/tags",
        "build/reovim-pgo/runtime/doc/tags",
        "build/stable/runtime/doc/tags",
    ):
        p = ROOT / rel
        if p.is_file():
            return p
    return None


def merged_runtime(td: Path) -> Path:
    """VIMRUNTIME made of symlinks to the repo runtime (plus built doc/tags when present)."""
    merged = td / "vimruntime"
    merged.mkdir()
    rt = upstream_runtime()
    tags = None if (rt / "doc/tags").is_file() else _built_doc_tags()
    for entry in rt.iterdir():
        if entry.name == "doc" and tags is not None:
            doc_dir = merged / "doc"
            doc_dir.mkdir()
            for doc_entry in entry.iterdir():
                (doc_dir / doc_entry.name).symlink_to(doc_entry)
            (doc_dir / "tags").symlink_to(tags)
        else:
            (merged / entry.name).symlink_to(entry)
    return merged


def parse_trace(path: Path) -> list[dict]:
    if not path.is_file():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


# Lua entries that the TUI hits outside the `_defaults` path, each with its tracking item.
# Only exact (entry, detail) pairs are allowed; anything else fails the test.
KNOWN_OUT_OF_SCOPE: dict[tuple[str, str | None], str] = {
    ("nlua_init", None): "unconditional LuaJIT boot (audit: structural cause 1)",
}


def runtime_lua_entries(trace: list[dict]) -> list[dict]:
    """Lua entries not listed in KNOWN_OUT_OF_SCOPE."""
    return [ev for ev in trace if (ev.get("entry"), ev.get("detail")) not in KNOWN_OUT_OF_SCOPE]
