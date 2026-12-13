"""Replay existing packaged Alacritty recordings at their recorded dimensions."""

import json
import subprocess
import sys
from pathlib import Path


def main():
    packages = json.loads(
        subprocess.check_output(
            [
                "cargo",
                "metadata",
                "--locked",
                "--format-version=1",
                "--filter-platform",
                "x86_64-unknown-linux-gnu",
            ]
        )
    )["packages"]
    package = next(p for p in packages if p["name"] == "alacritty_terminal")
    corpus = Path(package["manifest_path"]).parent / "tests" / "ref"
    traces = sorted(corpus.glob("*/alacritty.recording"))
    assert traces, f"Reference recordings unavailable under {corpus}"
    print(
        f"recordings={len(traces)} total bytes={sum(p.stat().st_size for p in traces)}",
        flush=True,
    )
    for path in traces:
        size = json.loads(path.with_name("size.json").read_text())
        config = json.loads(path.with_name("config.json").read_text())
        subprocess.run(
            [
                sys.argv[1],
                "replay",
                path,
                str(size["columns"]),
                str(size["screen_lines"]),
                str(config["history_size"]),
            ],
            check=True,
        )


if __name__ == "__main__":
    main()
