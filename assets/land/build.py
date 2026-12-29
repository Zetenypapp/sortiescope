"""Makes land.zip, the map under the pages with a map. Needs numpy and Pillow, and a folder with the free data:
ETOPO 2022 15s surface GeoTIFFs named N45E030.tif (NOAA), ne_10m_*.zip (Natural Earth), airports.csv (OurAirports).
All of it is public domain.   python build.py folder"""
import csv, io, math, re, struct, sys, zipfile
from pathlib import Path
from multiprocessing import Pool
import numpy as np
from PIL import Image, ImageDraw
here, src = Path(__file__).parent, Path(sys.argv[1] if len(sys.argv) > 1 else ".")
CELL, STEP = 1 / 240, 8  # degrees north to south, metres

def maps():
    t = (here / "../../src/flight.rs").read_text(encoding="utf8").split("pub const MAPS")[1].split("];\n")[0]
    return [(n, *map(float, b.split(","))) for n, b in re.findall(r'\("([^"]+)", \[([^\]]+)\]', t)]

def shapes(name):
    """Parts (lon, lat) and the row of the table for every shape."""
    z = zipfile.ZipFile(src / f"{name}.zip")
    d = z.read(f"{name}.dbf"); n, head, size = struct.unpack("<IHH", d[4:12])
    cols, at, i = [], 1, 32
    while d[i] != 13:
        cols.append((d[i:i + 11].split(b"\0")[0].decode().lower(), at, d[i + 16])); at += d[i + 16]; i += 32
    s, p, out = z.read(f"{name}.shp"), 100, []
    for r in range(n):
        q = p + 8; p = q + struct.unpack(">I", s[p + 4:q])[0] * 2
        rec = d[head + r * size:head + (r + 1) * size]
        row = {c: rec[a:a + l].decode("utf8", "replace").strip("\0 ") for c, a, l in cols}
        kind = struct.unpack("<I", s[q:q + 4])[0]
        if kind == 1:
            out.append(([np.frombuffer(s, "<f8", 2, q + 4).reshape(1, 2)], row))
        elif kind in (3, 5):
            a, b = struct.unpack("<II", s[q + 36:q + 44])
            ends = [*struct.unpack(f"<{a}I", s[q + 44:q + 44 + 4 * a]), b]
            pts = np.frombuffer(s, "<f8", b * 2, q + 44 + 4 * a).reshape(-1, 2)
            out.append(([pts[ends[k]:ends[k + 1]] for k in range(a)], row))
    return out

def clip(part, box):
    """Pieces of a line that touch the box, each with one point outside so it reaches the edge."""
    y0, y1, x0, x1 = box
    inside = (part[:, 0] >= x0) & (part[:, 0] <= x1) & (part[:, 1] >= y0) & (part[:, 1] <= y1)
    keep = inside.copy(); keep[1:] |= inside[:-1]; keep[:-1] |= inside[1:]
    i = 0
    while i < len(part):
        if not keep[i]:
            i += 1; continue
        j = i
        while j < len(part) and keep[j]: j += 1
        if j - i > 1: yield part[i:j]
        i = j

def tile(top, left):
    f = src / f"{'N' if top >= 0 else 'S'}{abs(top):02d}{'E' if left >= 0 else 'W'}{abs(left):03d}.tif"
    return np.asarray(Image.open(f))

def one(job):
    index, (name, y0, y1, x0, x1) = job
    wide = CELL / max(math.cos(math.radians((y0 + y1) / 2)), 0.3)
    rows, cols = round((y1 - y0) / CELL), round((x1 - x0) / wide)
    lat, lon = y1 - (np.arange(rows) + 0.5) * (y1 - y0) / rows, x0 + (np.arange(cols) + 0.5) * (x1 - x0) / cols
    high = np.zeros((rows, cols), "f4")
    for top in range(math.floor(y0 / 15) * 15 + 15, math.ceil(y1 / 15) * 15 + 1, 15):
        for left in range(math.floor(x0 / 15) * 15, math.ceil(x1 / 15) * 15, 15):
            r, c = (lat <= top) & (lat > top - 15), (lon >= left) & (lon < left + 15)
            if r.any() and c.any():
                t = tile(top, left)
                y, x = ((top - lat[r]) * 240).astype(int).clip(0, 3599), ((lon[c] - left) * 240).astype(int).clip(0, 3599)
                high[np.ix_(r, c)] = t[np.ix_(y, x)]
    land = Image.new("1", (cols, rows)); pen = ImageDraw.Draw(land)
    to = lambda p: [((a - x0) / (x1 - x0) * cols, (y1 - b) / (y1 - y0) * rows) for a, b in p]
    near = lambda p, m=0: p[:, 0].max() >= x0 - m and p[:, 0].min() <= x1 + m and p[:, 1].max() >= y0 - m and p[:, 1].min() <= y1 + m
    lines, box = [], (y0, y1, x0, x1)
    def fill(names, ink, least=0.0):
        for s in names:
            for parts, _ in shapes(s):
                # The first part is the outline, holes turn the other way round.
                for p in parts:
                    if len(p) > 3 and near(p) and np.ptp(p[:, 0]) * np.ptp(p[:, 1]) >= least:
                        hole = ((p[:-1, 0] * p[1:, 1] - p[1:, 0] * p[:-1, 1]).sum()) > 0
                        pen.polygon(to(p), fill=int(ink ^ int(hole)))
                        lines.extend((0, q) for q in clip(p, box))
    fill(["ne_10m_land", "ne_10m_minor_islands"], 1)
    fill(["ne_10m_lakes"], 0, 0.0004)
    for s, kind in (("ne_10m_admin_0_boundary_lines_land", 1), ("ne_10m_rivers_lake_centerlines", 2)):
        for parts, row in shapes(s):
            if kind == 2 and (row["featurecla"].lower().startswith("lake") or float(row["scalerank"] or 9) > 9): continue
            for p in parts:
                if near(p): lines.extend((kind, q) for q in clip(p, box))
    spots = []
    for parts, row in shapes("ne_10m_populated_places"):
        x, y = parts[0][0]
        if x0 <= x <= x1 and y0 <= y <= y1:
            spots.append((0, int(float(row["scalerank"])), y, x, row["name"]))
    for row in csv.DictReader(open(src / "airports.csv", encoding="utf8")):
        x, y = float(row["longitude_deg"]), float(row["latitude_deg"])
        if row["type"] in ("large_airport", "medium_airport") and x0 <= x <= x1 and y0 <= y <= y1:
            n = re.sub(r"\s*(International|Regional|Airport|Air Base|Airfield|Air Force Base|\(.*?\)|/.*$)\s*", " ", row["name"]).strip() or row["name"]
            spots.append((1, 0 if row["type"][0] == "l" else 1, y, x, n))
    mask = np.asarray(land)
    v = np.where(mask, np.round(high / STEP).clip(-60, 1100) + 61, 0).astype("i4")
    d = v.copy(); d[:, 1:] -= v[:, :-1]; d[1:, 0] -= v[:-1, 0]
    u = ((d << 1) ^ (d >> 31)).astype("u2")
    out = io.BytesIO()
    out.write(struct.pack("<4f2H", y1, x0, y1 - y0, x1 - x0, rows, cols) + (u & 255).astype("u1").tobytes() + (u >> 8).astype("u1").tobytes())
    out.write(struct.pack("<I", len(lines)))
    # Lines may lie a little outside the box, so the numbers cover a tenth more on every side.
    grid = lambda y, x: (np.round((y1 - y) / (y1 - y0) * 50000 + 7000).clip(0, 65535).astype("i4"), np.round((x - x0) / (x1 - x0) * 50000 + 7000).clip(0, 65535).astype("i4"))
    for kind, p in lines:
        y, x = grid(p[:, 1], p[:, 0])
        out.write(struct.pack("<BH", kind, len(p)))
        for a in (y, x): out.write(np.diff(a, prepend=0).astype("u2").tobytes())
    out.write(struct.pack("<I", len(spots)))
    for kind, rank, y, x, n in sorted(spots, key=lambda s: s[:2]):
        y, x = grid(np.array(y), np.array(x)); n = n.encode()[:60]
        out.write(struct.pack("<BBHHB", kind, rank, int(y), int(x), len(n)) + n)
    return index, name, out.getvalue(), (rows, cols), len(lines), len(spots), mask.mean()

if __name__ == "__main__":
    with Pool(4) as pool, zipfile.ZipFile(here / "../land.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for i, name, data, *say in pool.imap(one, enumerate(maps())):
            z.writestr(zipfile.ZipInfo(f"{i}"), data, zipfile.ZIP_DEFLATED, 9)
            print(name, *say, f"{z.getinfo(str(i)).compress_size / 1e6:.1f} MB", flush=True)
