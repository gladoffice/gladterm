"""Pair real desktop windows on a private IPv4 LAN. Run with native-ui/tests/run.sh."""

import os
import subprocess as sp
from io import BytesIO
from time import sleep

import classic
from crash import shell, title, window
from editor import clipboard
from flow import CLI, click, count, screen, wait, x
from hosts import local_service

ACTION_ROW = 228


def open_hosts(wid, sid):
    title(wid, f"Session {sid}")
    x("key", "ctrl+shift+h")
    child = title(wid, "Hosts")
    wait(
        "local connection options",
        lambda: count(classic.CONTROL, (228, 216, 510, 241)) > 4500,
    )

    return child


def exercise():
    with local_service() as api:
        shell(api)
        with window(1, cli=[CLI[0]], picture=False) as host:
            sharing = open_hosts(host, 1)
            click(307, ACTION_ROW)

            def create():
                image = screen()
                for y in range(600, 380, -2):
                    if all(
                        image.getpixel((x, y)) == classic.ACCENT for x in (239, 330)
                    ):
                        return y - 10

            click(261, wait("create a read-only invitation", create))
            wait(
                "QR code",
                lambda: count((255, 255, 255), (256, 210, 825, 735)) > 14000,
                timeout=20,
            )
            # Never write an active QR or clipboard contents to test artifacts.
            gray = screen().crop((236, 205, 895, 736)).convert("L")
            box = gray.point(lambda p: 255 if p == 255 else 0).getbbox()
            png = BytesIO()
            gray.crop(box).save(png, "PNG")
            scanned = (
                sp.check_output(
                    ["zbarimg", "--nodbus", "--quiet", "--raw", "-"],
                    input=png.getvalue(),
                    timeout=10,
                )
                .decode()
                .strip()
            )
            assert scanned.startswith("gladterm://pair/")
            click(530, 205 + box[3] + 61)
            wait("copied invitation", lambda: clipboard() == scanned)
            shell(api)
            with window(2, cli=[CLI[0]], picture=False) as viewer:
                joining = open_hosts(viewer, 2)
                click(462, ACTION_ROW)
                wait(
                    "paste",
                    lambda: (
                        count(classic.CONTROL, (228, 216, 435, 241)) > 3500
                        and count(classic.CONTROL, (448, 216, 510, 241)) < 300
                    ),
                )
                click(298, ACTION_ROW)
                wait(
                    "two sessions",
                    lambda: all(
                        count(classic.CONTROL, (855, y, 920, y + 24)) > 900
                        for y in (252, 288)
                    ),
                )
                click(888, 264)
                wait(
                    "terminal preview",
                    lambda: count(classic.CONTROL, (227, 268, 870, 368)) > 34000,
                )
                assert all(s["controlled"] for s in api.call("list")["sessions"])
                # Another settings page hides the share, so it must end.
                x(
                    "windowraise",
                    sharing,
                    "windowfocus",
                    sharing,
                    "key",
                    "ctrl+1",
                )
                sleep(0.3)
                x("windowraise", joining, "windowfocus", joining)
                sleep(0.3)
                # Each network of this computer has a button of the same color.
                wait(
                    "disconnected viewer",
                    lambda: count(classic.CONTROL, (227, 268, 870, 368)) < 20000,
                )
                print(
                    "Decoded QR, matched invitation, viewed one of two sessions and revoked sharing."
                )


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    exercise()
