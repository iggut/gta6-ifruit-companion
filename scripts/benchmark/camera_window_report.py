"""Check one- and two-phone Camera Pro takes against Linux sender counters."""
import argparse
import csv
import gzip
from itertools import pairwise
import json
from pathlib import Path

from camera_window import PHONES
from paired_delivery import correlate, match
from record_timeline import manual_stop


def summarize(capture, name):
    check = capture['control']
    if not 0 <= check['drained_ms'] < 50 or check['blocked_ms'] < 150:
        raise ValueError('Missing positive or negative control')
    streams = capture['streams'][name]
    candidates = [rows for rows in streams if max(row[3] + row[4] for row in rows) >= 1_000_000]
    if len(candidates) != 1:
        raise ValueError('Expected a single bulk sender per phone')
    rows, = candidates
    if (len(rows) < 2 or rows[0][0] == 0 or rows[0][3] + rows[0][4] >= 100_000
            or rows[-1][0] != capture['last']
            or rows[-1][4] - rows[0][4] < 1_000_000 or not rows[-1][8]
            or not any(row[7] for row in rows)):
        raise ValueError('Incomplete bulk stream or unsupported TCP counters')
    longest = hole = 0
    pending = None
    previous = None
    for row in rows:
        index, before, end, queue, acked, unsent, retries, window, busy, rwnd, sndbuf = row
        if (not all(type(value) is int and value >= 0 for value in row)
                or end < before or unsent > queue or rwnd + sndbuf > busy + 1):
            raise ValueError('Invalid socket sample')
        if previous:
            if (previous[0] + 1 != index or previous[2] > before
                    or any(row[i] < previous[i] for i in (4, 6, 8, 9, 10))):
                raise ValueError('Missed poll or counter regression')
            hole = max(hole, end - previous[1])
        if not queue:
            pending = None
        elif pending is None or acked != pending[4]:
            pending = row
        else:
            longest = max(longest, before - pending[2])
        previous = row
    if hole > 250_000:
        raise ValueError('Excessive sampling gap')
    return dict(samples=len(rows), hole_us=hole, observed_us=rows[-1][1] - rows[0][2],
                acked=acked, queued=queue, retrans=retries,
                busy_ms=busy, window_ms=rwnd, sendbuf_ms=sndbuf,
                min_window=min(row[7] for row in rows),
                longest_ack_pause_us=longest)


def clip(phone, report, capture, unique):
    name = phone['phone']
    times, rows = phone['times'], phone['rows']
    if (not times or not 0 < phone['changes'] < len(times)
            or abs(phone['duration_ms'] * 1000 - times[-1] - 33333) > 1500):
        raise ValueError('Missing motion or inconsistent movie duration')
    manual_stop(rows, times, phone['counters'], phone['desktop'])
    _, timing = correlate(phone, report)
    stats = summarize(capture, name)
    sub = report['subscription']
    if (not sub['adaptive'] or sub['sharing_enabled'] or sub['guard_enabled']
            or sub['shared_inputs'] or sub['guarded_inputs']):
        raise ValueError('Expected unshared adaptive pacing')
    # Recording begins with one untimed picture. Only compare timed selections.
    selected = {stamp: at for (stamp, kind), (at, queued) in
                zip(report['decisions'], report['decision_us'], strict=True)
                if kind == 'selected'}
    begin, end = selected[rows[0][0]], selected[rows[-1][0]]
    # Capture ends after the files are checked but before closing the previews.
    # Allow modest differences for handshake bytes and this final live tail.
    observed = stats['acked'] + stats['queued']
    if unique and (stats['observed_us'] <= end or sub['socket_bytes'] <= 0
                   or abs(observed - sub['socket_bytes']) > .2 * sub['socket_bytes']):
        raise ValueError('Socket duration or byte count inconsistent with subscription')
    writes = sum(max(0, min(end, event['begin_us'] + event['duration_us'])
                     - max(begin, event['begin_us'])) for event in sub['slow_writes'])
    gaps = timing['pauses']
    if gaps and not unique:
        raise ValueError('Cannot attribute a recording gap to an ambiguous subscription')
    overlap = sum(g['overlap_us'] or 0 for g in gaps)
    # Charge the full lifetime counter to the disjoint gaps on this socket.
    # ss truncates microseconds to ms. Round up once per socket, not per gap.
    cap = min(overlap, (stats['window_ms'] + 1) * 1000)
    return dict(phone=name, sequence=sub['sequence'] if unique else None,
                frames=len(times), receipts=len(rows),
                max_gap_us=max(b - a for a, b in pairwise(times)), gaps=len(gaps),
                timed_gaps=sum(g['selection_us'] is not None for g in gaps),
                selection_us=sum(g['selection_us'] or 0 for g in gaps),
                overlap_us=overlap, window_cap_us=cap,
                recording_writes_us=writes if unique else None,
                socket_bytes=sub['socket_bytes'] if unique else None, **stats)


def analyze(entries):
    results = []
    trials = set()
    for entry in entries:
        phones, reports, windows = entry['phones'], entry['reports'], entry['windows']
        n = len(phones)
        if (n not in (1, 2) or len(reports) != n
                or set(windows['streams']) != {p['phone'] for p in phones}
                or not set(windows['streams']).issubset(PHONES)):
            raise ValueError('Unexpected phone or subscription count')
        trial = phones[0]['trial']
        start = len(results) + 1
        if (trial in trials or sorted(r['subscription']['sequence'] for r in reports)
                != list(range(start, start + n))):
            raise ValueError('Repeated trial or missing subscription')
        trials.add(trial)
        choices = match(phones, reports) if n == 2 else [(0,)]
        for i, phone in enumerate(phones):
            # A gap-free pair can have identical receipt sets. Validate both
            # timelines but leave all subscription-specific fields blank.
            candidates = [clip(phone, reports[order[i]], windows, len(choices) == 1)
                          for order in choices]
            results.append(dict(trial=trial, viewers=n, **candidates[0]))
    if not results:
        raise ValueError('No takes')
    return results


def table(archive, path):
    with gzip.open(archive) as stream:
        rows = analyze(json.load(stream))
    with path.open('w', newline='') as out:
        writer = csv.DictWriter(out, fieldnames=rows[0].keys(), lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('archive', type=Path)
    parser.add_argument('csv', type=Path)
    args = parser.parse_args()
    table(args.archive, args.csv)
