#!/usr/bin/env python3
"""Check a captured JPEG against Pattern, allowing small compression errors."""
import argparse
from pathlib import Path
from PIL import Image, ImageStat

COLOURS = [(230, 25, 75), (40, 208, 112), (30, 112, 240), (255, 210, 30)]


def verify(image, step, orientation):
    rgb = image.convert('RGB')
    w, h = rgb.size
    points = [
        (.25, .25, COLOURS[step % 4]),
        (.75, .25, COLOURS[(step + 1) % 4]),
        (.25, .75, COLOURS[(step + 2) % 4]),
        (.75, .75, COLOURS[(step + 3) % 4]),
        (.5, .04, (255, 255, 255)),
        (.5, .96, (12, 12, 12)),
    ]
    for fx, fy, expected in points:
        if orientation == 'turned':
            fx, fy = 1 - fy, fx
        x, y = int(fx * w), int(fy * h)
        actual = tuple(int(c) for c in ImageStat.Stat(rgb.crop((x-3,y-3,x+4,y+4))).mean)
        if max(abs(a-b) for a, b in zip(actual, expected)) > 32:
            raise ValueError(f'pixel {x},{y} expected {expected}, got {actual}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('file', type=Path)
    parser.add_argument('--step', type=int, default=0)
    parser.add_argument('--orientation', choices=['upright', 'turned'], default='upright',
                        help='turned means a raw landscape frame packed clockwise into portrait')
    opts = parser.parse_args()
    with Image.open(opts.file) as image:
        try:
            verify(image, opts.step, opts.orientation)
        except ValueError as exc:
            parser.error(str(exc))
        print(f'{opts.file.name} matched Pattern step {opts.step} ({opts.orientation}) at {image.size}')
