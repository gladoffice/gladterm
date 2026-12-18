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


def open_hosts(wid, sid):
    title(wid, f"Session {sid}")
    x("key", "ctrl+shift+h")
    child = title(wid, "Hosts")
    wait(
        "local connection options",
        lambda: count(classic.CONTROL, (226, 230, 530, 257)) > 3000,
    )

    return child


def exercise():
    with local_service() as api:
        shell(api)
        with window(1, cli=[CLI[0]]) as host:
            sharing = open_hosts(host, 1)
            click(307, 244)

            def create():
                image = screen()
                for y in range(600, 380, -2):
                    if all(
                        image.getpixel((x, y)) == classic.ACCENT for x in (239, 380)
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
            assert clipboard() == scanned
            shell(api)
            with window(2, cli=[CLI[0]]) as viewer:
                joining = open_hosts(viewer, 2)
                click(462, 244)
                wait(
                    "paste",
                    lambda: (
                        count(classic.CONTROL, (226, 228, 450, 260)) > 4000
                        and count(classic.CONTROL, (448, 228, 530, 260)) < 300
                    ),
                )
                click(298, 244)
                wait(
                    "two sessions",
                    lambda: count(classic.CONTROL, (846, 264, 920, 345)) > 2000,
                )
                click(888, 284)
                wait(
                    "terminal preview",
                    lambda: count(classic.CONTROL, (227, 268, 870, 368)) > 34000,
                )
                assert all(s["controlled"] for s in api.call("list")["sessions"])
                # Closing the share invalidates an already connected viewer.
                x(
                    "windowraise",
                    sharing,
                    "windowfocus",
                    sharing,
                    "key",
                    "Escape",
                    "Escape",
                )
                title(host, "Session 1")
                x("windowraise", joining, "windowfocus", joining)
                sleep(0.3)
                wait(
                    "disconnected viewer",
                    lambda: count(classic.CONTROL, (227, 268, 870, 368)) < 10000,
                )
                print(
                    "Decoded QR, matched invitation, viewed one of two sessions and revoked sharing."
                )


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    exercise()
