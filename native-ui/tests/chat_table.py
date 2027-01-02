"""Render a streamed GFM table in an ACP Chat."""

import os

from automation import APP
from chat_links import agent
from crash import window
from editor import clipboard, keys
from flow import ROOT, click, drag, screen, wait, x
from hosts import local_service
from workspace import send

from tests.opencode_acp import ready

TABLE = """| 名称 | URL | 分类 |
|---|---|---|
| 百度 | https://www.baidu.com | 搜索 |
| Google | https://www.google.com | 搜索 |
| GitHub | https://github.com | 开发 |
| 哔哩哔哩 | https://www.bilibili.com | 视频 |
| 知乎 | https://www.zhihu.com | 社区 |
| 淘宝 | https://www.taobao.com | 购物 |
| 京东 | https://www.jd.com | 购物 |
| OpenAI | https://openai.com | 人工智能<br>一<br>二 |"""


def exercise():
    wait("Chat open", ready, timeout=55)
    send("show links")

    def links():
        image = screen()
        # A URL underline spans many more consecutive pixels than the glyphs.
        rows = []
        for y in range(160, 680):
            pixels = image.crop((30, y, 910, y + 1)).getcolors(1024)
            if (not rows or y > rows[-1] + 3) and any(
                rgb == (130, 186, 255) and n > 75 for n, rgb in pixels
            ):
                rows.append(y)
        return rows if len(rows) == 8 else None

    try:
        rows = wait("eight URLs", links, timeout=40)
        image = screen()
        first, last = rows[0], rows[-1]
        # The last cell ends on the third line of its row.
        drag(37, first - 7, 768, last + 15)
        keys("ctrl+c")
        body = "\n".join(
            "\t".join(cell.strip() for cell in line.split("|")[1:-1]).replace(
                "<br>", " "
            )
            for line in TABLE.splitlines()[2:]
        )
        wait(
            "copy tab-separated cells without the Markdown pipes",
            lambda: clipboard() == body,
        )
        link = max(
            x for x in range(30, 910) if image.getpixel((x, first)) == (130, 186, 255)
        )
        x("mousemove", link - 15, first - 7, "click", 3)
        keys("Down", "Return")
        wait("copy the URL from a cell", lambda: clipboard() == "https://www.baidu.com")
        # Shift+click selects from the last click, and opens no link.
        click(37, first - 7)
        x("keydown", "shift")
        click(768, last + 15)
        x("keyup", "shift")
        keys("ctrl+c")
        wait("copy between two clicks", lambda: clipboard() == body)
        # Beside the first of three lines, a cell with one line in the middle
        # still selects its own text.
        drag(37, last - 29, 150, last - 29)
        keys("ctrl+c")
        wait("copy one cell of a tall row", lambda: clipboard() == "OpenAI")
        if os.getenv("GLADTERM_CAPTURE"):
            image.save(ROOT / "native-ui/target/chat-table-acp.png")
    except Exception:
        screen().save(ROOT / "native-ui/target/failed-chat-table-acp.png")
        raise


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with (
        local_service(),
        window(cli=[APP, "run", "python3", "--acp", "--", "-c", agent(TABLE)]),
    ):
        exercise()
