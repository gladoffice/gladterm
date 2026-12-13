use aho_corasick::AhoCorasick;
use memchr::memmem::Finder;
use std::{cmp::Reverse, collections::HashSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy)]
pub enum Effect {
    Copy,
    Style(&'static str),
}

pub struct Rule(pub String, pub u8, pub Effect);

#[derive(Clone, Copy)]
pub enum Mode {
    Each,
    Shared,
    Grouped,
}

enum Matcher {
    Each(Vec<Finder<'static>>),
    Shared(AhoCorasick),
}

#[derive(Default)]
pub struct Reader {
    matcher: Option<Matcher>,
    actions: Vec<(u8, Effect)>,
    grouped: bool,
}

#[derive(Debug, PartialEq)]
pub struct Link {
    pub bytes: Range<usize>,
    pub scalars: Range<usize>,
    pub graphemes: Range<usize>,
}

#[derive(Debug, PartialEq)]
pub struct Paragraph {
    pub style: &'static str,
    pub links: Vec<Link>,
}

struct Hit {
    rule: usize,
    bytes: Range<usize>,
}

impl Reader {
    pub fn reload(&mut self, mode: Mode, rules: &[Rule]) -> Result<(), String> {
        if rules.is_empty() {
            *self = Self::default();
            return Ok(());
        }
        if let Some(i) = rules.iter().position(|r| r.0.is_empty()) {
            return Err(format!(
                "规则 {} 的匹配文本为空，请填写文字或删除规则",
                i + 1
            ));
        }
        // Identical literals in one lane compete for exactly the same positions.
        // Stable ordering retains the first declaration on equal priority.
        let mut ordered: Vec<_> = rules.iter().collect();
        ordered.sort_by_key(|r| Reverse(r.1));
        let mut seen = HashSet::new();
        ordered.retain(|r| seen.insert((&r.0, matches!(r.2, Effect::Copy))));
        let patterns = ordered.iter().map(|r| &r.0);
        let matcher = match mode {
            Mode::Each => Matcher::Each(patterns.map(|s| Finder::new(s).into_owned()).collect()),
            Mode::Shared | Mode::Grouped => Matcher::Shared(
                AhoCorasick::new(patterns)
                    .map_err(|e| format!("无法编译匹配表，请缩小规则集后重载。{e}"))?,
            ),
        };
        *self = Self {
            matcher: Some(matcher),
            grouped: matches!(mode, Mode::Grouped),
            actions: ordered.iter().map(|r| (r.1, r.2)).collect(),
        };
        Ok(())
    }

    pub fn candidates(&self, lines: &[String]) -> usize {
        let matcher = self.matcher.as_ref().unwrap();
        let mut hits = Vec::new();
        let mut count = 0;
        for text in lines {
            matcher.collect(text, &mut hits);
            count += hits.len();
            hits.clear();
        }
        count
    }

    fn order(&self, hits: &mut Vec<Hit>, buckets: &mut Vec<Vec<Hit>>) {
        let rank = |h: &Hit| (h.bytes.start, Reverse(h.bytes.end), h.rule);
        if !self.grouped {
            hits.sort_unstable_by_key(|h| (Reverse(self.actions[h.rule].0), rank(h)));
            return;
        }

        // Reuse bucket storage across matching paragraphs in this frame.
        buckets.resize_with(usize::from(self.actions[0].0) + 1, Vec::new);
        for hit in hits.drain(..) {
            buckets[usize::from(self.actions[hit.rule].0)].push(hit);
        }
        for bucket in buckets.iter_mut().rev() {
            bucket.sort_unstable_by_key(rank);
            hits.append(bucket);
        }
    }

    pub fn render(&self, lines: &[String]) -> Result<Vec<Paragraph>, &'static str> {
        let Some(matcher) = &self.matcher else {
            return Ok(Vec::new());
        };
        let mut result = Vec::with_capacity(lines.len());
        let mut hits = Vec::new();
        let mut buckets = Vec::new();
        let mut buttons = 0;
        for text in lines {
            matcher.collect(text, &mut hits);
            let mut line = Paragraph {
                style: "body",
                links: Vec::new(),
            };
            if !hits.is_empty() {
                let edges = boundaries(text);
                self.order(&mut hits, &mut buckets);
                let mut style = None;
                for Hit { rule, bytes } in hits.drain(..) {
                    let (Some((s, g)), Some((t, h))) = (edges[bytes.start], edges[bytes.end])
                    else {
                        continue;
                    };
                    match self.actions[rule].1 {
                        Effect::Style(name) => {
                            style.get_or_insert(name);
                        }
                        Effect::Copy => {
                            if line
                                .links
                                .iter()
                                .any(|l| l.bytes.start < bytes.end && bytes.start < l.bytes.end)
                            {
                                continue;
                            }
                            buttons += 1;
                            if buttons > 64 {
                                return Err("可复制区间超过 64 个，请减少 Copy 规则或缩小匹配范围");
                            }
                            line.links.push(Link {
                                bytes,
                                scalars: s..t,
                                graphemes: g..h,
                            });
                        }
                    }
                }
                line.style = style.unwrap_or("body");
                line.links.sort_unstable_by_key(|l| l.bytes.start);
            }
            result.push(line);
        }
        Ok(result)
    }
}

impl Matcher {
    fn collect(&self, text: &str, hits: &mut Vec<Hit>) {
        match self {
            Self::Each(finders) => {
                for (rule, finder) in finders.iter().enumerate() {
                    let mut pos = 0;
                    while let Some(offset) = finder.find(&text.as_bytes()[pos..]) {
                        let start = pos + offset;
                        hits.push(Hit {
                            rule,
                            bytes: start..start + finder.needle().len(),
                        });
                        // find_iter would skip overlapping occurrences of the same literal.
                        pos = start + 1;
                    }
                }
            }
            Self::Shared(ac) => {
                hits.extend(ac.find_overlapping_iter(text).map(|m| Hit {
                    rule: m.pattern().as_usize(),
                    bytes: m.range(),
                }));
            }
        }
    }
}

// Interior byte offsets, including scalar boundaries inside a cluster, stay None.
fn boundaries(text: &str) -> Vec<Option<(usize, usize)>> {
    let mut edges = vec![None; text.len() + 1];
    let mut scalars = 0;
    edges[0] = Some((0, 0));
    for (g, (i, cluster)) in text.grapheme_indices(true).enumerate() {
        scalars += cluster.chars().count();
        edges[i + cluster.len()] = Some((scalars, g + 1));
    }
    edges
}
