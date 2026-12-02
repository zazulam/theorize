// Data view kinds register here (projection). The spectrum view's density mode lives with
// the spectrum view in ../algebra.
import { registerView } from "../registry";
import { ProjectionView } from "./Projection";

registerView({ kind: "projection", title: "Projection", Component: ProjectionView });
