"""Writes crates/game/assets/areas.bin: which city or regency lies where.

The outlines are the administrative boundaries of OpenStreetMap (ODbL), read
from the extracts that `map-builder fetch` puts into data/raw/osm.

    pip install osmium numpy
    python tools/assets/make_areas.py [data/raw/osm]

The file is small-endian: "LNA1", the number of areas, then for each a kind
(0 city, 1 regency), its name and its province as length and UTF-8. After that
rows from south to north, STEP degrees apart: the number of runs, then for each
run the first column and the area plus one, 0 for none. A run lasts until the
next one.
"""

import glob
import struct
import sys
from pathlib import Path

import numpy as np
import osmium

ROOT = Path(__file__).resolve().parents[2]
SOUTH, WEST, NORTH, EAST = -9.0, 95.0, 6.2, 114.8
STEP = 0.001
ROWS, COLUMNS = round((NORTH - SOUTH) / STEP), round((EAST - WEST) / STEP)
PROVINCES = {
    "Aceh", "Sumatera Utara", "Sumatera Barat", "Riau", "Jambi", "Bengkulu", "Sumatera Selatan", "Lampung",
    "Banten", "Daerah Khusus Ibukota Jakarta", "Jawa Barat", "Jawa Tengah", "Daerah Istimewa Yogyakarta", "Jawa Timur",
}
# What the source writes wrongly, or does not say.
CORRECT = {"Tangeran Selatan": "Tangerang Selatan"}
CITIES = {"Langsa"}


def read(files):
    """The boundaries, and the outline of each as pairs of points."""
    found, members = {}, {}
    for file in files:
        for r in osmium.FileProcessor(file, osmium.osm.RELATION).with_filter(osmium.filter.KeyFilter("admin_level")):
            tags = dict(r.tags)
            if tags.get("boundary") == "administrative" and tags.get("admin_level") in ("4", "5"):
                found[r.id] = tags
                members[r.id] = {m.ref for m in r.members if m.type == "w"}
    wanted, ways = set().union(*members.values()), {}
    for file in files:
        for w in osmium.FileProcessor(file, osmium.osm.WAY).with_filter(osmium.filter.IdFilter(wanted)):
            refs = [n.ref for n in w.nodes]
            if len(refs) > len(ways.get(w.id, [])):
                ways[w.id] = refs
    nodes, places = {n for refs in ways.values() for n in refs}, {}
    for file in files:
        for n in osmium.FileProcessor(file, osmium.osm.NODE).with_filter(osmium.filter.IdFilter(nodes)):
            places[n.id] = (n.location.lon, n.location.lat)
    return found, members, ways, places


def outline(ids, ways, places):
    """Edges of an area, and how many of its corners are left open."""
    edges, ends = [], {}
    for i in sorted(ids):
        refs = [n for n in ways.get(i, []) if n in places]
        if len(refs) < 2:
            continue
        for n in (refs[0], refs[-1]):
            ends[n] = ends.get(n, 0) + 1
        points = np.array([places[n] for n in refs])
        edges.append(np.hstack([points[:-1], points[1:]]))
    loose = [places[n] for n, c in sorted(ends.items()) if c % 2]
    if len(loose) == 2:
        # One gap, where the extracts end. A straight line is right enough at sea.
        (ax, ay), (bx, by) = loose
        away = np.hypot((ax - bx) * 111.3, (ay - by) * 110.6)
        print("closed with a line of", round(away, 1), "km:", *loose)
        edges.append(np.array([[ax, ay, bx, by]]))
        loose = []
    return (np.vstack(edges) if edges else np.empty((0, 4))), len(loose)


def runs_of(edges):
    """For each row the columns between which the area lies."""
    rows = {}
    for x0, y0, x1, y1 in edges:
        if y0 == y1:
            continue
        low, high = sorted((y0, y1))
        first = max(0, int(np.ceil((low - SOUTH) / STEP - 0.5)))
        last = min(ROWS - 1, int(np.ceil((high - SOUTH) / STEP - 0.5)) - 1)
        for row in range(first, last + 1):
            y = SOUTH + (row + 0.5) * STEP
            rows.setdefault(row, []).append(x0 + (y - y0) / (y1 - y0) * (x1 - x0))
    out = {}
    for row, crossings in rows.items():
        columns = [min(COLUMNS, max(0, round((x - WEST) / STEP))) for x in sorted(crossings)]
        out[row] = list(zip(columns[::2], columns[1::2]))
    return out


def main():
    folder = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "data/raw/osm"
    found, members, ways, places = read(sorted(glob.glob(str(folder / "*.osm.pbf"))))
    grid = np.zeros((ROWS, COLUMNS), dtype=np.uint16)
    provinces = np.zeros((ROWS, COLUMNS), dtype=np.uint8)
    names = sorted(PROVINCES)
    areas, seen = [], set()
    for level in ("4", "5"):
        for i, tags in sorted(found.items()):
            if tags["admin_level"] != level or (level == "4" and tags["name"] not in PROVINCES):
                continue
            edges, open_ends = outline(members[i], ways, places)
            if open_ends:
                print("not closed, left out:", tags.get("name"), open_ends)
                continue
            if level == "4":
                seen.add(tags["name"])
                for row, runs in runs_of(edges).items():
                    for a, b in runs:
                        provinces[row, a:b] = names.index(tags["name"]) + 1
                continue
            rows, below = runs_of(edges), np.zeros(len(names) + 1, dtype=np.int64)
            for row, runs in rows.items():
                for a, b in runs:
                    below += np.bincount(provinces[row, a:b], minlength=len(below))
            if below[1:].sum() == 0:
                continue
            full = tags.get("official_name") or tags["name"]
            city = full.startswith("Kota") or tags["name"].startswith("Kota ") or tags.get("place") == "city"
            for start in ("Kota Administrasi ", "Kabupaten Administrasi ", "Kabupaten ", "Kab ", "Kota "):
                full = full.removeprefix(start)
            full = CORRECT.get(full, full)
            city = city or full in CITIES
            areas.append((0 if city else 1, full, names[int(below[1:].argmax())]))
            for row, runs in rows.items():
                for a, b in runs:
                    grid[row, a:b] = len(areas)
    print("provinces left out:", sorted(PROVINCES - seen))

    out = bytearray(b"LNA1" + struct.pack("<H", len(areas)))
    for kind, name, province in areas:
        out += bytes([kind])
        for text in (name, province.replace("Daerah Khusus Ibukota ", "DKI ").replace("Daerah Istimewa ", "DI ")):
            out += bytes([len(text.encode())]) + text.encode()
    for row in grid:
        starts = np.flatnonzero(np.diff(row, prepend=0))
        out += struct.pack("<H", len(starts))
        for c in starts:
            out += struct.pack("<HH", c, row[c])
    target = ROOT / "crates/game/assets/areas.bin"
    target.write_bytes(out)
    print(len(areas), "areas,", len(out), "bytes")
    for kind, name, province in sorted(areas, key=lambda a: (a[2], a[0], a[1])):
        print(province, "|", "Kota" if kind == 0 else "Kab.", name)


if __name__ == "__main__":
    main()
