#!/usr/bin/env python3
"""Measure C-Rust boundary metrics and enforce monotonic reduction ceilings."""
from __future__ import annotations

import argparse
import collections
import json
from pathlib import Path
import re
import sys

LIBC_POSIX = frozenset(
    {
        "abort", "access", "atoi", "atol", "calloc", "chdir", "chmod", "chown",
        "clearerr", "clock_gettime", "close", "closedir", "dlclose", "dlerror",
        "dlopen", "dlsym", "dup", "dup2", "errno", "__error", "__errno_location",
        "execve", "exit", "_exit", "fclose", "fcntl", "fdopen", "feof", "ferror",
        "fflush", "fgets", "fileno", "fopen", "fork", "fprintf", "fputc", "fputs",
        "fread", "free", "fseek", "fstat", "fsync", "ftell", "ftruncate", "fwrite",
        "getc", "getcwd", "getenv", "geteuid", "getgid", "getpgid", "getpid",
        "getpwnam", "getpwuid", "gettimeofday", "getuid", "gmtime_r", "grantpt",
        "iconv", "iconv_close", "iconv_open", "ioctl", "isalnum", "isalpha",
        "isatty", "iscntrl", "isdigit", "isgraph", "islower", "isprint", "ispunct",
        "isspace", "isupper", "isxdigit", "kill", "link", "localtime_r", "login_tty",
        "lseek", "lstat", "malloc", "memchr", "memcmp", "memcpy", "memmove",
        "memset", "mkdir", "mkdtemp", "mkstemp", "mktime", "nanosleep",
        "nl_langinfo", "open", "opendir", "openpty", "pipe", "poll",
        "posix_openpt", "ptsname", "putc", "qsort", "raise", "read", "readdir",
        "readlink", "realloc", "realpath", "regcomp", "regexec", "regfree",
        "rename", "rewind", "rmdir", "scandir", "select", "setenv", "setlocale",
        "setpgid", "setsid", "setvbuf", "sigaction", "sigaddset", "sigemptyset",
        "signal", "sigprocmask", "sleep", "snprintf", "stat", "strchr", "strcmp",
        "strcoll", "strerror", "strftime", "strlen", "strncmp", "strncpy",
        "strnlen", "strrchr", "strstr", "strtod", "strtol", "strxfrm", "symlink",
        "sysconf", "tcgetattr", "tcgetpgrp", "tcsetattr", "tcsetpgrp", "tmpfile",
        "tolower", "toupper", "towlower", "towupper", "truncate", "tzset", "umask",
        "ungetc", "unlink", "unlockpt", "unsetenv", "usleep", "utime", "utimes",
        "vsnprintf", "waitpid", "wcwidth", "write", "cfmakeraw", "sscanf",
        "strtoul", "strtoll", "strtoull", "memrchr", "strcasecmp", "strncasecmp",
        "strerror_r", "fchmod", "fchown", "lchown", "utimensat", "futimens",
        "mkfifo", "gethostname", "getrlimit", "setrlimit", "getpgrp", "wait4",
        "perror", "printf", "vprintf", "vfprintf", "puts", "putchar", "getchar",
        "ungetwc", "mbrtowc", "wcrtomb", "mbstowcs", "wcstombs", "setvbuf",
        "remove", "renameat", "unlinkat", "openat", "fstatat", "mkdirat",
        "symlinkat", "readlinkat", "linkat", "fchmodat", "fchownat", "faccessat",
    }
)

WIN32_PREFIXES = (
    "Get", "Set", "Create", "Close", "Read", "Write", "Open", "Find", "Format",
    "Local", "Global", "Heap", "Virtual", "Wait", "Terminate", "Cancel", "Peek",
    "Flush", "Alloc", "Free", "Attach", "Generate", "Send", "Post", "Show",
    "IsWindow", "Enable", "Query", "Reg", "SH", "Shell", "Co", "MultiByte",
    "WideChar", "MoveFile", "DeleteFile", "CopyFile", "RemoveDirectory",
    "ResizePseudoConsole", "InitializeProcThread", "UpdateProcThread",
    "DeleteProcThread", "Nt", "Rtl", "_w", "_open", "_close", "_read", "_write",
    "_fstati64", "_stat", "_chsize", "_commit", "_dup", "_get_osfhandle",
    "_open_osfhandle", "_setmode", "_isatty", "_fileno", "_fdopen", "_errno",
    "_putenv", "_wgetenv", "_wputenv",
)


def classify_extern_symbol(name: str, core_fn_names: set[str]) -> str:
    """Classify an extern C function symbol declared in crates/core/src."""
    if name.startswith("reovim_"):
        return "reovim_internal"
    if name in core_fn_names:
        return "neovim_c_core"
    if name.startswith("uv_"):
        return "libuv"
    if name == "luaopen_luv" or name.startswith("luv_"):
        return "luv"
    if name.startswith(("lua_", "luaL_", "luaopen_", "nlua_")):
        return "lua_luajit"
    if name.startswith("ts_"):
        return "treesitter"
    if name.startswith("utf8proc_"):
        return "utf8proc"
    if name.startswith("vterm_"):
        return "vterm"
    if name.startswith("termkey_"):
        return "termkey"
    if name.startswith(("xdl_", "xdi_")):
        return "xdiff"
    if name.startswith("mpack_"):
        return "mpack"
    if name.startswith("cjson_"):
        return "cjson"
    if name in LIBC_POSIX:
        return "libc_posix"
    if name.startswith(WIN32_PREFIXES):
        return "win32"
    return "other_external"


def count_dummy_host_structs(text: str) -> int:
    """Count tuple-style dummy `*Host*(...)` wrapper structs (e.g. `pub struct FooHost(pub u8);`).

    `Hostname...` is about the name of the machine."""
    return len(re.findall(r"pub(?:\([^)]+\))?\s+struct\s+\w*Host(?!name)\w*\s*\(", text))


def count_host_statics(text: str) -> int:
    """Count static `*host*` singleton instances of `*Host*` types."""
    return len(
        re.findall(
            r"\bstatic\s+\w*host\w*\s*:\s*(?:[\w:]+::)?\w*Host\w*\s*=",
            text,
            re.I,
        )
    )


def collect_metrics(root: Path) -> dict:
    """Collect all C-Rust boundary metrics across Rust sources. No C source of Neovim's core is left to scan."""
    core_fn_names: set[str] = set()

    # Rust source scan across all workspace layer crates (`crates/*/src`, excl. third-party leaf crates)
    crates_root = root / "crates"
    crate_src_dirs: list[tuple[str, Path]] = []
    for cargo_toml in sorted(crates_root.glob("*/Cargo.toml")):
        crate_dir = cargo_toml.parent
        if crate_dir.name in ("xdiff", "lpeg", "rvi"):
            continue
        src_dir = crate_dir / "src"
        if src_dir.is_dir():
            crate_src_dirs.append((crate_dir.name, src_dir))
    host_structs = 0
    dummy_host_structs = 0
    host_statics = 0
    host_fn_ptrs = 0
    host_offset_fields = 0
    extern_c_blocks = 0
    no_mangle_exports = 0
    no_mangle_statics = 0
    exported_names: set[str] = set()
    extern_fns: collections.Counter[str] = collections.Counter()
    extern_statics: collections.Counter[str] = collections.Counter()
    module_trampolines: dict[str, set[str]] = collections.defaultdict(set)
    static_files: dict[str, set[str]] = collections.defaultdict(set)
    upcall_extern_blocks_by_crate: dict[str, int] = {}
    upcall_extern_fns_by_crate: dict[str, list[str]] = {}
    upcall_extern_statics_by_crate: dict[str, list[str]] = {}

    for crate_name, rs_root in crate_src_dirs:
        for rs in sorted(rs_root.rglob("*.rs")):
            rel = rs.relative_to(rs_root).as_posix()
            top = rel.split("/")[0].replace(".rs", "")
            text = rs.read_text()

            for m in re.finditer(r"pub(?:\([^)]+\))?\s+struct\s+(\w*Host\w*)\s*\{([^}]*)\}", text, re.S):
                host_structs += 1
                body = m.group(2)
                host_fn_ptrs += len(re.findall(r'extern\s+"C(?:-unwind)?"\s+fn\b', body))
                host_offset_fields += len(re.findall(r":\s*(?:usize|isize|u32|i32)\b", body))

            dummy_host_structs += count_dummy_host_structs(text)
            host_statics += count_host_statics(text)

            no_mangle_exports += len(
                [
                    m
                    for m in re.finditer(
                        r'#\[unsafe\((?:no_mangle|export_name\s*=\s*"([^"]+)")\)\]\s*(?:pub(?:\([^)]+\))?\s+)?(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s+fn\s+\w+',
                        text,
                    )
                    if not (m.group(1) and m.group(1).startswith("reovim_upcall_"))
                ]
            )
            no_mangle_statics += count_no_mangle_statics(text)
            exported_names |= find_exported_names(text)

            blocks = list(re.finditer(r'(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s*\{([^}]*)\}', text, re.S))
            if rel == "upcalls.rs" or re.fullmatch(r"upcalls_[a-z0-9_]+\.rs", rel):
                key = f"{crate_name}/{rel}"
                upcall_extern_blocks_by_crate[key] = len(blocks)
                fns_found: list[str] = []
                statics_found: list[str] = []
                for m in blocks:
                    body = m.group(1)
                    fns_found.extend(re.findall(r"\bfn\s+(\w+)\s*\(", body))
                    statics_found.extend(re.findall(r"(?<!')\bstatic\s+(?:mut\s+)?(\w+)\s*:", body))
                upcall_extern_fns_by_crate[key] = sorted(set(fns_found))
                if statics_found:
                    upcall_extern_statics_by_crate[key] = sorted(set(statics_found))
                continue

            for m in blocks:
                extern_c_blocks += 1
                body = m.group(1)
                for fn in re.finditer(r"\bfn\s+(\w+)\s*\(", body):
                    sym = fn.group(1)
                    extern_fns[sym] += 1
                    if classify_extern_symbol(sym, core_fn_names) == "neovim_c_core":
                        module_trampolines[top].add(sym)
                for st in re.finditer(r"(?<!')\bstatic\s+(?:mut\s+)?(\w+)\s*:", body):
                    sym = st.group(1)
                    extern_statics[sym] += 1
                    static_files[sym].add(rel)

    cat_unique: collections.Counter[str] = collections.Counter()
    cat_refs: collections.Counter[str] = collections.Counter()
    trampoline_syms: list[str] = []
    for sym, cnt in sorted(extern_fns.items()):
        cat = classify_extern_symbol(sym, core_fn_names)
        cat_unique[cat] += 1
        cat_refs[cat] += cnt
        if cat == "neovim_c_core":
            trampoline_syms.append(sym)

    non_nvim_exports = sorted(exported_names - load_nvim_exports(root))

    return {
        "core_c_files_compiled": 0,
        "reovim_bridge_headers": 0,
        "host_structs": host_structs,
        "dummy_host_structs": dummy_host_structs,
        "host_statics": host_statics,
        "host_fn_ptrs": host_fn_ptrs,
        "host_offset_fields": host_offset_fields,
        "extern_c_blocks": extern_c_blocks,
        "neovim_core_trampolines_unique": cat_unique["neovim_c_core"],
        "neovim_core_trampolines_refs": cat_refs["neovim_c_core"],
        "reovim_internal_extern_fns": cat_unique["reovim_internal"],
        "extern_statics_unique": len(extern_statics),
        "no_mangle_exports": no_mangle_exports,
        "no_mangle_statics": no_mangle_statics,
        "non_nvim_exports": len(non_nvim_exports),
        "non_nvim_export_list": non_nvim_exports,
        "hybrid_c_functions": 0,
        "extern_fn_categories_unique": dict(sorted(cat_unique.items())),
        "neovim_core_trampoline_symbols": trampoline_syms,
        "module_trampolines": {k: sorted(v) for k, v in sorted(module_trampolines.items())},
        "allocation_host_extern_files": sorted(static_files.get("reovim_allocation_host", set())),
        "upcall_extern_blocks_by_crate": upcall_extern_blocks_by_crate,
        "upcall_extern_fns_by_crate": upcall_extern_fns_by_crate,
        "upcall_extern_statics_by_crate": upcall_extern_statics_by_crate,
    }


BASELINE_KEYS = (
    "core_c_files_compiled",
    "reovim_bridge_headers",
    "host_structs",
    "dummy_host_structs",
    "host_statics",
    "host_fn_ptrs",
    "host_offset_fields",
    "extern_c_blocks",
    "neovim_core_trampolines_unique",
    "neovim_core_trampolines_refs",
    "reovim_internal_extern_fns",
    "extern_statics_unique",
    "no_mangle_exports",
    "no_mangle_statics",
    "non_nvim_exports",
    "hybrid_c_functions",
)


# Reported, never a ceiling: it counts source text, so writing out an entry that a macro made raises
# it although the binary exports the same names. `non_nvim_exports` is the limit on new C names.
REPORT_ONLY_KEYS = ("no_mangle_exports",)

NVIM_EXPORTS = "docs/nvim-0.12.6-exports.txt"

EXPORTED_NAME = re.compile(
    r'#\[unsafe\((?:no_mangle|export_name\s*=\s*"(?P<export>[^"]+)")\)\]\s*'
    r"(?:(?:#\[[^\n]*\]|//[^\n]*)\s*)*"
    r"(?:pub(?:\([^)]+\))?\s+)?"
    r'(?:static\s+(?:mut\s+)?|(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s+fn\s+)(?P<item>\w+)'
)


def find_exported_names(text: str) -> set[str]:
    """C names the source gives to functions and statics, without the `reovim_upcall_` links between crates."""
    names = {m["export"] or m["item"] for m in EXPORTED_NAME.finditer(text)}
    return {name for name in names if not name.startswith("reovim_upcall_")}


RUST_EXPORT = re.compile(
    r"#\[unsafe\((?:no_mangle|export_name\s*=\s*(?P<export>\"[^\"]*\"|stringify!\(\$\w+\)|\$\w+|[^\]]*))\)\]\s*"
    r"(?:(?:#\[[^\n]*\]|//[^\n]*)\s*)*"
    r"(?:pub(?:\([^)]+\))?\s+)?(?:const\s+|async\s+)?(?:unsafe\s+)?(?:extern\s+\"(?!C\")(?!C-unwind\")[^\"]*\"\s+)?"
    r"fn\s+(?P<item>\$?\w+)"
)
MACRO = re.compile(r"macro_rules!\s*(\w+)")


def find_rust_abi_exports(text: str) -> set[str]:
    """Names that the source exports for a function with the Rust ABI. A C caller of one corrupts memory.

    A name that a macro gets counts too: each call that has the words of the arm before and behind the name."""
    names = set()
    for m in RUST_EXPORT.finditer(text):
        name = (m["export"] or m["item"]).strip('"')
        if "$" not in name:
            names.add(name)
            continue
        if not re.fullmatch(r"stringify!\(\$\w+\)|\$\w+", name):
            continue  # put together from a prefix of ours
        macro = MACRO.findall(text, 0, m.start())[-1]
        arm = text[text.rindex("macro_rules!", 0, m.start()) : m.start()]
        parameter = re.search(r"\$\w+", name)[0]
        pattern = list(re.finditer(rf"(\w*)\s*{re.escape(parameter)}\s*:\s*ident\s*(?:,\s*(\w*))?", arm))[-1]
        before, behind = pattern[1], pattern[2] or ""
        call = rf"\b{macro}!\s*[({{]\s*" + (rf"{before}\s+" if before else "") + r"(\w+)\b\s*" + (rf",\s*{behind}\b" if behind else "")
        names.update(c[1] for c in re.finditer(call, text))
    return names


def load_nvim_exports(root: Path) -> set[str]:
    """Names nvim 0.12.6 exports, from the checked-in list (its header has the command that made it)."""
    lines = (root / NVIM_EXPORTS).read_text().splitlines()
    return {line for line in lines if not line.startswith("#")}


def count_no_mangle_statics(text: str) -> int:
    """Count `#[unsafe(no_mangle)]` / `#[unsafe(export_name = ...)]` static globals.

    Statics gated by a directly preceding `#[cfg(test)]` are link stubs for unit-test binaries
    and never ship, so they are not counted."""
    return len(
        re.findall(
            r'(?<!#\[cfg\(test\)\]\n    )(?<!#\[cfg\(test\)\]\n)#\[(?:unsafe\()?(?:no_mangle|export_name\s*=\s*"[^"]+")\)?\]\s*(?:pub(?:\([^)]+\))?\s+)?static\s+(?:mut\s+)?\w+',
            text,
        )
    )


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="Write full audit JSON here.")
    parser.add_argument("--check-baseline", type=Path, help="Fail if any metric exceeds baseline.")
    parser.add_argument("--write-baseline", type=Path, help="Write ceiling metrics JSON here.")
    args = parser.parse_args()

    metrics = collect_metrics(root)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(metrics, indent=2, ensure_ascii=False) + "\n")

    summary = {k: metrics[k] for k in BASELINE_KEYS}
    if args.write_baseline:
        args.write_baseline.parent.mkdir(parents=True, exist_ok=True)
        args.write_baseline.write_text(json.dumps(summary, indent=2, ensure_ascii=False) + "\n")

    print(json.dumps(summary, indent=2, ensure_ascii=False))

    if args.check_baseline:
        baseline = json.loads(args.check_baseline.read_text())
        failures = [
            f"{k}: {metrics[k]} > {baseline[k]}"
            for k in BASELINE_KEYS
            if k not in REPORT_ONLY_KEYS and metrics[k] > baseline[k]
        ]
        if failures:
            sys.stderr.write("Boundary regression detected:\n" + "\n".join(failures) + "\n")
            return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
