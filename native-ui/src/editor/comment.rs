//! Toggle comments on logical lines, even when only a wrapped fragment is visible.
use super::Buffer;
use crop::RopeSlice;
use std::ops::{Range, RangeInclusive};

enum Comment {
    Line(&'static str),
    Block(&'static str, &'static str),
}

// Use the same names as the language picker. Strict JSON, data formats and
// unknown languages deliberately have no fallback.
fn style(language: &str) -> Option<Comment> {
    use Comment::*;
    Some(match language {
        "ActionScript"
        | "AsciiDoc (Asciidoctor)"
        | "C"
        | "C#"
        | "C++"
        | "CMake C Header"
        | "CMake C++ Header"
        | "CUE"
        | "D"
        | "Dart"
        | "F#"
        | "GLSL"
        | "Go"
        | "Gomod"
        | "Graphviz (DOT)"
        | "Groovy"
        | "JSONC"
        | "Java"
        | "JavaScript"
        | "JavaScript (Rails)"
        | "Kotlin"
        | "Less"
        | "Objective-C"
        | "Objective-C++"
        | "Odin"
        | "PHP"
        | "PHP Source"
        | "Pascal"
        | "Protocol Buffer"
        | "QML"
        | "Rust"
        | "SCSS"
        | "Sass"
        | "Scala"
        | "Solidity"
        | "Stylus"
        | "Swift"
        | "SystemVerilog"
        | "TypeScript"
        | "TypeScriptReact"
        | "Typst"
        | "Verilog"
        | "WGSL"
        | "Zig"
        | "jsonnet" => Line("//"),
        "AWK"
        | "Apache Conf"
        | "Authorized Keys"
        | "Bourne Again Shell (bash)"
        | "CMake"
        | "CMakeCache"
        | "Caddyfile"
        | "CoffeeScript"
        | "Crontab"
        | "Crystal"
        | "Dockerfile"
        | "DotENV"
        | "Elixir"
        | "Fish"
        | "GDScript (Godot Engine)"
        | "Git Attributes"
        | "Git Commit"
        | "Git Config"
        | "Git Ignore"
        | "Git Mailmap"
        | "Git Rebase Todo"
        | "GraphQL"
        | "HTTP Request and Response"
        | "JQ"
        | "Java Properties"
        | "Julia"
        | "Known Hosts"
        | "LiveScript"
        | "Makefile"
        | "Nim"
        | "Ninja"
        | "Nix"
        | "Perl"
        | "PowerShell"
        | "Protocol Buffer (TEXT)"
        | "Puppet"
        | "Python"
        | "R"
        | "Rego"
        | "Requirements.txt"
        | "Robot Framework"
        | "Ruby"
        | "Ruby on Rails"
        | "SSH Config"
        | "SSHD Config"
        | "TOML"
        | "Tcl"
        | "Terraform"
        | "Vyper"
        | "YAML"
        | "debsources"
        | "fstab"
        | "gnuplot"
        | "nginx"
        | "orgmode"
        | "resolv"
        | "varlink" => Line("#"),
        "Ada" | "AppleScript" | "Cabal" | "Elm" | "Haskell" | "Idris" | "Lean 4" | "Lua"
        | "PureScript" | "SQL" | "SQL (Rails)" | "VHDL" => Line("--"),
        "Clojure" | "INI" | "LLVM" | "Lisp" | "NSIS" | "Racket" | "x86_64 Assembly" => Line(";"),
        "Erlang" | "LaTeX" | "MATLAB" | "Rd (R Documentation)" | "TeX" => Line("%"),
        "Fortran (Fixed Form)" | "Fortran (Modern)" | "Fortran Namelist" => Line("!"),
        "Batch File" => Line("REM"),
        "VimL" => Line("\""),
        "ASP" => Line("'"),
        "COBOL" => Line("*>"),
        "reStructuredText" => Line(".."),
        "Ruby Haml" => Line("-#"),
        "Ruby Slim" => Line("/"),
        "CSS" | "OCamlyacc" => Block("/*", "*/"),
        "OCaml" | "OCamllex" | "SML" => Block("(*", "*)"),
        "HTML" | "HTML (ASP)" | "HTML (Erlang)" | "HTML (Tcl)" | "Markdown" | "MediaWiki"
        | "MultiMarkdown" | "NAnt Build File" | "Svelte" | "Vue Component" | "XML" => {
            Block("<!--", "-->")
        }
        "Jinja2" | "HTML (Jinja2)" | "HTML (Twig)" => Block("{#", "#}"),
        "HTML (Rails)" | "HTML (EEx)" => Block("<%#", "%>"),
        "Java Server Page (JSP)" => Block("<%--", "--%>"),
        "CFML" => Block("<!---", "--->"),
        _ => return None,
    })
}

fn indent(line: RopeSlice<'_>) -> usize {
    line.bytes()
        .take_while(|c| matches!(c, b' ' | b'\t'))
        .count()
}

fn starts_with(line: RopeSlice<'_>, token: &str) -> bool {
    line.bytes().take(token.len()).eq(token.bytes())
        // `REMOTE` is a command, not a `REM` comment.
        && !(token.ends_with(char::is_alphabetic)
            && line.byte_len() > token.len()
            && !line.byte(token.len()).is_ascii_whitespace())
}

/// The first comment closes before the end, so the outer markers don't match.
fn separate(inner: &str, open: &str, close: &str) -> bool {
    // An ERB comment can surround other tags that share its closing marker.
    let open = if open == "<%#" { "<%" } else { open };
    let mut opened = 0;
    let mut from = 0;
    for (at, _) in inner.match_indices(close) {
        opened += inner[from..at].matches(open).count();
        if opened == 0 {
            return true;
        }
        opened -= 1;
        from = at + close.len();
    }
    false
}

impl Buffer {
    pub(super) fn toggle_comment(&mut self, language: &str) -> bool {
        let Some(style) = style(language) else {
            return false;
        };
        // Several cursors can share a line. Merge their rows in file order.
        let mut groups: Vec<RangeInclusive<usize>> = Vec::new();
        for range in self.sorted_selections() {
            let rows = self.rows(range);
            match groups.last_mut() {
                Some(last) if rows.start() <= last.end() => {
                    *last = *last.start()..=*rows.end().max(last.end());
                }
                _ => groups.push(rows),
            }
        }
        let rows = || groups.iter().cloned().flatten();
        let file = self.text.file();
        // The last, empty line after a newline has a caret but no Rope::line.
        let line = |row| {
            if row == file.line_len() {
                file.byte_slice(file.byte_len()..)
            } else {
                file.line(row)
            }
        };
        let mut tree = file.clone();
        let mut after = vec![self.anchor, self.head];
        after.extend(self.extra.iter().flat_map(|r| [r.start, r.end]));
        let mut touched = 0;
        let mut all = file.byte_len()..0;
        // Edit from right to left so the original offsets stay valid. Keep the
        // caret inside paired markers and preserve backward selections.
        let mut replace = |span: Range<usize>, text: &str, closing: bool| {
            for pos in &mut after {
                if *pos > span.start || (*pos == span.start && !closing) {
                    *pos = span.start + text.len() + pos.saturating_sub(span.end);
                }
            }
            touched += span.len() + text.len();
            all = all.start.min(span.start)..all.end.max(span.end);
            tree.replace(span, text);
        };
        match style {
            Comment::Line(token) => {
                let mut column = usize::MAX;
                let mut remove = true;
                for row in rows() {
                    let text = line(row);
                    let n = indent(text);
                    if n < text.byte_len() {
                        column = column.min(n);
                        remove &= starts_with(text.byte_slice(n..), token)
                            && !(row == 0 && starts_with(text, "#!"));
                    }
                }
                let prefix = format!("{token} ");
                for row in rows().rev() {
                    let text = line(row);
                    let n = indent(text);
                    let start = file.byte_of_line(row);
                    if column == usize::MAX {
                        replace(start + n..start + n, &prefix, false);
                    } else if n == text.byte_len() {
                        continue;
                    } else if remove {
                        let at = start + n;
                        let end = at + token.len();
                        let space = end < file.byte_len() && file.byte(end) == b' ';
                        replace(at..end + usize::from(space), "", false);
                    } else {
                        let at = start + column;
                        replace(at..at, &prefix, false);
                    }
                }
            }
            Comment::Block(open, close) => {
                let spans: Vec<_> = groups
                    .iter()
                    .map(|rows| {
                        let start = file.byte_of_line(*rows.start());
                        let end = file.byte_of_line(*rows.end()) + line(*rows.end()).byte_len();
                        let text = file.byte_slice(start..end);
                        let left = start + text.bytes().take_while(u8::is_ascii_whitespace).count();
                        let right = left.max(
                            end - text
                                .bytes()
                                .rev()
                                .take_while(u8::is_ascii_whitespace)
                                .count(),
                        );
                        left..right
                    })
                    .collect();
                let remove = spans.iter().all(|span| {
                    let body = file.byte_slice(span.clone());
                    body.byte_len() >= open.len() + close.len()
                        && starts_with(body, open)
                        && body.bytes().rev().take(close.len()).eq(close.bytes().rev())
                        && !separate(
                            &body
                                .byte_slice(open.len()..body.byte_len() - close.len())
                                .to_string(),
                            open,
                            close,
                        )
                });
                for Range {
                    start: left,
                    end: right,
                } in spans.into_iter().rev()
                {
                    if remove {
                        let a = left + open.len();
                        let b = right - close.len();
                        let a = a + usize::from(a < b && file.byte(a) == b' ');
                        let b = b - usize::from(b > a && file.byte(b - 1) == b' ');
                        replace(b..right, "", true);
                        replace(left..a, "", false);
                    } else {
                        replace(right..right, &format!(" {close}"), true);
                        replace(left..left, &format!("{open} "), false);
                    }
                }
            }
        }
        // Removing markers can bring two cursors together.
        let primary = after[0].min(after[1])..after[0].max(after[1]);
        let mut extra: Vec<_> = after[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[start, end]| start..end)
            .collect();
        extra.dedup();
        extra.retain(|r| *r != primary);
        self.commit_file(tree, all, (after[0], after[1]), touched);
        self.extra = extra;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::data::syntax;

    fn file(text: &str) -> Buffer {
        Buffer {
            text: super::super::Text::File(text.into()),
            ..Buffer::default()
        }
    }

    #[test]
    fn comment_preserves_backward_selection_blank_rows_and_crlf_across_undo_redo() {
        let source = "  一\r\n\r\n    // two\r\nlast";
        let marked = "  // 一\r\n\r\n  //   // two\r\nlast";
        let mut b = file(source);
        b.anchor = source.find("last").unwrap();
        b.head = "  一".len();
        let before = (b.anchor, b.head);
        assert!(b.toggle_comment("Rust"));
        assert_eq!(b.text.file().to_string(), marked);
        let after = (marked.find("last").unwrap(), "  // 一".len());
        assert_eq!((b.anchor, b.head), after);
        assert!(b.undo());
        assert_eq!((b.anchor, b.head), before);
        assert_eq!(b.text.file().to_string(), source);
        assert!(b.redo());
        assert_eq!((b.anchor, b.head), after);
        assert!(b.toggle_comment("Rust"));
        assert_eq!(b.text.file().to_string(), source);
        assert_eq!((b.anchor, b.head), before);
    }

    #[test]
    fn comments_use_detected_syntax_and_leave_unknown_files_clean() {
        for (name, marked) in [
            ("run.py", "# x"),
            ("lib.tsx", "// x"),
            ("init.lua", "-- x"),
            ("data.sql", "-- x"),
            ("site.html", "<!-- x -->"),
            ("index.md", "<!-- x -->"),
            ("style.css", "/* x */"),
            ("main.ml", "(* x *)"),
            ("a.jsonc", "// x"),
            ("config.toml", "# x"),
            ("app.sh", "# x"),
            ("deploy.yml", "# x"),
            ("sample.json", "x"),
            ("plain.txt", "x"),
            ("sample.unknown", "x"),
        ] {
            let language = syntax::detect(name, "");
            let mut b = file("\tx\r\n");
            b.head = 2;
            b.anchor = 2;
            assert_eq!(b.toggle_comment(language), marked != "x", "{name}");
            assert_eq!(
                b.text.file().to_string(),
                format!("\t{marked}\r\n"),
                "{name}"
            );
            b.toggle_comment(language);
            assert_eq!(b.text.file().to_string(), "\tx\r\n");
            assert_eq!(b.head, 2);
            assert_eq!(b.undo(), marked != "x");
        }
    }

    #[test]
    fn toggling_the_interpreter_line_preserves_an_extensionless_script() {
        for (text, prefix) in [
            ("#!/bin/sh\necho ok", "# "),
            ("#!/usr/bin/env node\nx()", "// "),
        ] {
            let mut b = file(text);
            b.toggle_comment(syntax::detect("script", text));
            let marked = b.text.file().to_string();
            assert_eq!(marked, format!("{prefix}{text}"));
            b.toggle_comment(syntax::detect("script", &marked));
            assert_eq!(b.text.file().to_string(), text);
        }
    }

    #[test]
    fn unwrapping_requires_the_outer_markers_to_match() {
        for (language, text) in [
            ("CSS", "/* a */ color: red; /* b */"),
            ("HTML", "<!-- a --><p/><!-- b -->"),
            ("HTML (Rails)", "<%# a %><%= b %><%# c %>"),
        ] {
            let mut b = file(text);
            b.toggle_comment(language);
            assert!(b.text.file().to_string().contains(text), "{language}");
        }
        // Commenting a line that contains a comment is still reversible.
        for (language, text) in [
            ("CSS", "p /* a */ {}"),
            ("OCaml", "(* a *) x (* b *) y"),
            ("HTML (Rails)", "<%= a %> <%= b %> c"),
        ] {
            let mut b = file(text);
            b.toggle_comment(language);
            assert_ne!(b.text.file().to_string(), text);
            b.toggle_comment(language);
            assert_eq!(b.text.file().to_string(), text);
        }
        let mut b = file("REMOTE.exe\r\nREM");
        b.toggle_comment("Batch File");
        assert_eq!(b.text.file().to_string(), "REM REMOTE.exe\r\nREM");
        b.set_selection(b.text.len()..b.text.len());
        b.toggle_comment("Batch File");
        assert_eq!(b.text.file().to_string(), "REM REMOTE.exe\r\n");
    }

    #[test]
    fn every_cursor_toggles_its_line_once_and_stays_in_place() {
        for (language, marked) in [
            ("Rust", "// a\nb\n// c\n// d"),
            ("CSS", "/* a */\nb\n/* c */\n/* d */"),
        ] {
            let mut b = file("a\nb\nc\nd");
            b.set_selection(5..5);
            b.toggle_cursor(0);
            b.toggle_cursor(7);
            b.toggle_cursor(1);
            b.toggle_comment(language);
            assert_eq!(b.text.file().to_string(), marked);
            b.toggle_comment(language);
            assert_eq!(b.text.file().to_string(), "a\nb\nc\nd");
            b.input(None, "x");
            assert_eq!(b.text.file().to_string(), "xax\nb\ncx\ndx");
        }
    }

    #[test]
    fn empty_last_line_accepts_typing_inside_paired_markers() {
        let mut b = file("p {}\n");
        b.set_selection(5..5);
        b.toggle_comment("CSS");
        b.replace(None, "标题");
        assert_eq!(b.text.file().to_string(), "p {}\n/* 标题 */");
        b.toggle_comment("CSS");
        assert_eq!(b.text.file().to_string(), "p {}\n标题");
    }

    #[test]
    fn block_comment_wraps_only_selected_lines_and_unwraps_unspaced_markers() {
        let mut b = file("  <a>\n中文</a>  \n<p/>");
        b.set_selection(0.."  <a>\n中文</a>  \n".len());
        b.toggle_comment("HTML");
        assert_eq!(
            b.text.file().to_string(),
            "  <!-- <a>\n中文</a> -->  \n<p/>"
        );
        b.toggle_comment("HTML");
        assert_eq!(b.text.file().to_string(), "  <a>\n中文</a>  \n<p/>");
        let mut b = file("/*x*/");
        b.toggle_comment("CSS");
        assert_eq!(b.text.file().to_string(), "x");
    }
}
