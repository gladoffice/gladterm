#!/usr/bin/env python3
"""Ask a real local llama-server the same question over both protocols."""

import argparse
import json
import re
from contextlib import closing
from http.client import HTTPConnection
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("port", type=int)
    args = parser.parse_args()
    key_path = Path(__file__).resolve().parents[2] / "target/inference/api-key"
    if not key_path.exists():
        raise SystemExit("请先在另一个终端启动 research/inference/serve.sh。")
    key = key_path.read_text().strip()
    question = "What is 2 + 3? Reply with only the digit."

    def ask(path, headers, **params):
        body = json.dumps(dict(model="qwen3:0.6b", **params))
        with closing(HTTPConnection("127.0.0.1", args.port)) as client:
            client.request(
                "POST", path, body, {"Content-Type": "application/json", **headers}
            )
            response = client.getresponse()
            if response.status != 200:
                raise SystemExit(
                    f"{path} HTTP {response.status}，请核对服务端口和启动日志。"
                )
            return json.load(response)

    messages = ask(
        "/v1/messages",
        {"x-api-key": key, "anthropic-version": "2023-06-01"},
        messages=[{"role": "user", "content": question}],
        max_tokens=40,
    )
    responses = ask(
        "/v1/responses",
        {"Authorization": f"Bearer {key}"},
        input=question,
        max_output_tokens=40,
    )
    for path, answer in [
        ("/v1/messages", messages["content"][0]["text"]),
        ("/v1/responses", responses["output"][0]["content"][0]["text"]),
    ]:
        print(path, answer)
        if not re.search(r"\b5\b", answer):
            raise SystemExit("请检查上述回答，预期结果为 5。")


if __name__ == "__main__":
    try:
        main()
    except ConnectionRefusedError:
        raise SystemExit("连接失败，请核对服务日志中 listening on 后面的端口。")
