// A sampled scalar landscape (loss over a 2-D region) drawn as a ranked heatmap with contour
// lines at quantile levels, in the style of the contour map view.

import { cdf, heatImage, quantileLevels, sortedSample } from "../dynamics/ContourView";
import { fmt, haloText, themeColours, type Proj } from "../dynamics/lib";
import { isoSegments, type GridData } from "./chart";

export interface Landscape {
  grid: GridData;
  sorted: Float64Array;
  image: HTMLCanvasElement;
  levels: { level: number; segs: Float64Array }[];
}

/** Prepare a grid for drawing: colour image (by rank) and contour segments. */
export function makeLandscape(grid: GridData, nLevels = 14): Landscape {
  const sorted = sortedSample(grid.v);
  const image = heatImage(grid as never, (v) => cdf(sorted, v));
  const levels = quantileLevels(sorted, nLevels).map((level) => ({ level, segs: isoSegments(grid, level) }));
  return { grid, sorted, image, levels };
}

/** Bilinear value at (x, y) (NaN outside). */
export function landscapeValue(g: GridData, x: number, y: number): number {
  const fx = ((x - g.lo[0]) / (g.hi[0] - g.lo[0])) * (g.nx - 1);
  const fy = ((y - g.lo[1]) / (g.hi[1] - g.lo[1])) * (g.ny - 1);
  if (!(fx >= 0 && fy >= 0 && fx <= g.nx - 1 && fy <= g.ny - 1)) return NaN;
  const i = Math.min(Math.floor(fx), g.nx - 2),
    j = Math.min(Math.floor(fy), g.ny - 2);
  const s = fx - i,
    t = fy - j;
  const a = g.v[j * g.nx + i],
    b = g.v[j * g.nx + i + 1],
    c = g.v[(j + 1) * g.nx + i],
    d = g.v[(j + 1) * g.nx + i + 1];
  return (a * (1 - s) + b * s) * (1 - t) + (c * (1 - s) + d * s) * t;
}

/** Draw the heatmap and contour lines under a planar projection. */
export function drawLandscape(c: CanvasRenderingContext2D, P: Proj, L: Landscape, o: { lines?: boolean; labels?: boolean } = {}) {
  const t = themeColours();
  const g = L.grid;
  const hx = (g.hi[0] - g.lo[0]) / (g.nx - 1) / 2,
    hy = (g.hi[1] - g.lo[1]) / (g.ny - 1) / 2;
  c.imageSmoothingEnabled = true;
  c.imageSmoothingQuality = "high";
  c.globalAlpha = 0.92;
  c.drawImage(L.image, P.X(g.lo[0] - hx), P.Y(g.hi[1] + hy), (g.hi[0] - g.lo[0] + 2 * hx) / P.kx, (g.hi[1] - g.lo[1] + 2 * hy) / P.ky);
  c.globalAlpha = 1;
  if (o.lines === false) return;
  const labels: [number, number][] = [];
  L.levels.forEach(({ level, segs }, k) => {
    const major = k % 2 === 0;
    c.beginPath();
    for (let i = 0; i < segs.length; i += 4) {
      c.moveTo(P.X(segs[i]), P.Y(segs[i + 1]));
      c.lineTo(P.X(segs[i + 2]), P.Y(segs[i + 3]));
    }
    c.lineWidth = major ? 1.2 : 0.8;
    c.strokeStyle = major ? "rgba(236,232,223,0.55)" : "rgba(236,232,223,0.28)";
    c.lineCap = "round";
    c.stroke();
    if (o.labels === false || !major || segs.length < 4 * 12) return;
    // label at the segment nearest the middle of the view
    let best = -1,
      bd = Infinity;
    for (let i = 0; i < segs.length; i += 4) {
      const X = P.X(segs[i]),
        Y = P.Y(segs[i + 1]);
      if (X < 50 || X > P.w - 50 || Y < 60 || Y > P.h - 50) continue;
      const d = Math.abs(X - P.w * 0.62) + Math.abs(Y - P.h * 0.42) * 0.5;
      if (d < bd && !labels.some(([a, b]) => Math.hypot(a - X, b - Y) < 70)) {
        bd = d;
        best = i;
      }
    }
    if (best < 0) return;
    const X = P.X(segs[best]),
      Y = P.Y(segs[best + 1]);
    labels.push([X, Y]);
    c.font = `10px ${t.fontMono}`;
    c.textAlign = "center";
    c.textBaseline = "middle";
    haloText(c, fmt(level, 3), X, Y, t.ink);
  });
}
