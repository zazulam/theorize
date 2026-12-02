// Complex GLSL for domain colouring. `expr.compile` returns the expression and the helper
// library it calls (`lib`, theorize-expr's GLSL_LIB); the shader takes both from the payload.
// The expression is also compiled to JavaScript for the cursor readout of f(z).

import type { Cx } from "./matrix";

const LANCZOS = [
  0.9999999999998099, 676.5203681218851, -1259.1392167224028, 771.3234287776531, -176.6150291621406, 12.507343278686905, -0.13857109526572012, 9.984369578019572e-6,
  1.5056327351493116e-7,
];


export const MAX_PARAMS = 16;

export const VS = "#version 300 es\nin vec2 p;void main(){gl_Position=vec4(p,0.0,1.0);}";

/** The fragment shader: hue = arg f, brightness = log₂|f| contours (enhanced phase portrait). */
export function fragmentShader(expr: string, lib: string): string {
  return `#version 300 es
precision highp float;
uniform vec2 u_res;uniform vec2 u_c;uniform float u_s;uniform float u_p[${MAX_PARAMS}];uniform int u_mode;
out vec4 o;
${lib}
vec2 F(vec2 z){return ${expr};}
vec3 hue(float h){return 0.5+0.5*cos(6.28318530718*(h-vec3(0.0,1.0/3.0,2.0/3.0)));}
float aaLine(float x){float d=abs(fract(x+0.5)-0.5);return 1.0-smoothstep(0.0,1.3*fwidth(x)+1e-6,d);}
void main(){
  vec2 z=u_c+(gl_FragCoord.xy-0.5*u_res)*u_s;
  vec2 w=F(z);
  float r=length(w);
  vec3 col;
  if(isnan(r)||isinf(r)||r>1e30){col=vec3(0.96);}
  else{
    float h=atan(w.y,w.x)/6.28318530718;
    vec3 base=hue(h);
    float lm=log2(max(r,1e-30));
    float m=fract(lm);
    float wh=min(fwidth(h),fwidth(fract(h+0.5)));
    float dh=abs(fract(h*12.0+0.5)-0.5);
    float Lh=1.0-smoothstep(0.0,1.4*wh*12.0+1e-5,dh);
    float dl=abs(fract(lm+0.5)-0.5);
    float Ll=1.0-smoothstep(0.0,1.4*fwidth(lm)+1e-5,dl);
    if(u_mode==0){col=base*(0.55+0.45*m);col=mix(col,col*0.3,Lh*0.55);}
    else if(u_mode==1){col=base*0.92;}
    else if(u_mode==2){col=vec3(0.18+0.72*m)*mix(vec3(1.0),base,0.3);col=mix(col,vec3(0.0),Ll*0.5);}
    else{col=base*0.5;col=mix(col,vec3(1.0),max(aaLine(w.x*2.0),aaLine(w.y*2.0))*0.85);}
  }
  o=vec4(col,1.0);
}`;
}

/** The same colouring on the CPU (fallback from sampled values; no anti-aliased lines). */
export function colourOf(re: number, im: number, mode: number): [number, number, number] {
  const r = Math.hypot(re, im);
  if (!Number.isFinite(r) || r > 1e30) return [245, 245, 245];
  const h = Math.atan2(im, re) / (2 * Math.PI);
  const base = [0, 1 / 3, 2 / 3].map((k) => 0.5 + 0.5 * Math.cos(2 * Math.PI * (h - k)));
  const lm = Math.log2(Math.max(r, 1e-30));
  const m = lm - Math.floor(lm);
  let col: number[];
  if (mode === 1) col = base.map((b) => b * 0.92);
  else if (mode === 2) col = base.map((b) => (0.18 + 0.72 * m) * (0.7 + 0.3 * b));
  else if (mode === 3) {
    const near = (x: number) => Math.abs(x * 2 - Math.round(x * 2)) < 0.04;
    col = base.map((b) => (near(re) || near(im) ? 0.5 * b + 0.45 : b * 0.5));
  } else col = base.map((b) => b * (0.55 + 0.45 * m));
  return col.map((x) => Math.round(Math.min(1, Math.max(0, x)) * 255)) as [number, number, number];
}

// ── the expression in JavaScript ─────────────────────────────────────────────

type Val = number | Cx;
type Fn = (z: Cx, p: ArrayLike<number>) => Val;

const C = (v: Val): Cx => (typeof v === "number" ? [v, 0] : v);
const cmul = (a: Cx, b: Cx): Cx => [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]];
const cdiv = (a: Cx, b: Cx): Cx => {
  const d = b[0] * b[0] + b[1] * b[1];
  return [(a[0] * b[0] + a[1] * b[1]) / d, (a[1] * b[0] - a[0] * b[1]) / d];
};
const cexp = (z: Cx): Cx => [Math.exp(z[0]) * Math.cos(z[1]), Math.exp(z[0]) * Math.sin(z[1])];
const clog = (z: Cx): Cx => [Math.log(Math.hypot(z[0], z[1])), Math.atan2(z[1], z[0])];
const cpow = (a: Cx, b: Cx): Cx => (a[0] === 0 && a[1] === 0 ? [0, 0] : cexp(cmul(b, clog(a))));
const csqrt = (z: Cx): Cx => {
  const r = Math.hypot(z[0], z[1]);
  const a = Math.sqrt(0.5 * (r + z[0]));
  const b = Math.sqrt(Math.max(0, 0.5 * (r - z[0])));
  return [a, z[1] < 0 ? -b : b];
};
const csin = (z: Cx): Cx => [Math.sin(z[0]) * Math.cosh(z[1]), Math.cos(z[0]) * Math.sinh(z[1])];
const ccos = (z: Cx): Cx => [Math.cos(z[0]) * Math.cosh(z[1]), -Math.sin(z[0]) * Math.sinh(z[1])];
const csinh = (z: Cx): Cx => [Math.sinh(z[0]) * Math.cos(z[1]), Math.cosh(z[0]) * Math.sin(z[1])];
const ccosh = (z: Cx): Cx => [Math.cosh(z[0]) * Math.cos(z[1]), Math.sinh(z[0]) * Math.sin(z[1])];
const ONE: Cx = [1, 0];
const casin = (z: Cx): Cx => {
  const l = clog(add([-z[1], z[0]], csqrt(sub(ONE, cmul(z, z)))));
  return [l[1], -l[0]];
};
function add(a: Cx, b: Cx): Cx {
  return [a[0] + b[0], a[1] + b[1]];
}
function sub(a: Cx, b: Cx): Cx {
  return [a[0] - b[0], a[1] - b[1]];
}
function cgamma(z: Cx): Cx {
  const rf = z[0] < 0.5;
  const y: Cx = rf ? sub(ONE, z) : [...z];
  y[0] -= 1;
  let x: Cx = [LANCZOS[0], 0];
  for (let k = 1; k < 9; k++) x = add(x, cdiv([LANCZOS[k], 0], add(y, [k, 0])));
  const t = add(y, [7.5, 0]);
  const g0 = cmul(cmul(cpow(t, add(y, [0.5, 0])), cexp([-t[0], -t[1]])), x);
  const g: Cx = [2.5066282746310002 * g0[0], 2.5066282746310002 * g0[1]];
  return rf ? cdiv([Math.PI, 0], cmul(csin([Math.PI * z[0], Math.PI * z[1]]), g)) : g;
}

const FUNCS: Record<string, (...a: Val[]) => Val> = {
  vec2: (a, b) => [a as number, b as number],
  cmul: (a, b) => cmul(C(a), C(b)),
  cdiv: (a, b) => cdiv(C(a), C(b)),
  cexp: (a) => cexp(C(a)),
  clog: (a) => clog(C(a)),
  cpow: (a, b) => cpow(C(a), C(b)),
  cpowi: (a, n) => {
    let r: Cx = [1, 0];
    const k = Math.abs(n as number);
    for (let i = 0; i < k; i++) r = cmul(r, C(a));
    return (n as number) < 0 ? cdiv(ONE, r) : r;
  },
  csqrt: (a) => csqrt(C(a)),
  csin: (a) => csin(C(a)),
  ccos: (a) => ccos(C(a)),
  ctan: (a) => cdiv(csin(C(a)), ccos(C(a))),
  csec: (a) => cdiv(ONE, ccos(C(a))),
  ccsc: (a) => cdiv(ONE, csin(C(a))),
  ccot: (a) => cdiv(ccos(C(a)), csin(C(a))),
  csinh: (a) => csinh(C(a)),
  ccosh: (a) => ccosh(C(a)),
  ctanh: (a) => cdiv(csinh(C(a)), ccosh(C(a))),
  casin: (a) => casin(C(a)),
  cacos: (a) => {
    const s = casin(C(a));
    return [Math.PI / 2 - s[0], -s[1]];
  },
  catan: (a) => {
    const z = C(a);
    const d = sub(clog([1 + z[1], -z[0]]), clog([1 - z[1], z[0]]));
    return [-d[1] * 0.5, d[0] * 0.5];
  },
  cconj: (a) => [C(a)[0], -C(a)[1]],
  cre: (a) => [C(a)[0], 0],
  cim: (a) => [C(a)[1], 0],
  cabs: (a) => [Math.hypot(...C(a)), 0],
  carg: (a) => [Math.atan2(C(a)[1], C(a)[0]), 0],
  cgamma: (a) => cgamma(C(a)),
  cos: (a) => Math.cos(a as number),
  sin: (a) => Math.sin(a as number),
  exp: (a) => Math.exp(a as number),
};

/** Compile the generated GLSL expression to a JavaScript function, or null if unsupported. */
export function compileJs(src: string): ((z: Cx, p: ArrayLike<number>) => Cx) | null {
  const toks = src.match(/\d+\.?\d*(?:[eE][+-]?\d+)?|\.\d+(?:[eE][+-]?\d+)?|[A-Za-z_]\w*|[()[\],+\-*/]/g);
  if (!toks) return null;
  let i = 0;
  const peek = () => toks[i];
  const eat = (t?: string) => {
    const x = toks[i++];
    if (t && x !== t) throw new Error(`expected ${t}`);
    return x;
  };
  const arith = (op: string, a: Fn, b: Fn): Fn => (z, p) => {
    const x = a(z, p);
    const y = b(z, p);
    if (typeof x === "number" && typeof y === "number") return op === "+" ? x + y : op === "-" ? x - y : op === "*" ? x * y : x / y;
    if (op === "+") return add(C(x), C(y));
    if (op === "-") return sub(C(x), C(y));
    if (op === "*") return typeof x === "number" ? [x * (y as Cx)[0], x * (y as Cx)[1]] : typeof y === "number" ? [x[0] * y, x[1] * y] : cmul(x, y);
    return typeof y === "number" ? [(x as Cx)[0] / y, (x as Cx)[1] / y] : cdiv(C(x), y);
  };
  function expr(): Fn {
    let a = term();
    while (peek() === "+" || peek() === "-") {
      const op = eat();
      a = arith(op, a, term());
    }
    return a;
  }
  function term(): Fn {
    let a = unary();
    while (peek() === "*" || peek() === "/") {
      const op = eat();
      a = arith(op, a, unary());
    }
    return a;
  }
  function unary(): Fn {
    if (peek() === "-") {
      eat();
      const a = unary();
      return (z, p) => {
        const v = a(z, p);
        return typeof v === "number" ? -v : [-v[0], -v[1]];
      };
    }
    return primary();
  }
  function primary(): Fn {
    const t = eat();
    if (t === "(") {
      const e = expr();
      eat(")");
      return e;
    }
    if (/^[\d.]/.test(t)) {
      const v = Number(t);
      return () => v;
    }
    if (t === "z") return (z) => z;
    if (t === "PI") return () => Math.PI;
    if (peek() === "[") {
      eat("[");
      const k = expr();
      eat("]");
      return (z, p) => p[k(z, p) as number] ?? 0;
    }
    if (peek() === "(") {
      const f = FUNCS[t];
      if (!f) throw new Error(`unknown ${t}`);
      eat("(");
      const args: Fn[] = [];
      if (peek() !== ")") {
        args.push(expr());
        while (peek() === ",") {
          eat(",");
          args.push(expr());
        }
      }
      eat(")");
      return (z, p) => f(...args.map((a) => a(z, p)));
    }
    throw new Error(`unexpected ${t}`);
  }
  try {
    const f = expr();
    if (i !== toks.length) return null;
    return (z, p) => C(f(z, p));
  } catch {
    return null;
  }
}
