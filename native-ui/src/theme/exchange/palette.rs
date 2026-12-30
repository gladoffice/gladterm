//! Build GladTerm palettes from colors another app names differently.
//! A missing color falls back to a related one.
use crate::theme::{
    Color, Theme,
    library::{Code, Parts, Terminal},
    syntax::Palette,
};

/// One light or dark half of a theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Half {
    pub name: String,
    pub light: bool,
    pub parts: Parts,
}

impl Half {
    /// The background decides the mode. Files often leave it out or get it wrong.
    pub fn new(name: impl Into<String>, parts: Parts) -> Self {
        let background = parts
            .editor
            .map(|t| t.background)
            .or(parts.terminal.map(|t| t.background));
        Self {
            name: name.into(),
            light: background.is_some_and(Color::is_light),
            parts,
        }
    }
}

/// Read hex, rgb: and CSS colors. Blend transparent ones over `under`.
pub fn color(text: &str, under: Color) -> Option<Color> {
    let text = text.trim().trim_matches(['"', '\'']);
    if let Some(parts) = text.strip_prefix("rgb:") {
        // X11 allows one to four digits per channel.
        let mut channels = parts.split('/').map(|part| {
            let value = u32::from_str_radix(part, 16).ok()?;
            let digits = u32::try_from(part.len())
                .ok()
                .filter(|n| (1..=4).contains(n))?;
            Some(value * 255 / (16_u32.pow(digits) - 1))
        });
        let mut next = || channels.next().flatten();
        let (r, g, b) = (next()?, next()?, next()?);
        return Some(Color(r << 16 | g << 8 | b));
    }
    if let Some((function, rest)) = text.split_once('(') {
        return css(function, rest.trim_end_matches(')'), under);
    }
    let hex = text
        .strip_prefix('#')
        .or_else(|| text.strip_prefix("0x"))
        .unwrap_or(text);
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    // Repeat each digit of the short forms.
    let wide =
        |v: u32, n: u32| (0..n).fold(0, |all, i| all | (((v >> (4 * i)) & 15) * 17) << (8 * i));
    let (rgb, alpha) = match hex.len() {
        3 => (wide(value, 3), 255),
        4 => (wide(value >> 4, 3), (value & 15) * 17),
        6 => (value, 255),
        8 => (value >> 8, value & 255),
        _ => return None,
    };
    Some(under.mix(Color(rgb), alpha * 100 / 255))
}

fn css(function: &str, arguments: &str, under: Color) -> Option<Color> {
    let function = function.trim();
    let mut values = arguments
        .split([',', ' ', '/'])
        .filter(|part| !part.is_empty())
        .enumerate()
        .map(|(i, part)| {
            let number = part.trim_end_matches(['%', 'd', 'e', 'g']);
            let value: f32 = number.parse().ok()?;
            Some(if part.ends_with('%') {
                value / 100.
            } else if i < 3 && matches!(function, "rgb" | "rgba") {
                value / 255.
            } else {
                value
            })
        });
    let mut next = || values.next().flatten();
    let (a, b, c) = (next()?, next()?, next()?);
    let alpha = next().unwrap_or(1.).clamp(0., 1.);
    let channels = match function {
        "rgb" | "rgba" => [a, b, c],
        "hsl" | "hsla" => {
            let chroma = b * c.min(1. - c);
            [0., 8., 4.].map(|n: f32| {
                let k = (n + a / 30.).rem_euclid(12.);
                c - chroma * (k - 3.).min(9. - k).clamp(-1., 1.)
            })
        }
        _ => return None,
    };
    let rgb = channels.iter().fold(0, |all, v| {
        all << 8 | (v.clamp(0., 1.) * 255.).round() as u32
    });
    Some(under.mix(Color(rgb), (alpha * 100.).round() as u32))
}

/// Colors of a terminal theme by role. `get` receives the background to blend over.
pub struct Slots<F>(pub F);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Background,
    Foreground,
    Cursor,
    CursorText,
    Selection,
    SelectedText,
    Ansi(usize),
}

impl<F: Fn(Slot, Color) -> Option<Color>> Slots<F> {
    /// Themes must name a background, a foreground and the first eight ANSI colors.
    pub fn terminal(&self) -> Option<Terminal> {
        let background = (self.0)(Slot::Background, Color(0))?;
        let get = |slot| (self.0)(slot, background);
        let foreground = get(Slot::Foreground)?;
        let mut ansi = [background; 16];
        for i in 0..16 {
            ansi[i] = match get(Slot::Ansi(i)) {
                Some(color) => color,
                None if i >= 8 => ansi[i - 8],
                None => return None,
            };
        }
        Some(Terminal {
            background,
            foreground,
            cursor: get(Slot::Cursor).unwrap_or(foreground),
            cursor_text: get(Slot::CursorText).unwrap_or(background),
            selection: get(Slot::Selection).unwrap_or(background.mix(foreground, 25)),
            selected_text: get(Slot::SelectedText).unwrap_or(foreground),
            ansi,
        })
    }
}

/// Editor colors outside the syntax palette.
#[derive(Default)]
pub struct Frame {
    pub cursor: Option<Color>,
    pub selection: Option<Color>,
    pub selected_text: Option<Color>,
    pub line_number: Option<Color>,
    pub active_line_number: Option<Color>,
    pub current_line: Option<Color>,
}

/// `ink` returns the color of a syntax role, if the theme sets it.
pub fn code(
    background: Color,
    foreground: Color,
    frame: Frame,
    ink: impl Fn(&str) -> Option<Color>,
) -> Code {
    let line_number = frame.line_number.unwrap_or(background.mix(foreground, 45));
    let ink = |role| ink(role).unwrap_or(foreground);
    Code {
        background,
        foreground,
        cursor: frame.cursor.unwrap_or(foreground),
        selection: frame.selection.unwrap_or(background.mix(foreground, 25)),
        selected_text: frame.selected_text.unwrap_or(foreground),
        line_number,
        active_line_number: frame.active_line_number.unwrap_or(foreground),
        current_line: frame.current_line.unwrap_or(background.mix(foreground, 7)),
        syntax: Palette {
            keyword: ink("keyword"),
            function: ink("function"),
            r#type: ink("type"),
            string: ink("string"),
            number: ink("number"),
            comment: ink("comment"),
            property: ink("property"),
        },
    }
}

/// Window colors from the names in each app, in order of preference.
/// Text has one color, so a surface of the opposite brightness is not usable.
pub fn window(
    background: Color,
    foreground: Color,
    get: impl Fn(&str) -> Option<Color>,
    names: [&[&str]; 7],
) -> Theme {
    let distance = |a: Color, b: Color| {
        [16, 8, 0]
            .map(|s| ((a.0 >> s) & 255).abs_diff((b.0 >> s) & 255))
            .into_iter()
            .sum::<u32>()
    };
    let [accent, toolbar, tab, status, message, composer, input] = names;
    let surface = |names: &[&str], percent| {
        names
            .iter()
            .filter_map(|name| get(name))
            .find(|color| color.is_light() == background.is_light())
            .unwrap_or(background.mix(foreground, percent))
    };
    Theme {
        accent: accent
            .iter()
            .filter_map(|name| get(name))
            .find(|&color| distance(color, background) > 150)
            .unwrap_or(foreground),
        toolbar: surface(toolbar, 6),
        tab: surface(tab, 4),
        status: surface(status, 6),
        foreground,
        background,
        chat: background,
        message: surface(message, 10),
        composer: surface(composer, 6),
        input: surface(input, 3),
    }
}

/// Selectors of a TextMate grammar theme, used by VS Code, Sublime Text and TextMate.
#[derive(Default)]
pub struct Rules(Vec<(String, Color)>);

impl Rules {
    pub fn add(&mut self, selectors: &str, color: Color) {
        // Nested scopes describe exceptions, not the role itself.
        let plain = selectors
            .split([',', '|'])
            .filter_map(|s| s.split(" - ").next())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains([' ', '(']));
        self.0.extend(plain.map(|s| (s.to_owned(), color)));
    }

    // The most specific selector wins, then the last one.
    fn find(&self, scope: &str) -> Option<(usize, Color)> {
        self.0
            .iter()
            .filter(|(selector, _)| {
                scope
                    .strip_prefix(selector.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
            .map(|(selector, color)| (selector.split('.').count(), *color))
            .max_by_key(|(depth, _)| *depth)
    }

    pub fn ink(&self, role: &str) -> Option<Color> {
        let scopes: &[&str] = match role {
            "keyword" => &["keyword.control", "storage.type", "storage.modifier"],
            "function" => &[
                "entity.name.function",
                "support.function",
                "variable.function",
            ],
            "type" => &[
                "entity.name.type.class",
                "entity.name.class",
                "support.type",
                "support.class",
            ],
            "string" => &["string.quoted.double"],
            "number" => &["constant.numeric.integer"],
            "comment" => &["comment.line"],
            _ => &[
                "variable.other.property",
                "variable.other.member",
                "support.type.property-name",
                "entity.other.attribute-name",
                "variable.other.readwrite",
            ],
        };
        let found = || scopes.iter().filter_map(|scope| self.find(scope));
        // A rule such as "variable" or "entity" also covers unrelated text.
        let exact = matches!(role, "function" | "type" | "property");
        found()
            .find(|(depth, _)| !exact || *depth > 1)
            .or_else(|| found().next())
            .map(|(_, color)| color)
    }
}

/// Join light and dark themes whose names differ only in the mode.
pub fn pair(halves: Vec<Half>) -> Vec<(String, [Option<Parts>; 2])> {
    let stem = |half: &Half| {
        let (mode, others) = if half.light {
            ("light", ["day", "dawn", "latte"])
        } else {
            ("dark", ["night", "mocha", ""])
        };
        let split = half.name.split([' ', '-', '_', '(', ')']);
        let mut words: Vec<_> = split.filter(|word| !word.is_empty()).collect();
        let last = |names: &[&str]| {
            let named = |word: &&str| names.contains(&word.to_lowercase().as_str());
            words.iter().rposition(named)
        };
        // "Tokyo Night Dark" and "One Dark Pro Dark" name their mode once.
        if let Some(i) = last(&[mode]).or_else(|| last(&others)) {
            words.remove(i);
        }
        words.join(" ")
    };
    let stems: Vec<_> = halves.iter().map(stem).collect();
    let mut pairs: Vec<(String, [Option<Parts>; 2])> = Vec::new();
    for (i, half) in halves.iter().enumerate() {
        let twins: Vec<_> = (0..halves.len())
            .filter(|&j| stems[j] == stems[i])
            .collect();
        let single = twins.len() == 2 && halves[twins[0]].light != halves[twins[1]].light;
        if single && twins[1] == i {
            continue;
        }
        let mut parts = [None, None];
        parts[usize::from(half.light)] = Some(half.parts);
        let mut name = half.name.clone();
        if single {
            parts[usize::from(!half.light)] = Some(halves[twins[1]].parts);
            if !stems[i].is_empty() {
                name = stems[i].clone();
            }
        }
        pairs.push((name, parts));
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_from_other_apps() {
        let under = Color(0xffffff);
        for (text, expected) in [
            ("#1a2b3c", 0x1a2b3c),
            ("1a2b3c", 0x1a2b3c),
            ("0x1A2B3C", 0x1a2b3c),
            ("'#abc'", 0xaabbcc),
            ("rgb:ff/80/0", 0xff8000),
            ("rgb:ffff/8080/0000", 0xff8000),
            ("#00000000", 0xffffff),
            ("#000f", 0),
            ("rgb(26, 43, 60)", 0x1a2b3c),
            ("rgb(100%, 0%, 0%)", 0xff0000),
            ("rgba(50% 64 100% / 100%)", 0x8040ff),
            ("hsl(0, 100%, 50%)", 0xff0000),
            ("hsla(120, 100%, 25%, 1)", 0x008000),
        ] {
            assert_eq!(color(text, under), Some(Color(expected)), "{text}");
        }
        for text in [
            "",
            "red",
            "#12",
            "#12345",
            "var(x)",
            "rgb:1/2",
            "#ééé",
            "rgb:zz/0/0",
        ] {
            assert_eq!(color(text, under), None, "{text}");
        }
    }

    #[test]
    fn specific_scopes_win_and_pairs_need_one_of_each_mode() {
        let mut rules = Rules::default();
        rules.add("entity, comment.line string", Color(1));
        rules.add("entity.name.function, variable", Color(2));
        rules.add("support.type.property-name", Color(3));
        assert_eq!(rules.ink("function"), Some(Color(2)));
        assert_eq!(rules.ink("type"), Some(Color(1)));
        assert_eq!(rules.ink("property"), Some(Color(3)));
        assert_eq!(rules.ink("comment"), None);

        let half = |name: &str, light| Half {
            name: name.into(),
            light,
            parts: Parts::default(),
        };
        let names = |halves| -> Vec<_> {
            pair(halves)
                .into_iter()
                .map(|(name, parts)| (name, parts.map(|p| p.is_some())))
                .collect()
        };
        assert_eq!(
            names(vec![
                half("One Light", true),
                half("One Dark", false),
                half("Ayu", false)
            ]),
            [
                ("One".to_owned(), [true, true]),
                ("Ayu".to_owned(), [true, false])
            ]
        );
        assert_eq!(
            names(vec![
                half("A Dark", false),
                half("A", false),
                half("A Light", true)
            ])
            .len(),
            3
        );
    }
}
