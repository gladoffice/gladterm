"""Verify what prompt.read() reports in a real headless Claude Code instance."""

from pathlib import Path
import shutil
import subprocess as sp
import tempfile

from probe import env


with tempfile.TemporaryDirectory() as work:
    plugin = shutil.copytree(Path(__file__).with_name("draft-meter"), Path(work, "draft-meter"))
    claude = shutil.which("claude")
    if not claude:
        raise SystemExit("Install Claude Code 2.1.346 to run the mod probe.")
    for args in (["plugin", "validate", str(plugin)],
                 ["--init-only", "--plugin-dir", str(plugin), "--debug-file", "debug.log"]):
        sp.run([claude, *args], cwd=work, env=env(work), timeout=20,
               check=True, stdin=sp.DEVNULL)
    log = Path(work, "debug.log").read_text()
    if "DraftMeter startup 0/0" not in log or "no prompt box bound" not in log:
        raise SystemExit("Could not verify the empty headless prompt. Check the CLI version, "
                         "debug format and whether your organization allows this mod.")
    print("Headless prompt.read(): no composer, zero length and cursor offset.")
