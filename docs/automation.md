# GladTerm 自动化

## 现在能做什么

要一键准备一组开发会话，现在可以把下面的命令放进 Shell 脚本。先打开一个本机窗口，再按 Ctrl+Shift+M 查看 Web，点会话行接到同一窗口。下例创建两个独立的后台 PTY，不会自动排列窗口。

```bash
gladterm open --workspace Web --cd "$PWD" --detach
gladterm open --workspace Web --cd "$PWD" --detach -- top
gladterm list --details
gladterm list --json
```

使用仓库构建时将命令换为 `./gladterm`。指定 `--socket` 后须先启动对应的服务。[工作区用法与状态边界](../native-ui/README.md#工作区和通知)。

| 入口 | 当前触发时机 | 能力和限制 |
|---|---|---|
| [startup.lua 或 Rust 启动程序](startup.md) | 每个新 PTY 启动前，在服务端执行一次 | 处理 argv、环境和目录。重连不执行，脚本没有窗口对象 |
| [Reader](worker.md) | 进入、更新、重新加载阅读视图和操作草稿时 | Lua 5.4、独立 Rust 程序、内置 Rust 和 JSON 规则。能生成卡片、富文本和操作，权限取决于入口 |
| [Chat](chat-adapters.md) | 启动适配器、处理事件、发送前、显示前 | 启动和解析支持 Lua，内置 Chat 可装输入输出钩子。特定原屏的安全直发仍由 Rust 判断 |
| [停靠视图](worker.md#添加自己的停靠视图) | 打开和点击 | Lua 构造内容。没有直接操作窗口或控制其他 PTY 的接口 |
| CLI | 用户或脚本调用 | 创建、列举、接入、关闭会话，管理插件。普通 `open` 打开一个客户端窗口，`--detach` 只建会话 |

### WezTerm 的参照范围

在 WezTerm 的 Shell 中运行 `wezterm cli spawn --cwd /tmp -- top` 可在当前窗口新开标签。Shell 运行的是 [CLI 程序](https://wezterm.org/cli/cli/spawn.html)。在 [gui-startup](https://wezterm.org/config/lua/gui-events/gui-startup.html) 等事件的 Lua 回调中，还可用 [mux](https://wezterm.org/config/lua/wezterm.mux/index.html)、[window:spawn_tab](https://wezterm.org/config/lua/mux-window/spawn_tab.html) 和 [pane:split](https://wezterm.org/config/lua/pane/index.html) 编排窗口布局。

按官方索引列项计数，[按键动作](https://wezterm.org/config/lua/keyassignment/index.html) 84 项，[CLI 子命令](https://wezterm.org/cli/cli/index.html) 17 项，[窗口事件](https://wezterm.org/config/lua/window-events/index.html) 12 项。多个入口操控同一功能，部分条目有版本要求。仅比较条目数无法反映兼容性或工作流覆盖率。

## 开发顺序建议

以下名称均为设计草案。当前没有通用控制 SDK、可调用的 MCP 服务或自动布置标签的 Lua 接口。

### 1. 先贯通一个窗口操作

目标是在 GladTerm 里的 Bash 运行 `gladterm tab new --cwd "$PWD" -- top`，当前窗口立即多出一个跑 top 的标签，并返回新会话和窗格标识。再做列举、激活、重命名、分屏和调整大小。

- 后台沿用 [Request](../src/main.rs) 管理 PTY、前台程序和访问权。窗口侧复用 [Tabs 的 Action](../native-ui/src/tabs.rs) 和 [Client 的输入交接](../native-ui/src/main.rs)。Rust 定义带类型的操作和结果，界面、CLI 和脚本调用同一个处理函数。按键只负责触发动作。
- 会话用服务实例和会话 ID 定位，窗口、标签、分屏由 GUI 分配标识。新 PTY 可以携带自己的会话标识。重连时由本机客户端重新登记当前窗口归属，环境变量只作定位提示。外部调用者可显式选窗口，多个目标都匹配时返回候选项。
- 进程可以在没有 GUI 的主机上运行。无窗口时保留独立建会话的入口。请求操作指定窗口却找不到目标时明确报错，避免把命令送到最近使用的窗口。远端应用不能仅凭 SSH 会话修改本机布局。
- 验收覆盖两个窗口、一个只读客户端、后台重启后复用编号、输入法合成、请求期间关窗、参数含空格和中文。命令以参数数组传递。需要启动 top 时直接创建进程，避免给现有 Shell 键入命令。

### 2. 把同一组动作开放给 Lua 和 Rust

提供每次新开 GUI 窗口只运行一次的本地 Lua 入口，和服务端逐 PTY 启动脚本分开。支持快捷键、自定义命令、工作区布局和会话状态变化回调。恢复窗口时区分创建、恢复与连接，避免重复执行项目启动任务。未开启脚本时不创建常驻解释器。

Rust 用户可以先从独立程序调用 CLI 并读取 JSON。等操作稳定后提取小型 Rust 客户端库，共用请求类型。避免向第三方插件暴露 GPUI 对象或依赖不稳定的 Rust 动态库 ABI。高频解析、绘制和焦点交接留在 Rust。参考[已有插件实测及局限](worker.md#内置-rustlua独立-rust-与-python-同负载测量)。

### 3. 给 AI 和 MCP 分权限

从本地 stdio 开始，依据 [MCP tools](https://modelcontextprotocol.io/specification/latest/server/tools) 暴露经用户允许的一组操作。先给指定工作区的会话摘要和焦点切换，随后逐项加入新建、读取选区、写草稿。工具可发现性由目标及其能力决定。窗口断开、只读、未授权或没有对应适配器时，返回可操作的原因。

区分读取元数据、读取正文、操作布局、启动程序、发送输入和结束会话。启动任意命令也属于执行权限。模型默认看不到整个屏幕或剪贴板。提交前显示主机、目标、内容并重新核对控制权与前台状态。授权提示交给原程序或用户确认。终端输出、日志及模型回复中的命令都属于数据，不能凭其内容授权。第三方本地程序的系统权限仍需单独隔离。

## 普通终端还值得优先补什么

1. **日常输入和查找**　快捷键重映射、键盘选择与复制模式、正则及忽略大小写搜索。现在的 [Find](../native-ui/src/tabs/find.rs) 是区分大小写的文本查找。默认引擎保留 1,000 行，搜索快照有 [4 MiB 限制](../src/screen.rs)。
2. **Shell 集成**　按提示跳转、上一条命令输出、命令完成提醒和可信的当前目录同步。可探索 OSC 7、OSC 133 与显式 Shell 脚本，处理 SSH 嵌套和旧提示重绘。来自终端的路径不能直接触发本机文件访问。
3. **兼容性**　网格里识别和安全打开 URL、更完整的键盘与图片协议、历史容量配置。OSC 52 当前禁用，若要支持需单独设计远端剪贴板授权。继续验证中文输入法、字素簇、不同 DPI 和高频输出。
