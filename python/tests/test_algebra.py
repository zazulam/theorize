"""th.Representation and the equivariance tester, without an engine."""

import sys
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from theorize.algebra import (  # noqa: E402
    Representation, actions, compose, cycles_str, equivariance, parse_perm, recognise, symmetrize,
)


def perm_matrix(p, n):
    M = np.zeros((n, n))
    for i in range(n):
        M[p[i] if i < len(p) else i, i] = 1
    return M


class Perms(unittest.TestCase):
    def test_parse_and_compose(self):
        a, b = parse_perm("(1 2 3)"), parse_perm("(1,2)")
        self.assertEqual(a, (1, 2, 0))
        self.assertEqual(cycles_str(compose(a, b)), "(1 3)")  # apply b first: 1→2→3, 3→3→1
        self.assertEqual(cycles_str(parse_perm([0, 1, 2])), "e")


class Representations(unittest.TestCase):
    def test_permutation_representation(self):
        gens = ["(1 2 3 4)", "(1 2)"]
        P = Representation(gens, [perm_matrix(parse_perm(g, 4), 4) for g in gens])
        self.assertEqual(P.order, 24)
        self.assertEqual(P.hom_error, 0.0)
        self.assertEqual(len(P.classes), 5)
        self.assertFalse(P.is_irreducible())  # trivial ⊕ standard: ⟨χ, χ⟩ = 2
        self.assertEqual(sorted(round(abs(c)) for c in P.character()), [0, 0, 1, 2, 4])

    def test_not_a_homomorphism(self):
        # A wrong image for an order-2 generator: reached twice with different matrices.
        R = Representation(["(1 2)"], [np.array([[1.0, 0], [0, -1]])])
        self.assertEqual(R.hom_error, 0.0)
        R = Representation(["(1 2)", "(1 2)"], [np.eye(2), -np.eye(2)])
        self.assertGreater(R.hom_error, 1)

    def test_recognise(self):
        self.assertEqual(recognise(complex((1 + 5 ** 0.5) / 2, 0))[0], "(1 + √5)/2")
        self.assertEqual(recognise(complex(-0.5, 3 ** 0.5 / 2))[0], "-1/2 + √3/2·i")
        self.assertEqual(recognise(1j)[0], "i")


class Equivariance(unittest.TestCase):
    def setUp(self):
        rng = np.random.default_rng(0)
        self.xs = [rng.standard_normal((8, 8)) for _ in range(3)]
        self.w = rng.standard_normal((8, 8))

    def test_pointwise_is_equivariant_linear_is_not(self):
        C4 = actions.rotations()
        self.assertTrue(equivariance(np.tanh, self.xs, C4).equivariant)
        rep = equivariance(lambda x: self.w * x, self.xs, C4)
        self.assertFalse(rep.equivariant)
        self.assertEqual(rep.rows[0]["error"], 0.0)  # the identity always commutes

    def test_symmetrize_and_invariance(self):
        D4 = actions.dihedral()
        f = lambda x: np.tanh(self.w * x)  # noqa: E731
        self.assertTrue(equivariance(symmetrize(f, D4), self.xs, D4).equivariant)
        g = lambda x: np.array([np.sum(self.w * x)])  # noqa: E731
        self.assertFalse(equivariance(g, self.xs, D4, output="invariant").equivariant)
        self.assertTrue(equivariance(symmetrize(g, D4, output="invariant"), self.xs, D4, output="invariant").equivariant)

    def test_shifts_and_permutations(self):
        self.assertTrue(equivariance(lambda x: np.roll(x, 0) ** 2, self.xs, actions.shifts(8)).equivariant)
        self.assertEqual(len(actions.permutations(4)), 24)
        mean = lambda x: x.mean(axis=-2, keepdims=True)  # noqa: E731
        self.assertTrue(equivariance(mean, self.xs, actions.permutations(8, dim=-2), output="invariant").equivariant)


if __name__ == "__main__":
    unittest.main()
