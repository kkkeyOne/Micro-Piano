"""Try combined gating rules on dumped note-on features: python tools/rules.py feats.csv"""
import sys
import numpy as np
rows = []
for path in sys.argv[1:]:
    with open(path, encoding='utf-8') as f:
        hdr = f.readline().strip().split(',')
        for line in f:
            p = line.strip().split(',')
            seg, lab = p[0], p[1]
            g = 'tp' if lab == 'tp' else ('voice' if seg.startswith('voice') and lab in ('fp_bg', 'fp_other') else ('noise' if lab == 'fp_bg' else 'ghost'))
            rows.append((g, dict(zip(hdr[4:], map(float, p[4:])))))
groups = ['tp', 'ghost', 'voice', 'noise']
def ev(name, rule):
    out = []
    for g in groups:
        sel = [r for gg, r in rows if gg == g]
        rej = sum(1 for r in sel if rule(r))
        out.append(f'{g} -{rej/max(1,len(sel))*100:5.1f}%')
    print(f'{name:55} ' + '  '.join(out))
ev('no attack: att<0.3 & age>8', lambda r: r['att_share'] < 0.3 and r['onset_age'] > 8)
ev('no attack: att<0.5 & age>6', lambda r: r['att_share'] < 0.5 and r['onset_age'] > 6)
ev('age>12', lambda r: r['onset_age'] > 12)
ev('att<0.3', lambda r: r['att_share'] < 0.3)
ev('fit_err>0.6', lambda r: r['fit_err'] > 0.6)
ev('att<0.3 | fit>0.62', lambda r: r['att_share'] < 0.3 or r['fit_err'] > 0.62)
ev('(att<0.3 & age>8) | fit>0.62', lambda r: (r['att_share'] < 0.3 and r['onset_age'] > 8) or r['fit_err'] > 0.62)
ev('abs<6', lambda r: r['abs'] < 6)
ev('(att<0.3&age>8)|fit>0.62|abs<6', lambda r: (r['att_share'] < 0.3 and r['onset_age'] > 8) or r['fit_err'] > 0.62 or r['abs'] < 6)
