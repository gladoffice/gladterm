# GladTerm 开发指南

## 目标

做可日用的高性能通用终端。优先打磨 Linux，保留移植 macOS、Windows 和远程控制的边界。设计时考虑几十个并发 PTY、高频 TUI 重绘和后台消耗。用户关掉所有增强后，普通终端仍应独立可用。优先简单、可演进的实现，专项实验放在 research/ 或 bench/。

## 改动前先确认

- `src/main.rs`、`src/session.rs` 管理后台、PTY 和控制权。关闭 GUI 可保留会话。会话 ID 只在所属服务实例内有效，多个观察者共享一个控制者。远端的目录和进程由远端主机解释。
- `native-ui/src/` 是 Rust + GPUI 桌面端。系统相关逻辑集中在 `platform/`。原始网格维护光标、选择和鼠标坐标，Reader 和 Chat 使用独立布局。任意增强出错都要能回到原程序。留意中文输入法合成、宽字符和跨标签焦点交接。
- 保留原版 CLI/TUI 的认证、通信、上下文和执行逻辑。通过明确公开的事件和能力做适配。无法确定时标明未知，保留草稿和人工核对入口。禁止根据屏幕文字、历史回放或通知自动提交、授权或重试写入。
- 插件优先复用公开的 Lua、Rust 和声明式接口。别把特定 harness 的规则放进 PTY 热路径。不要在日志、测试样本或截图中泄露用户会话、令牌或私有目录。

## 工作与验证

- 从根目录运行 `cargo build --release --locked`、`./native-ui/build.sh`、`./gladterm open`。后台和桌面是两个 Cargo 工程，桌面工具链和依赖见 [原生客户端](native-ui/README.md)。
- 按用户可用的功能块推进。开发时只查相关代码，提交前跑受影响包的单测、lint 和相关端到端用例。根包用 `cargo test --release --locked` 和 `cargo clippy --release --locked --all-targets -- -D warnings`。桌面在 native-ui/ 用 Rust 1.100.1，GPUI 交互用 `native-ui/tests/run.sh native-ui/tests/flow.py` 等对应脚本。测试要覆盖操作后的可见结果。
- 用独立 socket、临时 HOME 和测试程序验证。不要重启持有用户会话的后台。提交正文用 3～6 行写清改动、检查及结果数字。区分实测与未验证范围。

## 从哪里读起

[日常操作](README.md) · [后台与网格](docs/architecture.md) · [远程](docs/remote.md) · [启动脚本](docs/startup.md) · [自动化范围与计划](docs/automation.md) · [插件接口](docs/worker.md) · [Chat 适配](docs/chat-adapters.md) · [Agent 使用说明](docs/agents.md)

这里只保留长期有效的约束。功能细节随代码更新对应文档，避免把会话进度和临时决定写进本文件。
