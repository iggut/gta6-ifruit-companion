"""Compare Camera Pro tracks with an independent desktop publication log."""
import argparse
import gzip
import json
from pathlib import Path

import numpy as np

# Bound both total work and the largest array, independently of clip duration.
MAX_PAIRS = 100_000_000
BLOCK_PAIRS = 400_000


def timeline(values):
    # More than one picture inside the matching window would inflate the vote.
    if (not values or values[0] != 0
            or any(type(v) is not int or v < 0 or v > 3_600_000_000 for v in values)
            or any(b - a <= 16 for a, b in zip(values, values[1:]))):
        raise ValueError('Expected increasing relative integer microseconds')
    return np.asarray(values, dtype=np.int64)


def offset_ranges(src, pts, lo, hi):
    """Partition candidate offsets, never the two recordings."""
    count = (np.searchsorted(src, pts + hi) - np.searchsorted(src, pts + lo)).sum()
    if not count:
        return
    if count <= BLOCK_PAIRS:
        yield lo, hi
        return
    mid = (lo + hi) // 2
    yield from offset_ranges(src, pts, lo, mid)
    yield from offset_ranges(src, pts, mid, hi)


def best_window(src, pts, lo, hi, exclude=None):
    # Each movie frame contributes a contiguous slice of the sorted
    # publications. Include 16 us of right context for windows crossing hi.
    first = np.searchsorted(src, pts + lo)
    lengths = np.searchsorted(src, pts + hi + 16) - first
    ends = lengths.cumsum()
    # Expand the slices in a single flat array. Shift each range of
    # output indices back to its corresponding starting index in src.
    indices = np.arange(ends[-1]) + np.repeat(first + lengths - ends, lengths)
    offsets = src[indices] - np.repeat(pts, lengths)
    offsets.sort()
    starts = offsets[:np.searchsorted(offsets, hi)]
    votes = np.searchsorted(offsets, starts + 16, side='right') - np.arange(len(starts))
    if exclude is not None:
        votes[np.abs(starts - exclude) <= 16] = 0
    peak = votes.argmax()
    return int(votes[peak]), int(starts[peak])


def alignment(src, pts):
    samples = len(pts)
    # Iterate over the shorter axis. Negating and reversing both timelines
    # preserves the same set of publication minus movie offsets.
    if len(pts) > len(src):
        src, pts = -pts[::-1], -src[::-1]
    ranges = offset_ranges(src, pts, int(src[0] - pts[-1]), int(src[-1] - pts[0]) + 1)
    peaks = [(*best_window(src, pts, lo, hi), lo, hi) for lo, hi in ranges]
    votes, start, _, _ = max(peaks, key=lambda peak: peak[0])
    # Only rescan a range if its winner overlaps the global winner.
    alternative = 0
    for score, candidate, lo, hi in peaks:
        if abs(candidate - start) <= 16:
            score, _ = best_window(src, pts, lo, hi, exclude=start)
        alternative = max(alternative, score)
    if votes < .90 * samples or alternative >= .5 * votes:
        raise ValueError(f'Weak or ambiguous publication match ({votes}/{samples} votes, '
                         f'alternative {alternative})')
    return start + 8, alternative


def compare(published, movie):
    """Find a unique constant offset. Fail closed on ambiguous or drifting clocks."""
    if len(movie) < 21:
        raise ValueError('Need at least 20 post-start samples')
    if len(published) * (len(movie) - 1) > MAX_PAIRS:
        raise ValueError('Too many frame pairs for one comparison')
    src, pts = timeline(published), timeline(movie)
    # The picture already on screen at Record has no source clock anchor.
    shift, alternative = alignment(src, pts[1:])

    targets = pts + shift
    left = np.searchsorted(src, targets - 8)
    matched = left < np.searchsorted(src, targets + 8, side='right')
    matched[0] = False
    pauses = []
    for i in np.flatnonzero(np.diff(pts) > 250_000):
        if not (matched[i] and matched[i + 1]):
            raise ValueError('Missing publication at pause endpoint')
        a, b = left[i:i + 2]
        pauses.append(dict(start_us=movie[i], duration_us=movie[i + 1] - movie[i],
                           between=int(b - a - 1), max_source_us=int(np.diff(src[a:b + 1]).max())))
    return dict(samples=len(movie) - 1, matched=int(matched.sum()),
                alternative=alternative, pauses=pauses)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('evidence', type=Path)
    args = parser.parse_args()
    runs = json.loads(gzip.decompress(args.evidence.read_bytes()))
    for runner, run in runs.items():
        for phone, track in run['tracks'].items():
            try:
                result = compare(run['published_us'], track)
            except ValueError as err:
                parser.error(f'{runner} {phone}: {err}')
            print(runner, phone, json.dumps(result))
