// Glowing styles with real multi-pass bloom:
//   «Неон»  — bright tubes with crackling filaments, stage light, rising dust;
//   «Шлейф» — dark glass notes with a glowing outline, short light trails behind them,
//             sparkles shed while falling, a two-colour hit line with flowing plasma.
// Both put a flickering «корона» on the hit line where a note sounds.
import { lighten, mix, withAlpha, type RGBA } from './colors'
import { compile, FULL_VS, freeTarget, InstancedQuads, makeTarget, uniforms, type Target } from './gl'
import { isBlack } from './keyboard'
import type { NoteGeo } from './notes'
import { PKind } from './particles'
import { NoteState, type Frame, type Stage } from './stage'

export type GlowLook = 'neon' | 'trail'

const NOISE = `
float hash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}
float vnoise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}
float fbm(vec2 p) {
  float s = 0.0;
  float a = 0.5;
  for (int i = 0; i < 3; i++) {
    s += a * vnoise(p);
    p = p * 2.03 + vec2(1.7, 9.2);
    a *= 0.5;
  }
  return s / 0.875;
}`

const NOTE_VS = `#version 300 es
layout(location=0) in vec2 a_corner;
layout(location=1) in vec4 a_rect;
layout(location=2) in vec4 a_col;
layout(location=3) in vec4 a_p;   // intensity, seed, kind (0 note, 1 lit key), lead (+1 bottom, -1 top)
layout(location=4) in vec4 a_q;   // glow amount, deep colour
uniform vec2 u_view;
out vec2 v_local;
out vec4 v_rect;
out vec4 v_col;
out vec4 v_p;
out float v_glow;
out vec3 v_deep;
void main() {
  vec2 pos = a_rect.xy - vec2(1.0) + a_corner * (a_rect.zw + vec2(2.0));
  v_local = pos;
  v_rect = a_rect;
  v_col = a_col;
  v_p = a_p;
  v_glow = a_q.x;
  v_deep = a_q.yzw;
  vec2 clip = pos / u_view * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}`

const NOTE_FS = `#version 300 es
precision highp float;
in vec2 v_local;
in vec4 v_rect;
in vec4 v_col;
in vec4 v_p;
in float v_glow;
in vec3 v_deep;
uniform float u_dpr;
uniform float u_time;
uniform float u_glowPass;
uniform float u_look;   // 0 neon tube, 1 glass box
out vec4 o;
${NOISE}
float sdRound(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
void main() {
  vec2 hs = v_rect.zw * 0.5;
  vec2 lp = v_local - (v_rect.xy + hs);
  float kind = v_p.z;
  float glass = u_look;
  float r = min(min(hs.x, hs.y), kind > 0.5 ? 4.0 : mix(7.0, 5.0, glass));
  float d = sdRound(lp, hs, r);
  float cover = clamp(0.5 - d * u_dpr, 0.0, 1.0);
  if (cover <= 0.0) discard;
  float inside = max(-d, 0.0);
  float ux = lp.x / max(hs.x, 1.0);
  float ly = v_local.y - v_rect.y;
  float inten = v_p.x;
  float seed = v_p.y;
  vec3 hand = v_col.rgb;
  vec3 deep = v_deep;
  vec3 hot = mix(hand, vec3(1.0), 0.5);

  // crackling filaments: contour lines of drifting noise at two scales, in patches
  float tt = u_time * 0.8;
  vec2 q = vec2(lp.x / 11.0 + seed * 17.0, ly / 26.0 - tt);
  float n1 = fbm(q);
  float n2 = fbm(q * vec2(1.6, 2.2) + vec2(3.1, tt * 0.8));
  float f1 = pow(1.0 - abs(n1 * 2.0 - 1.0), 22.0);
  float f2 = pow(1.0 - abs(n2 * 2.0 - 1.0), 32.0);
  float patchy = smoothstep(0.35, 0.75, vnoise(vec2(seed * 5.0, ly / 60.0 - tt * 0.6)));
  float fil = (f1 + f2 * 0.8) * (0.35 + 0.65 * patchy) * smoothstep(0.5, 2.5, inside);
  float flick = 0.75 + 0.25 * vnoise(vec2(u_time * 9.0, seed * 31.0));

  float rimW = mix(clamp(hs.x * 0.32, 1.2, 2.6), 1.5, glass);
  float rim = 1.0 - smoothstep(0.0, rimW, inside);
  float head = 0.0;
  if (v_p.w > 0.5) head = exp(-(v_rect.y + v_rect.w - v_local.y) / 9.0);
  else if (v_p.w < -0.5) head = exp(-ly / 9.0);
  float core = pow(max(1.0 - abs(ux), 0.0), 2.2);

  vec3 col;
  float a;
  vec3 e;
  if (kind > 0.5) {
    // lit key: light pours down from the top edge, filaments crawl inside
    float top = exp(-ly / max(v_rect.w * 0.45, 1.0));
    col = deep * (0.45 + 0.35 * top) + hand * 0.35 * top + hot * fil * 0.7 * flick;
    a = clamp(0.4 + 0.45 * top + fil * 0.45, 0.0, 1.0);
    e = hand * 0.5 * exp(-ly / max(v_rect.w * 0.15, 1.0)) + hot * fil * 0.2;
  } else if (glass < 0.5) {
    col = deep * (0.55 + 0.45 * core) + hand * 0.12 + hot * (fil * 0.95 * flick + head * 0.45);
    col = mix(col, hand * 1.15, rim);
    a = mix(0.72, 1.0, clamp(rim + fil + head * 0.6, 0.0, 1.0));
    e = deep * 0.7 + hand * (rim * 0.55 + head * 0.5) + hot * fil * 0.5 * flick;
  } else {
    // see-through glass: light hugs the inner edge, faint filaments inside
    float edge = exp(-inside / 5.0);
    col = hand * (0.03 + 0.18 * edge) + deep * 0.06 + hot * (fil * 0.55 * flick + head * 0.25);
    col = mix(col, mix(hand, vec3(1.0), 0.3) * 1.1, rim);
    // dark body: hides trails and notes behind it, the outline does the shining
    a = clamp(0.82 + rim * 0.18 + fil * 0.1, 0.0, 1.0);
    e = hand * (rim * 0.8 + edge * 0.08 + head * 0.3) + hot * fil * 0.1;
  }
  if (u_glowPass > 0.5) {
    o = vec4(e * v_col.a * cover * inten * v_glow, 0.0);
  } else {
    a *= v_col.a * cover;
    o = vec4(col * a * mix(1.0, inten, 0.6), a);
  }
}`

const BG_FS = `#version 300 es
precision highp float;
in vec2 v_uv;
uniform vec3 u_base;
uniform vec3 u_tint;
uniform vec2 u_size;
uniform float u_hit;
uniform float u_time;
uniform float u_amb;
out vec4 o;
${NOISE}
void main() {
  vec2 px = vec2(v_uv.x * u_size.x, (1.0 - v_uv.y) * u_size.y);
  float yN = clamp(px.y / max(u_hit, 1.0), 0.0, 1.0);
  vec3 deep = u_base * 0.55 + vec3(0.002, 0.006, 0.018) * u_amb;
  vec3 low = u_base + vec3(0.008, 0.02, 0.05) * u_amb;
  vec3 col = mix(deep, low, yN * yN);
  // stage light rising from the keys
  float rise = exp(-max(u_hit - px.y, 0.0) / (u_hit * 0.22));
  col += u_tint * 0.085 * rise * u_amb;
  // faint drifting haze
  float n = fbm(vec2(px.x / 380.0, px.y / 260.0 + u_time * 0.025));
  col += mix(vec3(0.05, 0.09, 0.22), u_tint, 0.35) * 0.06 * smoothstep(0.5, 0.95, n) * (0.35 + 0.65 * yN) * u_amb;
  float vx = v_uv.x * 2.0 - 1.0;
  col *= 1.0 - 0.3 * vx * vx;
  o = vec4(col, 1.0);
}`

// «корона»: hot core, a flat flare along the line and flickering rays fanning upward
const CROWN_VS = `#version 300 es
layout(location=0) in vec2 a_corner;
layout(location=1) in vec4 a_c;    // centre x, y, half width, height above the line
layout(location=2) in vec4 a_col;  // rgb, amount
layout(location=3) in vec4 a_p;    // seed
uniform vec2 u_view;
out vec2 v_p;
out vec4 v_col;
out float v_seed;
void main() {
  vec2 lo = vec2(a_c.x - a_c.z, a_c.y - a_c.w);
  vec2 size = vec2(a_c.z * 2.0, a_c.w * 1.3);
  vec2 pos = lo + a_corner * size;
  v_p = vec2((pos.x - a_c.x) / a_c.z, (pos.y - a_c.y) / a_c.w);
  v_col = a_col;
  v_seed = a_p.x;
  vec2 clip = pos / u_view * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}`

const CROWN_FS = `#version 300 es
precision highp float;
in vec2 v_p;
in vec4 v_col;
in float v_seed;
uniform float u_time;
uniform float u_gain;
out vec4 o;
${NOISE}
void main() {
  vec2 p = v_p;
  float r = length(vec2(p.x, p.y * 1.25));
  float core = exp(-r * r * 26.0);
  float halo = exp(-r * 4.5) * 0.3;
  float streak = exp(-p.y * p.y * 700.0) * exp(-abs(p.x) * 2.2);
  float above = smoothstep(0.08, -0.05, p.y);
  float ang = atan(p.x, -p.y);
  float wob = vnoise(vec2(ang * 3.0 + v_seed * 9.0, u_time * 2.6));
  float rays = pow(0.5 + 0.5 * sin(ang * 9.0 + wob * 5.0 + v_seed * 6.0 + u_time * 1.3), 12.0);
  rays *= exp(-r * (2.4 + 1.6 * wob)) * above * (1.0 - smoothstep(1.0, 1.55, abs(ang)));
  float flick = 0.78 + 0.22 * vnoise(vec2(u_time * 15.0, v_seed * 13.0));
  float e = (core * 1.5 + halo + streak * 0.75 + rays * 0.85) * v_col.a * flick * u_gain;
  vec3 col = mix(v_col.rgb, vec3(1.0), clamp(core * 2.2 + streak * 0.5, 0.0, 0.9));
  o = vec4(col * e, 0.0);
}`

// «Шлейф» hit line: strands of light stretched along the line, flowing and flickering,
// two depths, brighter where a key sounds
const PLASMA_FS = `#version 300 es
precision highp float;
in vec2 v_uv;
uniform vec2 u_size;
uniform float u_hit;
uniform float u_time;
uniform float u_band;
uniform float u_gain;
uniform vec3 u_lc;
uniform vec3 u_rc;
uniform vec2 u_lit[16];
uniform int u_nlit;
out vec4 o;
${NOISE}
float strands(vec2 q, float t) {
  vec2 w = vec2(fbm(q + vec2(t * 0.12, 0.0)), fbm(q * 1.3 + vec2(5.2, 1.3) - vec2(0.0, t * 0.3)));
  float n = fbm(q + 0.9 * w + vec2(-t * 0.1, -t * 0.28));
  return pow(1.0 - abs(n * 2.0 - 1.0), 7.0);
}
void main() {
  vec2 px = vec2(v_uv.x * u_size.x, (1.0 - v_uv.y) * u_size.y);
  float above = u_hit - px.y;
  if (above > u_band * 2.4 || above < -u_band * 0.4) discard;
  float t = u_time;
  float h = above / u_band;
  float s1 = strands(vec2(px.x / 230.0, above / (u_band * 0.45)), t);
  float s2 = strands(vec2(px.x / 480.0 + 3.7, above / (u_band * 0.8)), t * 0.6);
  float up = exp(-max(h, 0.0) * 2.1) * smoothstep(-0.2, 0.05, h);
  float gaps = smoothstep(0.25, 0.75, fbm(vec2(px.x / 300.0 - t * 0.05, t * 0.1)));
  float wisp = (s1 * (0.5 + 0.5 * gaps) + s2 * 0.45) * up;
  float core = exp(-abs(above) / 3.0) + 0.35 * exp(-abs(above) / 12.0);
  float lit = 0.0;
  for (int i = 0; i < 16; i++) {
    if (i >= u_nlit) break;
    float dx = (px.x - u_lit[i].x) / max(u_band * 1.3, 1.0);
    lit += u_lit[i].y * exp(-dx * dx);
  }
  lit = min(lit, 1.2);
  vec3 c = mix(u_lc, u_rc, v_uv.x);
  vec3 col = c * (wisp * (1.3 + 0.8 * lit) + core * (0.45 + 0.35 * lit));
  col += mix(c, vec3(1.0), 0.45) * pow(wisp, 2.5) * 0.35;
  col += vec3(1.0) * exp(-abs(above) / 1.4) * 0.12;
  o = vec4(col * u_gain, 0.0);
}`

// dual-filter blur (Bjørge): cheap and wide
const DOWN_FS = `#version 300 es
precision mediump float;
in vec2 v_uv;
uniform sampler2D u_src;
uniform vec2 u_texel;
out vec4 o;
void main() {
  vec2 h = u_texel;
  vec4 s = texture(u_src, v_uv) * 4.0;
  s += texture(u_src, v_uv - h);
  s += texture(u_src, v_uv + h);
  s += texture(u_src, v_uv + vec2(h.x, -h.y));
  s += texture(u_src, v_uv - vec2(h.x, -h.y));
  o = s / 8.0;
}`

const UP_FS = `#version 300 es
precision mediump float;
in vec2 v_uv;
uniform sampler2D u_src;
uniform vec2 u_texel;
uniform float u_scale;
out vec4 o;
void main() {
  vec2 h = u_texel * 0.5;
  vec4 s = texture(u_src, v_uv + vec2(-h.x * 2.0, 0.0));
  s += texture(u_src, v_uv + vec2(-h.x, h.y)) * 2.0;
  s += texture(u_src, v_uv + vec2(0.0, h.y * 2.0));
  s += texture(u_src, v_uv + vec2(h.x, h.y)) * 2.0;
  s += texture(u_src, v_uv + vec2(h.x * 2.0, 0.0));
  s += texture(u_src, v_uv + vec2(h.x, -h.y)) * 2.0;
  s += texture(u_src, v_uv + vec2(0.0, -h.y * 2.0));
  s += texture(u_src, v_uv + vec2(-h.x, -h.y)) * 2.0;
  o = s / 12.0 * u_scale;
}`

const LEVELS = 5
const NF = 16
const WHITE: RGBA = [1, 1, 1, 1]

type U = Record<string, WebGLUniformLocation | null>

export class GlowStyle {
  private noteProg: WebGLProgram
  private bgProg: WebGLProgram
  private crownProg: WebGLProgram
  private plasmaProg: WebGLProgram
  private downProg: WebGLProgram
  private upProg: WebGLProgram
  private uN: U
  private uB: U
  private uC: U
  private uP: U
  private uD: U
  private uU: U
  private notes: InstancedQuads
  private keysW: InstancedQuads
  private keysB: InstancedQuads
  private crowns: InstancedQuads
  private hdr: boolean
  private l0: Target | null = null
  private mips: Target[] = []

  constructor(private gl: WebGL2RenderingContext) {
    this.noteProg = compile(gl, NOTE_VS, NOTE_FS)
    this.bgProg = compile(gl, FULL_VS, BG_FS)
    this.crownProg = compile(gl, CROWN_VS, CROWN_FS)
    this.plasmaProg = compile(gl, FULL_VS, PLASMA_FS)
    this.downProg = compile(gl, FULL_VS, DOWN_FS)
    this.upProg = compile(gl, FULL_VS, UP_FS)
    this.uN = uniforms(gl, this.noteProg, ['u_view', 'u_dpr', 'u_time', 'u_glowPass', 'u_look'])
    this.uB = uniforms(gl, this.bgProg, ['u_base', 'u_tint', 'u_size', 'u_hit', 'u_time', 'u_amb'])
    this.uC = uniforms(gl, this.crownProg, ['u_view', 'u_time', 'u_gain'])
    this.uP = uniforms(gl, this.plasmaProg, ['u_size', 'u_hit', 'u_time', 'u_band', 'u_gain', 'u_lc', 'u_rc', 'u_lit', 'u_nlit'])
    this.uD = uniforms(gl, this.downProg, ['u_src', 'u_texel'])
    this.uU = uniforms(gl, this.upProg, ['u_src', 'u_texel', 'u_scale'])
    this.notes = new InstancedQuads(gl, NF, 4000)
    this.keysW = new InstancedQuads(gl, NF, 128)
    this.keysB = new InstancedQuads(gl, NF, 128)
    this.crowns = new InstancedQuads(gl, 12, 128)
    this.hdr = !!gl.getExtension('EXT_color_buffer_float')
  }

  private targets(pxW: number, pxH: number) {
    const w = Math.max(1, Math.round(pxW / 2))
    const h = Math.max(1, Math.round(pxH / 2))
    if (this.l0 && this.l0.w === w && this.l0.h === h) return
    this.freeTargets()
    this.l0 = makeTarget(this.gl, w, h, this.hdr)
    for (let i = 1; i <= LEVELS; i++) this.mips.push(makeTarget(this.gl, Math.max(1, w >> i), Math.max(1, h >> i), this.hdr))
  }

  private freeTargets() {
    if (this.l0) freeTarget(this.gl, this.l0)
    for (const t of this.mips) freeTarget(this.gl, t)
    this.l0 = null
    this.mips = []
  }

  private put(q: InstancedQuads, x: number, y: number, w: number, h: number, c: RGBA, deep: RGBA, alpha: number, inten: number, seed: number, kind: number, lead: number, glow: number) {
    const o = q.slot()
    if (o < 0) return
    const a = q.data
    a[o] = x
    a[o + 1] = y
    a[o + 2] = w
    a[o + 3] = h
    a[o + 4] = c[0]
    a[o + 5] = c[1]
    a[o + 6] = c[2]
    a[o + 7] = alpha
    a[o + 8] = inten
    a[o + 9] = seed
    a[o + 10] = kind
    a[o + 11] = lead
    a[o + 12] = glow
    a[o + 13] = deep[0]
    a[o + 14] = deep[1]
    a[o + 15] = deep[2]
  }

  private drawQuads(q: InstancedQuads, s: Stage, glowPass: boolean, look: number) {
    const gl = this.gl
    if (!q.n) return
    gl.useProgram(this.noteProg)
    gl.uniform2f(this.uN.u_view, s.w, s.h)
    gl.uniform1f(this.uN.u_dpr, glowPass ? s.dpr * 0.5 : s.dpr)
    gl.uniform1f(this.uN.u_time, s.time)
    gl.uniform1f(this.uN.u_glowPass, glowPass ? 1 : 0)
    gl.uniform1f(this.uN.u_look, look)
    q.draw()
  }

  private drawCrowns(s: Stage, gain: number) {
    const gl = this.gl
    if (!this.crowns.n) return
    gl.useProgram(this.crownProg)
    gl.uniform2f(this.uC.u_view, s.w, s.h)
    gl.uniform1f(this.uC.u_time, s.time)
    gl.uniform1f(this.uC.u_gain, gain)
    this.crowns.draw()
  }

  private lit = new Float32Array(32)
  private nLit = 0

  private drawPlasma(s: Stage, gain: number) {
    const gl = this.gl
    const lc = this.lineColor(s, 0)
    const rc = this.lineColor(s, s.w)
    gl.useProgram(this.plasmaProg)
    gl.uniform2f(this.uP.u_size, s.w, s.h)
    gl.uniform1f(this.uP.u_hit, s.hitY)
    gl.uniform1f(this.uP.u_time, s.time)
    gl.uniform1f(this.uP.u_band, Math.max(26, Math.min(60, s.kb.whiteW * 1.6)))
    gl.uniform1f(this.uP.u_gain, gain)
    gl.uniform3f(this.uP.u_lc, lc[0], lc[1], lc[2])
    gl.uniform3f(this.uP.u_rc, rc[0], rc[1], rc[2])
    gl.uniform2fv(this.uP.u_lit, this.lit)
    gl.uniform1i(this.uP.u_nlit, this.nLit)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  private pass(prog: WebGLProgram, u: U, src: Target, dst: Target | null, vw: number, vh: number, scale = 1) {
    const gl = this.gl
    gl.bindFramebuffer(gl.FRAMEBUFFER, dst ? dst.fb : null)
    gl.viewport(0, 0, vw, vh)
    gl.useProgram(prog)
    gl.activeTexture(gl.TEXTURE0)
    gl.bindTexture(gl.TEXTURE_2D, src.tex)
    gl.uniform1i(u.u_src, 0)
    gl.uniform2f(u.u_texel, 1 / src.w, 1 / src.h)
    if (u.u_scale !== undefined) gl.uniform1f(u.u_scale, scale)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  /** Hit line colour at x for «Шлейф»: left hand's colour on the left, right hand's on the right. */
  private lineColor(s: Stage, x: number): RGBA {
    const th = s.theme
    return lighten(mix(th.lh, th.rh, Math.max(0, Math.min(1, x / s.w))), 0.2)
  }

  draw(s: Stage, f: Frame, geo: NoteGeo[], look: GlowLook) {
    const gl = this.gl
    const th = s.theme
    const vis = s.visual
    const kb = s.kb
    const W = s.w
    const H = s.h
    const hitY = s.hitY
    const kh = s.keyboardH
    const pxW = s.pxW
    const pxH = s.pxH
    const glass = look === 'trail'
    const lookId = glass ? 1 : 0
    // three separate glows (Settings → «Вид»): notes, pressed keys, haze/flashes above the keys
    const noteK = Math.max(0, vis.glow)
    const keyK = Math.max(0, vis.key_glow ?? 1)
    const fxK = Math.max(0, vis.fx_glow ?? 1)
    const pulse = 0.5 + 0.5 * Math.sin((f.pulse ?? 0) * 7)
    const R = s.rects

    // ---------------------------------------------------------------- instances
    this.notes.n = 0
    const lead = f.mode === 'fall' ? 1 : -1
    // white-key notes first, black-key notes on top of them (they overlap at the edges)
    for (let pass = 0; pass < 2; pass++)
    for (const g of geo) {
      const nt = g.nt
      if (isBlack(nt.n) !== (pass === 1)) continue
      const base = nt.hand === 1 ? th.lh : th.rh
      let deep = nt.hand === 1 ? th.lhDeep : th.rhDeep
      let c = base
      let alpha = 1
      let inten = 1
      let glow = glass ? 0.9 : 1
      switch (nt.state) {
        case NoteState.Waiting:
          c = lighten(base, 0.1 + 0.25 * pulse)
          inten = 1.1 + 0.45 * pulse
          glow = 1.1 + 0.6 * pulse
          break
        case NoteState.Hit:
          alpha = 0.22
          inten = 0.6
          glow = 0
          break
        case NoteState.Missed:
          c = mix(base, th.wrong, 0.65)
          deep = mix(deep, th.wrong, 0.65)
          alpha = 0.5
          inten = 0.6
          glow = 0
          break
        case NoteState.Ghost:
          alpha = 0.2
          inten = 0.5
          glow = 0
          break
      }
      if (isBlack(nt.n)) deep = mix(deep, th.stage, 0.15)
      this.put(this.notes, g.x, g.y0, g.w, g.y1 - g.y0, c, deep, alpha, inten, (nt.n * 0.137 + nt.s * 0.71) % 1, 0, lead, glow * noteK)
    }
    // pressed keys: the key takes the hand's colour (not a white glare), the light goes into the crown
    this.keysW.n = 0
    this.keysB.n = 0
    this.crowns.n = 0
    this.nLit = 0
    for (const [n, k] of f.keys) {
      if (!kb.inRange(n) || k.amount <= 0.01) continue
      const r = kb.rects[n]
      if (k.tint !== 'hint' && this.nLit < 16) {
        this.lit[this.nLit * 2] = r.x + r.w / 2
        this.lit[this.nLit * 2 + 1] = Math.min(1, k.amount)
        this.nLit++
      }
      const c = s.tint(k.tint)
      const deep = k.tint === 'rh' ? th.rhDeep : k.tint === 'lh' ? th.lhDeep : mix(c, th.stage, 0.35)
      const hint = k.tint === 'hint'
      const a = k.amount * (hint ? 0.4 : 0.8) * Math.min(1.25, keyK)
      const glow = hint ? 0 : 0.25 * k.amount * keyK
      if (r.black) this.put(this.keysB, r.x, hitY, r.w, kh * 0.62, c, deep, a, 1, n * 0.31, 1, 0, glow)
      else this.put(this.keysW, r.x + 0.5, hitY, r.w - 1, kh, c, deep, a, 1, n * 0.31, 1, 0, glow)
      if (!hint && k.amount >= 0.25) {
        const o = this.crowns.slot()
        if (o >= 0) {
          const d = this.crowns.data
          const cw = Math.max(18, kb.whiteW * 2.2)
          d[o] = r.x + r.w / 2
          d[o + 1] = hitY - 1
          d[o + 2] = cw
          d[o + 3] = Math.max(28, kb.whiteW * 3)
          const cc = lighten(c, 0.15)
          d[o + 4] = cc[0]
          d[o + 5] = cc[1]
          d[o + 6] = cc[2]
          d[o + 7] = Math.min(1, k.amount)
          d[o + 8] = (n * 0.618) % 1
          d[o + 9] = 0
          d[o + 10] = 0
          d[o + 11] = 0
        }
      }
    }

    // ---------------------------------------------------------------- main pass
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.viewport(0, 0, pxW, pxH)
    gl.disable(gl.BLEND)
    gl.useProgram(this.bgProg)
    gl.uniform3f(this.uB.u_base, th.stage[0], th.stage[1], th.stage[2])
    gl.uniform3f(this.uB.u_tint, th.accent[0], th.accent[1], th.accent[2])
    gl.uniform2f(this.uB.u_size, W, H)
    gl.uniform1f(this.uB.u_hit, hitY)
    gl.uniform1f(this.uB.u_time, s.time)
    gl.uniform1f(this.uB.u_amb, (s.oled ? 0.45 : 1) * (glass ? 0.45 : 1))
    gl.drawArrays(gl.TRIANGLES, 0, 3)
    gl.enable(gl.BLEND)
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA)

    // faint guides: a line at every C, bar lines
    const guide = withAlpha(th.laneC, th.laneC[3] * (glass ? 0.3 : 0.55))
    for (let n = kb.lo; n <= kb.hi; n++) if (n % 12 === 0) R.push(kb.rects[n].x - 0.5, 0, 1, hitY, guide, withAlpha(guide, 0))
    if (f.bars && f.mode === 'fall') {
      const pps = hitY / Math.max(0.5, f.lookahead)
      for (const b of f.bars) {
        const y = hitY - (b - f.time) * pps
        if (y < -2 || y > hitY) continue
        R.push(0, y, W, 1, th.bar, th.bar)
      }
    }
    if (!glass) {
      // soft light columns above lit keys
      const beamH = hitY * 0.42
      for (const [n, k] of f.keys) {
        if (!kb.inRange(n) || k.amount <= 0.01 || k.tint === 'hint') continue
        const r = kb.rects[n]
        const c = s.tint(k.tint)
        R.push(r.x + r.w * 0.1, hitY - beamH, r.w * 0.8, beamH, withAlpha(c, 0), withAlpha(c, 0.08 * k.amount * Math.min(1.5, fxK)))
      }
    }
    R.flush(W, H, s.dpr, true)

    s.pushStars(s.parts)
    s.parts.flush(W, H, true)

    if (glass) {
      this.pushTrails(s, f, geo, 1)
      R.flush(W, H, s.dpr, true)
    }
    this.drawQuads(this.notes, s, false, lookId)

    // keyboard: white keys, their light, black keys, their light
    const litMix = 0.2 + 0.25 * Math.min(1.5, keyK)
    s.pushKeys(f, false, litMix)
    R.flush(W, H, s.dpr, true)
    this.drawQuads(this.keysW, s, false, lookId)
    s.pushKeys(f, true, litMix)
    R.push(0, hitY, W, 6, withAlpha(th.edge, 0.6), withAlpha(th.edge, 0))
    R.flush(W, H, s.dpr, true)
    this.drawQuads(this.keysB, s, false, lookId)

    // the hit line
    if (glass) {
      for (let n = kb.lo; n <= kb.hi; n++) {
        if (isBlack(n)) continue
        const r = kb.rects[n]
        const c = withAlpha(lighten(this.lineColor(s, r.x + r.w / 2), 0.35), 0.95)
        R.push(r.x - 0.5, hitY - 2, r.w + 1, 2, c, c)
      }
    } else {
      const lineC = withAlpha(mix(th.accent, WHITE, 0.45), 0.9)
      R.push(0, hitY - 2, W, 2, lineC, lineC)
    }
    R.flush(W, H, s.dpr, true)
    if (glass && fxK > 0.01) this.drawPlasma(s, 0.8 * fxK)
    if (fxK > 0.01) this.drawCrowns(s, 0.9 * fxK)

    this.pushParticles(s)
    s.parts.flush(W, H, true, true)

    // ---------------------------------------------------------------- bloom
    if (noteK < 0.02 && keyK < 0.02 && fxK < 0.02) {
      s.parts.q.n = 0
      return
    }
    this.targets(pxW, pxH)
    const l0 = this.l0!
    gl.bindFramebuffer(gl.FRAMEBUFFER, l0.fb)
    gl.viewport(0, 0, l0.w, l0.h)
    gl.clearColor(0, 0, 0, 0)
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.blendFunc(gl.ONE, gl.ONE)
    this.drawQuads(this.notes, s, true, lookId)
    this.drawQuads(this.keysW, s, true, lookId)
    this.drawQuads(this.keysB, s, true, lookId)
    if (glass) {
      this.pushTrails(s, f, geo, 0.7 * Math.min(1.5, noteK))
      for (let n = kb.lo; n <= kb.hi; n++) {
        if (isBlack(n)) continue
        const r = kb.rects[n]
        const c = withAlpha(this.lineColor(s, r.x + r.w / 2), 0.85 * Math.min(1.5, fxK))
        R.push(r.x - 0.5, hitY - 4, r.w + 1, 6, c, c)
      }
    } else {
      const lg = withAlpha(th.accent, 0.8 * Math.min(1.5, fxK))
      R.push(0, hitY - 4, W, 6, lg, lg)
    }
    R.flush(W, H, s.dpr * 0.5, true)
    if (glass && fxK > 0.01) this.drawPlasma(s, 0.22 * fxK)
    if (fxK > 0.01) this.drawCrowns(s, 0.6 * fxK)
    s.parts.flush(W, H, true)

    gl.disable(gl.BLEND)
    let src = l0
    for (const m of this.mips) {
      this.pass(this.downProg, this.uD, src, m, m.w, m.h)
      src = m
    }
    gl.enable(gl.BLEND)
    gl.blendFunc(gl.ONE, gl.ONE)
    for (let i = this.mips.length - 1; i > 0; i--) {
      const dst = this.mips[i - 1]
      this.pass(this.upProg, this.uU, this.mips[i], dst, dst.w, dst.h, 0.85)
    }
    // onto the screen
    this.pass(this.upProg, this.uU, this.mips[0], null, pxW, pxH, (glass ? 0.75 : 0.85) * th.glow)
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA)
  }

  /** «Шлейф»: two thin light lines behind each note, along its sides, plus a faint veil between them. */
  private pushTrails(s: Stage, f: Frame, geo: NoteGeo[], k: number) {
    const R = s.rects
    const th = s.theme
    const hitY = s.hitY
    const maxL = Math.max(36, Math.min(130, hitY * 0.14))
    const fall = f.mode === 'fall'
    for (const g of geo) {
      const st = g.nt.state
      if (st === NoteState.Hit) continue
      // shorter in a run of repeated notes: the trail never reaches the next note on the key
      const L = Math.min(maxL, g.gap - 3)
      if (L < 6) continue
      const a = (st === NoteState.Ghost ? 0.25 : st === NoteState.Missed ? 0.4 : 1) * k
      const c = lighten(g.nt.hand === 1 ? th.lh : th.rh, 0.2)
      const on = withAlpha(c, 0.45 * a)
      const veil = withAlpha(c, 0.08 * a)
      const off = withAlpha(c, 0)
      if (fall) {
        if (g.top > hitY) continue
        const y = g.top - L
        R.push(g.x, y, 1.2, L, off, on)
        R.push(g.x + g.w - 1.2, y, 1.2, L, off, on)
        R.push(g.x, y, g.w, L, off, veil)
      } else {
        const y = g.bot
        const h = Math.min(L, hitY - y)
        if (h <= 1) continue
        R.push(g.x, y, 1.2, h, on, off)
        R.push(g.x + g.w - 1.2, y, 1.2, h, on, off)
        R.push(g.x, y, g.w, h, veil, off)
      }
    }
  }

  /** Sparks, rising dust, motes and flashes: additive. */
  private pushParticles(s: Stage) {
    const P = s.parts
    for (const p of s.sim.list) {
      const k = 1 - p.life / p.max
      switch (p.kind) {
        case PKind.Spark:
          P.push(p.x, p.y, p.vx, p.vy, p.c, k, p.size * (0.5 + 0.5 * k), 0.03)
          break
        case PKind.Dust: {
          const fade = Math.min(1, p.life / 0.15) * (1 - (1 - k) * (1 - k))
          const tw = 0.65 + 0.35 * Math.sin(p.life * 8 + p.seed * 20)
          P.push(p.x, p.y, 0, 0, p.c, fade * tw, p.size * 1.25, 0)
          break
        }
        case PKind.Mote: {
          const fade = Math.min(1, p.life / 0.1) * k
          const tw = 0.6 + 0.4 * Math.sin(p.life * 11 + p.seed * 30)
          P.push(p.x, p.y, 0, 0, p.c, fade * tw, p.size * 1.2, 0)
          break
        }
        case PKind.Glitter: {
          const fade = Math.min(1, p.life / 0.05) * Math.pow(k, 1.4)
          const tw = 0.7 + 0.3 * Math.sin(p.life * 9 + p.seed * 25)
          P.push(p.x, p.y, p.vx, p.vy, p.c, fade * tw, p.size * (0.7 + 0.3 * k) * 1.2, 0.006)
          break
        }
        case PKind.Flare:
          P.push(p.x, p.y, 0, 0, p.c, k * k * 0.45, p.size * (0.75 + 0.25 * (1 - k)), 0)
          break
      }
    }
  }

  destroy() {
    const gl = this.gl
    this.freeTargets()
    for (const p of [this.noteProg, this.bgProg, this.crownProg, this.plasmaProg, this.downProg, this.upProg]) gl.deleteProgram(p)
    this.notes.destroy()
    this.keysW.destroy()
    this.keysB.destroy()
    this.crowns.destroy()
  }
}
