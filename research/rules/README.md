# Can plugins share a single text scan?

**Yes, especially when there are many rules and few overlapping matches.** We generated paragraph styles and Copy ranges from the same text. Searching for each literal separately was faster with 1 or 4 plugins. A shared Aho–Corasick scan was faster with 16 or 64. With 64 plugins and 5 buttons, median time per screen fell from 331 µs to 86 µs. With many nested ranges, sorting can consume all the time saved by scanning.

Start with literal rules, compile them at load time, and release them when the plugin is disabled. Rule length, duplication, and line width all affect the crossover point, so hold off on choosing a fixed plugin count for switching strategies.

## How a match becomes a button

The [current API](../../docs/worker.md) loads one trusted script per Reader. In this [standalone experiment](src/rules.rs), each plugin declares a literal, a priority, and one effect per rule. The matcher joins soft-wrapped rows into visible logical lines. It preserves the original text and produces one paragraph style and a set of Copy ranges for each line. It merges matches without running individual scripts.

- The per-rule matcher caches one `memmem::Finder` per literal. The shared matcher scans each line with a single Aho–Corasick automaton. Both keep overlapping occurrences of the same literal. In `Xaaa`, a higher-priority `Xa` takes the start of the first `aa`, leaving the last `aa` available to copy. A non-overlapping iterator would miss the second button.
- At compile time, both matchers merge rules with the same literal and effect type. The highest priority wins, with ties going to the first declaration. Paragraph styles and Copy ranges compete separately. Matches rank by descending priority, then earliest start, latest end, and declaration order. The first valid match sets the style. Copy keeps whole, non-overlapping ranges in rank order, allows adjacent ranges, then sorts them into text order. A single high-priority rule can override several lower-priority rules. Priorities never add up.
- Only lines with matches need a grapheme boundary table. The matcher counts Unicode scalars one extended grapheme cluster at a time, recording the UTF-8 byte offset, scalar index, and grapheme index at each boundary. It discards matches that start or end inside a cluster to avoid copying text outside the match. In `A中👩‍💻é🇫🇷 fin`, the half-open ranges for `👩‍💻é` are `4..18` in bytes, `2..7` in scalars, and `2..4` in graphemes. Reader uses scalar indices for `links`. None of these units represents terminal columns.
- Reloading replaces the old table only after the new one builds successfully. An empty literal triggers an error identifying the rule and asking the user to enter text or remove the rule. The old table remains usable. An empty list disables matching entirely, so the next call returns an empty result immediately. If a screen would have more than 64 buttons, the matcher rejects that result, asks the user to narrow the matches, and frees the temporary ranges when the call returns.

These declarations cannot capture regex groups, strip trailing punctuation from URLs, match across lines, edit the original text, or transform drafts. Features such as the theme selector in the retired [Lens](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/plugins/lens.py) plugin needed a script. The experiment left the plugin protocol, registration, and application window unchanged. If integrated, the host should [validate the entire document](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/ui/document.py) as the original client did, checking paragraph count, text, styles, and button limits. Clicking a button should copy only the currently visible text. Merging duplicate rules works because their effects are purely visual. Events that require individual plugin notifications must remain separate.

## Full-screen results

The [benchmark](src/main.rs) generates one `ISS-NN` Copy rule and one `TAG-NN` paragraph style rule per plugin. Each screen contains 40 lines of 100 scalars (111 bytes) each, including Chinese characters, combining accents, and ZWJ emoji. The case with no matches uses the same prefixes with the number 99. Sparse input matches one issue and one tag every eight lines, yielding 10 candidates and 5 buttons. Dense input matches one issue and ten tags per line, yielding 440 candidates and 40 buttons. Candidate counts stay constant as the plugin count changes.

Full-screen timings cover matching, collecting candidates, mapping graphemes, resolving conflicts, and building and dropping the result. The per-rule and standard shared matchers sort all candidates on each line together. The last column groups candidates by priority before sorting each group. Each cell gives **p50 / p95 in µs**.

| Plugins | Matches | Per rule | Shared | Shared, grouped by priority |
| --- | --- | ---: | ---: | ---: |
| 1 | None | 11.14 / 12.40 | 42.80 / 46.08 | 42.80 / 52.81 |
| 1 | Sparse | 36.06 / 44.43 | 69.99 / 80.72 | 68.40 / 81.93 |
| 1 | Dense | 209.07 / 311.44 | 244.89 / 366.41 | 266.87 / 389.75 |
| 4 | None | 39.17 / 42.74 | 51.74 / 64.72 | 50.87 / 62.27 |
| 4 | Sparse | 65.45 / 75.24 | 77.46 / 89.82 | 78.25 / 98.82 |
| 4 | Dense | 276.60 / 327.04 | 314.94 / 372.49 | 314.67 / 374.17 |
| 16 | None | 96.51 / 112.05 | 39.36 / 43.55 | 38.75 / 43.02 |
| 16 | Sparse | 64.76 / 128.45 | 36.09 / 71.63 | 37.37 / 71.53 |
| 16 | Dense | 297.09 / 364.69 | 277.34 / 321.54 | 277.91 / 325.33 |
| 64 | None | 300.97 / 332.50 | 58.12 / 77.60 | 57.88 / 63.09 |
| 64 | Sparse | 331.18 / 370.04 | 86.10 / 103.58 | 93.30 / 110.59 |
| 64 | Dense | 396.10 / 720.41 | 228.54 / 401.87 | 256.74 / 453.26 |

### When matches overlap heavily

In a separate test, each of 64 plugins declared a Copy rule matching a run of `a` characters, from 1 to 64 in length. Longer runs had higher priority. Each line contained 64 copies of `a` followed by 36 spaces. Across 40 lines, 83,200 candidates produced just 40 buttons. Times below are in **milliseconds**.

| Strategy | Scan and collect only, p50 / p95 | Full screen, p50 / p95 |
| --- | ---: | ---: |
| Per rule | 7.42 / 14.56 | 8.99 / 16.49 |
| Shared | 3.76 / 6.65 | 16.37 / 32.09 |
| Shared, grouped by priority | Same shared scan | 6.52 / 12.17 |

The per-rule matcher orders rules by priority at compile time. Each `Finder` emits hits in ascending order of start position. For this input, the collected matches were already sorted. The shared scan interleaves priorities as it advances through the text, making the full-line sort more expensive. Grouping restores order within each priority here, but allocating groups and moving candidates also raised the time for ordinary dense input with 64 plugins from 229 µs to 257 µs. Consider grouping if nested literals dominate real workloads. Rules with equal priority still compete within their group.

**The button limit leaves the number of candidates unbounded.** The experiment reuses candidate and group storage within a frame and releases it on return. It places no limit on rule input size or intermediate matches. Before accepting external rules, assess the resource cost of long logical lines and large rule sets so sorting cannot block keyboard input or crowd out rendering. Even a shared scan may exceed the time available for one frame.

## Replacing and disabling rules

The table gives **p50 / p95 in µs**. Replacement recompiles the same rules and releases the old table. Disabling replaces the existing table with an empty list. Both shared sorting strategies compile rules the same way.

| Plugins | Replace per rule | Replace shared | Disable per rule | Disable shared |
| --- | ---: | ---: | ---: | ---: |
| 1 | 0.80 / 0.93 | 83.05 / 97.27 | 0.12 / 0.12 | 0.41 / 0.51 |
| 4 | 8.43 / 8.96 | 133.17 / 150.58 | 0.59 / 0.70 | 1.04 / 1.45 |
| 16 | 27.01 / 29.99 | 191.71 / 210.26 | 2.67 / 3.10 | 3.05 / 3.54 |
| 64 | 95.94 / 113.94 | 304.13 / 326.39 | 9.77 / 10.57 | 0.57 / 0.74 |

With matching disabled, 1,000 calls on a prebuilt dense screen took 40.39 / 46.34 µs in total, including the measurement loop and optimization barriers. Teardown timings cover only the in-process tables and actions. They exclude UI document destruction, script exit, and the allocator returning pages to the system.

## Reproducing and interpreting the results

Run from the repository root. Adjust the CPU number for your machine.

```bash
cd research/rules
export CARGO_TARGET_DIR=../../target/rules
cargo test --locked -j2
cargo clippy --locked -j2 --all-targets -- -D warnings
cargo build --release --locked -j2
taskset -c 4 ../../target/rules/release/reader-rules
```

Among the [7 tests](src/tests.rs), `guide_styles_and_copies_the_expected_ranges` registers two known URLs from the repository's [sample file](../../tests/guide.txt) as literals and checks the exact ranges and paragraph styles. The [original test](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/rules/src/tests.rs) also compared the ranges with Lens and ran the GTK Reader validator. Both are retired. Before timing each case, the benchmark compares candidate counts and complete results across all three strategies. They share the same conflict resolution logic, so the unit tests also specify exact expected slices.

We ran a release build on an i7-12700H, Linux x86_64, Rust 1.94.0, pinned to CPU 4. Each case used 32 warm-up rounds and 128 measured rounds, with nearest-rank p50 and p95. The scan comparison alternated execution order each round. The full-screen comparison rotated through all three strategies. Timings used prebuilt synthetic data and excluded the PTY, serialization, interprocess communication, layout, and GPU work. Other tasks ran concurrently and CPU frequency varied. Spot readings at the start and end of the three-way run were about 0.80 and 0.70 GHz. Frequency also changed between input groups, which may explain why the median with 16 plugins was lower for sparse input than for no matches.

Before adding grouping, the first two-way run started at about 2.50 GHz and ended at 2.30 GHz. With 64 plugins, the per-rule matcher took a median of 117.52, 133.59, and 242.84 µs per screen for no matches, sparse matches, and dense matches respectively. The shared scan took 22.62, 35.13, and 136.97 µs. Nested matches took 4.35 and 9.89 ms respectively. The same strategy won each case in both runs, but absolute timings varied widely. Compare strategies interleaved within the same case first.
