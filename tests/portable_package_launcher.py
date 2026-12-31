#!/usr/bin/env python3
"""Verify portable package launcher mode and linker flags across platforms."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
PACKAGE_SCRIPT = ROOT / "scripts/package-portable.py"
BUILD_SCRIPT = ROOT / "scripts/build-portable.sh"
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"


def verify_build_script_linker_flags() -> None:
    text = BUILD_SCRIPT.read_text()
    assert '-Wl,--enable-new-dtags' in text, (
        "expected Linux new-dtags flag in scripts/build-portable.sh"
    )
    assert '-Wl,-rpath,\\$ORIGIN/../lib' in text, (
        "expected Linux $ORIGIN/../lib RUNPATH in scripts/build-portable.sh"
    )
    assert 'rm -rf "$package"' in text, (
        "expected staging directory cleanup before install in scripts/build-portable.sh"
    )
    assert 'CMAKE_OSX_DEPLOYMENT_TARGET=15.0' in text, (
        "expected CMAKE_OSX_DEPLOYMENT_TARGET=15.0 in scripts/build-portable.sh"
    )
    assert 'RELEASE_TAG' in text, (
        "expected RELEASE_TAG guard in scripts/build-portable.sh"
    )


def licence_texts() -> list[str]:
    """The files of the repository that a package has to have in licenses/, at the same place."""
    files = [ROOT / name for name in ("LICENSE", "LICENSE-MIT", "NOTICE")]
    files += [*ROOT.glob("crates/*/LICENSE"), *ROOT.glob("crates/*/COPYING")]
    files += [f for f in ROOT.glob("third_party/*/*") if f.is_file() and f.parent.name != "neovim"]
    return sorted(str(f.relative_to(ROOT)) for f in files)


def copy_licence_texts(root: Path) -> None:
    for name in licence_texts():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / name, root / name)


def _setup_fixture(root: Path) -> Path:
    for path in (
        "scripts",
        "docs",
        "third_party/neovim",
        "build/portable-deps/build/src",
        "package/usr/bin",
        "package/usr/lib/nvim",
    ):
        (root / path).mkdir(parents=True)
    shutil.copy2(PACKAGE_SCRIPT, root / "scripts")
    shutil.copy2(ROOT / "scripts/split_debug_symbols.py", root / "scripts")
    # The list of the crates needs cargo and has its own test.
    (root / "scripts/crate_licences.py").write_text("")
    # Help install needs a real editor; the stub only records the call.
    (root / "scripts/check_package_runtime.py").write_text("def runtime_file_errors(runtime):\n    return []\n")
    (root / "scripts/install_rvim_help.py").write_text(
        "import sys, pathlib\n"
        "d = pathlib.Path(sys.argv[1]) / 'doc'\n"
        "d.mkdir(exist_ok=True)\n"
        "(d / 'rvim.txt').write_text('stub')\n"
    )
    (root / "docs/release.json").write_text("{}")
    (root / "third_party/neovim/LICENSE.txt").write_text("license")
    copy_licence_texts(root)
    (root / "runtime/lua/vim/_core").mkdir(parents=True)
    (root / "runtime/lua/vim/_core/server.lua").write_text("-- vendored\n")
    (root / "package/usr/bin/nvim").write_bytes(b"fake-bin")
    luajit_jit = root / "build/portable-deps/usr/share/luajit-2.1/jit"
    luajit_jit.mkdir(parents=True)
    for name in ("p.lua", "v.lua", "vmdef.lua"):
        (luajit_jit / name).write_text("-- luajit\n")
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    subprocess.run(
        [
            "git",
            "-C",
            str(root),
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-qm",
            "package fixture",
        ],
        check=True,
    )
    return root / "package"


def verify_package_launchers() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-pkg-launcher-") as tmp:
        tools = Path(tmp) / "tools"
        tools.mkdir()
        (tools / "otool").write_text(
            "#!/bin/sh\necho 'bin:'\necho '  /usr/lib/libSystem.B.dylib (compat)'\n"
        )
        (tools / "otool").chmod(0o755)
        (tools / "codesign").write_text("#!/bin/sh\nexit 0\n")
        (tools / "codesign").chmod(0o755)
        env = os.environ | {"PATH": str(tools) + os.pathsep + os.environ["PATH"], "RELEASE_TAG": "v0.3.0"}

        # macOS: direct relative symlink to usr/bin/nvim (no /bin/sh wrapper)
        mac_root = Path(tmp).resolve() / "mac-project"
        mac_pkg = _setup_fixture(mac_root)
        (mac_pkg / "usr/share/nvim/runtime").mkdir(parents=True)
        subprocess.run(
            [sys.executable, str(mac_root / "scripts/package-portable.py"), "macos-arm64", str(mac_pkg)],
            env=env,
            cwd=mac_root,
            check=True,
        )
        mac_launcher = mac_pkg / "rvim"
        assert mac_launcher.is_symlink(), "expected macOS portable rvim to be a symlink"
        assert os.readlink(mac_launcher) == "usr/bin/nvim", os.readlink(mac_launcher)
        assert os.readlink(mac_pkg / "rvi") == "rvim", "expected the deprecated rvi alias -> rvim"
        assert (mac_pkg / "usr/share/nvim/runtime/lua/vim/_core/server.lua").read_text() == "-- vendored\n", (
            "expected macOS portable bundle to carry the vendored runtime/ over the installed runtime"
        )
        assert (mac_pkg / "usr/share/nvim/runtime/doc/rvim.txt").is_file(), "help not installed"
        for name in licence_texts():
            assert (mac_pkg / "licenses" / name).read_bytes() == (ROOT / name).read_bytes(), name

        # Re-running packaging on an existing package directory replaces the symlink cleanly.
        subprocess.run(
            [sys.executable, str(mac_root / "scripts/package-portable.py"), "macos-arm64", str(mac_pkg)],
            env=env,
            cwd=mac_root,
            check=True,
        )
        assert mac_launcher.is_symlink() and os.readlink(mac_launcher) == "usr/bin/nvim"

        # Linux: direct relative symlink to usr/bin/nvim (no LD_LIBRARY_PATH / VIMRUNTIME wrapper)
        lin_root = Path(tmp).resolve() / "lin-project"
        lin_pkg = _setup_fixture(lin_root)
        (lin_pkg / "usr/share/nvim/runtime").mkdir(parents=True)
        subprocess.run(
            [sys.executable, str(lin_root / "scripts/package-portable.py"), "linux-x86_64", str(lin_pkg)],
            env=env,
            cwd=lin_root,
            check=True,
        )
        lin_launcher = lin_pkg / "rvim"
        assert lin_launcher.is_symlink(), "expected Linux portable rvim to be a direct symlink"
        assert os.readlink(lin_launcher) == "usr/bin/nvim", os.readlink(lin_launcher)
        assert os.readlink(lin_pkg / "rvi") == "rvim", "expected the deprecated rvi alias -> rvim"

        # Linux ELF audit: libgcc_s.so.1 is treated as a system library (not bundled),
        # usr/bin/nvim must carry $ORIGIN/../lib RUNPATH, and bundled usr/lib/*.so*
        # must be patched with and audited for $ORIGIN RUNPATH.
        fake_syslib = Path(tmp) / "fake_libgcc_s.so.1"
        fake_syslib.write_bytes(b"\x7fELFfake-libgcc")
        fake_bundled = Path(tmp) / "fake_libcustom.so.1"
        fake_bundled.write_bytes(b"\x7fELFfake-custom")
        patchelf_log = Path(tmp) / "patchelf.log"
        (tools / "patchelf").write_text(
            "#!/bin/sh\n"
            f'printf "%s\\n" "$*" >> "{patchelf_log}"\n'
        )
        (tools / "patchelf").chmod(0o755)
        (tools / "ldd").write_text(
            "#!/bin/sh\n"
            f'echo "  libc.so.6 => /lib64/libc.so.6 (0x0)"\n'
            f'echo "  libgcc_s.so.1 => {fake_syslib} (0x0)"\n'
            f'echo "  libcustom.so.1 => {fake_bundled} (0x0)"\n'
        )
        (tools / "ldd").chmod(0o755)
        (tools / "readelf").write_text(
            "#!/bin/sh\n"
            'if [ "$1" = "-d" ]; then\n'
            '  case "$2" in\n'
            '    */usr/bin/nvim)\n'
            "      printf '%s\\n' ' 0x000000000000001d (RUNPATH) Library runpath: [$ORIGIN/../lib]'\n"
            '      ;;\n'
            '    *)\n'
            "      printf '%s\\n' ' 0x000000000000001d (RUNPATH) Library runpath: [$ORIGIN]'\n"
            '      ;;\n'
            '  esac\n'
            'else\n'
            '  echo "  0x0010: Name: GLIBC_2.28"\n'
            'fi\n'
        )
        (tools / "readelf").chmod(0o755)
        (tools / "objcopy").write_text(
            '#!/bin/sh\nif [ "$1" = --only-keep-debug ]; then cp "$2" "$3"; fi\n'
        )
        (tools / "objcopy").chmod(0o755)
        elf_root = Path(tmp).resolve() / "lin-elf-project"
        elf_pkg = _setup_fixture(elf_root)
        (elf_pkg / "usr/bin/nvim").write_bytes(b"\x7fELFfake-nvim")
        subprocess.run(
            [sys.executable, str(elf_root / "scripts/package-portable.py"), "linux-x86_64", str(elf_pkg)],
            env=env,
            cwd=elf_root,
            check=True,
        )
        assert not (elf_pkg / "usr/lib/libgcc_s.so.1").exists(), "libgcc_s.so.1 must not be bundled"
        assert (elf_root / "artifacts/rust-neovim-linux-x86_64-debug.tar.gz").is_file(), (
            "nvim debug symbols must ship as an archive next to the package"
        )
        assert not list(elf_pkg.rglob("*.debug")), "debug symbols must not ship inside the package"
        assert (elf_pkg / "usr/lib/libcustom.so.1").is_file(), "non-system shared lib must be bundled"
        patchelf_calls = patchelf_log.read_text()
        assert "--set-rpath $ORIGIN" in patchelf_calls and "libcustom.so.1" in patchelf_calls, patchelf_calls

        # Missing RUNPATH on usr/bin/nvim must fail packaging audit.
        (tools / "readelf").write_text(
            "#!/bin/sh\n"
            'if [ "$1" = "-d" ]; then\n'
            '  echo " 0x0000000000000001 (NEEDED) Shared library: [libc.so.6]"\n'
            'else\n'
            '  echo "  0x0010: Name: GLIBC_2.28"\n'
            'fi\n'
        )
        bad_runpath = subprocess.run(
            [sys.executable, str(elf_root / "scripts/package-portable.py"), "linux-x86_64", str(elf_pkg)],
            env=env,
            cwd=elf_root,
            capture_output=True,
            text=True,
        )
        assert bad_runpath.returncode != 0 and "RUNPATH" in bad_runpath.stderr, bad_runpath.stderr

        # Missing $ORIGIN RUNPATH on a bundled .so must also fail packaging audit.
        (tools / "readelf").write_text(
            "#!/bin/sh\n"
            'if [ "$1" = "-d" ]; then\n'
            '  case "$2" in\n'
            '    */usr/bin/nvim)\n'
            "      printf '%s\\n' ' 0x000000000000001d (RUNPATH) Library runpath: [$ORIGIN/../lib]'\n"
            '      ;;\n'
            '    *)\n'
            '      echo " 0x0000000000000001 (NEEDED) Shared library: [libc.so.6]"\n'
            '      ;;\n'
            '  esac\n'
            'else\n'
            '  echo "  0x0010: Name: GLIBC_2.28"\n'
            'fi\n'
        )
        bad_lib_runpath = subprocess.run(
            [sys.executable, str(elf_root / "scripts/package-portable.py"), "linux-x86_64", str(elf_pkg)],
            env=env,
            cwd=elf_root,
            capture_output=True,
            text=True,
        )
        assert bad_lib_runpath.returncode != 0 and "bundled library" in bad_lib_runpath.stderr, (
            bad_lib_runpath.stderr
        )

        # Both platforms: Linux ships the tar.gz only, so no single-file image
        # launcher or its no-FUSE/noexec guidance remains in the package.
        for pkg in (mac_pkg, lin_pkg):
            readme = (pkg / "README.txt").read_text()
            assert "EXTRACT_AND_RUN" not in readme and "noexec" not in readme, readme
            assert not (pkg / "AppRun").exists(), f"unexpected AppRun in {pkg}"


def verify_macos_portable_runtime_discovery() -> None:
    if not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        return
    with tempfile.TemporaryDirectory(prefix="rvi-portable-rt-") as tmp:
        pkg = Path(tmp) / "rust-neovim-macos-arm64"
        (pkg / "usr/bin").mkdir(parents=True)
        (pkg / "usr/share/nvim").mkdir(parents=True)
        staged_bin = pkg / "usr/bin/nvim"
        shutil.copy2(NVIM_BIN, staged_bin)
        (pkg / "usr/share/nvim/runtime").symlink_to(RUNTIME_DIR)
        rvim_link = pkg / "rvim"
        rvim_link.symlink_to("usr/bin/nvim")
        alias = pkg / "rvi"
        alias.symlink_to("rvim")

        link_dir = Path(tmp) / "link directory"
        link_dir.mkdir()
        (link_dir / "absolute").symlink_to(rvim_link)
        chained = link_dir / "ruvi"
        chained.symlink_to("absolute")

        env = editor_env(staged_bin)
        del env["VIMRUNTIME"]  # the editor has to find it
        expected_rt = str((pkg / "usr/share/nvim/runtime").resolve())
        expected_prog = str(staged_bin.resolve())
        for exe in (rvim_link, alias, chained):
            proc = subprocess.run(
                [
                    str(exe),
                    "--headless",
                    "-u",
                    "NONE",
                    "-i",
                    "NONE",
                    "-n",
                    "-c",
                    'lua io.stdout:write((vim.uv.fs_realpath(vim.env.VIMRUNTIME) or "") .. "\\n" .. (vim.uv.fs_realpath(vim.v.progpath) or "") .. "\\n"); vim.cmd("qa!")',
                ],
                env=env,
                capture_output=True,
                text=True,
                timeout=20,
            )
            assert proc.returncode == 0, f"exe={exe} err={proc.stderr}"
            lines = proc.stdout.splitlines()
            assert lines == [expected_rt, expected_prog], (
                f"exe={exe} got {lines!r}, expected {[expected_rt, expected_prog]!r}"
            )


def verify_replace_linux_package_atomic() -> None:
    import tarfile

    replace_script = ROOT / "scripts/replace-linux-package.sh"
    with tempfile.TemporaryDirectory(prefix="rvi-replace-atomic-") as tmp:
        td = Path(tmp)
        src = td / "src/rust-neovim-linux-x86_64"
        (src / "usr/bin").mkdir(parents=True)
        (src / "usr/share/nvim/runtime/doc").mkdir(parents=True)
        (src / "usr/bin/nvim").write_text("#!/bin/sh\necho new-version\n")
        (src / "usr/bin/nvim").chmod(0o755)
        (src / "rvim").symlink_to("usr/bin/nvim")
        (src / "usr/share/nvim/runtime/doc/help.txt").write_text("help\n")

        arc = td / "rust-neovim-linux-x86_64.tar.gz"
        with tarfile.open(arc, "w:gz") as tf:
            tf.add(src, arcname="rust-neovim-linux-x86_64")

        # 1. Existing package with a locked child dir: swap still succeeds atomically
        #    and leaves the new package live at target (never half-deleted).
        target = td / "rust-neovim-linux-x86_64"
        (target / "usr/bin").mkdir(parents=True)
        (target / "usr/bin/nvim").write_text("#!/bin/sh\necho old-version\n")
        (target / "usr/bin/nvim").chmod(0o755)
        (target / "rvi").symlink_to("usr/bin/nvim")
        locked = target / "zzz_locked"
        locked.mkdir()
        (locked / "keep").write_text("x")
        locked.chmod(0o500)
        try:
            proc = subprocess.run(
                ["sh", str(replace_script), str(arc)],
                cwd=td,
                capture_output=True,
                text=True,
            )
            assert proc.returncode == 0, f"atomic replace failed: {proc.stderr}"
            out = subprocess.check_output([str(target / "rvim")], text=True).strip()
            assert out == "new-version", out
        finally:
            for leftover in td.glob(".rust-neovim-update.*/old/zzz_locked"):
                leftover.chmod(0o700)
            if locked.exists():
                locked.chmod(0o700)

        # 2. Invalid archive leaves existing installed package completely intact.
        bad_src = td / "bad_src/rust-neovim-linux-x86_64"
        bad_src.mkdir(parents=True)
        (bad_src / "README.txt").write_text("incomplete\n")
        bad_arc = td / "bad.tar.gz"
        with tarfile.open(bad_arc, "w:gz") as tf:
            tf.add(bad_src, arcname="rust-neovim-linux-x86_64")
        bad_proc = subprocess.run(
            ["sh", str(replace_script), str(bad_arc)],
            cwd=td,
            capture_output=True,
            text=True,
        )
        assert bad_proc.returncode != 0, "expected bad archive to fail"
        assert subprocess.check_output([str(target / "rvim")], text=True).strip() == "new-version"


def verify_rvi_build_lib_priority() -> None:
    rustc = shutil.which("rustc")
    if not rustc:
        return
    build_rs = (ROOT / "crates/rvi/build.rs").read_text()
    harness = build_rs.replace("fn main() {", "fn _orig_main() {") + r"""
fn main() {
    let base = std::env::temp_dir().join(format!("rvi-lib-prio-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let prefix_lib = base.join("prefix/lib");
    let sys_lib = base.join("usr/lib");
    let both_lib = base.join("both/lib");
    std::fs::create_dir_all(&prefix_lib).unwrap();
    std::fs::create_dir_all(&sys_lib).unwrap();
    std::fs::create_dir_all(&both_lib).unwrap();

    // Earlier prefix static archive must win over later system shared library.
    std::fs::write(prefix_lib.join("liblpeg.a"), b"static").unwrap();
    std::fs::write(sys_lib.join("liblpeg.so"), b"dylib").unwrap();
    assert_eq!(
        find_lib_kind(&[prefix_lib.clone(), sys_lib.clone()], "lpeg", false, "so"),
        "static"
    );

    // Earlier prefix shared library must win over later system static archive.
    std::fs::write(prefix_lib.join("libfoo.so"), b"dylib").unwrap();
    std::fs::write(sys_lib.join("libfoo.a"), b"static").unwrap();
    assert_eq!(
        find_lib_kind(&[prefix_lib.clone(), sys_lib.clone()], "foo", true, "so"),
        "dylib"
    );

    // Within the same directory, prefer_static still decides.
    std::fs::write(both_lib.join("libbar.a"), b"static").unwrap();
    std::fs::write(both_lib.join("libbar.so"), b"dylib").unwrap();
    assert_eq!(find_lib_kind(&[both_lib.clone()], "bar", true, "so"), "static");
    assert_eq!(find_lib_kind(&[both_lib.clone()], "bar", false, "so"), "dylib");

    let _ = std::fs::remove_dir_all(&base);
}
"""
    with tempfile.TemporaryDirectory(prefix="rvi-build-rs-test-") as td:
        src = Path(td) / "test_build_rs.rs"
        exe = Path(td) / "test_build_rs"
        src.write_text(harness)
        subprocess.run([rustc, "-A", "dead_code", str(src), "-o", str(exe)], check=True)
        subprocess.run([str(exe)], check=True)


def main() -> None:
    verify_build_script_linker_flags()
    verify_package_launchers()
    verify_replace_linux_package_atomic()
    verify_rvi_build_lib_priority()
    verify_macos_portable_runtime_discovery()
    print("portable_package_launcher: ok")


if __name__ == "__main__":
    main()
