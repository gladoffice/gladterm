# 用本机 Qwen3 验证两种 HTTP 接口

在 Linux x86-64 的仓库根目录执行。需要 Bash、curl、OpenSSL、GNU tar、sha256sum 和 Python 3。实验机使用 CPU 10、11，其他机器可直接运行 `research/inference/serve.sh`。

```sh
taskset -c 10,11 research/inference/serve.sh
```

首次下载约 547 MB。脚本根据 [llama.cpp b13171 发布包](https://github.com/ggml-org/llama.cpp/releases/tag/b13171)和 [Ollama 清单](https://registry.ollama.ai/v2/library/qwen3/manifests/0.6b)固定文件并校验 SHA-256。llama.cpp 使用 [MIT 许可证](https://github.com/ggml-org/llama.cpp/blob/b13171/LICENSE)，[Qwen3 0.6B Q4_K_M](https://ollama.com/library/qwen3:0.6b) 使用 Apache-2.0。

看到 `listening on http://127.0.0.1:端口` 后，在另一个终端运行以下命令，将 38111 换成日志中的端口号。

```sh
python3 research/inference/probe.py 38111
```

两个请求都询问 2 加 3，实测 [llama.cpp 的兼容接口](https://github.com/ggml-org/llama.cpp/blob/b13171/tools/server/README.md) `/v1/messages` 和 `/v1/responses` 均返回 HTTP 200、`2 + 3 = 5`。模型没有遵守只输出一个数字的要求。另测不带密钥提交到 `/v1/responses`，返回 HTTP 401。

[原版 Codex 实验](../codex-live/)使用本机 Responses，服务日志显示跳过了不支持的 `namespace` 工具定义。普通问答通过不能说明工具调用可用。[Anthropic 不支持通过网关把 Claude Code 路由到非 Claude 模型](https://code.claude.com/docs/en/llm-gateway)。本实验只用 Python 验证 Messages，没有将 Claude Code 接入 Qwen。

服务仅监听随机环回端口，使用独立 HOME、`--offline`、两个 CPU 线程、两个各 32768 token 的窗口，关闭网页界面和思考模式。本机进程常驻内存约 8 GB。脚本生成一次性本地密钥 `target/inference/api-key`（0600），只供本次推理。不要传入个人凭据或私有数据。Ctrl+C 停止服务并清理密钥、临时 HOME 和解压目录。缓存的两份下载文件保存在 `target/inference/`，停服后可删除。
