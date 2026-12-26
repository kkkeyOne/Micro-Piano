"""Which note-on features separate real notes from voice / noise / ghost detections?

python tools/featstat.py livetests/set1/feats_live1.csv [more.csv ...]
Prints per-feature quantiles for each label group and, for single-feature thresholds,
how many false notes a rule removes per real note lost.
"""
import sys
import numpy as np

rows = []
names = None
for path in sys.argv[1:]:
    with open(path, encoding='utf-8') as f:
        hdr = f.readline().strip().split(',')
        names = hdr[4:]
        for line in f:
            p = line.strip().split(',')
            seg, label = p[0], p[1]
            group = 'tp' if label == 'tp' else ('voice' if seg.startswith('voice_') and label == 'fp_bg' else ('noise' if label == 'fp_bg' else 'ghost'))
            if seg == 'voice_over_piano' and label == 'fp_other':
                group = 'voice'
            rows.append((group, seg, [float(x) for x in p[4:]]))

groups = ['tp', 'ghost', 'voice', 'noise']
X = {g: np.array([r[2] for r in rows if r[0] == g]) for g in groups}
print('counts:', {g: len(X[g]) for g in groups})
qs = [0.05, 0.25, 0.5, 0.75, 0.95]
for i, n in enumerate(names):
    print(f'\n{n}')
    for g in groups:
        if len(X[g]):
            v = np.quantile(X[g][:, i], qs)
            print(f'  {g:6} ' + ' '.join(f'{x:9.3f}' for x in v))

# single-threshold rules: keep notes with feature >= thr (or <= thr)
print('\nrules (lose <= 3% of real notes): removed false notes per group')
tp = X['tp']
bad = {g: X[g] for g in ['ghost', 'voice', 'noise']}
for i, n in enumerate(names):
    for direction in ('>=', '<='):
        if direction == '>=':
            thr = np.quantile(tp[:, i], 0.03)
            keep = lambda a: a[:, i] >= thr
        else:
            thr = np.quantile(tp[:, i], 0.97)
            keep = lambda a: a[:, i] <= thr
        rem = {g: (1 - keep(b).mean()) if len(b) else 0 for g, b in bad.items()}
        if max(rem.values()) > 0.2:
            print(f'  {n:12} {direction} {thr:9.4f}: ' + '  '.join(f'{g} -{v*100:4.0f}%' for g, v in rem.items()))
