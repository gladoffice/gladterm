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
VERSION = re.compile(r"\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?")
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
        commit = os.environ["OLD_FLAKE"]
        if not re.fullmatch("[0-9a-f]{40}", commit):
            raise SystemExit(f"Not a commit ID: {commit!r}")
        commit = f"/{commit}"
        address = f"github:gladoffice/gladterm{commit}"
        sp.run(["nix", "profile", "add", address], check=True, timeout=900)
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

    def in_use(self):
        """Programs that Explorer cannot overwrite."""
        return [p.name for p in self.folder.glob("*.exe") if self.windows.in_use(p)]

    def follow_guide(self):
        """Close the windows and run the command of the guide, as it stands there."""
        self.windows.close_desktop()
        guide = Path(__file__).resolve().parents[1] / "docs/guide/README.md"
        (row,) = re.findall(
            r"^\| Windows ZIP \|.*", guide.read_text("utf-8"), re.MULTILINE
        )
        commands = re.findall("`([^`]+)`", row)
        same("commands of the guide", len(commands), 1)
        for command in commands:
            log("Running in the folder:", command)
            line = ["powershell", "-NoProfile", "-Command", command]
            sp.run(line, cwd=self.folder, check=True, timeout=60)
        # A person needs a moment to get to the folder.
        time.sleep(5)
        same("programs in use after the steps of the guide", self.in_use(), [])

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
        self.layout = []
        # Who answered the check before and after the update.
        self.answers = {}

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
        """Every tab, also without a name, and how many sessions it shows."""
        listed = self.json("tab", "list")["tabs"]
        return [(t["name"], len(t["panes"]), len(t["sessions"])) for t in listed]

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
        self.layout = self.tabs()
        same("tabs before", [tab[1:] for tab in self.layout], [(1, 1), (2, 2)])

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

    def check(self):
        """Ask GitHub by hand. None if it refuses because of too many requests."""
        result = self.result("update", "check", "--json")
        if result.returncode == 0:
            return json.loads(result.stdout)
        if not re.search(r"http status: (403|429)", result.stderr + result.stdout):
            raise SystemExit(f"The check for updates failed: {result.stderr}")
        return None

    def refused(self, when):
        """Say that this is no proof. The last job of the workflow counts these."""
        print(
            f"::warning title=GitHub refused {self.kind}::Too many requests from "
            f"this address {when} the update. The test goes on with the answer that "
            "GitHub gave to the token of the workflow.",
            flush=True,
        )
        self.answers[when] = "refused"
        self.leave()
        self.answer_for_github()
        self.open()

    def latest(self):
        """The new version has to find that nothing newer exists."""
        if os.environ.pop("GLADTERM_UPDATE_PORT", None):
            self.leave()
            self.open()
        self.answers["after"] = "GitHub"
        if not (answer := self.check()):
            self.refused("after")
            answer = self.check()
        same("answer after the update", bool(answer), True)
        same("newer release after the update", answer["release"], None)
        same("installed version in the answer", answer["installed"], self.copy.new)

    def notice(self):
        def found():
            return (self.status() or {}).get("release")

        end = time.monotonic() + 40
        while not (release := found()) and time.monotonic() < end:
            time.sleep(1)
        if not release:
            # An automatic check hides its failure, so ask again for the reason.
            if answer := self.check():
                raise SystemExit(f"Only the check by hand found a release: {answer}")
            self.refused("before")
            release = wait("the release", found, 30)
        else:
            self.answers["before"] = "GitHub"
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
            if copy.old == "1.0.0-alpha.1":
                # Expected for this version alone: its notice leaves out to close the
                # windows and to stop the service.
                used = ["gladterm-ui.exe", "gladtermd.exe"]
                same("programs in use after the notice", sorted(copy.in_use()), used)
            copy.follow_guide()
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
        copy = self.copy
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
            same("tabs", self.tabs(), self.layout)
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
                same("tabs", self.tabs(), self.layout)
                same("folders", self.folders(), folders)
            status = self.status()
            self.kept("at the end")
        if not before or WINDOWS or MAC:
            # The guide promises one new shell when the sessions are gone.
            same("tabs", [tab[1:] for tab in self.tabs()], [(1, 1)])
        same("new service", status["service"]["version"], copy.new)
        self.latest()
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
        before = self.contents()
        self.copy.remove()
        same("program gone", self.copy.gone(), True)
        after = self.contents()
        changed = {n for n in before | after if before.get(n) != after.get(n)}
        same("user files changed by the removal", changed, set())
        log("User files with the same contents:", *sorted(before))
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

    def contents(self):
        """Everything in the folder of settings, and the saved layout."""
        files = [p for p in CONFIG.rglob("*") if p.is_file()]
        files.append(STATE / "last-window.json")
        return {str(p): p.read_bytes() for p in files}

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
    for version in versions:
        if not VERSION.fullmatch(version):
            parser.error(f"Not a version: {version!r}")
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
    (pictures / "github.json").write_text(json.dumps(test.answers))
    print(
        f"{args.kind}: {versions[0]} updated to {versions[1]} with the steps of its notice."
    )
