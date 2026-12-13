# 从原版 TUI 到结构化界面

**建议**　把「重排当前屏幕」「协作编辑当前草稿」「控制一个独立的结构化会话」分成三种能力。第一种在终端内就能试，第二种要应用自己配合，第三种要选择官方支持的接入方式。一个用户要求能实时切回原始进程的窗口，只承诺前两种。应用侧插件有额外信任成本，应由用户显式选择。

## 复现及边界

在仓库根执行，Python 只用标准库。需要 Linux、GNU Bash、tmux。原版 CLI 来自 PATH，需能在只有系统路径的环境独立运行。第一个脚本会明确跳过缺少的 CLI，第二个需要 Claude Code。两者各自使用临时 HOME、工作目录、tmux socket 或子进程，正常退出清理临时数据。官方 [CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC](https://code.claude.com/docs/en/env-vars) 仅用于减少实验噪声，未断网，不能声称没有任何网络行为。未登录、未调用推理、未操作授权，未修改程序，未拷贝用户配置。

```sh
python3 -B research/harness/probe.py
python3 -B research/harness/mod_probe.py
```

可选的严格类型检查使用官方版本声明，临时安装编译器和下载声明到仓库外。

```sh
d=$(mktemp -d)
curl -fLsS https://raw.githubusercontent.com/anthropics/claude-code/v2.1.346/mods/types/claude-code.d.ts -o "$d/claude-code.d.ts"
npm install --prefix "$d" --ignore-scripts --no-audit --no-fund typescript@5.9.3
"$d/node_modules/.bin/tsc" --strict --noEmit --target es2022 --lib es2022 "$d/claude-code.d.ts" research/harness/draft-meter/hooks/register.ts
rm -r "${d:?}"
```

## 实测

Ubuntu 26.04、Python 3.12.13、Bash 5.3.9、tmux 3.6、Claude Code 2.1.346、Codex 0.177.4。PTY 样本由独立 tmux server 的 pipe-pane 采集，capture-pane 读取同一时刻可见文本，另取光标和备用屏幕标记。字节数仅描述这次采样，可能受主题、TERM、调度、终端应答及版本影响。未把 tmux 当成目标引擎。未录制用户会话。

| 操作 | 观测 | 推论 |
| --- | --- | --- |
| 启动 Claude 100×40 | 2790 B，92 次 CSI nG 水平定位，原字节中没有连续的欢迎标题，网格有标题、主题菜单、两行 JS diff | 在任意 read 块上匹配字符串，甚至先简单去 ANSI 再匹配，都会漏报。该 diff 是程序自带主题样例，无真实文件修改 |
| 按 ↓ | 124 B 新输出，文本只改第 23、24 行。箭头移到 Dark mode，勾号仍在 Auto | 高亮与已选是两个状态。差量更新不等于一个新消息 |
| 缩到 45×18 再恢复 | 缩小新增 1287 B，标题出屏，选项缩为三项加四项省略提示，恢复尺寸后标题和焦点恢复 | 锚点随视口变。不能从文本缺失推定对话关闭，不能给隐藏项推算按键 |
| Claude 主题页与 Codex 登录页 | 两者均打开 bracketed paste，前者主屏、后者备用屏 | 粘贴协议与是否处在编辑器无逻辑等价。禁用备用屏增强也不能排除主屏对话框 |
| GNU Readline 两次输入 | 36×5、横向滚动。输入 A 或 B 后接 100 个 x 和 END。可见网格完全相等，光标均 (24,0)，回车后 read 取得的首字节分别为 A、B | 相同屏幕与光标对应多个真实草稿。重连客户端无法由当前网格反解草稿。此反例不声称两个历史字节流相同 |
| Claude --init-only 配合临时设置 | 标准输出 0 B，真实命令 hook 收到 Setup init 与 SessionStart startup | 官方语义事件能提供终端输出之外的事实 |
| Claude --init-only 配合本地 TypeScript mod | plugin validate 通过，tsc 5.9.3 严格检查通过。classic.SessionStart 内调用 $.prompt.read()，引擎明确记录未绑定 prompt，读回长度与光标均 0 | 初次试 session.start 只观察到模块加载，未见回调。改用 classic.SessionStart 才有实际读数。空草稿与无输入框可能给出相同值 |
| Codex app-server --listen stdio:// | initialize、initialized、thread/list 成功，空 HOME 返回空列表。运行中另有通知，不能假定下一行就是请求的回答 | 测到本地结构化通路。临时 HOME 位于 /tmp 触发辅助程序路径警告，没测工具执行、认证或实际会话 |

本地 [draft-meter](draft-meter/hooks/register.ts) 只读草稿并显示 UTF-16 长度和插入点，不复制文本到外部。官方本地校验通过与目录上架审查是两件事。本实验不发布插件，未声明发行许可证或市场图标。未验证交互编辑钩子。若在目标机器验证，先审阅代码，再在用户信任目录用 `claude --plugin-dir /绝对路径/research/harness/draft-meter`，由用户完成正常登录。在空草稿打字、粘贴、历史召回、删除和输入法合成后观察状态。对 `A中😀` 末尾预期 UTF-16 长度 4，而 Unicode 标量数 3、UTF-8 字节数 8。取消草稿，不提交，关闭插件后复核原始手感。不同 CLI 版本或组织策略可能阻止 mod 运行。

## 路线及失败边界

1. **只读 PTY 投影。** 插件根据已经解析的屏幕生成当前可见的卡片，宿主保存回原始行的操作。不要将投影变成可批准的请求。登录、目录信任、权限选择都由用户在原始窗口处理，历史与重连时不能自动执行动作。贝叶斯式提高识别准确率也无法消除工具输出仿冒界面的风险。任何延迟的复制、重排操作应在其对应行已被覆盖时失效。版本变化已有直接例子，[Claude Code CHANGELOG](https://github.com/anthropics/claude-code/blob/v2.1.346/CHANGELOG.md) 的 2.1.341 更改确认键大小写，2.1.282 修复粘贴模式中途重置导致按行提交。[重复渲染报告](https://github.com/anthropics/claude-code/issues/51418) 只作为回归测试线索，未在当前版本复现。
2. **通用输入增强。** 多行编辑、引用、模板、剪贴板可完全在本地做。交付草稿应在用户检查原屏后独立触发，严禁自动追加回车、串联批准、按屏幕重试。没有应用协作时，最保守是只复制。粘贴前检查控制字符、换行和当前协议，仍不能排除焦点与程序状态在写入前突变。按键时序也可能带语义，[Codex ChatComposer 0.177.4](https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/tui/src/bottom_pane/chat_composer.rs) 中的 non_ascii_burst_buffers_enter_and_flushes_multiline、slash_context_enter_ignores_paste_burst_enter_suppression、handle_paste_large_uses_placeholder_and_replaces_on_submit 三条源码测试分别展示多字节突发、命令上下文与折叠粘贴。这里读了源码，未重跑上游测试。
3. **首选的 Claude 专用路线。** 官方 [Mods](https://code.claude.com/docs/en/plugins/mods/overview) 是同一 TUI 内的受信任扩展点。按 [2.1.346 类型定义](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L4183-L4241)，读取、插入、覆盖、装饰与提交各自独立。[prompt.edit 与 prompt.change](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L6198-L6220) 分别覆盖编辑和历史等其他变化，前者经中间件，后者可批处理。光标只移动时不能假设收到文本事件。正式产品应以原输入框为唯一权威，在 GUI 编辑独立草稿，只由显式用户操作发起一次插入。不要一边读一边适配覆盖整个草稿，读与写之间没有原子保证。[fill 返回值](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L13620-L13644) 允许未绑定、对话框、未应答及其他插件拒绝，未应答可能已经写入。都保留本地内容并请用户查看原屏，无自动降级写 PTY。按 [类型定义](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L14600-L14618) 权限交互本身由引擎绘制，保留其完整上下文。该方案最值得下一轮验证，但未测真实输入插入、权限或外部进程桥。[官方管理文档](https://code.claude.com/docs/en/plugins/mods/admin) 明确了管理策略和信任边界。mod 有本机用户权限，不能把任意终端插件装入 harness。只允许用户审阅过的最小桥，普通插件默认拿不到草稿或工具参数。
4. **较小的语义补充。** 若允许 [settings hooks](https://code.claude.com/docs/en/hooks#messagedisplay)，2.1.152 引入的 MessageDisplay 可以传出助手文本，交互时按完整行分批，最终批可能为空。按 final 判结束，message_id 不能当作 transcript 的 ID。不要把它当 token 流或工具流。回调阻塞显示，失败保留原文。只提取必要字段，原文照常交给 TUI，先测附加延迟再决定。工具生命周期用 PreToolUse、PostToolUse、PostToolUseFailure 补充。[PermissionRequest](https://code.claude.com/docs/en/hooks#permissionrequest) 不适用于所有提示且建议项不等于真实可选项。没有事件不能推断可以发送。此处除启动回调外均依据文档，未实测。
5. **独立结构化会话。** [Claude CLI](https://code.claude.com/docs/en/cli-reference) 的流式 JSON 走 print 模式。[Codex 官方架构](https://developers.openai.com/blog/codex-as-a-platform) 提供 app-server。两者不能被当成附着任意现有 PTY、恢复其当前应用内存的接口。[T3 Code v0.1.16 ClaudeAdapterV2](https://github.com/pingdotgg/t3code/blob/v0.1.16/apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts#L2108-L2138) 走 Agent SDK query，[CodexAdapterV2](https://github.com/pingdotgg/t3code/blob/v0.1.16/apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts#L102-L104) 走 app-server。两者在各自 approvals 能力中都标记回调仅实时可用，但支持的审批类型、子代理来源不同。两个适配文件各约 1.8 万和 1.1 万行，包含恢复、权限、事件等多类责任，不能用截图相似性估算维护成本。只分析了 [MIT 的 T3 Code](https://github.com/pingdotgg/t3code/blob/v0.1.16/LICENSE) 和 [Apache 2.0 的 Codex](https://github.com/openai/codex/blob/rust-v0.177.4/LICENSE) 相关源码，未复制代码。

**发行前约束**　[Anthropic 官方合规说明](https://code.claude.com/docs/en/legal-and-compliance) 区分终端中用户自己登录未经修改的 CLI，与第三方代管凭据、代理计费、在产品内提供登录等场景。PoC 只使用用户自行安装的可执行文件。产品如预装、托管、接入 SDK 或代用户运行，应按届时适用协议逐项复核，不能把本机 CLI 的订阅能力平移到另一个客户端。没有验证商业授权，也没有借用登录态。
