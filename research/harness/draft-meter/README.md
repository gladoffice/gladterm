# Draft Meter

This local Claude Code mod reads the prompt on startup. It reports the cursor and draft length to the debug log without the draft contents. On edits and history changes it requests a local status update. It passes edits through unchanged. It never submits, approves, calls a model or opens a network connection. Run `python3 -B research/harness/mod_probe.py` from the repository root to exercise the headless case. Interactive editing needs a separate manual test with a trusted directory and the user's own authorized CLI.
