// ML view kinds register here: the optimizer lab (OptimizerRun), the Hessian spectrum and
// the model's anatomy and probes (Model), and the tree-ensemble views (Ensemble).
import { registerView } from "../registry";
import { AttributionView } from "./AttributionView";
import { EnsembleView } from "./EnsembleView";
import { HessianView } from "./HessianView";
import { ModelView } from "./ModelView";
import { OptimizerView } from "./OptimizerView";
import { PartialDependenceView } from "./PartialDependenceView";
import { TreeView } from "./TreeView";

registerView({ kind: "optimizer", title: "Optimizer lab", modes: ["Curves", "Path"], Component: OptimizerView });
registerView({ kind: "hessian", title: "Hessian spectrum", modes: ["Log", "Linear"], Component: HessianView });
registerView({ kind: "model", title: "Model", modes: ["Layers", "Loss slice"], Component: ModelView });
registerView({ kind: "ensemble", title: "Ensemble", Component: EnsembleView });
registerView({ kind: "tree", title: "Tree", Component: TreeView });
registerView({ kind: "partial-dependence", title: "Partial dependence", Component: PartialDependenceView });
registerView({ kind: "attribution", title: "Attribution", Component: AttributionView });
