#!/usr/bin/env python3
"""Exhaustive 0..=0x10FFFF parity harness comparing Rust utf8proc tables vs C libutf8proc 2.11.3.

Verifies:
1. Committed binary table `crates/base/data/utf8proc_2_11_3.bin` matches C `libutf8proc` 2.11.3
   (Unicode 17.0.0) across all 1,114,112 Unicode
   scalar values plus out-of-range codepoints (`category`, `combining_class`, `bidi_class`,
   `flags0`, `flags1`, `tolower`, `toupper`, `UTF8PROC_CASEFOLD`).
2. Exhaustive Rust-side `cargo test` verifies every codepoint 0..=0x10FFFF through Rust
   `get_property`, `category`, `boundclass`, `raw_property_bits`, `unicode_property_bits`,
   and `case_record` against `utf8proc_2_11_3.bin`.
3. Freshly built `target/release/libreovim_core.a` export `reovim_unicode_property` matches
   C `libutf8proc` 2.11.3 bit-for-bit across all 1,114,112 codepoints + out-of-range values.
4. U2 grapheme break: `tests/utf8proc_grapheme_oracle.c` dumps C `utf8proc_grapheme_break[_stateful]`
   results for every (boundclass, indic_conjunct_break) class pair x every state value (NULL, 0,
   all bc + icb<<8, out-of-domain bytes), every codepoint against U+0020 and itself, ZWJ emoji / RI
   flags / Hangul / InCB conjunct / VS16 sequences, and 2x200k-codepoint class fuzz walks; the
   ignored Rust test `utf8proc::grapheme_break::tests::c_oracle_dump_matches` replays it and must
   match break results and resulting state values exactly.

Fails (non-zero) if C `libutf8proc` 2.11.3 is missing or mismatched unless the caller
explicitly opts out with `REOVIM_UTF8PROC_SKIP_C_ORACLE=1`.
"""
from __future__ import annotations

import ctypes
import hashlib
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
DATA_BIN = ROOT / "crates/base/data/utf8proc_2_11_3.bin"
UTF8PROC_URL = "https://github.com/juliastrings/utf8proc/archive/v2.11.3.tar.gz"
UTF8PROC_SHA256 = "abfed50b6d4da51345713661370290f4f4747263ee73dc90356299dfc7990c78"
ORACLE_CACHE = ROOT / "build/utf8proc-oracle"
EXPECTED_VERSION = "2.11.3"
EXPECTED_UNICODE = "17.0.0"
STAGE1_LEN = 0x110000 // 256


class Utf8procProperty(ctypes.Structure):
    _fields_ = [
        ("category", ctypes.c_int16),
        ("combining_class", ctypes.c_int16),
        ("bidi_class", ctypes.c_int16),
        ("decomp_type", ctypes.c_int16),
        ("decomp_seqindex", ctypes.c_uint16),
        ("casefold_seqindex", ctypes.c_uint16),
        ("uppercase_seqindex", ctypes.c_uint16),
        ("lowercase_seqindex", ctypes.c_uint16),
        ("titlecase_seqindex", ctypes.c_uint16),
        ("comb_bits", ctypes.c_uint16),
        ("flags0", ctypes.c_uint8),
        ("flags1", ctypes.c_uint8),
    ]


def parse_deps_txt(deps_txt: Path) -> tuple[str, str] | None:
    if not deps_txt.is_file():
        return None
    url = None
    sha256 = None
    for line in deps_txt.read_text().splitlines():
        parts = line.strip().split()
        if len(parts) >= 2:
            if parts[0] == "UTF8PROC_URL":
                url = parts[1]
            elif parts[0] == "UTF8PROC_SHA256":
                sha256 = parts[1].lower()
    if url and sha256:
        return url, sha256
    return None


def ensure_cached_bundled_src() -> Path | None:
    """Reuse an existing bundled utf8proc source tree, or fetch+verify from deps.txt into build/."""
    for candidate in (
        ROOT / "build/portable-deps/build/src/utf8proc",
        ORACLE_CACHE / "src",
        ROOT / ".deps/build/src/utf8proc",
    ):
        if (candidate / "utf8proc.c").is_file() and (candidate / "utf8proc_data.c").is_file():
            return candidate

    url, expected_sha = UTF8PROC_URL, UTF8PROC_SHA256
    ORACLE_CACHE.mkdir(parents=True, exist_ok=True)
    tarball = ORACLE_CACHE / f"utf8proc-{expected_sha[:12]}.tar.gz"

    if not tarball.is_file() or hashlib.sha256(tarball.read_bytes()).hexdigest() != expected_sha:
        tmp_tar = ORACLE_CACHE / f".utf8proc-{os.getpid()}.tar.gz.tmp"
        try:
            with urllib.request.urlopen(url, timeout=30) as resp:
                data = resp.read()
        except (urllib.error.URLError, TimeoutError, OSError):
            return None
        actual_sha = hashlib.sha256(data).hexdigest()
        if actual_sha != expected_sha:
            raise SystemExit(
                f"utf8proc_parity_verify: SHA-256 mismatch for {url}: "
                f"got {actual_sha}, expected {expected_sha}"
            )
        tmp_tar.write_bytes(data)
        os.replace(tmp_tar, tarball)

    src_dir = ORACLE_CACHE / "src"
    if not (src_dir / "utf8proc.c").is_file():
        tmp_extract = Path(tempfile.mkdtemp(prefix="extract-", dir=ORACLE_CACHE))
        try:
            with tarfile.open(tarball, "r:gz") as tf:
                if hasattr(tarfile, "data_filter"):
                    tf.extractall(tmp_extract, filter="data")
                else:
                    tf.extractall(tmp_extract)
            extracted = next(
                (p.parent for p in tmp_extract.rglob("utf8proc.c") if (p.parent / "utf8proc_data.c").is_file()),
                None,
            )
            if extracted is None:
                raise SystemExit(f"utf8proc_parity_verify: utf8proc.c not found in {tarball}")
            if src_dir.exists():
                shutil.rmtree(src_dir)
            os.replace(extracted, src_dir)
        finally:
            if tmp_extract.exists():
                shutil.rmtree(tmp_extract, ignore_errors=True)
    return src_dir


def build_shared_from_src(src_dir: Path, tmp_dir: Path) -> tuple[Path, Path]:
    c_file = src_dir / "utf8proc.c"
    ext = "dylib" if sys.platform == "darwin" else "so"
    out = tmp_dir / f"libutf8proc_oracle.{ext}"
    flag = "-dynamiclib" if sys.platform == "darwin" else "-shared"
    subprocess.run(
        ["cc", "-O2", "-fPIC", flag, "-I", str(src_dir), str(c_file), "-o", str(out)],
        check=True,
    )
    return out, src_dir


def resolve_utf8proc_oracle(tmp_dir: Path) -> tuple[ctypes.CDLL, Path, Path] | None:
    """Returns (cdll, link_lib_path, include_dir) for C libutf8proc, or None."""
    env_src = os.environ.get("REOVIM_UTF8PROC_SRC")
    if env_src:
        src = Path(env_src)
        if (src / "utf8proc.c").is_file():
            so, inc = build_shared_from_src(src, tmp_dir)
            return ctypes.CDLL(str(so)), so, inc

    env_lib = os.environ.get("REOVIM_UTF8PROC_LIB")
    if env_lib:
        p = Path(env_lib)
        inc = Path(os.environ.get("REOVIM_UTF8PROC_INCLUDE", str(p.parent.parent / "include")))
        if p.suffix == ".a":
            ext = "dylib" if sys.platform == "darwin" else "so"
            out = tmp_dir / f"libutf8proc_from_a.{ext}"
            if sys.platform == "darwin":
                subprocess.run(["cc", "-dynamiclib", "-Wl,-force_load", str(p), "-o", str(out)], check=True)
            else:
                subprocess.run(
                    ["cc", "-shared", "-Wl,--whole-archive", str(p), "-Wl,--no-whole-archive", "-o", str(out)],
                    check=True,
                )
            return ctypes.CDLL(str(out)), out, inc
        return ctypes.CDLL(str(p)), p, inc

    bundled_src = ensure_cached_bundled_src()
    if bundled_src is not None:
        so, inc = build_shared_from_src(bundled_src, tmp_dir)
        return ctypes.CDLL(str(so)), so, inc

    for lib_path, inc_dir in (
        (Path("/opt/homebrew/lib/libutf8proc.dylib"), Path("/opt/homebrew/include")),
        (Path("/usr/local/lib/libutf8proc.dylib"), Path("/usr/local/include")),
        (Path("/usr/lib/x86_64-linux-gnu/libutf8proc.so"), Path("/usr/include")),
    ):
        if lib_path.is_file():
            return ctypes.CDLL(str(lib_path)), lib_path, inc_dir
    return None


def parse_bin(path: Path):
    data = path.read_bytes()
    assert data[:4] == b"U8P1", "bad U8P1 magic"
    ver = f"{data[4]}.{data[5]}.{data[6]}"
    uver = f"{data[8]}.{data[9]}.{data[10]}"
    prop_count, page_count, case_count, seq_len = struct.unpack_from("<HHII", data, 12)
    pos = 24
    props = []
    for _ in range(prop_count):
        cat, ccc, bidi, f0, f1 = struct.unpack_from("<BBBBB", data, pos)
        props.append((cat, ccc, bidi, f0, f1))
        pos += 8
    stage1 = data[pos : pos + STAGE1_LEN]
    pos += STAGE1_LEN
    stage2 = data[pos : pos + page_count * 256]
    pos += page_count * 256
    case_records = {}
    for _ in range(case_count):
        cp, lo, up, cf = struct.unpack_from("<IIII", data, pos)
        case_records[cp] = (lo, up, cf)
        pos += 16
    seqs = struct.unpack_from(f"<{seq_len}I", data, pos)
    pos += seq_len * 4
    assert pos == len(data), (pos, len(data))
    return ver, uver, props, stage1, stage2, case_records, seqs


def verify_bin_against_c(lib: ctypes.CDLL) -> None:
    ver, uver, props, stage1, stage2, case_records, seqs = parse_bin(DATA_BIN)
    assert ver == EXPECTED_VERSION, ver
    assert uver == EXPECTED_UNICODE, uver

    lib.utf8proc_get_property.argtypes = [ctypes.c_int32]
    lib.utf8proc_get_property.restype = ctypes.POINTER(Utf8procProperty)
    lib.utf8proc_category.argtypes = [ctypes.c_int32]
    lib.utf8proc_category.restype = ctypes.c_int32
    lib.utf8proc_tolower.argtypes = [ctypes.c_int32]
    lib.utf8proc_tolower.restype = ctypes.c_int32
    lib.utf8proc_toupper.argtypes = [ctypes.c_int32]
    lib.utf8proc_toupper.restype = ctypes.c_int32
    lib.utf8proc_decompose_char.argtypes = [
        ctypes.c_int32,
        ctypes.POINTER(ctypes.c_int32),
        ctypes.c_ssize_t,
        ctypes.c_int32,
        ctypes.POINTER(ctypes.c_int32),
    ]
    lib.utf8proc_decompose_char.restype = ctypes.c_ssize_t

    dst = (ctypes.c_int32 * 8)()
    for cp in range(0x110000):
        page = stage1[cp >> 8]
        p_rust = props[stage2[(page << 8) | (cp & 0xFF)]]
        p_c = lib.utf8proc_get_property(cp).contents
        expected = (p_c.category, p_c.combining_class, p_c.bidi_class, p_c.flags0, p_c.flags1)
        if p_rust != expected:
            raise SystemExit(f"Property mismatch at U+{cp:04X}: rust={p_rust} c={expected}")
        if p_rust[0] != lib.utf8proc_category(cp):
            raise SystemExit(f"Category mismatch at U+{cp:04X}")

        lo = lib.utf8proc_tolower(cp)
        up = lib.utf8proc_toupper(cp)
        n = lib.utf8proc_decompose_char(cp, dst, 8, 1024, None)
        cf_c = tuple(dst[i] for i in range(n))
        rec = case_records.get(cp)
        if rec is None:
            if lo != cp or up != cp or cf_c != (cp,):
                raise SystemExit(f"Missing case record at U+{cp:04X}")
        else:
            r_lo, r_up, r_cf = rec
            if r_cf & 0x8000_0000:
                r_len = (r_cf >> 24) & 0x7F
                r_off = r_cf & 0x00FF_FFFF
                cf_rust = seqs[r_off : r_off + r_len]
            else:
                cf_rust = (r_cf,)
            if (r_lo, r_up, cf_rust) != (lo, up, cf_c):
                raise SystemExit(
                    f"Case mismatch at U+{cp:04X}: rust={(r_lo, r_up, cf_rust)} c={(lo, up, cf_c)}"
                )

    for oob in (-1, -100, 0x110000, 0x7FFFFFFF):
        p_c = lib.utf8proc_get_property(oob).contents
        expected = (p_c.category, p_c.combining_class, p_c.bidi_class, p_c.flags0, p_c.flags1)
        assert props[0] == expected, f"OOB {oob} mismatch: {props[0]} != {expected}"
        assert lib.utf8proc_tolower(oob) == oob, f"OOB tolower({oob}) mismatch"
        assert lib.utf8proc_toupper(oob) == oob, f"OOB toupper({oob}) mismatch"
        assert lib.utf8proc_decompose_char(oob, dst, 8, 1024, None) == -4, (
            f"OOB decompose_char({oob}) mismatch"
        )


def verify_rust_unit_exhaustive() -> None:
    subprocess.run(
        [
            "cargo",
            "test",
            "--offline",
            "--locked",
            "-p",
            "reovim-base",
            "--lib",
            "utf8proc::tests::exhaustive_all_codepoints_match_pinned_bin",
        ],
        cwd=ROOT,
        check=True,
    )


def verify_compiled_rust_abi(link_lib: Path, inc_dir: Path, tmp_dir: Path) -> None:
    # Always build/refresh target/release/libreovim_core.a so we never test a stale archive.
    subprocess.run(
        ["cargo", "build", "--offline", "--locked", "--release", "-p", "reovim-core"],
        cwd=ROOT,
        check=True,
    )
    archive = ROOT / "target/release/libreovim_core.a"
    assert archive.is_file(), f"missing {archive}"

    c_src = r"""
#include <stdint.h>
#include <stdio.h>
#include <utf8proc.h>

extern uint32_t reovim_unicode_property(int32_t c);

static int prop_is_emojilike(int bc) {
  return bc == UTF8PROC_BOUNDCLASS_REGIONAL_INDICATOR ||
         bc == UTF8PROC_BOUNDCLASS_EXTENDED_PICTOGRAPHIC;
}

int main(void) {
  int32_t extras[] = {-1, -100, 0x110000, 0x7fffffff};
  for (int32_t cp = 0; cp <= 0x10ffff; cp++) {
    const utf8proc_property_t *p = utf8proc_get_property(cp);
    uint32_t expected = (uint32_t)p->charwidth |
                        (p->ambiguous_width ? 4u : 0u) |
                        (prop_is_emojilike(p->boundclass) ? 8u : 0u);
    uint32_t got = reovim_unicode_property(cp);
    if (got != expected) {
      fprintf(stderr, "reovim_unicode_property(U+%04X): got=%u expected=%u\n", cp, got, expected);
      return 1;
    }
  }
  for (size_t i = 0; i < sizeof(extras) / sizeof(extras[0]); i++) {
    int32_t cp = extras[i];
    const utf8proc_property_t *p = utf8proc_get_property(cp);
    uint32_t expected = (uint32_t)p->charwidth |
                        (p->ambiguous_width ? 4u : 0u) |
                        (prop_is_emojilike(p->boundclass) ? 8u : 0u);
    uint32_t got = reovim_unicode_property(cp);
    if (got != expected) {
      fprintf(stderr, "reovim_unicode_property(%d): got=%u expected=%u\n", cp, got, expected);
      return 1;
    }
  }
  return 0;
}
"""
    src = tmp_dir / "check.c"
    exe = tmp_dir / "check"
    src.write_text(c_src)
    cmd = ["cc", "-O2"]
    if sys.platform == "darwin":
        cmd.append("-Wl,-dead_strip")
    else:
        cmd.append("-Wl,--gc-sections")
    cmd.extend([
        str(src),
        str(archive),
        str(link_lib),
        f"-I{inc_dir}",
        "-lm",
        "-o",
        str(exe),
    ])
    if sys.platform == "darwin":
        cmd.append("-liconv")
        cmd.append(f"-Wl,-rpath,{link_lib.parent}")
    else:
        # Libraries of their own up to glibc 2.33.
        cmd.extend(["-lpthread", "-ldl"])
        cmd.append(f"-Wl,-rpath,{link_lib.parent}")
    res = subprocess.run(cmd, capture_output=True, text=True)
    if res.returncode != 0:
        sys.stderr.write(res.stderr)
        raise SystemExit("failed to compile utf8proc C oracle harness")
    subprocess.run([str(exe)], check=True, timeout=20)


def verify_grapheme_break_against_c(link_lib: Path, inc_dir: Path, tmp_dir: Path) -> None:
    exe = tmp_dir / "grapheme_oracle"
    dump = tmp_dir / "grapheme_oracle.bin"
    cmd = ["cc", "-O2", str(ROOT / "tests/utf8proc_grapheme_oracle.c"), f"-I{inc_dir}", str(link_lib),
           "-o", str(exe), f"-Wl,-rpath,{link_lib.parent}"]
    res = subprocess.run(cmd, capture_output=True, text=True)
    if res.returncode != 0:
        sys.stderr.write(res.stderr)
        raise SystemExit("failed to compile utf8proc grapheme-break C oracle")
    subprocess.run([str(exe), str(dump)], check=True, timeout=60)
    subprocess.run(
        [
            "cargo",
            "test",
            "--offline",
            "--locked",
            "-p",
            "reovim-base",
            "--lib",
            "utf8proc::grapheme_break::tests::c_oracle_dump_matches",
            "--",
            "--ignored",
            "--exact",
        ],
        cwd=ROOT,
        env={**os.environ, "REOVIM_UTF8PROC_U2_ORACLE": str(dump)},
        check=True,
    )


def main() -> None:
    assert DATA_BIN.is_file(), f"missing {DATA_BIN}"
    digest = hashlib.sha256(DATA_BIN.read_bytes()).hexdigest()
    parse_bin(DATA_BIN)
    verify_rust_unit_exhaustive()

    skip_oracle = os.environ.get("REOVIM_UTF8PROC_SKIP_C_ORACLE", "").lower() in ("1", "true", "yes")
    with tempfile.TemporaryDirectory(prefix="rvi-u8p-") as tmp:
        tmp_dir = Path(tmp)
        resolved = resolve_utf8proc_oracle(tmp_dir)
        if resolved is None:
            if skip_oracle:
                print(
                    f"utf8proc_parity_verify: C oracle skipped via REOVIM_UTF8PROC_SKIP_C_ORACLE=1 "
                    f"(Rust exhaustive table check ok, sha256={digest[:12]})"
                )
                return
            raise SystemExit(
                f"utf8proc_parity_verify: C libutf8proc {EXPECTED_VERSION} not found. "
                "Set REOVIM_UTF8PROC_SRC or REOVIM_UTF8PROC_LIB (or REOVIM_UTF8PROC_SKIP_C_ORACLE=1)."
            )
        lib, link_lib, inc_dir = resolved
        lib.utf8proc_version.restype = ctypes.c_char_p
        lib.utf8proc_unicode_version.restype = ctypes.c_char_p
        ver = lib.utf8proc_version().decode()
        uver = lib.utf8proc_unicode_version().decode()
        if ver != EXPECTED_VERSION or uver != EXPECTED_UNICODE:
            if skip_oracle:
                print(
                    f"utf8proc_parity_verify: host libutf8proc is {ver}/Unicode {uver} "
                    f"(pinned {EXPECTED_VERSION}/{EXPECTED_UNICODE}); C oracle skipped via "
                    f"REOVIM_UTF8PROC_SKIP_C_ORACLE=1 (Rust exhaustive check ok, sha256={digest[:12]})"
                )
                return
            raise SystemExit(
                f"utf8proc_parity_verify: expected C libutf8proc {EXPECTED_VERSION}/Unicode "
                f"{EXPECTED_UNICODE}, found {ver}/Unicode {uver} at {link_lib}. "
                "Point REOVIM_UTF8PROC_SRC/REOVIM_UTF8PROC_LIB to bundled 2.11.3 "
                "(or set REOVIM_UTF8PROC_SKIP_C_ORACLE=1 on mismatched dev hosts)."
            )
        verify_bin_against_c(lib)
        verify_compiled_rust_abi(link_lib, inc_dir, tmp_dir)
        verify_grapheme_break_against_c(link_lib, inc_dir, tmp_dir)
        print(
            f"utf8proc_parity_verify: ok (1,114,112 codepoints + OOB + grapheme break match C utf8proc "
            f"{ver}/Unicode {uver}, sha256={digest[:12]})"
        )


if __name__ == "__main__":
    main()
