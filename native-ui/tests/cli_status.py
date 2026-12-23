"""gladterm status with and without an agent."""

from cli import USAGE, Agent, main


def exercise(cli):
    status = cli.json("status")
    assert status["sessions"] == 1 and status["agents"] == []
    assert status["service"] == cli.json("update", "service")
    agent = Agent(cli.api)
    status = cli.json("status")
    assert status["sessions"] == 2 and status["detached"] >= 1
    (entry,) = status["agents"]
    assert entry["session"] == agent.session and entry["waiting"] is False
    assert "Sessions: 2" in cli.text("status")
    # Agents may ask too.
    assert agent.run("status", "--json")[0] == 0
    cli.fails(USAGE, "status", "extra")


if __name__ == "__main__":
    main(exercise)
