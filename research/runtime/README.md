# Plugin boundary experiments

## Research questions

How fast are plugins? That depends on how much data each call passes to the plugin, who scans it, how long the plugin can run, and who retains state after a failure. These experiments isolate the costs of IPC, serialization, interpretation, JIT compilation, and dispatch to subscribers. They also exercise GladTerm’s Python plugin host directly. Each implementation performs the same small, verifiable calculation so rendering, PTY activity, and network calls to models stay out of the measurements.

**Recommendation.** Start with a reusable declarative protocol for matching and layout. Launch asynchronous workers on demand for trusted plugins. Before distributing untrusted third-party code, test Wasm in a separate host with no system imports enabled by default. Avoid embedding multiple language runtimes in every session.

### Reproducing the results

Run the following commands from this directory on Linux x86_64 with Rust 1.94 stable, a C compiler, Node 24, `/usr/bin/python3`, and PyGObject. The initial dependency installation requires network access.

```sh
export CARGO_TARGET_DIR=/tmp/term-runtime/target
cargo test --locked --release -j2
cargo clippy --locked --release --all-targets -j2 -- -D warnings
taskset -c 0,2 ./bench.sh
```

Replace `0,2` with the CPU IDs of two available physical cores, or run `./bench.sh` directly. The script prints tables to stdout. Save them to compare results across machines. The benchmarks require no user data, authentication, or network access. They use fixed, trusted inputs. The synchronous pipes between Rust and Node are for timing only. Never use them to load unknown code.

### Method and controls

- **Input and correctness.** Each round of the [main benchmark](src/main.rs) processes 128 lines of **120 UTF-8 bytes each**, including the newline. The lines contain Chinese characters, emoji, quotation marks, and whitespace. Every eighth line starting with line 1 contains `https://`. Each call returns the sum of the one-based byte offsets of all matches in its batch. The benchmark checks each result against the scalar Rust implementation. This measures only the first step of link detection. It excludes URL validation, widget creation, screen column calculations, and splitting arbitrary PTY data. The explicit line boundaries here allow batching without losing matches.
- **Timing and memory.** Batches of 1, 16, and 128 lines take 128, 8, and 1 calls per round, respectively. Each implementation runs in a fresh host process that tests the batch sizes in that order. For each size, 128 warmup rounds precede 256 timed rounds. The nearest-rank p50 and p95 cover wall-clock time for all calls, result checks, and response waits in a round. The first 120-byte call includes plugin initialization and, where applicable, process creation. It excludes host startup and WAT-to-binary conversion. A single first-call sample cannot characterize production cold starts. Memory figures come from Linux `smaps_rollup`. `hostDelta` measures the change in the host’s proportional set size (PSS) since before initialization. `childPss` measures the worker’s own PSS. Shared libraries, warmup, allocator behavior, and other processes can affect the difference.
- **Scanners.** `native` caches a `memmem` searcher. `scalar` uses sliding 8-byte windows in Rust. Lua 5.4 creates strings through `mlua` and uses [`string.find` in plain text mode](scan.lua), which calls C’s `memchr` and `memcmp`. Wasmi interprets [scan.wat](scan.wat), performing one unaligned 64-bit comparison at each byte offset. Linear memory is fixed at one page, with one copy per batch. The `meter` variant also sets a budget of 1 million fuel units per call and charges for execution. The `jit` variant runs the same Wasm in Node/V8. The extra process boundary and copy make it unsuitable for estimating embedded JIT performance directly.
- **Transport.** The Rust and [Node](worker.cjs) subprocesses share a frame format. A little-endian `u32` length precedes a binary payload or a JSON string. Each response is a single `u32`. Both Rust variants use the `native` algorithm. Both JavaScript variants use `Buffer.indexOf`. The JSON variants also decode and re-encode UTF-8. Message expansion, transcoding, and allocation all contribute to the timing difference, so it cannot be attributed to `memcpy` alone. These numbers apply only to the implementations tested.
- **Python host.** The retired [glib_rpc.py](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/runtime/glib_rpc.py) used GladTerm’s former [Worker](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/ui/worker.py) to call [scan.py](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/runtime/scan.py), which matches byte strings with a Python regular expression. The benchmark uses a real GLib event loop, a socket pair, JSON objects in both directions, and timers for request timeouts. Only one request is in flight at a time. Timing includes the Python code that drives the requests and excludes GTK window rendering. These differences make it impossible to attribute the full timing gap to the choice of language.

## Measurements

The test machine ran Ubuntu 26.04.1 and Linux 7.0.0-38-generic on an i7-12700H, using CPUs 0 and 2 with the `powersave` governor. Software versions were Rust 1.94.0 (release build), Node 24.21.0, Python 3.14.4, and GLib 2.88. Other builds ran concurrently, clock speeds varied, and each row ran separately. Use the results to compare orders of magnitude and spot counterexamples. Small differences are unreliable for ranking, and p95 offers no latency guarantee.

The columns labeled 1, 16, and 128 give the number of lines per request. Each cell reports p50 / p95 in microseconds for a full 15,360 B round. The final column shows PSS in KiB after a full frame, as **change in host PSS / total child PSS**. Processes running the same executable share the cost of read-only pages, so the Rust host’s PSS can decrease.

| Implementation | 1 | 16 | 128 | First call µs | PSS KiB |
|---|---:|---:|---:|---:|---:|
| Rust native | 4.54 / 5.31 | 1.45 / 1.62 | 1.30 / 1.57 | 4 | 8 / 0 |
| Rust scalar | 23.24 / 27.03 | 21.38 / 24.14 | 20.58 / 24.34 | 1 | 8 / 0 |
| Lua | 100.30 / 114.40 | 13.03 / 14.25 | 5.58 / 7.81 | 189 | 532 / 0 |
| Wasmi | 188.05 / 204.93 | 166.90 / 180.30 | 162.56 / 183.71 | 287 | 1048 / 0 |
| Wasmi + fuel | 162.09 / 186.98 | 173.97 / 189.14 | 157.18 / 171.57 | 212 | 1052 / 0 |
| Rust subprocess, binary | 1518 / 2605 | 87.69 / 138.01 | 21.52 / 27.73 | 1678 | -370 / 824 |
| Rust subprocess, JSON | 1546 / 2231 | 154.01 / 236.81 | 71.21 / 239.06 | 1640 | -353 / 845 |
| Node binary | 1873 / 2244 | 123.62 / 159.17 | 23.29 / 29.93 | 47750 | 72 / 16095 |
| Node JSON | 2387 / 2738 | 319.64 / 745.33 | 210.45 / 415.37 | 46334 | 88 / 17023 |
| Node binary + V8 Wasm | 1892 / 2295 | 136.63 / 173.21 | 27.48 / 42.21 | 45655 | 72 / 16651 |
| GLib + Python Worker | 24611 / 35634 | 2362 / 3422 | 669.36 / 837.05 | 41455 | 1068 / 7742 |

Sending one request per line to the Python plugin took longer at the median than the 16.67 ms available per frame at 60 Hz. Sending the entire frame at once cut the median to about 1/37 of that time. In the Rust subprocess, JSON and binary timings were similar for single lines but diverged with batching. Reduce the call count first. Switch to binary if transport still costs too much.

In a separate run, the Python host kept 8 initialized plugin subprocesses alive with a combined PSS of 53,293 KiB. Calling `close` reaped all 8 processes. Avoid starting an interpreter for every background terminal by default. Plugin initialization must never block the first keystroke.

Wasm performance depends on the engine and algorithm. Wasmi’s byte-by-byte interpretation cost more than native string scanning, even with batching. The faster of the two Wasmi variants changed with batch size, so this experiment cannot isolate the cost of fuel metering. V8 ran the same bytecode with a full cross-process round trip in tens of microseconds. The interpreter results alone give little reason to rule out a JIT.

### Subscription count and hit rate

[fanout.rs](src/fanout.rs) uses the same data in a single batch. Each subscription specifies an 8-byte prefix. All matching subscriptions use the same prefix, and each nonmatching subscription uses a distinct `tipNN://`. Each case reports p50 over 128 rounds after 64 warmup rounds.

The benchmark compares running every independent Lua state, using a `Finder` per rule, computing the same offset sum directly in a single Aho-Corasick scan, and using a combined scan to call only the matching Lua scripts. It checks every result. Timings exclude building lookup tables, loading scripts, and changing plugins.

| Subscriptions | Matching | All Lua µs | Per rule µs | Combined µs | Prefilter + Lua µs |
|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 4.30 | 1.10 | 1.58 | 5.82 |
| 8 | 1 | 28.34 | 6.48 | 2.43 | 6.65 |
| 8 | 8 | 33.82 | 8.08 | 2.56 | 36.41 |
| 64 | 1 | 213.27 | 43.50 | 2.31 | 5.45 |
| 64 | 64 | 228.24 | 58.02 | 8.98 | 324.98 |

When only 1 of 64 subscriptions matched, prefiltering sped up Lua dispatch by about 39×. When all matched, it added work. Precompile general rules and batch the few callbacks that match frequently. Index identical prefixes once, then dispatch to subscribers. For dense matches, avoid creating a separate widget for every duplicate match.

Prefilter only stateless handlers that explicitly declare they can skip events when the prefix is absent. If a handler relies on the previous frame or needs to remove old decorations, skipping a single miss can leave stale UI on screen.

### Cost of the bundled plugin

The retired Lens benchmark processed the same synthetic `screen` event three ways in sequence. It checks the returned objects, original text, and every link slice on each iteration. Each event contains 40 lines of 100 Unicode code points, including Chinese characters and emoji. A line can occupy more than 100 screen columns. The JSON request is 4,470 B at all three link densities. Response sizes vary.

The direct call runs only `handle` in [lens.py](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/plugins/lens.py). The second call adds in-process JSON encoding and decoding at both ends for the request and response. The third uses the actual `Worker` and its asynchronous callback. Each cell gives the range across three independent processes run in sequence, with 128 warmup iterations and 256 timed samples per case. Timings exclude validation and GTK layout.

| URLs | Response B | Direct p50 µs | With JSON p50 µs | Worker p50 µs | Worker p95 µs |
|---:|---:|---:|---:|---:|---:|
| 0 | 6080 | 179–399 | 665–1441 | 1269–2929 | 2179–3940 |
| 5 | 6115 | 213–223 | 721–780 | 1363–1508 | 2486–2556 |
| 160 | 7560 | 574–1043 | 1421–2807 | 2065–4301 | 3045–5474 |

An early probe mistakenly named the event `frame`, which still took the plugin’s non-`draft` branch. With 5 URLs, median RPC time was 3122 µs when measuring the Worker alone and 368 µs after adding the in-process controls. Subsequent runs used the official event name, `screen`, and kept the controls in each round. The two logical CPUs clocked roughly 0.4–0.67 GHz in snapshots taken before the three runs. The measurements cannot isolate a single cause for the variation. The slowest run with zero links took longer than the fastest run with five, which gives no basis for concluding that links reduce latency.

A more consistent finding within each run was that in-process JSON handling alone made the call markedly slower than direct computation. Start by reducing how often the host resends unchanged text and the plugin echoes it back.

`lens.py` uses Python string slice indices. This benchmark checks links after emoji. The earlier scanning microbenchmarks use byte offsets. If Rust takes over rendering in the next version, define a single public coordinate system and convert through the host’s text-to-cell mapping. Never assume one plugin index step equals one byte, one UTF-16 code unit, or one screen column.

## Failure modes and isolation

[Four executable tests](src/tests.rs) demonstrate where the safeguards fall short.

- `same_byte_positions_for_unicode_and_adjacent_prefixes` runs three scanners on Chinese characters, emoji, and adjacent prefixes. All three miss the match when `https:` and `//example` arrive in separate calls. Raw byte callbacks cannot replace line or view change events emitted after protocol decoding. A streaming interface must specify how state carries across chunks and how line breaks and overwrites affect matches.
- `lua_hook_error_is_catchable_by_script` raises an error from a host hook on the 100th instruction. The plugin catches it with `pcall` and keeps running. This shows only that raising a callback error cannot guarantee termination. Lua hooks are useful for diagnostics and soft budgets in trusted scripts. Lua bytecode counts also give little control over time spent in long-running C functions.
- `lua_string_library_and_base_are_not_a_sandbox` finds the base library’s `loadfile` even when `mlua` selects only the `STRING` library. With a 128 KiB quota, allocating a 1 MiB string raises `MemoryError`. A Lua heap limit leaves file access, networking, external functions, and process resources to separate controls.
- `wasm_trap_does_not_roll_back_guest_state` sets a 64 KiB memory limit. Trying to grow memory by one page returns `-1`. The guest writes `42` to memory, then loops until it exhausts its fuel and traps with `OutOfFuel`. The host can still read `42`. Only a new instance restores the zero value. Recreating the instance cannot undo side effects the host has already performed on the plugin’s behalf. Have the plugin return a complete set of proposed changes in one response. The host can then validate and apply them. Ordinary render calls must never trigger writes, confirmations, or network access.

These experiments provide no blanket safety guarantee for Wasm. Limit module size, instance count, memory and tables, host imports, and both the depth and total size of the output layout tree. Release the `Store`, queues, and host handles when a session closes or a plugin is disabled. Destroy instances after timeouts or traps to avoid reusing partially updated state. Measure JIT compilation, host functions, IPC, and external processes separately. Guest fuel cannot be assumed to cover them.

## Design references and licenses

The table distinguishes observations about upstream source code from design choices for GladTerm. See [Cargo.lock](Cargo.lock) for dependency versions. Upstream `main` and `master` branches can change. Use the function names to check the current implementations.

| Project | Upstream implementation | Implications for GladTerm |
|---|---|---|
| Neovim | [executor.c](https://github.com/neovim/neovim/blob/master/src/nvim/lua/executor.c) uses `luaL_openlibs`, a multiqueue in `nlua_schedule`, and a fast context in `nlua_call_ref_ctx`. The [license](https://github.com/neovim/neovim/blob/master/LICENSE.txt) retains Vim terms for some code. | Restrict synchronous APIs to short, side-effect-free operations. Arbitrary synchronous callbacks for each byte, each cell, or during rendering would delay cursor feedback. This trust model suits personal scripts only. |
| VS Code | [rpcProtocol.ts](https://github.com/microsoft/vscode/blob/main/src/vs/workbench/services/extensions/common/rpcProtocol.ts) handles pure JSON and mixed arguments, `VSBuffer` references, cancellation, and checks for unresponsive peers. The [source is MIT-licensed](https://github.com/microsoft/vscode/blob/main/LICENSE.txt). | Separate control messages from bulk bytes without adopting the entire RPC system. Terminal view updates can be coalesced. Never silently overwrite input submissions, permission decisions, or process exit events. |
| Zed | [wasm_host.rs](https://github.com/zed-industries/zed/blob/main/crates/extension_host/src/wasm_host.rs) uses Wasmtime components, a `Store` per plugin, capability grants, preopened working directories, and serial execution of `ExtensionCall` on Tokio. `wasm_engine` advances the epoch about every 100 ms. The `Store` yields and resumes, and the incoming queue is unbounded. The [extension API uses Apache-2.0](https://github.com/zed-industries/zed/blob/main/crates/extension_api/Cargo.toml) and the [host uses GPL-3.0-or-later](https://github.com/zed-industries/zed/blob/main/crates/extension_host/Cargo.toml). | Isolate state per plugin without copying the host code. A request remains active after an epoch yield. Sending every frame to an unbounded queue allows a backlog to grow unchecked. A 100 ms target is too slow for terminal keystrokes. |
| Lua / Luau | [`set_hook` and `set_memory_limit` in mlua 0.12.3](https://docs.rs/mlua/0.12.3/src/mlua/state.rs.html), the [hook tests](https://docs.rs/crate/mlua/0.12.3/source/tests/hooks.rs), [Lua `pcall`](https://www.lua.org/manual/5.4/manual.html#pdf-pcall), and the [Luau interrupt discussion](https://github.com/mlua-rs/mlua/discussions/717) show why script budgets need runtime-specific mechanisms. In the vendored Lua 5.4.9 source, the plain text branch of `str_find_aux` in `lstrlib.c` calls `lmemfind`. | These experiments used Lua 5.4.9 and mlua 0.12.3, both MIT-licensed. Luau’s sandbox and interrupts remain untested. Avoid extrapolating Lua performance or hook behavior to Luau. |
| Wasmi / Wasmtime | The [Wasmi 2.0 release notes](https://github.com/wasmi-labs/wasmi/releases/tag/v2.0.0) describe changes to the interpreter and fuel policy. The [metering discussion](https://github.com/wasmi-labs/wasmi/issues/643) and [`Store` source](https://docs.rs/wasmi/2.0.6/src/wasmi/store/mod.rs.html) treat metering and memory limits separately. The [Wasmtime documentation](https://docs.wasmtime.dev/examples-interrupting-wasm.html) distinguishes fuel, epochs, traps, and asynchronous yields. | Tests used Wasmi 2.0.6 (MIT or Apache-2.0) with default features and validation enabled. Wasmtime remains untested. For heavier workloads, measure its compilation time, cache performance, steady-state memory, and tail latency for cancellation in a separate host before deciding whether a JIT is worthwhile. |
| Node | [`IndexOfBuffer` in v24.21.0](https://github.com/nodejs/node/blob/v24.21.0/src/node_buffer.cc#L1101) calls `nbytes::SearchString`. The [permissions documentation](https://github.com/nodejs/node/blob/v24.21.0/doc/api/permissions.md) explicitly assumes trusted code. Node itself uses MIT. Check the [third-party notices](https://github.com/nodejs/node/blob/v24.21.0/LICENSE) before bundling it. | Launch on demand for trusted plugins that need the JS/TS ecosystem. A separate process lets the host clean up after a crash. By default, the process can still read files, access the network, and spawn children with the user’s privileges. |

The [aho-corasick overlapping API](https://docs.rs/aho-corasick/1.1.5/aho_corasick/struct.AhoCorasick.html#method.find_overlapping_iter) requires `Standard` mode. The benchmark uses it to dispatch duplicate registrations and overlapping matches. Both `memchr` and `aho-corasick` offer MIT terms, `serde_json` offers MIT or Apache-2.0, and `wat` offers MIT. This list covers only some dependencies and engineering risks. Before distribution, review all dependencies and required notices for the actual platforms, enabled features, runtimes, fonts, and packaging choices.

## Design recommendations and when to revisit them

1. **Keep the terminal independent of plugins.** When the registry is empty, pass input through, update the terminal, and draw the grid directly. Skip script event construction and worker startup. At registration, scope subscriptions by program, project, session, and event type. Build detailed payloads only for visible, enabled plugins. When background monitoring is essential, send only subscribed events.
2. **Use a declarative fast path.** The host handles precompiled text matching, hit regions, and widget tree validation. Plugins propose styles, layouts, and actions relative to the current content. For view updates that can be coalesced, let each worker keep only the view it is processing and the latest pending view. Release stale results immediately. Observers that require every event in order need a separate contract. If an observer cannot keep up, report the error and disable it while the underlying terminal continues running.
3. **Authorize sensitive actions separately.** Require distinct permissions for transforming input, reading terminal content, writing to the clipboard, and spawning subprocesses. Reloading or displaying old content may only produce a view. If a plugin’s input proposal fails, times out, or becomes stale after a view switch, keep the draft and ask the user to confirm it in the raw terminal. Never send input automatically as a fallback after a failed transformation. Raw keyboard input, replies to terminal queries, and sensitive confirmations must always have a way to bypass plugins.
4. **Separate trusted and untrusted code.** The Python Worker suits experiments with reviewed code. Python’s `-I`, resource limits, process group cleanup, parent-death signals, and timeouts still allow code to misuse the user’s privileges. Run untrusted extensions in a host with no secrets in its environment, network access, default filesystem access, or data from other sessions. The host should grant capabilities individually and restrict subprocesses. Keep automatic installation and execution of arbitrary plugins disabled until OS isolation and platform differences have been tested.
5. **Revisit runtime choices as workloads change.** If IPC or repeated transfers dominate real adapters, test coalescing, incremental updates, and binary payloads first. If trusted local automation is the main use case and on-demand process startup still disrupts interaction, try Lua. If expensive plugins spend most of their time on computation and need permission and CPU controls, compare Wasmtime or V8 against Wasmi on identical inputs. If plugins need to share a large JavaScript ecosystem, give each trust domain a shared process that the host can reclaim. Measure how far a crash in one plugin spreads. The current results offer too little evidence to commit to a permanent ABI, a JIT, or multiple parallel SDKs.

These microbenchmarks leave several questions open. How do garbage collection and allocator fragmentation affect memory over time? Where does RSS settle after repeated starts and stops? How fairly does the scheduler serve concurrent sessions? What happens with deliberately complex layouts? How much does isolation cost on macOS and Windows? For real model output, how much time goes to adapter logic and how much to UI layout?
