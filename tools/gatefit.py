"""Fit a linear 'is this a real struck note?' gate on dumped note-on features.

python tools/gatefit.py            (paths are fixed below)
Trains logistic regression on one half of the recordings and reports, on the other half,
how many false notes each group loses at a threshold that keeps 97 % / 98 % of real notes.
Prints Rust constants for the chosen model.
"""
import numpy as np

S1 = 'livetests/set1/'
YT = 'livetests/yt/'


def load(path, override_group=None):
    out = []
    with open(path, encoding='utf-8') as f:
        hdr = f.readline().strip().split(',')
        for line in f:
            p = line.strip().split(',')
            seg, lab = p[0], p[1]
            if override_group:
                g = override_group
            elif lab == 'tp':
                g = 'tp_vop' if seg == 'voice_over_piano' else 'tp'
            elif seg.startswith('voice') and lab in ('fp_bg', 'fp_other'):
                g = 'voice'
            elif lab == 'fp_bg':
                g = 'noise'
            else:
                g = 'ghost'
            out.append((g, seg, dict(zip(hdr[4:], map(float, p[4:])))))
    return out


def feats(r):
    f = feats_all(r)
    import os as _o
    if _o.environ.get('SUB'):
        idx = [NAMES.index(n) for n in _o.environ['SUB'].split(',')]
        return [f[i] for i in idx]
    return f


def feats_all(r):
    L = lambda x: np.log(max(x, 1e-4))
    att = r['att_share']
    return [
        L(r['rise3']), L(r['rise6']) / 4, min(r['onset_age'], 40) / 10, r['onset_str'],
        L(r['tonal']), r['rel'], L(r['abs']), L(r['noise']),
        max(att, 0), 1.0 if att < 0 else 0.0, r['harm_n'] / 8, r['flat'],
        L(r['e_rise']), r['spread'] / 5, r['fit_err'], r['noise_share'],
        r['pitch_mv'], L(r['kjump']), L(r['rjump']), np.log1p(max(r['fstab'], 0)) / 3,
        min(abs(r['fdev']), 60) / 30, r['hf'] * 5, r['drift_s'] / 30, r['glide_s'], r['noisy_s'],
    ]


NAMES = ['log_rise3', 'log_rise6/4', 'age/10', 'onset_str', 'log_tonal', 'rel', 'log_abs', 'log_noise', 'att', 'no_att',
         'harm_n/8', 'flat', 'log_erise', 'spread/5', 'fit_err', 'noise_share', 'pitch_mv', 'log_kjump', 'log_rjump',
         'fstab', 'fdev/30', 'hf*5', 'drift/30', 'glide', 'noisy']

live = load(S1 + 'feats_live1.csv')
dig = load(S1 + 'feats_dig.csv')
yt = {n: load(YT + f'feats_{n}.csv', 'speech') for n in ['podcast_ru', 'interview_ru', 'cafe']}
noct = load(YT + 'feats_piano_nocturne.csv', 'piano_yt')
gs = load('livetests/gs1/feats_gs.csv')
for i, r in enumerate(gs):
    if r[0] == 'tp':
        gs[i] = ('tp_gs', r[1], r[2])
gs_train = [r for r in gs if r[1].endswith(('_0', '_1', '_2'))]
gs_test = [r for r in gs if not r[1].endswith(('_0', '_1', '_2'))]

train_segs = {'user_single', 'user_chords', 'song_1', 'voice_ru'}


def split(rows):
    tr = [r for r in rows if r[1] in train_segs]
    te = [r for r in rows if r[1] not in train_segs]
    return tr, te


tr_live, te_live = split(live)
tr_dig, te_dig = split(dig)
train = tr_live + tr_dig + yt['podcast_ru'] + gs_train
test = te_live + yt['interview_ru'] + yt['cafe'] + noct + gs_test


def xy(rows, wmap):
    X = np.array([feats(r[2]) for r in rows])
    y = np.array([1.0 if r[0] in ('tp', 'tp_vop', 'tp_gs') else 0.0 for r in rows])
    w = np.array([wmap.get(r[0], 1.0) for r in rows])
    return X, y, w


Xtr, ytr, wtr = xy(train, {'tp': 3.0, 'tp_gs': 3.0, 'ghost': 0.7, 'voice': 1.0, 'speech': 1.0, 'noise': 1.0})
mu = Xtr.mean(0)
sd = Xtr.std(0) + 1e-6


def fit(X, y, w, l2=0.02, iters=4000, lr=0.3):
    Z = (X - mu) / sd
    b = np.zeros(Z.shape[1])
    c = 0.0
    for _ in range(iters):
        p = 1 / (1 + np.exp(-(Z @ b + c)))
        g = (p - y) * w
        b -= lr * (Z.T @ g / w.sum() + l2 * b)
        c -= lr * g.sum() / w.sum()
    return b, c


b, c = fit(Xtr, ytr, wtr)


def score(rows):
    Z = (np.array([feats(r[2]) for r in rows]) - mu) / sd
    return Z @ b + c


import os
SUB = [NAMES.index(n) for n in os.environ['SUB'].split(',')] if os.environ.get('SUB') else list(range(len(NAMES)))


def report(rows, name):
    s = score(rows)
    groups = sorted(set(r[0] for r in rows))
    tp = s[[r[0] == 'tp' for r in rows]]
    print(f'== {name}')
    for keep in (0.97, 0.98, 0.99):
        thr = np.quantile(tp, 1 - keep) if len(tp) else 0
        line = f'  keep {keep:.0%} real notes (thr {thr:+.2f}): '
        for g in groups:
            m = np.array([r[0] == g for r in rows])
            line += f'{g} -{(s[m] < thr).mean() * 100:4.1f}% (n={m.sum()})  '
        print(line)
    return tp


report(train, 'train')
tp_te = report(test, 'test')
order = np.argsort(-np.abs(b))
names = [NAMES[i] for i in SUB]
print('weights (standardised):')
for i in order:
    print(f'  {names[i]:12} {b[i]:+.3f}')
# fixed thresholds on the test set
st = score(test)
for thr in (-1.0, -0.5, 0.0, 0.5):
    line = f'thr {thr:+.1f}: '
    for g in sorted(set(r[0] for r in test)):
        m = np.array([r[0] == g for r in test])
        line += f'{g} -{(st[m] < thr).mean() * 100:4.1f}%  '
    print(line)
np.save('livetests/gate_model.npy', {'names': names, 'mu': mu, 'sd': sd, 'b': b, 'c': c}, allow_pickle=True)
