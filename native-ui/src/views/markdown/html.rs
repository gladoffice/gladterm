//! Split the HTML that READMEs contain into tags and text. Nothing is executed
//! or fetched. The document builder decides which tags have a meaning.
use std::borrow::Cow;

#[derive(Debug, PartialEq)]
pub(super) enum Token<'a> {
    Open {
        name: String,
        attributes: &'a str,
        /// The tag as written.
        source: &'a str,
    },
    Close {
        name: String,
        source: &'a str,
    },
    Text(&'a str),
}

pub(super) fn tokens(mut source: &str) -> Vec<Token<'_>> {
    let mut found = Vec::new();
    let mut unclosed = 0;
    while let Some(at) = source.find('<') {
        if at > 0 {
            found.push(Token::Text(&source[..at]));
        }
        source = &source[at..];
        // A comment, declaration or instruction has no visible text.
        let hidden = [("<!--", "-->"), ("<!", ">"), ("<?", "?>")]
            .into_iter()
            .find(|(start, _)| source.starts_with(start));
        if let Some((start, end)) = hidden {
            source = source[start.len()..].split_once(end).map_or("", |s| s.1);
            continue;
        }
        let Some((token, rest)) = tag(source) else {
            // Each of them is searched to the end, so the rest is text.
            unclosed += usize::from(source[1..].starts_with(|c: char| c.is_ascii_alphabetic()));
            if unclosed > 64 {
                break;
            }
            found.push(Token::Text(&source[..1]));
            source = &source[1..];
            continue;
        };
        source = rest;
        if let Token::Open { name, .. } = &token
            && matches!(name.as_str(), "script" | "style")
        {
            source = skip_element(source, name);
            continue;
        }
        found.push(token);
    }
    if !source.is_empty() {
        found.push(Token::Text(source));
    }
    found
}

fn skip_element<'a>(source: &'a str, name: &str) -> &'a str {
    let end = source.match_indices("</").find(|(i, _)| {
        source
            .get(i + 2..i + 2 + name.len())
            .is_some_and(|found| found.eq_ignore_ascii_case(name))
    });
    end.and_then(|(i, _)| source[i..].split_once('>'))
        .map_or("", |s| s.1)
}

fn tag(source: &str) -> Option<(Token<'_>, &str)> {
    let closing = source.starts_with("</");
    let body = &source[1 + usize::from(closing)..];
    let length = body
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    if !body.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let name = body[..length].to_ascii_lowercase();
    let mut quote = None;
    let end = length
        + body[length..].bytes().position(|b| match quote {
            Some(open) => {
                if b == open {
                    quote = None;
                }
                false
            }
            None if matches!(b, b'"' | b'\'') => {
                quote = Some(b);
                false
            }
            None => b == b'>',
        })?;
    let rest = &body[end + 1..];
    let attributes = &body[length..end];
    let written = &source[..source.len() - rest.len()];
    Some((
        if closing {
            Token::Close {
                name,
                source: written,
            }
        } else {
            Token::Open {
                name,
                attributes,
                source: written,
            }
        },
        rest,
    ))
}

pub(super) fn attribute<'a>(attributes: &'a str, wanted: &str) -> Option<Cow<'a, str>> {
    let mut rest = attributes;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let length = rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '/'));
        let name = &rest[..length.unwrap_or(rest.len())];
        if name.is_empty() && !rest.starts_with('=') {
            return None;
        }
        rest = rest[name.len()..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            (value, rest) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => after[1..].split_once(quote).unwrap_or((after, "")),
                _ => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
            };
        }
        if name.eq_ignore_ascii_case(wanted) {
            return Some(decode(value));
        }
    }
}

/// Decode numeric references and the named ones that occur in prose.
pub(super) fn decode(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return text.into();
    }
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        let reference = rest
            .as_bytes()
            .iter()
            .take(12)
            .position(|b| *b == b';')
            .and_then(|end| Some((entity(&rest[1..end])?, end)));
        if let Some((c, end)) = reference {
            result.push(c);
            rest = &rest[end + 1..];
        } else {
            result.push('&');
            rest = &rest[1..];
        }
    }
    result.push_str(rest);
    result.into()
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).filter(|c| !c.is_control());
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ensp" => '\u{2002}',
        "emsp" => '\u{2003}',
        "thinsp" => '\u{2009}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "middot" => '·',
        "bull" => '•',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "laquo" => '«',
        "raquo" => '»',
        "larr" => '←',
        "rarr" => '→',
        "uarr" => '↑',
        "darr" => '↓',
        "times" => '×',
        "divide" => '÷',
        "deg" => '°',
        "le" => '≤',
        "ge" => '≥',
        "ne" => '≠',
        "check" => '✓',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_scripts_and_styles_leave_no_text() {
        let source = "a<!-- <b> -->b<script>x<1</script >c<style>p{}</STYLE>d<!-- open";
        let texts: Vec<_> = tokens(source)
            .into_iter()
            .map(|t| match t {
                Token::Text(s) => s,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(texts, ["a", "b", "c", "d"]);
        assert_eq!(
            tokens("1 < 2 <3"),
            [
                Token::Text("1 "),
                Token::Text("<"),
                Token::Text(" 2 "),
                Token::Text("<"),
                Token::Text("3")
            ]
        );
    }

    #[test]
    fn attributes_accept_every_quoting_style() {
        let source = r#" src="a>b.png" WIDTH = 40 alt='R &amp; D' open/"#;
        assert_eq!(attribute(source, "src").unwrap(), "a>b.png");
        assert_eq!(attribute(source, "width").unwrap(), "40");
        assert_eq!(attribute(source, "alt").unwrap(), "R & D");
        assert_eq!(attribute(source, "open").unwrap(), "");
        assert_eq!(attribute(source, "height"), None);
        assert_eq!(attribute("= x", "x"), None);
        let Token::Open {
            name, attributes, ..
        } = &tokens("<IMG src=\"a>b\">")[0]
        else {
            panic!()
        };
        assert_eq!((name.as_str(), *attributes), ("img", " src=\"a>b\""));
        assert!(matches!(
            tokens("</String>")[0],
            Token::Close {
                source: "</String>",
                ..
            }
        ));
    }

    #[test]
    fn unknown_entities_stay_literal() {
        assert_eq!(
            decode("a&nbsp;&#x1F600;&#33;&bogus;&"),
            "a\u{a0}😀!&bogus;&"
        );
    }
}
