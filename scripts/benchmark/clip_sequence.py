"""Compare short Camera Pro clips to a native 300-picture replay in playback order."""
import argparse
import csv
import io
from pathlib import Path
import subprocess
import sys

import numpy as np
from PIL import Image

from clip_source import native_pictures
from clips import verify


def reference(folder):
    pictures = []
    for body in native_pictures(folder):
        with Image.open(io.BytesIO(b"\xff\xd8" + body)) as frame:
            square = frame.crop((0, 0, 512, 512)).convert("L")
            pictures.append(np.asarray(square.resize((48, 48), Image.Resampling.BICUBIC)).ravel())
    return np.stack(pictures)


def sequence(source, movie):
    """Count adjacent nearest matches, including wraparound. Ties break a run."""
    if (source.ndim != 2 or movie.ndim != 2 or len(source) != 300 or len(movie) < 2
            or not source.shape[1] or source.shape[1] != movie.shape[1]):
        raise ValueError("Expected 300 reference thumbnails and at least two matching-size frames")
    # Keep only one frame's distances and widen before subtracting unsigned pixels.
    src = source.astype(np.int16)
    previous = None
    longest = run = ties = repeats = jumps = worst = 0
    opening_step = None
    for index, frame in enumerate(movie):
        errors = np.abs(src - frame.astype(np.int16)).sum(axis=1)
        best = int(errors.argmin())
        worst = max(worst, int(errors[best]))
        if np.count_nonzero(errors == errors[best]) > 1:
            ties += 1
            previous = None
            run = 0
            continue
        if index == 1 and previous is not None:
            opening_step = (best - previous) % len(src)
        if previous is not None and best == (previous + 1) % len(src):
            run += 1
        else:
            if previous == best:
                repeats += 1
            elif previous is not None:
                jumps += 1
            run = 1
        longest = max(longest, run)
        previous = best
    return dict(opening_step=opening_step, longest_run=longest, ties=ties, repeats=repeats, jumps=jumps,
                worst_mean_error=round(worst / source.shape[1], 3))


def report(source, path):
    metrics = verify(path)
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-xerror", "-threads", "2", "-i", path,
        "-vf", "scale=48:48", "-pix_fmt", "gray", "-enc_time_base", "demux",
        "-fps_mode", "passthrough", "-f", "rawvideo", "-"])
    movie = np.frombuffer(raw, dtype=np.uint8).reshape(metrics["frames"], 48 * 48)
    return dict(**metrics, **sequence(source, movie))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="same numbered JPEG folder as clip_source.py --native")
    parser.add_argument("movies", nargs="+", type=Path)
    args = parser.parse_args()
    source = reference(args.folder)
    writer = None
    for movie in args.movies:
        row = report(source, movie)
        if writer is None:
            writer = csv.DictWriter(sys.stdout, fieldnames=row, lineterminator="\n")
            writer.writeheader()
        writer.writerow(row)
