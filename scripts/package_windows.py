#!/usr/bin/env python3
"""Build the installer and the portable ZIP for one CPU on Windows.

An x64 computer can build for both CPUs. Install Rust, Visual Studio Build Tools
with the MSVC libraries for the target, a Windows SDK, pip, Git and Inno Setup 6.7.
Build FFmpeg first on another system, as scripts/build_ffmpeg.py explains.
"""

import argparse
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROGRAMS = ROOT / "packaging/windows/programs"
DESKTOP = ROOT / "native-ui"
MACHINES = {"x86_64": 0x8664, "aarch64": 0xAA64}
HOST = "aarch64" if platform.machine().lower() == "arm64" else "x86_64"


def run(*command, **options):
    return subprocess.run(command, cwd=ROOT, check=True, **options)


def text(*command):
    return run(*command, stdout=subprocess.PIPE, encoding="utf-8").stdout


def cargo(action, manifest, *arguments):
    if action == "build":
        # Also if CARGO_TARGET_DIR names another folder.
        arguments = ("--target-dir", manifest.parent / "target", *arguments)
    run("cargo", action, "--manifest-path", manifest, "--locked", *arguments)


def payload():
    """The Linux payload is the one list of programs and notices."""
    # The bash.exe on PATH can belong to WSL.
    git = Path(text("git", "--exec-path").strip())
    bash = git.parents[2] / "bin/bash.exe"
    return text(bash, "scripts/install.sh", "--payload").splitlines()


def set_manifest(program):
    """GPUI links its own manifest, without UTF-8 and long paths."""
    kits = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    tool = max(kits.glob("*/x64/mt.exe"))
    manifest = ROOT / "packaging/windows/gladterm.manifest"
    run(tool, "-nologo", "-manifest", manifest, f"-outputresource:{program};#1")


def check_program(path, arch, test):
    data = path.read_bytes()
    header = int.from_bytes(data[0x3C:0x40], "little")
    if int.from_bytes(data[header + 4 : header + 6], "little") != MACHINES[arch]:
        raise SystemExit(f"Check the CPU architecture of {path.name}.")
    if b"vcruntime140" in data.lower():
        raise SystemExit(f"{path.name} needs the Visual C++ runtime. Link it.")
    lower = data.lower()
    for folder in (Path.home(), ROOT):
        for form in (str(folder), folder.as_posix()):
            if form.lower().encode() in lower:
                message = f"Remove the local build path from {path.name}."
                if not test:
                    raise SystemExit(message)
                print(f"::warning::{message}")


def build(target, placeholder):
    flags = [
        # Clean installations of Windows lack the Visual C++ runtime.
        "-Ctarget-feature=+crt-static",
        "-Clink-arg=/PDBALTPATH:%_PDB%",
        f"--remap-path-prefix={Path.home()}=/builder",
        f"--remap-path-prefix={ROOT}=/source",
    ]
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    release = ("--release", "--target", target)
    if placeholder != "all":
        run(sys.executable, "-X", "utf8", "scripts/build_ghostty.py", target)
    cargo(
        "build",
        PROGRAMS / "Cargo.toml",
        *release,
        *(["--features", "placeholder"] if placeholder else []),
    )
    for project, stand_in in ((ROOT, ("all",)), (DESKTOP, ("all", "desktop"))):
        # The notices cover the real programs in any case, and list the crates
        # for this computer as well as for the target.
        cargo("fetch", project / "Cargo.toml")
        if placeholder not in stand_in:
            engine = ("--features", "ghostty") if project == ROOT else ()
            cargo("build", project / "Cargo.toml", *release, *engine)


def stage(folder, target, placeholder):
    licenses = folder / "licenses"
    licenses.mkdir(parents=True)
    extra = PROGRAMS / "target" / target / "release"
    shutil.copy(extra / "gladterm-start.exe", folder)
    others = {
        "native-ui/target/release/7zz": "scripts/fetch_7zip.py",
        "native-ui/target/release/ffmpeg": "scripts/build_ffmpeg.py",
    }
    for name in payload():
        file = ROOT / name
        if name in others:
            run(
                *(sys.executable, "-X", "utf8", others[name]),
                *("--target", target, folder),
            )
        elif "target/release/" in name:
            desktop = name.startswith("native-ui/")
            release = (DESKTOP if desktop else ROOT) / "target" / target / "release"
            if placeholder == "all" or (placeholder and desktop):
                release = extra
            shutil.copy(release / f"{file.name}.exe", folder)
        elif name == "assets/lucide/LICENSE":
            shutil.copy(file, licenses / "lucide-license")
        elif name in ("LICENSE", "NOTICE.md", "SECURITY.md") or name.startswith(
            ("licenses/", "assets/fonts/")
        ):
            shutil.copy(file, licenses)
    texts = licenses / "THIRD-PARTY-LICENSES.txt"
    run(
        sys.executable,
        "-X",
        "utf8",
        "scripts/license_texts.py",
        "--target",
        target,
        texts,
    )
    if not placeholder:
        set_manifest(folder / "gladterm-ui.exe")
        # Runs on this computer. The same target reuses what is built already.
        host = ("--release", "--target", f"{HOST}-pc-windows-msvc")
        project = ("--locked", "--manifest-path", DESKTOP / "Cargo.toml")
        with texts.open("ab") as file:
            run(
                *("cargo", "run", *project, *host, "--example", "syntax_notices"),
                stdout=file,
            )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arch", nargs="?", choices=MACHINES, default=HOST)
    parser.add_argument(
        "--placeholder",
        choices=("all", "desktop"),
        help="package small stand-ins for these programs to test the installer",
    )
    parser.add_argument(
        "--release", action="store_true", help="leave out the mark of a test build"
    )
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.error("Build on Windows.")
    # Name the commit in --version. Sources without Git must supply it themselves.
    if (ROOT / ".git").exists():
        if text("git", "status", "--porcelain"):
            raise SystemExit("Commit or remove local changes before packaging.")
        commit = text("git", "rev-parse", "--short=12", "HEAD").strip()
        os.environ["GLADTERM_BUILD_COMMIT"] = commit
    elif "GLADTERM_BUILD_COMMIT" not in os.environ:
        raise SystemExit("Set GLADTERM_BUILD_COMMIT to the source commit.")
    # The const-random crate puts random numbers into programs without a seed.
    os.environ["CONST_RANDOM_SEED"] = os.environ["GLADTERM_BUILD_COMMIT"]

    package = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["package"]
    version = package["version"]
    number = package["metadata"]["gladterm"]["build-number"]
    name = f"gladterm-{version}-windows-{args.arch}"
    if args.placeholder:
        suffix = {"all": "-placeholder", "desktop": "-without-desktop"}
        name += suffix[args.placeholder]
    title = f"GladTerm {version}"
    if not args.release:
        commit = os.environ["GLADTERM_BUILD_COMMIT"]
        name += f"-test-{commit}"
        title += f" (test build {commit})"
    target = f"{args.arch}-pc-windows-msvc"
    build(target, args.placeholder)

    out = ROOT / "target/dist"
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="build.", dir=out) as work:
        folder = Path(work) / name
        stage(folder, target, args.placeholder)
        for program in folder.glob("*.exe"):
            check_program(program, args.arch, not args.release)
        with zipfile.ZipFile(
            out / f"{name}.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9
        ) as archive:
            for path in sorted(folder.rglob("*")):
                archive.write(path, path.relative_to(work))
        compiler = shutil.which("ISCC") or (
            Path(os.environ["ProgramFiles(x86)"]) / "Inno Setup 6/ISCC.exe"
        )
        definitions = {
            "Version": version,
            "Title": title,
            "Numbers": f"{version.split('-')[0]}.{number}",
            "Arch": args.arch,
            "Source": folder,
            "Output": out,
            "Name": f"{name}-setup",
        }
        run(
            compiler,
            "/Qp",
            *(f"/D{key}={value}" for key, value in definitions.items()),
            "packaging/windows/gladterm.iss",
        )
    for file in (out / f"{name}.zip", out / f"{name}-setup.exe"):
        digest = hashlib.sha256(file.read_bytes()).hexdigest()
        # The format of sha256sum.
        Path(f"{file}.sha256").write_text(f"{digest}  {file.name}\n", newline="\n")
        print(f"Local preview at {file}")


if __name__ == "__main__":
    main()
