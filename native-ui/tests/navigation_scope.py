"""Files and Git act on the folder, repository and computer that they name."""

import os
import subprocess as sp

from cli import BASH, HOME, main
from cli_host import SSH
from crash import serve
from editor import keys
from flow import SOCKET, at_rest, capture, click, screen, wait, x

WORK = HOME.resolve() / "work"
MISSING = "This folder is not in a Git repository"


def git(folder, *args):
    user = ("-c", "user.name=Test", "-c", "user.email=test@example.com")
    command = ["git", *user, "-c", "protocol.file.allow=always", *args]
    return sp.check_output(command, cwd=folder, text=True, timeout=5).strip()


def repository(folder):
    folder.mkdir(parents=True)
    git(folder, "init", "-qb", "main")
    (folder / "a.txt").write_text("base\n")
    git(folder, "add", ".")
    git(folder, "commit", "-qm", folder.name)


def staged(folder):
    return git(folder, "diff", "--cached", "--name-only")


def exercise(cli):
    def view():
        return cli.json("git", "views")["views"][0]

    def shown(folder):
        def ready():
            info = view()
            return info["folder"] == str(folder) and info["branch"] and info

        return wait(f"changes of {folder.name}", ready)

    def refresh():
        click(920, 651)
        wait("refreshed", lambda: not view()["loading"])

    shop, parts, lib = WORK / "shop", WORK / "shop/vendor/parts", WORK / "lib"
    for folder in (shop, parts, lib):
        repository(folder)
    git(shop, "submodule", "add", "-q", str(lib), "lib")
    git(shop, "commit", "-qm", "Add lib")
    git(shop, "worktree", "add", "-q", str(WORK / "fix"), "-b", "fix")
    (WORK / "link").symlink_to(parts)
    places = [parts, shop / "lib", WORK / "fix", shop]
    for folder in places:
        (folder / "a.txt").write_text("changed\n")

    cli.text("dock", "show", "files")
    cli.text("dock", "show", "git")
    cli.text("dock", "resize", "bottom", "--size", 310)
    # A nested repository, a submodule, a linked worktree and the outer one.
    for i, folder in enumerate(places):
        cli.text("git", "status", "--directory", folder)
        files = [f["path"] for f in shown(folder)["files"] if f["path"] == "a.txt"]
        assert files == ["a.txt"]
        x("sleep", 0.6)  # The command returns before the new list is drawn.
        at_rest()
        click(920, 768)  # Stage the first changed file.
        wait("staged", lambda folder=folder: staged(folder) == "a.txt")
        assert not any(staged(other) for other in places[i + 1 :])
        git(folder, "restore", "--staged", "a.txt")

    # A link opens the repository behind it, under its real path.
    cli.text("git", "status", "--directory", WORK / "link")
    shown(parts)

    # Without its own repository the folder belongs to the outer one. The view
    # says so before a button can act on it.
    (parts / ".git").rename(WORK / "parts-git")
    refresh()
    capture("navigation-outer")
    assert shown(shop)["notice"] is None
    (WORK / "parts-git").rename(parts / ".git")

    # Git follows Files into a folder outside Git and out of a deleted one.
    plain = WORK / "plain"
    plain.mkdir()
    cli.text("git", "follow", "auto")
    cli.text("file", "folder", plain)
    # The repository from before was gone for a moment, too.
    wait("folder outside Git", lambda: view()["folder"] == str(plain))
    wait("notice", lambda: MISSING in (view()["notice"] or ""))
    assert view()["files"] == []
    capture("navigation-plain")

    def tree():
        return screen().crop((0, 170, 200, 480)).tobytes()

    x("sleep", 0.6)
    empty = tree()
    plain.rmdir()
    wait("Files reports it", lambda: tree() != empty)
    plain.mkdir()
    wait("Files lists the folder again", lambda: tree() == empty)
    plain.rmdir()
    refresh()
    wait("deleted folder", lambda: "Cannot list" in (view()["notice"] or ""))
    # These two lead the recent folders, before the folder of this test.
    for folder in (parts, shop):
        cli.text("file", "folder", folder)
        shown(folder)

    # Only Files reports a folder that is gone when Git starts to follow it.
    cli.text("git", "follow", "fixed")
    plain.mkdir()
    cli.text("file", "folder", plain)
    plain.rmdir()
    cli.text("git", "follow", "auto")
    x("sleep", 0.6)
    assert view()["notice"] is None and view()["follow"] == "auto"
    shown(shop)
    capture("navigation-gone")
    cli.text("file", "folder", shop)
    shown(shop)

    # A terminal of another host never moves the views to a folder there.
    with serve() as (_, remote):
        session = remote.call("spawn", argv=BASH, cwd=str(lib), cols=80, rows=24)
        cli.text("host", "add", "lab", "--socket", SOCKET)
        cli.text("file", "follow", "active")
        x("sleep", 1.2)
        home = cli.json("file", "views")["views"][0]["folder"]
        assert home != str(shop)
        cli.text("host", "open", "lab", "--attach", session["id"], "--focus")
        wait("remote tab", lambda: "lab" in x("getwindowname", cli.wid))
        x("sleep", 1.2)
        files = cli.json("file", "views")["views"][0]
        assert (files["folder"], files["notice"]) == (home, None), "stays quietly"

        def files_at(folder, follow):
            def ready():
                views = cli.json("file", "views")["views"]
                return views and (views[0]["folder"], views[0]["follow"]) == (
                    str(folder),
                    follow,
                )

            wait(f"Files {follow} in {folder}", ready)

        def reopen():
            cli.text("dock", "hide", "files")
            wait("Files closed", lambda: not cli.json("file", "views")["views"])
            keys("ctrl+shift+b")

        # Closed before anybody used it, Files returns to the same folder and
        # still goes along with the last local terminal.
        reopen()
        files_at(home, "active")
        for folder in (WORK, home):
            cd = f"cd {folder}"
            cli.text("terminal", "send", cd, "--enter", "--session", 1)
            files_at(folder, "active")
            wait("Git too", lambda folder=folder: view()["folder"] == str(folder))
        # The same for a pane that only commands opened and moved.
        cli.text("dock", "hide", "files")
        cli.text("dock", "show", "files")
        cli.text("file", "folder", shop)
        reopen()
        files_at(shop, "fixed")
        cli.text("file", "folder", shop)
        shown(shop)
        cli.text("file", "follow", "active")
        local = "Choose a local terminal to follow."
        wait(
            "no remote folder",
            lambda: cli.json("file", "views")["views"][0]["notice"] == local,
        )
        assert cli.json("file", "views")["views"][0]["folder"] == str(shop)
        assert view()["folder"] == str(shop)
        capture("navigation-remote")

        # A choice in a pinned Git also moves the hidden Files, which then starts
        # to wait for a local terminal.
        cli.text("git", "follow", "fixed")
        cli.text("dock", "move", "git", "left")
        x("sleep", 0.6)
        click(120, 500)
        x("sleep", 0.4)
        keys("ctrl+l", "sleep", 1)
        # On one processor the folder is read after Files started to wait.
        cpus = os.sched_getaffinity(0)
        for thread in os.listdir(f"/proc/{cli.window}/task"):
            os.sched_setaffinity(int(thread), {min(cpus)})
        # Rejoin, Active terminal, Choose folder, the local session, then this
        # folder and the last. The deleted one between them is left out.
        keys(*["Down"] * 6, "Return")
        try:
            wait("Git at the choice", lambda: view()["folder"] == str(parts))
        except TimeoutError:
            print("Git", view(), "Files", cli.json("file", "views"))
            raise
        files = cli.json("file", "views")["views"][0]
        assert (files["folder"], files["follow"]) == (str(parts), "fixed")
        cli.text("host", "disconnect", "lab")


if __name__ == "__main__":
    programs = HOME / "bin"
    programs.mkdir()
    (programs / "ssh").write_text(SSH)
    (programs / "ssh").chmod(0o700)
    os.environ["PATH"] = f"{programs}:{os.environ['PATH']}"
    main(exercise)
