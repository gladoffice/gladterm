# OpenCode 2 的 GladTerm Chat 适配器

需要从独立输入框直接发送时，使用 [`gladterm run opencode --acp`](../../docs/agents.md#双向-acp)。下面的 Lua 方案适合需要保留同一个原版 TUI 的场景。

在 Linux 上用 OpenCode 2.0.32 验证。先构建仓库中的命令行、后台和 GPUI 客户端，确保后台的 PATH 能找到 `opencode`。从仓库根目录安装两个文件。

```bash
./gladterm plugin install plugins/opencode.chat.lua
install -Dm644 plugins/opencode/index.js \
  "${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins/opencode/index.js"
./gladterm run opencode
```

Chat 可编辑草稿。点 **Copy** 后按 F6 切回 OpenCode，按 Ctrl+Shift+V 粘贴，检查提示框后回车。再按 F6 可看回答和工具卡片。权限请求始终在原屏处理。OpenCode 使用全屏界面，适配器没有声明可验证的空提示符，因此没有直接发送按钮。

- [Lua 适配器](../opencode.chat.lua)在新 PTY 中启动 `opencode --standalone --session ID`。每次启动使用独立 ID 和原版 OpenCode 的私有服务。仅跟踪这一个新会话。切换 OpenCode 内部标签、打开其他会话或子任务后，Chat 仍绑定初始会话。
- [观察插件](index.js)通过 OpenCode 的[官方服务端事件接口](https://opencode.ai/docs/build/plugins/server/#events)订阅更新。OpenCode 自身加载 JavaScript，无需另装 Node 或 npm 包。只给这次启动设置 `OPENCODE_CONFIG_CONTENT`，已有同名环境变量将被覆盖。保留用户的配置文件，不改项目或全局 OpenCode 插件目录。
- 事件文件保留助手正文、提交标记、会话与消息 ID、工具名称和状态、审批 ID。用户提问正文、附件、工具参数、命令输出和审批内容不写入该文件。助手回复仍可能包含敏感内容。日志达到 1 MiB 后请回原屏继续，或启动新会话。关闭 PTY 时 GladTerm 回收日志。OpenCode 自己的存储仍由它管理。
- 若发送后 Chat 没有新消息，按 F6 检查原屏，确认 OpenCode 版本、上述 `index.js` 安装位置及插件配置。F5 只重载 Lua，替换观察插件后请新开会话。

集成测试使用临时 HOME、Xvfb、真实 OpenCode TUI 和回环地址的测试模型响应。运行 `native-ui/tests/run.sh tests/opencode_live.py`，无需账户或 API 密钥。它通过真实界面复制草稿，在 TUI 粘贴和发送，再从 Chat 复制返回的 Markdown 代码块。

卸载时运行 `./gladterm plugin remove opencode.chat.lua` 并移除上述安装目录中的 `opencode/index.js`。
