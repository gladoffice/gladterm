# GladTerm MCP服务器

使用MCP客户端可以查看本机的GladTerm窗口。你还能允许受信任的客户端在**一个**窗口中切换已有窗格的焦点和重新排列窗格。在桌面主机上，以运行GladTerm的用户身份启动服务器。服务器通过标准输入和标准输出进行通信，不会打开网络端口。

布局操作要求窗口中只有本地会话。如果窗口中混有SSH连接，要明确使用本地窗格ID。

## 连接客户端

如果客户端使用`mcpServers`，请在其配置中添加以下条目。如果客户端无法从其PATH中找到`gladterm`，请将它替换为可执行文件的绝对路径。

```json
{
  "mcpServers": {
    "gladterm": { "command": "gladterm", "args": ["mcp"] }
  }
}
```

让客户端列出窗口，并显示每个窗口的活动窗格。默认配置提供一个只读工具。若要直接从源码目录查看结果，先打开一个GladTerm窗口，再在另一个终端中运行以下命令。

```sh
./gladterm mcp <<'MCP'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"gladterm_list_windows","arguments":{}}}
MCP
```

读取编号为3的回复中的`result.structuredContent.windows`。每个`window`都是本地工作区的数字ID。同一进程中的两个工作区具有不同的ID。`panes`中的各项报告窗口内的`pane` ID、当前从1开始计数的`tab`位置（如果不在标签页内则为`null`）、`active`、`watching`、`rows`和`cols`。对于仅显示`content`的客户端，也可以以文本形式得到相同的JSON。请将窗口和窗格ID视为临时值。重新排列标签页后请刷新列表。

## 授予布局操作权限

用当前窗口ID替换`12345`，然后通过客户端重启MCP服务器。

| 服务器参数 | 权限范围 |
| --- | --- |
| `["mcp"]` | 读取所有本地窗口的元数据 |
| `["mcp","--window","12345"]` | 仅读取此窗口的元数据 |
| `["mcp","--window","12345","--layout"]` | 仅读取此窗口的元数据并调整其布局 |

客户端无法通过工具调用更改权限范围。重新打开窗口后请查询当前ID。进程退出后，同一编号可能被重用。**焦点更改会影响下一次按键发送到哪里**。如果有人会在同一窗口中输入，请启用客户端侧的确认机制。布局更改可能会改变运行中的TUI的尺寸。

| 工具 | 示例参数 | 效果 |
| --- | --- | --- |
| `gladterm_list_windows` | `{}` | 返回上述元数据 |
| `gladterm_activate_pane` | `{"pane":3}` | 将焦点移至指定的窗格 |
| `gladterm_activate_tab` | `{"tab":2}` | 选择第二个标签页 |
| `gladterm_layout` | `{"action":"pane.balance"}` | 恢复活动标签页内各分屏的均匀尺寸 |

不带`--layout`时，只有第一个工具可用。布局工具从以下列表中接收一项操作。

| 用途 | 操作 |
| --- | --- |
| 切换标签页 | `tab.next`、`tab.previous`、`tab.last` |
| 重新排列标签页 | `tab.move_left`、`tab.move_right` |
| 切换窗格焦点 | `pane.next`、`pane.left`、`pane.right`、`pane.up`、`pane.down` |
| 调整窗格尺寸 | `pane.widen`、`pane.narrow`、`pane.taller`、`pane.shorter`、`pane.zoom`、`pane.balance` |
| 重新排列窗格 | `pane.rotate`、`pane.to_tab`（将现有窗格移到独立标签页） |

任何工具均不暴露标题、终端文本、服务实例ID、会话ID或剪贴板内容，也不能启动PTY、运行Shell命令、发送输入或批准请求。这些限制针对本MCP服务器。能在Shell中运行命令的智能体可以改用[命令行](cli.md)，其中适用[智能体权限](cli.md#permissions-of-agents)。这些权限规则也适用于启动本服务器的智能体。

## 协议和故障排查

- [stdio传输](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)每行接受一条UTF-8编码的JSON-RPC 2.0消息，最多1MiB（包含换行符）。对于过长的行，会一直丢弃内容至下一个换行符。关闭stdin即可停止服务器。调用按顺序执行。通知没有回复，也不能触发操作。取消无法撤销已发送至窗口的操作。
- [逐请求处理的客户端](https://modelcontextprotocol.io/specification/2026-07-28/basic/index)可以使用[server/discover](https://modelcontextprotocol.io/specification/2026-07-28/server/discover)、`ping`、`tools/list`和`tools/call`。在每次请求的`params._meta`内加入`"io.modelcontextprotocol/protocolVersion":"2026-07-28"`和`"io.modelcontextprotocol/clientCapabilities":{}`。不受支持的版本会返回`-32022`。
- [使用握手的客户端](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)可用`initialize`协商`2025-11-25`、`2025-06-18`或`2025-03-26`版本，再如示例所示发送`notifications/initialized`。
- 如果遇到未知工具（`-32602`），请检查`tools/list`和启动标志。如果返回`result.isError: true`，请按照工具模式定义检查参数，并重新检查窗口。有些操作需要多个窗格或标签页。避免盲目重试失败的调用，尤其是切换状态或轮换操作。
