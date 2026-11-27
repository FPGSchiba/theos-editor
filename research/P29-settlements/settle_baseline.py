"""Per-seed baseline of theos_maps 0.3.0 settlement child runs (P29 probe, CE-78.3).

  python scripts/settle_baseline.py <parent_engine_dir> <feature_id> <out_dir> [--seeds 1..8] [--tag T]

Calls theos_maps.run.run_one with SETTLEMENT_RECIPE and the child seed set directly (details.py
would derive crc32("<parent_seed>:<feature>") % 100000 instead; that seed is recorded too).
Run with PYTHONPATH=<toolset copy>, MPLBACKEND=Agg.
"""
import argparse, hashlib, json, shutil, time
from pathlib import Path
import numpy as np
from scipy import ndimage

from theos_maps import core
from theos_maps.details import SETTLEMENT_RECIPE, child_seed
from theos_maps.run import run_one


BOUNDARY_TIES = 0    # footprint cells whose centre lies exactly on a polygon edge (counted in)


def rings_mask(shape, ring):
    """Footprint cells of a closed polygon `ring` ((row, col) vertices in cell units; the cell
    (r, c) has its centre at (r, c)): a cell counts when its centre is inside the polygon OR
    on its boundary. Inside is the even-odd crossing rule on the half-open edge convention;
    on the boundary is exact collinearity (cross product == 0) within the edge's bounding box.
    Cells whose centres lie on an edge are tallied in BOUNDARY_TIES."""
    global BOUNDARY_TIES
    ny, nx = shape
    pts = np.asarray(ring, float)
    r0, r1 = max(0, int(np.floor(pts[:, 0].min()))), min(ny - 1, int(np.ceil(pts[:, 0].max())))
    c0, c1 = max(0, int(np.floor(pts[:, 1].min()))), min(nx - 1, int(np.ceil(pts[:, 1].max())))
    if r1 < r0 or c1 < c0:
        return np.array([], int), np.array([], int)
    py, px = np.meshgrid(np.arange(r0, r1 + 1, dtype=float), np.arange(c0, c1 + 1, dtype=float), indexing="ij")
    inside = np.zeros(py.shape, bool)
    edge = np.zeros(py.shape, bool)
    for (y1, x1), (y2, x2) in zip(pts, np.roll(pts, -1, axis=0)):
        cross = (x2 - x1) * (py - y1) - (y2 - y1) * (px - x1)
        edge |= ((cross == 0) & (py >= min(y1, y2)) & (py <= max(y1, y2))
                 & (px >= min(x1, x2)) & (px <= max(x1, x2)))
        if y1 != y2:
            cr = ((y1 > py) != (y2 > py))
            xi = x1 + (py - y1) * (x2 - x1) / (y2 - y1)
            inside ^= cr & (xi > px)
    BOUNDARY_TIES += int(edge.sum())
    rr, cc = np.nonzero(inside | edge)
    return rr + r0, cc + c0


def nearest_street_cell(street_cells, y, x):
    """The street cell nearest to cell (y, x): smallest squared Euclidean distance between cell
    centres, ties to the smallest (row, col). `street_cells` is np.argwhere(mask), row-major, so
    argmin's first minimum is that tie-break."""
    d2 = (street_cells[:, 0] - y) ** 2 + (street_cells[:, 1] - x) ** 2
    return tuple(street_cells[int(np.argmin(d2))])


REQUIRED = ("market", "shrine", "inn", "smithy", "guardhouse", "granary")   # spec 5.13 ruling 18
ACCESS_M = 12.0    # street_access_pct: a street cell within this distance (market-town override of the 8 m default; 4 m grid gaps reach 8.94 m)
MAX_SLOPE = 0.3    # buildings_steep: footprint mean slope above this


def slope_of(z, cell):
    """P08's kernels::diff::slope: numpy gradient(z, cell) per axis (central differences inside,
    one-sided at the edges), magnitude sqrt(gr^2 + gc^2)."""
    gy, gx = np.gradient(z, cell)
    return np.hypot(gy, gx)


def extra_metrics(w):
    """The metrics of spec 5.13/5.17 on the map's own grid (footprint = cells whose centres lie
    inside the polygon)."""
    global BOUNDARY_TIES
    BOUNDARY_TIES = 0
    cell, shape = w["cell_m"], w["shape"]
    slope = slope_of(w["z"], cell)
    # 0.3.0 has no water class raster on the child grid (its `water` layer is the parent's);
    # river | lake is its water, so `water != 0` of the spec is river | lake here.
    water = w["river"] | w["lake"]
    sc = w["street_class"]
    street = sc > 0
    d_street = ndimage.distance_transform_edt(~street) * cell   # metres to the nearest street cell
    acc = on_slope = on_water = on_street = n_fp = 0
    occ = np.zeros(shape, np.int16)
    for b in w["buildings"]:
        rr, cc = rings_mask(shape, b["ring"])
        n_fp += 1      # a footprint without cells still counts as a building ...
        if len(rr) == 0:
            continue   # ... and fails access (it adds to n_fp, not to acc)
        acc += bool(d_street[rr, cc].min() <= ACCESS_M)
        on_slope += bool(slope[rr, cc].mean() > MAX_SLOPE)
        on_water += bool(water[rr, cc].any())
        on_street += bool(street[rr, cc].any())
        occ[rr, cc] += 1
    lab, ncomp = ndimage.label(street, structure=np.ones((3, 3)))
    # entries_connected: the centre and each entry map to their nearest street cell (squared
    # distance between cell centres, ties to the smallest (row, col)); an entry is joined when that
    # street cell has the centre's street cell's 8-connected label.
    entries = w["entries"]
    if ncomp:
        cells = np.argwhere(street)
        centre_lab = lab[nearest_street_cell(cells, *w["centre"])]
        joined = sum(1 for (ey, ex, _c) in entries if lab[nearest_street_cell(cells, ey, ex)] == centre_lab)
    else:
        joined = 0
    placed = {l["type"] for l in w["landmarks"]}
    out = {
        "buildings": n_fp,
        "street_access_pct": round(100.0 * acc / n_fp, 2) if n_fp else 0.0,
        "street_components": int(ncomp),
        "entries_connected": round(joined / len(entries), 4) if entries else 1.0,
        "buildings_on_water": int(on_water),
        "buildings_on_street": int(on_street),
        "building_overlap_cells": int((occ > 1).sum()),
        "buildings_steep": int(on_slope),
        "landmarks_missing_required": sorted(set(REQUIRED) - placed),
        "entries": len(entries),
        "footprint_boundary_ties": BOUNDARY_TIES,
        "wall": bool(w.get("wall")),
        "gates": len(w.get("gates") or []),
    }
    out["landmarks_missing_required_count"] = len(out["landmarks_missing_required"])
    out["passes"] = (100 <= out["buildings"] <= 5000 and out["street_access_pct"] >= 100
                     and out["street_components"] == 1 and out["entries_connected"] >= 1
                     and not (out["buildings_on_water"] or out["buildings_on_street"]
                              or out["building_overlap_cells"] or out["buildings_steep"]
                              or out["landmarks_missing_required_count"]))
    return out


def world_hash(w):
    h = hashlib.sha256()
    for k in ("z", "river", "lake", "street_class", "building_mask", "field_type"):
        h.update(np.ascontiguousarray(w[k]).tobytes())
    h.update(json.dumps([w["streets"], w["buildings"], w["landmarks"], w.get("wall"), w.get("gates")],
                        default=float, sort_keys=True).encode())
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("parent"); ap.add_argument("feature"); ap.add_argument("out")
    ap.add_argument("--seeds", type=int, nargs="+", default=list(range(1, 9)))
    ap.add_argument("--tag", default="")
    a = ap.parse_args()
    parent = Path(a.parent).resolve()
    man = json.loads((parent / "manifest.json").read_text())
    feat = next(f for f in json.loads((parent / "features.json").read_text())["features"] if f["id"] == a.feature)
    name = f"{man['provenance']['recipe']['name'] if 'provenance' in man else parent.name}-{a.feature}"
    recipe = {**SETTLEMENT_RECIPE, "name": name, "parent": {"package": str(parent), "feature": a.feature}}
    out = Path(a.out); out.mkdir(parents=True, exist_ok=True)
    renders = out / "renders"; renders.mkdir(exist_ok=True)
    pl = {"package": parent.name, "feature": a.feature, "kind": feat["properties"]["type"],
          "anchor_m": feat["geometry"]["coordinates"]}
    rows = []
    for s in a.seeds:
        t0 = time.perf_counter()
        stem = out / "raw" / f"{name}_s{s}{a.tag}"
        stem.parent.mkdir(exist_ok=True)
        try:
            w, images, _ = run_one(recipe, s, stem, (), pl, do_export=False)
        except Exception as e:
            rows.append({"seed": s, "error": f"{type(e).__name__}: {e}", "run_s": round(time.perf_counter() - t0, 2)})
            continue
        run_s = round(time.perf_counter() - t0, 2)
        sm = {k: v for k, v in w.summary.items() if k != "pipeline"}
        png = renders / f"{name}_s{s}{a.tag}_plan.png"
        shutil.copyfile(images[0], png)
        row = {"seed": s, "run_s": run_s, **sm, **extra_metrics(w),
               "world_sha256": world_hash(w),
               "plan_png": str(png), "plan_png_sha256": hashlib.sha256(png.read_bytes()).hexdigest()}
        rows.append(row)
        print(json.dumps({k: row[k] for k in ("seed", "run_s", "buildings", "street_access_pct", "street_components",
                                                "entries_connected", "buildings_on_water", "buildings_on_street",
                                                "building_overlap_cells", "buildings_steep",
                                                "landmarks_missing_required", "passes")}))
    meta = {"parent": str(parent), "parent_seed": man.get("seed"), "feature": a.feature,
            "class": feat["properties"]["type"], "name": feat["properties"].get("name"),
            "details_py_child_seed": child_seed(man.get("seed"), a.feature), "seeds": a.seeds, "runs": rows}
    (out / f"{name}{a.tag}_results.json").write_text(json.dumps(meta, indent=1, default=float))


if __name__ == "__main__":
    main()
