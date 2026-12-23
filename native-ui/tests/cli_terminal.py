"""gladterm terminal in a real window."""

import json

from cli import Agent, main


def exercise(cli):
    (shell,) = cli.json("terminal", "list")["terminals"]
    assert shell["session"] == 1 and shell["agent"] is None and shell["controlled"]
    agent = Agent(cli.api)
    code, out, err = agent.run("terminal", "list", "--json")
    assert code == 0, err
    names = {t["session"]: t["agent"] for t in json.loads(out)["terminals"]}
    assert names == {1: None, agent.session: "claude"}


if __name__ == "__main__":
    main(exercise)
