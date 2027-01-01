#!/usr/bin/env python3
"""Install, update and remove a Windows package like a user or WinGet would.

This changes the account that runs it. Use it only on a disposable computer.
"""

import argparse
import ctypes
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import tempfile
import time
import winreg
import zipfile
from ctypes import wintypes
from pathlib import Path

from windows import rights

LOCAL = Path(os.environ["LOCALAPPDATA"])
ROAMING = Path(os.environ["APPDATA"])
APP = LOCAL / "Programs/GladTerm"
STATE = LOCAL / "gladterm"
SHORTCUT = ROAMING / "Microsoft/Windows/Start Menu/Programs/GladTerm.lnk"
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
KINDS = ("Directory", r"Directory\Background", "Drive")
FILES = ("gladterm.exe", "gladtermd.exe", "gladterm-ui.exe", "gladterm-start.exe")
user32 = ctypes.WinDLL("user32", use_last_error=True)


def wait(what, done, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if value := done():
            return value
        time.sleep(0.1)
    raise SystemExit(f"Still waiting for {what}.")


def value(path, name=None):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path) as key:
            return winreg.QueryValueEx(key, name)
    except FileNotFoundError:
        return None


def set_path(text):
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, "Environment") as key:
        winreg.SetValueEx(key, "Path", 0, winreg.REG_EXPAND_SZ, text)


def entry():
    # A new account lacks the key.
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, UNINSTALL) as key:
        for index in range(winreg.QueryInfoKey(key)[0]):
            name = winreg.EnumKey(key, index)
            if value(rf"{UNINSTALL}\{name}", "DisplayName") == ("GladTerm", 1):
                return rf"{UNINSTALL}\{name}"


def cli(*arguments, folder=APP, env=None):
    result = subprocess.run(
        [folder / "gladterm.exe", *arguments],
        stdout=subprocess.PIPE,
        encoding="utf-8",
        timeout=30,
        check=True,
        env=env,
    )
    return result.stdout


def in_use(path):
    if not path.stat().st_mode & stat.S_IWRITE:
        return False
    try:
        path.open("r+b").close()
    except PermissionError:
        return True
    return False


TOOLS = r"%USERPROFILE%\tools"


def user_path():
    return value("Environment", "Path")[0]


def services(folder=APP):
    names = re.compile(r"gladtermd\.exe(\.old-\d+)?")
    return [p for p in folder.iterdir() if names.fullmatch(p.name) and in_use(p)]


def start(folder=APP, env=None):
    """Start the service and a session like a click does, without a window."""
    program = folder / "gladterm-start.exe"
    subprocess.run([program, "open", "--detach"], check=True, timeout=30, env=env)
    assert services(folder)


def end(folder=APP, env=None):
    for line in cli("list", folder=folder, env=env).splitlines():
        cli("close", line.split()[0], folder=folder, env=env)
    cli("stop", folder=folder, env=env)
    wait("the service to end", lambda: not services(folder))


class Package:
    def __init__(self, folder):
        (self.archive,) = folder.glob("*.zip")
        (self.setup,) = folder.glob("*-setup.exe")
        self.name = self.archive.stem
        self.version = self.name.split("-windows-")[0].removeprefix("gladterm-")
        self.log = Path(tempfile.gettempdir()) / "gladterm-setup.log"

    def install(self, *options, codes=(0,)):
        silent = ("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", f"/LOG={self.log}")
        result = subprocess.run(
            [self.setup, *silent, *options], check=False, timeout=300
        )
        assert result.returncode in codes, (
            f"{result.returncode}\n{self.log.read_text('utf-8-sig')}"
        )

    def uninstall(self, *options, folder=APP):
        silent = ("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART")
        program = folder / "unins000.exe"
        return subprocess.run(
            [program, *silent, *options], check=False, timeout=300
        ).returncode

    def extract(self):
        folder = Path(tempfile.mkdtemp()) / "Portable 文件夹"
        with zipfile.ZipFile(self.archive) as archive:
            archive.extractall(folder)
        return folder / self.name


def test_files(package):
    for file in (package.archive, package.setup):
        digest, name = Path(f"{file}.sha256").read_text().split()
        assert name == file.name
        assert digest == hashlib.sha256(file.read_bytes()).hexdigest()
    folder = package.extract()
    for name in ("LICENSE", "NOTICE.md", "SECURITY.md"):
        assert (folder / "licenses" / name).stat().st_size
    for name in ("7-Zip.txt", "FFmpeg.txt"):
        assert (folder / "licenses" / name).stat().st_size
    for program in (
        [folder / "7z.exe", "i"],
        [folder / "gladterm-ffmpeg.exe", "-version"],
    ):
        subprocess.run(program, stdout=subprocess.DEVNULL, check=True)
    notices = (folder / "licenses/THIRD-PARTY-LICENSES.txt").read_text("utf-8")
    assert notices.startswith("GladTerm Windows third-party notices")
    query = "$i = (Get-Item -LiteralPath $env:PROGRAM).VersionInfo; $i.ProductVersion; $i.FileDescription"
    for name in FILES:
        path = folder / name
        manifest = path.read_bytes()
        for setting in (b"PerMonitorV2", b">UTF-8<", b"longPathAware"):
            assert setting in manifest, (name, setting)
        info = subprocess.run(
            ["powershell", "-NoProfile", "-Command", query],
            env={**os.environ, "PROGRAM": str(path)},
            stdout=subprocess.PIPE,
            text=True,
            check=True,
        ).stdout.split("\n")
        assert info[0].strip() == package.version and "GladTerm" in info[1], info
    # The portable copy runs from any folder and changes nothing outside its data.
    assert "GladTerm" in cli("--version", folder=folder)
    start(folder)
    end(folder)
    assert entry() is None and not SHORTCUT.exists()


def test_path(package):
    """An entry that was there before setup is not its own."""
    for entries in (TOOLS, rf"{TOOLS};{APP}"):
        set_path(entries)
        package.install()
        assert user_path() == rf"{TOOLS};{APP}", user_path()
        package.install("/MERGETASKS=!path")
        assert user_path() == entries, user_path()
        package.install("/MERGETASKS=path")
        package.install()
        assert user_path() == rf"{TOOLS};{APP}", user_path()
        assert package.uninstall() == 0
        wait("the uninstaller", lambda: not APP.exists())
        assert user_path() == entries, user_path()
    set_path(TOOLS)


def test_foreign_files(package):
    """An own menu entry and an own folder with the names of ours stay."""
    menus = [rf"Software\Classes\{kind}\shell\GladTerm" for kind in KINDS]
    for task in ("!folder", "folder", "!folder", "folder"):
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, rf"{menus[0]}\command") as key:
            winreg.SetValueEx(key, None, 0, winreg.REG_SZ, "mine")
        package.install(f"/MERGETASKS={task},!path")
        assert value(rf"{menus[0]}\command") == ("mine", winreg.REG_SZ)
        assert value(menus[0]) is None and value(menus[0], "Icon") is None
        for menu in menus[1:]:
            assert (value(rf"{menu}\command") is None) == (task == "!folder"), menu
    # The user can also change an entry of setup later.
    winreg.SetValue(winreg.HKEY_CURRENT_USER, rf"{menus[1]}\command", 1, "mine")
    assert package.uninstall() == 0
    wait("the uninstaller", lambda: not APP.exists())
    for menu in menus[:2]:
        assert value(rf"{menu}\command") == ("mine", winreg.REG_SZ), menu
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, rf"{menu}\command")
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, menus[1])
    assert value(menus[2]) is None and value(rf"{menus[2]}\command") is None
    # An entry of the user can also do without a command.
    winreg.SetValue(winreg.HKEY_CURRENT_USER, menus[0], winreg.REG_SZ, "mine")
    package.install("/MERGETASKS=folder,!path")
    assert value(menus[0], "Icon") is None and value(rf"{menus[0]}\command") is None
    assert package.uninstall() == 0
    wait("the uninstaller", lambda: not APP.exists())
    assert value(menus[0]) == ("mine", winreg.REG_SZ)
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, menus[0])

    folder = Path(tempfile.mkdtemp())
    mine = folder / "licenses/LICENSE"
    mine.parent.mkdir()
    mine.write_text("mine")
    package.install(f"/DIR={folder}", codes=(7,))
    assert [*folder.rglob("*")] == [mine.parent, mine] and mine.read_text() == "mine"
    assert entry() is None and not SHORTCUT.exists()


def test_failed_update(package):
    """An update that stops puts back the running programs."""
    folder = Path(tempfile.mkdtemp()) / "tools.old-backup/GladTerm"
    package.install(f"/DIR={folder}")
    start(folder)
    listed = cli("list", folder=folder)
    # Setup cannot replace a folder with a file.
    notice = folder / "licenses/NOTICE.md"
    notice.unlink()
    notice.mkdir()
    package.install(f"/DIR={folder}", codes=(4, 5))
    assert not list(folder.glob("*.old-*")), sorted(folder.iterdir())
    assert services(folder) == [folder / "gladtermd.exe"]
    assert cli("list", folder=folder) == listed
    notice.rmdir()
    package.install(f"/DIR={folder}", "/SESSIONS=end")
    assert not services(folder)
    assert package.uninstall(folder=folder) == 0
    wait("the uninstaller", lambda: not folder.exists())
    assert user_path() == TOOLS, user_path()


def test_other_service(package):
    """Setup ends only the sessions of the copy that it replaces."""
    package.install()
    private = Path(tempfile.mkdtemp())
    env = {**os.environ, "XDG_RUNTIME_DIR": str(private)}
    start(env=env)
    installed = cli("list", env=env)
    portable = package.extract()
    start(portable)
    listed = cli("list", folder=portable)
    package.install("/SESSIONS=end", codes=(7,))
    assert "The service runs from" in package.log.read_text("utf-8-sig")
    assert package.uninstall("/SESSIONS=end") != 0
    assert cli("list", folder=portable) == listed
    assert cli("list", env=env) == installed
    end(portable)
    end(env=env)


OPEN_WITH = r"Software\Classes\Applications\gladterm-start.exe"


def check_7zip(package):
    with zipfile.ZipFile(package.archive) as archive:
        for name in ("7z.exe", "7z.dll"):
            assert (APP / name).read_bytes() == archive.read(f"{package.name}/{name}")
    subprocess.run([APP / "7z.exe", "i"], stdout=subprocess.DEVNULL, check=True)


def test_install(package):
    package.install()
    check_7zip(package)
    for name in FILES:
        assert (APP / name).is_file(), name
    assert SHORTCUT.is_file()
    assert value(entry(), "DisplayVersion")[0] == package.version
    text, kind = value("Environment", "Path")
    # Variables in PATH must stay variables.
    assert kind == winreg.REG_EXPAND_SZ
    assert text == rf"%USERPROFILE%\tools;{APP}", text
    for item in KINDS:
        assert value(rf"Software\Classes\{item}\shell\GladTerm") is None
    command = value(rf"{OPEN_WITH}\shell\open\command")[0]
    assert command == rf'"{APP}\gladterm-start.exe" "%1"', command
    # Neither a list of types nor a class of its own can make it a default.
    assert value(rf"{OPEN_WITH}\SupportedTypes") is None
    if PLACEHOLDER:
        file = APP / "licenses/NOTICE.md"
        subprocess.run(command.replace("%1", str(file)), check=True, timeout=30)
        opened = (STATE / "placeholder-arguments").read_text("utf-8")
        assert Path(opened).samefile(file), opened
        end()


def test_update(package):
    start()
    listed = cli("list")
    notice = APP / "licenses/NOTICE.md"
    notice.write_text("older version")
    package.install("/SESSIONS=cancel", codes=(7,))
    assert notice.read_text() == "older version"
    assert services() == [APP / "gladtermd.exe"]

    # WinGet passes no choice, so sessions stay.
    package.install()
    assert notice.read_text("utf-8") != "older version"
    assert services() == [APP / "gladtermd.exe.old-1"]
    assert (APP / "gladtermd.exe").is_file()
    assert cli("list") == listed
    package.install()
    assert services() == [APP / "gladtermd.exe.old-1"]
    assert cli("list") == listed
    assert value("Environment", "Path")[0].count("GladTerm") == 1

    end()
    names = (
        "ffmpeg.exe.old-personal",
        "gladterm-custom.exe.old-1",
        "gladterm.exe.old-7",
        "gladterm.exe.old-backup",
        # Setup recorded a file of its own with this name.
        "gladtermd.exe.old-1",
        "gladtermd.exe.old-backup",
        "mine.old-1",
    )
    mine = [APP / name for name in names]
    for file in mine:
        file.write_text("mine")
        # Setup must not take it for a program that runs.
        file.chmod(stat.S_IREAD)
    package.install("/SESSIONS=cancel")
    assert sorted(APP.glob("*.old-*")) == mine

    start()
    package.install("/SESSIONS=end")
    assert not services()
    assert sorted(APP.glob("*.old-*")) == mine
    for file in mine:
        file.chmod(stat.S_IWRITE)
        file.unlink()
    package.install("/SESSIONS=unknown", codes=(1,))

    # A program of Windows stands in for a newer version.
    program = APP / "gladterm.exe"
    shutil.copy(Path(os.environ["WINDIR"]) / "System32/cmd.exe", program)
    newer = program.read_bytes()
    with subprocess.Popen([package.setup, "/LANG=en"]) as setup:
        press("Setup", "No")
        assert setup.wait(30) != 0
    assert program.read_bytes() == newer
    package.install()
    assert program.read_bytes() != newer


def test_folder_menu(package):
    # Do not ask when the test closes a window.
    settings = ROAMING / "gladterm/settings.json"
    settings.parent.mkdir(exist_ok=True)
    settings.write_text(
        '{"close_window":"keep","check_updates":false,"notification_sound":"off"}'
    )
    package.install("/MERGETASKS=folder,!path")
    assert value("Environment", "Path")[0] == r"%USERPROFILE%\tools"
    folder = Path(tempfile.mkdtemp()) / "A folder 文件夹"
    folder.mkdir()
    for kind, target in zip(KINDS, (folder, folder, Path("C:\\")), strict=True):
        key = rf"Software\Classes\{kind}\shell\GladTerm"
        assert value(key)[0]
        command = value(rf"{key}\command")[0].replace("%V", str(target))
        subprocess.run(command, check=True, timeout=30)
        if PLACEHOLDER:
            arguments = (STATE / "placeholder-arguments").read_text("utf-8")
            opened = arguments.split("\n")
            assert opened[:2] == ["open", "--cd"] and len(opened) == 3, opened
            assert Path(opened[2]).samefile(target)
        else:
            listed = json.loads(cli("list", "--json"))["sessions"]
            assert any(Path(s["directory"]).samefile(target) for s in listed), listed
    if DESKTOP:
        wait("three windows", lambda: len(desktops()) == 3, 60)
        time.sleep(5)
        picture(PICTURES, "folder-menu")
    close_desktop()
    end()
    keep_logs()
    package.install("/MERGETASKS=!folder,path")
    for kind in KINDS:
        assert value(rf"Software\Classes\{kind}\shell\GladTerm") is None


def test_previous(package, previous):
    """Update an earlier build with a window and a session open."""
    settings = ROAMING / "gladterm/settings.json"
    settings.parent.mkdir(exist_ok=True)
    text = '{"close_window":"keep","check_updates":false,"notification_sound":"off"}'
    settings.write_text(text)
    with zipfile.ZipFile(package.archive) as archive:
        programs = {name: archive.read(f"{package.name}/{name}") for name in FILES}
    with zipfile.ZipFile(previous.archive) as archive:
        # 1.0.0-alpha.1 deletes by wildcards and does not note its PATH entry.
        first = f"{previous.name}/ffmpeg.exe" in archive.namelist()
    ffmpeg = APP / "ffmpeg.exe"
    # Another build of one file of 7-Zip stays. Ours beside it goes at the end.
    mine = [
        ffmpeg,
        APP / "7z.dll",
        APP / "gladterm.exe.old-7",
        APP / "gladtermd.exe.old-backup",
    ]
    left = []
    if first:
        # The new name of our FFmpeg can be taken.
        mine.append(APP / "gladterm-ffmpeg.exe")
        left.append(APP / "gladtermd.exe.old-1")

    def running():
        # The rest of a line tells whether a window shows the session.
        return [line.split()[:3] for line in cli("list").splitlines()]

    def is_new():
        return all((APP / name).read_bytes() == data for name, data in programs.items())

    for sessions in ("keep", "end"):
        previous.install()
        assert not is_new()
        os.startfile(SHORTCUT)
        wait("the earlier window", desktops, 60)
        wait("a session", lambda: services() and cli("list"))
        time.sleep(5)
        listed = running()
        if sessions == "end":
            close_desktop()
            previous.install()
            assert services() == [APP / "gladtermd.exe.old-1"], services()
            for file in mine:
                file.write_text("mine")
            package.install("/SESSIONS=cancel", codes=(7,))
            assert not is_new()
        package.install(f"/SESSIONS={sessions}")
        assert is_new()
        # Its earlier name could hide the FFmpeg of the user on PATH.
        assert ffmpeg.exists() == (sessions == "end")
        assert settings.read_text() == text, settings.read_text()
        if sessions == "keep":
            check_7zip(package)
            # The new programs work with the service of the earlier build.
            assert running() == listed
            close_desktop()
            assert running() == listed
        else:
            assert not services()
        os.startfile(SHORTCUT)
        wait("a window after the update", desktops, 60)
        wait("a session after the update", lambda: services() and cli("list"))
        time.sleep(8)
        picture(PICTURES, f"{previous.name.split('-')[-1]}-{sessions}")
        close_desktop()
        end()
    keep_logs()
    assert package.uninstall("/DELETEDATA") == 0
    wait("the uninstaller", lambda: not settings.exists())
    wait("the programs to go", lambda: not (APP / "unins000.exe").exists())
    # 1.0.0-alpha.1 did not record what it moved aside.
    assert sorted(APP.iterdir()) == sorted(mine + left), sorted(APP.iterdir())
    for file in mine:
        assert file.read_text() == "mine"
        file.unlink()
    for file in left:
        file.unlink()
    APP.rmdir()
    # Nobody knows whether the entry was there before 1.0.0-alpha.1.
    assert user_path() == (rf"{TOOLS};{APP}" if first else TOOLS), user_path()
    set_path(TOOLS)


def test_administrator(package):
    """Setup with more rights than the service cannot end its sessions."""
    package.install()
    start()
    with rights.separate():
        package.install("/SESSIONS=end", codes=(7,))
        assert "runs as administrator" in package.log.read_text("utf-8-sig")
        assert package.uninstall("/SESSIONS=end") != 0
    assert services() == [APP / "gladtermd.exe"] and entry()
    end()


def test_uninstall(package):
    settings = [STATE / "settings", ROAMING / "gladterm/settings"]
    for file in settings:
        file.parent.mkdir(exist_ok=True)
        file.write_text("mine")
    names = (
        *("7z.dll", "7z.exe", "gladterm-ffmpeg.exe"),
        *("gladterm.exe.old-backup", "mine.old-1", "mine.txt"),
    )
    mine = [APP / name for name in names]
    for file in mine:
        file.write_text("mine")
        # The uninstaller must not take it for a program that runs.
        file.chmod(stat.S_IREAD)
    package.install()
    start()
    assert package.uninstall() != 0
    assert services() and entry() and SHORTCUT.exists()
    assert package.uninstall("/SESSIONS=end") == 0
    wait("the uninstaller", lambda: not (APP / "unins000.exe").exists())
    assert not services()
    assert sorted(APP.iterdir()) == mine
    assert all(file.read_text() == "mine" for file in mine)
    assert entry() is None and not SHORTCUT.exists()
    assert value(rf"{OPEN_WITH}\shell\open\command") is None
    assert value("Environment", "Path")[0] == r"%USERPROFILE%\tools"
    assert all(file.read_text() == "mine" for file in settings)
    for file in mine:
        file.chmod(stat.S_IWRITE)
        file.unlink()

    package.install()
    assert package.uninstall("/DELETEDATA") == 0
    # The uninstaller returns before its copy in the temporary folder ends.
    folders = [APP, *(file.parent for file in settings)]
    wait("the uninstaller", lambda: not any(folder.exists() for folder in folders))


def windows():
    """Visible windows of any program, with their title and class."""
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def add(window, _):
        if user32.IsWindowVisible(window):
            found.append(window)
        return True

    user32.EnumWindows(add, 0)
    return found


def label(window):
    text = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(window, text, 512)
    return text.value


def is_question(window):
    name = ctypes.create_unicode_buffer(64)
    user32.GetClassNameW(window, name, 64)
    # The class of dialogs of Windows. The progress has another one.
    return name.value == "#32770" and "Uninstall" in label(window)


def children(window):
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def add(child, _):
        if user32.IsWindowVisible(child):
            found.append(child)
        return True

    user32.EnumChildWindows(window, add, 0)
    return found


def press(title, *names):
    """Click the first of these buttons and return the texts beside it."""

    def find():
        for window in windows():
            if title not in label(window):
                continue
            controls = children(window)
            for name in names:
                for control in controls:
                    if label(control).replace("&", "") == name:
                        return control, [label(c) for c in controls]
        return None

    control, texts = wait(f"{names} in {title}", find)
    user32.PostMessageW(control, 0xF5, 0, 0)  # BM_CLICK
    time.sleep(1)
    return texts


def picture(folder, name):
    script = (
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
        "$b = [Windows.Forms.SystemInformation]::VirtualScreen;"
        "$p = New-Object Drawing.Bitmap $b.Width, $b.Height;"
        "$g = [Drawing.Graphics]::FromImage($p);"
        "$g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size);"
        "$p.Save($env:PICTURE)"
    )
    subprocess.run(
        ["powershell", "-NoProfile", "-Command", script],
        env={**os.environ, "PICTURE": str(folder / f"{name}.png")},
        check=True,
    )


def keep_logs():
    for log in (*STATE.glob("crash.log"), *STATE.glob("run*/desktop.log")):
        shutil.copy(log, PICTURES / f"{log.parent.name}-{log.name}")


def desktops():
    """Windows of the desktop, by the program that owns them."""
    kernel32 = ctypes.WinDLL("kernel32")
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel32.QueryFullProcessImageNameW.argtypes = [
        wintypes.HANDLE,
        wintypes.DWORD,
        wintypes.LPWSTR,
        ctypes.POINTER(wintypes.DWORD),
    ]
    found = []
    for window in windows():
        pid = wintypes.DWORD()
        user32.GetWindowThreadProcessId(window, ctypes.byref(pid))
        process = kernel32.OpenProcess(0x1000, False, pid)
        if not process:
            continue
        name = ctypes.create_unicode_buffer(1024)
        size = wintypes.DWORD(1024)
        kernel32.QueryFullProcessImageNameW(process, 0, name, ctypes.byref(size))
        kernel32.CloseHandle(process)
        # An update renames the file of a program that runs.
        if Path(name.value).name.startswith("gladterm-ui.exe"):
            found.append(window)
    return found


def close_desktop():
    def closed():
        for window in desktops():
            user32.PostMessageW(window, 0x10, 0, 0)  # WM_CLOSE
        time.sleep(1)
        return not desktops()

    wait("the windows to close", closed)
    programs = list(APP.glob("gladterm-ui.exe*"))
    wait("the desktop to end", lambda: not any(map(in_use, programs)))


def test_desktop(package):
    settings = ROAMING / "gladterm/settings.json"
    settings.parent.mkdir(exist_ok=True)
    settings.write_text(
        '{"close_window":"keep","check_updates":false,"notification_sound":"off"}'
    )
    package.install()
    # Explorer starts the ZIP in its own folder, where nobody has projects.
    os.startfile(APP / "gladterm-start.exe", cwd=APP)
    wait("a window from its folder", desktops, 60)
    wait("a session", lambda: services() and cli("list"))
    (first,) = json.loads(cli("list", "--json"))["sessions"]
    assert Path(first["directory"]).samefile(Path.home()), first
    time.sleep(8)
    picture(PICTURES, "desktop")
    session = cli("list").split()[0]

    # Both the window and the session survive an update.
    window = desktops()
    package.install()
    assert desktops() == window
    assert services() == [APP / "gladtermd.exe.old-1"]
    assert cli("list").split()[0] == session
    picture(PICTURES, "desktop-updated")
    assert package.uninstall() != 0
    assert desktops() == window

    # The new window works with the service of the old version.
    close_desktop()
    assert cli("list").split()[0] == session
    os.startfile(SHORTCUT)
    wait("a window from the Start menu", desktops, 60)
    time.sleep(8)
    picture(PICTURES, "desktop-reopened")
    close_desktop()
    end()
    assert package.uninstall("/DELETEDATA") == 0
    wait("the uninstaller", lambda: not APP.exists() and not settings.exists())


def test_window(package):
    package.install()
    start()
    for language, title, forward, cancel in (
        ("en", "Setup", ("Next >", "Next"), "Cancel"),
        ("zhcn", "安装", ("下一步(N) >", "下一步(N)"), "取消"),
        ("zhtw", "安裝", ("下一步(N) >", "下一步(N)"), "取消"),
    ):
        with subprocess.Popen([package.setup, f"/LANG={language}"]) as setup:
            press(title, *forward)
            picture(PICTURES, f"setup-{language}")
            press(title, cancel)
            # Windows asks in its own language whether to leave.
            press(title, "Yes")
            setup.wait(30)
        assert services() == [APP / "gladtermd.exe"]
    with subprocess.Popen([APP / "unins000.exe"]):
        press("Uninstall", "Yes")
        picture(PICTURES, "uninstall-en")
        dialog = wait(
            "the question about sessions",
            lambda: next((w for w in windows() if is_question(w)), None),
        )
        user32.PostMessageW(dialog, 0x10, 0, 0)  # WM_CLOSE cancels.
    time.sleep(3)
    assert services() == [APP / "gladtermd.exe"] and entry()
    assert package.uninstall("/SESSIONS=end", "/DELETEDATA") == 0
    # It deletes the data after the programs. The next test makes new settings.
    places = APP, ROAMING / "gladterm", STATE
    wait("the uninstaller", lambda: not any(place.exists() for place in places))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="folder with both packages")
    parser.add_argument("pictures", type=Path, help="folder for screenshots")
    parser.add_argument(
        "--previous",
        type=Path,
        nargs="*",
        default=[],
        help="folders with earlier packages",
    )
    args = parser.parse_args()
    if any(place.exists() for place in (APP, STATE, ROAMING / "gladterm")):
        parser.error("GladTerm is installed here. Use a disposable computer.")
    args.pictures.mkdir(parents=True, exist_ok=True)
    package = Package(args.folder.resolve())
    PLACEHOLDER = "-placeholder" in package.name
    DESKTOP = not PLACEHOLDER and "-without-desktop" not in package.name
    set_path(r"%USERPROFILE%\tools")
    PICTURES = args.pictures.resolve()
    tests = [test_files, test_install, test_update, test_folder_menu, test_uninstall]
    if not PLACEHOLDER:
        # Stand-ins know only one service for all folders.
        tests[1:1] = [test_failed_update, test_other_service]
        tests.insert(-1, test_administrator)
    if DESKTOP:
        tests.insert(1, test_desktop)
    tests[1:1] = [test_path, test_foreign_files]
    tests.append(test_window)
    try:
        for test in tests:
            print(test.__name__, flush=True)
            test(package)
        for folder in args.previous:
            previous = Package(folder.resolve())
            if "-placeholder" in previous.name or "-without-desktop" in previous.name:
                continue
            print("test_previous", previous.name, flush=True)
            test_previous(package, previous)
    except BaseException:
        picture(PICTURES, "failure")
        raise
    finally:
        keep_logs()
    print(f"Checked {package.name}")
