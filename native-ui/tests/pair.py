"""Pair real desktop windows on a private IPv4 LAN. Run with native-ui/tests/run.sh."""

import os
import subprocess as sp
from io import BytesIO
from time import sleep

from crash import shell, title, window
from editor import clipboard
from flow import CLI, click, count, screen, wait, x
from hosts import local_service


def open_hosts(wid, sid):
    title(wid, f"Session {sid}")
    x("key", "ctrl+shift+h")
    title(wid, "Hosts")
    wait(
        "local connection options",
        lambda: count((34, 49, 70), (210, 274, 510, 304)) > 3000,
    )


def exercise():
    with local_service() as api:
        shell(api)
        with window(1, cli=[CLI[0]]) as host:
            open_hosts(host, 1)
            click(307, 292)

            def create():
                image = screen()
                for y in range(670, 470, -2):
                    if image.getpixel((228, y)) == (56, 189, 248):
                        return y - 10

            click(261, wait("create a read-only invitation", create))
            wait(
                "QR code",
                lambda: count((255, 255, 255), (272, 240, 648, 687)) > 14000,
                timeout=20,
            )
            # Never write an active QR or clipboard contents to test artifacts.
            gray = screen().crop((275, 220, 660, 700)).convert("L")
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
            click(451, 220 + box[3] + 61)
            assert clipboard() == scanned
            shell(api)
            with window(2, cli=[CLI[0]]) as viewer:
                open_hosts(viewer, 2)
                click(462, 292)
                wait("paste", lambda: count((34, 49, 70), (211, 440, 419, 479)) > 3800)
                click(298, 457)
                wait(
                    "two sessions",
                    lambda: count((34, 49, 70), (660, 438, 730, 510)) > 2700,
                )
                click(692, 454)
                wait(
                    "terminal preview",
                    lambda: count((34, 49, 70), (220, 430, 720, 535)) > 44000,
                )
                assert all(s["controlled"] for s in api.call("list")["sessions"])
                # Closing the share invalidates an already connected reader.
                x("windowraise", host, "windowfocus", host, "key", "Escape")
                title(host, "Session 1")
                x("windowraise", viewer, "windowfocus", viewer)
                sleep(0.3)
                wait(
                    "disconnected reader",
                    lambda: count((34, 49, 70), (220, 430, 720, 535)) < 10000,
                )
                print(
                    "Decoded QR, matched invitation, viewed one of two sessions and revoked sharing."
                )


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    exercise()
