"""Per-bar score of a two-hand Golden Brown take (the user's arrangement).

Reads `miclog` output (one line per chord: "<t>s  N1 N2 ...") from stdin, cuts it into
bars at each bass note and compares each bar's notes (as a multiset) with what that bar
contains in the user's version: bass, the left-hand chord twice, and the right-hand riff.
Timing is ignored, so this measures wrong/missing notes, not latency.

python barscore.py FROM TO < miclog.txt
"""
import sys
from collections import Counter

BARS = {
    'A#2': Counter({'A#2': 1, 'F3': 2, 'A#3': 2, 'C#4': 2, 'A#4': 3, 'C#5': 2, 'F5': 2}),
    'F2': Counter({'F2': 1, 'F3': 2, 'G#3': 2, 'C4': 2, 'F4': 1, 'G#4': 2, 'C5': 2}),
    'F#2': Counter({'F#2': 1, 'F#3': 2, 'A#3': 2, 'C#4': 2, 'F#4': 3, 'A#4': 2, 'C#5': 2}),
    'G#2': Counter({'G#2': 1, 'G#3': 2, 'C4': 2, 'D#4': 2, 'G#4': 3, 'C5': 2, 'D#5': 2}),
}

t0, t1 = float(sys.argv[1]), float(sys.argv[2])
events = []
for line in sys.stdin:
    parts = line.split()
    if not parts or not parts[0].endswith('s'):
        continue
    try:
        t = float(parts[0][:-1])
    except ValueError:
        continue
    if t0 <= t <= t1:
        for n in parts[1:]:
            events.append((t, n))

bars = []
cur = None
start = -1e9
for t, n in events:
    # a repeated bass (re-detected while the bar is still young) does not start a new bar
    if n in BARS and (cur is None or n != cur[0] or t - start > 0.8):
        cur = [n, Counter()]
        bars.append(cur)
        start = t
    if cur is not None:
        cur[1][n] += 1

exp_total = miss = extra = 0
extra_names = Counter()
miss_names = Counter()
# the last bar may be cut off by the window
for bass, got in bars[:-1]:
    exp = BARS[bass]
    exp_total += sum(exp.values())
    m = exp - got
    x = got - exp
    miss += sum(m.values())
    extra += sum(x.values())
    extra_names.update(x)
    miss_names.update(m)
print(f'{len(bars) - 1} bars, expected {exp_total} notes: missing {miss} ({100 * miss / max(1, exp_total):.0f}%), '
      f'extra {extra} ({100 * extra / max(1, exp_total):.0f}%)  top extra: '
      + ' '.join(f'{k}x{v}' for k, v in extra_names.most_common(8)))
print('   top missing: ' + ' '.join(f'{k}x{v}' for k, v in miss_names.most_common(12)))
