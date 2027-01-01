#!/usr/bin/env python3
"""Build the static libghostty-vt library for one Rust target.

Everything stays below target/vt. build.rs links target/vt/TARGET. macOS can build
for either CPU. Linux can too with an objcopy for the other CPU, such as
OBJCOPY=llvm-objcopy or OBJCOPY=aarch64-linux-gnu-objcopy. Windows needs Visual
Studio Build Tools with the MSVC libraries for the target and a Windows SDK.
Set ZIG to use another Zig.
"""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

VT = Path(__file__).resolve().parents[1] / "target/vt"
VERSION = "1.1.0"
SOURCE = f"libghostty-vt-{VERSION}"
# SHA256SUMS of the release, signed by Ghostty.
ARCHIVES = {
    SOURCE: "e6bc7f1299b57c74c61fbf8d8a05cc102974d0a848731dae568bb7a362eee570",
    f"{SOURCE}-deps": "a4165a3ad16193a0740eb77d1b1379d43cfd90f42d42a89bf74ce21794eb5ac8",
}
ZIG_VERSION = "0.17.1"
# The wheels that the Zig project publishes. pip takes the one for this computer.
ZIG_WHEELS = (
    "ea6cc5d87b033cf0aedfbc8f9549a908cae6c50ac31f1698188fa48a74524b54",  # Linux x64
    "b7c5f02fccd40f89b999ee16a1f5ddced56e6182370f8affe494bcf8a28cf07e",  # Linux ARM64
    "4e0b4b9c02b8d0d220e9948010f860b62ff11d96abb39762eca5fa2ef3f7bc97",  # macOS x64
    "09953b6af7f64168b915180a42774f520f92d86ef6331b28e33915c7e1f0bb23",  # macOS ARM64
    "69c3dfc3aff6a297ec4017aa904782c0e450eb988982d7f675d83edce27526fb",  # Windows x64
    "27a8da5f8eaa0e76ebbc7c2594130ed4646c1101ada2ce0aa86fe580c74154b9",  # Windows ARM64
)
# Rust target: Zig target. macOS 11 is also the minimum in Info.plist.
TARGETS = {
    "x86_64-unknown-linux-gnu": "x86_64-linux-gnu",
    "aarch64-unknown-linux-gnu": "aarch64-linux-gnu",
    "x86_64-apple-darwin": "x86_64-macos.11.0",
    "aarch64-apple-darwin": "aarch64-macos.11.0",
    # Zig prefers the GNU ABI, whose static library link.exe rejects.
    "x86_64-pc-windows-msvc": "x86_64-windows-msvc",
    "aarch64-pc-windows-msvc": "aarch64-windows-msvc",
}


def host():
    lines = subprocess.check_output(("rustc", "-vV"), text=True).splitlines()
    return next(line[6:] for line in lines if line.startswith("host: "))


def unpack(name, checksum):
    file = VT / f"{name}.tar.gz"
    if not file.is_file():
        part = VT / f"{file.name}.part"
        url = f"https://release.files.ghostty.org/libghostty-vt/{VERSION}/{file.name}"
        subprocess.run(
            (
                "curl",
                "--fail",
                "--location",
                "--retry",
                "3",
                "--retry-all-errors",
                "-o",
                part,
                url,
            ),
            check=True,
        )
        part.replace(file)
    if hashlib.sha256(file.read_bytes()).hexdigest() != checksum:
        raise SystemExit(f"The checksum of {file} is wrong. Remove it and try again.")
    with tarfile.open(file) as archive:
        archive.extractall(VT, filter="data")


def patch(file, old, new):
    text = file.read_text("utf-8")
    if new and new in text:
        return
    if text.count(old) != 1:
        raise SystemExit(f"{file} has changed. Review its patch in {__file__}.")
    file.write_text(text.replace(old, new), "utf-8", newline="\n")


def zig():
    if path := os.environ.get("ZIG"):
        return path
    folder = VT / f"zig-{ZIG_VERSION}"
    path = folder / "ziglang" / ("zig.exe" if os.name == "nt" else "zig")
    if not path.is_file():
        # pip reads checksums only from a file.
        wanted = VT / "zig-requirements.txt"
        hashes = " ".join(f"--hash=sha256:{wheel}" for wheel in ZIG_WHEELS)
        wanted.write_text(f"ziglang=={ZIG_VERSION} {hashes}\n")
        command = "install --no-cache-dir --only-binary :all: --target"
        subprocess.run(
            (sys.executable, "-m", "pip", *command.split(), folder, "-r", wanted),
            check=True,
        )
    # Zig 0.17.1 cannot compile its stack traces for a static ReleaseSafe
    # library on Windows ARM64, where functions have an alignment.
    load = "try si.loadNtdllProc(@tagName(proc))"
    patch(
        folder / "ziglang/lib/std/debug/SelfInfo/Windows.zig",
        f"@ptrCast({load})",
        f"@ptrCast(@alignCast({load}))",
    )
    return path


def find_objcopy(target):
    name = os.environ.get("OBJCOPY", "objcopy")
    cpu = target.split("-")[0]
    if path := shutil.which(name):
        # GNU's lists the formats that it knows. LLVM's knows all and has no list.
        listed = subprocess.run(
            (path, "--info"), check=False, capture_output=True, text=True
        )
        wanted = {"x86_64": "elf64-x86-64", "aarch64": "elf64-littleaarch64"}[cpu]
        if listed.returncode or wanted in listed.stdout.split():
            return path
    raise SystemExit(
        f"{name} is missing or does not know {cpu}. Install LLVM and set "
        "OBJCOPY=llvm-objcopy, or install the binutils for this CPU."
    )


def use_glibc(archive, objcopy):
    """Hide Zig's copies of memcpy, strlen, log and others from our programs.

    Linked statically, they replace the faster ones of glibc in the whole program.
    Upstream does this for macOS in src/build/libsystem_override.sh.
    """
    with tempfile.TemporaryDirectory(dir=archive.parent) as work:
        # GNU ar refuses the folders in the names of these members.
        subprocess.run((zig(), "ar", "x", archive), cwd=work, check=True)
        for name, *symbols in (
            # Everything but compiler functions such as __udivti3.
            ("compiler_rt.o", "[!_]*", "__*chk*", "__aarch64_*"),
            ("ghostty-vt-static_zcu.o", "memset"),
        ):
            hide = (f"--localize-symbol={symbol}" for symbol in symbols)
            subprocess.run((objcopy, "--wildcard", *hide, Path(work, name)), check=True)
        archive.unlink()
        members = sorted(Path(work).iterdir())
        subprocess.run((zig(), "ar", "crs", archive, *members), check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", nargs="?", choices=TARGETS, default=host())
    parser.add_argument("--jobs", type=int, help="processes at a time")
    args = parser.parse_args()
    if args.target not in TARGETS:
        parser.error(f"There is no build for {args.target}.")
    options = (
        "-Demit-lib-vt",
        # One service reads the output for all sessions. Stop at a memory error
        # instead of going on with damaged data.
        "-Doptimize=ReleaseSafe",
        "-Dsimd=true",
        "-Dstrip=true",
        f"-Dtarget={TARGETS[args.target]}",
        # The oldest CPU of the target, as in Rust.
        "-Dcpu=baseline",
        f"-Dversion-string={VERSION}",
        f"-Dlib-version-string={VERSION}",
        "-Demit-xcframework=false",
        "-Demit-themes=false",
    )
    out = VT / args.target
    # Written last. A cache of this folder needs no download.
    stamp = out / "built-by.sha256"
    script = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
    if stamp.is_file() and stamp.read_text() == script:
        print(f"{out} is up to date.")
        return
    # Check this before the long build.
    objcopy = find_objcopy(args.target) if "linux" in args.target else None
    VT.mkdir(parents=True, exist_ok=True)
    for name, checksum in ARCHIVES.items():
        unpack(name, checksum)
    # Leave out the shared library, which would double the time.
    patch(
        VT / SOURCE / "build.zig",
        "if (install_lib_vt) shared.install(b.getInstallStep());",
        "",
    )
    subprocess.run(
        (
            zig(),
            "build",
            *((f"-j{args.jobs}",) if args.jobs else ()),
            *options,
            *("--system", VT / f"{SOURCE}-deps"),
            *("--prefix", out),
        ),
        cwd=VT / SOURCE,
        # Upstream warns against a cache that has served other projects.
        env={**os.environ, "ZIG_GLOBAL_CACHE_DIR": str(VT / "zig-global")},
        check=True,
    )
    shutil.copytree(VT / SOURCE / "include", out / "include", dirs_exist_ok=True)
    if objcopy:
        use_glibc(out / "lib/libghostty-vt.a", objcopy)
    stamp.write_text(script)


if __name__ == "__main__":
    main()
