"""Bundle platform libraries and audit the portable release's dependencies."""
from pathlib import Path
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

platform, package_arg = sys.argv[1:]
if platform not in ("linux-x86_64", "macos-arm64"):
    raise SystemExit(f"Unsupported platform: {platform}")
release_tag = os.environ.get("RELEASE_TAG", "").strip()
if not release_tag:
    raise SystemExit("RELEASE_TAG environment variable must be set (e.g. RELEASE_TAG=v0.3.0)")
root = Path(__file__).resolve().parents[1]
package = Path(package_arg).resolve()
lib = package / "usr/lib"
lib.mkdir(parents=True, exist_ok=True)
# Ship nvim without debug info; its symbols become a separate asset next to the tarball.
nvim_binary = package / "usr/bin/nvim"
if nvim_binary.is_file() and nvim_binary.read_bytes()[:4] in (b"\x7fELF", b"\xcf\xfa\xed\xfe"):
    from split_debug_symbols import split_debug_symbols
    split_debug_symbols(platform, nvim_binary, package.parent / "artifacts" / f"rust-neovim-{platform}-debug.tar.gz")
elfs = [p for p in package.rglob("*") if p.is_file() and p.read_bytes()[:4] == b"\x7fELF"]
if platform == "linux-x86_64":
    # Use the host glibc/loader/libgcc_s; bundle only non-system libraries.
    # Every glibc >= 2.28 distro ships libgcc_s.so.1, and bundling an older
    # manylinux copy would shadow newer host symbols in child processes.
    system_libraries = {
        "libc.so.6", "libm.so.6", "libdl.so.2", "libpthread.so.0",
        "librt.so.1", "libresolv.so.2", "libutil.so.1", "libanl.so.1",
        "libgcc_s.so.1",
    }
    pending = list(elfs)
    bundled = set()
    while pending:
        binary = pending.pop()
        output = subprocess.run(["ldd", str(binary)], text=True, capture_output=True, check=True).stdout
        for line in output.splitlines():
            name, separator, target = line.strip().partition(" => ")
            if not separator:
                continue
            if target == "not found":
                raise SystemExit(f"Unresolved dependency in {binary}: {name}")
            path = target.rsplit(" (", 1)[0]
            if not path.startswith("/"):
                continue
            if name in system_libraries or name in bundled:
                continue
            destination = lib / name
            shutil.copy2(path, destination, follow_symlinks=True)
            # DT_RUNPATH on usr/bin/nvim is not transitive in glibc ld.so; give
            # every bundled .so its own $ORIGIN RUNPATH so transitive bundled
            # dependencies resolve without LD_LIBRARY_PATH.
            patchelf = shutil.which("patchelf")
            if patchelf is None:
                raise SystemExit(f"patchelf is required to set $ORIGIN RUNPATH on bundled library: {destination}")
            subprocess.run([patchelf, "--set-rpath", "$ORIGIN", str(destination)], check=True)
            bundled.add(name)
            pending.append(destination)
    bundled_elfs = [p for p in lib.iterdir() if p.is_file() and p.read_bytes()[:4] == b"\x7fELF"]
    for binary in elfs + bundled_elfs:
        if binary.read_bytes()[:4] != b"\x7fELF":
            continue
        version_info = subprocess.check_output(["readelf", "--version-info", str(binary)], text=True)
        for version in re.findall(r"Name: (GLIBC_[A-Za-z0-9_.]+)", version_info):
            match = re.fullmatch(r"GLIBC_(\d+)\.(\d+)(?:\.(\d+))?", version)
            if match is None or tuple(int(x or 0) for x in match.groups()) > (2, 28, 0):
                raise SystemExit(f"Unsupported glibc requirement {version}: {binary}")
    nvim_bin = package / "usr/bin/nvim"
    if nvim_bin.is_file() and nvim_bin.read_bytes()[:4] == b"\x7fELF":
        dynamic = subprocess.check_output(["readelf", "-d", str(nvim_bin)], text=True)
        if not re.search(r"\((?:RUNPATH|RPATH)\).*\[[^\]]*\$ORIGIN/\.\./lib[^\]]*\]", dynamic):
            raise SystemExit(f"Missing $ORIGIN/../lib RUNPATH in {nvim_bin}")
    for shared in bundled_elfs:
        dynamic = subprocess.check_output(["readelf", "-d", str(shared)], text=True)
        if not re.search(r"\((?:RUNPATH|RPATH)\).*\[[^\]]*\$ORIGIN(?::|\]|$)", dynamic):
            raise SystemExit(f"Missing $ORIGIN RUNPATH in bundled library {shared}")

else:
    # Bundled Neovim dependencies should be static; require only macOS libraries.
    for binary in [package / "usr/bin/nvim", *list((lib / "nvim").rglob("*.so"))]:
        output = subprocess.check_output(["otool", "-L", str(binary)], text=True)
        for line in output.splitlines()[1:]:
            dependency = line.strip().split(" (", 1)[0]
            if not dependency.startswith(("/usr/lib/", "/System/Library/")):
                raise SystemExit(f"Unbundled macOS dependency in {binary}: {dependency}")
    subprocess.run(["codesign", "--force", "--sign", "-", str(package / "usr/bin/nvim")], check=True)
    # rustc's own strip may fail (rust-objcopy without libLLVM); a debug map names paths of the build machine.
    helper = package / "usr/bin/rvim-pty-helper"
    if helper.is_file() and helper.read_bytes()[:4] == b"\xcf\xfa\xed\xfe":
        subprocess.run(["strip", "-S", str(helper)], check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", str(helper)], check=True)

# Lay the vendored runtime (`runtime/`, with its declared local modifications) over
# the staged one; doc/tags and LuaJIT's modules are added below.
# Only merge when `usr/share/nvim/runtime` is an existing real directory so we
# never pre-create an empty stub before runtime placement or mutate a symlink.
runtime_dst = package / "usr/share/nvim/runtime"
if runtime_dst.is_dir() and not runtime_dst.is_symlink():
    shutil.copytree(root / "runtime", runtime_dst, dirs_exist_ok=True)
    # LuaJIT's jit/*.lua (`require('jit.p')`, `jit.v`, ...) from the LuaJIT we link;
    # vmdef.lua is generated by that build. Without them a host lacking LuaJIT has none.
    luajit_jit = root / "build/portable-deps/usr/share/luajit-2.1/jit"
    if not all((luajit_jit / name).is_file() for name in ("p.lua", "v.lua", "vmdef.lua")):
        raise SystemExit(f"LuaJIT jit modules (p.lua, v.lua, vmdef.lua) missing in {luajit_jit}")
    shutil.copytree(luajit_jit, runtime_dst / "lua/jit", dirs_exist_ok=True)
    # rvim help (`runtime/doc/rvim*.txt`) + rebuilt `doc/tags`.
    subprocess.run([sys.executable, str(root / "scripts/install_rvim_help.py"),
                    str(runtime_dst), str(package / "usr/bin/nvim")], check=True)
    from check_package_runtime import runtime_file_errors
    errors = runtime_file_errors(runtime_dst)
    if errors:
        raise SystemExit("Package runtime:\n  " + "\n  ".join(errors))
# Both platforms resolve bundled libraries via RUNPATH ($ORIGIN/../lib on Linux,
# system libraries only on macOS) and auto-discover <prefix>/share/nvim/runtime
# from the resolved executable path without exporting LD_LIBRARY_PATH or
# overriding a user's VIMRUNTIME. A direct relative symlink avoids /bin/sh
# wrapper overhead and child environment pollution.
# `rvim` is the launch command.
for name, target in (("rvim", "usr/bin/nvim"), ("rvi", "rvim")):  # rvi: deprecated alias, one release
    link = package / name
    if link.exists() or link.is_symlink():
        link.unlink()
    link.symlink_to(target)
(package / "README.txt").write_text(
    "rust-neovim (rvim): portable Neovim-compatible editor with a Rust core.\n"
    "Run ./rvim or ./rvim --clean. Keep this directory intact.\n"
    "./rvi still works in this release but is deprecated and will be removed: use ./rvim.\n"
    "Linux x86_64: requires host glibc 2.28 or later.\n"
    "Non-system libraries are bundled; extra native modules need compatible glibc.\n"
    "macOS: Apple Silicon, macOS 15 or later.\n"
    "External plugins, language servers and tools are installed separately.\n"
    "This is a changed version of Neovim. Licenses: licenses/. Source and contact:\n"
    "https://github.com/Sunwook-Hwang/rust-neovim\n"
)
head_rev = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
branch = os.environ.get("RELEASE_BRANCH", "").strip()
if not branch:
    raw_branch = subprocess.check_output(["git", "rev-parse", "--abbrev-ref", "HEAD"], cwd=root, text=True).strip()
    branch = "main" if raw_branch == "HEAD" else raw_branch
upstream_toml = root / "third_party/neovim/UPSTREAM.toml"
upstream_rev = ""
if upstream_toml.is_file():
    m = re.search(r'^revision\s*=\s*"([^"]+)"', upstream_toml.read_text(), re.MULTILINE)
    if m:
        upstream_rev = m.group(1)
tag_lower = release_tag.lower()
is_stable_semver = re.fullmatch(r"v?\d+\.\d+\.\d+", release_tag) is not None
if os.environ.get("RELEASE_CHANNEL", "").strip():
    channel = os.environ["RELEASE_CHANNEL"].strip()
elif is_stable_semver:
    channel = "stable"
elif "experimental" in tag_lower:
    channel = "experimental"
else:
    channel = "prerelease"
experimental = channel == "experimental"
nvim_bin_path = package / "usr/bin/nvim"
binary_sha256 = hashlib.sha256(nvim_bin_path.read_bytes()).hexdigest() if nvim_bin_path.is_file() else ""
metadata = {
    "version": release_tag,
    "tag": release_tag,
    "channel": channel,
    "experimental": experimental,
    "branch": branch,
    "commit": head_rev,
    "source_revision": head_rev,
    "package_revision": head_rev,
    "upstream_revision": upstream_rev,
    "features": ["rust-core"],
    "launcher": "rvim",
    "platform": platform,
    "runtime": "host glibc >= 2.28" if platform.startswith("linux") else "macOS system libraries",
    "binary_sha256": binary_sha256,
}
(package / "RELEASE.json").write_text(json.dumps(metadata, indent=2) + "\n")
licenses = package / "licenses"
licenses.mkdir(exist_ok=True)
# At the same place as in the repository, because NOTICE names them there.
for name in (
    "LICENSE",
    "LICENSE-MIT",
    "NOTICE",
    "crates/lpeg/LICENSE",
    "crates/xdiff/COPYING",
    "third_party/mimalloc/LICENSE",
    "third_party/ncurses/COPYING",
    "third_party/objc2/LICENSE-MIT.txt",
    "third_party/unibilium/GPLv3",
    "third_party/unibilium/LGPLv3",
    "third_party/unibilium/LICENSE",
    "third_party/unicode/license.txt",
    "third_party/utf8proc/LICENSE.md",
):
    (licenses / name).parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(root / name, licenses / name)
shutil.copy2(root / "third_party/neovim/LICENSE.txt", licenses / "Neovim-LICENSE.txt")
subprocess.run([sys.executable, str(root / "scripts/crate_licences.py"), str(licenses / "crates")], check=True)
for source in (root / "build/portable-deps/build/src").iterdir():
    if not source.is_dir():
        continue
    for name in ("LICENSE*", "COPYING*", "COPYRIGHT*"):
        for license_file in source.glob(name):
            if license_file.is_file():
                dest = licenses / source.name
                dest.mkdir(exist_ok=True)
                shutil.copy2(license_file, dest / license_file.name)
    unicode = source / "lib/src/unicode/LICENSE"  # in Tree-sitter
    if unicode.is_file():
        (licenses / source.name).mkdir(exist_ok=True)
        shutil.copy2(unicode, licenses / source.name / "LICENSE-unicode")
