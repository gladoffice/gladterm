#!/usr/bin/env python3
"""Make the notification sounds in assets/sounds from sums of fading sines."""

import array
import math
import sys
import wave
from pathlib import Path

RATE = 44_100
PEAK = 0.4
SOUNDS = Path(__file__).resolve().parents[1] / "assets/sounds"


def tone(start, pitch, fade, partials, attack=0.004, fall=0.0):
    """A note of `partials` (multiple of the pitch, loudness, share of the fade).
    `fall` lowers or raises the pitch at the start by that part of it."""

    def at(t):
        t -= start
        if t < 0:
            return 0.0
        # The integral of a pitch that settles within about 30 ms.
        turns = pitch * (t + fall * 0.03 * (1 - math.exp(-t / 0.03)))
        rise = 0.5 - 0.5 * math.cos(math.pi * min(t / attack, 1))
        return rise * sum(
            loud * math.exp(-t / (fade * share)) * math.sin(math.tau * turns * multiple)
            for multiple, loud, share in partials
        )

    return at


SOFT = ((1, 1, 1), (2, 0.18, 0.6), (3, 0.05, 0.4))
WOOD = ((1, 1, 1), (3.93, 0.28, 0.3), (9.2, 0.06, 0.12))
GLASS = ((1, 1, 1), (2.76, 0.35, 0.6), (5.4, 0.12, 0.35))
STRING = tuple((n, 1 / n**1.6, 1 / n**0.7) for n in range(1, 9))

# Length in seconds and notes.
NOTES = {
    "chime": (0.75, [tone(0, 659.26, 0.16, SOFT), tone(0.13, 987.77, 0.18, SOFT)]),
    "drop": (0.32, [tone(0, 740, 0.06, ((1, 1, 1),), 0.006, -0.55)]),
    "glass": (0.75, [tone(0, 1318.51, 0.16, GLASS)]),
    "marimba": (0.55, [tone(0, 523.25, 0.1, WOOD), tone(0.1, 783.99, 0.1, WOOD)]),
    "pluck": (0.6, [tone(0, 440, 0.14, STRING, 0.002)]),
}


def samples(length, notes):
    count = round(length * RATE)
    sound = [sum(note(i / RATE) for note in notes) for i in range(count)]
    # End in silence without a click.
    tail = round(0.05 * RATE)
    for i in range(tail):
        sound[-1 - i] *= i / tail
    scale = PEAK * 32767 / max(map(abs, sound))
    return array.array("h", (round(value * scale) for value in sound))


if __name__ == "__main__":
    SOUNDS.mkdir(exist_ok=True)
    for name, (length, notes) in NOTES.items():
        data = samples(length, notes)
        if sys.byteorder == "big":
            data.byteswap()
        with wave.open(str(SOUNDS / f"{name}.wav"), "wb") as file:
            file.setparams((1, 2, RATE, 0, "NONE", ""))
            file.writeframes(data.tobytes())
