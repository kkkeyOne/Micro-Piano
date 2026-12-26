import sys, numpy as np
segs=[l.strip().split(',') for l in open('segments.csv')]
F=np.genfromtxt(sys.argv[1],delimiter=',',names=True)
off=float(sys.argv[2]); cols=sys.argv[3:]
thr=np.quantile(F['energy'],0.3)
for name,a,b in segs:
    a=float(a)+off;b=float(b)+off
    m=(F['t']>=a)&(F['t']<b)&(F['energy']>thr)
    if m.sum()==0: continue
    print('%-18s' % name + ''.join('  %s %5.2f %5.2f %5.2f' % (c,*np.quantile(F[c][m],[.1,.5,.9])) for c in cols))
