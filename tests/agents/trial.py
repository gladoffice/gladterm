"""Start one real agent program in GladTerm's service and record what happens.

Run python3 -m tests.agents.trial OUTPUT [NAME ...], only on a disposable machine:
it installs third-party programs. .github/workflows/agents-trial.yml does this. No
program gets an account, a key or the environment of the runner.
"""

import json
import os
import shlex
import subprocess as sp
import sys
import tempfile
import time
import traceback
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tests.agents import model
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[2]
CTRL_C, CTRL_D, ENTER, ESCAPE = b"\3", b"\4", b"\r", b"\33"

# Every download is pinned: npm by version, the rest by version and SHA-256.
# The folders and links are those of the official installers, whose scripts are
# not run where they fetch the newest version or ask to sign in.
FETCH = """
fetch() {
    curl -fsSL --retry 5 --retry-all-errors --proto '=https' -o "$HOME/download" "$1"
    echo "$2  $HOME/download" | sha256sum --check --quiet
}
bin=$HOME/.local/bin
mkdir -p "$bin"
"""


def npm(package):
    return f"npm install --global --prefix ~/.local --no-audit --no-fund {package}"


class Agent:
    def __init__(self, program, install, helps=(), flags=(), model=None):
        self.program, self.install = program, install
        # How to use the model of model.py: a script for the files, which knows
        # its $URL, then the environment and the arguments. None needs an account.
        self.model = model
        # More commands whose help matters, and the options in options.rs.
        self.helps, self.flags = helps, flags


AMP = "0.0.1798632045-gdea413"
CURSOR = "2026.12.29-c9d2c23"
DEVIN = "3000.18.13"
MUSE = "1.5.5-R11585.1"
LOOKASIDE = "https://lookaside.facebook.com/lookaside/muse/download/?channel=muse"
KIMI_FLAGS = ("--auto", "--yolo", "-y", "--yes", "--auto-approve")

FILES = (
    "import json, os, pathlib\n"
    + """
url, home = os.environ["URL"], pathlib.Path.home()
def put(name, data):
    file = home / name
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(data if isinstance(data, str) else json.dumps(data))
"""
)

AGENTS = {
    # https://ampcode.com/install.sh
    "amp": Agent(
        "amp",
        f"""
        fetch https://static.ampcode.com/cli/{AMP}/amp-linux-x64 \
            3cf62c420159c357f1710d2f91644abef57d6de2caef7d2e4ca17a3dae29e586
        mkdir -p ~/.amp/bin
        install -m 755 ~/download ~/.amp/bin/amp
        ln -s ~/.amp/bin/amp "$bin/amp"
        """,
        flags=("--dangerously-allow-all",),
    ),
    "amp-npm": Agent("amp", npm(f"@ampcode/cli@{AMP}")),
    # https://docs.cline.bot/getting-started/installing-cline
    "cline": Agent(
        "cline",
        npm("cline@3.0.77"),
        flags=("--yolo", "-y", "--auto-approve true", "--autoapprove true"),
        model=(
            """
import subprocess
subprocess.run(["cline", "auth", "openai", "--apikey", "demo", "--modelid", "demo",
                "--baseurl", url + "/v1"], timeout=60)
            """,
            {},
            "--auto-approve false",
        ),
    ),
    # https://docs.github.com/en/copilot/how-tos/copilot-cli
    "copilot": Agent(
        "copilot",
        npm("@github/copilot@1.0.129"),
        flags=("--allow-all", "--yolo", "--allow-all-tools", "--allow-tool shell"),
        model=(
            "",
            {
                "COPILOT_OFFLINE": "true",
                "COPILOT_PROVIDER_BASE_URL": "$URL/v1",
                "COPILOT_MODEL": "demo",
            },
            "",
        ),
    ),
    # https://cursor.com/install
    "cursor-agent": Agent(
        "cursor-agent",
        f"""
        fetch https://downloads.cursor.com/lab/{CURSOR}/linux/x64/agent-cli-package.tar.gz \
            64a6693919b85003f8af5da9485cd2e6ab1c1ded45f8ba72fa29eee65bebcf56
        dir=$HOME/.local/share/cursor-agent/versions/{CURSOR}
        mkdir -p "$dir"
        tar --strip-components=1 -xzf ~/download -C "$dir"
        ln -s "$dir/cursor-agent" "$bin/agent"
        ln -s "$dir/cursor-agent" "$bin/cursor-agent"
        """,
        flags=("--force", "-f", "--yolo"),
    ),
    # https://cli.devin.ai/install.sh
    "devin": Agent(
        "devin",
        f"""
        fetch https://static.devin.ai/cli/{DEVIN}/devin-{DEVIN}-x86_64-unknown-linux.tar.gz \
            1edcb419fd3b1327624c2458d7d08db653a7619a6b57831076a7fe6c89f3589d
        dir=$HOME/.local/share/devin/cli/_versions
        mkdir -p "$dir/{DEVIN}"
        tar -xzf ~/download -C "$dir/{DEVIN}"
        ln -s {DEVIN} "$dir/current"
        ln -s "$dir/current/bin/devin" "$bin/devin"
        """,
        flags=(
            "--permission-mode dangerous",
            "--permission-mode yolo",
            "--permission-mode bypass",
            "--permission-mode nonsense",
        ),
    ),
    # https://app.factory.ai/cli
    "droid": Agent(
        "droid",
        """
        fetch https://downloads.factory.ai/factory-cli/releases/1.42.0/linux/x64/droid \
            6e8bb71e50d5ebc6e0ee1899652b6d2e640ca8ce40bb775a1027fdbecfc67109
        install -m 755 ~/download "$bin/droid"
        """,
        helps=("exec --help",),
        flags=("--auto high", "--skip-permissions-unsafe"),
    ),
    # https://geminicli.com/docs/get-started/installation/
    "gemini": Agent(
        "gemini",
        npm("@google/gemini-cli@0.74.1"),
        flags=("--yolo", "-y", "--approval-mode yolo"),
        model=(
            """
put(".gemini/settings.json", {"security": {"auth": {"selectedType": "gemini-api-key"}}})
            """,
            {"GEMINI_API_KEY": "demo", "GOOGLE_GEMINI_BASE_URL": "$URL"},
            "",
        ),
    ),
    # https://hermes-agent.nousresearch.com/docs/getting-started/installation
    "hermes": Agent(
        "hermes",
        """
        commit=d8778557d325ba4ad5c7da02ec9717c7e7b72e66
        fetch https://raw.githubusercontent.com/NousResearch/hermes-agent/$commit/scripts/install.sh \
            3ed57075cda8a8301b3f39347852db0dbaad6fdd9c2f3c92c8719fd7b93cb084
        bash ~/download --commit $commit --non-interactive --skip-browser \
            --skip-computer-use --no-gateway-service --verbose
        """,
        helps=("chat --help",),
        flags=("--yolo",),
        model=(
            """
import subprocess
for key, value in {"provider": "custom", "default": "demo", "base_url": url + "/v1",
                   "api_key": "demo"}.items():
    subprocess.run(["hermes", "config", "set", "model." + key, value], timeout=60)
            """,
            {},
            "",
        ),
    ),
    # https://kilo.ai/docs/code-with-ai/platforms/cli
    "kilo": Agent(
        "kilo",
        npm("@kilocode/cli@7.11.3"),
        flags=("--auto", "--yolo", "--dangerously-skip-permissions"),
        model=(
            """
provider = {"npm": "@ai-sdk/openai-compatible", "name": "Demo",
            "options": {"baseURL": url + "/v1", "apiKey": "demo"},
            "models": {"demo": {"name": "Demo", "tool_call": True}}}
put(".config/kilo/kilo.json", {"model": "demo/demo", "provider": {"demo": provider},
                               "permission": {"bash": "ask"}})
            """,
            {},
            "",
        ),
    ),
    # https://code.kimi.com/kimi-code/install.sh
    "kimi": Agent(
        "kimi",
        """
        fetch https://code.kimi.com/kimi-code/binaries/2.12.0/kimi-code-linux-x64 \
            0e835a435cf01a6c34b7f60f022801a9ca7bda5f139e45ed9dd281f916b1d56e
        mkdir -p ~/.kimi-code/bin
        install -m 755 ~/download ~/.kimi-code/bin/kimi
        ln -s ~/.kimi-code/bin/kimi "$bin/kimi"
        """,
        flags=KIMI_FLAGS,
        model=(
            """
put(".kimi-code/config.toml", f'''
default_model = "demo"
[providers.demo]
type = "openai"
base_url = "{url}/v1"
api_key = "demo"
[models.demo]
provider = "demo"
model = "demo"
max_context_size = 200000
capabilities = ["tool_use"]
''')
            """,
            {},
            "",
        ),
    ),
    "kimi-npm": Agent("kimi", npm("@moonshot-ai/kimi-code@2.12.0")),
    # https://cli.kiro.dev/install
    "kiro-cli": Agent(
        "kiro-cli",
        """
        fetch https://prod.download.cli.kiro.dev/stable/3.14.0/kirocli-x86_64-linux.zip \
            71ff4460f103fc482eb5e4a44906e8355b95b3ce6594f26e62f1c93744360c40
        unzip -q ~/download -d ~/extract
        KIRO_CLI_SKIP_SETUP=1 KIRO_CLI_NO_MODIFY_PATH=1 bash ~/extract/kirocli/install.sh
        """,
        helps=("chat --help", "--help-all"),
        flags=("--trust-all-tools", "chat --trust-all-tools"),
    ),
    # https://github.com/letta-ai/letta-code#readme
    "letta": Agent(
        "letta",
        npm("@letta-ai/letta-code@0.34.130"),
        flags=(
            "--yolo",
            "--permission-mode unrestricted",
            "--permission-mode bypassPermissions",
            "--permission-mode fullAccess",
            "--permission-mode nonsense",
        ),
        model=(
            "",
            {
                "OPENAI_COMPATIBLE_API_KEY": "demo",
                "OPENAI_COMPATIBLE_BASE_URL": "$URL/v1",
            },
            "--backend local --model openai-compatible/demo",
        ),
    ),
    # https://maki.sh/install.sh
    "maki": Agent(
        "maki",
        """
        fetch https://github.com/tontinton/maki/releases/download/v0.8.3/maki-v0.8.3-x86_64-unknown-linux-musl.tar.gz \
            85922f11a5a2b320dde80bab2cd069316b700e57c5854770e28d75e75a4e2bbe
        tar -xzf ~/download -C "$bin" maki
        """,
        flags=("--yolo", "--dangerously-skip-permissions"),
        model=("", {"LLAMA_CPP_HOST": "$URL"}, "--model llama-cpp/demo"),
    ),
    # https://dev.meta.ai/install.sh puts a launcher there that runs this file.
    "muse": Agent(
        "muse",
        f"""
        fetch '{LOOKASIDE}&version={MUSE}&file=muse-x86-linux' \
            cd34211ca3e22a1847108c0ea2631a54f5e682b5c4ccda2312443685cde409af
        install -m 755 ~/download "$bin/muse-bin-{MUSE}"
        printf '#!/usr/bin/env bash\\nexec "%s" "$@"\\n' "$bin/muse-bin-{MUSE}" > "$bin/muse"
        chmod 755 "$bin/muse"
        """,
        flags=(
            "--yolo",
            "--permission-profile :unrestricted",
            "--disable-approval",
            "--approval-mode never",
            "--disable-sandbox",
            "--approval-mode nonsense",
        ),
        model=(
            """
put(".config/muse/settings.json", {
    "schema_version": 1, "provider": "meta", "model": "demo",
    "endpoint_transport": {"base_url": url + "/v1", "auth": "command",
                           "bearer_command": ["echo", "demo"]}})
            """,
            {},
            "",
        ),
    ),
    # https://pi.dev/install.sh
    "pi": Agent(
        "pi",
        npm("--ignore-scripts @earendil-works/pi-coding-agent@1.12.0"),
        flags=("--approve", "--yolo"),
        model=(
            """
put(".pi/agent/models.json", {"providers": {"demo": {
    "baseUrl": url + "/v1", "api": "openai-completions", "apiKey": "demo",
    "models": [{"id": "demo"}]}}})
            """,
            {},
            "--model demo/demo",
        ),
    ),
    # https://github.com/QwenLM/qwen-code#installation
    "qwen": Agent(
        "qwen",
        npm("@qwen-code/qwen-code@0.35.0"),
        flags=("--yolo", "-y", "--approval-mode yolo"),
        model=(
            """
put(".qwen/settings.json", {"security": {"auth": {"selectedType": "openai"}},
                            "model": {"name": "demo"}})
            """,
            {
                "OPENAI_API_KEY": "demo",
                "OPENAI_BASE_URL": "$URL/v1",
                "OPENAI_MODEL": "demo",
            },
            "--approval-mode default",
        ),
    ),
}

# The installer of Cursor also makes this command, and its help names only this.
AGENTS["agent"] = Agent("agent", AGENTS["cursor-agent"].install)


class Trial:
    def __init__(self, agent, home, out):
        self.agent, self.home, self.out = agent, home, out
        self.project = home / "project"
        node = sp.check_output(["node", "-p", "process.execPath"], text=True)
        path = [home / ".local/bin", Path(node).parent, "/usr/bin", "/bin"]
        self.env = {
            "HOME": str(home),
            "USER": "trial",
            "SHELL": "/bin/bash",
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
            "XDG_RUNTIME_DIR": str(home / "run"),
            "PATH": ":".join(map(str, path)),
        }
        (home / "run").mkdir(mode=0o700)
        self.project.mkdir()
        self.sh("git init -q && echo '# Demo' > README.md")

    def say(self, title, text=""):
        with self.out.open("a") as file:
            file.write(f"\n===== {title}\n{text}".rstrip() + "\n")

    def sh(self, command, seconds=60):
        try:
            result = sp.run(
                ["timeout", "-k", "5", str(seconds), "bash", "-c", command],
                env=self.env,
                cwd=self.project,
                stdin=sp.DEVNULL,
                stdout=sp.PIPE,
                stderr=sp.STDOUT,
                text=True,
                errors="replace",
                check=False,
            )
            return f"{result.stdout.rstrip()}\n[status {result.returncode}]"
        except OSError as e:
            return str(e)

    def install(self):
        script = "set -euo pipefail\n" + FETCH + self.agent.install
        self.say("install", self.sh(script, 900)[-6000:])
        program = self.agent.program
        self.say(
            "program",
            self.sh(f'p=$(command -v {program}); ls -l "$p"; f=$(readlink -f "$p"); '
                    'ls -l "$f"; file -b "$f" | cut -c1-200; head -c 80 "$f" | head -1 | tr -cd "[:print:]"'),
        )  # fmt: skip
        self.say("--version", self.sh(f"{program} --version"))
        for args in ("--help", *self.agent.helps):
            self.say(args, self.sh(f"{program} {args}"))

    def serve(self):
        self.daemon = sp.Popen(
            [ROOT / "gladterm", "serve", "--engine", "libghostty"],
            cwd=self.home,
            env=self.env,
        )
        path = self.home / f"run/gladterm-{os.getuid()}/control"
        for _ in range(100):
            if path.is_socket():
                break
            time.sleep(0.1)
        self.control = Connection(str(path))
        self.control.socket.settimeout(30)

    def spawn(self, *argv):
        fields = {"cols": 100, "rows": 32, "cwd": str(self.project)}
        return self.control.call("spawn", argv=list(map(str, argv)), **fields)["id"]

    def send(self, sid, data):
        try:
            self.control.call("input", id=sid, data=list(data))
        except ValueError as e:
            self.say("input refused", str(e))

    def screen(self, sid):
        frame = self.control.call("poll", id=sid, after=0, wait=0)
        lines = ["".join(run[1] for run in row).rstrip() for row in frame.pop("lines")]
        return "\n".join(lines).rstrip(), frame

    def row(self, sid):
        rows = self.control.call("overview")["sessions"]
        return next((row for row in rows if row["id"] == sid), None)

    def follow(self, sid, seconds, until=()):
        """Log every change of what Sessions shows until the time is over, or a
        moment after one of the states in `until`."""
        last, start = None, time.monotonic()
        end = start + seconds
        changes = []
        while time.monotonic() < end:
            row = self.row(sid) or {}
            keys = ("program", "agent", "state", "title", "notice", "exit", "progress")
            now = {key: row.get(key) for key in keys if row.get(key) is not None}
            if now != last:
                last = now
                at = time.monotonic() - start
                changes.append(f"{at:5.1f} {json.dumps(now, ensure_ascii=False)}")
                if now.get("state") in until:
                    end = time.monotonic() + 2
            time.sleep(0.2)
        if len(changes) > 40:
            changes[20:-20] = [f"... {len(changes) - 40} more"]
        return "\n".join(changes)

    def look(self, sid, title, seconds, until=()):
        changes = self.follow(sid, seconds, until)
        try:
            text, frame = self.screen(sid)
        except ValueError as e:
            text, frame = str(e), {}
        try:
            why = self.control.call("explain", id=sid, screen=True)
            why = {
                k: why.get(k) for k in ("agent", "state", "source", "rule", "warning")
            }
        except ValueError as e:
            why = str(e)
        frame.pop("colors", None)
        self.say(
            title,
            f"{changes}\n--- explain: {json.dumps(why, ensure_ascii=False)}\n"
            f"--- frame: {json.dumps(frame, ensure_ascii=False)[:900]}\n"
            f"--- screen\n{text}",
        )
        return text

    def turn(self):
        """One turn with the model on loopback: work, a question and the end."""
        server = model.serve()
        url = f"http://127.0.0.1:{server.server_port}"
        files, env, args = self.agent.model
        script = shlex.quote(FILES + files)
        self.say("files for the model", self.sh(f"URL={url} python3 -c {script}", 200))
        words = [f"{key}={value.replace('$URL', url)}" for key, value in env.items()]
        program = self.home / ".local/bin" / self.agent.program
        sid = self.spawn("/usr/bin/env", *words, program, *shlex.split(args))
        text = self.look(sid, "with a model", 25)
        for _ in range(4):
            if "any other key to close" in text or "Esc skip" in text:
                self.send(sid, ESCAPE)
            elif "trust" in text.lower() or "ENTER/SPACE select" in text:
                self.send(sid, ENTER)
            else:
                break
            text = self.look(sid, "after a question before the start", 20, ("ready",))
        self.send(sid, model.PROMPT.encode())
        time.sleep(1)
        self.send(sid, ENTER)
        self.look(sid, "sent, the model thinks", 3)
        text = self.look(
            sid, "the model asks for a command", 25, ("blocked", "approval")
        )
        yes = "y allow" in text.lower() or "[y] approve" in text.lower()
        self.send(sid, b"y" if yes else ENTER)
        self.look(sid, "answered, the model thinks again", 3)
        self.look(sid, "after the turn", 20, ("ready", "completed"))
        for _ in range(3):
            self.send(sid, CTRL_C)
            time.sleep(0.4)
        self.look(sid, "ended with Ctrl+C", 3)
        self.say("requests", "\n".join(server.log)[-4000:])
        server.shutdown()

    def processes(self):
        """What the service runs for this session, as `agents::identify` sees it."""
        rows = sp.check_output(
            ["ps", "-eo", "pid=,ppid=,tpgid=,comm:20=,args="], text=True
        )
        found, text = {str(self.daemon.pid)}, []
        for line in rows.splitlines():
            pid, parent = line.split()[:2]
            if parent in found:
                found.add(pid)
                text.append(line[:300])
        self.say("processes", "\n".join(text))

    def interface(self):
        """Start like the + menu, then resize, Ctrl+C and exit."""
        program = self.home / ".local/bin" / self.agent.program
        sid = self.spawn(ROOT / "gladterm", "--internal-agent", program)
        self.look(sid, "first screen", 30)
        self.processes()
        self.control.call("resize", id=sid, cols=60, rows=20)
        self.look(sid, "resized to 60x20", 3)
        self.control.call("resize", id=sid, cols=100, rows=32)
        self.look(sid, "resized back", 3)
        self.send(sid, CTRL_C)
        self.look(sid, "Ctrl+C", 2)
        self.send(sid, CTRL_C)
        self.look(sid, "second Ctrl+C", 6)

    def shell(self):
        """Type the name in a shell. After the end, nothing may stay behind."""
        sid = self.spawn(ROOT / "gladterm", "--internal-shell")
        time.sleep(1)
        self.send(sid, self.agent.program.encode() + ENTER)
        self.look(sid, "typed in a shell", 15)
        for _ in range(3):
            self.send(sid, CTRL_C)
            time.sleep(0.4)
        self.look(sid, "left with Ctrl+C", 4)
        self.send(sid, CTRL_D)
        self.look(sid, "and Ctrl+D", 3)

    def options(self):
        for flags in (*self.agent.flags, "--no-such-option"):
            program = self.home / ".local/bin" / self.agent.program
            sid = self.spawn(program, *shlex.split(flags))
            self.look(sid, f"option {flags}", 10)
            try:
                self.control.call("close", id=sid)
            except ValueError as e:
                self.say("close", str(e))

    def run(self):
        self.install()
        self.serve()
        try:
            self.interface()
            self.shell()
            self.options()
            if self.agent.model:
                self.turn()
            files = (
                "find ~ -newer ~/run -type f -size -200k -not -path '*/node_modules/*'"
            )
            self.say("files", self.sh(f"{files} | grep -v '/[.]cache/' | head -150"))
        finally:
            self.daemon.terminate()
            self.daemon.wait(15)


def attempt(name, out):
    try:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
            Trial(AGENTS[name], Path(home), out / f"{name}.txt").run()
        return f"{name}: done"
    except (OSError, ValueError, KeyError, sp.SubprocessError):
        return f"::error::{name}: {traceback.format_exc()}".replace("\n", "%0A")


def main():
    out, names = Path(sys.argv[1]), sys.argv[2:] or AGENTS
    out.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(4) as pool:
        for result in pool.map(lambda name: attempt(name, out), names):
            print(result, flush=True)


if __name__ == "__main__":
    main()
