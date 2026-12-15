# Phase 5 · A minimal interface for combining plugins

In GPUI, a Reader can use one [projection plugin](worker.md) and several JSON rule files at once. The plugin defines the document structure. The default is the built-in Rust implementation. Rules can only style existing text, add Copy buttons to it, or ask the Reader to hide the draft editor. In raw mode, GPUI keeps only the paths supplied on the command line. It neither reads nor scans rule files and runs no plugin processes or threads. The GTK reference client still uses a single script.

```sh
./native-ui/build.sh
./gladterm open --ui gpui --rules plugins/guide.json -- bash --noprofile --norc -i
```

Run `cat tests/guide.txt` in the terminal and press F6. Lens supplies the two URLs. The [separate rules](../plugins/guide.json) set the background of the XTerm paragraph and add a button for each of the Chinese and Greek text samples. The screenshot also shows the effects of the second file below.

[![Two rule files applied to the same Lens document](images/native-rules.png)](images/native-rules.png)

```json
[
  {"find":"XTerm","style":"removed"},
  {"find":"中文","readonly":true}
]
```

Save this as `extra.json` and add `--rules extra.json` to the launch options. Click the last Copy button to copy just `Ελληνικά` to the clipboard. Replace the contents of the second file with `[]` and press F5. The draft editor returns and the first file's rules still apply. Press F6 to return to the same terminal.

The test also reloaded a rule with an empty search string. The host returned to the original screen and blocked accidental input. Once the test corrected the rule, F6 reopened the Reader. [test_combine_and_reload_reader_rules_without_editing_bash](../native-ui/tests/flow.py) checks keystrokes, clipboard contents, and the result of a calculation in Bash.

## How rules work

- **Matching.** Each file must be a readable, regular UTF-8 file containing an ordered array. GPUI applies files in command-line order and rules in array order. It searches for nonempty, case-sensitive literals within each projected paragraph, without Unicode normalization. Matches cannot span paragraphs. Both ends must fall on extended grapheme cluster boundaries. GPUI enforces the same constraint on buttons from the original script to keep combining marks and ZWJ emoji intact.
- **Precedence.** The first matching rule with a `style` overrides the paragraph style. The script's Copy ranges take priority. GPUI then accepts nonoverlapping matches in order. A rejected match leaves later valid ranges available. If any rule requests read-only mode, the Reader honors it. Rules leave the source text, target URLs, underlying VT state, and input mode unchanged. They have no API for accessing the draft. **Never use a match to decide whether it is safe to submit.** Documents can arrive out of order or be stale, and projections can omit prompts.
- **Limits and reloading.** Each file can be up to 64 KiB, with up to 64 rules across all files. The [document limits](worker.md) allow 64 buttons in total. Invalid syntax or exceeding a limit causes the entire projection to fail. The UI never shows a partial result. F5 rebuilds the Reader plugin instance and the full rule set. F6 or a failure closes the instance and releases the parsed data. There is no persistent file watcher, shared state across sessions, or resident interpreter. Use the [Plugins panel](worker.md#manage-plugins-for-the-current-tab) to enable or disable rules individually. Reload manually after editing a file.
- **Timing and trust.** The UI updates only when a valid result arrives, so you may still see the previous frame. Draft review requires a projection of the latest screen version and no pending requests. Rules run on a worker thread separate from the PTY and UI. There is no fixed time limit for all inputs, particularly on slow file systems, with very long strings, or with many matches that fail the grapheme boundary check. F5 and F6 close the old communication channel but cannot interrupt arbitrary work in the host. Choose only trusted local files. Python still runs with your permissions. JSON rules load no code.

## Phase 5 benchmarks with the Python reference plugin

The [benchmark](../native-ui/examples/rule_cost.rs) exercises the actual client code in a release build, including the Worker, Lens, JSON input and output, and the [rule evaluator](../native-ui/src/rules.rs). The synthetic document has 40 lines of 100 code points each, with Chinese text and a unique marker on each line. Rule *i* looks for marker *i*, sets a style, and adds a button. Each round checks that evaluating rules alone and going through the plugin process produce identical results.

Each configuration used a fresh process, 40 warmup requests, and 300 samples. The table shows the first pass in order of increasing rule count (0 → 1 → 4 → 16 → 64). The benchmark ran on CPUs 10 and 11 of an i7-12700H with light background testing and variable clock speeds. Timings exclude the PTY, window layout, GPU work, and input handling. Each first-frame time is a single reading that includes process startup and rule loading. The zero-rule case still runs Lens. The plain grid skips this request entirely.

| Rules | Buttons | First frame (ms) | Rules alone, p50 / p95 (µs) | Including process round trip, p50 / p95 (µs) |
|---:|---:|---:|---:|---:|
| 0 | 0 | 22.22 | 0.0 / 0.1 | 136.1 / 145.8 |
| 1 | 1 | 28.98 | 2.9 / 3.0 | 140.4 / 149.6 |
| 4 | 4 | 28.84 | 10.7 / 11.3 | 147.8 / 157.7 |
| 16 | 16 | 28.75 | 45.2 / 48.3 | 190.1 / 202.8 |
| 64 | 40 | 28.66 | 164.8 / 175.5 | 312.4 / 327.2 |

On the return pass with 16, 4, 1, and 0 rules, round-trip p95 was 197.8, 158.0, 145.5, and 142.4 µs, respectively. A separate stress test matched nested strings ranging from 64 characters down to 1 against lines of 64 identical letters. The first implementation advanced one character after each rejected match. Evaluating rules over 40 lines took 11.49 / 12.42 ms at p50 / p95. When a match overlaps an occupied range, the search for that literal now jumps to the end of the range. The result still had 40 buttons, and the measured times fell to 0.76 / 1.26 ms. Clock speeds varied in both runs. The zero-rule round-trip p50 also fell from 172.7 to 136.1 µs, so the change alone cannot account for the entire improvement.

```sh
./native-ui/build.sh --example rule_cost
taskset -c 10,11 native-ui/target/release/examples/rule_cost plugins/lens.py
native-ui/tests/run.sh native-ui/tests/flow.py Flow.test_combine_and_reload_reader_rules_without_editing_bash
```

## Why we skipped a general middleware layer

| Experiment | Measurements | Decision and when to revisit it |
|---|---|---|
| [Python decorators in separate processes](../research/chain/README.md) | Chaining 8 processes and batching the same work in one process gave warm p95 times of 5.00 / 0.73 ms and total plugin process PSS of 51.6 / 6.5 MiB, respectively. Neither configuration delivered partial results when the second stage exited. | Use rules for simple effects. Start with one explicitly selected projection program for complex logic. Split it up only to isolate failures, assign different permissions, or preserve another plugin's state. Keep mutually untrusted code in separate interpreters. |
| [Individual and shared scans](../research/rules/README.md) | On a fixed sample, individual scans were faster for 1 and 4 plugins. Shared scans were faster for 16 and 64. Only 40 buttons survived out of 83,200 overlapping candidates. Collecting and sorting all candidates took 16.37 ms at p50, compared with 6.52 ms for grouping. | The current implementation scans each rule separately and skips occupied ranges. If real workloads use more rules and scanning takes a larger share of elapsed time, use real input to select a new scanner. Avoid collecting all candidates up front. |
| [Wasmi without imports](../research/isolation/README.md) | A budget of 10,000 fuel units stopped an infinite loop. Subsequent normal calls still worked. Data segments could initialize even with zero fuel. Validation and compilation cost extra. | Add this only when third-party code needs capabilities beyond declarative rules. First assess how the code runs in a low-privilege process, the total budget for loading it, and the cost of stopping it. Fuel limits or disabling WASI alone cannot establish that unknown plugins are safe to run. |
| [Lua, JS, Wasm, and serialization](../research/runtime/README.md) | Call counts, batching, and where data crosses boundaries all affect the ranking. | Keep the document contract language-neutral. Before maintaining multiple runtimes, establish that a single host and toolchain cannot meet the needs of real plugins. |

**Open work** includes fine-grained runtime permissions and revocation, communication between plugins, hot reloading multiple arbitrary scripts, registering arbitrary UI controls, and middleware that can modify the raw stream. The first two phases exposed [sequences split across chunks](../research/middleware/README.md) and hidden input state. Allowing arbitrary callbacks in protocol replies or on every PTY read would introduce more ways for the terminal to fail. The next priority is to collect real interactions that the current document format cannot express, then define stable identifiers, explicit actions, and accessibility semantics for common components.
