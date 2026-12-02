// A HiDPI canvas layer that repaints only when its inputs change or `redraw()` is called
// (unlike algebra/common's `useCanvas`, which repaints on every React render). For the
// heavy point layer: hovering re-renders the view (cursor readout), and repainting
// thousands of points on every pointer move is wasted work.

import { useCallback, useEffect, useLayoutEffect, useRef } from "react";

export function useLayer(width: number, height: number, draw: (c: CanvasRenderingContext2D) => void, deps: unknown[]) {
  const ref = useRef<HTMLCanvasElement>(null);
  const drawRef = useRef(draw);
  drawRef.current = draw;
  const size = useRef({ w: width, h: height });
  size.current = { w: width, h: height };
  const raf = useRef(0);
  const paint = useCallback(() => {
    raf.current = 0;
    const cv = ref.current;
    if (!cv) return;
    const { w, h } = size.current;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.max(1, Math.round(w * dpr));
    const H = Math.max(1, Math.round(h * dpr));
    if (cv.width !== W || cv.height !== H) {
      cv.width = W;
      cv.height = H;
    }
    cv.style.width = `${w}px`;
    cv.style.height = `${h}px`;
    const c = cv.getContext("2d");
    if (!c) return;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.clearRect(0, 0, w, h);
    drawRef.current(c);
  }, []);
  const redraw = useCallback(() => {
    if (!raf.current) raf.current = requestAnimationFrame(paint);
  }, [paint]);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useLayoutEffect(paint, [paint, width, height, ...deps]);
  useEffect(() => {
    let live = true;
    void document.fonts?.ready.then(() => live && redraw());
    return () => {
      live = false;
      cancelAnimationFrame(raf.current);
      raf.current = 0;
    };
  }, [redraw]);
  return { ref, redraw };
}
