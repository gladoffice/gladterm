"""Measure parser behavior for a real Claude Code startup frame via the harness probe."""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "harness"))
from probe import pane


def main():
    claude = shutil.which("claude")
    if not claude:
        sys.exit("Install Claude Code, or omit the optional capture test.")
    with pane([claude], cols=120, rows=40) as (_, wait):
        grid, raw = wait("Hello, Claude!")
        assert "Welcome to Claude Code" in grid
    with tempfile.NamedTemporaryFile() as f:
        f.write(raw)
        f.flush()
        subprocess.run([sys.argv[1], "capture", f.name], check=True)


if __name__ == "__main__":
    main()
