"""Links to folders in a Markdown preview select the folder in Files."""

import subprocess as sp

from builtin_views import capture_view
from cli import APP, HOME, main
from editor import clipboard
from flow import click, wait, x
from markdown_preview import copied, press

ROOT = HOME.resolve() / "work"
# The system takes a moment for one folder.
SLOW = """#define _GNU_SOURCE
#include <dlfcn.h>
#include <string.h>
#include <unistd.h>
char *realpath(const char *path, char *out) {
    char *(*next)(const char *, char *) = dlsym(RTLD_NEXT, "realpath");
    if (strstr(path, "/slowly")) sleep(3);
    return next(path, out);
}
"""


def exercise(cli):
    (ROOT / "guide").mkdir(parents=True)
    (ROOT / "slowly").mkdir()
    document = ROOT / "links.md"
    document.write_text("# Title\n\n[guide](guide)\n\n[top](.)\n\n[slowly](slowly)\n")
    cli.json("dock", "show", "files")
    cli.json("dock", "resize", "left", "--size", 240)
    cli.json("dock", "new", "editor", "--to", "right")
    cli.json("file", "folder", ROOT)
    cli.json("file", "open", document, "--keep")
    cli.json("editor", "set", document, "--preview", "on")

    def shows(folder, *selected):
        (view,) = cli.json("file", "views")["views"]
        names = [str(path) for path in selected]
        return view["folder"] == str(folder) and view["selected"] == names

    wait("preview", lambda: copied(520, 172, 3) == "Title")
    capture_view("folder-links")
    click(515, 231)
    wait("folder in Files", lambda: shows(ROOT, ROOT / "guide"))

    # The answer about a folder never undoes what was typed meanwhile.
    click(517, 307)
    x("sleep", 1)
    click(110, 142)
    press("ctrl+a")
    x("type", "/unfinished")
    x("sleep", 4)
    press("ctrl+a", "ctrl+c")
    wait("typed address", lambda: clipboard() == "/unfinished")
    assert shows(ROOT, ROOT / "guide")
    press("Escape")
    click(517, 307)
    wait("slow folder", lambda: shows(ROOT, ROOT / "slowly"))

    # The same goes for a command.
    cli.json("file", "show", ROOT / "guide")
    wait("folder of a command", lambda: shows(ROOT, ROOT / "guide"))
    click(110, 142)
    press("ctrl+a")
    with sp.Popen([APP, "file", "show", ROOT / "slowly"]):
        # The command and then Files look for the folder.
        x("sleep", 4.5, "type", "/another")
        x("sleep", 4)
    press("ctrl+a", "ctrl+c")
    wait("typed address", lambda: clipboard() == "/another")
    assert shows(ROOT, ROOT / "guide")
    press("Escape")

    # The folder of the view is an entry of the one above.
    click(506, 269)
    wait("folder above", lambda: shows(ROOT.parent, ROOT))
    capture_view("folder-links-above")

    # Nothing lists the top of the file system.
    cli.json("file", "folder", "/")
    cli.json("file", "show", "/")
    assert shows("/")


if __name__ == "__main__":
    library = HOME / "slow.so"
    sp.run(
        ["cc", "-shared", "-fPIC", "-x", "c", "-", "-o", library, "-ldl"],
        input=SLOW,
        text=True,
        check=True,
    )
    main(exercise, start=("env", f"LD_PRELOAD={library}", APP))
