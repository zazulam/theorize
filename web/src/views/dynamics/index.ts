// Dynamics and analysis view kinds register here (phase, plot, contour, surface, curve, cobweb, orbit).
import { registerView } from "../registry";
import { CobwebView } from "./CobwebView";
import { ContourView } from "./ContourView";
import { CurveView } from "./CurveView";
import { OrbitView } from "./OrbitView";
import { PhaseView } from "./PhaseView";
import { PlotView } from "./PlotView";
import { SurfaceView } from "./SurfaceView";

registerView({ kind: "phase", title: "Phase plane", modes: ["Arrows", "Streamlines", "Particles"], Component: PhaseView });
registerView({ kind: "plot", title: "Plot", Component: PlotView });
registerView({ kind: "contour", title: "Contour map", Component: ContourView });
registerView({ kind: "surface", title: "Surface", modes: ["Shaded", "Wireframe"], Component: SurfaceView });
registerView({ kind: "curve", title: "Curve", Component: CurveView });
registerView({ kind: "cobweb", title: "Cobweb", Component: CobwebView });
registerView({ kind: "orbit", title: "Orbit", Component: OrbitView });
