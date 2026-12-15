# Testing two HTTP APIs with a local Qwen3 model

Run from the repository root on Linux x86-64 with Bash, curl, OpenSSL, GNU tar, sha256sum, and Python 3. The test machine used CPUs 10 and 11. On other machines, you can run `research/inference/serve.sh` directly.

```sh
taskset -c 10,11 research/inference/serve.sh
```

The first run downloads about 547 MB. The script pins the files from the [llama.cpp b13171 release](https://github.com/ggml-org/llama.cpp/releases/tag/b13171) and the [Ollama manifest](https://registry.ollama.ai/v2/library/qwen3/manifests/0.6b) and verifies their SHA-256 checksums. llama.cpp uses the [MIT license](https://github.com/ggml-org/llama.cpp/blob/b13171/LICENSE). [Qwen3 0.6B Q4_K_M](https://ollama.com/library/qwen3:0.6b) uses Apache-2.0.

When you see `listening on http://127.0.0.1:PORT`, run this command in another terminal. Replace 38111 with the port number from the log.

```sh
python3 research/inference/probe.py 38111
```

Both requests ask the model to add 2 and 3. In our test, the [llama.cpp compatibility endpoints](https://github.com/ggml-org/llama.cpp/blob/b13171/tools/server/README.md) `/v1/messages` and `/v1/responses` both returned HTTP 200 and `2 + 3 = 5`. The model ignored the instruction to return a single number. A separate request to `/v1/responses` without an API key returned HTTP 401.

The [experiment with unmodified Codex](../codex-live/) used the local Responses API. The server logged that it skipped unsupported `namespace` tool definitions. Successful answers to simple questions tell us little about tool support. [Anthropic does not support routing Claude Code to non-Claude models through a gateway](https://code.claude.com/docs/en/llm-gateway). This experiment tested Messages with Python only. We did not connect Claude Code to Qwen.

The server listens on a random loopback port and uses an isolated `HOME`, `--offline`, two CPU threads, and two context windows of 32768 tokens each. The web UI and thinking mode are disabled. The process used about 8 GB of resident memory on the test machine. The script generates a temporary local API key at `target/inference/api-key` (mode `0600`) for this run only. Keep personal credentials and private data out of the test. Press Ctrl+C to stop the server and remove the key, temporary `HOME`, and extraction directory. The two downloads stay cached in `target/inference/`. You can delete them once the server stops.
