"""Unit tests for the host package (stdlib unittest; torch tests skip without torch).

    python -m unittest discover -s python/tests
"""

import io
import math
import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import numpy as np  # noqa: E402

import theorize as th  # noqa: E402
from theorize import _params, _trace  # noqa: E402
from theorize._wire import Wire  # noqa: E402
from theorize.numeric import evaluate  # noqa: E402
from theorize.objects import describe  # noqa: E402

try:
    import torch
except ImportError:
    torch = None


def native(name, value):
    d = describe(name, value)
    return d["native"]["source"] if d and d.get("native") else None


class Tracing(unittest.TestCase):
    def setUp(self):
        self.mu = th.param("mu", 0.3, -1, 1)

    def test_params_become_symbols(self):
        F = th.VectorField(lambda x, y: (self.mu * x - y, x + self.mu**2 * y))
        src = native("F", F)
        self.assertIn("mu * x", src)
        self.assertIn("(mu ^ 2)", src)
        self.assertEqual(describe("F", F)["native"]["params"], ["mu"])

    def test_numpy_and_th_functions(self):
        f = th.Function(lambda x, y: np.sin(x) * th.exp(-y) + np.sqrt(np.abs(x)))
        self.assertEqual(native("f", f), "f(x, y) = ((sin(x) * exp((-y))) + sqrt(abs(x)))")

    def test_constants(self):
        self.assertEqual(native("k", 1e-5), "k = 1*10^(-5)")
        self.assertEqual(native("c", 1 - 2j), "c = (1.0 + (-2.0)*i)")
        self.assertEqual(native("p", math.pi), "p = pi")

    def test_untraceable(self):
        for f in (
            lambda x, y: (math.sin(x), y),        # math.* forces floats
            lambda x, y: (x if x > 0 else -x, y),  # branches on the input
            lambda x, y: (x // 2, y),             # no native form
        ):
            d = describe("G", th.VectorField(f))
            self.assertIsNone(d["native"])
            self.assertIn("traceError", d)
            self.assertEqual(d["callable"]["kind"], "field")

    def test_param_value_branch_is_not_traced(self):
        g = th.Function(lambda x: x if self.mu > 0 else -x)
        self.assertIsNone(describe("g", g)["native"])

    def test_plain_lambda_is_classified(self):
        self.assertEqual(describe("h", lambda x, y: x * y)["type"]["name"], "RealFunction")
        self.assertEqual(describe("V", lambda x, y: (-y, x))["type"]["name"], "VectorField")

    def test_grad_native_form(self):
        g = th.grad(lambda x, y: x**2 * y)
        src = native("g", g)
        self.assertTrue(src.endswith("g = grad(g__base)"), src)
        self.assertEqual(g(1.0, 2.0)[0], g(1.0, 2.0)[0])  # evaluates
        self.assertAlmostEqual(g(1.0, 2.0)[0], 4.0, places=5)

    def test_matrices_and_vectors(self):
        self.assertEqual(native("A", np.array([[1, 2], [3, 4]])), "A = mat(1, 2; 3, 4)")
        self.assertEqual(native("v", (1.0, 2.0)), "v = (1.0, 2.0)")
        self.assertIsNone(native("B", np.zeros((100, 100))))  # too big for a native copy


class Params(unittest.TestCase):
    def test_reads_are_scoped(self):
        mu = th.param("nu", 0.5, 0, 1)
        with _params.scope() as s:
            self.assertEqual(float(mu * 2), 1.0)
            self.assertAlmostEqual(np.sin(mu), math.sin(0.5))
        self.assertEqual(s.reads, {"nu"})
        _params.set_values({"nu": 0.25})
        self.assertEqual(mu + 0, 0.25)

    def test_name_from_assignment(self):
        rho = th.param(2.0, 0, 5)
        self.assertEqual(rho.name, "rho")


class Wiring(unittest.TestCase):
    def test_roundtrip_with_frames_and_nan(self):
        buf = io.BytesIO()
        Wire(None, buf).send({"type": "x", "v": float("nan")}, [b"abc", b""])
        buf.seek(0)
        h, frames = Wire(buf, None).recv()
        self.assertEqual(h, {"type": "x", "v": None})
        self.assertEqual(frames, [b"abc", b""])


class Evaluation(unittest.TestCase):
    def test_strategies(self):
        pts = np.array([[0.5, 1.0], [1.0, 2.0]])
        out, how = evaluate(th.VectorField(lambda x, y: (x * y, x - y)), pts)
        self.assertEqual(how, "numpy")
        np.testing.assert_allclose(out, [[0.5, -0.5], [2.0, -1.0]])
        out, how = evaluate(th.Function(lambda x, y: math.hypot(x, y)), pts)
        self.assertEqual(how, "loop")
        self.assertAlmostEqual(out[1, 0], math.hypot(1, 2))

    def test_complex(self):
        out, _ = evaluate(th.ComplexFunction(lambda z: z**2), np.array([1j, 2]))
        np.testing.assert_allclose(out[:, 0], [-1, 4])

    @unittest.skipIf(torch is None, "torch not installed")
    def test_torch_tracing_and_batching(self):
        f = th.Function(lambda x, y: torch.tanh(x) * torch.exp(y))
        self.assertEqual(native("f", f), "f(x, y) = (tanh(x) * exp(y))")
        net = torch.nn.Linear(2, 2).double()
        N = th.VectorField(lambda x, y: net(torch.stack([torch.as_tensor(x), torch.as_tensor(y)], -1)).detach().unbind(-1))
        self.assertIsNone(describe("N", N)["native"])
        out, how = evaluate(N, np.random.rand(5, 2))
        self.assertEqual(out.shape, (5, 2))
        self.assertIn(how, ("numpy", "torch"))  # one batched call either way

    @unittest.skipIf(torch is None, "torch not installed")
    def test_torch_grad(self):
        g = th.grad(lambda x, y: torch.relu(torch.as_tensor(x)) * y)
        self.assertIsNone(describe("g", g)["native"])
        self.assertEqual(g(1.0, 2.0), (2.0, 1.0))


if __name__ == "__main__":
    unittest.main()
