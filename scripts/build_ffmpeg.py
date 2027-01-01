#!/usr/bin/env python3
"""Build a small FFmpeg for one Rust target and put it beside the desktop program.

Everything stays below target/ffmpeg. The compiler is the Zig that also builds
libghostty-vt. Install make and, for x64, nasm. macOS can build for every target,
and Linux for all but macOS. On Windows, first build in WSL or on another system
and copy the folder target/ffmpeg/TARGET.
"""

import argparse
import filecmp
import hashlib
import importlib.util
import os
import re
import shutil
import subprocess
import tarfile
import urllib.request
from pathlib import Path

import build_ghostty
from fetch_7zip import host

ROOT = Path(__file__).resolve().parents[1]
WORK = ROOT / "target/ffmpeg"
VERSION = "8.0.4"
SOURCE = f"ffmpeg-{VERSION}"
# NOTICE.md names the version and the source. Review both after a change here.
CHECKSUM = "4ac09a40b68b0d5328c195b264ed92021d821bfc26dfba80c3be25c47aec2e3a"
LICENSE = ROOT / "licenses/FFmpeg.txt"
# Rust target: Zig target, FFmpeg's names for the CPU and the system. macOS 11
# is also the minimum in Info.plist.
TARGETS = {
    "x86_64-unknown-linux-gnu": ("x86_64-linux-gnu.2.28", "x86_64", "linux"),
    "aarch64-unknown-linux-gnu": ("aarch64-linux-gnu.2.28", "aarch64", "linux"),
    "x86_64-apple-darwin": ("x86_64-macos.11.0", "x86_64", "darwin"),
    "aarch64-apple-darwin": ("aarch64-macos.11.0", "aarch64", "darwin"),
    "x86_64-pc-windows-msvc": ("x86_64-windows-gnu", "x86_64", "mingw32"),
    "aarch64-pc-windows-msvc": ("aarch64-windows-gnu", "aarch64", "mingw32"),
}
# Only what GladTerm uses. Without --enable-gpl, everything is under the LGPL.
# Decoders and the program itself select the other parts that they need.
PARTS = {
    # The program cannot open any file by its name.
    "protocol": "fd pipe",
    "demuxer": "mov hevc matroska avi mpegts mp3 wav ogg flac aac aiff",
    "parser": "h264 hevc vp8 vp9 mpeg4video mjpeg aac mpegaudio opus vorbis ac3 flac",
    "decoder": "h264 hevc vp8 vp9 mpeg4 mjpeg aac mp3float opus vorbis ac3 flac "
    "pcm_u8 pcm_s16le pcm_s16be pcm_s24le pcm_s24be pcm_s32le pcm_f32le",
    "filter": "scale tile crop fps aresample",
    "encoder": "rawvideo bmp pcm_s16le",
    "muxer": "rawvideo pcm_s16le",
}
LINKER_OPTIONS = (
    "-Wl,-dynamic,-search_paths_first",
    "-Wl,--pic-executable,-e,mainCRTStartup",
)


def unpack():
    file = WORK / f"{SOURCE}.tar.xz"
    if not file.is_file():
        part = file.with_name(f"{file.name}.part")
        url = f"https://ffmpeg.org/releases/{file.name}"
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
    if hashlib.sha256(file.read_bytes()).hexdigest() != CHECKSUM:
        raise SystemExit(f"The checksum of {file} is wrong. Remove it and try again.")
    with tarfile.open(file) as archive:
        archive.extractall(WORK, filter="data")
    if (WORK / SOURCE / "COPYING.LGPLv2.1").read_text() not in LICENSE.read_text():
        raise SystemExit(f"The license has changed. Review {LICENSE}.")


def tools(folder, zig_target):
    """FFmpeg keeps its options in the program, so they must name no local path."""
    folder.mkdir(parents=True, exist_ok=True)
    zig = build_ghostty.zig()
    # Zig's linker does this without the options that configure adds.
    known = "|".join(LINKER_OPTIONS)
    skip = f'case $x in {known}) ;; *) set -- "$@" "$x" ;; esac'
    # The oldest CPU of the target, as in Rust. FFmpeg finds faster code itself.
    compiler = (
        f"cc -target {zig_target} -mcpu=baseline '-ffile-prefix-map={WORK}/={SOURCE}/'"
    )
    for name, command in (
        ("target-cc", compiler),
        ("target-ar", "ar"),
        ("target-ranlib", "ranlib"),
        ("host-cc", "cc"),
    ):
        tool = folder / name
        tool.write_text(
            f'#!/bin/sh\nfor x; do shift; {skip}; done\nexec "{zig}" {command} "$@"\n'
        )
        tool.chmod(0o755)


def missing(target):
    """The tools to install before a build."""
    # Without nasm, FFmpeg for x64 is several times slower.
    tools = ["curl", "make", *(["nasm"] if target.startswith("x86_64") else [])]
    tools = [tool for tool in tools if not shutil.which(tool)]
    # It fetches the compiler.
    if not importlib.util.find_spec("pip"):
        tools.append("pip")
    return tools


def build(target, out, recipe, jobs):
    if os.name == "nt":
        raise SystemExit(
            f"Run {Path(__file__).name} --target {target} on Linux, on macOS or in "
            f"WSL and copy {out} here."
        )
    zig_target, cpu, system = TARGETS[target]
    build_ghostty.VT.mkdir(parents=True, exist_ok=True)
    WORK.mkdir(parents=True, exist_ok=True)
    unpack()
    # Another recipe never meets the objects of this one.
    folder = WORK / f"build-{target}-{recipe[:12]}"
    tools(folder / "bin", zig_target)
    env = {
        **os.environ,
        "PATH": f"{folder / 'bin'}{os.pathsep}{os.environ['PATH']}",
        "ZIG_GLOBAL_CACHE_DIR": str(build_ghostty.VT / "zig-global"),
    }
    for name in ("CFLAGS", "LDFLAGS"):
        env.pop(name, None)
    options = [
        *("--enable-cross-compile", f"--arch={cpu}", f"--target-os={system}"),
        *("--cc=target-cc", "--ar=target-ar", "--ranlib=target-ranlib"),
        *("--host-cc=host-cc", "--extra-ldflags=-s", "--disable-stripping"),
        *("--disable-everything", "--disable-autodetect", "--disable-network"),
        *("--disable-doc", "--disable-debug", "--disable-ffplay"),
        *("--disable-ffprobe", "--disable-avdevice", "--enable-small"),
        *(
            f"--enable-{kind}={','.join(names.split())}"
            for kind, names in PARTS.items()
        ),
    ]
    # A relative path, because assertions name their source file.
    configure = f"../{SOURCE}/configure"
    subprocess.run((configure, *options), cwd=folder, env=env, check=True)
    if system == "linux":
        # Zig still links this function of old versions, but has no header for it.
        have = "#define HAVE_SYSCTL"
        build_ghostty.patch(folder / "config.h", f"{have} 1\n", f"{have} 0\n")
    subprocess.run(("make", f"-j{jobs}"), cwd=folder, env=env, check=True)
    out.mkdir(parents=True, exist_ok=True)
    name = program(target)
    shutil.copy(folder / name, out / name)


def check():
    """Only of the same branch, which gets the security fixes."""
    branch = VERSION.rsplit(".", 1)[0]
    with urllib.request.urlopen("https://ffmpeg.org/releases/", timeout=120) as reply:
        page = reply.read().decode()
    found = re.findall(rf"ffmpeg-{re.escape(branch)}\.(\d+)\.tar\.xz\b", page)
    latest = f"{branch}.{max(map(int, found))}"
    print(f"FFmpeg: {VERSION}" + (f" -> {latest}" if latest != VERSION else ""))
    if latest != VERSION:
        raise SystemExit(f"Update {Path(__file__).name}, NOTICE.md and {LICENSE.name}.")


def program(target):
    return "ffmpeg.exe" if "windows" in target else "ffmpeg"


def installed(target):
    """The installer for Windows offers this folder for PATH, and as a command
    of the user this FFmpeg could not open any file."""
    return "gladterm-ffmpeg.exe" if "windows" in target else "ffmpeg"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, default=host())
    parser.add_argument(
        "--check", action="store_true", help="fail if a newer release is available"
    )
    parser.add_argument(
        "--optional", action="store_true", help="go on without it if a tool is missing"
    )
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument(
        "folder", nargs="?", type=Path, default=ROOT / "native-ui/target/release"
    )
    args = parser.parse_args()
    if args.check:
        check()
        return
    if args.target not in TARGETS:
        parser.error(f"There is no build for {args.target}.")
    out = WORK / args.target
    result = args.folder / installed(args.target)
    # The earlier build is still there, also one for another CPU. Anything else is
    # not from this script.
    ours = not result.exists() or any(
        filecmp.cmp(built, result, shallow=False)
        for built in WORK.glob(f"*/{program(args.target)}")
    )
    if not ours:
        message = f"Move {result} away to use the FFmpeg of GladTerm. This script did not put it there."
        if not args.optional:
            raise SystemExit(message)
        print(message)
        return
    # Written last. A cache of this folder needs no download. Windows can check
    # out this script with other line ends.
    stamp = out / "built-by.sha256"
    recipe = Path(__file__).read_text("utf-8") + build_ghostty.ZIG_VERSION
    recipe = hashlib.sha256(recipe.encode()).hexdigest()
    if not stamp.is_file() or stamp.read_text() != recipe:
        if tools := missing(args.target):
            message = f"Install {', '.join(tools)} to build FFmpeg."
            if not args.optional:
                raise SystemExit(message)
            # GladTerm would prefer the one of an earlier build.
            result.unlink(missing_ok=True)
            print(f"{message} Until then, videos need the ffmpeg of the system.")
            return
        build(args.target, out, recipe, args.jobs)
        stamp.write_text(recipe)
    args.folder.mkdir(parents=True, exist_ok=True)
    # Never write into a program that is running.
    part = result.with_name(f"{result.name}.part")
    shutil.copy(out / program(args.target), part)
    part.replace(result)


if __name__ == "__main__":
    main()
