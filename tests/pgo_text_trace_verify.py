#!/usr/bin/env python3
"""PGO stage 3c: hot code that PGO does not instrument still goes into the order file.

Stage 1 profiles only instrumented Rust. C (mimalloc, libuv) and precompiled std/core
code run at startup too, but the order file never listed them, so their pages ended up
scattered over `__text`. Stage 3c runs the vanilla UI startup once under
`scripts/pgo_text_trace.c` (cold `__text` pages are made unreadable, and each fault
records the address), maps the addresses to link-map symbols, puts the missing ones
right after the startup block, and relinks.
"""
from __future__ import annotations

import importlib.util
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("build_pgo", ROOT / "scripts" / "build_pgo.py")
assert SPEC is not None and SPEC.loader is not None
build_pgo = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build_pgo)

MAP = """\
# Sections:
# Address\tSize    \tSegment\tSection
0x100001000\t0x00003000\t__TEXT\t__text
0x100004000\t0x00000100\t__TEXT\t__const
# Symbols:
# Address\tSize    \tFile  Name
0x100001000\t0x00000100\t[  1] _hot_rust
0x100001100\t0x00000080\t[  2] _mi_malloc
0x100002000\t0x00000040\t[  3] _uv_run
0x100004000\t0x00000010\t[  1] l_const
"""

# First touch first, duplicates and addresses outside any `__text` symbol dropped.
pcs = [0x100002010, 0x100001104, 0x100002000, 0x100001190, 0x100004004, 0x100001050]
assert build_pgo.text_symbols_at(pcs, MAP) == ["_uv_run", "_mi_malloc", "_hot_rust"], (
    build_pgo.text_symbols_at(pcs, MAP)
)

order = ["_s1", "_s2", "_r1", "_r2"]
assert build_pgo.insert_after_startup(order, 2, ["_mi_malloc", "_s1", "_r2"]) == [
    "_s1", "_s2", "_mi_malloc", "_r2", "_r1",
], build_pgo.insert_after_startup(order, 2, ["_mi_malloc", "_s1", "_r2"])

# Startup code that PGO already lists in the hot tail (after the startup block) must move
# up too, not only symbols missing from the order file; the tail is spread over `__text`.
assert build_pgo.untraced_startup_symbols(["_r2", "_s1", "_mi_malloc", "_r2"], order, 2) == [
    "_r2", "_mi_malloc",
], build_pgo.untraced_startup_symbols(["_r2", "_s1", "_mi_malloc", "_r2"], order, 2)

if sys.platform == "darwin":
    with tempfile.TemporaryDirectory(prefix="pgo-text-trace-") as td:
        tmp = Path(td)
        tracer = build_pgo.compile_text_tracer(tmp)
        prog = tmp / "prog"
        (tmp / "prog.c").write_text(
            "#include <stdio.h>\n"
            "__attribute__((noinline, aligned(16384))) int cold_a(int x) { return x * 3 + 1; }\n"
            "__attribute__((noinline, aligned(16384))) int cold_b(int x) { return cold_a(x) - 2; }\n"
            "int main(void) { volatile int v = 0; for (int i = 0; i < 1000; i++) v += cold_b(i);"
            " printf(\"%d\\n\", v); return 0; }\n"
        )
        subprocess.run(["xcrun", "clang", "-O1", str(tmp / "prog.c"), "-o", str(prog)], check=True)
        out = tmp / "pcs.txt"
        env = {**os.environ, **build_pgo.text_trace_env(tracer, out)}
        run = subprocess.run([str(prog)], env=env, capture_output=True, text=True, check=True)
        assert run.stdout.strip() == str(sum(i * 3 - 1 for i in range(1000))), run.stdout
        nm = subprocess.check_output(["nm", str(prog)], text=True)
        addr = {line.split()[2]: int(line.split()[0], 16) for line in nm.splitlines() if " T " in line}
        seen = build_pgo.read_trace_pcs(out)
        for name in ("_cold_a", "_cold_b"):
            assert any(addr[name] <= pc < addr[name] + 64 for pc in seen), (name, hex(addr[name]), seen[:8])

        # libuv's uv__signal_block_and_lock blocks every signal and then runs more code; the
        # traced nvim startup hung there on a closed page. Under the tracer a full block must
        # leave SIGSEGV/SIGBUS deliverable and block everything else as asked.
        (tmp / "masked.c").write_text(
            "#include <pthread.h>\n#include <signal.h>\n#include <stdio.h>\n"
            "__attribute__((noinline, aligned(16384))) int cold_c(int x) { return x + 7; }\n"
            "int main(void) { sigset_t all, cur; sigfillset(&all); pthread_sigmask(SIG_SETMASK, &all, 0);"
            " int v = cold_c(1); pthread_sigmask(SIG_BLOCK, 0, &cur);"
            " sigprocmask(SIG_SETMASK, &all, 0); sigset_t cur2; sigprocmask(SIG_BLOCK, 0, &cur2);"
            " printf(\"%d %d %d %d %d\\n\", v, sigismember(&cur, SIGSEGV), sigismember(&cur, SIGBUS),"
            " sigismember(&cur, SIGINT), sigismember(&cur2, SIGSEGV)); return 0; }\n"
        )
        masked = tmp / "masked"
        subprocess.run(["xcrun", "clang", "-O1", str(tmp / "masked.c"), "-o", str(masked)], check=True)
        out.unlink(missing_ok=True)
        run = subprocess.run([str(masked)], env=env, capture_output=True, text=True, timeout=30)
        assert run.returncode == 0 and run.stdout.split() == ["8", "0", "0", "1", "0"], (run.returncode, run.stdout)
        nm = subprocess.check_output(["nm", str(masked)], text=True)
        cold_c = next(int(line.split()[0], 16) for line in nm.splitlines() if line.endswith(" _cold_c"))
        assert any(cold_c <= pc < cold_c + 64 for pc in build_pgo.read_trace_pcs(out)), "cold_c not traced"
        plain = subprocess.run([str(masked)], capture_output=True, text=True, timeout=30)
        assert plain.stdout.split() == ["8", "1", "1", "1", "1"], plain.stdout

print("PGO text trace: untraced startup code is mapped to order-file symbols")
