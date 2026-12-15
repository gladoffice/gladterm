# 原生客户端的 GPU、合成时序与后台行为

这个实验回答三个问题。物理 GPU 能否真正加速 GPUI，画面离 PTY 写入有多远，切换工作区是否会让不可见的客户端停止解析和渲染。实验代码留在研究目录，不进入终端运行时。

**建议继续验证 GPUI，优先把多个会话放在同一客户端。** 四个 Shell 都存活时，从一个增至四个独立 GUI，进程 PSS 合计增加约 135 MiB。切到其他工作区能省下绘制，但显存仍然驻留，插件是否跟着休眠取决于可见性通知。在 Intel Iris Xe 上，120 Hz 输出时，有键盘焦点的 Reader 观察到的画面变化间隔中位 16.90 ms，p95 为 39.49 ms。首次看见新帧的时延中位为 28.05 ms。仍需验证实体面板、稳定帧率和实际输入延迟。

## 在私有桌面复现

适用于 Linux、Intel i915、Mesa 和可读写的 render node。以下命令从仓库根执行。需要仓库构建说明中的 gladtermd、gladterm-ui 发布版，系统 Python 3 和 NumPy，编译器、pkg-config、Wayland 客户端开发包、wayland-scanner、curl、Sway、Xwayland 和 Mesa 的 intel/lvp Vulkan ICD。GTK 对照另需 GTK3 与 PyGObject。截图加装 grim。只跑第二种合成器时还需 wlr-randr 和 wtype。

```sh
research/display/build.sh
taskset -c 0,2,4,6 research/display/run.py wayland intel
taskset -c 0,2,4,6 research/display/run.py wayland intel --focus
taskset -c 0,2,4,6 research/display/run.py wayland lvp
taskset -c 0,2,4,6 research/display/run.py x11 intel
taskset -c 0,2,4,6 research/display/run.py wayland gtk
taskset -c 0,2,4,6 research/display/run.py wayland intel --windows
taskset -c 0,2,4,6 research/display/run.py wayland intel --interact --screenshot /tmp/gladterm-reader.png
```

[build.sh](build.sh) 取固定版本的公开 wlr 协议 XML，在 target/display 内生成 C 绑定和采集程序。无需改动 GUI。设备路径默认 /dev/dri/by-path/pci-0000:00:02.0-render，可用 `--render /dev/dri/renderD129` 指定合成器的 Intel 节点。运行时重新创建 HOME、XDG_RUNTIME_DIR 和环境变量，没有继承用户的显示、输入设备或会话总线。Sway 仅启用 headless 后端，使用真实 Intel GLES 渲染器。X11 实验走新建的 Xwayland。C 辅助程序只接收父进程已经连接到私有 Wayland 的文件描述符。每次退出销毁临时目录。脚本将结果逐行打印到标准输出。可用 `--mode reader --screenshot /tmp/gladterm-reader.png` 只跑增强文档并保存校准完成后的窗口。

这台 Ubuntu 26.04 主机没有预装 Sway。可选的无安装复现方式如下，已存在系统运行库时可以省略对应包。只把路径传给实验进程。

```sh
d=$(mktemp -d)
(
    cd "$d"
    apt-get download sway swaybg libwlroots-0.19 libliftoff0 libseat1 libxcb-errors0 grim wlr-randr
    for package in *.deb; do dpkg-deb -x "$package" .; done
)
GLADTERM_WLR="$d/usr" taskset -c 0,2,4,6 research/display/run.py wayland intel
```

第二种合成器用于验证协议差异。这里用包含 [自选 socket](https://github.com/labwc/labwc/pull/3788) 和 [切换工作区时发送 suspended](https://github.com/labwc/labwc/pull/3787) 的 [labwc 上游源码](https://github.com/labwc/labwc/blob/master/src/workspaces.c)，配合 wlroots 0.20.2。已发布的 0.20.3 在本机检查没有工作区挂起调用，不能直接代替本实验版本。使用常规 Meson 开发依赖和 wlroots-0.20 头文件，在 labwc 仓库内执行以下命令，之后将二进制绝对路径传给 run.py。

```sh
meson setup --wrap-mode=nofallback -Dman-pages=disabled -Dxwayland=disabled \
  -Dsvg=disabled -Dicon=disabled -Dlabnag=disabled -Dnls=disabled \
  -Dsystemd-session=disabled build
ninja -C build -j 1 labwc
```

```sh
taskset -c 0,2,4,6 research/display/run.py wayland intel --mode reader \
  --labwc /absolute/path/to/labwc/build/labwc
```

本机 labwc、开发包和运行库均在临时目录准备，未安装系统包。若自行解包，GLADTERM_WLR 所指前缀的 lib/x86_64-linux-gnu 需包含动态链接器需要的 wlroots 库。

## 测量边界

- [run.py](run.py) 对每个模式启用新的后台服务、PTY 和客户端。工作负载复用 [bench/gui.py](../../bench/gui.py) 的真实进程，按 20 或 120 Hz 定时向 PTY 输出 4 秒。内容包含两个 URL、中文、多色进度条、同步更新控制序列和 9 位帧号。它是可重复的合成工作负载，不能代替实际 agent 的突发重绘。网格与 Reader 分别衡量普通路径和启用 lens 的自由布局路径。
- [capture.c](capture.c) 通过 [wlr screencopy 的 ready 事件](https://wayland.app/protocols/wlr-screencopy-unstable-v1) 取合成器的呈现时间。每一帧都检查时间戳在发起及收到采集的 CLOCK_MONOTONIC 时间范围内。先逐位变换，找出各位高对比像素，再验证 511、85、0。正式采样只传这些像素包围盒的绿色通道。若序号倒退、时间逆序、校准失败、最后一帧未出现则停止。
- first_seen_ms 是某帧首次采到的时刻减去该序号调用 os.write 前的时刻。held_ms 也计入采到重复画面的情况。changed_ms 是采到的不同帧之间的间隔，gap_ms 是采样间隔。两项分位数均为最近秩 p50 和 p95。visible 只数窗口内采到的不同编号，不推算所有提交的帧数。采集有扰动，会漏掉中间帧。另有一组相同 120 Hz 输出且期间不读像素的可见负载，独立记录 CPU 和 GPU 时间。虚拟输出不能测量实体屏幕扫描、液晶响应、键盘中断至光子的延迟。
- CPU 相对单个逻辑核，按 /proc/PID/stat 的进程时间差除以墙钟时间，100 ticks/s，4 秒内一个 tick 约 0.25%。PSS 来自 smaps_rollup。按 [Linux DRM 客户端统计定义](https://docs.kernel.org/gpu/drm-usage-stats.html)，按 PCI 地址和 drm-client-id 合并重复文件描述符，记录 GUI 的 i915 drm-engine-render 时间差及 drm-resident-system0、drm-shared-system0。后两项分别是系统内存驻留和共享分配，可能含导入缓冲和共享页，绝不能与 PSS 直接相加。Iris Xe 使用统一内存，本实验不能推出独立显卡的专有显存。没有 i915 客户端的进程计数为 0，独立合成器仍可使用硬件。
- 隐藏实验让合成器切到空工作区，确认输出区域已变为纯色，再让原来的 PTY 写入 480 帧。切回后必须在 4 秒内读到最后的 480。restore_ms 包含发出切换指令、合成器切换、GUI 恢复、实际像素回读，只有一次墙钟样本。Sway 用 swaymsg，labwc 用虚拟键盘触发私有快捷键，耗时不宜直接排名。
- `--windows` 保持四个 Bash 和同一个后台服务存活，每个窗口占用一个工作区。测第一个窗口、全部四个、关掉后三个时各进程的 PSS 和显存分配。这里只测当前原型的独立窗口进程，无法推断未来单进程多窗口能共享多少资源。
- `--interact` 另需 wtype 和 wl-paste，使用私有 Wayland 剪贴板。从像素定位首个 Copy 按钮，实际点击后读剪贴板。再用 F5 检查插件进程被替换，用 F6 检查插件退出并通过重新校准的终端视图读取帧号 273。此脚本依赖当前按钮的布局和背景色。

## 高刷新率下的网格更新

在同一台 Iris Xe 上，运行 `research/display/run.py wayland intel --mode grid --focus --refresh 120`。这里 `--refresh` 指虚拟输出，仍可使用默认的 60 Hz。对照客户端固定每 16.67 ms 至多请求一次。现在可见标签使用 GPUI 报告的显示器周期，限制在 30 至 120 Hz，未知时沿用 60 Hz。无输出时照旧等待后台，隐藏标签暂停拉取。

| 120 Hz 写入 4 秒，窗口有焦点 | 采到的不同编号 / 采样次数 | 首次可见 p50 / p95 毫秒 | 采集时 GUI / 后台 CPU | 不采集时 GUI / 后台 CPU |
|---|---:|---:|---:|---:|
| 固定 60 Hz | 218 / 384 | 17.20 / 27.89 | 28.92% / 5.98% | 35.25% / 7.00% |
| 跟随显示器 | 255 / 378 | 16.01 / 24.59 | 31.46% / 8.24% | 54.25% / 9.50% |

本组是两次顺序运行，无绑核。480 个编号中看到更多不同画面，代价是持续变化时消耗更多 CPU。采集本身会改变调度，无法据此推断稳定达到 120 fps 或键盘回显也有相同提升。尚未覆盖跨屏拖动及物理显示器。

## 固定布局对照

本机 i7-12700H、Intel Iris Xe、Mesa 26.0.8、GPUI 0.3.0。Xvfb 指定 Intel ICD 后，GPUI 仍报告 OpenGL llvmpipe。换用 Sway 1.11、wlroots 0.19.2 的私有 Xwayland，设备变为 Intel Iris Xe，软件对照选用 llvmpipe Vulkan。判断依据是实际窗口 gpu_specs，不能只看设置的环境变量。Sway 启动曾报告 EGL 枚举设备的 BAD_ALLOC，但随后成功建立 Intel GLES2 渲染器。

先按 [第一阶段探针](../gui/README.md) 构建 gpui-probe。下列两组在同一主机、同样绑核和 LP_NUM_THREADS=3 的条件下各启动一个进程，980×640，虚拟指针实际点击 Run。两组都将相邻文字的横坐标从 277 移到 403 px。此处复用第一阶段 10 帧预热、60 个间隔的回调计时，不含 PTY 和插件。初跑使用合成器默认节拍，后续端到端脚本显式请求 60 Hz。

```sh
taskset -c 0,2,4,6 research/display/run.py x11 intel --probe
taskset -c 0,2,4,6 research/display/run.py x11 lvp --probe
```

| 24 行和 24 个内联组件 | 回调间隔 p50 / p95 毫秒 | 进程 CPU 秒 | 结束时 PSS KiB |
|---|---:|---:|---:|
| Intel | 16.679 / 16.760 | 0.17 | 84,319 |
| llvmpipe | 16.680 / 17.446 | 0.87 | 134,884 |

短样本中位数接近同一刷新周期，CPU 时间与内存却有较大差别。另一次高负载预试中的 Intel 回调 p50 达 32.211 ms。并发编译、动态频率、驱动缓存都可能影响结果，无法只按这些数字给 GPU 或框架排序。

## 隐藏并不等于失焦

[Wayland xdg-shell](https://wayland.app/protocols/xdg-shell) 的 suspended 从第 6 版才有。本机私有 Sway 的 wayland-info 报 xdg_wm_base v5，labwc 对照报 v6，二者的 wp_presentation 时钟都是 CLOCK_MONOTONIC。[GPUI Wayland 客户端](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/wayland/client.rs) 绑定到最多 v6，[窗口实现](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/wayland/window.rs) 依赖 suspended。[X11 分支](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs) 判断 mapped 与 FULLY_OBSCURED。一个窗口可以失去键盘焦点仍在用户视野内。单靠失焦停止刷新会使并排终端失去实时性。

GTK 对照在 Sway 中切换工作区后，Reader 的 GUI 仍用 77.49% 单核、插件 5.50%，同期合成器 CPU 低于一个 tick，CPU0 抽样约 400 MHz。labwc 同一场景为 53.00%、3.75% 和低于一个 tick，频率浮动很大。GTK 客户端监听的是 map 与 unmap，两种合成器下工作区切换都没能使后台订阅停下。首次 Sway Reader 校准偶发找不到位图，单独复测通过。后一次预检观察到首秒界面仍在加载插件，脚本已改为等待界面主体出现后再校准。

## Wayland 交互

发布版 gladterm-ui 在 Sway 上实际选择 Intel Iris Xe。用 `--interact` 启动同一个 100×40 PTY，私有指针点击文档中的首个 Copy，wl-paste 读回 `https://example.org`。F5 后看到不同 PID 的 worker。F6 后 worker 退出，向仍在运行的程序发 `set 273`，终端像素解码为 273。此处程序没有开启 bracketed paste，Reader 标为只读，点击复制仍可用。此操作没有验证实体键盘、输入法或设备重置。

### Wayland 中文输入与焦点切换

[input.py](input.py) 复用上面的 Sway 和采集程序，另需 dbus-daemon、wtype、wl-paste、Fcitx5 的 Wayland 前端、fcitx5-remote、fcitx5-rime 和 rime-data-luna-pinyin。使用上文临时解包的目录 `$d`，或在已装 Sway 的机器上省略 `GLADTERM_WLR`。首次加载会在临时 HOME 编译词库。

```sh
GLADTERM_WLR="$d/usr" research/display/input.py --screenshot /tmp/gladterm-wayland-rime.png
GLADTERM_WLR="$d/usr" research/display/input.py --handoff
GLADTERM_WLR="$d/usr" research/display/input.py --find
```

实测环境为 Intel Iris Xe、Mesa 26.0.8、Sway 1.11、940×866 虚拟输出、Fcitx 5.1.19 和 fcitx5-rime 5.1.13。独立会话总线不激活外部服务。Xwayland 关闭，wtype 发送拼音和按键。脚本同时检查 GPU 设备和 i915 渲染计数、窗口像素、Wayland 事件、剪贴板与 PTY 原始字节。这里用虚拟键盘和鼠标，没有验证实体设备、桌面环境的全局快捷键或其他合成器。

原始终端中按空格提交“你好”，F6 进入 Reader。拼写 `zhongwen` 时按 Ctrl+Shift+T 保留草稿和当前标签，提交后再次按下才新建 Bash。算式结果为 63。Ctrl+PageUp 返回后复制草稿得到 `draft 中文`。F6 回到原始终端继续输入，终端程序仅收到 `xy你好z`。两个中文词都经过 text-input-v3 的 commit_string。下图来自临时会话，测试内容均由脚本生成。

![原始终端中的你好和 Reader 草稿中的 Rime 候选框](wayland-rime.png)

`--handoff` 单独验证鼠标点击先于按键到达的情况。即使 Fcitx 使用英文键盘，合成器也会先把 Return 发给输入法。暂停实验自己的 Fcitx 子进程，在草稿里按回车、点击 Terminal 再恢复该进程，旧版会把一个 `0d` 送到原始 PTY。脚本要求从私有合成器日志中看到输入法先收到按键、窗口收到点击、按键随后转发给窗口的顺序。只在测试里读取临时日志。

实测直接放行所有点击会再次把回车送入原始 PTY。现在鼠标切换前异步检查本机会话总线的 Fcitx5，等待最多 150 毫秒。输入法无响应时保留人工交接。收到响应只说明服务能处理请求，不能证明所有先前按键均已转发。其他输入法、无会话总线及不同合成器上的事件顺序仍需验证。

修复后，Reader 切回 Terminal 和点击另一个标签都能把延迟的回车留在原处。按 F6 可取消待切换，取消后输入 `a`，复制出的草稿包含 `draft`、换行和 `a`。输入法恢复后按一次 Esc 可完成切换。正常点击 Terminal 和 Review paste 直接切换，不再额外按 Esc。点击 Paste once 后仍保留暂停。此时按 Return 没有向 PTY 追加回车，按 Esc 才能继续输入。整轮 PTY 实收 `zx`、带 bracketed paste 边界的 `ok` 和 `q`。

`--find` 先在中文行后写入另一行 `tail`，让默认选中行与目标不同。Ctrl+Shift+F 打开查找，拼写中按 Esc 只取消输入法候选。再次输入“你好”并复制命中行，得到 `raw> xy你好`。F5 刷新、Enter 跳转后输入 x，PTY 只多出这个字符。再次拼写时让窗口失去键盘焦点，切回后 F6 仍能进入 Reader，未提交的拼音没有进入终端。脚本同时验证了合成器发出的 preedit、leave 和 enter。

**限制**。另一轮虚拟键盘试验中，在两个原始终端之间切换，Fcitx 尚未恢复就按下 Esc，恢复后没有切到目标标签。协议日志中只见输入法转发一次按键，不能据此判断实体键盘表现。如果输入法卡住，请等它恢复，再根据当前界面的提示操作。

应用无法从 [text-input-v3 的 done](https://wayland.app/protocols/text-input-unstable-v3) 得知输入法是否还有未转发按键。其 serial 计数的是应用提交。请求 [grab_keyboard](https://wayland.app/protocols/input-method-unstable-v2) 的是输入法，普通窗口没有对应的查询请求。[wl_display.sync](https://wayland.app/protocols/wayland#wl_display:request:sync) 也不能等待另一个客户端未来才发送的请求。我们在这个组合下用后续按键明确切换焦点，仍需检验其他输入法的事件顺序。

### 从按键到首次看见回显

[keys.py](keys.py) 把虚拟键盘、输入处理和回显放在同一私有 Sway 桌面。需要 wtype、上面的采集程序、可读取的 Linux CPU 频率和系统 Python 的 GTK3 绑定。参数 `--refresh` 指定合成输出的刷新率，和终端内的重绘速率分开。下例使用两个固定发布副本，仓库没有并行构建时可省略复制和 `--bin-dir`。

```sh
mkdir "$d/release"
cp native-ui/target/release/gladterm-ui target/release/gladtermd "$d/release/"
GLADTERM_WLR="$d/usr" taskset -c 16-19 research/display/keys.py --refresh 60 --bin-dir "$d/release"
```

- `bash` 在干净的交互式 Bash 中输入和删除一个字符。`echo` 与 `flood` 运行[同一回显程序](../../bench/keystroke.py)，raw PTY 的首行直接显示按键结果。后者额外以 120 Hz 改写第 10 至 38 行，每行 70 个数字。程序每次读到按键时计时，写出回显后再记录帧计数。没有启用输入法或 Reader。
- 每种模式先校准有无 `x` 时提示符区域的两张图，再让同一个 wtype 进程交替按下 x 和退格各 50 次，键间休眠 210 至 270 毫秒，随机种子固定。记录完整区域绿色通道首次匹配期望图像时的合成器时间。缺少变化或图像无法匹配时整轮报错。另统计上一张仍未变化的采样距按键多久，早于按键时按零计算。两次采样之间的变化无法精确定位。
- 起点是 wtype 提交虚拟键盘按下请求的客户端调试时间。此机 libwayland-client 1.24.0 的时间以毫秒显示，实际匹配实时时钟微秒低 32 位。脚本测量首尾两次时钟偏差，把日志对齐到 CLOCK_MONOTONIC，漂移超过 1 毫秒即失败。另查键数、次序、回显程序实收字节和时间顺序。其他 libwayland 版本的日志格式与时基需重新验证。
- p50、p95、p99、最大值均为最近秩。采集本身占用 CPU 和 GPU，测到的延迟包括输入分发、PTY、GPUI、合成和采集等待。它没有覆盖真实键盘、实体显示器，也不能用采样间隔直接扣减延迟。

**繁忙机器的一轮实测**。固定同一对发布二进制，Intel Iris Xe、Sway 1.11、60 Hz、100×40、CPU 16 至 19。按表中顺序各按 100 次，列内单位毫秒。每次记下首次采到变化的时间，以及最后一次仍无变化的时间。

| 工作负载 | 首次变化 p50 / p95 / p99 / 最大 | 仍未变化 p50 / p95 | 采样间隔 p95 | 超过 50 毫秒的次数 |
|---|---:|---:|---:|---:|
| Bash | 60.70 / 91.50 / 107.54 / 117.09 | 15.95 / 41.96 | 51.28 | 72 |
| 原始回显 | 25.42 / 50.15 / 54.93 / 58.32 | 6.40 / 17.09 | 23.10 | 6 |
| 原始回显 + 120.02 Hz 重绘 | 74.96 / 122.59 / 142.97 / 202.72 | 47.37 / 91.44 | 49.35 | 92 |

这三轮均看到 100 次预期的图像变化。原始回显程序从按键到读入的 p50 / p95 为 4.15 / 15.95 毫秒，读入到首次看见变化为 19.70 / 38.54 毫秒。持续重绘时两段分别为 17.23 / 41.80 和 56.98 / 99.62 毫秒。各段分位数不能相加。高负载时，即使取最后仍未变化的一帧，p95 已达 91.44 毫秒。回显在重绘下的长尾值得继续排查，尤其是读入之后的路径。

**限制与反例**。三轮中 CPU 16 采样频率中位依次为 400、400、399 MHz，结束时系统一分钟负载依次为 16.40、12.77、13.26。实验没有控制其他任务，无法把全部差异归因于重绘，也没有测出正常频率下的日用延迟。早期高负载试跑中，100 次按键与 100 次变化都匹配，却有一次在下一键发出后才看到上一键的回显。脚本因此单独报告 `overlap`，保留这类长尾。另一次试跑期间后台程序被重新构建，已改为使用固定副本，不混合各版本的数据。

复测原有 `native-ui/tests/run.sh bench/keystroke.py gpui` 时还发现，重载下 Xvfb 窗口映射后可能先显示纯色，再画出未聚焦提示符。之后键盘焦点生效，9×19 光标的 17 个像素改变。过去等待固定一秒就采下的空行可能再也不会出现。现在 Xvfb 的 GPUI 校准会等到焦点光标画出。该实验使用软件渲染和另一种采集时钟，数据没有和上表混用。

## GladTerm 与 WezTerm 的输入回显

在同一台 Iris Xe 上，把 WezTerm 20240203-110809-5046fc22 的独立 `wezterm-gui` 加进上述测试。用临时配置启用 Wayland 和 OpenGL，关闭标签栏，用边距对齐 940×866 窗口和 100×40 网格。两边均检查 i915 渲染计数增长。GladTerm 使用普通网格，未打开 Chat。下面的顺序得到 8 组各 50 次按键，每次都采到了预期的变化。120 Hz 指程序重绘频率，实收 119.94 至 120.04 Hz，合成器仍为 60 Hz。

```sh
taskset -c 0,2,4,6 research/display/keys.py --pairs 25 --mode bash flood
taskset -c 0,2,4,6 research/display/keys.py --wezterm --pairs 25 --mode bash flood
taskset -c 0,2,4,6 research/display/keys.py --wezterm --pairs 25 --mode bash flood
taskset -c 0,2,4,6 research/display/keys.py --pairs 25 --mode bash flood
```

| 运行顺序 | Bash 首次回显 p50 / p95 毫秒 | 120 Hz 重绘时 p50 / p95 毫秒 | 重绘时采样间隔 p95 毫秒 | Bash GUI + 独立后台 PSS，KiB |
|---|---:|---:|---:|---:|
| GladTerm ① | 11.75 / 19.06 | 26.59 / 51.96 | 17.20 | 90,004 + 1,892 |
| WezTerm ① | 24.67 / 33.17 | 27.18 / 47.90 | 17.08 | 80,755 |
| WezTerm ② | 28.08 / 56.21 | 45.97 / 78.03 | 32.53 | 80,624 |
| GladTerm ② | 16.01 / 40.73 | 55.40 / 91.85 | 35.67 | 91,304 + 1,857 |

这两轮里，普通 Bash 的回显对 GladTerm 有利，持续重绘时 WezTerm 的 p95 更低。重绘时两者的 p95 差距小于各自的采样间隔 p95。按表中顺序，重绘时 CPU 0 采样频率中位数为 812、821、538、500 MHz。最后一次 GladTerm 从按键到程序读到的 p95 是 20.04 毫秒，从读到至首次采到回显为 73.56 毫秒。后者包含合成和采集等待。优先调查繁忙时回显排队，无法从这两轮推出某个渲染器普遍更快。PSS 是每组结束时的快照，不含 Shell、合成器或另计的 GPU 分配。WezTerm 这次没有独立后台进程。

**软件渲染对照**。同机 Xvfb、同样绑核，每组 100 次。网格相同，窗口分别为 940×866 和 918×738。普通终端这组用的是交互修正前的发布构建。Bash 回显 p95 分别为 GladTerm 24.67、32.86 毫秒和 WezTerm 77.55、73.68 毫秒。重绘下分别为 89.53、89.41 和 131.41、156.23 毫秒。软件渲染下的排序不能外推到硬件加速。

```sh
taskset -c 0,2,4,6 native-ui/tests/run.sh bench/keystroke.py gpui wezterm wezterm gpui
GLADTERM_CLAUDE="$(command -v claude)" taskset -c 0,2,4,6 native-ui/tests/run.sh native-ui/tests/claude_chat.py --measure
```

**Chat 输入框**。第二条命令在修正后的同一个 GladTerm 窗口和原版 Claude Code 2.1.347 会话中，使用临时 HOME 和本机固定流式回复。完成两轮 Markdown 对话后，先测 Chat 再切回原屏，各 100 次。回显 p50 / p95 分别为 48.96 / 75.22 和 51.06 / 89.02 毫秒。两个视图均已预热，GUI PSS 分别为 151,686 和 151,690 KiB，不能据此估算首次启用 Chat 的增量内存。仅测本地编辑回显，未测模型首字时间、长对话重排，也没有在真实 GPU 上比较这两个视图。

## 流式回复时的 Markdown 排版

在 native-ui 目录运行以下命令，按本机可用核心调整绑核编号。

```sh
taskset -c 4 cargo test --release --locked --target-dir target --bin gladterm-ui chat_projection_cost -- --ignored --nocapture
```

[基准](../../native-ui/src/worker/rich/tests.rs)构造 24 张消息卡片，每张 7 个文本块，含中文标题、粗体、行内代码和表格。每轮只改最后一行，轮流交换两种路径的测量顺序。预热 10 轮后各取 400 个样本。

| 在同一台 Linux 主机上的 Release 实测 | p50（毫秒） | p95（毫秒） |
| --- | ---: | ---: |
| 重新解析所有消息 | 0.855 | 1.065 |
| 复用上一轮内容未变的消息 | 0.269 | 0.329 |

缓存只保留上一轮消息块和排版结果，淘汰的卡片不进入下一轮。仍要比较内容并复制行，单条长消息持续变化时收益会缩小。这里只计入生成富文本行的耗时，未计入 PTY、Lua、读取事件、GPU 绘制或合成。不能从表中推算整机输入延迟或每秒帧数。

## 四个 Shell 的窗口边际成本

正式测量选用含可变行高 List 的发布版，Sway 原生 Wayland，Intel GPU，940×866，默认 Alacritty 引擎，普通终端无插件。表中单位均为 KiB。

| 同时驻留的 GUI | GUI 合计 PSS | 每窗口 i915 驻留 | 合成器 PSS | gladtermd PSS | Bash 合计 PSS |
|---|---:|---:|---:|---:|---:|
| 1 | 90,801 | 75,632 | 52,537 | 2,962 | 3,034 |
| 4 | 229,295 | 75,632 至 75,760 | 43,196 | 3,065 | 3,030 |
| 退回 1 | 90,804 | 75,632 | 52,599 | 3,129 | 3,034 |

三个额外 GUI 平均增加约 45.1 MiB 的 GUI 进程 PSS。四个窗口的 PSS 依次为 63,445、55,196、55,332、55,322 KiB，首个进程与合成器会因共享页分摊对象变多而变化。每个 i915 客户端集合还报告 14,416 KiB 共享分配。短时间关闭三个窗口后，首进程 PSS 回到初始值附近，不能据此判断长期无泄漏。

## 单窗口的百个标签

使用带 Ghostty 的服务、原生 GPUI 客户端和 wtype。每个标签是独立的 100×40 Bash。脚本在临时 HOME 中通过实际快捷键增减标签，在采样点输入算式，验证 PTY 输出、屏幕变化和控制权。最后分离 99 个标签，所有 Bash 仍在运行。可加 `--refresh 120` 指定合成器刷新率。

```sh
/usr/bin/python3 research/display/run.py wayland intel --tabs --screenshot /tmp/gladterm-tabs.png
```

[第 100 个标签运行算式的截图](../../docs/images/native-100-tabs.png)。以下是 60 Hz 私有 Sway、Intel Iris Xe、Mesa 26.0.8 上的一次实测。内存单位为 KiB。

| 标签 / 存活 Bash | GUI 线程 / FD | GUI PSS | 后台 PSS | Bash 合计 PSS | GUI 的 i915 驻留 |
|---|---:|---:|---:|---:|---:|
| 1 / 1 | 37 / 49 | 94,539 | 3,885 | 833 | 75,760 |
| 50 / 50 | 37 / 147 | 98,536 | 19,363 | 31,899 | 75,760 |
| 100 / 100 | 37 / 247 | 101,125 | 34,753 | 62,122 | 75,760 |
| 1 / 100 | 37 / 49 | 102,489 | 34,881 | 62,122 | 75,760 |

120 Hz 的四次采样也均为 75,760 KiB，36 个 GUI 线程，100 个标签时 GUI PSS 103,532 KiB。两组 i915 共享量均为 14,416 KiB。集显共享系统内存，这些数不能与 PSS 直接相加。只有前台标签可见，内容为少量 ASCII。此结果支持把多会话放在一个窗口中，不能推断 100 个同时可见的窗格、大量不同字体、独立窗口或实体显示器上的表现。分离后描述符回落，GUI PSS 未立即回落。

## 从 PTY 到合成输出

本轮使用已启用可变行高 List、尚未纳入后续 XIM 提示与光标位置调整的发布构建。每种组合各一轮，全部 100×40、940×866、60 Hz、无缩放，按 Sway 硬件、labwc 硬件、Sway 软件、Sway 上的 Xwayland 硬件执行。采样与工作进程都绑在 0、2、4、6 核，主机还有其他任务，后半段包含其他核心上的 XIM 实验。CPU0 的每 250 ms 抽样不能代表整个进程所用的四个核心，表中给出各阶段的中位 MHz，便于识别调频影响。各轮共享库的 PSS 也会受到其他进程启动与退出影响。

**注意座席差异**。下面的 Wayland 原生客户端起初只有虚拟指针，未配常驻键盘。带键盘的同进程对照在下文单列。Xwayland 的 X11 窗口焦点由另一条路径管理，这列与 Wayland 不能直接作为协议速度排名。

### 合成器采样

输入每段共 80 或 480 帧。首见与画面年龄、变化间隔各列为 p50 / p95 毫秒，末列是采样间隔 p95 毫秒。首见只计采到的帧，可能低估持续看到旧画面的时间。

| 环境与视图 | Hz | MHz | 编号数 / 样本数 | 首见 | 画面年龄 | 变化间隔 | 采样 p95 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Sway · Intel · 网格 | 20 | 689 | 80 / 243 | 15.15 / 22.59 | 31.45 / 54.25 | 49.29 / 65.41 | 17.10 |
| Sway · Intel · 网格 | 120 | 599 | 105 / 241 | 27.14 / 36.53 | 36.25 / 59.93 | 33.20 / 49.92 | 17.07 |
| Sway · Intel · Reader | 20 | 596 | 79 / 238 | 46.58 / 65.21 | 63.46 / 94.10 | 49.35 / 82.65 | 18.88 |
| Sway · Intel · Reader | 120 | 799 | 105 / 240 | 29.09 / 44.87 | 40.49 / 64.95 | 32.92 / 49.63 | 17.78 |
| Sway · 软件 · 网格 | 20 | 1999 | 80 / 246 | 14.68 / 28.85 | 32.17 / 54.12 | 48.54 / 65.36 | 16.96 |
| Sway · 软件 · 网格 | 120 | 1484 | 99 / 249 | 24.11 / 35.53 | 36.07 / 63.45 | 48.29 / 48.63 | 16.32 |
| Sway · 软件 · Reader | 20 | 1301 | 80 / 248 | 44.22 / 57.42 | 58.83 / 88.18 | 48.46 / 80.96 | 16.33 |
| Sway · 软件 · Reader | 120 | 1018 | 99 / 248 | 27.11 / 37.87 | 39.56 / 64.28 | 37.60 / 48.63 | 16.32 |
| labwc · Intel · Reader | 20 | 2542 | 80 / 248 | 44.28 / 61.60 | 60.21 / 91.40 | 48.45 / 80.95 | 16.33 |
| labwc · Intel · Reader | 120 | 1580 | 100 / 248 | 26.20 / 34.28 | 37.13 / 61.30 | 32.49 / 48.56 | 16.34 |
| Xwayland · Intel · Reader | 20 | 2040 | 80 / 248 | 18.64 / 31.66 | 36.01 / 60.72 | 48.61 / 64.92 | 16.45 |
| Xwayland · Intel · Reader | 120 | 1110 | 233 / 240 | 22.72 / 32.90 | 23.03 / 34.05 | 16.35 / 17.42 | 16.68 |

20 Hz 时，三个 Wayland Reader 的首见中位数为 44–47 ms，网格约 15 ms。120 Hz 时 4 秒内采到约一百个不同序号，画面每 16 ms 左右采一次但往往两三次才变化。更高输入频率下部分中间帧被合并，只对出现过的编号观察首见时延，因此 120 Hz 的首见数字可能比 20 Hz 更低。Xwayland 的 233 个不同序号说明同一插件和后端在某种呈现条件下可以接近 60 Hz。

### 可见且期间不采像素

每段 4 秒，120 Hz。CPU 列为单核百分比。渲染列为 GUI 的 i915 渲染引擎忙碌毫秒，末两列为 KiB。

| 环境与视图 | MHz | GUI | 插件 | gladtermd | CLI | 合成器 | 渲染 ms | GUI PSS | i915 驻留 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Sway · Intel · 网格 | 800 | 13.00 | — | 4.75 | 2.25 | 2.25 | 60.25 | 91,783 | 75,632 |
| Sway · Intel · Reader | 880 | 18.25 | 2.75 | 4.50 | 2.75 | 2.25 | 54.58 | 66,551 | 73,580 |
| Sway · 软件 · 网格 | 1322 | 26.75 | — | 1.75 | 1.50 | 2.00 | 0.00 | 120,263 | 0 |
| Sway · 软件 · Reader | 2000 | 28.25 | 1.5 | 2.00 | 1.25 | 1.75 | 0.00 | 108,804 | 0 |
| labwc · Intel · Reader | 1982 | 7.25 | 1.0 | 2.00 | 1.00 | 1.00 | 47.91 | 88,020 | 73,580 |
| Xwayland · Intel · Reader | 523 | 31.50 | 2.75 | 4.50 | 2.50 | 5.25 | 130.61 | 69,691 | 72,020 |

Xwayland 独立进程还用了单核 2.00% 和 45,505 KiB PSS。Reader 插件 PSS 约 6.7–7.4 MiB。空闲 4 秒时，六组 GUI 用了零或一个 CPU tick，插件均为零 tick。采集本身有成本，例如 Sway 硬件网格的合成器 CPU 从不采像素时的 2.25% 增至采样时的 9.96%，两段 CPU0 中位频率也不同。软件渲染的内存代价明显，动态频率使这批数据不足以量化纯 GPU 加速比或单颗按钮的成本。

### 切到另一工作区

仍为 120 Hz，CPU 列为单核百分比。绘制列为 4 秒内的渲染引擎毫秒，驻留为 KiB。六组均能恢复到第 480 帧。

| 环境与视图 | MHz | GUI | 插件 | gladtermd | 渲染 ms | i915 驻留 | 恢复 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Sway · Intel · 网格 | 823 | 2.50 | — | 4.25 | 0.00 | 75,632 | 21.31 |
| Sway · Intel · Reader | 564 | 5.75 | 4.5 | 7.25 | 0.00 | 73,580 | 31.28 |
| Sway · 软件 · 网格 | 1994 | 1.00 | — | 2.00 | 0.00 | 0 | 17.93 |
| Sway · 软件 · Reader | 2264 | 1.50 | 1.0 | 2.00 | 0.00 | 0 | 19.00 |
| labwc · Intel · Reader | 627 | 0.00 | 0.0 | 2.25 | 0.00 | 73,580 | 70.74 |
| Xwayland · Intel · Reader | 1310 | 0.25 | 0.0 | 0.75 | 1.66 | 72,020 | 68.07 |

**判断**。Sway v5 条件下两种原生 Wayland 路径都不再向 GPU 提交显著工作，GUI 与插件仍在消耗 CPU。labwc v6 的 GUI 与插件均低于一个 tick，符合收到挂起后 [View 暂停 poll](../../native-ui/src/wire.rs) 的设计。两者合成器和 wlroots 版本也不同，无法把全部差值归因于协议版本。三组硬件 Reader 隐藏时驻留量没有显著下降。产品要让应用自己控制的隐藏标签直接停订阅，不把这项责任完全交给窗口系统。外部窗口保守处理不确定的遮挡状态，保留用户手动暂停的能力。恢复时优先拉取最新视图，不能补发历史自动化动作。

### 键盘焦点改变了对 Wayland 帧率的判断

原生 Wayland 在网格与 Reader、硬件与软件、两种合成器下都只有约一百个不同帧。继续检查 [GPUI 默认 WindowOptions](https://docs.rs/crate/gpui/0.3.0/source/src/platform.rs) 和 [FramePacer](https://docs.rs/crate/gpui/0.3.0/source/src/window.rs)，发现 inactive_frame_interval 默认是 33,333 µs。没有高频输入且视图非活动时，框架可以推迟帧。[Wayland 的事件分支](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/wayland/client.rs) 在 wl_keyboard.enter 和 leave 改变窗口的 active 状态。一个只有虚拟指针的私有桌面可以显示窗口，却没有键盘进入事件。

为区分焦点和渲染路径，补充如下对照，另需 wtype。每个模式在**同一个发布版进程、PTY、工作负载、GPU 和 Sway 会话**里先采 120 Hz，再切到空工作区创建常驻虚拟键盘并切回，检查合成器实际发送 wl_keyboard.enter 后测 20 和 120 Hz。两段均开 WAYLAND_DEBUG=server，日志只在私有临时目录使用，计入日志开销。此处“无键盘”指创建持续虚拟键盘之前，窗口内容始终通过合成像素验证。

```sh
taskset -c 0,2,4,6 research/display/run.py wayland intel --focus
```

| 视图 | 键盘 | Hz | CPU0 中位 MHz | 编号数 / 样本数 | 首见 p50 / p95 毫秒 | 变化间隔 p50 / p95 毫秒 |
|---|---|---:|---:|---:|---:|---:|
| 网格 | 无 | 120 | 494 | 105 / 225 | 31.94 / 55.96 | 35.06 / 53.77 |
| 网格 | 有 | 20 | 586 | 80 / 239 | 19.08 / 25.17 | 49.46 / 65.79 |
| 网格 | 有 | 120 | 556 | 177 / 230 | 26.82 / 43.78 | 16.84 / 37.52 |
| Reader | 无 | 120 | 699 | 105 / 242 | 27.25 / 42.39 | 32.99 / 49.29 |
| Reader | 有 | 20 | 622 | 80 / 239 | 31.89 / 55.30 | 49.80 / 67.10 |
| Reader | 有 | 120 | 569 | 165 / 234 | 28.05 / 44.21 | 16.90 / 39.49 |

持续键盘焦点也有成本。不采像素的 120 Hz 时间段，网格和 Reader 的 GUI 分别用了 34.75% 和 52.75% 单核，Reader 插件另用 4.50%。两者 CPU0 频率中位均为 500 MHz，i915 渲染分别用 148.63 和 159.78 ms。测试初段存在并发 GTK 基准，后续部分仍有其他核上的任务。各条件一次，未固定主机频率。实验还包含工作区切换，未单独消除该影响。

**修正后的判断**。未获键盘焦点造成的节流很可能解释了最初相当一部分差异。用无键盘数据推断 Wayland 最高 30 fps 会低估前台能力。另一方面，获得焦点的 Reader 虽然变化间隔中位接近一个刷新周期，95 分位仍达 39.49 ms，4 秒内仅观察到 165 个不同编号，无法据此保证稳定 60 fps。设计时应分开处理前台、可见但失焦、确定不可见三种状态。下一步优先在固定频率和真实显示面板上交错比较三个状态的帧节拍，记录从后台 poll、插件返回、界面失效、GPU 提交到呈现的分段时间。若实测可见但失焦的 TUI 明显卡顿，再评估修改 GPUI 的非活动帧间隔及其功耗代价。
