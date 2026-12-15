"""Install local files, switch the Reader on live Bash and return F6 to Bash."""

import os
import shutil
import subprocess as sp
import sys
from pathlib import Path
from time import sleep

from crash import serve, shell, window
from flow import CLI, ROOT, capture, click, count, editable, screen, wait, x
from sessions import close_window

from tests.test_daemon import visible


def plugin(*args, error=False):
    p = sp.run(
        [*CLI, "plugin", *args], capture_output=True, timeout=5, text=True, check=False
    )
    if error:
        assert p.returncode and p.stderr, args
        return p.stderr
    assert not p.returncode, p.stderr
    return p.stdout


def copy_draft():
    x("key", "ctrl+a", "ctrl+c")
    return sp.check_output(
        ["xclip", "-selection", "clipboard", "-o"], timeout=3
    ).decode()


def title(wid, expected):
    wait(expected, lambda: x("getwindowname", wid) == f"GladTerm · {expected}")


def choose(wid):
    x("key", "ctrl+shift+p")
    title(wid, "Plugins")


def command(text):
    x("type", text)
    x("key", "Return")


def install(folder):
    native = ROOT / "native-ui/target/release/examples/rust_lens"
    assert "--native" in plugin("install", native, error=True)
    assert not folder.exists()
    plugin("install", ROOT / "plugins/lens.lua")
    plugin("install", ROOT / "plugins/guide.json")
    plugin("install", "--native", native)
    names = plugin("list")
    for filename in ["lens.lua", "guide.json", "rust_lens"]:
        assert str(folder / filename) in names
        assert (folder / filename).stat().st_mode & 0o077 == 0
    plugin("remove", "../lens.lua", error=True)
    script = folder / "lens.lua"
    original = script.read_bytes()
    other = Path.home() / "lens.lua"
    other.write_text("invalid")
    plugin("install", other, error=True)
    assert original == script.read_bytes()


def exercise(api, wid, folder):
    def raw():
        return visible(api.call("poll", id=1, after=0, wait=0))

    def decorated():
        return count((17, 53, 81), (10, 100, 930, 650)) > 1500

    tasks = Path("/proc") / x("getwindowpid", wid) / "task"

    def workers():
        return [
            p
            for p in tasks.glob("*/comm")
            if p.read_text().strip() == "gladterm-plugin"
        ]

    def native():
        return [
            p
            for children in tasks.glob("*/children")
            for p in children.read_text().split()
            if (Path("/proc") / p / "exe").resolve() == folder / "rust_lens"
        ]

    title(wid, "Session 1")
    command("n=14; cat guide")
    wait("guide", lambda: "XTerm control" in raw())
    before = raw()
    choose(wid)
    x("key", "Down", "space", "End", "space")
    capture("plugins")
    assert not workers() and not native()

    # The panel grows with the installed catalog. Hit the painted Apply
    # button instead of assuming a fixed number of rows.
    def apply_button():
        image = screen()
        return next(
            (
                y
                for y in range(740, 410, -1)
                if image.getpixel((675, y)) == (56, 189, 248)
            ),
            None,
        )

    click(697, wait("plugin choices painted", apply_button) - 14)
    wait("combined Lua and rules", lambda: editable() and decorated())
    x("type", "/upper sample")
    click(733, 711)
    wait("Lua transformed", lambda: copy_draft() == "SAMPLE")
    assert raw() == before and len(workers()) == 1 and not native()
    choose(wid)
    x("key", "End", "space", "Up", "space", "Return")
    wait(
        "Rust running without rules",
        lambda: editable() and native() and not decorated(),
    )
    assert copy_draft() == "SAMPLE"
    x("type", "/upper stra")
    x("key", "ctrl+End")
    click(733, 711)
    wait("Rust transformed", lambda: copy_draft() == "STRA")
    choose(wid)
    wait("reaped process", lambda: not native() and not workers())
    x("key", "Home", "space", "Escape")
    wait("cancel kept Rust", lambda: editable() and native())
    assert copy_draft() == "STRA" and raw() == before
    choose(wid)
    x("key", "Delete")
    title(wid, "Session 1")
    wait("no plugin in terminal", lambda: not workers() and not native())
    command(r"""bind '"\e[17~":"pressedF6"'""")
    wait("Bash read binding", lambda: "pressedF6" in raw())
    x("key", 72)  # plain F6 in Xvfb
    wait("F6 goes directly to Bash", lambda: "$ pressedF6" in raw())
    x("key", "ctrl+u", "ctrl+shift+t")
    title(wid, "Session 2")
    x("key", 72)
    wait(
        "second tab independent",
        lambda: count((56, 189, 248), (728, 8, 820, 44)) > 1200,
    )
    x("key", "ctrl+Page_Up")
    title(wid, "Session 1")
    wait("no worker left", lambda: not workers())
    plugin("remove", "rust_lens")
    assert "rust_lens" not in plugin("list")
    script = folder / "lens.lua"
    script.write_text("function handle(event) while true do end end")
    choose(wid)
    x("key", "Down", "space", "Return")
    title(wid, "Session 1")
    wait("Lua stopped", lambda: not workers())
    x("type", "blocked")
    sleep(0.15)
    assert "blocked" not in raw()
    choose(wid)
    x("key", "Home", "space", "Return")
    wait("built-in Reader recovered", editable)
    assert copy_draft() == "STRA"
    x("key", 72)
    command("echo $((n*3))")
    wait("original Bash still accepts input", lambda: "\n42\n" in raw())
    print(
        "Lua, rules, Rust, cancel, disable, F6, per-tab settings, failure recovery and same Bash passed"
    )


def paths(folder):
    plugin("install", ROOT / "plugins/review.lua")
    note = folder / "README"
    note.write_text("private notes")
    plugin("remove", "README", error=True)
    assert note.read_text() == "private notes"
    plugin("remove", "review.lua")
    assert not (folder / "review.lua").exists()
    project = Path.home() / "project"
    local = project / ".config/gladterm/plugins"
    local.mkdir(parents=True)
    (local / "project.lua").write_text("-- unrelated")
    with serve() as (_, api):
        shell(api)
        os.chdir(project)
        os.environ.update(HOME=".", XDG_CONFIG_HOME=".", XDG_STATE_HOME=".")
        assert "absolute path" in plugin("list", error=True)
        plugin("remove", "project.lua", error=True)
        assert (local / "project.lua").is_file()
        with window(1) as wid:
            title(wid, "Session 1")
            x("key", "ctrl+shift+t")
            title(wid, "Session 2")
            close_window(wid)
            title(wid, "Save failed")
            assert not (project / ".local/state/gladterm/last-window.json").exists()
            x("key", "Escape")
            title(wid, "Session 2")
            command("echo $((7*8))")
            wait(
                "continued in original terminal",
                lambda: "\n56\n" in visible(api.call("poll", id=2, after=0, wait=0)),
            )
    print(
        "Relative HOME never supplies plugins or saves a layout. Unlisted files preserved."
    )


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    config = Path.home() / "preferences"
    os.environ["XDG_CONFIG_HOME"] = str(config)
    folder = config / "gladterm/plugins"
    if "--paths" in sys.argv:
        return paths(folder)
    install(folder)
    shutil.copy(ROOT / "tests/guide.txt", Path.home() / "guide")
    with serve() as (_, api):
        api.call(
            "spawn",
            argv=["/bin/bash", "--noprofile", "--norc", "-i"],
            cols=100,
            rows=40,
        )
        with window(1) as wid:
            try:
                exercise(api, wid, folder)
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-plugins.png")
                raise


if __name__ == "__main__":
    main()
