"""Groups, representations and equivariance (P6: algebra on Sage).

- Sage groups (from the ``sage`` pack, i.e. passagemath) become objects with a native form
  when they are permutation groups of order ≤ 2048, so the Cayley graph, table and lattice
  views work on them; their character tables come exactly from GAP.
- ``th.Representation(G, images)``: a representation of a permutation group given by the
  matrices of its generators. Checks it is a homomorphism, computes its character, and
  decomposes it into irreducibles using the group's character table (from the engine, or
  from GAP for Sage groups).
- ``th.equivariance(f, xs, actions, output=…)``: how far ``f(g·x)`` is from ``g·f(x)``
  for each group element, with presets in ``th.actions`` (image rotations and flips, cyclic
  shifts, permutations of an axis) and ``th.symmetrize`` (group averaging, which makes any
  function exactly equivariant).
"""

from __future__ import annotations

import itertools
import math

import numpy as np

from .ml import Frames, to_numpy

# ── permutations ────────────────────────────────────────────────────────────


def parse_perm(p, degree=None):
    """A permutation as a 0-based tuple of images, from cycle notation "(1 2 3)(4 5)" or
    "(1,2,3)", a list of images (0-based), a dict, or a Sage permutation."""
    if hasattr(p, "domain") and hasattr(p, "cycle_tuples"):  # Sage
        p = str(p)
    if isinstance(p, str):
        cycles = []
        for part in p.replace(",", " ").split(")"):
            part = part.strip().lstrip("(").strip()
            if part:
                cycles.append([int(x) - 1 for x in part.split()])
        m = max([degree or 0] + [x + 1 for c in cycles for x in c])
        img = list(range(m))
        for c in cycles:
            for a, b in zip(c, c[1:] + c[:1]):
                img[a] = b
        return tuple(img)
    if isinstance(p, dict):
        m = max([degree or 0] + [k + 1 for k in p] + [v + 1 for v in p.values()])
        img = list(range(m))
        for a, b in p.items():
            img[a] = b
        return tuple(img)
    return tuple(int(x) for x in p)


def _pad(p, n):
    return p + tuple(range(len(p), n))


def compose(a, b):
    """(a·b)(x) = a(b(x)): apply b first (the engine's convention)."""
    n = max(len(a), len(b))
    a, b = _pad(a, n), _pad(b, n)
    return tuple(a[b[x]] for x in range(n))


def inverse(a):
    inv = [0] * len(a)
    for i, x in enumerate(a):
        inv[x] = i
    return tuple(inv)


def cycles_str(p):
    """1-based cycle notation with spaces (the native syntax); identity → "e"."""
    seen, out = set(), []
    for i in range(len(p)):
        if i in seen or p[i] == i:
            continue
        c, j = [], i
        while j not in seen:
            seen.add(j)
            c.append(j + 1)
            j = p[j]
        out.append("(" + " ".join(map(str, c)) + ")")
    return "".join(out) or "e"


def _strip(p):
    """Canonical form: drop trailing fixed points."""
    p = list(p)
    while p and p[-1] == len(p) - 1:
        p.pop()
    return tuple(p)


# ── Sage groups ─────────────────────────────────────────────────────────────


def is_sage_group(v):
    mod = type(v).__module__ or ""
    return mod.startswith("sage") and hasattr(v, "gens") and hasattr(v, "order") and hasattr(v, "conjugacy_classes_representatives")


def sage_native_source(name, G):
    """`name = group((1 2 3), (1 2))` for a permutation group small enough to tabulate."""
    try:
        if int(G.order()) > 2048:
            return None
        gens = [cycles_str(parse_perm(g)) for g in G.gens()]
        gens = [g for g in gens if g != "e"]
        if not gens:
            return f"{name} = Z(1)"
        return f"{name} = group({', '.join(gens)})"
    except Exception:
        return None


def sage_character_table(G):
    """The character table from GAP, in the engine's payload shape (exact values)."""
    from sage.all__sagemath_gap import latex as sage_latex  # noqa: F401  (imports GAP)

    reps0 = list(G.conjugacy_classes_representatives())
    n = int(G.order())
    chars = G.irreducible_characters()
    tbl0 = G.character_table()
    sizes0 = [int(G.conjugacy_class(r).cardinality()) for r in reps0]
    # The engine's class order: by element order, then size.
    perm = sorted(range(len(reps0)), key=lambda j: (int(reps0[j].order()), sizes0[j]))
    reps = [reps0[j] for j in perm]
    sizes = [sizes0[j] for j in perm]
    orders = [int(r.order()) for r in reps]

    class _T:
        def __getitem__(self, ij):
            return tbl0[ij[0], perm[ij[1]]]

    tbl = _T()
    sq = []
    for r in reps:
        r2 = r * r
        sq.append(next(i for i, s in enumerate(reps) if G.conjugacy_class(s).__contains__(r2)))
    out_chars = []
    for i, chi in enumerate(chars):
        vals = []
        for j in range(len(reps)):
            x = tbl[i, j]
            z = complex(x)
            text, tex = _cyclotomic_text(x)
            vals.append({"re": z.real, "im": z.imag, "text": text, "latex": tex})
        # Frobenius–Schur from the power map: (1/|G|) Σ |C| χ(g²).
        ind = round(sum(sizes[j] * complex(tbl[i, sq[j]]).real for j in range(len(reps))) / n)
        deg = int(chi.degree())
        kernel = [j for j in range(len(reps)) if tbl[i, j] == tbl[i, 0]]
        out_chars.append({"name": f"χ{i + 1}", "degree": deg, "indicator": ind, "kernel": kernel, "values": vals})
    # Same order as the native table: trivial first, then by degree.
    triv = [c for c in out_chars if all(v["re"] == 1 and v["im"] == 0 for v in c["values"])]
    # Same tie-breaks as the engine: real before complex, then values descending.
    rest = sorted([c for c in out_chars if c not in triv],
                  key=lambda c: (c["degree"], -(c["indicator"] or 0), [(-round(v["re"], 9), -round(v["im"], 9)) for v in c["values"]]))
    for i, c in enumerate(triv + rest):
        c["name"] = f"χ{i + 1}"
    return {
        "method": "GAP (exact)",
        "order": n,
        "classes": [{"rep": cycles_str(parse_perm(r)), "size": s, "order": o, "centralizer": n // s, "square": q}
                    for r, s, o, q in zip(reps, sizes, orders, sq)],
        "characters": triv + rest,
        "residual": 0.0,
        "exact": True,
    }


def _real_form(x):
    """x as (a + b√d)/c with small integers (the engine's recogniser, ported)."""
    for c in (1, 2, 3, 4):
        if abs(x * c - round(x * c)) < 1e-9:
            return (round(x * c), 0, 1, c)
    for d in (2, 3, 5, 6, 7, 10, 11, 13, 15, 17, 21):
        for c in (1, 2, 4):
            for b in range(-6, 7):
                if b and abs((x * c - b * math.sqrt(d)) - round(x * c - b * math.sqrt(d))) < 1e-9:
                    return (round(x * c - b * math.sqrt(d)), b, d, c)
    return None


def _fmt_real(f):
    a, b, d, c = f
    g = math.gcd(math.gcd(a, b), c) or 1
    a, b, c = a // g, b // g, c // g

    def surd(b, tex):
        root = f"\\sqrt{{{d}}}" if tex else f"√{d}"
        return root if b == 1 else f"-{root}" if b == -1 else f"{b}{root}"

    def num(tex):
        if b == 0:
            return str(a)
        if a == 0:
            return surd(b, tex)
        return f"{a} + {surd(b, tex)}" if b > 0 else f"{a} - {surd(-b, tex)}"

    if c == 1:
        return num(False), num(True)
    if a == 0 or b == 0:
        sign = "-" if (a < 0 or b < 0) else ""
        mag = str(abs(a)) if b == 0 else surd(abs(b), False)
        magl = str(abs(a)) if b == 0 else surd(abs(b), True)
        return f"{sign}{mag}/{c}", f"{sign}\\frac{{{magl}}}{{{c}}}"
    return f"({num(False)})/{c}", f"\\frac{{{num(True)}}}{{{c}}}"


def recognise(z):
    """(text, latex) for a character value with a simple exact form, else None."""
    re_ = _real_form(z.real)
    if re_ is None:
        return None
    if abs(z.imag) < 1e-12:
        return _fmt_real(re_)
    im = _real_form(abs(z.imag))
    if im is None:
        return None
    rt, rl = _fmt_real(re_)
    it, il = _fmt_real(im)
    sign = "-" if z.imag < 0 else "+"
    imt = "i" if it == "1" else f"{it}·i"
    iml = "i" if il == "1" else f"{il}\\,i"
    if abs(z.real) < 1e-12:
        return (("-" if z.imag < 0 else "") + imt, ("-" if z.imag < 0 else "") + iml)
    return f"{rt} {sign} {imt}", f"{rl} {sign} {iml}"


def _cyclotomic_text(x):
    """GAP writes values in roots of unity (zeta5^3 + zeta5^2 + 1); prefer radicals
    ((1 + √5)/2) when the engine's recogniser finds one for the value."""
    from sage.all__sagemath_gap import latex as sage_latex

    r = recognise(complex(x))
    if r:
        return r
    return str(x), str(sage_latex(x))


def describe_sage_group(name, G, d):
    from .objects import fact

    n = int(G.order())
    d["backend"] = "sage"
    d["type"] = {"name": "Group", "params": {"order": n, "repr": "permutation"}}
    d["summary"] = f"Sage group · order {n}" + (f" · {G.__class__.__name__}" if n <= 2048 else "")
    d["facts"] = [fact("order", "order", n)]
    try:
        d["facts"].append(fact("abelian", "abelian", bool(G.is_abelian())))
    except Exception:
        pass
    src = sage_native_source(name, G)
    if src:
        d["native"] = {"source": src}
    # GAP's exact table over the engine's numeric one.
    d["prefer_host"] = ["structure.characters"]
    return d


# ── representations ─────────────────────────────────────────────────────────


class Representation:
    """ρ: G → GL(d), given by the matrices of G's generators.

    ``group``: a Sage permutation group, or a list of generators (cycle strings such as
    "(1 2 3)", or 0-based image lists). ``images``: the generators' matrices, in order
    (or a dict from generator to matrix).
    """

    def __init__(self, group, images, name=None):
        if is_sage_group(group):
            gens = [parse_perm(g) for g in group.gens()]
            self.sage_group = group
        else:
            gens = [parse_perm(g) for g in group]
            self.sage_group = None
        if isinstance(images, dict):
            images = [images[k] for k in images]
        mats = [np.asarray(to_numpy(m), dtype=complex) for m in images]
        if len(mats) != len(gens):
            raise ValueError(f"{len(gens)} generators but {len(mats)} matrices")
        d = mats[0].shape[0]
        if any(m.shape != (d, d) for m in mats):
            raise ValueError("the matrices must all be square, of one size")
        self.degree_n = max(len(g) for g in gens)
        self.gens = [_strip(g) for g in gens]
        self.images = mats
        self.d = d
        self.name = name
        self._enumerate()

    def _enumerate(self):
        """All group elements with their matrices (breadth first from the identity).
        Reaching an element twice with different matrices means ρ is not a homomorphism."""
        e = ()
        I = np.eye(self.d, dtype=complex)
        elems = {e: I}
        frontier = [e]
        err = 0.0
        while frontier:
            nxt = []
            for g in frontier:
                for s, M in zip(self.gens, self.images):
                    h = _strip(compose(s, g))  # s·g
                    Mh = M @ elems[g]
                    if h in elems:
                        err = max(err, float(np.abs(elems[h] - Mh).max()))
                    else:
                        elems[h] = Mh
                        nxt.append(h)
                if len(elems) > 5000:
                    raise ValueError("the group has more than 5000 elements; too big to enumerate here")
            frontier = nxt
        self.elements = elems
        self.hom_error = err
        # Conjugacy classes under conjugation by the generators.
        cls, seen = [], set()
        for g in elems:
            if g in seen:
                continue
            orbit, stack = {g}, [g]
            while stack:
                x = stack.pop()
                for s in self.gens:
                    y = _strip(compose(compose(s, x), inverse(_pad(s, max(len(s), len(x))))))
                    if y not in orbit:
                        orbit.add(y)
                        stack.append(y)
            seen |= orbit
            cls.append(sorted(orbit))
        self.classes = cls

    @property
    def order(self):
        return len(self.elements)

    def __call__(self, g):
        return self.elements[_strip(parse_perm(g))]

    def character(self):
        """χ_ρ on each class (class representative → trace)."""
        return [complex(np.trace(self.elements[c[0]])) for c in self.classes]

    def native_group_source(self, name):
        gens = [cycles_str(g) for g in self.gens if g]
        return f"{name} = group({', '.join(gens)})" if gens else f"{name} = Z(1)"

    def decomposition(self, table):
        """Multiplicities ⟨χ_ρ, χ_i⟩ for a character-table payload (engine or GAP)."""
        n = self.order
        mine = {}
        for c in self.classes:
            tr = complex(np.trace(self.elements[c[0]]))
            for x in c:
                mine[x] = tr
        mult = []
        for chi in table["characters"]:
            s = 0j
            for j, cl in enumerate(table["classes"]):
                rep = _strip(parse_perm(cl["rep"])) if cl["rep"] != "e" else ()
                v = chi["values"][j]
                s += cl["size"] * mine.get(rep, 0j) * complex(v["re"], -v["im"])
            mult.append(s / n)
        return mult

    def character_table(self):
        """The group's character table: GAP's (exact) for a Sage group, else the engine's."""
        if self.sage_group is not None:
            return sage_character_table(self.sage_group)
        from . import _host_api

        return _host_api.query(_NativeGroup(self), "structure.characters")

    def decompose(self):
        """{character name: multiplicity} of the irreducibles in ρ, e.g. {"χ1": 1, "χ4": 1}."""
        table = self.character_table()
        return {chi["name"]: round(m.real) for chi, m in zip(table["characters"], self.decomposition(table)) if round(m.real)}

    def is_irreducible(self):
        chi = self.character()
        return abs(sum(len(c) * abs(v) ** 2 for c, v in zip(self.classes, chi)) / self.order - 1) < 1e-8

    def _table(self, args):
        """The character table: GAP's for a Sage group, else the one the engine sent."""
        if args.get("table"):
            return args["table"]
        if self.sage_group is not None:
            return sage_character_table(self.sage_group)
        raise RuntimeError("the decomposition needs the group's character table from the engine")

    def _th_describe(self, name):
        from .objects import fact

        facts = [fact("degree", "degree", self.d), fact("group_order", "group order", self.order),
                 fact("homomorphism", "homomorphism", self.hom_error < 1e-8)]
        if self.hom_error >= 1e-8:
            facts.append(fact("hom_error", "largest inconsistency", round(self.hom_error, 8), "numeric"))
        kernel = [g for g, M in self.elements.items() if np.abs(M - np.eye(self.d)).max() < 1e-9]
        facts.append(fact("faithful", "faithful", len(kernel) == 1))
        chi = self.character()
        norm = sum(len(c) * abs(v) ** 2 for c, v in zip(self.classes, chi)) / self.order
        facts.append(fact("irreducible", "irreducible", abs(norm - 1) < 1e-8))
        facts.append(fact("norm", "⟨χ, χ⟩", round(norm, 8), "numeric"))
        return {
            "type": {"name": "Representation", "params": {"degree": self.d, "group_order": self.order}},
            "summary": f"Representation · degree {self.d} · group of order {self.order}" + ("" if self.hom_error < 1e-8 else " · not a homomorphism"),
            "facts": facts,
            "views": ["representation"],
            "queries": ["rep.character"],
        }

    def _th_query(self, kind, args):
        if kind == "rep.group":
            # Sage groups: GAP's table here; otherwise the engine computes it from these.
            if self.sage_group is not None:
                return {"sage": True}, []
            return {"generators": [cycles_str(g) for g in self.gens if g]}, []
        if kind != "rep.character":
            raise ValueError(f"a Representation can't answer {kind}")
        table = self._table(args)
        mult = self.decomposition(table)
        mine_by_class = []
        n = self.order
        lookup = {}
        for c in self.classes:
            tr = complex(np.trace(self.elements[c[0]]))
            for x in c:
                lookup[x] = tr
        for cl in table["classes"]:
            rep = _strip(parse_perm(cl["rep"])) if cl["rep"] != "e" else ()
            z = lookup.get(rep, complex("nan"))
            mine_by_class.append({"re": z.real, "im": z.imag})
        parts = []
        for chi, m in zip(table["characters"], mult):
            k = round(m.real)
            if abs(m - k) < 1e-6 and k > 0:
                parts.append(chi["name"] if k == 1 else f"{k}·{chi['name']}")
        integral = all(abs(m - round(m.real)) < 1e-6 for m in mult)
        return {
            "degree": self.d,
            "order": n,
            "homomorphism": self.hom_error < 1e-8,
            "hom_error": self.hom_error,
            "character": mine_by_class,
            "multiplicities": [{"re": m.real, "im": m.imag} for m in mult],
            "decomposition": " ⊕ ".join(parts) if parts and integral and self.hom_error < 1e-8 else None,
            "integral": integral,
            "table": table,
        }, []

    def __repr__(self):
        return f"Representation(degree {self.d}, group of order {self.order})"


class _NativeGroup:
    """A representation's group, handed to the engine as a native group (for its table)."""

    def __init__(self, rep):
        self.rep = rep

    def _th_describe(self, name):
        return {"type": {"name": "Group"}, "summary": "group", "native": {"source": self.rep.native_group_source(name)}}


# ── equivariance ────────────────────────────────────────────────────────────


class Action:
    """One group element acting on inputs (and outputs)."""

    def __init__(self, name, act, act_out=None):
        self.name = name
        self.act = act
        self.act_out = act_out or act

    def __repr__(self):
        return f"Action({self.name})"


def _rot(x, k, dims):
    if hasattr(x, "detach"):
        import torch

        return torch.rot90(x, k, dims)
    return np.rot90(x, k, axes=dims)


def _flip(x, dim):
    if hasattr(x, "detach"):
        import torch

        return torch.flip(x, (dim,))
    return np.flip(x, axis=dim)


def _roll(x, k, dim):
    if hasattr(x, "detach"):
        import torch

        return torch.roll(x, k, dim)
    return np.roll(x, k, axis=dim)


def _take(x, idx, dim):
    if hasattr(x, "detach"):
        import torch

        return torch.index_select(x, dim, torch.as_tensor(idx, device=x.device))
    return np.take(x, idx, axis=dim)


class actions:
    """Group actions for ``th.equivariance`` and ``th.symmetrize``."""

    @staticmethod
    def rotations(n=4, dims=(-2, -1)):
        """C₄ on images: rotations by multiples of 90° in the plane ``dims``."""
        if n != 4:
            raise ValueError("rotations of a pixel grid: n = 4 (multiples of 90°)")
        labels = ["e", "r", "r²", "r³"]
        return [Action(labels[k], lambda x, k=k: _rot(x, k, dims)) for k in range(4)]

    @staticmethod
    def dihedral(dims=(-2, -1)):
        """D₄ on images: the 4 rotations and 4 reflections of the square."""
        labels = ["e", "r", "r²", "r³", "s", "sr", "sr²", "sr³"]
        out = []
        for f in (0, 1):
            for k in range(4):
                out.append(Action(labels[4 * f + k], lambda x, k=k, f=f: _flip(_rot(x, k, dims), dims[1]) if f else _rot(x, k, dims)))
        return out

    @staticmethod
    def shifts(n, dim=-1):
        """Zₙ acting by cyclic shifts along ``dim`` (circular convolutions are equivariant)."""
        return [Action(str(k), lambda x, k=k: _roll(x, k, dim)) for k in range(n)]

    @staticmethod
    def permutations(n, dim=-2, limit=24, seed=0):
        """Sₙ permuting the entries along ``dim`` (sets, graphs' nodes); all of them for
        n ≤ 4, otherwise ``limit`` random ones."""
        perms = list(itertools.permutations(range(n))) if math.factorial(n) <= max(limit, 24) else None
        if perms is None:
            rng = np.random.default_rng(seed)
            perms = [tuple(range(n))] + [tuple(rng.permutation(n)) for _ in range(limit - 1)]
        return [Action(cycles_str(p), lambda x, p=p: _take(x, list(p), dim)) for p in perms]

    @staticmethod
    def invariant(acts):
        """The same elements acting trivially on outputs (for invariant functions)."""
        return [Action(a.name, a.act, lambda y: y) for a in acts]


def _norm(v):
    v = to_numpy(v)
    return float(np.sqrt(np.sum(np.abs(v) ** 2)))


def equivariance(f, xs, acts, output="same", tol=1e-5):
    """Test whether ``f(g·x) = g·f(x)`` for every element of ``acts`` on the inputs ``xs``
    (a batch, or a list of inputs). ``output``: "same" (g acts on outputs as on inputs),
    "invariant" (f(g·x) = f(x)), or a list of actions for the outputs."""
    if output == "invariant":
        out_acts = [lambda y: y] * len(acts)
    elif output == "same":
        out_acts = [a.act_out for a in acts]
    else:
        out_acts = [a.act for a in output]
    batch = xs if not isinstance(xs, (list, tuple)) else None
    samples = [xs] if batch is not None else list(xs)
    rows = []
    for a, out in zip(acts, out_acts):
        errs = []
        for x in samples:
            fx = f(x)
            lhs, rhs = f(a.act(x)), out(fx)
            errs.append(_norm(to_numpy(lhs) - to_numpy(rhs)) / max(_norm(fx), 1e-30))
        rows.append({"element": a.name, "error": float(np.mean(errs)), "max": float(np.max(errs))})
    rep = EquivarianceReport(rows, tol, output if isinstance(output, str) else "custom", f, samples, acts, out_acts)
    rep._batched = batch is not None
    return rep


def symmetrize(f, acts, output="same"):
    """The group average f̄(x) = (1/|G|) Σ_g g⁻¹·f(g·x): exactly equivariant (or
    invariant with ``output="invariant"``). ``acts`` must be a whole group."""
    inv = {a.name: None for a in acts}
    # Find each element's inverse by its action on a probe.
    probe = np.random.default_rng(0).standard_normal((5, 5))
    imgs = {a.name: to_numpy(a.act(probe)) for a in acts}
    for a in acts:
        for b in acts:
            if np.allclose(to_numpy(b.act(to_numpy(a.act(probe)))), probe):
                inv[a.name] = b
                break

    def fbar(x):
        terms = []
        for a in acts:
            y = f(a.act(x))
            if output == "same":
                y = inv[a.name].act_out(y)
            terms.append(y)
        total = terms[0]
        for t in terms[1:]:
            total = total + t
        return total / len(terms)

    del imgs
    return fbar


class EquivarianceReport:
    def __init__(self, rows, tol, output, f, samples, acts, out_acts):
        self.rows = rows
        self.tol = tol
        self.output = output
        self._f, self._samples, self._acts, self._out = f, samples, acts, out_acts
        self._batched = False

    def _n_samples(self):
        """Inputs to pick from: the batch's rows when ``xs`` was one batch."""
        if self._batched:
            return int(len(self._samples[0]))
        return len(self._samples)

    @property
    def max_error(self):
        return max(r["max"] for r in self.rows)

    @property
    def equivariant(self):
        return self.max_error <= self.tol

    def __bool__(self):
        return self.equivariant

    def __repr__(self):
        worst = max(self.rows, key=lambda r: r["max"])
        word = "invariant" if self.output == "invariant" else "equivariant"
        return (f"{word} within {self.tol:g} (max error {self.max_error:.2e})" if self.equivariant
                else f"not {word}: error {worst['max']:.3g} at {worst['element']}")

    def _th_describe(self, name):
        from .objects import fact

        word = "invariant" if self.output == "invariant" else "equivariant"
        worst = max(self.rows, key=lambda r: r["max"])
        return {
            "type": {"name": "EquivarianceReport", "params": {"group_size": len(self.rows), "output": self.output}},
            "summary": f"Equivariance · {len(self.rows)} elements · " + (f"{word} (max {self.max_error:.1e})" if self.equivariant else f"not {word} (worst {worst['element']}: {worst['max']:.2g})"),
            "facts": [fact("verdict", word, self.equivariant), fact("max_error", "largest relative error", float(f"{self.max_error:.4g}"), "numeric"),
                      fact("worst", "worst element", worst["element"]), fact("tol", "tolerance", self.tol)],
            "views": ["equivariance"],
            "queries": ["eq.report", "eq.example"],
        }

    def _th_query(self, kind, args):
        f = Frames()
        if kind == "eq.report":
            return {"elements": self.rows, "tol": self.tol, "output": self.output, "equivariant": self.equivariant,
                    "max_error": self.max_error, "samples": self._n_samples()}, []
        if kind == "eq.example":
            i = int(args.get("element", 1)) % len(self._acts)
            s = int(args.get("sample", 0)) % self._n_samples()
            x = self._samples[0 if self._batched else s]
            a, out = self._acts[i], self._out[i]
            gx = a.act(x)
            fx_raw = self._f(x)
            lhs = to_numpy(self._f(gx))
            rhs = to_numpy(out(fx_raw))
            fx = to_numpy(fx_raw)
            if self._batched:  # one row of the batch
                x, gx, fx, lhs, rhs = (to_numpy(v)[s] for v in (x, gx, fx, lhs, rhs))

            def image(v):
                v = np.squeeze(np.asarray(to_numpy(v), dtype=float))
                while v.ndim > 2:
                    v = v[0]
                return f.ref(v) if v.ndim == 2 else None

            f_gx = image(lhs)
            return {"element": a.name, "sample": s, "x": image(x), "gx": image(gx),
                    "fx": image(fx), "f_gx": f_gx, "g_fx": image(rhs), "diff": image(lhs - rhs),
                    "error": _norm(lhs - rhs) / max(_norm(rhs), 1e-30),
                    "vector": None if f_gx is not None else {"f_gx": np.ravel(lhs)[:64].tolist(), "g_fx": np.ravel(rhs)[:64].tolist(), "fx": np.ravel(fx)[:64].tolist()}}, f.frames
        raise ValueError(f"an EquivarianceReport can't answer {kind}")
