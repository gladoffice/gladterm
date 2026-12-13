# Loom 原生客户端

当前验证 Linux X11 和 Wayland。客户端只连接现有的本地 loomd。同一会话也可由 GTK 客户端打开。所有命令从仓库根执行。

## 构建和运行

需要 rustup、C 编译器、pkg-config、Python 3、可用的 Vulkan 或 OpenGL 设备和字体。Ubuntu 可准备 build-essential、libxkbcommon-dev、libxkbcommon-x11-dev、libwayland-dev、libfontconfig1-dev、libfreetype-dev、mesa-vulkan-drivers、fonts-dejavu-core、fonts-noto-cjk 和 fonts-noto-color-emoji。硬件驱动依显卡选择。

```bash
cargo build --release --locked
RUSTUP_HOME="$PWD/target/toolchain" rustup toolchain install 1.100.1 \
    --profile minimal --component rustfmt,clippy --no-self-update
./native-ui/build.sh
./loom serve
```

临时工具链放在仓库的 target/toolchain。已通过 rustup 安装 1.100.1 的机器可跳过安装。构建脚本优先使用显式 RUSTUP_HOME，然后查找仓库的临时工具链。编译锁定的 GPUI 0.3.0 时，旧版 Rust 1.99 在第一阶段实验中遇到了尚未稳定的 API。

测试机仅有 libxkbcommon-x11.so.0 运行库。优先安装开发包。在同样的 Ubuntu x86_64 环境中也可只为这次构建补上本地链接名，无需改系统目录。脚本识别此链接并设置 LIBRARY_PATH。

```bash
mkdir -p native-ui/target/lib
ln -s /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 native-ui/target/lib/libxkbcommon-x11.so
./native-ui/build.sh
```

另开一个终端执行以下命令。第一条打开新会话，关闭窗口后用后两条查找和重新连接会话。将末尾的 1 替换为实际编号。

```bash
./loom open --ui gpui -- /bin/bash --noprofile --norc -i
./loom list
./loom attach --ui gpui 1
```

在新窗口中键入 `cat tests/guide.txt` 后回车，再按 F6。Reader 支持选中文本、复制 URL 和引用到本地草稿。F5 重载插件。F6 返回终端，Shift+F6 在终端内发送应用的 F6。Ctrl+Shift+C/V 复制和粘贴，应用接管鼠标时按 Shift 拖选。原始网格按窗口大小调整 PTY，Reader 布局变化不会改变 PTY 尺寸。插件失败后按页脚提示恢复键入。

**X11 输入法交接**　当 XMODIFIERS 指定 XIM 服务时，按 F6 或点击切换按钮先提出切换请求。看窗口底部的黄色提示，完成选词或取消候选后，按无修饰的 Esc 完成切换。F6 撤销请求。若有可见预编辑，先选词或按 Esc 结束合成，再发起切换。在草稿里还能用空格选词。离开终端时暂停输入，切换前请先在终端完成选词。

点 Review paste 后也用 Esc 进入复核。网格的 Ctrl+Shift+V 直接进入复核，点击 Paste once 才会发给终端。粘贴后和插件异常后，按页脚提示用 Esc 恢复键入。输入法可能先消耗一次 Esc，看到仍在等待时再按一次。Esc 在正常交互的原屏仍会传给应用。

[真实 Fcitx5/Rime 测试](../research/ime/native.md)覆盖隐藏候选、鼠标点击和延迟回车。依赖输入法有序转发并在合成时消费 Esc。[GPUI 0.3.0 的 X11 接口](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#1534)没有把原始输入目标的身份交给控件。其他输入法、失焦重连和输入法服务崩溃仍需单独验证。

可直接执行 `native-ui/target/release/loom-ui SOCKET ID [--plugin PATH] [--rich] [--observe] [--rules FILE]...`。只允许加载可信的本地 Python 代码。默认插件和 worker.py 按编译时的仓库目录定位。移动目录需要重新构建。插件操作屏幕文本和显式提交的本地草稿，无法知道前台程序是否确实处于安全的文本编辑状态。复核粘贴前请检查实际提示内容。粘贴不会自动发送 Enter。

## 检查

以下命令假设使用上面的仓库内工具链。X11 交互测试另需 Xvfb、xauth、xdotool、xclip、python3-gi、gir1.2-gtk-3.0 和 python3-pil。测试脚本使用独立显示器和临时 HOME。若 Mesa 的 lvp_icd.json 路径不同，调整 [run.sh](tests/run.sh) 的 VK_DRIVER_FILES。

```bash
export RUSTUP_HOME="$PWD/target/toolchain"
export LIBRARY_PATH="$PWD/native-ui/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
rustup run 1.100.1 cargo test --release --locked -j4 --manifest-path native-ui/Cargo.toml
rustup run 1.100.1 cargo clippy --release --locked -j4 --manifest-path native-ui/Cargo.toml --all-targets --no-deps -- -D warnings
native-ui/tests/run.sh native-ui/tests/grid.py
native-ui/tests/run.sh native-ui/tests/editor.py
native-ui/tests/run.sh native-ui/tests/flow.py
./native-ui/build.sh --example shape_cache
native-ui/tests/run.sh -c 'import os; os.execl("native-ui/target/release/examples/shape_cache","shape_cache")'
```

[网格测试](tests/grid.py) 通过真实 PTY 程序对照屏幕像素、系统剪贴板和程序收到的字节。测试仅暂停自行创建的 daemon，验证粘贴待确认和被拒绝时紧随的按键不会进入 PTY。[缓存实验](examples/shape_cache.rs) 在四次窗口绘制中对比 2000 个不同双宽汉字的布局对象身份，弱引用不会延长布局寿命。计时含字符串生成、塑形请求和身份比较，不包含绘制、合成与呈现。

[Reader 对照实验](../research/layout/native.md) 比较按需排版和全量容器，并给出长文档拖选、滚动与窗口变更验证方法。[完整交互测试](tests/flow.py) 另有可选的真实 Claude Code 主题选择场景，需要将 LOOM_CLAUDE 指向本地可执行文件。

### 为什么只缓存网格行数据

服务端没有改动的行在客户端复用同一份 `Arc<Vec<Run>>`。颜色在解码新增行时转换一次。每个 run 按服务给出的起始列和宽度单独定位、裁剪。连续单宽 ASCII 共用一个塑形请求，宽字和组合字符单独处理。选区和光标独立绘制。GPUI 的 [LineLayoutCache](https://docs.rs/crate/gpui/0.3.0/source/src/text_system/line_layout.rs#874) 按文本、字体、字号、固定步进等查找当前帧和上一帧的布局，字体库发生变化时失效。

Xvfb 单核 16 的一次实验使用同一份 release 依赖，rustc 1.100.1、优化级别 2、16 个代码生成单元。每帧都有前景色变化。

| 帧 | 额外改动 | 复用上一帧布局 | 生成输入、塑形与比较合计 |
|---|---|---:|---:|
| 0 | 冷启动 | 0 / 2000 | 98.146 ms |
| 1 | 更换首行 50 个字 | 1950 / 2000 | 7.192 ms |
| 2 | 字号 15 改 16 | 0 / 2000 | 117.758 ms |
| 3 | 无 | 2000 / 2000 | 8.342 ms |

这组数据直接验证了复用行为。邻核同时有编译任务，耗时只供观察，不能外推交互延迟。该构建的 `ShapedLine` 本体为 2984 字节。极端情况下 100 × 40 网格每个单元拥有独立样式，如果额外保留 4000 个完整对象，仅本体约占 11.38 MiB。因此现阶段依赖 GPUI 自带的布局缓存。若后续性能分析发现每帧的查找、文本分配或绘制命令构造成为主要开销，再对照更轻量的行级缓存。
