#!/usr/bin/env python3
"""Two-stage deterministic PGO + macOS `-Wl,-order_file` build driver (`make build-pgo`).

Generates profile data and hot-function ordering on the fly from source using
deterministic `--clean` training workloads (zero dependency on user dotfiles,
no committed `.profdata` or fragile mangled symbol lists).
"""

from __future__ import annotations

import argparse
import bisect
import fcntl
import os
from pathlib import Path
import pty
import re
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BUILD_DIR = ROOT / "build" / "reovim-pgo"
DEFAULT_PGO_DIR = ROOT / "build" / "pgo"
DEFAULT_MATCH_WARN_THRESHOLD = 0.60
DEFAULT_PTY_TIMEOUT_SECS = 90.0


def resolve_pty_timeout(cli_value: float | None, env_value: str | None) -> float:
    """Resolve PTY training timeout from CLI flag, non-empty env var, or default."""
    if cli_value is not None:
        timeout = cli_value
    elif env_value is not None and env_value.strip() != "":
        try:
            timeout = float(env_value)
        except ValueError as err:
            raise ValueError(
                f"Invalid REOVIM_PGO_PTY_TIMEOUT={env_value!r}: expected positive number"
            ) from err
    else:
        timeout = DEFAULT_PTY_TIMEOUT_SECS
    if timeout <= 0:
        raise ValueError(f"PTY timeout must be positive, got {timeout}")
    return timeout


def validate_isolated_build_dir(build_dir: Path, repo_root: Path = ROOT) -> Path:
    """Ensure PGO build output never overwrites the standard `build/reovim` directory."""
    resolved = build_dir.resolve()
    standard = (repo_root / "build" / "reovim").resolve()
    if resolved == standard or standard in resolved.parents:
        raise ValueError(
            f"PGO build directory ({resolved}) must not be or reside inside "
            f"the standard build directory ({standard})."
        )
    return resolved

PTY_TRAIN_DRIVER = r'''
function! PgoTrainReady(timer) abort
  redraw!
  for i in range(1, 600)
    normal! j
  endfor
  for i in range(1, 150)
    execute "normal! \<C-e>"
    redraw
  endfor
  for i in range(1, 50)
    execute "normal! \<C-y>"
    redraw
  endfor
  for i in range(1, 100)
    call setline(i, getline(i) . '_x')
  endfor
  let g:pgo_step = 0
  call timer_start(0, function('PgoTrainLoop'))
endfunction
function! PgoTrainLoop(timer) abort
  let g:pgo_step += 1
  if g:pgo_step < 100
    call timer_start(0, function('PgoTrainLoop'))
    return
  endif
  qall!
endfunction
autocmd VimEnter * call timer_start(50, function('PgoTrainReady'))
'''

HEADLESS_TRAIN_LUA = r'''
-- 1) Regex count, search, substitute, undo on 20K Unicode lines
for _ = 1, 3 do
  vim.cmd([[silent! %s/\vvalue_(\d+)/val_\1/gn]])
end
for _ = 1, 150 do
  vim.fn.search([[\vvalue_\d+.*payload_text]], 'w')
end
for _ = 1, 2 do
  vim.cmd([[silent! %s/\vvalue_(\d+)/val_\1/g]])
  vim.cmd('silent! undo')
end

-- 2) Extmarks / namespace churn
local api = vim.api
local ns = api.nvim_create_namespace('pgo_train_ns')
for i = 0, 999 do
  api.nvim_buf_set_extmark(0, ns, i * 10, 0, {
    end_row = i * 10,
    end_col = 8,
    virt_text = {{'  // mark_' .. i, 'Comment'}},
  })
end
api.nvim_buf_clear_namespace(0, ns, 0, -1)

-- 3) JSON / Msgpack serialization & Vimscript/Lua API roundtrip
local payload = { items = {}, flag = true, title = '한글🙂' }
for i = 1, 200 do
  payload.items[i] = { id = i, name = 'item_' .. i }
end
local encoded = vim.json.encode(payload)
local _ = vim.json.decode(encoded)
local mp = vim.mpack.encode(payload)
local _ = vim.mpack.decode(mp)

-- 4) Multi-buffer open / edit / bwipeout!
local batch_dir = vim.env.PGO_BATCH_DIR
if batch_dir and batch_dir ~= '' then
  for idx = 1, 30 do
    local p = string.format('%s/buf_%02d.lua', batch_dir, idx)
    vim.cmd('silent edit ' .. vim.fn.fnameescape(p))
    api.nvim_buf_set_lines(0, 0, 1, false, {'-- touched ' .. idx})
  end
  for _, b in ipairs(api.nvim_list_bufs()) do
    if api.nvim_buf_is_valid(b) and b ~= 1 then
      pcall(api.nvim_buf_delete, b, { force = true })
    end
  end
end

-- 5) :terminal bulk output (ASCII runs, SGR colors, UTF-8, wrapping, scrollback)
do
  local tbuf = api.nvim_create_buf(false, true)
  api.nvim_set_current_buf(tbuf)
  local chan = api.nvim_open_term(tbuf, {})
  local chunk_lines = {}
  for i = 1, 200 do
    if i % 8 == 0 then
      chunk_lines[i] = string.format('\27[32m[ok]\27[0m 한글🙂 line_%04d e\204\129 payload_text_0123456789\r\n', i)
    else
      chunk_lines[i] = string.format('Compiling module_%04d: plain ascii output line with enough columns to wrap cleanly 0123456789\r\n', i)
    end
  end
  local chunk = table.concat(chunk_lines)
  for _ = 1, 20 do
    api.nvim_chan_send(chan, chunk)
  end
  vim.wait(100, function() return false end)
  vim.cmd('redraw!')
  pcall(api.nvim_buf_delete, tbuf, { force = true })
end

vim.cmd('qall!')
'''


def parse_llvm_major(version_text: str) -> tuple[int, str]:
    """Extract (major_version, full_version) from `rustc -vV` or `llvm-profdata --version`."""
    m = re.search(r"LLVM version:?\s+(\d+(?:\.\d+)*)", version_text)
    if not m:
        raise RuntimeError(f"Could not parse LLVM version from output:\n{version_text.strip()}")
    full = m.group(1)
    major = int(full.split(".")[0])
    return major, full


def check_llvm_version_match(
    rustc_version_text: str, profdata_version_text: str
) -> tuple[int, str, str]:
    """Validate that rustc and llvm-profdata share the same LLVM major version."""
    rustc_major, rustc_full = parse_llvm_major(rustc_version_text)
    prof_major, prof_full = parse_llvm_major(profdata_version_text)
    if rustc_major != prof_major:
        raise RuntimeError(
            f"LLVM version mismatch: rustc uses LLVM {rustc_full} (major {rustc_major}), "
            f"but llvm-profdata is LLVM {prof_full} (major {prof_major}). "
            f"Install matching `rustup component add llvm-tools` or set LLVM_PROFDATA."
        )
    return rustc_major, rustc_full, prof_full


def parse_profdata_counts(show_output: str) -> tuple[int, list[tuple[int, str]]]:
    """Parse `llvm-profdata show --all-functions --counts` output.

    Returns (total_functions, executed_functions) where executed_functions is a list
    of (max_block_count, raw_function_name) for functions with count > 0.
    """
    total = 0
    executed: list[tuple[int, str]] = []
    cur_name: str | None = None
    for line in show_output.splitlines():
        m = re.match(r"^\s{2}(\S+):$", line)
        if m:
            cur_name = m.group(1)
            total += 1
            continue
        m_cnt = re.match(r"^\s+Block counts:\s+\[([^\]]*)\]", line)
        if m_cnt and cur_name is not None:
            nums = [int(x.strip()) for x in m_cnt.group(1).split(",") if x.strip()]
            cnt = max(nums) if nums else 0
            if cnt > 0:
                executed.append((cnt, cur_name))
            cur_name = None
    return total, executed


def rustc_host(rustc_version_text: str) -> str:
    """Return the `host:` triple from `rustc -vV` output."""
    for line in rustc_version_text.splitlines():
        if line.startswith("host:"):
            return line.split(":", 1)[1].strip()
    raise RuntimeError("rustc -vV printed no host line")


def stage1_cc_env(env: dict[str, str], host: str) -> dict[str, str]:
    """Keep C sources built by cc-rs out of the stage 1 instrumentation.

    cc-rs turns the inherited `-Cprofile-generate` into `-fprofile-generate`, so the
    system clang emits profile records in its own LLVM layout, which rustc's profile
    runtime misreads at exit (SIGSEGV in `initializeValueProfRuntimeRecord`).
    cc-rs appends `CFLAGS_<target>` last, so `-fno-profile-generate` there wins.
    """
    key = f"CFLAGS_{host.replace('-', '_')}"
    return {key: f"{env.get(key, '')} -fno-profile-generate".strip()}


def msgpack_encode(obj: object) -> bytes:
    """Encode the small subset of msgpack the embed training sends."""
    if obj is True or obj is False:
        return b"\xc3" if obj else b"\xc2"
    if isinstance(obj, int):
        if 0 <= obj < 0x80:
            return bytes([obj])
        if 0 <= obj < 0x10000:
            return b"\xcd" + obj.to_bytes(2, "big")
        raise ValueError(obj)
    if isinstance(obj, str):
        raw = obj.encode()
        if len(raw) < 32:
            return bytes([0xA0 | len(raw)]) + raw
        if len(raw) < 256:
            return b"\xd9" + bytes([len(raw)]) + raw
        raise ValueError(obj)
    if isinstance(obj, list) and len(obj) < 16:
        return bytes([0x90 | len(obj)]) + b"".join(msgpack_encode(x) for x in obj)
    if isinstance(obj, dict) and len(obj) < 16:
        return bytes([0x80 | len(obj)]) + b"".join(
            msgpack_encode(k) + msgpack_encode(v) for k, v in obj.items()
        )
    raise ValueError(obj)


def startup_first_order(startup: list[str], ordered: list[str]) -> list[str]:
    """Put the startup-path functions first, then the rest in their trained order."""
    first = set(startup)
    return startup + [sym for sym in ordered if sym not in first]


def text_symbols_at(pcs: list[int], map_text: str) -> list[str]:
    """Map addresses to the ld64 link-map `__text` symbols that contain them, first touch first."""
    text_lo = text_hi = 0
    symbols: list[tuple[int, int, str]] = []
    in_symbols = False
    for line in map_text.splitlines():
        if line.startswith("# Symbols"):
            in_symbols = True
            continue
        if line.startswith("#"):
            continue
        if not in_symbols:
            m = re.match(r"0x([0-9A-Fa-f]+)\t0x([0-9A-Fa-f]+)\t__TEXT\t__text$", line)
            if m:
                text_lo = int(m.group(1), 16)
                text_hi = text_lo + int(m.group(2), 16)
            continue
        m = re.match(r"0x([0-9A-Fa-f]+)\t0x([0-9A-Fa-f]+)\t\[\s*\d+\] (.+)$", line)
        if m:
            addr, size = int(m.group(1), 16), int(m.group(2), 16)
            if size and text_lo <= addr < text_hi:
                symbols.append((addr, size, m.group(3).strip()))
    symbols.sort()
    starts = [s[0] for s in symbols]
    seen: list[str] = []
    for pc in pcs:
        i = bisect.bisect_right(starts, pc) - 1
        if i >= 0 and pc < symbols[i][0] + symbols[i][1] and symbols[i][2] not in seen:
            seen.append(symbols[i][2])
    return seen


def untraced_startup_symbols(traced: list[str], order: list[str], startup_count: int) -> list[str]:
    """Traced symbols not yet in the startup head, first touch first, each once."""
    head = set(order[:startup_count])
    out: list[str] = []
    for sym in traced:
        if sym not in head and sym not in out:
            out.append(sym)
    return out


def insert_after_startup(order: list[str], startup_count: int, extra: list[str]) -> list[str]:
    """Put `extra` right after the first `startup_count` lines; a symbol keeps its first place."""
    head = order[:startup_count]
    placed = set(head)
    middle = [sym for sym in extra if sym not in placed]
    placed.update(middle)
    return head + middle + [sym for sym in order[startup_count:] if sym not in placed]


def compile_text_tracer(out_dir: Path) -> Path:
    """Build `scripts/pgo_text_trace.c` into a dylib for stage 3c."""
    dylib = out_dir / "pgo_text_trace.dylib"
    subprocess.run(
        ["xcrun", "clang", "-O2", "-dynamiclib", str(ROOT / "scripts" / "pgo_text_trace.c"), "-o", str(dylib)],
        check=True,
    )
    return dylib


def text_trace_env(tracer: Path, out: Path) -> dict[str, str]:
    return {"DYLD_INSERT_LIBRARIES": str(tracer), "PGO_TRACE_OUT": str(out)}


def read_trace_pcs(path: Path) -> list[int]:
    return [int(line, 16) for line in path.read_text().split()] if path.is_file() else []


def run_embed_startup_training(
    binary: Path,
    runtime_dir: Path,
    profile_dir: Path,
    timeout_secs: float,
    extra_env: dict[str, str] | None = None,
) -> None:
    """Run the vanilla UI startup (`--embed --clean` + `nvim_ui_attach`) once.

    Its profile goes to `profile_dir` so the order file can list these functions first.
    """
    with tempfile.TemporaryDirectory(prefix="reovim-pgo-embed-") as td:
        env = {
            **os.environ,
            "HOME": td,
            "VIMRUNTIME": str(runtime_dir),
            "LLVM_PROFILE_FILE": str(profile_dir / "startup-%p.profraw"),
            **(extra_env or {}),
        }
        proc = subprocess.Popen(
            [str(binary), "--embed", "--clean", "-i", "NONE", "-n"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            env=env,
            cwd=td,
        )
        assert proc.stdin is not None and proc.stdout is not None
        proc.stdin.write(msgpack_encode([0, 1, "nvim_ui_attach", [80, 24, {"ext_linegrid": True}]]))
        proc.stdin.flush()
        deadline = time.monotonic() + 1.0
        while time.monotonic() < deadline:
            if select.select([proc.stdout], [], [], 0.05)[0] and not os.read(proc.stdout.fileno(), 65536):
                break
        proc.stdin.write(msgpack_encode([0, 2, "nvim_command", ["qa!"]]))
        proc.stdin.close()
        try:
            while os.read(proc.stdout.fileno(), 65536):
                pass
            proc.wait(timeout=timeout_secs)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
            raise TimeoutError("PGO embed startup training timed out")
        if proc.returncode != 0:
            raise RuntimeError(f"PGO embed startup training failed ({proc.returncode})")


def generate_order_file_lines(
    executed: list[tuple[int, str]], darwin: bool = True
) -> list[str]:
    """Sort executed functions hottest-first, normalize symbol names, and deduplicate."""
    ordered: list[str] = []
    seen: set[str] = set()
    for _cnt, raw_name in sorted(executed, key=lambda item: (-item[0], item[1])):
        sym = raw_name.split(";")[-1].split(":")[-1]
        if darwin:
            sym = "_" + sym
        if sym and sym not in seen:
            seen.add(sym)
            ordered.append(sym)
    return ordered


def compute_order_match_rate(
    order_symbols: list[str],
    binary_symbols: set[str],
    warn_threshold: float = DEFAULT_MATCH_WARN_THRESHOLD,
) -> tuple[int, int, float, bool]:
    """Compute how many symbols in order_file matched symbols in the linked binary.

    Returns (matched_count, total_order_symbols, rate, below_threshold).
    """
    total = len(order_symbols)
    if total == 0:
        return 0, 0, 0.0, True
    matched = sum(1 for sym in order_symbols if sym in binary_symbols)
    rate = matched / total
    return matched, total, rate, rate < warn_threshold


def verify_order_match_rate(
    order_symbols: list[str],
    binary_symbols: set[str],
    min_threshold: float = DEFAULT_MATCH_WARN_THRESHOLD,
    allow_low_match: bool = False,
) -> tuple[int, int, float, bool]:
    """Verify that order_file symbol match rate meets `min_threshold`.

    Raises RuntimeError when the match rate falls below `min_threshold` unless
    `allow_low_match` is True.
    """
    matched, total, rate, below = compute_order_match_rate(
        order_symbols, binary_symbols, warn_threshold=min_threshold
    )
    if below and not allow_low_match:
        raise RuntimeError(
            f"order_file symbol match rate {rate * 100:.1f}% ({matched}/{total}) is below "
            f"{min_threshold * 100:.0f}% gate (check crate disambiguator / Cargo feature "
            f"parity between Stage 1 and Stage 3 / symbol stripping)."
        )
    return matched, total, rate, below


def compose_rvi_cargo_args() -> list[str]:
    """Stage 1 / Stage 3b `cargo build -p rvi` args matching CMake's `reovim-core` features.

    Keeping Stage 1's `reovim-core` feature set identical to Stage 3's CMake invocation
    ensures Rust's crate disambiguator hash (`Cs...`) matches between `order_file.txt`
    and `libreovim_core.a`.
    """
    return ["cargo", "build", "--offline", "--locked", "--release", "-p", "rvi"]


def find_llvm_profdata(rustc_version_text: str) -> tuple[Path, str]:
    """Locate an `llvm-profdata` matching rustc's LLVM major version.

    Search order:
      1. LLVM_PROFDATA environment variable
      2. rustup llvm-tools inside `rustc --print sysroot`
      3. Homebrew LLVM (`/opt/homebrew/opt/llvm@<major>` / `/opt/homebrew/opt/llvm`)
      4. `llvm-profdata` on PATH
      5. macOS `xcrun --find llvm-profdata`
    """
    rustc_major, rustc_full = parse_llvm_major(rustc_version_text)
    candidates: list[Path] = []

    env_override = os.environ.get("LLVM_PROFDATA")
    if env_override:
        cand = Path(env_override)
        if not cand.is_file():
            raise RuntimeError(
                f"LLVM_PROFDATA={env_override!r} does not exist or is not a file."
            )
        try:
            ver_out = subprocess.check_output(
                [str(cand), "--version"], text=True, stderr=subprocess.STDOUT
            )
        except (OSError, subprocess.CalledProcessError) as err:
            raise RuntimeError(
                f"LLVM_PROFDATA={env_override!r} failed to execute: {err}"
            ) from err
        _major, _rf, prof_full = check_llvm_version_match(rustc_version_text, ver_out)
        return cand, prof_full

    try:
        sysroot = Path(
            subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
        )
        for p in sorted(sysroot.rglob("llvm-profdata")):
            if p.is_file() and os.access(p, os.X_OK):
                candidates.append(p)
    except (OSError, subprocess.CalledProcessError):
        pass

    for hb in (
        Path(f"/opt/homebrew/opt/llvm@{rustc_major}/bin/llvm-profdata"),
        Path("/opt/homebrew/opt/llvm/bin/llvm-profdata"),
        Path(f"/usr/local/opt/llvm@{rustc_major}/bin/llvm-profdata"),
        Path("/usr/local/opt/llvm/bin/llvm-profdata"),
    ):
        if hb.is_file() and hb not in candidates:
            candidates.append(hb)

    for exe_name in (f"llvm-profdata-{rustc_major}", "llvm-profdata"):
        path_hit = shutil.which(exe_name)
        if path_hit:
            p = Path(path_hit)
            if p not in candidates:
                candidates.append(p)

    if sys.platform == "darwin":
        try:
            xc = Path(
                subprocess.check_output(["xcrun", "--find", "llvm-profdata"], text=True).strip()
            )
            if xc.is_file() and xc not in candidates:
                candidates.append(xc)
        except (OSError, subprocess.CalledProcessError):
            pass

    mismatches: list[str] = []
    for cand in candidates:
        if not cand.is_file():
            continue
        try:
            ver_out = subprocess.check_output([str(cand), "--version"], text=True, stderr=subprocess.STDOUT)
            _major, _rf, prof_full = check_llvm_version_match(rustc_version_text, ver_out)
            return cand, prof_full
        except RuntimeError as err:
            mismatches.append(f"  - {cand}: {err}")
        except (OSError, subprocess.CalledProcessError):
            continue

    detail = "\n".join(mismatches) if mismatches else "  (no llvm-profdata executable found)"
    raise RuntimeError(
        f"No llvm-profdata matching rustc LLVM {rustc_full} (major {rustc_major}) was found.\n"
        f"Checked candidates:\n{detail}\n"
        f"Install matching `rustup component add llvm-tools` or LLVM {rustc_major}, "
        f"or set LLVM_PROFDATA=/path/to/llvm-profdata."
    )


def _run_pty_training(
    binary: Path,
    runtime_dir: Path,
    fixture: Path,
    driver: Path,
    wd: Path,
    timeout_secs: float = DEFAULT_PTY_TIMEOUT_SECS,
) -> None:
    env = {
        **os.environ,
        "HOME": str(wd),
        "VIMRUNTIME": str(runtime_dir),
        "TERM": "xterm-256color",
    }
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    proc = subprocess.Popen(
        [str(binary), "--clean", "-i", "NONE", "-n", "-S", str(driver), str(fixture)],
        stdin=slave,
        stdout=slave,
        stderr=slave,
        env=env,
        cwd=fixture.parent,
        close_fds=True,
    )
    os.close(slave)
    try:
        deadline = time.monotonic() + timeout_secs
        while time.monotonic() < deadline:
            if select.select([master], [], [], 0.05)[0]:
                try:
                    os.read(master, 65536)
                except OSError:
                    break
            if proc.poll() is not None:
                break
        if proc.poll() is None:
            proc.kill()
            proc.wait()
            raise TimeoutError(
                f"PGO PTY training timed out after {timeout_secs:.0f}s on {fixture.name}"
            )
        if proc.returncode != 0:
            raise RuntimeError(f"PGO PTY training failed ({proc.returncode}) on {fixture.name}")
    finally:
        os.close(master)


def run_deterministic_training(
    binary: Path,
    runtime_dir: Path,
    pty_timeout: float = DEFAULT_PTY_TIMEOUT_SECS,
) -> None:
    """Run deterministic `--clean` training scenarios with zero user-dotfile dependency."""
    with tempfile.TemporaryDirectory(prefix="reovim-pgo-train-") as td:
        tmp = Path(td)
        driver = tmp / "pty_train.vim"
        driver.write_text(PTY_TRAIN_DRIVER)
        headless_lua = tmp / "headless_train.lua"
        headless_lua.write_text(HEADLESS_TRAIN_LUA)

        fixtures = {
            "python_2k.py": "".join(f"value_{i} = {i}\n" for i in range(2000)),
            "unicode_2k.lua": "".join(f'local 항목_{i} = "한글🙂 테스트 {i} payload"\n' for i in range(2000)),
            "large_60k.py": "".join(f"value_{i} = {i}\n" for i in range(60000)),
        }
        for name, content in fixtures.items():
            fp = tmp / name
            fp.write_text(content)
            wd = tmp / f"wd_{name}"
            wd.mkdir()
            _run_pty_training(binary, runtime_dir, fp, driver, wd, timeout_secs=pty_timeout)
            print(f"[pgo-train] PTY --clean {name}: OK", flush=True)

        f20k = tmp / "medium20k.lua"
        f20k.write_text(
            "".join(f'local value_{i} = "한글🙂 {i} payload_text"\n' for i in range(20000))
        )
        batch_dir = tmp / "batch"
        batch_dir.mkdir()
        for idx in range(1, 31):
            (batch_dir / f"buf_{idx:02d}.lua").write_text(
                "".join(f'local b{idx}_v{j} = "한글🙂 {idx}:{j}"\n' for j in range(300))
            )
        env = {
            **os.environ,
            "HOME": str(tmp),
            "VIMRUNTIME": str(runtime_dir),
            "PGO_BATCH_DIR": str(batch_dir),
        }
        subprocess.run(
            [
                str(binary),
                "--headless",
                "--clean",
                "-i",
                "NONE",
                "-n",
                str(f20k),
                "-S",
                str(headless_lua),
            ],
            env=env,
            timeout=max(pty_timeout, 120.0),
            check=True,
        )
        print("[pgo-train] Headless --clean 20K regex/extmark/json/mpack/30-bufs/terminal: OK", flush=True)


def parse_ld64_link_map_symbols(map_text: str) -> set[str]:
    """Parse live symbol names from Apple ld64 `-Wl,-map` output (before `-Wl,-x` strip)."""
    syms: set[str] = set()
    in_symbols = False
    for line in map_text.splitlines():
        if line.startswith("# Symbols:"):
            in_symbols = True
            continue
        if line.startswith("# Dead Stripped Symbols:"):
            break
        if in_symbols and line.startswith("0x") and "]" in line:
            sym = line.split("]", 1)[1].strip()
            if sym:
                syms.add(sym)
    return syms


def compose_linker_flags(
    platform: str,
    order_file: Path | None = None,
    link_map: Path | None = None,
    extra_linker_flags: str = "",
) -> str:
    """Build CMAKE_EXE_LINKER_FLAGS for Stage 0 or Stage 3 on a given platform."""
    parts: list[str] = []
    if platform == "darwin":
        parts.append("-Wl,-dead_strip -Wl,-x")
        if order_file is not None:
            parts.append(f"-Wl,-order_file,{order_file}")
        if link_map is not None:
            parts.append(f"-Wl,-map,{link_map}")
    elif platform.startswith("linux"):
        parts.append("-Wl,--gc-sections")
    if extra_linker_flags.strip():
        parts.append(extra_linker_flags.strip())
    return " ".join(parts)


def compose_cargo_link_args(
    platform: str,
    order_file: Path | None = None,
    link_map: Path | None = None,
    extra_linker_flags: str = "",
) -> list[str]:
    """Build `-Clink-arg=...` RUSTFLAGS entries for pure-Cargo Stage 3 builds."""
    args: list[str] = []
    if platform == "darwin":
        if order_file is not None:
            args.append(f"-Clink-arg=-Wl,-order_file,{order_file}")
        if link_map is not None:
            args.append(f"-Clink-arg=-Wl,-map,{link_map}")
    for flag in extra_linker_flags.split():
        args.append(f"-Clink-arg={flag}")
    return args


def _stage_pgo_outputs(
    pgo_build_dir: Path,
    cargo_target_dir: Path,
    prefix_path: Path,
    copy_aux: bool = True,
) -> Path:
    """Copy PGO-built rvi/rvim-pty-helper and bundled parser/jit assets into `pgo_build_dir`."""
    bin_dir = pgo_build_dir / "bin"
    bin_dir.mkdir(parents=True, exist_ok=True)
    final_nvim = bin_dir / "nvim"
    shutil.copy2(cargo_target_dir / "release" / "rvi", final_nvim)
    pty_src = cargo_target_dir / "release" / "rvim-pty-helper"
    if pty_src.is_file():
        shutil.copy2(pty_src, bin_dir / "rvim-pty-helper")
    if copy_aux:
        parser_src = prefix_path / "lib" / "nvim" / "parser"
        if parser_src.is_dir():
            parser_dst = pgo_build_dir / "lib" / "nvim" / "parser"
            parser_dst.mkdir(parents=True, exist_ok=True)
            shutil.copytree(parser_src, parser_dst, dirs_exist_ok=True)
        jit_src = prefix_path / "share" / "luajit-2.1" / "jit"
        if jit_src.is_dir():
            jit_dst = pgo_build_dir / "runtime" / "lua" / "jit"
            jit_dst.mkdir(parents=True, exist_ok=True)
            shutil.copytree(jit_src, jit_dst, dirs_exist_ok=True)
    return final_nvim


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--build-dir",
        type=Path,
        default=DEFAULT_BUILD_DIR,
        help="Isolated CMake build directory for PGO output (default: build/reovim-pgo).",
    )
    parser.add_argument(
        "--pgo-dir",
        type=Path,
        default=DEFAULT_PGO_DIR,
        help="Directory for temporary .profraw, merged.profdata, and order_file.txt",
    )
    parser.add_argument(
        "--rvi-bin",
        action="store_true",
        help="Also rebuild standalone PGO `rvi` under `<pgo-dir>/cargo-target/release/rvi`.",
    )
    parser.add_argument(
        "--prefix-path",
        type=str,
        default=None,
        help="Dependency prefix path (default: $PREFIX_PATH or /opt/homebrew).",
    )
    parser.add_argument(
        "--install-prefix",
        type=str,
        default=None,
        help="Optional CMAKE_INSTALL_PREFIX (e.g. /usr for portable packaging).",
    )
    parser.add_argument(
        "--install-libdir",
        type=str,
        default=None,
        help="Optional CMAKE_INSTALL_LIBDIR (e.g. lib for portable packaging).",
    )
    parser.add_argument(
        "--warn-threshold",
        type=float,
        default=DEFAULT_MATCH_WARN_THRESHOLD,
        help="Fail build if order_file symbol match rate falls below this fraction (default: 0.60).",
    )
    parser.add_argument(
        "--allow-low-order-match",
        action="store_true",
        help="Warn instead of failing when order_file symbol match rate falls below --warn-threshold.",
    )
    parser.add_argument(
        "--extra-linker-flags",
        type=str,
        default="",
        help="Additional flags appended to CMAKE_EXE_LINKER_FLAGS (e.g. -Wl,--enable-new-dtags).",
    )
    parser.add_argument(
        "--cmake-arg",
        action="append",
        default=[],
        help="Extra CMake configure argument (repeatable; use --cmake-arg=-D... for leading dashes).",
    )
    parser.add_argument(
        "--pty-timeout",
        type=float,
        default=None,
        help=(
            f"Per-fixture PTY training timeout in seconds "
            f"(default: REOVIM_PGO_PTY_TIMEOUT or {DEFAULT_PTY_TIMEOUT_SECS:.0f})."
        ),
    )
    args = parser.parse_args()
    pty_timeout = resolve_pty_timeout(args.pty_timeout, os.environ.get("REOVIM_PGO_PTY_TIMEOUT"))

    pgo_build_dir = validate_isolated_build_dir(args.build_dir, ROOT)
    prefix_path = args.prefix_path or os.environ.get(
        "REOVIM_DEPS_PREFIX",
        os.environ.get("PREFIX_PATH", str(ROOT / "build" / "deps" / "usr")),
    )
    prefix_dir = Path(prefix_path).resolve()

    rustc_ver = subprocess.check_output(["rustc", "-vV"], text=True)
    llvm_profdata, prof_ver = find_llvm_profdata(rustc_ver)
    _major, rustc_llvm_ver = parse_llvm_major(rustc_ver)
    print(
        f"[pgo] rustc LLVM {rustc_llvm_ver} == llvm-profdata {prof_ver} ({llvm_profdata})",
        flush=True,
    )

    pgo_dir = args.pgo_dir.resolve()
    profraw_dir = pgo_dir / "profraw"
    cargo_target_dir = pgo_dir / "cargo-target"
    if profraw_dir.exists():
        shutil.rmtree(profraw_dir)
    profraw_dir.mkdir(parents=True, exist_ok=True)
    merged_profdata = pgo_dir / "merged.profdata"
    order_file = pgo_dir / "order_file.txt"
    runtime_dir = ROOT / "runtime"

    rvi_cargo_cmd = compose_rvi_cargo_args()
    print(
        f"[pgo] Stage 1: building instrumented rvi (-Cprofile-generate): "
        f"{' '.join(rvi_cargo_cmd)}...",
        flush=True,
    )
    gen_env = {
        **os.environ,
        "REOVIM_DEPS_PREFIX": str(prefix_dir),
        "PREFIX_PATH": str(prefix_dir),
        "CARGO_TARGET_DIR": str(cargo_target_dir),
        "RUSTFLAGS": f"{os.environ.get('RUSTFLAGS', '')} -Cprofile-generate={profraw_dir}".strip(),
        **stage1_cc_env(dict(os.environ), rustc_host(rustc_ver)),
    }
    subprocess.run(
        rvi_cargo_cmd,
        cwd=ROOT,
        env=gen_env,
        check=True,
    )

    # Stage 2: Copy instrumented rvi into pgo_dir/train/bin next to prefix_dir/lib
    # so bundled Treesitter parsers (e.g. lua.so) resolve during --clean training.
    train_bin_dir = pgo_dir / "train" / "bin"
    train_bin_dir.mkdir(parents=True, exist_ok=True)
    train_bin = train_bin_dir / "rvi"
    shutil.copy2(cargo_target_dir / "release" / "rvi", train_bin)
    train_lib = pgo_dir / "train" / "lib"
    src_lib = prefix_dir / "lib"
    if src_lib.is_dir():
        if train_lib.is_symlink() or train_lib.exists():
            if train_lib.is_symlink() or train_lib.is_file():
                train_lib.unlink()
            else:
                shutil.rmtree(train_lib)
        train_lib.symlink_to(src_lib)

    # Clear any profraw files emitted by build scripts (`build.rs`) during Stage 1
    # so only Stage 2 runtime training profiles enter `merged.profdata` and `order_file.txt`.
    for stale in profraw_dir.glob("*.profraw"):
        stale.unlink()

    print("[pgo] Stage 2: running deterministic --clean training workload...", flush=True)
    run_deterministic_training(train_bin, runtime_dir, pty_timeout=pty_timeout)
    startup_dir = pgo_dir / "startup-profraw"
    if startup_dir.exists():
        shutil.rmtree(startup_dir)
    startup_dir.mkdir(parents=True)
    run_embed_startup_training(train_bin, runtime_dir, startup_dir, pty_timeout)
    print("[pgo-train] Embed --clean nvim_ui_attach startup: OK", flush=True)
    startup_raws = sorted(startup_dir.glob("*.profraw"))
    if not startup_raws:
        raise RuntimeError(f"No startup .profraw files generated in {startup_dir}")

    profraws = sorted(profraw_dir.glob("*.profraw")) + startup_raws
    if not profraws:
        raise RuntimeError(f"No .profraw files generated in {profraw_dir}")

    subprocess.run(
        [str(llvm_profdata), "merge", "-o", str(merged_profdata), *[str(p) for p in profraws]],
        check=True,
    )
    print(f"[pgo] Merged {len(profraws)} profraw files -> {merged_profdata}", flush=True)

    # Extract order_file
    show_out = subprocess.check_output(
        [str(llvm_profdata), "show", "--all-functions", "--counts", str(merged_profdata)],
        text=True,
    )
    total_fns, executed = parse_profdata_counts(show_out)
    startup_profdata = pgo_dir / "startup.profdata"
    subprocess.run(
        [str(llvm_profdata), "merge", "-o", str(startup_profdata), *[str(p) for p in startup_raws]],
        check=True,
    )
    startup_show = subprocess.check_output(
        [str(llvm_profdata), "show", "--all-functions", "--counts", str(startup_profdata)],
        text=True,
    )
    darwin = sys.platform == "darwin"
    startup_lines = generate_order_file_lines(parse_profdata_counts(startup_show)[1], darwin=darwin)
    order_lines = startup_first_order(
        startup_lines, generate_order_file_lines(executed, darwin=darwin)
    )
    print(f"[pgo] Startup path first: {len(startup_lines)} functions", flush=True)
    order_file.write_text("\n".join(order_lines) + "\n")
    print(
        f"[pgo] Extracted {len(order_lines)}/{total_fns} executed functions "
        f"({len(order_lines) / max(1, total_fns) * 100:.1f}%) -> {order_file}",
        flush=True,
    )

    # Stage 3: Pure-Cargo rebuild of rvi + rvim-pty-helper with -Cprofile-use (+ -Wl,-order_file on macOS)
    link_map = pgo_dir / "link.map"
    link_args = compose_cargo_link_args(
        sys.platform,
        order_file=order_file if darwin else None,
        link_map=link_map if darwin else None,
        extra_linker_flags=args.extra_linker_flags,
    )
    use_rustflags = " ".join(
        part
        for part in [
            os.environ.get("RUSTFLAGS", "").strip(),
            f"-Cprofile-use={merged_profdata}",
            *link_args,
        ]
        if part
    )
    use_env = {
        **os.environ,
        "REOVIM_DEPS_PREFIX": str(prefix_dir),
        "PREFIX_PATH": str(prefix_dir),
        "CARGO_TARGET_DIR": str(cargo_target_dir),
        "RUSTFLAGS": use_rustflags,
    }

    print(f"[pgo] Stage 3: building PGO-optimized {pgo_build_dir / 'bin' / 'nvim'}...", flush=True)
    subprocess.run(
        rvi_cargo_cmd,
        cwd=ROOT,
        env=use_env,
        check=True,
    )
    # Build rvim-pty-helper separately without rvi's -Wl,-map / -Wl,-order_file flags.
    pty_env = {
        **os.environ,
        "REOVIM_DEPS_PREFIX": str(prefix_dir),
        "PREFIX_PATH": str(prefix_dir),
        "CARGO_TARGET_DIR": str(cargo_target_dir),
    }
    subprocess.run(
        ["cargo", "build", "--offline", "--locked", "--release", "-p", "rvim-pty-helper"],
        cwd=ROOT,
        env=pty_env,
        check=True,
    )
    final_nvim = _stage_pgo_outputs(pgo_build_dir, cargo_target_dir, prefix_dir, copy_aux=True)

    # Stage 3c (macOS): C (mimalloc, libuv) and precompiled std/core code have no PGO
    # counters, so the order file misses them and their startup pages sit scattered in
    # `__text`. Trace the vanilla UI startup, list the missing functions right after the
    # startup block and relink; each relink can expose functions that shared a page.
    if darwin and link_map.is_file():
        tracer = compile_text_tracer(pgo_dir)
        trace_out = pgo_dir / "text-trace.txt"
        traced_end = len(startup_lines)
        for trace_round in range(1, 5):
            trace_out.unlink(missing_ok=True)
            with tempfile.TemporaryDirectory(prefix="reovim-pgo-trace-") as td:
                run_embed_startup_training(
                    final_nvim, runtime_dir, Path(td), pty_timeout,
                    extra_env=text_trace_env(tracer, trace_out),
                )
            extra = untraced_startup_symbols(
                text_symbols_at(read_trace_pcs(trace_out), link_map.read_text(errors="replace")),
                order_lines,
                traced_end,
            )
            print(f"[pgo] Stage 3c round {trace_round}: {len(extra)} untraced startup functions", flush=True)
            if not extra:
                break
            order_lines = insert_after_startup(order_lines, traced_end, extra)
            traced_end += len(extra)
            order_file.write_text("\n".join(order_lines) + "\n")
            # Cargo does not watch order_file.txt, and without the binary in release/ it only
            # copies the old one there again: clean the rvi crate so that it is linked anew.
            subprocess.run(
                ["cargo", "clean", "--offline", "--locked", "--release", "-p", "rvi"],
                cwd=ROOT, env=use_env, check=True,
            )
            subprocess.run(rvi_cargo_cmd, cwd=ROOT, env=use_env, check=True)
            final_nvim = _stage_pgo_outputs(pgo_build_dir, cargo_target_dir, prefix_dir, copy_aux=False)

    pgo_rvi_bin: Path | None = (cargo_target_dir / "release" / "rvi") if args.rvi_bin else None
    # Verify true order_file match rate from ld64 link map (captures local symbols before -Wl,-x)
    if sys.platform == "darwin" and link_map.is_file():
        bin_syms = parse_ld64_link_map_symbols(link_map.read_text(errors="replace"))
        matched, total_ord, rate, below = verify_order_match_rate(
            order_lines,
            bin_syms,
            min_threshold=args.warn_threshold,
            allow_low_match=args.allow_low_order_match,
        )
        print(
            f"[pgo] order_file symbol match rate (ld64 link.map): "
            f"{matched}/{total_ord} ({rate * 100:.1f}%)",
            flush=True,
        )
        if below:
            print(
                f"[pgo] WARNING: order_file match rate {rate * 100:.1f}% is below "
                f"{args.warn_threshold * 100:.0f}% threshold (--allow-low-order-match set).",
                file=sys.stderr,
                flush=True,
            )

    print(f"[pgo] Final PGO binary: {final_nvim}", flush=True)
    if pgo_rvi_bin is not None:
        print(f"[pgo] Final PGO standalone binary: {pgo_rvi_bin}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
