"""gladterm skill: the text, its installation and the refusal for agents."""

import json

from cli import APP, DENIED, HOME, USAGE, Agent, main
from flow import wait


def exercise(cli):
    text = cli.text("skill")
    assert text.startswith("---\nname: gladterm\n") and f"{APP} --help" in text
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
        assert '"$GLADTERM_CLI" --help' in installed and str(APP) not in installed
    cli.fails(USAGE, "skill", "--install", "other")

    # Another skill with this name stays.
    other = HOME / ".codex/skills/gladterm/SKILL.md"
    other.parent.mkdir(parents=True)
    other.write_text("mine")
    assert "another skill" in cli.fails(1, "skill", "--install", "codex")
    assert other.read_text() == "mine"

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
