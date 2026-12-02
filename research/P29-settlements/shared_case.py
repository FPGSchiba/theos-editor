"""Runs the reference driver's extra_metrics on the 16x16 shared case of the Task 27 test.
  uv run --with numpy --with scipy python research/P29-settlements/shared_case.py \n      research/P29-settlements/settle_baseline.py
"""
import sys, types, json
import numpy as np
for name in ("theos_maps", "theos_maps.core", "theos_maps.details", "theos_maps.run"):
    sys.modules[name] = types.ModuleType(name)
sys.modules["theos_maps"].core = sys.modules["theos_maps.core"]
sys.modules["theos_maps.details"].SETTLEMENT_RECIPE = {}
sys.modules["theos_maps.details"].child_seed = lambda *a: 0
sys.modules["theos_maps.run"].run_one = None
ns = {"__name__": "driver"}
exec(compile(open(sys.argv[1], encoding="utf8").read(), "driver", "exec"), ns)

n, cell = 16, 4.0
street = np.zeros((n, n), int)
street[8, :] = 2          # a street along row 8
street[0:5, 3] = 1        # a lane in column 3, rows 0..4, apart from it
z = np.zeros((n, n))
for c in range(10, n):
    z[:, c] = 1.6 * (c - 9)   # 0.4 m/m east of column 9
lake = np.zeros((n, n), bool)
lake[0:3, 12:15] = True
def rect(r0, c0, r1, c1):
    return [(r0, c0), (r0, c1), (r1, c1), (r1, c0)]
buildings = [
    {"ring": rect(10, 2, 12, 5)},          # A
    {"ring": rect(11, 4, 13, 7)},          # B overlaps A
    {"ring": rect(7, 8, 9, 10)},           # C on the street
    {"ring": rect(0, 12, 2, 14)},          # D on water, no street within reach
    {"ring": rect(10, 11, 12, 13)},        # E steep
    {"ring": [(5.2, 5.2), (5.2, 5.8), (5.8, 5.8), (5.8, 5.2)]},  # F holds no cell centre
]
w = {
    "cell_m": cell, "shape": (n, n), "z": z, "river": np.zeros((n, n), bool), "lake": lake,
    "street_class": street, "buildings": buildings,
    "entries": [(0, 0, 3), (8, 15, 3), (15, 15, 3)], "centre": (9, 6),
    "landmarks": [{"type": "market"}], "wall": None, "gates": [],
}
ns["REQUIRED"] = ("market", "inn")   # the case's own required list
out = ns["extra_metrics"](w)
print(json.dumps(out, indent=1, default=float))
