"""Compare PengVIn publication gaps with memory pressure in the same title scope."""
import argparse
import csv
import json
from bisect import bisect_left, bisect_right
from itertools import pairwise
from pathlib import Path
from statistics import median

COUNTERS = ('full', 'iof', 'sys_full', 'high', 'max', 'oom', 'killed')
FIELDS = ('start', 'end', 'resident', 'swap', *COUNTERS)
MAX_STEP_US = 75_000


def load_samples(rows):
    samples = []
    for row in rows:
        try:
            s = {k: int(row[k]) for k in FIELDS}
            cap = row['limit']
            s['limit'] = None if cap == 'max' else int(cap)
        except (KeyError, TypeError, ValueError) as exc:
            raise ValueError('Expected pengvin_pressure.py --camera output') from exc
        if (min(s[k] for k in FIELDS) < 0 or s['end'] < s['start']
                or (s['limit'] is not None and s['limit'] < 0)):
            raise ValueError('Invalid sample')
        if samples:
            prev = samples[-1]
            if prev['end'] >= s['start'] or any(prev[k] > s[k] for k in COUNTERS):
                raise ValueError('Overlapping samples or counter reset')
        samples.append(s)
    return samples


def frames_for_route(rows, route, start, stop):
    frames = []
    last_arrival = -1
    for row in rows:
        arrival = int(row['arrival_us'])
        if not start <= arrival <= stop:
            continue
        if int(row['route']) != route or int(row['timed']) != 1:
            raise ValueError('Route changed or missing timestamp during capture')
        stamp = int(row['published_us'])
        if stamp <= 0 or last_arrival >= arrival or (frames and frames[-1][1] > stamp):
            raise ValueError('Invalid or unordered frame timing')
        last_arrival = arrival
        if not frames or frames[-1][1] != stamp:
            frames.append((arrival, stamp))
    if len(frames) < 2:
        raise ValueError('Need at least two distinct publications')
    return frames


def analyze(samples, frames):
    # Game time defines gap length. Only host arrival times share the sampler's
    # clock. Take the nearest complete sample outside each end of the interval.
    def left(t):
        return bisect_right(samples, t, key=lambda s: s['end']) - 1

    def right(t):
        return bisect_left(samples, t, key=lambda s: s['start'])

    lo, hi = left(frames[0][0]), right(frames[-1][0])
    if lo < 0 or hi >= len(samples):
        raise ValueError('Pressure samples do not surround the observed frames')
    window = samples[lo:hi+1]
    if (len({s['limit'] for s in window}) != 1
            or any(b['end'] - a['start'] > MAX_STEP_US for a, b in pairwise(window))):
        raise ValueError('Changed memory ceiling or incomplete sampling')
    first, last = window[0], window[-1]
    duration = last['end'] - first['start']
    groups = {'over_250_ms': [], 'other': []}
    for (start, a), (stop, b) in pairwise(frames):
        l, r = samples[left(start)], samples[right(stop)]
        stalled = r['full'] - l['full']
        pct = 100 * stalled / (r['end'] - l['start'])
        # Outer brackets can share a read across neighboring intervals.
        # For additive totals, use only reads wholly inside the arrivals.
        # Fewer than two complete reads cannot establish a counter delta.
        first_inside, last_inside = right(start), left(stop)
        inside = None
        if first_inside < last_inside:
            inside = samples[last_inside]['full'] - samples[first_inside]['full']
        groups['over_250_ms' if b - a > 250_000 else 'other'].append((pct, inside))
    result = {
        'publications': len(frames),
        'longest_ms': max(b[1] - a[1] for a, b in pairwise(frames)) / 1000,
        'sampled_ms': duration / 1000,
        'limit_bytes': first['limit'],
        'peak_sampled_bytes': max(row['resident'] for row in window),
        'peak_sampled_swap_bytes': max(row['swap'] for row in window),
        'title_memory_full_ms': (last['full'] - first['full']) / 1000,
        'title_io_full_ms': (last['iof'] - first['iof']) / 1000,
        'system_memory_full_ms': (last['sys_full'] - first['sys_full']) / 1000,
        'limit_events': {k: last[k] - first[k] for k in ('high', 'max', 'oom', 'killed')},
    }
    for name, values in groups.items():
        percentages = [pct for pct, _ in values]
        measured = [us for _, us in values if us is not None]
        result[name] = dict(
            intervals=len(values),
            median_title_memory_full_pct=round(median(percentages), 3) if values else None,
            interior_intervals=len(measured),
            interior_memory_full_ms=sum(measured) / 1000 if measured else None,
            interior_over_100_ms=sum(us > 100_000 for us in measured),
        )
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('pressure', type=Path)
    parser.add_argument('frames', type=Path)
    parser.add_argument('--route', required=True, type=int)
    parser.add_argument('--start-us', required=True, type=int, help='First host arrival to include')
    parser.add_argument('--stop-us', required=True, type=int, help='Last host arrival to include')
    args = parser.parse_args()
    try:
        with args.pressure.open() as source:
            samples = load_samples(csv.DictReader(source))
        with args.frames.open() as source:
            frames = frames_for_route(csv.DictReader(source), args.route, args.start_us, args.stop_us)
        print(json.dumps(analyze(samples, frames), indent=2))
    except (ValueError, OSError, KeyError, TypeError) as exc:
        parser.error(str(exc))
