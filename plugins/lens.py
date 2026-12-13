"""A trusted extension. Operates exclusively on displayed text and explicit drafts."""

import re

LINK = re.compile(r"https?://[^\s<>\"']+")


def paragraph(text, style="body"):
    links = []
    for m in LINK.finditer(text):
        url = m.group().rstrip(".,;:!?)")
        if len(url) > len("https://"):
            links.append([m.start(), m.start() + len(url)])
    return {"text": text, "style": style, "links": links}


def theme_picker(lines):
    title = next((s.strip() for s in lines if "Welcome to Claude Code" in s), None)
    if not title or not any("Choose the text style" in s for s in lines):
        return None
    options = [
        s.strip() for s in lines if re.search(r"\b(?:Auto|Light mode|Dark mode)\b", s)
    ]
    diff = [s.strip() for s in lines if re.match(r"^\s*\d+\s+[-+]\s+", s)]
    if not options or not diff:
        return None
    blocks = [paragraph(title, "title"), paragraph("THEME SELECTOR", "label")]
    blocks += [paragraph(s, "accent" if "❯" in s else "body") for s in options]
    blocks.append(paragraph("CODE PREVIEW", "label"))
    for s in diff:
        blocks.append(paragraph(s, "added" if re.match(r"\d+\s+\+", s) else "removed"))
    return {"blocks": blocks, "readonly": True}


def handle(event):
    if event["kind"] == "draft":
        text = event["text"]
        if text.startswith("/upper "):
            text = text[7:].upper()
        return {"text": text}
    lines = event["lines"]
    claude = theme_picker(lines)
    if claude:
        return claude
    blocks = []
    for line in lines:
        style = "body"
        if line.startswith("# "):
            line, style = line[2:], "title"
        elif line.startswith("## "):
            line, style = line[3:], "label"
        elif line.startswith("+ "):
            style = "added"
        elif line.startswith("- "):
            style = "removed"
        elif line.startswith(("$ ", ">>> ")):
            style = "code"
        if line.strip():
            blocks.append(paragraph(line, style))
    return {"blocks": blocks, "readonly": False}
