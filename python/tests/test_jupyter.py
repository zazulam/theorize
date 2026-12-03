"""Jupyter host mode helpers (the full flow runs in the engine's tests with a real kernel)."""

import os
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from theorize.jupyter import find_workspace, new_cell_id  # noqa: E402


class Helpers(unittest.TestCase):
    def test_cell_ids_are_engine_ulids(self):
        ids = {new_cell_id() for _ in range(100)}
        self.assertEqual(len(ids), 100)
        for i in ids:
            self.assertRegex(i, r"^c_[0-9A-HJKMNP-TV-Z]{26}$")
        a, b = sorted(ids)[0], sorted(ids)[-1]
        self.assertEqual(a[2:4], b[2:4])  # time-ordered prefix

    def test_find_workspace(self):
        with tempfile.TemporaryDirectory() as d:
            Path(d, "theorize.toml").write_text("")
            sub = Path(d, "notebooks", "deep")
            sub.mkdir(parents=True)
            old = os.environ.pop("THEORIZE_WORKSPACE", None)
            try:
                self.assertEqual(os.path.realpath(find_workspace(str(sub))), os.path.realpath(d))
            finally:
                if old is not None:
                    os.environ["THEORIZE_WORKSPACE"] = old


if __name__ == "__main__":
    unittest.main()
