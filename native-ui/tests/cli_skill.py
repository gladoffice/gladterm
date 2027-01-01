"""gladterm skill: the text, its installation and the refusal for agents."""

import json
from pathlib import Path

from cli import DENIED, HOME, USAGE, Agent, main
from flow import ROOT, wait


def guide(cli):
    names = [line.split()[0] for line in cli.text("guide").splitlines() if line[:2] == "  "]
    assert {"settings", "shortcuts", "lua", "plugins", "themes"} <= set(names)
    for name in names:
        assert cli.json("guide", name)["topic"] == name
    assert "startup.lua" in cli.text("guide", "lua")
    cli.fails(USAGE, "guide", "nothing")


def exercise(cli):
    guide(cli)
    text = cli.text("skill")
    assert text.startswith("---\nname: gladterm\n")
    # The script in the checkout starts the program by its path.
    program = next(word for word in text.split() if word.strip("`").endswith("/gladterm"))
    program = program.strip("`")
    assert Path(program).samefile(ROOT / "target/release/gladterm"), program
    assert cli.json("skill")["path"] is None

    # An agent reads the text but does not install it.
    agent = Agent(cli.api)
    code, out, err = agent.run("skill")
    assert code == 0 and out == text, err
    file = HOME / ".claude/skills/gladterm/SKILL.md"
    code, _, err = agent.run("skill", "--install", "claude", "--json")
    assert code == DENIED and "Only the user" in json.loads(err)["error"], err
    assert not file.exists()

    # The user installs it, twice after an update. It names no fixed path.
    for _ in range(2):
        assert cli.json("skill", "--install", "claude")["path"] == str(file)
        installed = file.read_text()
        assert '"$GLADTERM_CLI" --help' in installed and program not in installed
    cli.fails(USAGE, "skill", "--install", "other")

    # Another skill with this name stays, and so does an edited copy.
    other = HOME / ".codex/skills/gladterm/SKILL.md"
    other.parent.mkdir(parents=True)
    header = "---\nname: gladterm\ndescription: My notes\n---\n"
    for mine in "mine", header, f"{installed}\nMine.\n":
        other.write_text(mine)
        assert "another skill" in cli.fails(1, "skill", "--install", "codex")
        assert other.read_text() == mine

    # The variable names this command line in every terminal.
    shell = agent.dir / "variable"
    cli.api.call(
        "spawn",
        argv=["/bin/sh", "-c", f'"$GLADTERM_CLI" skill > {shell}'],
        cwd=str(HOME),
        cols=80,
        rows=24,
    )
    wait("program from the variable", lambda: shell.exists() and shell.read_text())
    assert "name: gladterm" in shell.read_text()


if __name__ == "__main__":
    main(exercise)
