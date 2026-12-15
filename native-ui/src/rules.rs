//! Optional, ordered decorations on the projected document. Rules have no
//! callback, no draft input and no way to name a PTY operation.
use crate::worker::Block;
use gladterm_plugin::Link;
use serde::Deserialize;
use std::{fs::File, io::Read, os::unix::fs::OpenOptionsExt};
use unicode_segmentation::UnicodeSegmentation;

pub fn valid_style(style: &str) -> bool {
    matches!(
        style,
        "body" | "markdown" | "title" | "label" | "accent" | "code" | "added" | "removed"
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    find: String,
    style: Option<String>,
    #[serde(default)]
    copy: bool,
    #[serde(default)]
    readonly: bool,
}

pub fn parse(json: &str) -> anyhow::Result<Vec<Rule>> {
    let entries: Vec<Rule> = serde_json::from_str(json)?;
    for rule in &entries {
        anyhow::ensure!(!rule.find.is_empty(), "Use a nonempty literal in find");
        anyhow::ensure!(
            rule.style.as_deref().is_none_or(valid_style),
            "Unknown Reader style"
        );
        anyhow::ensure!(
            rule.copy || rule.readonly || rule.style.is_some(),
            "Specify copy, readonly or style"
        );
    }
    anyhow::ensure!(entries.len() <= 64, "Reduce Reader rules to 64 in total");
    Ok(entries)
}

pub fn load(paths: &[String]) -> Result<Vec<Rule>, String> {
    let mut rules = Vec::new();
    for path in paths {
        let read = || -> anyhow::Result<Vec<Rule>> {
            let mut json = String::new();
            let file = File::options()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(path)?;
            anyhow::ensure!(file.metadata()?.is_file(), "Choose a regular JSON file");
            file.take(65537).read_to_string(&mut json)?;
            anyhow::ensure!(json.len() <= 65536, "Shorten this rules file to 64 KiB");
            parse(&json)
        };
        rules.extend(read().map_err(|e| format!("{path}: {e}"))?);
        if rules.len() > 64 {
            return Err("Reduce Reader rules to 64 in total".into());
        }
    }
    Ok(rules)
}

// Copy buttons separate shaped spans. A Unicode scalar boundary can be
// inside a user-visible grapheme (accents, flags, emoji ZWJ sequences).
pub fn boundaries(text: &str) -> Vec<(usize, usize)> {
    let mut edges = vec![(0, 0)];
    let mut pos = 0;
    for (i, cluster) in text.grapheme_indices(true) {
        pos += cluster.chars().count();
        edges.push((i + cluster.len(), pos));
    }
    edges
}

pub fn apply(rules: &[Rule], blocks: &mut [Block], readonly: &mut bool) -> Result<(), String> {
    if rules.is_empty() {
        return Ok(());
    }
    let mut buttons = blocks.iter().map(|b| b.links.len()).sum::<usize>();
    for block in blocks {
        let mut styled = false;
        let mut edges = None;
        for rule in rules {
            let mut from = 0;
            while let Some(offset) = block.text[from..].find(&rule.find) {
                let left = from + offset;
                let right = left + rule.find.len();
                let edges = edges.get_or_insert_with(|| boundaries(&block.text));
                let at = |i| {
                    edges
                        .binary_search_by_key(&i, |p| p.0)
                        .ok()
                        .map(|index| edges[index].1)
                };
                let (Some(a), Some(b)) = (at(left), at(right)) else {
                    // A later occurrence may start inside this byte range.
                    from = edges[edges.partition_point(|p| p.0 <= left)].0;
                    continue;
                };
                *readonly |= rule.readonly;
                if !styled && let Some(style) = &rule.style {
                    block.style.clone_from(style);
                    styled = true;
                }
                if !rule.copy {
                    break;
                }
                if let Some((_, end)) = block
                    .links
                    .iter()
                    .map(Link::bounds)
                    .find(|&(s, e)| a < e && s < b)
                {
                    // Any later occurrence of this literal starting before
                    // the conflicting link ends would still intersect it.
                    from = edges[edges.partition_point(|p| p.1 < end)].0;
                } else {
                    buttons += 1;
                    if buttons > 64 {
                        return Err("More than 64 inline ranges. Narrow your rules.".into());
                    }
                    block.links.push(Link::Copy(a, b));
                    from = right;
                }
            }
        }
        block.links.sort_unstable_by_key(Link::bounds);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn render(text: &str, links: Vec<Link>, json: &str) -> Result<(Block, bool), String> {
        let rules: Vec<Rule> = serde_json::from_str(json).unwrap();
        let mut block = Block {
            text: text.to_owned(),
            style: "body".into(),
            links,
        };
        let mut lock = false;
        apply(&rules, std::slice::from_mut(&mut block), &mut lock)?;
        Ok((block, lock))
    }
    #[test]
    fn earlier_style_and_existing_links_win_but_all_locks_apply() {
        let rules = r#"[
            {"find":"aa","style":"accent","copy":true},
            {"find":"a","style":"removed","readonly":true}
        ]"#;
        let (block, lock) = render("aaa", vec![Link::Copy(0, 1)], rules).unwrap();
        assert_eq!(block.links, [Link::Copy(0, 1), Link::Copy(1, 3)]);
        assert_eq!(block.style, "accent");
        assert!(lock);
    }
    #[test]
    fn fragments_of_graphemes_are_never_buttons() {
        let (block, _) = render(
            "中文👩‍💻é",
            vec![],
            r#"[{"find":"👩","copy":true},{"find":"e","copy":true},{"find":"👩‍💻","copy":true}]"#,
        )
        .unwrap();
        assert_eq!(block.links, [Link::Copy(2, 5)]);
    }
    #[test]
    fn a_rejected_document_spends_none_of_the_next_budget() {
        let rule = r#"[{"find":"a","copy":true}]"#;
        assert!(render(&"a".repeat(65), vec![], rule).is_err());
        assert_eq!(
            render("a", vec![], rule).unwrap().0.links,
            [Link::Copy(0, 1)]
        );
    }
}
