"""Exercise an opt-in Lua event script against real desktop and PTY state."""

import os
import subprocess as sp

from automation import APP, BASH, HOME, run
from crash import window
from flow import return_to_main, wait, x
from workspace import send, title

from tests.processes import wait_for_service

SCRIPT = HOME / ".config/gladterm/window-events.lua"

FORMAT = """
local tabs, panes = 0, 0
function window(e)
  if e.kind == "tab-changed" then tabs = tabs + 1 end
  if e.kind == "pane-changed" then panes = panes + 1 end
  local focus = e.focused and "Live" or "Away"
  return {
    title = string.format("%s %s %d.%d %d/%d", focus, e.tab_title,
                          e.tab, e.pane, tabs, panes),
    tab_title = "My tab " .. e.tab,
    status = string.format("Pane %d of %d", e.pane, e.panes),
  }
end
"""


def exercise(wid):
    pid = int(x("getwindowpid", wid))

    def cli(*args):
        return run("cli", "--window", pid, *args)

    def label(text):
        wait(text, lambda: x("getwindowname", wid) == text)

    def reload_script():
        x("key", "ctrl+comma")
        title(wid, "Settings")
        x("key", "ctrl+s")
        return_to_main(wid)

    label("Live PTY 1 1.1 0/0")
    send("n=14; echo $((n*2))")
    wait("first shell ready", lambda: "\n28\n" in cli("get-text"))
    cli("set-tab-title", "Tools")
    label("Live Tools 1.1 0/0")
    cli("spawn", "--", *BASH)
    label("Live PTY 2 2.2 1/0")
    cli("set-tab-title", "Test")
    label("Live Test 2.2 1/0")
    cli("split-pane", "--right", "--", *BASH)
    label("Live Test 2.3 1/1")
    cli("activate-pane-direction", "left")
    label("Live Test 2.2 1/2")
    x("key", "ctrl+Page_Up")
    label("Live Tools 1.1 2/2")

    with window(cli=[APP, "open", "--", *BASH]):
        label("Away Tools 1.1 2/2")
    x("windowfocus", wid)
    label("Live Tools 1.1 2/2")

    SCRIPT.write_text(
        """
        local kind
        function window(e)
          if e.kind == "title-changed" then while true do end end
          -- Closing Settings also moves the focus, right after the reload.
          if e.kind ~= "window-focus-changed" then kind = e.kind end
          return { title = kind .. " " .. e.width }
        end
        """
    )
    reload_script()
    label("window-config-reloaded 940")
    x("windowsize", wid, 1180, 866)
    label("window-resized 1180")
    cli("set-tab-title", "Recovered")
    title(wid, "Session 1 · Recovered")
    send("echo $((n*3))")
    wait("original shell after timeout", lambda: "\n42\n" in cli("get-text"))

    SCRIPT.write_text(FORMAT)
    reload_script()
    label("Live Recovered 1.1 0/0")
    SCRIPT.unlink()
    reload_script()
    title(wid, "Session 1 · Recovered")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    SCRIPT.parent.mkdir(parents=True, exist_ok=True)
    SCRIPT.write_text(FORMAT)
    control = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen(
        [APP, "serve", "--engine", os.environ["GLADTERM_ENGINE"]], cwd=HOME
    ) as daemon:
        try:
            wait_for_service(daemon, control)
            with window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as first:
                exercise(first)
            print(
                "Persistent Lua labels, native focus, reload and timeout recovery passed"
            )
        finally:
            daemon.terminate()
