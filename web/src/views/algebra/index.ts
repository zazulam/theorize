// Algebra and linear-algebra view kinds register here (domain-colouring, linear-map, matrix, spectrum, cayley, table, lattice,
// character-table, representation, equivariance).
import { registerView } from "../registry";
import { CayleyView } from "./Cayley";
import { CharacterTableView } from "./CharacterTable";
import { EquivarianceView } from "./Equivariance";
import { DomainColouringView } from "./DomainColouring";
import { LatticeView } from "./Lattice";
import { LinearMapView } from "./LinearMap";
import { MatrixView } from "./MatrixView";
import { RepresentationView } from "./Representation";
import { SpectrumView } from "./Spectrum";
import { TableView } from "./Table";

registerView({ kind: "domain-colouring", title: "Domain colouring", modes: ["Enhanced", "Phase", "Modulus", "Re/Im"], Component: DomainColouringView });
registerView({ kind: "linear-map", title: "Linear map", modes: ["Grid", "Eigen", "Both"], Component: LinearMapView });
registerView({ kind: "matrix", title: "Matrix", Component: MatrixView });
registerView({ kind: "spectrum", title: "Spectrum", Component: SpectrumView });
registerView({ kind: "cayley", title: "Cayley graph", modes: ["Symmetric", "Spring", "Circle"], Component: CayleyView });
registerView({ kind: "table", title: "Multiplication table", Component: TableView });
registerView({ kind: "lattice", title: "Subgroup lattice", modes: ["All", "Up to conjugacy"], Component: LatticeView });
registerView({ kind: "character-table", title: "Character table", Component: CharacterTableView });
registerView({ kind: "representation", title: "Representation", Component: RepresentationView });
registerView({ kind: "equivariance", title: "Equivariance", Component: EquivarianceView });
