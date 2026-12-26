"""Micro-Piano logo generator: "MP" where the stem of the P is a microphone,
followed by a small gap and the bowl of the P. Black letters on white.

Writes SVG files next to this script:
  mark-<variant>.svg   app icon (white rounded square, black letters)
  glyph-<variant>.svg  letters only, transparent, for the title bar
python make_logo.py
"""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
INK = '#0B0C10'


def mp_paths(v):
    """Return (svg_elements, bbox) of the MP monogram in a 512 design space."""
    s = v['s']                      # letter stroke
    vt, vb = 140.0, 372.0           # visual top / bottom of the letters
    yt, yb = vt + s / 2, vb - s / 2
    cap = v.get('cap', 'round')
    join = v.get('join', 'round')
    els = []
    # --- M
    x0 = 0.0 + s / 2
    mw = v['mw']
    vy = yt + v['mv'] * (yb - yt)
    els.append(
        f'<path d="M{x0:.1f} {yb:.1f}V{yt:.1f}L{x0 + mw / 2:.1f} {vy:.1f}L{x0 + mw:.1f} {yt:.1f}V{yb:.1f}" '
        f'fill="none" stroke="{INK}" stroke-width="{s}" stroke-linecap="{cap}" stroke-linejoin="{join}"/>'
    )
    m_right = x0 + mw + s / 2
    # --- P: microphone as the stem
    r = v['r']                      # bowl centerline radius
    bowl_bottom = yt + 2 * r + s / 2
    wc = v['wc']                    # capsule width
    cl = m_right + v['lg']          # capsule left
    xm = cl + wc / 2
    ct, cb = vt, bowl_bottom if v.get('cap_to_bowl', True) else bowl_bottom - 6
    els.append(f'<rect x="{cl:.1f}" y="{ct:.1f}" width="{wc:.1f}" height="{cb - ct:.1f}" rx="{wc / 2:.1f}" fill="{INK}"/>')
    # grille slits (cut out in the background colour)
    for i in range(v.get('slits', 3)):
        y = ct + v['slit_y0'] + i * v['slit_dy']
        w = wc - 2 * v['slit_inset']
        els.append(f'<rect x="{cl + v["slit_inset"]:.1f}" y="{y:.1f}" width="{w:.1f}" height="{v["slit_h"]:.1f}" rx="{v["slit_h"] / 2:.1f}" fill="#FFFFFF" class="cut"/>')
    # optional U-shaped cradle around the lower part of the capsule
    if v.get('cradle'):
        cw = v['cradle']
        ry = (cb - ct) * 0.55
        gap = 9
        rx = wc / 2 + gap + cw / 2
        cy = cb - ry * 0.75
        els.append(
            f'<path d="M{xm - rx:.1f} {cy:.1f}A{rx:.1f} {rx:.1f} 0 0 0 {xm + rx:.1f} {cy:.1f}" fill="none" stroke="{INK}" '
            f'stroke-width="{cw}" stroke-linecap="round"/>'
        )
        stem_top = cy + rx
    else:
        stem_top = cb - 4
    st = v['st']
    base_h = v['base_h']
    els.append(f'<rect x="{xm - st / 2:.1f}" y="{stem_top:.1f}" width="{st:.1f}" height="{vb - base_h / 2 - stem_top:.1f}" fill="{INK}"/>')
    bw = v['bw']
    els.append(f'<rect x="{xm - bw / 2:.1f}" y="{vb - base_h:.1f}" width="{bw:.1f}" height="{base_h:.1f}" rx="{base_h / 2:.1f}" fill="{INK}"/>')
    # bowl: small gap after the capsule, flat ends facing the mic
    xa = cl + wc + v['g'] + (v.get('bs', s) / 2 if v.get('bcap') == 'round' else 0)
    xb = xa + v['ls']
    els.append(
        f'<path d="M{xa:.1f} {yt:.1f}H{xb:.1f}A{r:.1f} {r:.1f} 0 0 1 {xb:.1f} {yt + 2 * r:.1f}H{xa:.1f}" fill="none" '
        f'stroke="{INK}" stroke-width="{v.get("bs", s)}" stroke-linecap="{v.get("bcap", "butt")}"/>'
    )
    right = xb + r + s / 2
    left = min(0.0, xm - bw / 2)
    return els, (left, vt, right, vb)


def svg(v, icon=True, size=512):
    els, (l, t, r, b) = mp_paths(v)
    w, h = r - l, b - t
    box = v.get('box', 0.70)        # share of the icon width the monogram may use
    sc = min(512 * box / w, 512 * 0.60 / h)
    tx = (512 - w * sc) / 2 - l * sc
    ty = (512 - h * sc) / 2 - t * sc + v.get('dy', 0)
    body = '\n    '.join(els)
    if icon:
        bg = '<rect x="8" y="8" width="496" height="496" rx="116" fill="#FFFFFF" stroke="#D9DDE6" stroke-width="4"/>'
        return (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{size}" height="{size}">\n  {bg}\n'
            f'  <g transform="translate({tx:.2f} {ty:.2f}) scale({sc:.4f})">\n    {body}\n  </g>\n</svg>\n'
        )
    # glyph only (transparent), cropped to the monogram
    pad = 4
    vb = f'{l - pad:.1f} {t - pad:.1f} {w + 2 * pad:.1f} {h + 2 * pad:.1f}'
    pass
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}">\n  {body}\n</svg>\n'


BASE = dict(s=46, mw=150, mv=0.60, r=64, bs=44, wc=74, lg=32, g=14, ls=10, st=30, base_h=30, bw=92,
            slits=3, slit_y0=30, slit_dy=22, slit_h=8, slit_inset=17)

VARIANTS = {
    # A: rounded, friendly: round bowl ends echo the round M and the capsule
    'a': dict(BASE, bcap='round', g=16, ls=4),
    # B: same, bowl cut flat where it faces the mic
    'b': dict(BASE),
    # C: classic studio mic with a U cradle
    'c': dict(BASE, cradle=12, wc=64, slit_y0=26, slit_dy=20, slit_inset=14, g=28, st=24, bw=86, bcap='round', ls=2),
}

if __name__ == '__main__':
    for k, v in VARIANTS.items():
        open(os.path.join(HERE, f'mark-{k}.svg'), 'w').write(svg(v, True))
        open(os.path.join(HERE, f'glyph-{k}.svg'), 'w').write(svg(v, False))
    print('ok')
