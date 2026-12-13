"""A real extension, using the same marker and UTF-8 byte positions as scan.lua."""

import re

PREFIX = re.compile(b"https://")


def handle(event):
    data = event["text"].encode()
    return {"sum": sum(match.start() + 1 for match in PREFIX.finditer(data))}
