use super::*;
use crate::worker::paragraph;
use gladterm_plugin::{Link, Section};

#[test]
fn markdown_keeps_copy_ranges_after_unicode_and_nested_emphasis() {
    let source = "**中文🙂 *hello*** with `path` and [Guide](https://example.org/a)";
    let block = paragraph(source.into(), "markdown");
    let line = markdown::project(&block, Above::default()).unwrap();
    let shown = line.display.unwrap();
    assert_eq!(
        shown.text,
        "中文🙂 hello with path and Guide  https://example.org/a"
    );
    let (a, b) = shown.links[0].bounds();
    assert_eq!(
        shown.text.chars().skip(a).take(b - a).collect::<String>(),
        "https://example.org/a"
    );
    assert!(
        line.spans
            .iter()
            .any(|(r, ink)| &shown.text[r.clone()] == "hello"
                && matches!(
                    ink,
                    Ink::Inline(Emphasis {
                        bold: true,
                        italic: true,
                        ..
                    })
                ))
    );
    assert!(
        line.spans
            .iter()
            .any(|(r, ink)| &shown.text[r.clone()] == "path"
                && matches!(ink, Ink::Inline(Emphasis { code: true, .. })))
    );
    assert_eq!(block.text, source);
    // A line break by two spaces changes nothing else.
    let ended = markdown::project(
        &paragraph(format!("{source}  "), "markdown"),
        Above::default(),
    )
    .unwrap();
    assert_eq!(ended.display.unwrap().text, shown.text);
    assert!(
        markdown::project(
            &paragraph("snake_case  ".into(), "markdown"),
            Above::default()
        )
        .is_none()
    );
}

#[test]
fn markdown_copy_preserves_balanced_parentheses_and_adjacent_links() {
    let a = "https://example.org/Rust_(语言)";
    let b = "https://example.org/help?";
    let block = paragraph(format!("**[Rust]({a})**[帮助]({b})。"), "body");
    let line = markdown::project(&block, Above::default()).unwrap();
    let shown = line.display.unwrap();
    for text in [&block, &shown] {
        let urls: Vec<_> = text
            .links
            .iter()
            .map(|link| {
                let (i, j) = link.bounds();
                text.text.chars().skip(i).take(j - i).collect::<String>()
            })
            .collect();
        assert_eq!(urls, [a, b]);
    }
}

#[test]
fn unsupported_markdown_or_conflicting_copy_ranges_remain_literal() {
    for s in [
        "**unfinished",
        "![title](https://example.org/x)",
        "[hidden](file://example.test/tmp/x)",
        "[hidden](file:///tmp/%zz)",
        "    **indented**",
        "  **aligned**",
        "    - **literal**",
    ] {
        assert!(
            markdown::project(&paragraph(s.into(), "markdown"), Above::default()).is_none(),
            "{s}"
        );
    }
    let mut block = paragraph("**a** and b".into(), "markdown");
    block.links = vec![Link::Copy(0, 5)];
    assert!(markdown::project(&block, Above::default()).is_none());
    let mut block = paragraph("**a**\u{301}".into(), "markdown");
    block.links = vec![Link::Copy(2, 3)];
    assert!(markdown::project(&block, Above::default()).is_none());
}

#[test]
fn each_grammar_uses_byte_ranges_on_multilingual_source() {
    let mut syntax = syntax::Syntax::default();
    for (lang, text, key) in [
        ("rust", "fn 示例() -> u8 { 42 }", "42"),
        ("test.py", "def name(): return '你好'", "'你好'"),
        ("JS", "const value = '🙂';", "const"),
        ("json", r#"{"语言":42}"#, "42"),
    ] {
        let mut line = Line::default();
        syntax.paint(
            lang,
            &[paragraph(text.into(), "code")],
            std::slice::from_mut(&mut line),
        );
        let mut end = 0;
        for (r, _) in &line.spans {
            assert!(
                r.start >= end && text.is_char_boundary(r.start) && text.is_char_boundary(r.end)
            );
            end = r.end;
        }
        let token = text.find(key).unwrap();
        assert!(
            line.spans.iter().any(|(r, _)| r.contains(&token)),
            "{lang}: {:?}",
            line.spans
        );
    }
}

#[test]
fn fenced_card_syntax_crosses_lines_but_never_message_boundaries() {
    let card = |id: &str, start, count| Section {
        id: id.into(),
        title: "Response".into(),
        kind: SectionKind::Card,
        start,
        count,
    };
    let mut doc = Screen {
        blocks: ["```rust", "/* start", "中 **literal** */", "```"]
            .map(|s| paragraph(s.into(), "body"))
            .into(),
        sections: vec![card("a", 0, 2), card("b", 2, 2)],
        ..Default::default()
    };
    let mut painter = Painter::default();
    let lines = painter.chat(&doc);
    assert!(lines.iter().all(|l| l.gutter.is_none()));
    doc.sections = vec![card("a", 0, 4)];
    let lines = painter.chat(&doc);
    assert_eq!(lines[2].gutter, Some(Gutter::Code(2)));
    assert!(lines[2].display.is_none());
    assert_eq!(
        lines[2].spans,
        [(0..doc.blocks[2].text.len(), Ink::Comment)]
    );
}

#[test]
fn only_complete_hunks_get_numbers_and_grapheme_differences() {
    let blocks = [
        "@@ -8,2 +12,2 @@",
        " context",
        "-a👩‍💻z",
        "+a👩‍🎨z",
        "@@ -3,2 +2,2 @@",
        "-old",
        "+new",
    ]
    .map(|s| paragraph(s.into(), "code"));
    let mut lines: [Line; 7] = Default::default();
    diff::decorate(&blocks, &mut lines);
    assert_eq!(
        lines[1].gutter,
        Some(Gutter::Diff {
            old: Some(8),
            new: Some(12)
        })
    );
    assert_eq!(
        lines[2].gutter,
        Some(Gutter::Diff {
            old: Some(9),
            new: None
        })
    );
    assert_eq!(
        lines[3].gutter,
        Some(Gutter::Diff {
            old: None,
            new: Some(13)
        })
    );
    assert_eq!(&blocks[2].text[lines[2].spans[0].0.clone()], "👩‍💻");
    assert_eq!(&blocks[3].text[lines[3].spans[0].0.clone()], "👩‍🎨");
    assert!(lines[4..].iter().all(|l| l.gutter.is_none()));
    assert!(
        diff::hunk(
            &format!("@@ -{} +2 @@", usize::MAX),
            ["-a", "+b"].into_iter()
        )
        .is_none()
    );
}

#[test]
fn plain_and_unknown_language_paths_do_not_start_a_parser() {
    let mut painter = Painter::default();
    let block = paragraph("**keep this literal**".into(), "body");
    let mut lines = [Line::default()];
    painter.syntax.paint("unknown", &[block], &mut lines);
    painter
        .syntax
        .paint("rust", &[paragraph("x".repeat(32768), "code")], &mut lines);
    assert!(painter.syntax.parser.is_none());
    assert!(lines[0].spans.is_empty());
}

#[test]
fn same_card_repaints_when_grammar_or_a_preceding_line_changes() {
    let mut doc = Screen {
        blocks: ["/* comment", "fn run() {}", "*/"]
            .map(|s| paragraph(s.into(), "code"))
            .into(),
        sections: vec![Section {
            id: "one".into(),
            kind: SectionKind::Code,
            title: "rust".into(),
            start: 0,
            count: 3,
        }],
        ..Default::default()
    };
    let mut painter = Painter::default();
    let first = painter.chat(&doc);
    assert_eq!(painter.chat(&doc)[1].spans, first[1].spans);
    doc.blocks[0].text.clear();
    let next = painter.chat(&doc);
    assert!(next[1].spans.contains(&(0..2, Ink::Keyword)));
    doc.sections[0].title = "json".into();
    assert!(!painter.chat(&doc)[1].spans.contains(&(0..2, Ink::Keyword)));
}

#[test]
fn gfm_table_in_a_reply_preserves_non_table_rows_and_escaped_pipes() {
    let blocks = [
        "A table:",
        "",
        "| Name | Value |",
        "| --- | --- |",
        r"| 中文 | a\|b |",
        "",
        "```",
        "x | y",
        "---|---",
        "```",
    ]
    .map(|s| paragraph(s.into(), "body"));
    let mut lines = blocks.each_ref().map(|_| Line::default());
    markdown::tables(&blocks, &mut lines);
    assert_eq!(lines[2].display.as_ref().unwrap().text, "Name\tValue");
    assert_eq!(lines[4].display.as_ref().unwrap().text, "中文\ta|b");
    assert!(lines[0].display.is_none() && lines[7].display.is_none());
}

#[test]
fn chat_table_keeps_alignment_and_styles_at_displayed_byte_offsets() {
    use pulldown_cmark::Alignment::*;
    let source = "| **中文** | `path` | ~~old~~ |";
    let blocks = [
        "| Name | File | Change |",
        "| :--- | :---: | ---: |",
        source,
    ]
    .map(|s| paragraph(s.into(), "body"));
    let mut lines = blocks.each_ref().map(|_| Line::default());
    markdown::tables(&blocks, &mut lines);
    let line = &lines[2];
    let Some(Gutter::Table(columns, _)) = line.gutter else {
        panic!("no table")
    };
    assert_eq!(columns[..3], [Left, Center, Right]);
    let visible = &line.display.as_ref().unwrap().text;
    assert_eq!(visible, "中文\tpath\told");
    let marked: Vec<_> = line
        .spans
        .iter()
        .map(|(range, ink)| (&visible[range.clone()], *ink))
        .collect();
    assert!(matches!(
        marked.as_slice(),
        [
            ("中文", Ink::Inline(Emphasis { bold: true, .. })),
            ("path", Ink::Inline(Emphasis { code: true, .. })),
            ("old", Ink::Inline(Emphasis { strike: true, .. }))
        ]
    ));
    assert_eq!(blocks[2].text, source);
}

#[test]
fn quote_and_list_markers_do_not_replace_literal_symbols() {
    let source = "> - `☑`";
    let block = paragraph(source.into(), "markdown");
    let line = markdown::project(&block, Above::default()).unwrap();
    assert!(matches!(
        line.spans.as_slice(),
        [
            (_, Ink::Marker(Marker::Quote)),
            (_, Ink::Marker(Marker::Bullet)),
            (_, Ink::Inline(Emphasis { code: true, .. }))
        ]
    ));
    assert_eq!(&line.display.unwrap().text[line.spans[2].0.clone()], "☑");
    assert_eq!(block.text, source);
}

#[test]
fn task_markers_display_checked_state_without_changing_copy_source() {
    for (source, visible) in [
        ("- [x] **完成**", "☑  完成"),
        ("- [ ] **完成**", "☐  完成"),
        ("  - [x] **完成**", "  ☑  完成"),
        ("  2. [ ] **完成**", "  2.  ☐  完成"),
    ] {
        let block = paragraph(source.into(), "markdown");
        let line = markdown::project(&block, Above::default()).unwrap();
        let text = line.display.unwrap().text;
        assert_eq!(text, visible);
        let [.., task, done] = line.spans.as_slice() else {
            panic!("{source}")
        };
        assert_eq!(task.1, Ink::Marker(Marker::Task(source.contains("[x]"))));
        assert_eq!(&text[done.0.clone()], "完成");
        assert_eq!(block.text, source);
    }
}

#[test]
fn chat_patch_colors_fragments_but_only_numbers_complete_hunks() {
    let mut doc = transcript(1);
    doc.blocks = [
        "```diff",
        "--- a/file",
        "+++ b/file",
        "@@ -3 +8 @@",
        "-v1",
        "+v2",
        "```",
    ]
    .map(|s| paragraph(s.into(), "body"))
    .into();
    doc.sections[0].count = doc.blocks.len();
    let mut painter = Painter::default();
    let lines = painter.chat(&doc);
    assert_eq!(lines[1].gutter, Some(Gutter::Code(1)));
    assert_eq!(lines[2].gutter, Some(Gutter::Code(2)));
    assert_eq!(lines[3].gutter, Some(Gutter::Hunk));
    assert_eq!(
        lines[4].gutter,
        Some(Gutter::Diff {
            old: Some(3),
            new: None
        })
    );
    assert_eq!(
        lines[5].gutter,
        Some(Gutter::Diff {
            old: None,
            new: Some(8)
        })
    );
    let code: Vec<_> = lines.iter().map(|line| line.code).collect();
    assert_eq!(code, [false, true, true, true, true, true, false]);
    assert_eq!(lines[4].spans, [(2..3, Ink::Deleted)]);
    assert_eq!(lines[5].spans, [(2..3, Ink::Inserted)]);

    doc.blocks[0].text = "```patch".into();
    doc.blocks[3].text = "@@ -3,2 +8,2 @@".into();
    let lines = painter.chat(&doc);
    assert_eq!(
        lines[4].gutter,
        Some(Gutter::Patch {
            line: 4,
            added: false
        })
    );
    assert_eq!(
        lines[5].gutter,
        Some(Gutter::Patch {
            line: 5,
            added: true
        })
    );
    assert!(lines[4].spans.is_empty());
    doc.blocks[0].text = "```text".into();
    assert_eq!(painter.chat(&doc)[4].gutter, Some(Gutter::Code(4)));
}

fn message(source: &[&str]) -> Screen {
    let mut doc = transcript(1);
    doc.blocks = source
        .iter()
        .map(|s| paragraph((*s).into(), "body"))
        .collect();
    doc.sections[0].count = source.len();
    doc
}

// The text a full selection copies, as in the reader's selection.
fn copied(doc: &Screen) -> String {
    let lines = Painter::default().chat(doc);
    doc.blocks
        .iter()
        .enumerate()
        .map(|(i, b)| lines.get(i).and_then(|l| l.display.as_deref()).unwrap_or(b))
        .filter(|b| b.style != "separator")
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn any_commonmark_fence_keeps_its_code_literal_and_pairs_with_its_own_close() {
    for (open, close, label) in [
        (
            "```python title=\"app.py\"",
            "```",
            "python title=\"app.py\"",
        ),
        ("```rust,no_run", "```", "rust,no_run"),
        ("```{r}", "``` ", "{r}"),
        ("~~~", "~~~~", "Source"),
        ("~~~ `a`", "~~~", "`a`"),
        ("````md", "`````", "md"),
        ("  ```python", "   ```", "python"),
    ] {
        let doc = message(&[
            open,
            "def __init__(self)",
            "**x**",
            close,
            "then **bold**",
            "```",
            "a `b` _c_",
            "```",
        ]);
        assert_eq!(
            copied(&doc),
            format!("{label}\ndef __init__(self)\n**x**\n\nthen bold\nSource\na `b` _c_\n")
        );
        let lines = Painter::default().chat(&doc);
        assert_eq!(lines[2].gutter, Some(Gutter::Code(2)), "{open}");
        assert!(lines[4].gutter.is_none(), "{open}");
    }
    for (open, code) in [
        ("```rust,no_run", "fn main() {}"),
        ("```python title=\"app.py\"", "def __init__(self): pass"),
    ] {
        let lines = Painter::default().chat(&message(&[open, code, "```"]));
        assert!(lines[1].spans.iter().any(|s| s.1 == Ink::Keyword), "{open}");
    }
}

#[test]
fn shorter_other_and_labelled_fences_do_not_close_a_block() {
    let source = [
        "````md", "```py", "__a__", "```", "~~~~", "    ````", "````",
    ];
    assert_eq!(
        copied(&message(&source)),
        "md\n```py\n__a__\n```\n~~~~\n    ````\n"
    );
    // Backticks in the info string make this inline code, not a fence.
    assert_eq!(copied(&message(&["```a```", "**b**"])), "a\nb");
    assert_eq!(copied(&message(&["``", "**b**"])), "``\nb");
}

#[test]
fn streamed_fence_is_plain_code_until_it_closes() {
    let mut source = vec![
        "**a**",
        "```python title=x",
        "def __init__(self)",
        "~~~",
        "```py",
        "**b**",
    ];
    let code = "a\npython title=x\ndef __init__(self)\n~~~\n```py\n**b**";
    let doc = message(&source);
    assert_eq!(copied(&doc), code);
    let lines = Painter::default().chat(&doc);
    assert_eq!(lines[5].gutter, Some(Gutter::Code(4)));
    assert!(
        lines[2..]
            .iter()
            .all(|line| line.code && line.spans.is_empty())
    );
    // An own message shows what was typed.
    let mut own = doc.clone();
    own.sections[0].id = "user-0".into();
    assert_eq!(copied(&own), source.join("\n").replace("**a**", "a"));
    // Without a line of code there is nothing to show yet.
    assert_eq!(copied(&message(&source[..2])), "a\n```python title=x");

    source.push("```");
    let doc = message(&source);
    assert_eq!(copied(&doc), format!("{code}\n"));
    let lines = Painter::default().chat(&doc);
    assert_eq!(lines[5].gutter, Some(Gutter::Code(4)));
    assert!(lines[2].spans.iter().any(|span| span.1 == Ink::Keyword));
}

#[test]
fn fence_in_a_list_item_stays_literal_without_swallowing_the_next_text() {
    for [open, code, close] in [
        ["- ```python", "  def __init__(self)", "  ```"],
        ["10. ~~~", "def __init__(self)", "    ~~~"],
    ] {
        assert_eq!(
            copied(&message(&[open, code, close, "then **b**"])),
            format!("{open}\n{code}\n{close}\nthen b")
        );
    }
    // Markdown ends this item at the first unindented line.
    let doc = message(&[
        "- a",
        "  ```text",
        "| a | b |",
        "|---|---|",
        "| 1 | 2 |",
        "  ```",
    ]);
    assert_eq!(
        copied(&doc),
        "•  a\ntext\n| a | b |\n|---|---|\n| 1 | 2 |\n"
    );
}

#[test]
fn fence_in_a_quote_stays_literal_until_it_closes_or_the_quote_ends() {
    for (fenced, next, shown) in [
        (
            &[
                "> ```python",
                "> def __init__(self)",
                ">",
                "> > __b__",
                "> ```",
            ][..],
            "> **c**",
            "▎ c",
        ),
        (&["> ```", "> __a__"][..], "**c**", "c"),
        (&["> > ~~~", "> > __a__"][..], "> **c**", "▎ c"),
        (&["> - ```py", ">   __a__", ">   ```"][..], "> **c**", "▎ c"),
        (&["- > ```py", "  > __a__", "  > ```"][..], "**c**", "c"),
    ] {
        let code = fenced.join("\n");
        let doc = message(&[&["> **a**"][..], fenced, &[next]].concat());
        assert_eq!(copied(&doc), format!("▎ a\n{code}\n{shown}"));
        let lines = Painter::default().chat(&doc);
        assert!(
            lines[1..=fenced.len()]
                .iter()
                .all(|l| *l == Line::default())
        );
        // While streaming, the quote can still end with the message.
        assert_eq!(copied(&message(fenced)), code);
    }
}

#[test]
fn lines_after_a_cut_know_the_fence_they_are_in() {
    for (body, start, lines) in [
        ("```py\na\n```\nb", 0, 0),
        ("```py\na\n```\nb", 6, 2),
        ("```py\na\n```\nb", 8, 1),
        ("```py\na\n```\nb", 12, 0),
        ("```py\na", 6, 1),
        ("> ```\n> a\nb", 6, 1),
        // Cut inside an opener, a close and an ordinary line.
        ("```py\na\n```\nb", 3, 3),
        ("````\n```\n````\nb", 10, 1),
        ("a `x`\nb", 3, 0),
    ] {
        assert_eq!(carried(body, start), lines, "{body:?} at {start}");
    }
}

#[test]
fn link_definitions_in_lists_and_quotes_stay_literal() {
    for source in [
        "- [status]: passing",
        "1. [P1]: src/main.rs:12",
        "> [config]: ./config.toml",
        "> - [docs]: https://example.org/a",
        "- [ref]: <a> \"title\"",
    ] {
        let mut doc = message(&[source]);
        assert_eq!(copied(&doc), source);
        // The agent drops links past the document's budget.
        doc.blocks[0].links.clear();
        assert_eq!(copied(&doc), source);
    }
    assert_eq!(copied(&message(&["- [P1] **a**: b"])), "•  [P1] a: b");
}

#[test]
fn table_with_excess_cells_stays_literal() {
    let head = ["| Syntax | Meaning |", "| --- | --- |", "| `x` | y |"];
    for row in [
        "| `a | b` | pipes a into b |",
        "1 | 2 | 3",
        "| 1 | 2 | 3",
        r"| 1 \| 2 | 3 | 4 |",
    ] {
        let source = [&head[..], &[row, "", "**after**"]].concat();
        assert_eq!(
            copied(&message(&source)),
            source.join("\n").replace("**after**", "after")
        );
    }
    for (row, shown) in [
        (r"| `a \| b` | pipes |", "a | b\tpipes"),
        (r"1 \| 2 | 3", "1 | 2\t3"),
        ("| 1 | 2 |  ", "1\t2"),
        ("| 1 |", "1\t"),
        ("| <i\tid=\"x\">a</i> | b |", "<i id=\"x\">a</i>\tb"),
        (
            "| **a**<br>b<BR /> c | <kbd>x</kbd> |",
            "a\nb\n c\t<kbd>x</kbd>",
        ),
    ] {
        let source = [&head[..], &[row]].concat();
        assert_eq!(
            copied(&message(&source)),
            format!("Syntax\tMeaning\nx\ty\n{shown}")
        );
    }
}

#[test]
fn ordered_lists_keep_their_source_markers() {
    for (source, visible) in [
        ("3) item", "3)  item"),
        ("007. **item**", "007.  item"),
        ("  12) item", "  12)  item"),
        ("> 4) item", "▎ 4)  item"),
        ("- 5) item", "•  5)  item"),
    ] {
        let doc = message(&[source]);
        assert_eq!(copied(&doc), visible);
        // The number has a place of its own, so that long text wraps beside it.
        let lines = Painter::default().chat(&doc);
        let shown = &lines[0].display.as_ref().unwrap().text;
        let number = lines[0]
            .spans
            .iter()
            .find(|s| s.1 == Ink::Slot(Slot::Number));
        let number = &shown[number.unwrap().0.clone()];
        assert!(number.ends_with([' ']) && number.starts_with(|c: char| c.is_ascii_digit()));
    }
}

#[test]
fn nested_list_items_and_their_text_are_formatted_at_any_depth() {
    for (source, visible) in [
        (
            &["- a", "  - b", "    - **c**", "      more `d`"][..],
            "•  a\n  •  b\n    •  c\n      more d",
        ),
        (
            &["* a", "    * b", "        1. c", "            - [x] d"],
            "•  a\n    •  b\n        1.  c\n            ☑  d",
        ),
        (
            &["1. a", "", "   See `src/main.rs:2:5`.", "", "   - b"],
            "1.  a\n\n   See src/main.rs:2:5.\n\n   •  b",
        ),
        (
            &["- a", "\t- tab **item**", "\t\t- `c`", "\t  more **b**"],
            "•  a\n\t•  tab item\n\t\t•  c\n\t  more b",
        ),
        (
            &["1. a", "\t```", "\tsee ./src/", "\t```"],
            "1.  a\nSource\nsee ./src/\n",
        ),
        // Three spaces below a wide number.
        (
            &["10. a", "", "   See `b`.", "   - c", "", "   **d**"],
            "10.  a\n\n   See b.\n   •  c\n\n   d",
        ),
        // Text of an outer item ends the nested one. The code is its own.
        (
            &["- a", "  - b", "", "  c:", "", "      # d", "      e"],
            "•  a\n  •  b\n\n  c:\n\n      # d\n      e",
        ),
        // Code by its indentation, in the list and after it.
        (&["- a", "", "      **b**"], "•  a\n\n      **b**"),
        (
            &["- a", "", "text", "", "    - **b**"],
            "•  a\n\ntext\n\n    - **b**",
        ),
    ] {
        assert_eq!(copied(&message(source)), visible);
    }
    let doc = message(&["1. a", "", "   See `src/main.rs:2:5`."]);
    let lines = Painter::default().chat(&doc);
    assert_eq!(lines[2].display.as_ref().unwrap().links.len(), 1);
}

#[test]
fn text_of_an_item_stands_below_the_text_of_its_first_line() {
    let inset = |bullets, numbers| Some(Inset { bullets, numbers });
    let source = [
        ("- a", None),
        ("  - b", inset(1, 0)),
        ("    1. c", inset(2, 0)),
        ("       more", inset(2, 1)),
        ("", None),
        ("    more of b", inset(2, 0)),
        ("", None),
        ("  more of a", inset(1, 0)),
        ("text", None),
        ("  aligned", None),
        ("10. d", None),
        ("   more of d", inset(0, 1)),
        ("   - e", inset(0, 1)),
    ];
    let lines = Painter::default().chat(&message(&source.map(|(text, _)| text)));
    for (i, (text, inset)) in source.into_iter().enumerate() {
        let spans = lines.get(i).map_or(&[][..], |line| &line.spans);
        let found = match spans.first() {
            Some((range, Ink::Slot(Slot::Indent(inset)))) => {
                assert_eq!(range.end, text.len() - text.trim_start().len());
                Some(*inset)
            }
            _ => None,
        };
        assert_eq!(found, inset, "{text}");
    }
}

#[test]
fn a_fence_below_a_nested_item_is_a_code_block() {
    let source = [
        "- a",
        "  - b",
        "    ```rust",
        "    let **x** = 1;",
        "    ```",
        "  - **c**",
    ];
    let doc = message(&source);
    assert_eq!(copied(&doc), "•  a\n  •  b\nrust\nlet **x** = 1;\n\n  •  c");
    let lines = Painter::default().chat(&doc);
    assert_eq!(lines[3].gutter, Some(Gutter::Code(1)));
    // Its box starts at the text of the item.
    let inset = Inset {
        bullets: 2,
        numbers: 0,
    };
    assert!(lines[2..5].iter().all(|line| line.inset == inset));
    let (range, _) = &lines[3].spans[0];
    assert_eq!(
        &lines[3].display.as_ref().unwrap().text[range.clone()],
        "let"
    );
    let body = source.join("\n");
    let code = body.find("let").unwrap();
    assert_eq!(carried(&body, code), 2);
}

#[test]
fn a_rule_keeps_its_source_for_copying() {
    for source in ["---", "***", "___", "* * *", "- - -  ", "----------"] {
        let doc = message(&["a", "", source, "", "b"]);
        let line = &Painter::default().chat(&doc)[2];
        assert_eq!(line.spans, [(0..source.len(), Ink::Marker(Marker::Rule))]);
        assert_eq!(copied(&doc), format!("a\n\n{source}\n\nb"));
    }
    // Below other blocks and with other characters it is no underline.
    for source in ["- a\n---", "# a\n---", "a\n***", "```\na\n```\n---"] {
        let doc = message(&source.split('\n').collect::<Vec<_>>());
        let lines = Painter::default().chat(&doc);
        assert_eq!(
            lines.last().unwrap().spans,
            [(0..3, Ink::Marker(Marker::Rule))],
            "{source}"
        );
    }
    for source in ["--", "--- a", "-- -x"] {
        let doc = message(&[source]);
        let lines = Painter::default().chat(&doc);
        let spans = lines.first().map_or(&[][..], |l| &l.spans);
        assert!(!spans.iter().any(|s| s.1 == Ink::Marker(Marker::Rule)));
    }
}

#[test]
fn bold_text_can_touch_chinese_letters_with_its_punctuation() {
    for (source, visible) in [
        ("**注意：**中文", "注意：中文"),
        ("以及**“引号”**后面", "以及“引号”后面"),
        ("运行**`cargo test`**即可", "运行cargo test即可"),
        ("**（甲）**和**（乙）**", "（甲）和（乙）"),
        ("| a |\n|---|\n| **注意：**中文 |", "a\n注意：中文"),
        // These are no pairs, or not clearly.
        ("*（斜体）*中文", "*（斜体）*中文"),
        (
            "删除报告*.csv，保留报告*.pdf",
            "删除报告*.csv，保留报告*.pdf",
        ),
        ("看*.rs和*.ts，不看*.js", "看*.rs和*.ts，不看*.js"),
        ("检查**/*.ts，和**/*.js文件", "检查**/*.ts，和**/*.js文件"),
        ("**/*.ts：**重点**", "**/*.ts：重点"),
        ("计算2*3*4和a*b*c", "计算2*3*4和a*b*c"),
        (
            "*.rs,*.py, **/*.ts, src/**/*.js",
            "*.rs,*.py, **/*.ts, src/**/*.js",
        ),
        ("2*3*4 and a*b*c", "2*3*4 and a*b*c"),
        ("**.env**, **/etc/** and *x*.", ".env, /etc/ and x."),
        ("2 ** 3：**中文", "2 ** 3：**中文"),
        ("`**注意：**中文`", "**注意：**中文"),
        (r"\*\*注意：\*\*中文", "**注意：**中文"),
    ] {
        let source: Vec<_> = source.split('\n').collect();
        assert_eq!(copied(&message(&source)), visible);
    }
}

#[test]
fn links_that_touch_in_the_source_stand_apart() {
    let (web, file) = ("https://example.test", "/tmp/report.pdf");
    for (source, visible) in [
        (
            format!("[**Ü**]({web}){file} **b**"),
            format!("Ü  {web} {file} b"),
        ),
        (format!("<{web}><{web}/b>"), format!("{web} {web}/b")),
        (format!("`{file}`{file}"), format!("{file} {file}")),
        (format!("[a]({web}) {file}"), format!("a  {web} {file}")),
        (
            format!("| [Ü]({web}){file} **b** |\n|---|"),
            format!("Ü  {web} {file} b"),
        ),
    ] {
        let source: Vec<_> = source.split('\n').collect();
        let doc = message(&source);
        assert_eq!(copied(&doc), visible);
        let lines = Painter::default().chat(&doc);
        let shown = lines[0].display.as_ref().unwrap();
        assert_eq!(link_texts(shown).len(), 2, "{visible}");
        for text in link_texts(shown) {
            assert!(text.starts_with(web) || text == file, "{text}");
        }
        if visible.ends_with(" b") {
            let (bold, _) = lines[0].spans.last().unwrap();
            assert_eq!(&shown.text[bold.clone()], "b");
        }
    }
}

#[test]
fn an_address_with_hidden_characters_is_no_link() {
    for c in ['\u{202e}', '\u{200b}', '\u{2066}', '\u{61c}'] {
        let address = format!("https://a.test/{c}b");
        let plain = paragraph(format!("see {address}"), "body");
        assert!(plain.links.is_empty(), "{c:?}");
    }
    let near = paragraph("א \u{202e}https://b.test/tset.a".into(), "body");
    assert_eq!(link_texts(&near), ["https://b.test/tset.a"]);
}

#[test]
fn an_open_fence_ends_with_its_item() {
    let source = [
        "- Preview",
        "  ```sh",
        "  echo one",
        "",
        "- Publish",
        "  echo **two**",
    ];
    let doc = message(&source);
    assert_eq!(
        copied(&doc),
        "•  Preview\nsh\necho one\n\n•  Publish\n  echo two"
    );
    let code = |doc: &Screen| {
        let lines = Painter::default().chat(doc);
        lines.iter().filter(|line| line.code).count()
    };
    assert_eq!(code(&doc), 1);
    // The fence of the next item is another one.
    let more = [&source[..], &["  ```", "  echo three", "  ```"]].concat();
    assert_eq!(code(&message(&more)), 2);
    assert!(copied(&message(&more)).ends_with("echo two\nSource\necho three\n"));
    assert_eq!(code(&message(&["- a", "  ```sh", "  b", "c"])), 1);
    // A reply that is cut in the second item is no code.
    let body = source.join("\n");
    assert_eq!(carried(&body, body.find("echo one").unwrap()), 2);
    assert_eq!(carried(&body, body.find("echo **").unwrap()), 0);
}

#[test]
fn long_indentation_is_removed_in_one_pass() {
    let code = " ".repeat(60_000) + "x";
    let start = std::time::Instant::now();
    assert_eq!(unindent("  ```", &code).len(), code.len() - 2);
    assert!(start.elapsed().as_millis() < 500, "{:?}", start.elapsed());
}

#[test]
fn only_an_unknown_link_or_picture_stays_source() {
    for (source, visible, address) in [
        (
            "**a** [b](https://a.example/x \"The title\") `c`",
            "a b  https://a.example/x c",
            Some("https://a.example/x"),
        ),
        (
            "- [b](<https://a.example> 'it') c",
            "•  b  https://a.example c",
            Some("https://a.example"),
        ),
        ("- [b](#top) **c**", "•  [b](#top) c", None),
        (
            "[**b**](mailto:a@b.example) *c*",
            "[**b**](mailto:a@b.example) c",
            None,
        ),
        (
            "![b *d*](https://a.example/p.png) **c**",
            "![b *d*](https://a.example/p.png) c",
            Some("https://a.example/p.png"),
        ),
        // The address differs from what it opens, so all of it shows.
        (
            r"[b](https://a.example/\_x) **c**",
            r"[b](https://a.example/\_x) c",
            None,
        ),
        (
            "**a** [b](https://a.example \"x\\\"y\")",
            "a [b](https://a.example \"x\\\"y\")",
            Some("https://a.example"),
        ),
    ] {
        let doc = message(&[source]);
        assert_eq!(copied(&doc), visible);
        let lines = Painter::default().chat(&doc);
        let shown = link_texts(lines[0].display.as_ref().unwrap());
        if let Some(address) = address {
            assert_eq!(shown, [address], "{source}");
        }
    }
}

#[test]
fn html_in_a_line_stays_visible_beside_formatted_text() {
    for (source, visible) in [
        ("**Map** is a Map<String, `T`>", "Map is a Map<String, T>"),
        ("a <b>**tag**</b> c", "a <b>tag</b> c"),
        ("**a** <https://example.com>", "a https://example.com"),
        ("<https://example.com>", "https://example.com"),
        (
            "<https://a.example> <me@b.example>",
            "https://a.example me@b.example",
        ),
    ] {
        assert_eq!(copied(&message(&[source])), visible);
    }
}

#[test]
#[ignore = "manual timing"]
fn long_reply_cost() {
    use std::{hint::black_box, time::Instant};
    let part = [
        "## Step **one**",
        "",
        "Some **rich** text with `inline code` and `src/main.rs:2:5` in a sentence.",
        "- a bullet with enough words to fill most of a line in the window",
        "  - nested with a [link](https://example.com/a)",
        "1. numbered **注意：**中文",
        "",
        "```rust",
        "fn main() { println!(\"hello\"); }",
        "let x = 1;",
        "```",
        "",
        "| a | b |",
        "|---|---|",
        "| 1 | `2` |",
        "Plain text of an ordinary sentence without any marks at all.",
    ];
    let source: Vec<_> = part.iter().copied().cycle().take(2000).collect();
    let mut doc = message(&source);
    let mut painter = Painter::default();
    let mut times = Vec::new();
    for i in 0..60 {
        doc.blocks.last_mut().unwrap().text = format!("stream **{i}**");
        let start = Instant::now();
        black_box(painter.chat(&doc));
        times.push(start.elapsed().as_micros());
    }
    times.sort_unstable();
    println!("2,000 lines: p50 {} us p95 {} us", times[30], times[57]);
}

fn transcript(n: usize) -> Screen {
    let mut doc = Screen::default();
    for i in 0..n {
        let start = doc.blocks.len();
        doc.blocks.extend(
            [
                "## 你好",
                "Some **rich** text and `inline code`.",
                "| a | b |",
                "|---|---|",
                "| 1 | 2 |",
                "before",
                "after",
            ]
            .into_iter()
            .map(|s| paragraph(s.into(), "body")),
        );
        doc.sections.push(Section {
            id: format!("message-{i}"),
            title: "Assistant".into(),
            kind: SectionKind::Card,
            start,
            count: doc.blocks.len() - start,
        });
    }
    doc
}

fn uncached(painter: &mut Painter, doc: &Screen) -> Vec<Line> {
    let mut lines = painter.chat(doc);
    for section in &doc.sections {
        let range = section.start..section.start + section.count;
        markdown::tables(&doc.blocks[range.clone()], &mut lines[range]);
    }
    lines
}

#[test]
fn streamed_tail_and_evicted_cards_match_fresh_markdown() {
    let mut doc = transcript(4);
    let mut p = Painter::default();
    let mut fresh = Painter::default();
    assert_eq!(p.chat(&doc), uncached(&mut fresh, &doc));
    doc.blocks.last_mut().unwrap().text = "a **changed** reply".into();
    doc.blocks.remove(0);
    doc.sections[0].count -= 1;
    for section in doc.sections.iter_mut().skip(1) {
        section.start -= 1;
    }
    assert_eq!(p.chat(&doc), uncached(&mut fresh, &doc));
    p.chat(&Screen::default());
    assert!(p.messages.is_empty());
}

#[test]
#[ignore = "manual timing, run in release mode"]
fn chat_projection_cost() {
    use std::{hint::black_box, time::Instant};
    let mut doc = transcript(24);
    let mut p = Painter::default();
    let mut fresh = Painter::default();
    let mut samples = [Vec::new(), Vec::new()];
    for i in 0..410 {
        doc.blocks.last_mut().unwrap().text = format!("stream **{i}**");
        for j in [i % 2, (i + 1) % 2] {
            let start = Instant::now();
            let lines = if j == 0 {
                uncached(&mut fresh, &doc)
            } else {
                p.chat(&doc)
            };
            black_box(lines);
            if i >= 10 {
                samples[j].push(start.elapsed().as_nanos());
            }
        }
    }
    for (name, mut times) in ["reparse", "reuse"].into_iter().zip(samples) {
        times.sort_unstable();
        println!("{name}: p50 {} ns p95 {} ns", times[199], times[379]);
    }
}

fn link_texts(block: &Block) -> Vec<String> {
    block
        .links
        .iter()
        .map(|link| {
            let (a, b) = link.bounds();
            block.text.chars().skip(a).take(b - a).collect()
        })
        .collect()
}

#[test]
fn chat_paths_distinguish_locations_from_prose_and_uris() {
    use crate::worker::links::chat_path;
    for (text, path, line, col) in [
        ("./", "./", 1, 0),
        ("../", "../", 1, 0),
        ("~/", "~/", 1, 0),
        ("./build", "./build", 1, 0),
        ("../Read me.md", "../Read me.md", 1, 0),
        ("~/My Files/a.txt", "~/My Files/a.txt", 1, 0),
        ("/tmp", "/tmp", 1, 0),
        ("/tmp/logs/", "/tmp/logs/", 1, 0),
        ("/etc/hosts", "/etc/hosts", 1, 0),
        ("src/模块.rs:12:3", "src/模块.rs", 12, 2),
        ("src/模块.rs:12", "src/模块.rs", 12, 0),
        ("src/模块.rs#L1-L5", "src/模块.rs", 1, 0),
        ("README.md", "README.md", 1, 0),
        ("Makefile:8", "Makefile", 8, 0),
    ] {
        assert_eq!(chat_path(text), Some((path, line, col)), "{text}");
    }
    for word in [
        "and/or",
        "read/write",
        "3/5",
        "2026/12/21",
        "1.2.3",
        "...",
        "/model",
        "a / b",
        "example.com",
        "127.0.0.1:8000",
        "ssh://example.org/src/main.rs",
        "file:///tmp/x",
        "https://example.org/a.rs:2",
        "src/file.rs:0",
        "src/file.rs:4:0",
        "src/file.rs#L5-L4",
        "src/file.rs#L0",
        "src/file.rs?key",
        "src/file.rs:3:2:1",
        "src/file.rs.",
        "~/foo/:7",
        "src/a\nb.rs",
        "src/\u{202e}a.rs",
    ] {
        assert!(chat_path(word).is_none(), "{word}");
    }
    use crate::worker::archive;
    for path in ["backup.zip", "/tmp/data-2.tar.gz", "dist/OLD.7Z"] {
        assert!(chat_path(path).is_some() && archive(path), "{path}");
    }
    for path in ["src/main.rs", "zip", "data.zip.txt", "report.pdf"] {
        assert!(!archive(path), "{path}");
    }
}

#[test]
fn chat_links_copy_exact_paths_and_urls_after_markdown_projection() {
    let source = "🙂 **README.md**、`src/中文.rs:12:3`, “~/My Files/test.txt” and [source](src/main.rs#L1-L5)。";
    let block = paragraph(source.into(), "body");
    let shown = markdown::project(&block, Above::default())
        .unwrap()
        .display
        .unwrap();
    for b in [&block, &shown] {
        assert_eq!(
            link_texts(b),
            [
                "README.md",
                "src/中文.rs:12:3",
                "~/My Files/test.txt",
                "src/main.rs#L1-L5"
            ]
        );
    }
    assert_eq!(
        shown.text,
        "🙂 README.md、src/中文.rs:12:3, “~/My Files/test.txt” and source  src/main.rs#L1-L5。"
    );
    assert_eq!(block.text, source);
    let source = "See [file](<src/my file.rs:3>) and `./logs/latest build`";
    let block = paragraph(source.into(), "body");
    let shown = markdown::project(&block, Above::default())
        .unwrap()
        .display
        .unwrap();
    assert_eq!(
        link_texts(&shown),
        ["src/my file.rs:3", "./logs/latest build"]
    );
}

#[test]
fn file_addresses_name_local_files_only() {
    use crate::worker::chat_file;
    // The path behind `file://` and the path of this system.
    let root = if cfg!(windows) { "/C:" } else { "" };
    let drive = root.trim_start_matches('/');
    for (path, file, line, column) in [
        ("/home/ada/page.html", "/home/ada/page.html", 1, 0),
        ("/home/ada/", "/home/ada/", 1, 0),
        ("/model", "/model", 1, 0),
        ("/src/main.rs:12", "/src/main.rs", 12, 0),
        ("/src/main.rs:12:4", "/src/main.rs", 12, 3),
        ("/src/main.rs#L12", "/src/main.rs", 12, 0),
        ("/a%20b/%E6%96%87.md#L3", "/a b/文.md", 3, 0),
        ("/文档/报告.md", "/文档/报告.md", 1, 0),
        ("/100%25.txt", "/100%.txt", 1, 0),
        ("/C%23/a.cs:3", "/C#/a.cs", 3, 0),
        ("/a=b.txt", "/a=b.txt", 1, 0),
    ] {
        for host in ["", "localhost"] {
            let address = format!("file://{host}{root}{path}");
            let (found, l, c) = chat_file(&address).expect(&address);
            assert_eq!(
                (&*found, l, c),
                (&*format!("{drive}{file}"), line, column),
                "{address}"
            );
        }
    }
    for path in [
        "/a%zz.txt",
        "/a%2",
        "/a%",
        "/a%+1.txt",
        "/%ff.txt",
        "/a%00.txt",
        "/a%0Ab.txt",
        "/%E2%80%AEa.txt",
        "/a%E2%80%8B.txt",
        "/a\u{200b}.txt",
        "/a\u{feff}b.txt",
        "/a%E2%81%A0.txt",
        "/%E3%85%A4a.txt",
        "/a.rs:3:2:1",
        "/a.rs:0",
        "/a.html#part",
        "/a.html?x",
        "/a/:7",
        "/%2Fserver/a.txt",
        "/",
    ] {
        let address = format!("file://{root}{path}");
        assert!(chat_file(&address).is_none(), "{address}");
    }
    for address in [
        "file://example.test/tmp/a.txt",
        "file://localhost.example.test/tmp/a.txt",
        "file://localhost:80/tmp/a.txt",
        "file://ada@localhost/tmp/a.txt",
        "file://127.0.0.1/tmp/a.txt",
        "file:////server/share/a.txt",
        "file://tmp",
        "file://",
        "file:/tmp/a.txt",
        "ftp:///tmp/a.txt",
    ] {
        assert!(chat_file(address).is_none(), "{address}");
    }
    #[cfg(windows)]
    for address in [
        "file:///tmp/a.txt",
        "file:///C:a.txt",
        "file:///C:/a.txt%3Ab",
        "file:///C:/a%5Cb.txt",
    ] {
        assert!(chat_file(address).is_none(), "{address}");
    }
    #[cfg(unix)]
    for (address, path) in [
        ("file:///a.rs%3A12", "/a.rs:12"),
        ("file:///a%23L1", "/a#L1"),
        ("file:///Why%3F", "/Why?"),
    ] {
        assert_eq!(chat_file(address), Some((path.into(), 1, 0)));
    }
    #[cfg(windows)]
    assert_eq!(chat_file("file:///c%3A/a.rs:2").unwrap().0, "c:/a.rs");
}

#[cfg(unix)]
#[test]
fn file_addresses_are_links_in_text_lists_and_tables() {
    for (text, links) in [
        (
            "See file:///tmp/a.html, or (file:///tmp/b%20c.rs:12:4).",
            &["file:///tmp/a.html", "file:///tmp/b%20c.rs:12:4"][..],
        ),
        (
            "src/a.rs file://localhost/tmp/b.rs#L2 https://example.org/c",
            &[
                "src/a.rs",
                "file://localhost/tmp/b.rs#L2",
                "https://example.org/c",
            ],
        ),
        ("打开file:///tmp/a.html。", &["file:///tmp/a.html"]),
        ("`file:///tmp/我的 报告.md`", &["file:///tmp/我的 报告.md"]),
        ("\"file:///tmp/报告.md\"", &["file:///tmp/报告.md"]),
        ("<file:///tmp/报告.md>", &["file:///tmp/报告.md"]),
        ("**file:///tmp/a.md**", &["file:///tmp/a.md"]),
        ("|file:///tmp/a.md|b.md|", &["file:///tmp/a.md", "b.md"]),
        ("file:///tmp/a.md，然后", &["file:///tmp/a.md"]),
        ("**file:///tmp/a.md**查看", &["file:///tmp/a.md"]),
        // The name may go on.
        ("file:///etc/hosts备份.txt", &[]),
        ("file:///etc/hosts.备份", &[]),
        ("file:///etc/hosts(备份).txt", &[]),
        ("file:///etc/hosts를", &[]),
        ("file:///etc/hostsのコピー", &[]),
        ("file:///etc/hosts\u{200b} b.md", &["b.md"]),
        // No part of any other address is a link.
        ("file:///tmp/项目/src/main.rs b.md", &["b.md"]),
        ("file://example.test/项目/src/main.rs b.md", &["b.md"]),
        ("file:///tmp/a%zz/src/main.rs", &[]),
        ("profile:///tmp/a.md", &[]),
        ("file://", &[]),
    ] {
        assert_eq!(link_texts(&paragraph(text.into(), "body")), links, "{text}");
    }
    for (source, shown, address) in [
        (
            "[Try the questions](file:///home/ada/page-1.html)",
            "Try the questions  file:///home/ada/page-1.html",
            "file:///home/ada/page-1.html",
        ),
        (
            "- **[报告](file:///home/ada/%E6%96%87.md:3)**。",
            "•  报告  file:///home/ada/%E6%96%87.md:3。",
            "file:///home/ada/%E6%96%87.md:3",
        ),
        (
            "1. [a](<file:///home/ada/我的 (1).md>) b",
            "1.  a  file:///home/ada/我的 (1).md b",
            "file:///home/ada/我的 (1).md",
        ),
    ] {
        let block = paragraph(source.into(), "body");
        assert_eq!(link_texts(&block), [address]);
        let display = markdown::project(&block, Above::default())
            .unwrap()
            .display
            .unwrap();
        assert_eq!(display.text, shown);
        assert_eq!(link_texts(&display), [address]);
    }
    let doc = message(&[
        "| File | Note |",
        "|---|---|",
        "| [页](file:///tmp/%E6%96%87.html) | file:///tmp/a.rs:3 |",
        "| <file:///tmp/b.md> | [c](<file:///tmp/c d.md>) |",
    ]);
    let lines = Painter::default().chat(&doc);
    let row = |i: usize| lines[i].display.as_ref().unwrap();
    assert_eq!(
        row(2).text,
        "页  file:///tmp/%E6%96%87.html\tfile:///tmp/a.rs:3"
    );
    assert_eq!(
        link_texts(row(2)),
        ["file:///tmp/%E6%96%87.html", "file:///tmp/a.rs:3"]
    );
    assert_eq!(
        link_texts(row(3)),
        ["file:///tmp/b.md", "file:///tmp/c d.md"]
    );
}

#[test]
fn plain_chat_links_exclude_delimiters_and_do_not_split_url_paths() {
    let text = "到 https://example.org/src/a.rs?goto=src/file.rs#L5。See (https://example.org/Rust_(language)), 'src/my file.ts', \"/tmp/a b.rs\" and ../notes.txt!";
    let block = paragraph(text.into(), "body");
    assert_eq!(
        link_texts(&block),
        [
            "https://example.org/src/a.rs?goto=src/file.rs#L5",
            "https://example.org/Rust_(language)",
            "src/my file.ts",
            "/tmp/a b.rs",
            "../notes.txt",
        ]
    );
    assert_eq!(block.text, text);
}

#[test]
fn chinese_text_ends_paths_and_urls() {
    for (text, links) in [
        ("请先更新README.md。然后：", &["README.md"][..]),
        ("“请先更新README.md”", &["README.md"]),
        (
            "从示例的assets/icons/取logo-v2.png（共3个：",
            &["assets/icons/", "logo-v2.png"],
        ),
        (
            "错误在src/main.rs:12里，見/tmp/a.rsです",
            &["src/main.rs:12", "/tmp/a.rs"],
        ),
        ("파일src/main.rs를", &["src/main.rs"]),
        (
            "解压data-2.tar.gz和backup.zip",
            &["data-2.tar.gz", "backup.zip"],
        ),
        (
            "打开https://example.org/a?b=1查看",
            &["https://example.org/a?b=1"],
        ),
        (
            "`报告.md`和“~/文档/报告.md”",
            &["报告.md", "~/文档/报告.md"],
        ),
        ("`https://example.org/中文`", &["https://example.org/中文"]),
        ("<https://example.org/中文>", &["https://example.org/中文"]),
        (
            "[a](https://example.org/中文)",
            &["https://example.org/中文"],
        ),
        ("/home/user/项目/src/main.rs", &["/home/user/"]),
        (
            "https://example.org/docs(中文说明)",
            &["https://example.org/docs"],
        ),
    ] {
        assert_eq!(link_texts(&paragraph(text.into(), "body")), links, "{text}");
    }
}

#[test]
fn table_links_follow_displayed_cells_after_markdown_projection() {
    let blocks = [
        "| File | URL |",
        "| --- | --- |",
        "| `src/main.rs:5` | https://example.test/ |",
    ]
    .map(|s| paragraph(s.into(), "body"));
    let mut lines = blocks.each_ref().map(|_| Line::default());
    markdown::tables(&blocks, &mut lines);
    let shown = lines[2].display.as_ref().unwrap();
    let targets: Vec<_> = shown
        .links
        .iter()
        .map(|link| {
            let (start, end) = link.bounds();
            &shown.text[start..end]
        })
        .collect();
    assert_eq!(targets, ["src/main.rs:5", "https://example.test/"]);
}

#[test]
fn markdown_tables_keep_web_addresses_visible_in_their_own_column() {
    let doc = message(&[
        "| 名称 | URL | 分类 |",
        "|---|---|---|",
        "| 百度 | https://www.baidu.com | 搜索 |",
        "| **GitHub** | [repo](https://github.com) | 开发 |",
        "| OpenAI | <https://openai.com> | 人工智能 |",
    ]);
    let lines = Painter::default().chat(&doc);
    let Some(Gutter::Table(_, widths)) = lines[0].gutter else {
        panic!("no table")
    };
    assert!(widths[1] > widths[0]);
    for (i, url) in [
        "https://www.baidu.com",
        "https://github.com",
        "https://openai.com",
    ]
    .into_iter()
    .enumerate()
    {
        let row = &lines[i + 2];
        assert_eq!(row.gutter, lines[0].gutter);
        let b = row.display.as_ref().unwrap();
        assert_eq!(link_texts(b), [url]);
        assert_eq!(b.text.split('\t').count(), 3);
    }
}

#[test]
fn the_address_of_a_markdown_link_stays_whole_with_chinese_names() {
    for (source, target) in [
        ("[source](./项目/src/main.rs)", "./项目/src/main.rs"),
        ("见[源码](项目/src/main.rs:3)。", "项目/src/main.rs:3"),
        ("[a](./b(1)/说明.md)", "./b(1)/说明.md"),
        ("[a](<src/docs/项目/main.rs>)", "src/docs/项目/main.rs"),
    ] {
        let block = paragraph(source.into(), "body");
        assert_eq!(link_texts(&block), [target]);
        let shown = markdown::project(&block, Above::default())
            .unwrap()
            .display
            .unwrap();
        assert_eq!(link_texts(&shown), [target]);
    }
    // Chat shows the source of a link with a title.
    let block = paragraph("[a](src/项目/main.rs \"标题\")".into(), "body");
    assert_eq!(link_texts(&block), ["src/项目/main.rs"]);
    let doc = message(&[
        "| File | URL |",
        "|---|---|",
        "| [源码](./项目/a.rs) | [docs](https://example.org/中文) |",
        "| `文档/a.md` | <https://example.org/中文> 中文 |",
        "| a \\| b | `https://example.org/中文` |",
        "|| https://example.org/中文 |",
        "| [docs](https://example.org/中文) | <span title=\"logo.png\">x</span> |",
        "| [docs](https://example.org/中文) | `a\\|b.md` |",
    ]);
    let lines = Painter::default().chat(&doc);
    let links = |i: usize| link_texts(lines[i].display.as_ref().unwrap());
    assert_eq!(links(2), ["./项目/a.rs", "https://example.org/中文"]);
    assert_eq!(links(3), ["文档/a.md", "https://example.org/中文"]);
    assert_eq!(links(4), ["https://example.org/中文"]);
    assert_eq!(links(5), ["https://example.org/"]);
    assert_eq!(links(6), ["https://example.org/中文", "logo.png"]);
    assert_eq!(links(7)[0], "https://example.org/中文");
}

#[test]
fn a_prompt_looks_the_same_from_the_window_and_from_the_worker() {
    let mut doc = message(&[
        "# Plan",
        "- **one** `two`",
        "",
        "```sh",
        "ls",
        "```",
        "| a |",
        "|---|",
        "| b |",
    ]);
    doc.sections[0].id = "user-0".into();
    let text: Vec<_> = doc.blocks.iter().map(|b| b.text.as_str()).collect();
    let (_, lines): (Vec<_>, Vec<_>) = super::prompt(&text.join("\n")).into_iter().unzip();
    assert_eq!(lines, Painter::default().chat(&doc));
    assert_eq!(lines[0].display.as_ref().unwrap().text, "Plan");
    assert!(lines[4].code && matches!(lines[8].gutter, Some(Gutter::Table(..))));
}

#[test]
fn a_carriage_return_ends_a_line_of_a_prompt() {
    let lines = super::prompt("**a**\r> b\r\nc\0");
    let texts: Vec<_> = lines.iter().map(|(block, _)| &*block.text).collect();
    assert_eq!(texts, ["**a**", "> b", "c "]);
    for (_, line) in lines {
        let marker = |(_, ink): &(_, Ink)| matches!(ink, Ink::Marker(_));
        assert!(!line.spans.iter().skip(1).any(marker));
    }
}

#[test]
fn typed_text_without_markdown_stays_as_it_is() {
    for text in [
        "",
        "a * b and 2 * 3",
        "#1 is open",
        "snake_case_name in a_b_c",
        "<tag> and <a href=\"x\">",
        "    indented\n\tif x:\n  two",
        "several   spaces  ",
        "~/path ~/other",
        "rm *.log *.txt",
        "2026-01-01 10:00:00 [INFO] a | b -> c_d",
        "┌──┐\n│ a│\n└──┘",
        "a\n---\n===",
        "中文\nhttps://example.org/a_b",
        // This fence never ends.
        "```sh\nls",
    ] {
        let lines = super::prompt(text);
        assert!(
            lines.iter().all(|(_, line)| *line == Line::default()),
            "{text}"
        );
        let shown: Vec<_> = lines.iter().map(|(block, _)| &*block.text).collect();
        assert_eq!(shown.join("\n"), text);
    }
}
