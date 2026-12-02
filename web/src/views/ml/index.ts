// ML view kinds register here: the optimizer lab (OptimizerRun), the Hessian spectrum and
// the model's anatomy and probes (Model).
import { registerView } from "../registry";
import { HessianView } from "./HessianView";
import { ModelView } from "./ModelView";
import { OptimizerView } from "./OptimizerView";

registerView({ kind: "optimizer", title: "Optimizer lab", modes: ["Curves", "Path"], Component: OptimizerView });
registerView({ kind: "hessian", title: "Hessian spectrum", modes: ["Log", "Linear"], Component: HessianView });
registerView({ kind: "model", title: "Model", modes: ["Layers", "Loss slice"], Component: ModelView });
