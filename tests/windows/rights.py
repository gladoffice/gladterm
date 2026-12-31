"""User Account Control of a disposable computer such as a GitHub runner."""

import contextlib
import ctypes
import os
import winreg

POLICY = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"
# Set GLADTERM_DISPOSABLE=1 to run such tests on a computer of your own.
DISPOSABLE = (
    os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    or os.environ.get("GLADTERM_DISPOSABLE") == "1"
)


@contextlib.contextmanager
def separate():
    """Settings that give every administrator two sets of rights.

    Windows itself applies them after a restart. GladTerm reads them each time.
    """
    assert DISPOSABLE and ctypes.WinDLL("shell32").IsUserAnAdmin()
    access = winreg.KEY_READ | winreg.KEY_SET_VALUE
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, POLICY, 0, access) as key:
        before = {}
        for name in ("EnableLUA", "FilterAdministratorToken"):
            try:
                before[name] = winreg.QueryValueEx(key, name)[0]
            except FileNotFoundError:
                before[name] = None
        try:
            for name in before:
                winreg.SetValueEx(key, name, 0, winreg.REG_DWORD, 1)
            yield
        finally:
            for name, value in before.items():
                if value is None:
                    winreg.DeleteValue(key, name)
                else:
                    winreg.SetValueEx(key, name, 0, winreg.REG_DWORD, value)
