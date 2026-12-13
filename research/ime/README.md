# 中文输入的提交边界

**实测结论**　用户还没选词时切换界面，输入法可能主动提交拼音。原网格若把每次 GTK 的 `commit` 都转给 PTY，会把尚未确认的文字发给前台应用。此问题已在 [Grid](../../ui/grid.py) 复现并修复。用另一种 UI 框架时也应把焦点交接纳入验收。

![Fcitx5 的候选窗和 Grid 内的拼音，下方是局部编辑器](rime.png)

截图截自测试窗口。光标左侧的「你好」来自真实 PTY 回显，白底的 `ni hao` 和候选窗属于第二次合成。下方是独立的 GTK 原生编辑器。截图对应的控件测试调用实际 Grid、发布构建的 gladtermd 和系统 cat，使用同步的测试客户端，未覆盖主窗口快捷键、插件或 UI 线程排队。

## 复现

Ubuntu 26.04 上在仓库根目录执行。除主原型的 PyGObject、GTK3 和 Cairo 外，需要 `xvfb`、`xauth`、`xdotool`、`dbus-daemon`、`fcitx5`、`fcitx5-frontend-gtk3`、`fcitx5-rime`、`rime-data-luna-pinyin` 和中文字体。无需改登录会话的输入法。

```sh
cargo build --release --locked
research/ime/isolated.sh /usr/bin/python3 -m research.ime.check --screenshot /tmp/rime.png
research/ime/isolated.sh /usr/bin/python3 -m research.ime.window
```

[isolated.sh](isolated.sh) 用临时 HOME、私有 Xauthority 和隔离的 D-Bus 启动 Xvfb 与 Fcitx5。选词来自全新朙月拼音词库，无用户历史。首轮实验中，切到 Rime 一秒后，`fcitx5-remote -n` 已显示 `rime`，但键入的 `nihao` 原样出现在 PTY。此时词库仍在生成。脚本现等候此版本创建用户配置再打字。启动慢的机器若超时，请先检查词库和 Fcitx 日志。

[check.py](check.py) 通过 XTest 发送拉丁字母和控制键，不注入汉字，不伪造 `commit`。子程序先设 `stty raw -echo`，再 `exec /bin/cat`，避免行规程本身造成重复回显。实测组合为 Fcitx 5.1.19、GTK3 输入模块 5.1.6、fcitx5-rime 5.1.13、librime 1.16.1。

| 用户操作 | 观察到的结果 |
| --- | --- |
| 聚焦 Grid 并键入 nihao | 预编辑显示 `ni hao`，未发字节 |
| 按空格 | 收到六字节 `e4bda0e5a5bd`，回显「你好」，`raw> ` 后的光标列从 5 到 9（零基） |
| 键入 ni 后按 Esc | 取消预编辑，无转发的 Esc |
| 键入 nihao 后切到 TextView | 修复前 PTY 收到 `b'ni hao'`，修复后无字节 |
| 在 TextView 键入 nihao 后按空格 | 预编辑时缓冲区为空，选词后本地草稿为「你好」，未发字节 |
| 继续键入 nihao 后切回 Grid | 默认 TextView 本地草稿变为 `你好ni hao`，PTY 未变 |

## 主窗口与两步粘贴

[window.py](window.py) 在同一套隔离环境下运行 [Window](../../ui/app.py)、Reader 插件与后台。这里改用小型的字节观察程序作为前台进程。它在真实 PTY 开启 bracketed paste 模式，以十六进制显示实际收到的每一个字节。这让测试能区分按键、原始拼音、选词结果、粘贴控制序列和回车，也能观察时序错误。

1. Grid 合成中按 Ctrl+Shift+V。修复前，预编辑仍在，前台却先收到剪贴板的 `example paste`。修复后，预编辑保持，窗口提示先选词或按 Esc，前台没有收到字节。接着按 F6 切换到 Reader，同样无字节到达前台。点本地编辑区并选词得到「你好」。
2. 继续输入 nihao，尚未选词时点 Review paste 或 Transform，主窗口均提示先完成输入或按 Esc。编辑器仍保有焦点，草稿不变，PTY 无输入。
3. F6 来回切换后，GTK 已把草稿改为 `你好ni hao`。前台仍无输入。进入粘贴复核，滚动区显示含拼音的短草稿，焦点在 Cancel，按 Enter 回到原始网格，前台仍无输入。
4. 再次进入 Reader，复核草稿，点 Paste once。前台只收到 `\x1b[200~你好ni hao\x1b[201~`，无回车。两步复核给人纠错机会，无法推断哪段拼音应删除。

偶发一次切换 Reader 350 毫秒后编辑区尚不可见，测试改为等候实际控件映射后单独运行通过。未做重复计时或推断延时分布。

## 机制与限制

[GTK 的按键过滤契约](https://docs.gtk.org/gtk3/method.IMContext.filter_keypress.html)要求被输入法消费的事件停止下传。[GTK commit](https://docs.gtk.org/gtk3/signal.IMContext.commit.html) 是文本信号，[TextView 的 preedit-changed](https://docs.gtk.org/gtk3/signal.TextView.preedit-changed.html) 可观察合成过程。Fcitx GTK 模块在 [focus_out](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L890-L924) 和 [reset](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L1187-L1201) 中均调用提交预编辑的函数。Grid 因此先撤销编辑权，再调用 reset 与 focus_out，宁可放弃未选词的合成。TextView 则可能把未选定的拼音留在草稿里，发送动作需要让用户看见最终草稿并明确确认。

**下一阶段的验收建议**　将窗口失焦、切换会话、插件崩溃、按 Enter 选词、关闭候选窗后的首个快捷键和未完成时进程切换纳入测试。当前实验没有验证失焦后立即复焦时异步输入法事件的归属，也未验证 Wayland、IBus、日/韩输入法、macOS 或 Windows。测试所用的原生 IME 能力不能直接推导其他前端也能正确处理这些事件。
