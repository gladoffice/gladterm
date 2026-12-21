"""Render a streamed GFM table in ACP, Claude Code, Agent SDK and Codex RPC."""

import os
import sys

from automation import APP, HOME
from chat_links import agent
from crash import window
from editor import clipboard, keys
from flow import ROOT, chat_active, click, drag, screen, wait
from hosts import local_service
from managed_shell import local_agent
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
| OpenAI | https://openai.com | 人工智能 |"""


def exercise(name):
    wait("Chat open", lambda: chat_active() and ready(), timeout=55)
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
        drag(29, first - 7, 910, last - 7)
        keys("ctrl+c")
        body = "\n".join(
            "\t".join(cell.strip() for cell in line.split("|")[1:-1])
            for line in TABLE.splitlines()[2:]
        )
        wait(
            "copy tab-separated cells without the Markdown pipes",
            lambda: clipboard() == body,
        )
        end = max(
            x for x in range(30, 910) if image.getpixel((x, first)) == (130, 186, 255)
        )
        click(end + 15, first - 7)
        wait("copy the URL from a cell", lambda: clipboard() == "https://www.baidu.com")
        if os.getenv("GLADTERM_CAPTURE"):
            image.save(ROOT / f"native-ui/target/chat-table-{name}.png")
    except Exception:
        screen().save(ROOT / f"native-ui/target/failed-chat-table-{name}.png")
        raise


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    if len(sys.argv) == 1:
        with (
            local_service(),
            window(cli=[APP, "run", "python3", "--acp", "--", "-c", agent(TABLE)]),
        ):
            exercise("acp")
    else:
        name, binary, mode, *options = sys.argv[1:]
        if mode == "--sdk":
            sdk = HOME / ".local/share/gladterm/claude-sdk"
            sdk.parent.mkdir(parents=True)
            sdk.symlink_to(options[0])
        os.environ["PATH"] = f"{HOME}/bin:{ROOT}/target/x11/usr/bin:/usr/bin:/bin"
        with local_agent(name, binary) as (_, _, project, fixture):
            fixture.RESPONSE = TABLE
            with window(cli=[APP, "run", name, mode, "--cd", project]):
                exercise(name + mode)
