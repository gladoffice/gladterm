#!/usr/bin/env python3
"""Update a published version to the next one with the steps that its notice shows.

GitHub answers the update check, so the next version has to be the latest
release. This installs GladTerm for the account that runs it and removes it with
its settings. Use it only on a disposable computer. tests/linux-update.sh calls
it in a container.
"""

import argparse
import json
import os
import platform
import re
import shutil
import subprocess as sp
import sys
import tempfile
import time
from http.server import BaseHTTPRequestHandler
from pathlib import Path
from socketserver import ThreadingTCPServer
from threading import Thread

HOME = Path.home()
WINDOWS, MAC = os.name == "nt", sys.platform == "darwin"
ARCH = {"AMD64": "x86_64", "ARM64": "aarch64", "arm64": "aarch64"}.get(
    platform.machine(), platform.machine()
)
if WINDOWS:
    CONFIG = Path(os.environ["APPDATA"]) / "gladterm"
    STATE = Path(os.environ["LOCALAPPDATA"]) / "gladterm"
else:
    CONFIG, STATE = HOME / ".config/gladterm", HOME / ".local/state/gladterm"
CACHE = HOME / ".cache/gladterm"
# macOS writes it for every application.
PREFERENCES = HOME / "Library/Preferences/dev.gladterm.desktop.plist"
SETTINGS = {"font_size": 17, "close_window": "keep", "notification_sound": "off"}
COMMAND = "Run this command in a terminal."


def log(*text):
    print("::", *text, flush=True)


def wait(what, ready, seconds=60):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if value := ready():
            return value
        time.sleep(0.5)
    raise SystemExit(f"Still waiting for {what}.")


def same(what, found, expected):
    if found != expected:
        raise SystemExit(f"{what}: {found!r}, expected {expected!r}")
    log(f"{what}: {found!r}")


def shell(command, **options):
    """Run a command of the notice or the guide as a person would type it."""
    log("Running:", command)
    line = ["bash", "-c", command]
    if "zypper" in command:
        # It takes an answer only from a terminal, and only after its question.
        answers = (
            'while sleep 5; do echo y; done 2> /dev/null | script -qec "$1" /dev/null'
        )
        line = ["bash", "-c", answers, "answers", command]
    sp.run(line, input="y\n" * 20, text=True, check=True, timeout=900, **options)


class Copy:
    """One installation and the steps of its notice and guide."""

    steps, command = COMMAND, None
    # A copy with a folder for every version cannot restart as another one.
    reopens = False
    # The steps end the sessions first.
    ends = False

    def __init__(self, old, new, next_files):
        self.old, self.new, self.files = old, new, next_files

    def program(self):
        return [shutil.which("gladterm") or "gladterm"]

    def update(self):
        # A package has to be in the folder of the command.
        downloads = HOME / "downloads"
        shell(self.command, cwd=downloads if downloads.exists() else HOME)

    def remove(self):
        raise NotImplementedError

    def gone(self):
        return shutil.which("gladterm") is None


class Package(Copy):
    def __init__(self, kind, remove, command, *args):
        super().__init__(*args)
        self.steps = (
            f"Download the {kind} package from the release page, "
            "then run this command in the same folder."
        )
        self.command = command.format(
            version=self.new,
            plain=self.new.replace("-", "", 1),
            arch=ARCH,
            debarch={"x86_64": "amd64", "aarch64": "arm64"}[ARCH],
        )
        self.removal = remove

    def remove(self):
        shell(self.removal)


def package(*spec):
    return lambda *args: Package(*spec, *args)


class Script(Copy):
    command = "curl -fsSL https://gladterm.com/install.sh | sh"

    def program(self):
        return [HOME / ".local/bin/gladterm"]

    def remove(self):
        shell(f"{self.command} -s -- --uninstall")

    def gone(self):
        return not (HOME / ".local/bin/gladterm").exists()


class AppImage(Copy):
    steps = (
        "Download the new AppImage from the release page and use it instead of "
        "the old one."
    )
    reopens = True

    def __init__(self, *args):
        super().__init__(*args)
        self.image = HOME / "apps/GladTerm.AppImage"
        self.name = f"gladterm-{self.new}-linux-{ARCH}.AppImage"
        self.command = f"chmod +x ./{self.name}"

    def program(self):
        return [self.image]

    def update(self):
        super().update()
        (HOME / "downloads" / self.name).replace(self.image)

    def remove(self):
        self.image.unlink()
        shutil.rmtree(CACHE)

    def gone(self):
        return not self.image.exists()


class Homebrew(Copy):
    command = "brew update && brew upgrade --cask gladterm"
    reopens = not MAC

    def __init__(self, *args):
        super().__init__(*args)
        # Go back to the commit that offered the old version, like a tap that was
        # not updated since. "brew update" then fetches the published commits.
        shell("brew tap gladoffice/tap")
        tap = sp.check_output(["brew", "--repository", "gladoffice/tap"], text=True)
        self.tap = ["git", "-C", tap.strip()]
        sp.run([*self.tap, "fetch", "-q", "--unshallow"], check=False)
        found = sp.check_output(
            [
                *self.tap,
                "log",
                "--format=%H",
                f"--grep=^Update GladTerm to {self.old}$",
            ],
            text=True,
        )
        sp.run([*self.tap, "reset", "-q", "--hard", found.split()[0]], check=True)
        os.environ["HOMEBREW_NO_AUTO_UPDATE"] = "1"
        # As the full name in the guide does.
        shell("brew install --cask gladoffice/tap/gladterm")
        self.allow()

    def allow(self):
        """Stand in for a person who allows the unsigned application."""
        if MAC:
            app = "/Applications/GladTerm.app"
            sp.run(["xattr", "-p", "com.apple.quarantine", app], check=False)
            sp.run(["xattr", "-d", "-r", "com.apple.quarantine", app], check=False)

    def update(self):
        shell(self.command)
        self.allow()

    def remove(self):
        shell("brew uninstall --cask gladterm && brew untap gladoffice/tap")
        if not MAC:
            shutil.rmtree(CACHE)


class Nix(Copy):
    command = "nix profile upgrade gladterm"
    reopens = True

    def __init__(self, *args):
        super().__init__(*args)
        commit = "/" + os.environ["OLD_FLAKE"]
        shell(f"nix profile add github:gladoffice/gladterm{commit}")
        # Forget the commit in the address that the profile follows. The profile is
        # then the one of a person who added the address of the guide back then.
        link = HOME / ".nix-profile"
        profile = link.parent / os.readlink(link)
        copy = Path(tempfile.mkdtemp()) / "profile"
        shutil.copytree(link.resolve(), copy, symlinks=True)
        manifest = copy / "manifest.json"
        entries = json.loads(manifest.read_text())
        log("Entries of the profile:", *entries["elements"])
        for entry in entries["elements"].values():
            entry["originalUrl"] = entry["originalUrl"].removesuffix(commit)
        copy.chmod(0o755)
        manifest.unlink()
        manifest.write_text(json.dumps(entries))
        stored = sp.check_output(["nix", "store", "add", copy], text=True).strip()
        sp.run(["nix-env", "--profile", profile, "--set", stored], check=True)
        shell("nix profile list")

    def remove(self):
        shell("nix profile remove gladterm")


class Image(Copy):
    steps = (
        "Download the new app from the release page, quit GladTerm and replace it "
        "in Applications."
    )
    reopens = True
    app = Path("/Applications/GladTerm.app")

    def __init__(self, *args):
        super().__init__(*args)
        self.drag(self.files.parent / "current")

    def drag(self, files):
        (image,) = files.glob(f"*-macos-{ARCH}.dmg")
        disk = files / "disk"
        disk.mkdir()
        attach = ["hdiutil", "attach", "-quiet", "-readonly", "-nobrowse"]
        sp.run([*attach, "-mountpoint", disk, image], check=True)
        script = (
            f'set old to POSIX file "{disk}/GladTerm.app" as alias\n'
            "with timeout of 120 seconds\n"
            'tell application "Finder" to duplicate old to '
            "(path to applications folder) with replacing\nend timeout"
        )
        sp.run(["osascript", "-e", script], check=True)
        sp.run(["hdiutil", "detach", "-quiet", disk], check=True)

    def program(self):
        return [self.app / "Contents/MacOS/gladterm"]

    def update(self):
        self.drag(self.files)

    def remove(self):
        shutil.rmtree(self.app)

    def gone(self):
        return not self.app.exists()


class Setup(Copy):
    steps = (
        "Download the new installer from the release page and run it. Your sessions "
        "can keep running."
    )

    def __init__(self, *args):
        super().__init__(*args)
        import windows_package as windows

        self.windows = windows
        self.old_package = windows.Package(self.files.parent / "current")
        self.package = windows.Package(self.files)
        self.path = windows.user_path()
        self.old_package.install()

    def program(self):
        return [self.windows.APP / "gladterm.exe"]

    def update(self):
        # The default choice keeps the sessions.
        self.package.install()

    def remove(self):
        same("uninstaller", self.package.uninstall(), 0)
        wait(
            "the uninstaller", lambda: not (self.windows.APP / "unins000.exe").exists()
        )
        left = [p.name for p in self.windows.APP.glob("*")]
        log("Left in the program folder:", left)
        log("PATH before and after:", self.path, self.windows.user_path())

    def gone(self):
        windows = self.windows
        return not (
            any(map(Path.exists, [windows.SHORTCUT, *self.program()]))
            or windows.entry()
        )


class Zip(Copy):
    steps = (
        "End your sessions, then replace the GladTerm folder with the one in the "
        "new ZIP archive from the release page."
    )
    ends = True

    def __init__(self, *args):
        super().__init__(*args)
        import windows_package as windows

        self.windows = windows
        self.folder = HOME / "tools/GladTerm"
        self.folder.parent.mkdir()
        windows.Package(self.files.parent / "current").extract().rename(self.folder)
        self.next = windows.Package(self.files).extract()

    def program(self):
        return [self.folder / "gladterm.exe"]

    def update(self):
        shutil.rmtree(self.folder)
        self.next.rename(self.folder)

    def remove(self):
        shutil.rmtree(self.folder)

    def gone(self):
        return not self.folder.exists()


KINDS = {
    "deb": package(
        ".deb",
        "sudo apt remove gladterm",
        "sudo apt install ./gladterm-{version}-linux-{debarch}.deb",
    ),
    "rpm": package(
        ".rpm",
        "sudo dnf remove gladterm",
        "sudo dnf install ./gladterm-{version}-linux-{arch}.rpm",
    ),
    "zypper": package(
        ".rpm",
        "sudo zypper remove gladterm",
        "sudo zypper install --allow-unsigned-rpm ./gladterm-{version}-linux-{arch}.rpm",
    ),
    "arch": package(
        ".pkg.tar.zst",
        "sudo pacman -R gladterm",
        "sudo pacman -U ./gladterm-{plain}-1-{arch}.pkg.tar.zst",
    ),
    "targz": Script,
    "appimage": AppImage,
    "homebrew": Homebrew,
    "nix": Nix,
    "dmg": Image,
    "setup": Setup,
    "zip": Zip,
}


class Test:
    def __init__(self, copy, kind, pictures):
        self.copy, self.kind, self.pictures = copy, kind, pictures
        self.window = None

    def result(self, *args):
        line = [*map(str, self.copy.program()), *map(str, args)]
        return sp.run(
            line,
            capture_output=True,
            encoding="utf-8",
            timeout=90,
            check=False,
        )

    def text(self, *args):
        result = self.result(*args)
        if result.returncode:
            raise SystemExit(f"{args}: {result.returncode} {result.stderr}")
        return result.stdout.strip()

    def json(self, *args):
        return json.loads(self.text(*args, "--json"))

    def status(self):
        result = self.result("update", "status", "--json")
        return json.loads(result.stdout) if result.returncode == 0 else None

    def open(self):
        """Start the window like the menu entry does."""
        out = (self.pictures / f"{self.kind}-window.log").open("a")
        self.window = sp.Popen([*map(str, self.copy.program())], stdout=out, stderr=out)
        status = wait("the window", self.status, 90)
        time.sleep(3)
        return status

    def leave(self):
        """Close every window. Settings keep the sessions."""
        self.text("window", "close", "--keep")
        wait("the end of the window", lambda: not self.status())
        time.sleep(2)

    def picture(self, name):
        path = self.pictures / f"{self.kind}-{name}.png"
        if WINDOWS:
            self.copy.windows.picture(self.pictures, f"{self.kind}-{name}")
        elif MAC:
            sp.run(["screencapture", "-x", path], check=False)
        else:
            sp.run(["import", "-window", "root", path], check=False)

    def sessions(self):
        listed = self.json("list")
        return listed["instance"], [(s["id"], s["pid"]) for s in listed["sessions"]]

    def tabs(self):
        return [(t["name"], len(t["panes"])) for t in self.json("tab", "list")["tabs"]]

    def folders(self):
        listed = self.json("list")["sessions"]
        return sorted(str(Path(s["directory"]).resolve()) for s in listed)

    def kept(self, what):
        entry = self.json("settings", "get", "font_size")
        same(f"font size {what}", entry["value"], SETTINGS["font_size"])
        found = self.json("search", "conversations", "violet")["matches"]
        same(f"conversations {what}", [m["conversation"] for m in found], ["sample"])

    def type(self, session, number):
        """The command never contains the line that it prints."""
        sums = f"$({number}+0)" if WINDOWS else f"$(({number}+0))"
        at = ("--session", session)
        # The service of 1.0.0-alpha.1 does not know the window of its Nix package.
        shared = ["--shared"] if isinstance(self.copy, Nix) and number < 200 else []
        self.text("terminal", "send", f"echo kept-{sums}", "--enter", *shared, *at)
        self.text(
            *("terminal", "wait", "--regex", f"^kept-{number}$", "--timeout", 30), *at
        )

    def has(self, session, number):
        text = self.text("terminal", "read", "--history", "--session", session)
        return bool(re.search(f"^kept-{number}$", text, re.MULTILINE))

    def prepare(self):
        CONFIG.mkdir(parents=True, exist_ok=True)
        (CONFIG / "settings.json").write_text(json.dumps(SETTINGS))
        transcript = HOME / ".claude/projects/demo/sample.jsonl"
        transcript.parent.mkdir(parents=True, exist_ok=True)
        transcript.write_text(
            '{"type":"user","sessionId":"sample","message":{"content":"violet"}}\n'
        )
        project = HOME / "project"
        project.mkdir(exist_ok=True)
        status = self.open()
        same("window before", status["window"]["version"], self.copy.old)
        tab = self.json("tab", "new", "--directory", project, "--title", "Kept title")
        self.text("pane", "split", "right", "--tab", tab["tab"], "--directory", project)
        wait("three sessions", lambda: len(self.sessions()[1]) == 3)
        for session, _ in self.sessions()[1]:
            self.type(session, 100 + session)
        self.kept("before")

    def answer_for_github(self):
        """Pass on what GitHub told the workflow, which has a larger limit."""
        answer = (self.copy.files.parent / "latest.json").read_bytes()

        class Latest(BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(200)
                self.send_header("Content-Length", str(len(answer)))
                self.end_headers()
                self.wfile.write(answer)

            def log_message(self, *_):
                pass

        server = ThreadingTCPServer(("127.0.0.1", 0), Latest)
        server.daemon_threads = True
        Thread(target=server.serve_forever, daemon=True).start()
        os.environ["GLADTERM_UPDATE_PORT"] = str(server.server_address[1])
        # The failed check counts for a day.
        (STATE / "update.json").unlink(missing_ok=True)

    def notice(self):
        def found():
            return (self.status() or {}).get("release")

        end = time.monotonic() + 40
        while not (release := found()) and time.monotonic() < end:
            time.sleep(1)
        if not release:
            # Other jobs at the same address use up the limit of GitHub.
            log("::warning::The automatic check found nothing.")
            self.leave()
            self.answer_for_github()
            self.open()
            release = wait("the release", found, 30)
        else:
            log("The automatic check found the release without a question.")
        same("release found", release and release["version"], self.copy.new)
        same("dismissed", release["dismissed"], False)
        notes = self.json("update", "notes")
        log(json.dumps({k: v for k, v in notes.items() if k != "notes"}, indent=1))
        same("steps", notes["instructions"], self.copy.steps)
        same("command", notes.get("command"), self.copy.command)
        self.picture("icon")
        if not (WINDOWS or MAC):
            sp.run(["xdotool", "mousemove", "973", "73", "click", "1"], check=True)
            time.sleep(2)
            self.picture("notice")
            sp.run(["xdotool", "key", "Escape"], check=True)

    def end_sessions(self):
        for session, _ in self.sessions()[1]:
            self.text("close", session)

    def update(self):
        copy, before = self.copy, self.sessions()
        if isinstance(copy, Zip):
            self.end_sessions()
            time.sleep(3)
            # Explorer cannot overwrite these. 1.0.0-alpha.1 does not say so.
            used = [p.name for p in copy.folder.glob("*.exe") if copy.windows.in_use(p)]
            log("Programs in use after the steps of the notice:", used)
            if self.status():
                self.leave()
            self.text("stop")
            time.sleep(2)
        elif isinstance(copy, Image):
            self.leave()
            same("sessions without a window", self.sessions(), before)
        copy.update()
        found = self.text("--version").split()[1]
        same("installed version", found, copy.new)
        if copy.ends:
            return None
        same("sessions after the update", self.sessions(), before)
        if status := self.status():
            same("open window", status["window"]["version"], copy.old)
            self.picture("installed")
        return before

    def restart_alone(self):
        """Without a window the sessions end, and the next one has a new shell."""
        self.leave()
        question = self.result("restart", "service").stderr
        log(question)
        value = question.split("--yes ")[1].split()[0]
        log(self.text("restart", "service", "--yes", value))
        self.open()
        wait("a new shell", lambda: len(self.sessions()[1]) == 1)

    def restart_in_window(self):
        """Confirm the list with the keyboard. Shells then start in their tabs."""
        instance = self.sessions()[0]
        log(self.text("restart", "service"))
        time.sleep(2)
        self.picture("question")
        search = ["xdotool", "search", "--onlyvisible", "--name", "GladTerm"]
        window = sp.check_output(search, text=True).split()[0]
        keys = ["windowfocus", "--sync", window, "key", "ctrl+alt+g", "Right"]
        sp.run(["xdotool", *keys, "sleep", "1", "key", "Return"], check=True)

        def renewed():
            if not self.status() or (found := self.result("list", "--json")).returncode:
                return False
            listed = json.loads(found.stdout)
            return listed["instance"] != instance and len(listed["sessions"]) == 3

        wait("the new service with three sessions", renewed)
        time.sleep(3)

    def switch(self, before):
        """Continue in the new window, then in the new service."""
        copy, layout = self.copy, [("Kept title", 2)]
        if before and not copy.reopens:
            log(self.text("restart", "window"))

            def renewed():
                status = self.status()
                return status and status["window"]["version"] == copy.new and status

            status = wait("the new window", renewed, 90)
            time.sleep(3)
        else:
            if self.status():
                self.leave()
            status = self.open()
        same("new window", status["window"]["version"], copy.new)
        self.kept("after")
        if before:
            same("tabs", [t for t in self.tabs() if t[0]], layout)
            same("service", status["service"]["version"], copy.old)
            same("sessions in the new window", self.sessions(), before)
            for session, _ in before[1]:
                same(f"history of {session}", self.has(session, 100 + session), True)
                self.type(session, 200 + session)
            time.sleep(3)
            self.picture("window")
            if WINDOWS or MAC:
                self.restart_alone()
            else:
                folders = self.folders()
                self.restart_in_window()
                same("tabs", [t for t in self.tabs() if t[0]], layout)
                same("folders", self.folders(), folders)
            status = self.status()
            self.kept("at the end")
        same("new service", status["service"]["version"], copy.new)
        log(self.result("update", "check").stdout.strip())
        same("release left", (self.status() or {}).get("release"), None)
        self.picture("updated")

    def remove(self, names):
        saved = json.loads((CONFIG / "settings.json").read_text())
        for key, value in SETTINGS.items():
            same(f"saved {key}", saved[key], value)
        self.leave()
        self.end_sessions()
        self.text("stop")
        time.sleep(2)
        self.copy.remove()
        same("program gone", self.copy.gone(), True)
        same("settings stay", (CONFIG / "settings.json").exists(), True)
        left = sorted(self.names() - names)
        log("Left after the removal:", *(f"\n   {name}" for name in left))
        same("search finds the settings", str(CONFIG) in left, True)
        allowed = (
            CONFIG,
            STATE,
            PREFERENCES,
            *([] if MAC or WINDOWS else [Path("/run")]),
        )
        foreign = [
            p for p in map(Path, left) if not any(p.is_relative_to(a) for a in allowed)
        ]
        # The downloads of Homebrew and the runtime folder of the service.
        foreign = [
            p for p in foreign if not re.search(r"(?i)homebrew|/gladterm-\d+", str(p))
        ]
        same("other files", foreign, [])
        for folder in (CONFIG, STATE):
            shutil.rmtree(folder)
        PREFERENCES.unlink(missing_ok=True)

    def names(self):
        """Files with our name outside of the downloads and this test."""
        if WINDOWS:
            places = [os.environ[v] for v in ("APPDATA", "LOCALAPPDATA")]
            return {
                str(p)
                for place in places
                for p in Path(place).rglob("*gladterm*")
                # The second one is a link of Windows to its own folder.
                if not {"Temp", "Application Data"} & {*p.parts}
            }
        places = (
            ["/Applications", "/Library", "/usr/local", HOME, "/opt"] if MAC else ["/"]
        )
        skipped = ["/proc", "/sys", "/nix", "/tmp", "/work", "/var/tmp"]
        skipped += [HOME / "downloads", HOME / "apps", HOME / "work", HOME / "runners"]
        skipped += ["/home/runner/work", self.pictures]
        skip = [x for s in skipped for x in ("-path", str(s), "-o")][:-1]
        line = ["find", *map(str, places), "(", *skip, ")", "-prune", "-o"]
        line += ["-iname", "*gladterm*", "-print"]
        if not MAC and shutil.which("sudo"):
            line.insert(0, "sudo")
        found = sp.run(line, stdout=sp.PIPE, stderr=sp.DEVNULL, text=True, check=False)
        return set(found.stdout.splitlines())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=KINDS)
    parser.add_argument("files", type=Path, help="folder with current/ and next/")
    parser.add_argument("pictures", type=Path)
    args = parser.parse_args()
    if os.environ.get("GLADTERM_DISPOSABLE") != "1":
        parser.error("Set GLADTERM_DISPOSABLE=1 on a computer that nobody uses.")
    if CONFIG.exists() or STATE.exists():
        parser.error("GladTerm is in use here.")
    files, pictures = args.files.resolve(), args.pictures.resolve()
    pictures.mkdir(parents=True, exist_ok=True)
    versions = [
        (files / f / "version").read_text().strip() for f in ("current", "next")
    ]
    os.environ.pop("GLADTERM_UPDATE_PORT", None)
    if WINDOWS:
        sys.path.insert(0, str(Path(__file__).parent))
    # A container already has the old version, and nothing else with our name.
    container = Path("/.dockerenv").exists()
    names = set() if container else Test.names(argparse.Namespace(pictures=pictures))
    test = Test(KINDS[args.kind](*versions, files / "next"), args.kind, pictures)
    try:
        test.prepare()
        test.notice()
        test.switch(test.update())
        test.remove(names)
    except BaseException:
        test.picture("failure")
        raise
    print(
        f"{args.kind}: {versions[0]} updated to {versions[1]} with the steps of its notice."
    )
