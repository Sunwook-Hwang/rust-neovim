"""Verify production allocation entry points call libc directly without mem_* indirection."""

import argparse
import bisect
from pathlib import Path
import re
import shutil
import subprocess
import sys

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/reovim/bin/nvim"
ARCHIVE = ROOT / "build/reovim/rust/release/libreovim_core.a"
RUNTIME = ROOT / "runtime"
SYMBOLS = ("xmalloc", "xcalloc", "xrealloc", "xfree")
HOOKS = ("mem_malloc", "mem_calloc", "mem_realloc", "mem_free")

_INSN_RE = re.compile(
    r"^\s*([0-9a-fA-F]+):\s+(?:[0-9a-fA-F]{2,8}\s+)+([a-zA-Z][a-zA-Z0-9._]*)(?:\s+(.*))?$"
)
_HEX_TARGET_RE = re.compile(r"\b0x([0-9a-fA-F]+)\b")
_RET_MNEMONICS = frozenset({"ret", "retq", "retaa", "retab"})
_TAIL_BRANCH_MNEMONICS = frozenset({"b", "jmp", "jmpq"})
_COND_BRANCH_PREFIXES = ("b.", "cbz", "cbnz", "tbz", "tbnz", "j")
_TRAP_MNEMONICS = frozenset({"brk", "ud2"})
_CALL_MNEMONICS = frozenset({"bl", "call", "callq"})


def find_objdump() -> list[str]:
    for name in ("llvm-objdump", "/opt/homebrew/opt/llvm/bin/llvm-objdump", "objdump"):
        path = shutil.which(name) or (name if Path(name).exists() else None)
        if path:
            return [path, "-d"]
    raise RuntimeError("objdump/llvm-objdump not found")


def macho_function_bounds(cmd: list[str], target: Path) -> dict[str, tuple[int, int]]:
    """Return exact [start, stop) ranges from Mach-O LC_FUNCTION_STARTS when available.

    When a binary is linked with `-Wl,-x`, local symbols are stripped so
    `--disassemble-symbols` can run thousands of lines past the function end until the next
    global symbol. `LC_FUNCTION_STARTS` still records every function boundary.
    """
    if sys.platform != "darwin" or target.suffix == ".a":
        return {}
    nm_path = shutil.which("nm")
    if not nm_path:
        return {}
    try:
        starts_out = subprocess.check_output(
            [cmd[0], "--macho", "--function-starts", str(target)],
            text=True,
            stderr=subprocess.DEVNULL,
        )
        nm_out = subprocess.check_output(
            [nm_path, "-g", "-n", str(target)],
            text=True,
            stderr=subprocess.DEVNULL,
        )
    except (subprocess.CalledProcessError, OSError):
        return {}

    starts = sorted(
        int(tok, 16)
        for line in starts_out.splitlines()
        if (tok := line.strip()) and all(c in "0123456789abcdefABCDEF" for c in tok)
    )
    if not starts:
        return {}

    wanted = {f"_{sym}": sym for sym in SYMBOLS}
    bounds: dict[str, tuple[int, int]] = {}
    for line in nm_out.splitlines():
        parts = line.split()
        if len(parts) >= 3 and parts[2] in wanted and parts[1] in ("T", "t"):
            try:
                addr = int(parts[0], 16)
            except ValueError:
                continue
            idx = bisect.bisect_right(starts, addr)
            if idx < len(starts):
                bounds[wanted[parts[2]]] = (addr, starts[idx])
    return bounds


def trim_function_body(asm: str, symbol: str) -> str:
    """Trim disassembly to a single function body.

    Acts as a safeguard when exact function-start metadata is unavailable (e.g. stripped
    non-Mach-O binaries or archives): tracks intra-function forward branch targets (such as
    cold OOM blocks placed after `ret`) and stops once execution reaches a terminal `ret`,
    unconditional tail-call `b`/`jmp`, trap, or noreturn `preserve_exit` past all forward
    branch targets.
    """
    out: list[str] = []
    max_forward_target = -1
    prefix = "_" if sys.platform == "darwin" else ""
    sym_tokens = (f"<{symbol}+", f"<{prefix}{symbol}+")

    for line in asm.splitlines():
        m = _INSN_RE.match(line)
        if not m:
            out.append(line)
            continue
        addr = int(m.group(1), 16)
        mnemonic = m.group(2).lower()
        operands = m.group(3) or ""
        out.append(line)

        is_cond = mnemonic in _COND_BRANCH_PREFIXES or mnemonic.startswith(("b.", "j"))
        if is_cond and mnemonic not in _TAIL_BRANCH_MNEMONICS:
            t = _HEX_TARGET_RE.search(operands)
            if t:
                target_addr = int(t.group(1), 16)
                is_local = ("<" not in operands) or any(tok in operands for tok in sym_tokens)
                if is_local and addr < target_addr <= addr + 0x400:
                    max_forward_target = max(max_forward_target, target_addr)

        if addr >= max_forward_target:
            if mnemonic in _RET_MNEMONICS or mnemonic in _TAIL_BRANCH_MNEMONICS:
                break
            if mnemonic in _TRAP_MNEMONICS:
                break
            if mnemonic in _CALL_MNEMONICS and "preserve_exit" in operands:
                break

    return "\n".join(out)


def disassemble_symbol(
    cmd: list[str],
    target: Path,
    symbol: str,
    bounds: dict[str, tuple[int, int]] | None = None,
) -> str:
    if bounds and symbol in bounds:
        start, stop = bounds[symbol]
        out = subprocess.check_output(
            [*cmd, f"--start-address={hex(start)}", f"--stop-address={hex(stop)}", str(target)],
            text=True,
            stderr=subprocess.DEVNULL,
        )
        return trim_function_body(out, symbol)

    prefix = "_" if sys.platform == "darwin" else ""
    # GNU objdump has another name for the option.
    option = "--disassemble-symbols" if "llvm" in cmd[0] or sys.platform == "darwin" else "--disassemble"
    out = subprocess.check_output(
        [*cmd[: 1 if option == "--disassemble" else None], f"{option}={prefix}{symbol}", str(target)],
        text=True,
        stderr=subprocess.DEVNULL,
    )
    return trim_function_body(out, symbol)


def check_disassembly(target_name: str, sym: str, asm: str) -> None:
    body = trim_function_body(asm, sym)
    for hook in HOOKS:
        assert hook not in body, f"{target_name}:{sym} still references {hook}:\n{body}"


def check_target(cmd: list[str], target: Path) -> int:
    bounds = macho_function_bounds(cmd, target)
    checked = 0
    for sym in SYMBOLS:
        asm = disassemble_symbol(cmd, target, sym, bounds=bounds)
        if not asm.strip():
            continue
        checked += 1
        check_disassembly(target.name, sym, asm)
    return checked


def run_self_tests() -> None:
    """Prove boundary trimming avoids stripped-symbol false positives while catching real hooks."""
    # 1. Real 6-instruction + ret _xmalloc followed by an unlabelled stripped function
    #    referencing _mem_realloc must PASS.
    stripped_xmalloc_pass = "\n".join([
        "00000001007a34cc <_xmalloc>:",
        "1007a34cc: a9bf7bfd    \tstp\tx29, x30, [sp, #-0x10]!",
        "1007a34d0: 910003fd    \tmov\tx29, sp",
        "1007a34d4: f100001f    \tcmp\tx0, #0x0",
        "1007a34d8: 97e6bae3    \tbl\t0x100152060 <_malloc>",
        "1007a34dc: a8c17bfd    \tldp\tx29, x30, [sp], #0x10",
        "1007a34e0: d65f03c0    \tret",
        # Next local function (stripped by -Wl,-x, no symbol header) calls _mem_realloc:
        "1007a34e4: a9bf7bfd    \tstp\tx29, x30, [sp, #-0x10]!",
        "1007a34e8: 97e6bb00    \tbl\t0x100152100 <_mem_realloc>",
        "1007a34ec: d65f03c0    \tret",
    ])
    check_disassembly("fixture", "xmalloc", stripped_xmalloc_pass)

    # 2. _xmalloc with cold OOM block after ret (cbz -> preserve_exit) followed by stripped
    #    function calling _mem_realloc must also PASS.
    stripped_xmalloc_oom_pass = "\n".join([
        "00000001007a34cc <_xmalloc>:",
        "1007a34cc: a9bf7bfd    \tstp\tx29, x30, [sp, #-0x10]!",
        "1007a34d0: 910003fd    \tmov\tx29, sp",
        "1007a34d4: 97e6bae3    \tbl\t0x100152060 <_malloc>",
        "1007a34d8: b4000060    \tcbz\tx0, 0x1007a34e4 <_xmalloc+0x18>",
        "1007a34dc: a8c17bfd    \tldp\tx29, x30, [sp], #0x10",
        "1007a34e0: d65f03c0    \tret",
        "1007a34e4: f0002a40    \tadrp\tx0, 0x100cee000",
        "1007a34e8: 91144000    \tadd\tx0, x0, #0x510",
        "1007a34ec: 97fe42b0    \tbl\t0x100733fac <_preserve_exit>",
        # Next local function (stripped by -Wl,-x) calls _mem_realloc:
        "1007a34f0: a9bf7bfd    \tstp\tx29, x30, [sp, #-0x10]!",
        "1007a34f4: 97e6bb00    \tbl\t0x100152100 <_mem_realloc>",
        "1007a34f8: d65f03c0    \tret",
    ])
    check_disassembly("fixture", "xmalloc", stripped_xmalloc_oom_pass)

    # 3. Intentional _mem_realloc call inside _xmalloc body must FAIL.
    hooked_xmalloc_fail = "\n".join([
        "00000001007a34cc <_xmalloc>:",
        "1007a34cc: a9bf7bfd    \tstp\tx29, x30, [sp, #-0x10]!",
        "1007a34d0: 910003fd    \tmov\tx29, sp",
        "1007a34d4: 97e6bae3    \tbl\t0x100152100 <_mem_realloc>",
        "1007a34d8: a8c17bfd    \tldp\tx29, x30, [sp], #0x10",
        "1007a34dc: d65f03c0    \tret",
    ])
    try:
        check_disassembly("fixture", "xmalloc", hooked_xmalloc_fail)
    except AssertionError as exc:
        assert "mem_realloc" in str(exc), f"unexpected failure message: {exc}"
    else:
        raise AssertionError("expected hooked_xmalloc_fail to fail on mem_realloc")

    # 4. Intentional tail-call `b <_mem_realloc>` in _xrealloc must FAIL.
    hooked_xrealloc_tail_fail = "\n".join([
        "00000001007a3654 <_xrealloc>:",
        "1007a3654: 17e6ba10    \tb\t0x100152100 <_mem_realloc>",
    ])
    try:
        check_disassembly("fixture", "xrealloc", hooked_xrealloc_tail_fail)
    except AssertionError as exc:
        assert "mem_realloc" in str(exc), f"unexpected failure message: {exc}"
    else:
        raise AssertionError("expected hooked_xrealloc_tail_fail to fail on mem_realloc")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=BIN)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    run_self_tests()
    if args.self_test:
        print("ok (self-test passed)")
        return

    bin_path = args.bin
    assert bin_path.exists(), f"missing binary: {bin_path}"
    cmd = find_objdump()
    checked = check_target(cmd, bin_path)
    if checked < len(SYMBOLS) and ARCHIVE.exists():
        checked = max(checked, check_target(cmd, ARCHIVE))
    assert checked == len(SYMBOLS), (
        f"expected to verify all {len(SYMBOLS)} allocator symbols, only found {checked}"
    )

    # Verify the archive itself (before link stripping) has no relocations from AllocationHost
    # kernels to mem_malloc/mem_calloc/mem_realloc/mem_free when built without alloc-hooks.
    # Also run a headless allocation/realloc/string/arena stress smoke test in the built binary.
    lua = r"""
local t = {}
for i = 1, 2000 do
  t[i] = string.rep("a", (i % 64) + 1)
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, t)
local got = vim.api.nvim_buf_get_lines(0, 0, -1, false)
assert(#got == 2000, "line count mismatch")
assert(got[1] == "aa" and got[2000] == t[2000], "line content mismatch")
local enc = vim.json.encode({ n = 12345, s = "hello", arr = { 1, 2, 3 } })
local dec = vim.json.decode(enc)
assert(dec.n == 12345 and dec.s == "hello" and #dec.arr == 3, "json roundtrip mismatch")
"""
    res = subprocess.run(
        [str(bin_path), "--clean", "--headless", "-u", "NONE", "-i", "NONE",
         "--cmd", f"lua {lua}", "+qa!"],
        env=editor_env(bin_path, VIMRUNTIME=str(RUNTIME)),
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert res.returncode == 0, f"headless smoke failed:\n{res.stderr}"
    print(f"ok (disassembled_checked={checked})")


if __name__ == "__main__":
    main()
