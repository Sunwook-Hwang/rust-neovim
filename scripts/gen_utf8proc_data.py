#!/usr/bin/env python3
"""Generate pinned compact binary tables for Rust utf8proc from libutf8proc 2.11.3 (Unicode 17.0.0).

Format (little-endian, version 1):
  magic:            b"U8P1" (4 bytes)
  utf8proc_ver:     u8 major, u8 minor, u8 patch, u8 reserved (4 bytes)
  unicode_ver:      u8 major, u8 minor, u8 patch, u8 reserved (4 bytes)
  prop_count:       u16
  page_count:       u16
  case_count:       u32
  casefold_seq_len: u32
  props:            prop_count * 8 bytes:
                    (category: u8, combining_class: u8, bidi_class: u8,
                     flags0: u8, flags1: u8, pad0: u8, pad1: u8, pad2: u8)
  stage1:           4352 bytes (u8 page index per cp >> 8)
  stage2:           page_count * 256 bytes (u8 prop index per cp & 0xff)
  case_records:     case_count * 16 bytes:
                    (cp: u32, tolower: u32, toupper: u32, casefold_packed: u32)
  casefold_seqs:    casefold_seq_len * 4 bytes (u32 codepoints)

Usage:
  python3 scripts/gen_utf8proc_data.py [--lib /path/to/libutf8proc.{dylib,so,a} | --src /path/to/utf8proc-2.11.3] [--out crates/base/data/utf8proc_2_11_3.bin]
"""
from __future__ import annotations

import argparse
import ctypes
import hashlib
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

EXPECTED_VERSION = (2, 11, 3)
EXPECTED_UNICODE = (17, 0, 0)
UTF8PROC_CASEFOLD = 1 << 10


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


def build_shared_from_src(src_dir: Path, tmp_dir: Path) -> Path:
    c_file = src_dir / "utf8proc.c"
    if not c_file.is_file():
        raise SystemExit(f"missing {c_file}")
    ext = "dylib" if sys.platform == "darwin" else "so"
    out = tmp_dir / f"libutf8proc_2_11_3.{ext}"
    flag = "-dynamiclib" if sys.platform == "darwin" else "-shared"
    subprocess.run(
        ["cc", "-O2", "-fPIC", flag, "-I", str(src_dir), str(c_file), "-o", str(out)],
        check=True,
    )
    return out


def load_utf8proc(lib_arg: Path | None, src_arg: Path | None, tmp_dir: Path) -> ctypes.CDLL:
    if src_arg is not None:
        return ctypes.CDLL(str(build_shared_from_src(src_arg, tmp_dir)))
    if lib_arg is not None:
        if lib_arg.suffix == ".a":
            ext = "dylib" if sys.platform == "darwin" else "so"
            out = tmp_dir / f"libutf8proc_from_a.{ext}"
            if sys.platform == "darwin":
                subprocess.run(
                    ["cc", "-dynamiclib", "-Wl,-force_load", str(lib_arg), "-o", str(out)],
                    check=True,
                )
            else:
                subprocess.run(
                    ["cc", "-shared", "-Wl,--whole-archive", str(lib_arg), "-Wl,--no-whole-archive", "-o", str(out)],
                    check=True,
                )
            return ctypes.CDLL(str(out))
        return ctypes.CDLL(str(lib_arg))

    root = Path(__file__).resolve().parents[1]
    bundled_src = root / "build/portable-deps/build/src/utf8proc"
    if (bundled_src / "utf8proc.c").is_file():
        return ctypes.CDLL(str(build_shared_from_src(bundled_src, tmp_dir)))

    for candidate in (
        "/opt/homebrew/lib/libutf8proc.dylib",
        "/usr/local/lib/libutf8proc.dylib",
        "libutf8proc.dylib",
        "libutf8proc.so",
    ):
        try:
            return ctypes.CDLL(candidate)
        except OSError:
            continue
    raise SystemExit("Could not load libutf8proc 2.11.3; pass --src or --lib")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lib", type=Path, help="Path to libutf8proc.{dylib,so,a}")
    parser.add_argument("--src", type=Path, help="Path to utf8proc 2.11.3 source directory")
    parser.add_argument("--out", type=Path, help="Output binary path")
    args = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="rvi-gen-u8p-") as tmp:
        lib = load_utf8proc(args.lib, args.src, Path(tmp))
        lib.utf8proc_version.restype = ctypes.c_char_p
        lib.utf8proc_unicode_version.restype = ctypes.c_char_p
        ver = tuple(int(x) for x in lib.utf8proc_version().decode().split("."))
        uver = tuple(int(x) for x in lib.utf8proc_unicode_version().decode().split("."))
        if ver != EXPECTED_VERSION or uver != EXPECTED_UNICODE:
            raise SystemExit(
                f"Expected utf8proc {EXPECTED_VERSION} (Unicode {EXPECTED_UNICODE}), "
                f"got {ver} (Unicode {uver})"
            )

        lib.utf8proc_get_property.argtypes = [ctypes.c_int32]
        lib.utf8proc_get_property.restype = ctypes.POINTER(Utf8procProperty)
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

        # Index 0 is the unassigned / out-of-range fallback property (cp = -1).
        p_oob = lib.utf8proc_get_property(-1).contents
        props_list: list[tuple[int, int, int, int, int]] = [
            (p_oob.category, p_oob.combining_class, p_oob.bidi_class, p_oob.flags0, p_oob.flags1)
        ]
        props_map = {props_list[0]: 0}

        prop_ids: list[int] = []
        case_records: list[tuple[int, int, int, int]] = []
        casefold_seqs: list[int] = []
        dst = (ctypes.c_int32 * 8)()

        for cp in range(0x110000):
            p = lib.utf8proc_get_property(cp).contents
            assert 0 <= p.category <= 29, (cp, p.category)
            assert 0 <= p.combining_class <= 255, (cp, p.combining_class)
            assert 0 <= p.bidi_class <= 255, (cp, p.bidi_class)
            tup = (p.category, p.combining_class, p.bidi_class, p.flags0, p.flags1)
            pid = props_map.get(tup)
            if pid is None:
                pid = len(props_list)
                props_map[tup] = pid
                props_list.append(tup)
            prop_ids.append(pid)

            lo = lib.utf8proc_tolower(cp)
            up = lib.utf8proc_toupper(cp)
            n = lib.utf8proc_decompose_char(cp, dst, 8, UTF8PROC_CASEFOLD, None)
            assert 1 <= n <= 4, (cp, n)
            cf = tuple(dst[i] for i in range(n))
            if lo != cp or up != cp or cf != (cp,):
                if n == 1:
                    cf_packed = cf[0]
                else:
                    offset = len(casefold_seqs)
                    assert offset < (1 << 24)
                    casefold_seqs.extend(cf)
                    cf_packed = 0x8000_0000 | (n << 24) | offset
                case_records.append((cp, lo, up, cf_packed))

        assert len(props_list) <= 256, f"props_list overflowed u8: {len(props_list)}"

        pages_list: list[bytes] = []
        pages_map: dict[bytes, int] = {}
        stage1 = bytearray(0x110000 // 256)
        for page_idx in range(0x110000 // 256):
            page = bytes(prop_ids[page_idx * 256 : (page_idx + 1) * 256])
            idx = pages_map.get(page)
            if idx is None:
                idx = len(pages_list)
                pages_map[page] = idx
                pages_list.append(page)
            stage1[page_idx] = idx

        assert len(pages_list) <= 256, f"pages_list overflowed u8: {len(pages_list)}"

        out = bytearray()
        out += b"U8P1"
        out += struct.pack("<BBBB", ver[0], ver[1], ver[2], 0)
        out += struct.pack("<BBBB", uver[0], uver[1], uver[2], 0)
        out += struct.pack("<HHII", len(props_list), len(pages_list), len(case_records), len(casefold_seqs))
        for cat, ccc, bidi, f0, f1 in props_list:
            out += struct.pack("<BBBBBBBB", cat, ccc, bidi, f0, f1, 0, 0, 0)
        out += stage1
        for page in pages_list:
            out += page
        for cp, lo, up, cf_packed in case_records:
            out += struct.pack("<IIII", cp, lo, up, cf_packed)
        for cp in casefold_seqs:
            out += struct.pack("<I", cp)

        root = Path(__file__).resolve().parents[1]
        dest = args.out or (root / "crates/base/data/utf8proc_2_11_3.bin")
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(out)
        digest = hashlib.sha256(out).hexdigest()
        print(
            f"Wrote {dest} ({len(out)} B, sha256={digest}): {len(props_list)} props, "
            f"{len(pages_list)} pages, {len(case_records)} case records, "
            f"{len(casefold_seqs)} casefold seq entries"
        )


if __name__ == "__main__":
    main()
