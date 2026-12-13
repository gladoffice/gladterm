use super::*;
use rules::{Effect, Link, Paragraph};
use serde_json::json;
use std::process::Command;

fn rule(text: &str, weight: u8, effect: Effect) -> Rule {
    Rule(text.into(), weight, effect)
}

fn decorate(text: &str, rules: &[Rule]) -> Paragraph {
    let mut reader = Reader::default();
    let mut run = |mode| {
        reader.reload(mode, rules).unwrap();
        reader.render(&[text.to_owned()]).unwrap().pop().unwrap()
    };
    let each = run(Mode::Each);
    let shared = run(Mode::Shared);
    assert_eq!(each, shared);
    assert_eq!(each, run(Mode::Grouped));
    shared
}

#[test]
fn guide_copy_matches_lens_and_passes_the_real_reader_validator() {
    let rules = [
        rule(
            "https://invisible-island.net/xterm/ctlseqs/ctlseqs.html",
            1,
            Copy,
        ),
        rule("https://docs.gtk.org/gtk3/class.TextView.html", 1, Copy),
        rule("# A shell", 1, Style("title")),
        rule("+ Parse", 1, Style("added")),
    ];
    let blocks: Vec<_> = include_str!("../../../tests/guide.txt")
        .lines()
        .map(|text| {
            let p = decorate(text, &rules);
            let links: Vec<_> = p
                .links
                .iter()
                .map(|l| [l.scalars.start, l.scalars.end])
                .collect();
            json!({"text": text, "style": p.style, "links": links})
        })
        .collect();
    let result = Command::new("/usr/bin/python3")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .args([
            "-B",
            "-c",
            r#"
import json, sys
from plugins.lens import paragraph
from ui.document import validate
blocks = json.loads(sys.argv[1])
validate(blocks)
assert blocks[0]["style"] == "title"
assert next(b for b in blocks if b["text"].startswith("+ "))["style"] == "added"
copies = []
for b in blocks:
    assert b["links"] == paragraph(b["text"])["links"]
    copies.extend(b["text"][s:e] for s, e in b["links"])
assert len(copies) == 2
"#,
        ])
        .arg(json!(blocks).to_string())
        .status()
        .unwrap();
    assert!(result.success());
}

#[test]
fn copy_keeps_whole_clusters_and_distinguishes_three_coordinates() {
    let text = "A中👩‍💻é🇫🇷 fin";
    let p = decorate(
        text,
        &[
            rule("👩", 9, Copy),
            rule("💻", 9, Copy),
            rule("e", 9, Copy),
            rule("🇫", 9, Style("removed")),
            rule("🇷", 9, Copy),
            rule("👩‍💻é", 1, Copy),
            rule("fin", 1, Copy),
        ],
    );
    assert_eq!(p.style, "body");
    assert_eq!(
        p.links,
        [
            Link {
                bytes: 4..18,
                scalars: 2..7,
                graphemes: 2..4
            },
            Link {
                bytes: 27..30,
                scalars: 10..13,
                graphemes: 6..9
            },
        ]
    );
    assert_eq!(&text[p.links[0].bytes.clone()], "👩‍💻é");
}

#[test]
fn stronger_copy_can_reveal_a_later_overlap_of_the_same_literal() {
    let text = "Xaaa";
    let p = decorate(text, &[rule("aa", 1, Copy), rule("Xa", 2, Copy)]);
    let copies: Vec<_> = p.links.iter().map(|l| &text[l.bytes.clone()]).collect();
    assert_eq!(copies, ["Xa", "aa"]);
}

#[test]
fn styles_and_buttons_compete_separately_and_ties_are_stable() {
    let text = "ABCDEF";
    let p = decorate(
        text,
        &[
            rule("ABC", 1, Copy),
            rule("A", 1, Copy),
            rule("AB", 1, Copy),
            rule("C", 2, Copy),
            rule("CD", 2, Copy),
            rule("DEF", 2, Copy),
            rule("EF", 1, Copy),
            rule("CD", 1, Copy),
            rule("CD", 1, Style("label")),
            rule("CD", 7, Style("added")),
            rule("CD", 7, Style("removed")),
            rule("A", 3, Style("code")),
        ],
    );
    let copies: Vec<_> = p.links.iter().map(|l| &text[l.bytes.clone()]).collect();
    assert_eq!(copies, ["AB", "CD", "EF"]);
    assert_eq!(p.style, "added");
}

#[test]
fn invalid_reload_keeps_previous_buttons_and_disable_removes_them() {
    let mut reader = Reader::default();
    let lines = ["old new".into()];
    reader
        .reload(Mode::Shared, &[rule("old", 0, Copy)])
        .unwrap();
    let error = reader
        .reload(Mode::Shared, &[rule("", 1, Copy)])
        .unwrap_err();
    assert!(error.contains("请填写文字"));
    assert_eq!(reader.render(&lines).unwrap()[0].links[0].bytes, 0..3);
    reader
        .reload(Mode::Shared, &[rule("new", 0, Copy)])
        .unwrap();
    assert_eq!(reader.render(&lines).unwrap()[0].links[0].bytes, 4..7);
    reader.reload(Mode::Shared, &[]).unwrap();
    assert!(reader.render(&lines).unwrap().is_empty());
}

#[test]
fn too_many_buttons_rejects_the_frame_then_the_next_frame_can_render() {
    let mut reader = Reader::default();
    reader.reload(Mode::Shared, &[rule("a", 0, Copy)]).unwrap();
    let lines = vec!["a".to_owned(); 65];
    assert!(reader.render(&lines).unwrap_err().contains("请减少 Copy"));
    assert_eq!(reader.render(&lines[..64]).unwrap().len(), 64);
}

#[test]
fn nested_matches_leave_one_whole_copy_per_paragraph() {
    let rules: Vec<_> = (1..=64)
        .map(|k| Rule("a".repeat(k), k as u8, Copy))
        .collect();
    let mut reader = Reader::default();
    reader.reload(Mode::Grouped, &rules).unwrap();
    let text = vec!["a".repeat(64), "a".repeat(7)];
    assert_eq!(reader.candidates(&text), 2080 + 28);
    let result = reader.render(&text).unwrap();
    for (p, s) in result.iter().zip(text) {
        assert_eq!(p.links.len(), 1);
        assert_eq!(p.links[0].bytes, 0..s.len());
    }
}
