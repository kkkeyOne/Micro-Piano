// Small WebGL2 building blocks shared by the stage styles.
import type { RGBA } from './colors'

export function compile(gl: WebGL2RenderingContext, vs: string, fs: string): WebGLProgram {
  const p = gl.createProgram()!
  for (const [type, src] of [
    [gl.VERTEX_SHADER, vs],
    [gl.FRAGMENT_SHADER, fs],
  ] as const) {
    const s = gl.createShader(type)!
    gl.shaderSource(s, src)
    gl.compileShader(s)
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? 'shader')
    gl.attachShader(p, s)
  }
  gl.linkProgram(p)
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? 'link')
  return p
}

/** Uniform locations by name, looked up once. */
export function uniforms(gl: WebGL2RenderingContext, p: WebGLProgram, names: string[]): Record<string, WebGLUniformLocation | null> {
  const u: Record<string, WebGLUniformLocation | null> = {}
  for (const n of names) u[n] = gl.getUniformLocation(p, n)
  return u
}

/** Instanced unit quad: attribute 0 = corner (0..1), then `vec4` per-instance attributes. */
export class InstancedQuads {
  vao: WebGLVertexArrayObject
  buf: WebGLBuffer
  data: Float32Array
  n = 0

  constructor(
    private gl: WebGL2RenderingContext,
    public floats: number,
    public max: number,
  ) {
    this.data = new Float32Array(floats * max)
    this.vao = gl.createVertexArray()!
    gl.bindVertexArray(this.vao)
    const quad = gl.createBuffer()!
    gl.bindBuffer(gl.ARRAY_BUFFER, quad)
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW)
    gl.enableVertexAttribArray(0)
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
    this.buf = gl.createBuffer()!
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buf)
    gl.bufferData(gl.ARRAY_BUFFER, this.data.byteLength, gl.DYNAMIC_DRAW)
    const stride = floats * 4
    for (let i = 0; i * 4 < floats; i++) {
      const size = Math.min(4, floats - i * 4)
      gl.enableVertexAttribArray(1 + i)
      gl.vertexAttribPointer(1 + i, size, gl.FLOAT, false, stride, i * 16)
      gl.vertexAttribDivisor(1 + i, 1)
    }
    gl.bindVertexArray(null)
  }

  /** Room for one more instance; returns its offset in `data`, or -1 when full. */
  slot(): number {
    if (this.n >= this.max) return -1
    return this.n++ * this.floats
  }

  /** Upload and draw all instances. */
  draw() {
    const gl = this.gl
    if (!this.n) return
    gl.bindVertexArray(this.vao)
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buf)
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.data, 0, this.n * this.floats)
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.n)
    gl.bindVertexArray(null)
  }

  destroy() {
    this.gl.deleteBuffer(this.buf)
    this.gl.deleteVertexArray(this.vao)
  }
}

// ------------------------------------------------------------------ rounded rects (SDF)

const RECT_VS = `#version 300 es
layout(location=0) in vec2 a_corner;
layout(location=1) in vec4 a_rect;
layout(location=2) in vec4 a_c1;
layout(location=3) in vec4 a_c2;
layout(location=4) in vec4 a_p;
uniform vec2 u_view;
out vec2 v_local;
out vec4 v_rect;
out vec4 v_c1;
out vec4 v_c2;
out vec4 v_p;
void main() {
  float g = a_p.y;
  vec2 pos = a_rect.xy - vec2(g) + a_corner * (a_rect.zw + vec2(2.0 * g));
  v_local = pos;
  v_rect = a_rect;
  v_c1 = a_c1;
  v_c2 = a_c2;
  v_p = a_p;
  vec2 clip = pos / u_view * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}`

const RECT_FS = `#version 300 es
precision highp float;
in vec2 v_local;
in vec4 v_rect;
in vec4 v_c1;
in vec4 v_c2;
in vec4 v_p;
uniform float u_dpr;
uniform float u_additive;
out vec4 o;
float sdRound(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
void main() {
  vec2 half_ = v_rect.zw * 0.5;
  vec2 c = v_rect.xy + half_;
  float r = min(v_p.x, min(half_.x, half_.y));
  float d = sdRound(v_local - c, half_, r);
  float cover = clamp(0.5 - d * u_dpr, 0.0, 1.0);
  float t = clamp((v_local.y - v_rect.y) / max(v_rect.w, 1.0), 0.0, 1.0);
  vec4 col = mix(v_c1, v_c2, t);
  // soft top highlight + crisp rim
  float topHi = (1.0 - smoothstep(0.0, 6.0, v_local.y - v_rect.y)) * v_p.w;
  float rim = (1.0 - smoothstep(0.0, 1.6, -d)) * v_p.w * 0.9;
  vec3 rgb = col.rgb + vec3(topHi * 0.28 + rim * 0.22);
  float a = col.a * cover;
  vec3 outRgb = rgb * a;
  float outA = a;
  if (v_p.y > 0.0) {
    float g = exp(-max(d, 0.0) / (v_p.y * 0.38)) * v_p.z * (1.0 - cover);
    vec3 gc = v_c1.rgb * g;
    outRgb += gc;
    outA += mix(g * 0.85, 0.0, u_additive);
  }
  o = vec4(outRgb, outA);
}`

/** Batches of rounded rectangles with a vertical gradient, optional soft glow and shine. */
export class RectBatch {
  private prog: WebGLProgram
  private q: InstancedQuads
  private u: Record<string, WebGLUniformLocation | null>

  constructor(private gl: WebGL2RenderingContext) {
    this.prog = compile(gl, RECT_VS, RECT_FS)
    this.q = new InstancedQuads(gl, 16, 6000)
    this.u = uniforms(gl, this.prog, ['u_view', 'u_dpr', 'u_additive'])
  }

  get count() {
    return this.q.n
  }

  /** Drop what was pushed without drawing it. */
  reset() {
    this.q.n = 0
  }

  push(x: number, y: number, w: number, h: number, c1: RGBA, c2: RGBA, radius = 0, glow = 0, glowA = 0, shine = 0) {
    const o = this.q.slot()
    if (o < 0) return
    const a = this.q.data
    a[o] = x
    a[o + 1] = y
    a[o + 2] = w
    a[o + 3] = h
    a.set(c1, o + 4)
    a.set(c2, o + 8)
    a[o + 12] = radius
    a[o + 13] = glow
    a[o + 14] = glowA
    a[o + 15] = shine
  }

  /** Draw everything pushed since the last flush. */
  flush(viewW: number, viewH: number, dpr: number, additive: boolean) {
    const gl = this.gl
    if (!this.q.n) return
    gl.useProgram(this.prog)
    gl.uniform2f(this.u.u_view, viewW, viewH)
    gl.uniform1f(this.u.u_dpr, dpr)
    gl.uniform1f(this.u.u_additive, additive ? 1 : 0)
    this.q.draw()
    this.q.n = 0
  }

  destroy() {
    this.gl.deleteProgram(this.prog)
    this.q.destroy()
  }
}

// ------------------------------------------------------------------ particles

const PART_VS = `#version 300 es
layout(location=0) in vec2 a_corner;
layout(location=1) in vec4 a_pv;    // x, y, vx, vy
layout(location=2) in vec4 a_col;   // premultiplied later
layout(location=3) in vec2 a_sk;    // size, stretch (seconds of velocity shown as a streak)
uniform vec2 u_view;
out vec2 v_uv;
out vec4 v_col;
void main() {
  vec2 vel = a_pv.zw;
  float sp = length(vel);
  vec2 dir = sp > 1.0 ? vel / sp : vec2(0.0, -1.0);
  vec2 side = vec2(-dir.y, dir.x);
  float len = max(a_sk.x, sp * a_sk.y);
  vec2 c = a_corner * 2.0 - 1.0;
  vec2 pos = a_pv.xy + dir * c.y * len * 0.5 + side * c.x * a_sk.x * 0.5;
  v_uv = c;
  v_col = a_col;
  vec2 clip = pos / u_view * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}`

const PART_FS = `#version 300 es
precision mediump float;
in vec2 v_uv;
in vec4 v_col;
uniform float u_additive;
out vec4 o;
void main() {
  float r2 = dot(v_uv, v_uv);
  float a = v_col.a * exp(-r2 * 4.5) * (1.0 - smoothstep(0.85, 1.0, r2));
  o = vec4(v_col.rgb * a, mix(a * 0.9, 0.0, u_additive));
}`

/** Soft round dots; fast ones are stretched along their velocity into streaks. */
export class ParticleBatch {
  private prog: WebGLProgram
  q: InstancedQuads
  private u: Record<string, WebGLUniformLocation | null>

  constructor(private gl: WebGL2RenderingContext) {
    this.prog = compile(gl, PART_VS, PART_FS)
    this.q = new InstancedQuads(gl, 10, 8000)
    this.u = uniforms(gl, this.prog, ['u_view', 'u_additive'])
  }

  push(x: number, y: number, vx: number, vy: number, c: RGBA, alpha: number, size: number, stretch: number) {
    const o = this.q.slot()
    if (o < 0) return
    const a = this.q.data
    a[o] = x
    a[o + 1] = y
    a[o + 2] = vx
    a[o + 3] = vy
    a[o + 4] = c[0]
    a[o + 5] = c[1]
    a[o + 6] = c[2]
    a[o + 7] = alpha
    a[o + 8] = size
    a[o + 9] = stretch
  }

  get count() {
    return this.q.n
  }

  /** Draw what was pushed; `keep` leaves the instances for another pass (e.g. the glow pass). */
  flush(viewW: number, viewH: number, additive: boolean, keep = false) {
    const gl = this.gl
    if (this.q.n) {
      gl.useProgram(this.prog)
      gl.uniform2f(this.u.u_view, viewW, viewH)
      gl.uniform1f(this.u.u_additive, additive ? 1 : 0)
      this.q.draw()
    }
    if (!keep) this.q.n = 0
  }

  destroy() {
    this.gl.deleteProgram(this.prog)
    this.q.destroy()
  }
}

// ------------------------------------------------------------------ render targets

export interface Target {
  fb: WebGLFramebuffer
  tex: WebGLTexture
  w: number
  h: number
}

export function makeTarget(gl: WebGL2RenderingContext, w: number, h: number, hdr: boolean): Target {
  w = Math.max(1, Math.round(w))
  h = Math.max(1, Math.round(h))
  const tex = gl.createTexture()!
  gl.bindTexture(gl.TEXTURE_2D, tex)
  if (hdr) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.HALF_FLOAT, null)
  else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  const fb = gl.createFramebuffer()!
  gl.bindFramebuffer(gl.FRAMEBUFFER, fb)
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
  gl.bindFramebuffer(gl.FRAMEBUFFER, null)
  gl.bindTexture(gl.TEXTURE_2D, null)
  return { fb, tex, w, h }
}

export function freeTarget(gl: WebGL2RenderingContext, t: Target) {
  gl.deleteFramebuffer(t.fb)
  gl.deleteTexture(t.tex)
}

/** Vertex shader for a full-screen triangle (no buffers needed). */
export const FULL_VS = `#version 300 es
out vec2 v_uv;
void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  v_uv = p;
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`
