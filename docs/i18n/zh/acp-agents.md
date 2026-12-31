# 启动其他ACP智能体

如需从[当前终端窗格](agents.md#bash-and-zsh-shortcuts)启动，请将这些示例中的`gladterm run`改为`gladterm inline`。在终端运行原始ACP CLI时，其TUI会保持打开。右键点击其标签页，选择**新建ACP对话**，即可在新标签页中开启独立对话。

在本地桌面窗口中，将鼠标悬停在“**+**”上方。每次打开启动器时，都会检查已安装的程序，包括Claude Code、Codex和OpenCode。只显示可执行文件。先选择目标，再点击智能体。如果[GladTerm能识别该智能体的终端程序](agents.md#launch-from-the-desktop)，就会在其中启动。右键点击智能体，再选择以**ACP**结尾的条目，即可通过ACP使用对话。如果智能体只有ACP命令，就会立即打开对话。将鼠标悬停在智能体上方，即可查看点击时会运行什么。菜单只检查可执行文件路径，不运行智能体，也不替你登录。它会跳过VS Code Copilot的安装程序占位脚本。单凭可执行文件名无法确定兼容性。

GladTerm依次检查桌面应用的PATH中的绝对目录、`~/.local/bin`，以及`$NVM_DIR`或`~/.nvm`下NVM默认使用的Node.js安装目录。`24`、`24.21`及`v24.21.0`之类的数字版本默认值会选定最新的匹配版本。别名`node`和`stable`会选定最新的已安装版本。对于其他别名，请在PATH中已有所需版本的Shell中启动GladTerm。随后在`~/.cargo/bin`、`~/.bun/bin`、`~/.local/share/pnpm`和`~/.npm-global/bin`中继续搜索。OpenCode、Kimi Code和Grok还会分别检查各自的`~/.opencode/bin`、`~/.kimi-code/bin`和`~/.grok/bin`目录。从菜单启动时，会将程序的绝对路径传给服务，因此`codebuddy --acp`之类的npm启动器可以使用自己的Node.js安装目录。

[桌面预设](../native-ui/src/tabs/launcher/acp.rs)涵盖46个不同的可执行文件名，其中Kimi和OpenCode重复的注册表条目已经合并。Google Antigravity使用[官方`agy acp`命令](https://antigravity.google/docs/cli/acp/)。如果Antigravity和OpenCode已安装，两者按此前后顺序出现在第一行末尾。将鼠标悬停在OpenCode上方会显示`OpenCode TUI    opencode`。点击即启动这个终端程序。右键菜单中的**OpenCode ACP**运行`opencode acp`。Claude Agent和Codex ACP需要各自独立的适配器。如果还安装了Claude Code或Codex，可在其图标的右键菜单中找到对应项。普通的Claude Code和Codex快捷方式仍然运行原生TUI。将程序安装到PATH中已有的目录后，请重新打开启动器。如果更改了PATH，请从新的环境重新启动桌面应用。Shell别名和函数仅在当前Shell中有效。使用自定义可执行文件或其他参数时，请用命令行启动。

请先按智能体自身的说明安装并登录可信的智能体。在项目目录中，使用已安装的可执行文件开启新对话。将其ACP参数放在第二个`--`分隔符之后。

```sh
gladterm run freehand --acp -- acp
gladterm run kimi --acp -- acp
gladterm run qodercli --acp -- --acp
gladterm run gemini --acp -- --acp
gladterm run qwen --acp -- --acp --experimental-skills
```

对于OpenCode、Claude Agent和Codex，请使用[内置命令](agents.md#two-way-acp)。这三种智能体已有集成测试。启动另一个程序无法将运行中的TUI转移到新的ACP会话。

[Freehand 0.1.4或更高版本](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md)使用`freehand acp`。请先使用`freehand login`登录。Freehand可以通过ACP执行本地命令，而不询问权限。请仅在可信的环境中使用。如需隔离项目，请使用容器或虚拟机。

## 自定义ACP启动器

打开**设置→智能体**并选择**ACP**，也可以按“**Ctrl+,**”、**Ctrl+4**和**Alt+2**。列表先显示已安装的智能体，其余程序的预设位于**未安装**下方。智能体的开关可以[在“**+**”菜单中隐藏该智能体](agents.md#choose-and-change-agents)。通过**新建**添加其他命令，或选择一个预设以覆盖其命令和品牌标识。请只配置你信任的程序。检查适配器时会以你的账户权限运行选中的可执行文件。

| 字段 | 示例 | 行为 |
|---|---|---|
| ID | `my-agent` | 使用前台CLI命令名称，即可在终端中使用对话操作。如果新ID为空，则使用可执行文件名，在Windows上不带扩展名。预设的ID无法更改。 |
| 名称 | `My Agent` | 显示在新建菜单、标签页和对话中。 |
| 文件路径 | `/opt/My Agent/bin/my-agent` | 输入不带引号的可执行文件名或绝对路径。 |
| argv | `serve --stdio --profile 'Local work'` | 含有空格的参数需用引号括起来。在Windows上，反斜杠是普通字符，紧挨在双引号前面时除外。不调用Shell，变量、通配符和管道按字面处理。请使用智能体自身的身份验证配置。参数会显示在提示信息中，并以明文保存。 |
| SVG | `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="teal"/></svg>` | 可粘贴不超过256 KiB的矢量图形。请检查预览。禁止外部文件和嵌入的栅格图像。 |

**检查适配器**或**Ctrl+Enter**仅请求ACP v1初始化，超时时间为90秒。不会创建会话或发送消息。成功响应并不表示登录状态或模型访问权限已通过验证。点击**保存**或按**Ctrl+S**，即可在所有窗口中使用该启动器。**放弃**丢弃表单中尚未保存的更改。保存或放弃更改后，按**Esc**关闭设置。将鼠标悬停在“**+**”上方，再点击图标开启新对话。如果智能体还有终端程序，请右键点击图标，选择以**ACP**结尾的条目。覆盖设置只更改ACP命令。**TUI**标签页包含终端程序。

选择已保存的条目，点击**重置**可恢复内置启动器，但不更改开关状态；点击**移除**可删除自定义启动器。请确认更改。现有进程保留其启动参数。只有与预设不同的字段会保存在[配置文件目录](guide/configuration.md)内的`acp.json`中。明确通过命令行启动时，使用命令行自身的参数。

## 查找启动入口

这些候选程序来自截至2026年12月16日的[ACP注册表](https://github.com/agentclientprotocol/registry)及其[分发元数据](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json)。条目包含社区桥接程序和旧版ID。列入注册表并不代表兼容、得到供应商认可或拥有重新分发图标的权利。

智能体名称链接到注册表中的图形，以便识别。[注册表要求使用单色图标](https://github.com/agentclientprotocol/registry/blob/main/CONTRIBUTING.md)。如果有随附的[彩色标识](../NOTICE.md#product-names-trademarks-and-fair-use)，所有版本的新建菜单、标签页及对话会统一使用它。部分条目使用产品系列的标志，例如Kimi Code使用Kimi、Cortex Code使用Snowflake、DeepAgents使用LangChain。下表在有Linux x86-64可执行文件名时显示该名称，否则显示软件包名。对于软件包，请在其文档中查询安装后的命令。软件包名和注册表ID不一定是命令。使用这些参数前，请查阅你所用版本的帮助信息。如果未列出参数，请省略分隔符。GladTerm要求ACP v1服务器通过标准输入和标准输出进行通信。服务器可以省略模型、用量或任务数据。

| 智能体 | 注册表ID | 可执行文件或软件包 | 参数 |
|---|---|---|---|
| [Amp](https://cdn.agentclientprotocol.com/registry/v1/latest/amp-acp.svg) | `amp-acp` | `amp-acp` | — |
| [Antigravity](https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg) | `antigravity-acp` | `agy` | `acp --process-per-session` |
| [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) | 本地预设 | `dsh` | `--profile acp` |
| [Auggie CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/auggie.svg) | `auggie` | `@augmentcode/auggie`（软件包） | `--acp` |
| [Autohand Code](https://cdn.agentclientprotocol.com/registry/v1/latest/autohand.svg) | `autohand` | `autohand` | `--acp` |
| [Bob](https://cdn.agentclientprotocol.com/registry/v1/latest/bob.svg) | `bob` | `@ibm/bob`（软件包） | `acp` |
| [Claude Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/claude-acp.svg) | `claude-acp` | `claude-agent-acp` | — |
| [Cline](https://cdn.agentclientprotocol.com/registry/v1/latest/cline.svg) | `cline` | `cline`（软件包） | `--acp` |
| [CodeBuddy Code](https://cdn.agentclientprotocol.com/registry/v1/latest/codebuddy-code.svg) | `codebuddy-code` | `@tencent-ai/codebuddy-code`（软件包） | `--acp` |
| [Codex](https://cdn.agentclientprotocol.com/registry/v1/latest/codex-acp.svg) | `codex-acp` | `@agentclientprotocol/codex-acp`（软件包） | — |
| [Cortex Code](https://cdn.agentclientprotocol.com/registry/v1/latest/cortex-code.svg) | `cortex-code` | `cortex` | `acp serve` |
| [Corust Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/corust-agent.svg) | `corust-agent` | `corust-agent-acp` | — |
| [crow-cli](https://cdn.agentclientprotocol.com/registry/v1/latest/crow-cli.svg) | `crow-cli` | `crow-cli` | `acp` |
| [Cursor](https://cdn.agentclientprotocol.com/registry/v1/latest/cursor.svg) | `cursor` | `cursor-agent` | `acp` |
| [DeepAgents](https://cdn.agentclientprotocol.com/registry/v1/latest/deepagents.svg) | `deepagents` | `deepagents-acp`（软件包） | — |
| [Devin](https://cdn.agentclientprotocol.com/registry/v1/latest/devin.svg) | `devin` | `devin` | `acp` |
| [DimCode](https://cdn.agentclientprotocol.com/registry/v1/latest/dimcode.svg) | `dimcode` | `dimcode`（软件包） | `acp` |
| [Dirac](https://cdn.agentclientprotocol.com/registry/v1/latest/dirac.svg) | `dirac` | `dirac-cli`（软件包） | `--acp` |
| [Factory Droid](https://cdn.agentclientprotocol.com/registry/v1/latest/factory-droid.svg) | `factory-droid` | `droid`（软件包） | `exec --output-format acp-daemon` |
| [fast-agent](https://cdn.agentclientprotocol.com/registry/v1/latest/fast-agent.svg) | `fast-agent` | `fast-agent-acp`（软件包） | `-x` |
| [Freehand](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) | 本地预设 | `freehand` | `acp` |
| [Gemini CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/gemini.svg) | `gemini` | `@google/gemini-cli`（软件包） | `--acp` |
| [GitHub Copilot](https://cdn.agentclientprotocol.com/registry/v1/latest/github-copilot-cli.svg) | `github-copilot-cli` | `@github/copilot`（软件包） | `--acp` |
| [GitLab Duo](https://cdn.agentclientprotocol.com/registry/v1/latest/gitlab-duo.svg) | `gitlab-duo` | `duo-linux-x64` | `acp` |
| [GLM Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/glm-acp-agent.svg) | `glm-acp-agent` | `glm-acp-agent`（软件包） | — |
| [goose](https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg) | `goose` | `goose` | `acp` |
| [Grok Build](https://cdn.agentclientprotocol.com/registry/v1/latest/grok-build.svg) | `grok-build` | `@xai-official/grok`（软件包） | `agent stdio` |
| [Harn](https://cdn.agentclientprotocol.com/registry/v1/latest/harn.svg) | `harn` | `harn` | `serve acp` |
| [Junie](https://cdn.agentclientprotocol.com/registry/v1/latest/junie.svg) | `junie` | `junie` | `--acp=true` |
| [Kilo](https://cdn.agentclientprotocol.com/registry/v1/latest/kilo.svg) | `kilo` | `kilo` | `acp` |
| [Kimchi](https://cdn.agentclientprotocol.com/registry/v1/latest/kimchi.svg) | `kimchi` | `kimchi` | `--mode acp` |
| [Kimi CLI（旧版）](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi.svg) | `kimi` | `kimi` | `acp` |
| [Kimi Code](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi-code.svg) | `kimi-code` | `@moonshot-ai/kimi-code`（软件包） | `acp` |
| [Kiro CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/kiro.svg) | `kiro` | `kiro-cli` | `acp` |
| [MiniMax Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minimax-code.svg) | `minimax-code` | `@minimax-ai/code-acp`（软件包） | `acp` |
| [Minion Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minion-code.svg) | `minion-code` | `minion-code`（软件包） | `acp` |
| [Mistral Vibe](https://cdn.agentclientprotocol.com/registry/v1/latest/mistral-vibe.svg) | `mistral-vibe` | `vibe-acp` | — |
| [Muse Code](https://cdn.agentclientprotocol.com/registry/v1/latest/muse-code.svg) | `muse-code` | `muse` | `acp` |
| [Nova](https://cdn.agentclientprotocol.com/registry/v1/latest/nova.svg) | `nova` | `@compass-ai/nova`（软件包） | `acp` |
| [OpenCode](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode.svg) | `opencode` | `opencode` | `acp` |
| [OpenCode（旧版ID）](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode-v2.svg) | `opencode-v2` | `opencode` | `acp` |
| [pi ACP](https://cdn.agentclientprotocol.com/registry/v1/latest/pi-acp.svg) | `pi-acp` | `pi-acp`（软件包） | — |
| [Poolside](https://cdn.agentclientprotocol.com/registry/v1/latest/poolside.svg) | `poolside` | `pool-linux-amd64` | `acp` |
| [Qoder CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/qoder.svg) | `qoder` | `@qoder-ai/qodercli`（软件包） | `--acp` |
| [Qwen Code](https://cdn.agentclientprotocol.com/registry/v1/latest/qwen-code.svg) | `qwen-code` | `@qwen-code/qwen-code`（软件包） | `--acp --experimental-skills` |
| [siGit Code](https://cdn.agentclientprotocol.com/registry/v1/latest/sigit.svg) | `sigit` | `sigit-linux-amd64` | — |
| [Stakpak](https://cdn.agentclientprotocol.com/registry/v1/latest/stakpak.svg) | `stakpak` | `stakpak` | `acp` |
| [VT Code](https://cdn.agentclientprotocol.com/registry/v1/latest/vtcode.svg) | `vtcode` | `vtcode` | `acp` |
