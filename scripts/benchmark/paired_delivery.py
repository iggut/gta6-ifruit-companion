"""Join simultaneous Android movies, relay decisions and timed socket writes."""
import argparse
import csv
import gzip
from itertools import permutations
import json
from pathlib import Path

from camera_writes import analyze as write_timing
from record_timeline import manual_stop, summarize


KINDS = ('paced', 'replaced', 'stale', 'selected', 'unsampled', 'untraced')
GAP_FIELDS = ('take', 'phone', 'start_us', 'duration_us', 'source_us', 'arrival_us',
              'max_step_us', 'selection_us', 'overlap_us', *KINDS)


def match(phones, reports):
    """Find all valid assignments using every receipt, including unsampled pictures."""
    if len(phones) != 2 or len(reports) != 2:
        raise ValueError('Expected two recordings and two subscriptions')
    if {p['phone'] for p in phones} != {'Fold7', 'REDMAGIC'}:
        raise ValueError('Expected both phones')
    if phones[0]['trial'] != phones[1]['trial'] or phones[0]['desktop'] != phones[1]['desktop']:
        raise ValueError('Mismatched desktop observations')
    selected = [{s for s, kind in r['decisions'] if kind == 'selected'} for r in reports]
    received = [{s for s, _, _ in p['rows']} for p in phones]
    choices = [order for order in permutations(range(2))
               if all(received[i] <= selected[j] for i, j in enumerate(order))]
    if not choices:
        raise ValueError('Incomplete subscription match')
    return choices


def correlate(phone, report):
    rows, times, desktop = phone['rows'], phone['times'], phone['desktop']
    decisions = report['decisions']
    delivery = summarize(rows, times, desktop, decisions)
    if delivery['observed_matches'] != len({s for s, _, _ in rows}):
        raise ValueError('Receipt missing from independent observer')
    stamps = {s for s, _ in decisions}
    if any(s not in stamps for s in desktop if rows[0][0] <= s <= rows[-1][0]):
        raise ValueError('Missing decision within recording')
    timing = write_timing(dict(rows=rows, times=times, decisions=decisions,
                               decision_us=report['decision_us'], subscription=report['subscription']))
    return delivery, timing


def analyze(pairs):
    clips, gaps = [], []
    seen = set()
    for take, pair in enumerate(pairs, 1):
        phones, reports = pair['phones'], pair['reports']
        choices = match(phones, reports)
        unique = len(choices) == 1
        trial = phones[0]['trial']
        if trial in seen:
            raise ValueError('Repeated trial')
        seen.add(trial)
        if sorted(r['subscription']['sequence'] for r in reports) != [2*take-1, 2*take]:
            raise ValueError('Missing or unexpected subscription')
        for r in reports:
            sub = r['subscription']
            if (sub['socket_bytes'] <= 0 or not sub['adaptive']
                    or sub['sharing_enabled'] or sub['shared_inputs']
                    or sub['guard_enabled'] or sub['guarded_inputs']):
                raise ValueError('Expected default adaptive pacing')
        for i, p in enumerate(phones):
            rows, times, desktop = p['rows'], p['times'], p['desktop']
            if not times or not desktop or p['changes'] <= 0 or p['changes'] >= len(times):
                raise ValueError('Missing desktop or motion evidence')
            if abs(p['duration_ms'] * 1000 - times[-1] - 33_333) > 1500:
                raise ValueError('Unexpected last frame duration')
            tail = manual_stop(rows, times, p['counters'], desktop)
            # Both subscriptions can select all pictures seen by either phone.
            # Validate every plausible mapping but keep relay details anonymous.
            results = [correlate(p, reports[order[i]]) for order in choices]
            sub = reports[choices[0][i]]['subscription'] if unique else None
            delivery, timing = results[0] if unique else (summarize(rows, times, desktop, []), None)
            clips.append(dict(take=take, phone=p['phone'], sequence=sub['sequence'] if unique else None,
                              duration_ms=p['duration_ms'], frames=len(times), changed=p['changes'],
                              received=len(rows), recovered=p['counters']['tailFrames'],
                              gained_us=tail['gained_us'], late_us=tail['late_us'],
                              gaps=len(delivery['pauses']),
                              slow_writes=timing['writes'] if unique else None,
                              max_write_us=sub['max_write_us'] if unique else None))
            for index, gap in enumerate(delivery['pauses']):
                relay = timing['pauses'][index] if unique else None
                if relay and (gap['start_us'], gap['length_us']) != (relay['start_us'], relay['duration_us']):
                    raise ValueError('Mismatched pause boundaries')
                # There is no publication timestamp for the picture visible at Record.
                counts = gap.get('between') if unique else None
                gaps.append(dict(take=take, phone=p['phone'], start_us=gap['start_us'],
                                 duration_us=gap['length_us'], source_us=gap.get('source_span_us'),
                                 arrival_us=gap.get('arrival_span_us'),
                                 max_step_us=gap.get('largest_observed_step_us'),
                                 selection_us=relay['selection_us'] if unique else None,
                                 overlap_us=relay['overlap_us'] if unique else None,
                                 **{k: None if counts is None else counts.get(k, 0) for k in KINDS}))
    if not clips:
        raise ValueError('Empty capture')
    return clips, gaps


def tables(archive, clip_path, gap_path):
    with gzip.open(archive) as source:
        clips, gaps = analyze(json.load(source))
    for path, fields, rows in [(clip_path, clips[0].keys(), clips), (gap_path, GAP_FIELDS, gaps)]:
        with path.open('w', newline='') as stream:
            writer = csv.DictWriter(stream, fieldnames=fields, lineterminator='\n')
            writer.writeheader()
            writer.writerows(rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('archive', type=Path)
    parser.add_argument('clips', type=Path)
    parser.add_argument('gaps', type=Path)
    args = parser.parse_args()
    tables(args.archive, args.clips, args.gaps)
