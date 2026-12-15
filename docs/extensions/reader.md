# Reader plugins and JSON rules

[Extension guide](README.md) · [Launch adapters](startup.md) · [Chat](chat.md)

A Reader projects terminal text or structured records into a separate document. Buttons take space in the reflowed line. The terminal still owns its cell grid, VT cursor, mouse reporting and selection coordinates. A Reader action can edit a **local draft**. The host owns focus, IME composition, clipboard and paste confirmation. For the unmodified program use **F6**.

## Start with a screen

```sh
./gladterm open --plugin "$PWD/plugins/lens.lua" --rules "$PWD/plugins/guide.json" \
  -- bash --noprofile --norc -i
```

In the new shell run `cat tests/guide.txt`. Press **F6**, then **Copy** beside a URL or the Chinese text. In the draft enter `/upper hello` and choose **Transform**. The [Lua Reader](../../plugins/lens.lua) returns `HELLO` and the [rules](../../plugins/guide.json) add controls. The shell should still be waiting for input. Edit the explicitly loaded file and press **F5** in Reader to reload.

### Smallest useful Lua Reader

Save this as `notes.lua` and pass `--plugin "$PWD/notes.lua"`. On a screen refresh it displays visible text and counts nonempty lines. In a nonempty draft **Alt+1** turns text into a question.

```lua
function handle(event)
    if event.kind == "draft" then
        if event.action == "ask" then
            return {text = "Can you explain this?\n" .. event.text}
        end
        return {text = event.text}
    end
    assert(event.kind == "screen", "Use notes.lua without --events")
    local blocks = {{style = "title", text = ""}}
    for _, line in ipairs(event.lines) do
        if line ~= "" then
            blocks[#blocks + 1] = {style = "body", text = line}
        end
    end
    blocks[1].text = tostring(#blocks - 1) .. " nonempty lines"
    return {
        blocks = blocks, readonly = false,
        actions = {{id = "ask", label = "Explain"}}
    }
end
```

The example assumes a short viewport. Cap large projections to the limits below or choose a smaller subset, such as the most recent complete command. See the [Lua environment](README.md#lua-environment-and-trust), [table decoder](../../native-ui/src/lua.rs) and [host checks](../../native-ui/src/worker.rs).

## Requests and replies

Use dense Lua arrays starting at 1. **All offsets inside a document start at 0.** The same data maps to [Rust types](../../native-ui/plugin-api/src/lib.rs) and JSON. Return a table per request.

| `event.kind` | Payload | Reply |
|---|---|---|
| `screen` | `lines`, visible logical lines after VT parsing and soft-wrap joining | Complete `blocks` and boolean `readonly`. Optional `sections`, `actions`, `composer` |
| `draft` | `text` and optional `action` and `fields` | `{text = "…"}`, up to 65,536 **bytes** with no NUL |
| `events` | `initial` and `records` from a bound event log | Complete document as above, with [event restrictions](#event-files) |

Screen refreshes may repeat or coalesce. A viewport can start partway through a logical line, including during history scrolling. Do not trigger side effects from matching text. A switch of program inside the same PTY can expose different text to the active plugin. A manual screen Reader may pause when a program owns the mouse or uses the alternate screen.

### Document

- **Blocks** are ordered `{text, style, links?}` records. Each paragraph excludes NUL, CR, LF and U+2029. Split lines explicitly. Return at most 200 blocks and 65,536 Unicode scalar values across their text and all fact labels and values. Styles are `body`, `markdown`, `title`, `label`, `accent`, `code`, `added` and `removed`.
- **Read-only** hides editing, quotes and plugin actions. Copy remains available. A false value allows the host to consider editing. Watch mode, scroll position, a finished program and host input checks can still restrict it.
- **Sections** group consecutive blocks using a unique `id`, `title` up to 120 characters, `kind`, `start` and positive `count`. Keep groups ordered, in bounds and disjoint. Ungrouped paragraphs are valid. Kinds are `card`, `code`, `diff` and `activity`. Keep IDs stable for unchanged content. Changed cards can reopen and lose transient display state.
- **Activity** requires `state` of `pending`, `started`, `running`, `finished`, `failed`, `attention` or `unknown`. Supply integer `progress` from 0 to 100 only when measured. Finished indicates an observed end. No state grants input or approval.
- **Facts** on a section are an optional list of up to six `{label, value, wide?}` entries. Use unique labels up to 24 and values up to 160 characters. `wide = true` starts a full-width row. Include the underlying details in blocks for source copying.
- **Composer** takes `label` up to 32 characters, `placeholder` up to 120 and `rows` from 1 to 8. Optional booleans `monospace` and `side` default to false. Side placement uses the right column at a width of at least 1,040 logical pixels. Available space can limit height.
- **IDs** contain 1–32 ASCII letters, digits, hyphens or underscores. Captions, including titles and fact values, are nonblank single lines, counted in Unicode scalar values. Avoid controls, U+2028–U+202E and U+2066–U+2069.

For example, this is a document reply inside `handle`.

```lua
return {
    readonly = false,
    blocks = {
        {text = "Build **started**", style = "markdown"},
        {text = "工单#42", style = "body", links = {{2, 5}}}
    },
    sections = {{
        id = "build", title = "Build", start = 0, count = 2,
        kind = "activity", state = "running", progress = 60,
        facts = {{label = "Target", value = "linux"}}
    }},
    composer = {label = "Notes", placeholder = "Quote a line", rows = 4, side = true}
}
```

**Markdown** operates on individual paragraphs. It supports headings, emphasis, strikethrough, inline code, quotes and HTTP(S) links showing the target. HTML, images and ambiguous mappings can remain literal. Remote content is never fetched by rendering. Code sections infer language from titles such as `rust` or `main.rs`. Rust, Python, JavaScript and JSON get highlighting for blocks up to 32 KiB. Diff sections use `added` and `removed` for changes. Valid unified hunks can show line numbers and **Changes only**. Whole-card copy retains hidden context. Drag selection copies visible text without controls or line numbers. [Example layout](../images/native-rich-reader.png) · [Shell grouping example](../../plugins/commands.lua)

### Inline ranges

`links` holds up to **64 ranges across the whole document**, including later rules. A pair `{2, 5}` in Lua or `[2, 5]` in JSON puts a Copy button after `#42` in `工单#42`. An object can add an action to the same range.

```lua
local link = {start = 2, stop = 5, copy = true, id = "issue", label = "Ask"}
return {style = "body", text = "工单#42", links = {link}}
```

This fragment builds one block. Start is inclusive and stop exclusive, measured in **Unicode scalar values of the original returned paragraph**. Count the two Han characters once each. Lua's `string.find` returns byte positions, so convert offsets with `utf8.len` as in [inline.lua](../../plugins/inline.lua). Both ends must fall between complete graphemes. Never split a combining sequence, flag or joined emoji. Keep ranges nonempty, ordered, in bounds and disjoint. Markdown falls back to literal text if it cannot map an action reliably. Ranges have no reverse mapping to grid columns or hidden link targets.

## Actions and forms

Provide up to three top-level `actions`, and up to three more per section. Each has `id` and `label`, both unique in that group. Use 1–18 alphanumeric characters, hyphens, underscores or internal spaces for the label. The host reserves **Copy** inline, **Copy** and **Quote** on all sections, **Source** and **Preview** on card/activity sections and **Changes only** and **Show context** on diff sections, ignoring ASCII case.

| Trigger | `event.action` | `event.text` | Effect of the reply |
|---|---|---|---|
| Transform | absent | Current draft | Replaces the draft |
| Draft button or Alt+1 through Alt+3 | Button ID | Current draft | Replaces the draft |
| Section button | Button ID | Section body | Appends to the draft |
| Inline button | Button ID | Matched substring | Appends to the draft |

The request carries the action ID without a separate section ID. Use distinct IDs where behavior differs. Avoid overwriting a user's input with a stale reply. The host discards conflicting results when the draft changes or IME composition intervenes. Inline forms depend on the exact frame, so even another line changing can require reopening. Use a stable section for longer forms. [Draft example](../../plugins/review.lua) · [Inline example](../images/native-inline.png)

For inline or section buttons, attach optional `fields`. The host prompts for them before dispatch. `event.fields` exists only on explicit form submission.

```lua
local action = {
    id = "review", label = "Review",
    fields = {
        {kind = "choice", id = "focus", label = "Focus",
         options = {"Correctness", "Performance"}},
        {kind = "toggle", id = "tests", label = "Include tests", checked = true},
        {kind = "text", id = "notes", label = "Notes", placeholder = "Extra context"}
    }
}
```

Use up to six fields per action. IDs and labels are each unique in the form. Field labels are at most 24 characters. A choice has 2–6 distinct options of up to 24 characters, initially the first. A toggle defaults to false. A text field starts empty with an optional placeholder up to 100 characters. Multiline text across fields is limited to 8 KiB without NUL. Read `event.fields.focus` and `event.fields.notes` as strings and `event.fields.tests` as a boolean. Return `{text = ...}`. Empty `fields` means one click.

## JSON rules

Rules apply in file order after validating the Reader's output. Add multiple `--rules FILE` arguments or choose ordered files in Plugins. This is a complete rules file.

```json
[
  {"find":"XTerm control sequences","style":"accent"},
  {"find":"中文","copy":true},
  {"find":"Do not edit","readonly":true}
]
```

Each UTF-8 array file is limited to 64 KiB with at most 64 rules total. Each entry needs nonempty `find` and a style or at least one true flag. Unknown fields fail parsing. Matching is literal, case-sensitive, inside one paragraph and on grapheme boundaries. Unicode normalization is left to the producer. The first matching style wins for the whole paragraph. Copy skips overlapping ranges, giving existing links and earlier rules priority. A read-only match restricts the whole projection. No rule can relax host policy, receive a draft or send input. A malformed file or too many ranges fails the projection. Fix the file and press **F5**, or disable it via Plugins. See [rule implementation](../../native-ui/src/rules.rs).

## Foreground matching

In Linux **Match foreground app** mode an installed `PROGRAM.auto.lua` can take precedence over a built-in screen Reader. To try it, make a copy of [review.lua](../../plugins/review.lua) named `bash.auto.lua`, install that file, then open a Bash tab. Press **F6**, enter a draft and use **Alt+2** for an explanation template. To undo, remove `bash.auto.lua` and reload.

On opening, reloading or resuming Reader, matching uses the executable basename of the PTY foreground process group leader. Managed session events and explicit plugin selections take priority. For ordinary foreground matching the host looks for a local Lua file, then a built-in Claude or Codex projection, then Rust Lens. Watchers, exited programs and session event readers skip auto Lua. It never auto-starts Python or a standalone plugin. Wrappers, pipelines, SSH and tmux can expose only an outer process. A name match cannot prove application identity. Press **F5** to rematch after startup. Scripts already active can keep seeing later screen content.

## Event files

[Tasks](../../plugins/tasks.lua) folds records by task name. Create a detached Bash session and open a Reader for it from the launching shell.

```sh
d=$(mktemp -d)
printf '%s\n' '{"task":"Build","status":"running","progress":60,"detail":"Compiling"}' > "$d/build.jsonl"
sid=$(./gladterm open --detach -- bash --noprofile --norc -i)
./gladterm attach "${sid:?}" --rich --events "$d/build.jsonl" --plugin "$PWD/plugins/tasks.lua" &
viewer=$!
```

Once the card appears, run the following in the same launching shell. The card changes to **Passed**. Close the viewer before cleanup.

```sh
printf '%s\n' '{"task":"Build","status":"done","detail":"Passed"}' >> "$d/build.jsonl"
wait "$viewer"
./gladterm close "${sid:?}"
rm "$d/build.jsonl"
rmdir "$d"
```

The local file must already exist, with no final symlink. Append UTF-8 JSON objects, one per line, up to **1 MiB per file**. Only newline-terminated records are delivered. The initial batch has `initial = true` and can be empty. Later batches can contain several records. Reload, reattach and tab restoration replay history. Rebuild the document from records without repeating side effects. Linux file watching can detect replacement or observed truncation. It cannot catch every edit between reads. Treat malformed or oversized logs as a reason to return to the grid and repair the source.

An event Reader receives every logged field, with no `screen` or `draft` callback. Custom actions are unavailable. Manually bound logs use the host's default input area. A [launch adapter](startup.md#launch-adapters) can set the initial composer and opt into local templates and reviewed paste. Leaving Reader does not stop the writer.

## Rust and other processes

The built-in Rust Lens passes typed requests in memory. Lua uses the same model on the worker thread. For a trusted standalone executable use the local [gladterm-plugin crate](../../native-ui/plugin-api/src/lib.rs). Add it as a path dependency and follow [rust_lens.rs](../../native-ui/examples/rust_lens.rs). `serve(handle)` takes a handler returning `Result<Reply, String>`. Use `FieldValue::Text` and `FieldValue::Checked` for submitted inputs.

```toml
[dependencies]
gladterm-plugin = { path = "/path/to/gladterm/native-ui/plugin-api" }
```

```sh
./native-ui/build.sh --example rust_lens
./gladterm open --plugin "$PWD/native-ui/target/release/examples/rust_lens" \
  -- bash --noprofile --norc -i
```

Run `cat tests/guide.txt` and press **F6**. Try **Cite** beside an HTTPS URL. Rebuild after edits, then reload. To install this extensionless executable use `./gladterm plugin install --native native-ui/target/release/examples/rust_lens`. The `.lua` and `.py` suffixes select script hosts. An explicitly selected [Python example](../../plugins/lens.py) defines `handle(event)` returning a dictionary.

**Wire format for standalone executables.** Read UTF-8 JSON lines from stdin, one request in flight. Write and flush one line on stdout per request. Use `[null,reply]` for success or `["Actionable error",null]` for failure. For example, `{"kind":"screen","lines":["Hello"]}` can receive `[null,{"blocks":[{"text":"Hello","style":"title"}],"readonly":false}]`. Standard error is discarded. Limit each message including the newline to 1 MiB. The first exchange gets 1 second and subsequent exchanges 350 ms, excluding process creation and rule loading. A tab switch, close or reload ends the instance. Standalone programs can crash independently but run with desktop user permissions. [Plugin lifecycle test](../../native-ui/tests/plugins.py)
