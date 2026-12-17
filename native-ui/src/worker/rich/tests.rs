use super::*;
use crate::worker::lens::paragraph;
use gladterm_plugin::{Link, Section};

#[test]
fn markdown_keeps_copy_ranges_after_unicode_and_nested_emphasis() {
    let source = "**中文🙂 *hello*** with `path` and [Guide](https://example.org/a)";
    let block = paragraph(source.into(), "markdown");
    let line = markdown::project(&block).unwrap();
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
}

#[test]
fn markdown_moves_an_inline_action_only_with_its_entire_literal() {
    let mut block = paragraph("**中文** and #13".into(), "markdown");
    block.links =
        serde_json::from_str(r#"[{"start":11,"stop":14,"id":"issue","label":"Ask","copy":true}]"#)
            .unwrap();
    let shown = markdown::project(&block).unwrap().display.unwrap();
    let link = &shown.links[0];
    assert_eq!(link.bounds(), (7, 10));
    assert!(link.copies());
    assert_eq!(link.action(), block.links[0].action());
    block.text = "**中文** and *a*".into();
    assert!(markdown::project(&block).is_none());
}

#[test]
fn markdown_copy_preserves_balanced_parentheses_and_adjacent_links() {
    let a = "https://example.org/Rust_(语言)";
    let b = "https://example.org/help?";
    let block = paragraph(format!("**[Rust]({a})**[帮助]({b})。"), "body");
    let line = markdown::project(&block).unwrap();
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
        "[hidden](file:///tmp/x)",
        "a <b>**tag**</b>",
        "    **indented**",
        "  **aligned**",
        "    - **literal**",
    ] {
        assert!(
            markdown::project(&paragraph(s.into(), "markdown")).is_none(),
            "{s}"
        );
    }
    let mut block = paragraph("**a** and b".into(), "markdown");
    block.links = vec![Link::Copy(0, 5)];
    assert!(markdown::project(&block).is_none());
    let mut block = paragraph("**a**\u{301}".into(), "markdown");
    block.links = vec![Link::Copy(2, 3)];
    assert!(markdown::project(&block).is_none());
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
        facts: vec![],
        actions: vec![],
    };
    let mut doc = Screen {
        blocks: ["```rust", "/* start", "中 **literal** */", "```"]
            .map(|s| paragraph(s.into(), "body"))
            .into(),
        sections: vec![card("a", 0, 2), card("b", 2, 2)],
        ..Default::default()
    };
    let mut painter = Painter::default();
    let lines = painter.render(&doc, true);
    assert!(lines.iter().all(|l| l.gutter.is_none()));
    doc.sections = vec![card("a", 0, 4)];
    let lines = painter.render(&doc, true);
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
    assert!(
        painter
            .render(
                &Screen {
                    blocks: vec![block.clone()],
                    ..Default::default()
                },
                false
            )
            .is_empty()
    );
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
            facts: vec![],
            actions: vec![],
        }],
        ..Default::default()
    };
    let mut painter = Painter::default();
    let first = painter.render(&doc, true);
    assert_eq!(painter.render(&doc, true)[1].spans, first[1].spans);
    doc.blocks[0].text.clear();
    let next = painter.render(&doc, true);
    assert!(next[1].spans.contains(&(0..2, Ink::Keyword)));
    doc.sections[0].title = "json".into();
    assert!(
        !painter.render(&doc, true)[1]
            .spans
            .contains(&(0..2, Ink::Keyword))
    );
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
    let Some(Gutter::Table(columns)) = line.gutter else {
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
    let line = markdown::project(&block).unwrap();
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
        let line = markdown::project(&block).unwrap();
        let text = line.display.unwrap().text;
        assert_eq!(text, visible);
        assert_eq!(
            line.spans[0].1,
            Ink::Marker(Marker::Task(source.contains("[x]")))
        );
        assert_eq!(&text[line.spans[1].0.clone()], "完成");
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
fn streamed_fence_is_literal_until_it_closes() {
    let mut source = vec![
        "**a**",
        "```python title=x",
        "def __init__(self)",
        "~~~",
        "```py",
        "**b**",
    ];
    assert_eq!(
        copied(&message(&source)),
        source.join("\n").replace("**a**", "a")
    );
    source.push("```");
    let doc = message(&source);
    assert_eq!(
        copied(&doc),
        "a\npython title=x\ndef __init__(self)\n~~~\n```py\n**b**\n"
    );
    assert_eq!(
        Painter::default().chat(&doc)[5].gutter,
        Some(Gutter::Code(4))
    );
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
        assert_eq!(copied(&message(&[source])), visible);
    }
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
            facts: vec![],
            actions: vec![],
        });
    }
    doc
}

fn uncached(painter: &mut Painter, doc: &Screen) -> Vec<Line> {
    let mut lines = painter.render(doc, true);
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
