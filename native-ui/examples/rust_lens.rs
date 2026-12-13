//! A standalone plugin. Its only direct dependency is gladterm-plugin.
use gladterm_plugin::{
    Block, Composer, Control, DraftAction, Fact, Field, FieldValue, Link, Reply, Request, Screen,
    Section, SectionAction, SectionKind, serve,
};
use std::collections::HashSet;

fn url(line: &str) -> Option<(usize, &str)> {
    let at = line.find("https://")?;
    Some((at, line[at..].split_whitespace().next()?))
}

fn link_groups(blocks: &[Block]) -> Vec<Section> {
    let mut groups = Vec::new();
    let mut start = 0;
    for run in blocks.chunk_by(|a, b| a.links.is_empty() == b.links.is_empty()) {
        if !run[0].links.is_empty() {
            let action = if run.len() == 1 {
                SectionAction {
                    button: DraftAction {
                        id: "format".into(),
                        label: "Format link".into(),
                    },
                    fields: vec![
                        Field {
                            id: "format".into(),
                            label: "Format".into(),
                            control: Control::Choice {
                                options: vec!["Markdown".into(), "Plain text".into()],
                            },
                        },
                        Field {
                            id: "label".into(),
                            label: "Link text".into(),
                            control: Control::Text {
                                placeholder: "Leave empty for the URL".into(),
                            },
                        },
                    ],
                }
            } else {
                SectionAction {
                    button: DraftAction {
                        id: "urls".into(),
                        label: "Extract URLs".into(),
                    },
                    fields: vec![],
                }
            };
            let mut actions = vec![action];
            let mut facts = vec![];
            if run.len() > 1 {
                let unique = run
                    .iter()
                    .filter_map(|b| url(&b.text).map(|p| p.1))
                    .collect::<HashSet<_>>()
                    .len();
                for (label, count) in [("Linked lines", run.len()), ("Distinct URLs", unique)] {
                    facts.push(Fact {
                        label: label.into(),
                        value: count.to_string(),
                        wide: false,
                    });
                }
                if unique < run.len() {
                    actions.push(SectionAction {
                        button: DraftAction {
                            id: "unique".into(),
                            label: "Unique URLs".into(),
                        },
                        fields: vec![],
                    });
                }
            }
            groups.push(Section {
                id: format!("links-{}", groups.len()),
                kind: SectionKind::Card,
                title: "Links".into(),
                start,
                count: run.len(),
                facts,
                actions,
            });
        }
        start += run.len();
    }
    groups
}

fn handle(request: Request) -> Result<Reply, String> {
    match request {
        Request::Draft {
            text,
            action,
            fields,
        } => {
            let text = match action.as_deref() {
                Some("format") => {
                    let (_, link) = url(&text).ok_or("Select a card with an HTTPS link")?;
                    let (Some(FieldValue::Text(style)), Some(FieldValue::Text(label))) =
                        (fields.get("format"), fields.get("label"))
                    else {
                        return Err("Choose a link format and enter link text".into());
                    };
                    let label = label.trim();
                    if label.is_empty() {
                        link.into()
                    } else if style == "Markdown" {
                        let label = label
                            .replace('\\', "\\\\")
                            .replace('[', "\\[")
                            .replace(']', "\\]");
                        format!("[{label}](<{link}>)")
                    } else {
                        format!("{label}  {link}")
                    }
                }
                Some(id @ ("urls" | "unique")) => {
                    let mut seen = HashSet::new();
                    text.lines()
                        .filter_map(url)
                        .map(|(_, value)| value)
                        .filter(|value| id == "urls" || seen.insert(*value))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
                Some("cite") => format!("<{text}>"),
                Some("upper") => text.to_uppercase(),
                Some("lower") => text.to_lowercase(),
                None => text
                    .strip_prefix("/upper ")
                    .map(str::to_uppercase)
                    .unwrap_or(text),
                Some(id) => return Err(format!("Unknown draft action {id}")),
            };
            Ok(Reply::Draft { text })
        }
        Request::Events { .. } => Err("Use this plugin without --events.".into()),
        Request::Screen { lines } => {
            let mut blocks = Vec::new();
            for mut text in lines {
                if text.is_empty() {
                    continue;
                }
                let style = if text.starts_with("# ") {
                    text.drain(..2);
                    "title"
                } else {
                    "body"
                };
                let mut links = vec![];
                if let Some((at, url)) = url(&text) {
                    let start = text[..at].chars().count();
                    links.push(Link::Action {
                        start,
                        stop: start + url.chars().count(),
                        copy: true,
                        action: Box::new(SectionAction {
                            button: DraftAction {
                                id: "cite".into(),
                                label: "Cite".into(),
                            },
                            fields: vec![],
                        }),
                    });
                }
                blocks.push(Block {
                    style: style.into(),
                    text,
                    links,
                });
            }
            Ok(Reply::Screen(Screen {
                sections: link_groups(&blocks),
                blocks,
                composer: Some(Composer {
                    label: "Text tools".into(),
                    placeholder: "Type a draft to change its case".into(),
                    rows: 3,
                    monospace: true,
                    side: true,
                }),
                actions: vec![
                    DraftAction {
                        id: "upper".into(),
                        label: "Uppercase".into(),
                    },
                    DraftAction {
                        id: "lower".into(),
                        label: "Lowercase".into(),
                    },
                ],
                ..Screen::default()
            }))
        }
    }
}

fn main() -> std::io::Result<()> {
    serve(handle)
}
