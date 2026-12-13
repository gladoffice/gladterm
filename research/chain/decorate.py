"""One or more ordered paragraph decorators inside a real Worker."""

import os


def handle(event):
    blocks = event["blocks"]
    for stage in event["stages"]:
        if stage == event["crash"]:
            os._exit(5)
        marker = f"TAG-{stage:02}"
        style = "removed" if stage % 2 else "added"
        for block in blocks:
            if marker in block["text"]:
                block["style"] = style
    return {"blocks": blocks}
