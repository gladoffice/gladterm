"""Run Swift + UniFFI on Linux with the private SSH host in mobile/tests."""

import subprocess as sp
from pathlib import Path
from tempfile import TemporaryDirectory

from host import daemon, ssh_host


def exercise():
    ios = Path(__file__).resolve().parents[1]
    core = ios.parent / "core"
    lib = core / "target/debug"
    with TemporaryDirectory() as tmp:
        out = Path(tmp)
        sp.run(
            [
                lib / "bindgen",
                "generate",
                "--library",
                lib / "libgladterm_mobile.so",
                "--language",
                "swift",
                "--no-format",
                "--out-dir",
                out,
            ],
            cwd=core,
            check=True,
        )
        (out / "gladterm_mobileFFI.modulemap").rename(out / "module.modulemap")
        app = out / "LinkTest"
        sp.run(
            [
                "swiftc",
                "-use-ld=bfd",
                "-swift-version",
                "5",
                "-I",
                out,
                "-L",
                lib,
                "-lgladterm_mobile",
                "-Xlinker",
                "-rpath",
                "-Xlinker",
                lib,
                out / "gladterm_mobile.swift",
                ios / "App/Host.swift",
                ios / "Tests/Connection.swift",
                "-o",
                app,
            ],
            check=True,
        )
        for mode in ("read", "write"):
            with (
                daemon() as (path, _),
                sp.Popen(
                    [app, mode], stdin=sp.PIPE, stdout=sp.PIPE, text=True
                ) as process,
            ):
                line = process.stdout.readline().strip()
                assert line.startswith('restrict,command="~/.local/bin/gladterm mobile')
                with ssh_host(path, line) as (port, fingerprint, _):
                    result, _ = process.communicate(
                        f"{port}\n{fingerprint}\n", timeout=15
                    )
                    # ARC releases the Rust handle as the Swift process exits.
                    assert process.returncode == 0, result
                    print(result.strip())


if __name__ == "__main__":
    exercise()
