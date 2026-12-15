# Can Wasmi isolate a paragraph styling plugin?

**Keep declarative matching and trusted Workers for now.** The [sample](warning.wat) only checks whether a paragraph starts with `! `, which the host can do itself. Reserve Wasmi for read-only, stateless rules that genuinely need programmable logic. Wasmi stopped the infinite loop in this experiment and denied extra memory. Loading, compilation, instantiation, and the total cost of running a batch of plugins still need separate limits. This experiment ran independently of GladTerm, without a real PTY or GUI.

## Reproducing the experiment

Run these commands from the repository root. This experiment shares a local Cargo source cache with the [runtime experiment](../runtime/README.md). If the cache is empty, first fetch the dependencies in the lockfile in an environment that allows downloads.

```sh
export CARGO_TARGET_DIR="$PWD/target/wasm-test"
cd research/isolation
cargo run --offline --locked --release -j2
cargo test --offline --locked --release -j2
cargo fmt --check
cargo clippy --offline --locked --release --all-targets -j2 -- -D warnings
```

The [program](src/main.rs) uses `wat` 1.264.0 solely to convert fixed samples in this directory to binary. It has no interface for loading arbitrary paths or network resources. Wasmi 2.0.6 runs with validation enabled and its built-in WAT loader and memory64 disabled. The host copies a complete UTF-8 paragraph to offset 0 in guest linear memory and passes the byte count to `style(i32) -> i32`. It always displays the original text and accepts only two styles, plain (0) and warning (1). The program prints the following lines.

```text
异常插件 [Plain] ? 触发循环
样式插件已停用，请修复后重新启用（all fuel consumed by WebAssembly）
独立插件 [Warning] ! 磁盘空间不足 🙂
停用后 [Plain] ! 磁盘空间不足 🙂
重新启用 [Warning] ! 磁盘空间不足 🙂
```

When the faulty sample sees `?`, it sets a flag and enters a loop. On failure, the host drops that plugin’s `Module` and dedicated `Engine`. Re-enabling the same bytecode restores the warning style for input that avoids the loop. Another `?` exhausts the budget again. Reusing the bytecode here tests whether the host cleared the plugin’s state.

## What the tests established

All [nine tests](src/tests.rs) call Wasmi directly.

| Stage | Test | Result and implications |
|---|---|---|
| Loading | Limit the binary to 32 KiB before compilation. Use `EnforcedLimits::strict()` and `Eager`. Supply raw WAT and an oversized binary. | The validator rejected the WAT. The host rejected the oversized binary before it reached the engine. The bytes were already in host memory, so the cost of reading from disk remains untested. |
| Imports | Declare one unused import at a time, covering a WASI clock function, memory, a table, and a global. | The `Module::imports()` check rejected all four. An empty `Linker` also rejected all four in a control run that skipped this check. Import checks happen after compilation and cannot protect that stage. |
| Initialization | Disable the start function. In a control run, allow it and set 10,000 units of fuel before instantiation. | Compilation rejected a looping start function under the normal configuration. The control hit `OutOfFuel` during instantiation. With zero fuel and no start function, instantiation still wrote the active data segment `abc` and the host could write the paragraph. Only calling a function that returned a constant triggered `OutOfFuel`. |
| Resources | Allow each `Store` one instance, one 64 KiB linear memory, and zero tables. Limit call depth to 64 and the value stack to 64 KiB. | Requesting two initial pages or one table failed at instantiation. Growing memory by one page at runtime triggered `GrowthOperationLimited`. Recursion triggered `StackOverflow`. The host explicitly enables `trap_on_grow_failure` so failed growth interrupts the plugin. |
| Requests | Try Chinese text, emoji, empty and short paragraphs, exactly one page, and one byte over. | Only the `! ` prefix triggered a warning. The host kept the entire oversized paragraph unchanged, skipped that call, and processed the next paragraph. |
| Failures | Test a loop, an out-of-bounds read, `unreachable`, resource limits, and a return value of 42. | The host preserved the paragraph and disabled the faulty plugin. A separate healthy plugin processed the next paragraph. An unknown return value could not extend the set of styles the host accepts. |
| Data retention | Pass `12345!` and then `1` to the same module, deliberately inspecting offset 5. | The second call could no longer read the old `!`. The host creates and drops a `Store` and instance for every paragraph, even on success. Reusing linear memory and overwriting only the input prefix would leave stale bytes behind. |

### Fuel budget and latency

Each call used the same 89 B warning module, the same paragraph (`! 磁盘空间不足 🙂`), a fresh `Store`, and 10,000 units of fuel. Wasmi’s default `LazyTranslation` consumed **171** units on the first call and **10** on the second. With `Eager`, both calls consumed **10**. The sample uses `Eager` to keep translation costs out of the first call. Validation and precompilation finish before the host creates a `Store`, so fuel cannot impose a wall-clock deadline on either step.

The benchmark ran on Linux x86_64 with an i7-12700H and a Rust 1.94.0 release build. CPU frequency varied on the shared machine, and other workloads ran concurrently. After 10 warm-up rounds, the benchmark ran 100 rounds in sequence and calculated nearest-rank percentiles for each column of wall-clock times in microseconds. Each round enabled the faulty plugin in advance, timed the four steps below in order, then verified both warning styles and the `OutOfFuel` trap.

| Step | p50 µs | p95 µs |
|---|---:|---:|
| Enable the healthy plugin, including `Engine` creation, validation, precompilation, and import checks | 17.353 | 19.461 |
| Process its first paragraph, including a fresh `Store`, instantiation, copying, execution, result checks, and instance cleanup | 8.185 | 8.633 |
| Trigger the faulty plugin’s loop, exhaust 10,000 units of fuel, and disable it | 54.062 | 55.936 |
| Process the next paragraph with the healthy plugin, starting the timer after the faulty call returns | 8.148 | 8.514 |

The healthy plugin returned the correct result in all 100 rounds. The synchronous path still waits for the faulty call to finish. The last row excludes that wait. Timings also exclude process creation, IPC, WAT conversion, error display, and layout. The small difference between the first and next paragraphs gives little evidence of a speedup. This single example cannot establish a fixed conversion from fuel to elapsed time.

## When to enable Wasmi

1. Add a runtime only for a real read-only use case that declarative rules cannot express. Each plugin must work on one paragraph in isolation and return a value for the host to interpret. This contract excludes writing to a PTY, reading other sessions, and granting authorization on the user’s behalf. Paragraphs can contain secrets, so get user authorization before passing them to a plugin. Even a choice between two styles can convey information through color or mislead the user.
2. Before loading unknown modules, move reading, validation, compilation, and execution into a process that can be terminated independently of the session service and UI. Check its permissions, environment, file access, and network access. Test whole-process memory and wall-clock limits, cleanup after timeouts, and whether the original terminal remains usable. Zero imports restrict only explicit guest calls into the host. This experiment did not verify OS-level isolation. The 64 KiB cap covers linear memory alone and excludes code, the engine, the allocator, and other host objects.
3. Measure queueing and input latency for the whole batch using realistic paragraph lengths, update rates, and concurrent plugins. Provide cancellation and cleanup for the entire workload. Keep declarative rules and trusted Workers if recreating instances, isolating processes, or waiting for failures pushes terminal interaction latency over the target. If a use case needs state across paragraphs, reassess authorization scope and lifetime. This experiment cannot settle that design choice.
