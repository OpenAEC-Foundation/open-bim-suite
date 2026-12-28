#!/usr/bin/env python3
"""Extracts the drawings of the generic 2D components of Project Ocondat for `bim-library`.

    python3 tools/ocondat-components/drawings.py PATH/TO/project-ocondat COMMIT [MOST]

reads the DXF of every component in `crates/bim-library/data/ocondat-components.json` and
writes `crates/bim-library/data/ocondat-drawings.json`: per component its lines, as runs of
points in millimetres, its arcs, and the faces it fills in one tone. Run it after `extract.py`.

- A component's DXF holds one block and an insert of it; the block's lines, arcs, circles,
  polylines (a bulge is drawn as its arc), ellipses and splines (through their fit or control
  points) are taken, and an insert of another block is followed. Points and texts are left out.
- Of the hatches those in one tone (SOLID) are taken, by the outline of each of their loops. One
  with a loop within another has a hole: it is joined to the outline by a seam. A hatch in a
  pattern is taken as the lines it draws, cut off at its outline and its holes, unless it draws
  more than HATCH_MOST of them. `hatches_left_out` counts what is not taken.
- Coordinates are moved so the drawing's lower left corner is at the origin, and rounded to a
  tenth of a millimetre.
- Only drawings of at most MOST numbers (default 4000) are compiled in, so the catalogue stays
  small: the others (trees with their shading, a car) are counted in `left_out` and stay in Ocondat.
- A drawing that is the same as an earlier one is not written again: `same` names the earlier one.
"""
import json
import math
import sys
from pathlib import Path

CATALOGUE = "crates/bim-library/data/ocondat-components.json"
OUT = "crates/bim-library/data/ocondat-drawings.json"
MAKER = "Generic"
# the most lines a hatch in a pattern may draw
HATCH_MOST = 300


def pairs(path: Path):
    lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
    return [(lines[i].strip(), lines[i + 1].strip()) for i in range(0, len(lines) - 1, 2)]


def entities(tags):
    """The entities of a run of tags: (kind, [(code, value), ...])."""
    out, now = [], None
    for code, value in tags:
        if code == "0":
            now = (value, [])
            out.append(now)
        elif now is not None:
            now[1].append((code, value))
    return out


def blocks_and_inserts(path: Path):
    section, name, blocks, top, run = None, None, {}, [], []
    tags = pairs(path)
    i = 0
    while i < len(tags):
        code, value = tags[i]
        if code == "0" and value == "SECTION":
            section = tags[i + 1][1]
            i += 2
            continue
        if code == "0" and value == "ENDSEC":
            if section == "ENTITIES":
                top = entities(run)
            section, run = None, []
        elif section == "BLOCKS":
            if code == "0" and value == "BLOCK":
                name, run = None, []
            elif code == "0" and value == "ENDBLK":
                if name is not None:
                    blocks[name] = entities(run)
                name, run = None, []
            elif name is None and code == "2":
                name, run = value, []
            elif name is not None:
                run.append((code, value))
        elif section == "ENTITIES":
            run.append((code, value))
        i += 1
    return blocks, top


def first(tags, code, default=0.0):
    for c, v in tags:
        if c == code:
            return float(v)
    return default


def every(tags, code):
    return [float(v) for c, v in tags if c == code]


def bulge_arc(p, q, bulge):
    """The arc from p to q of a polyline's bulge: (cx, cy, r, from, to) in degrees, anticlockwise."""
    chord = math.dist(p, q)
    if chord < 1e-9:
        return None
    angle = 4 * math.atan(bulge)
    r = chord / (2 * math.sin(abs(angle) / 2))
    mid = ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
    h = math.sqrt(max(r * r - (chord / 2) ** 2, 0.0))
    nx, ny = -(q[1] - p[1]) / chord, (q[0] - p[0]) / chord
    side = 1 if (bulge > 0) == (abs(angle) < math.pi) else -1
    c = (mid[0] + side * nx * h, mid[1] + side * ny * h)
    a, b = math.degrees(math.atan2(p[1] - c[1], p[0] - c[0])), math.degrees(math.atan2(q[1] - c[1], q[0] - c[0]))
    return (c[0], c[1], r, a, b) if bulge > 0 else (c[0], c[1], r, b, a)


def outline(points, bulges, closed, runs, arcs):
    """Adds a polyline to the runs and the arcs: a bulge is the arc from its point to the next."""
    if closed and points:
        points, bulges = points + [points[0]], bulges + [0.0]
    run = []
    for k in range(len(points) - 1):
        p, q, bulge = points[k], points[k + 1], bulges[k]
        if abs(bulge) > 1e-9 and (arc := bulge_arc(p, q, bulge)):
            if len(run) > 1:
                runs.append(run)
            run = []
            arcs.append(arc)
        else:
            run = run or [p]
            run.append(q)
    if len(run) > 1:
        runs.append(run)


def edge(tags):
    """The points along one edge of a hatch's outline."""
    kind = tags[0][1]
    if kind == "1":
        return [(first(tags, "10"), first(tags, "20")), (first(tags, "11"), first(tags, "21"))]
    # (an edge that runs clockwise has its angles measured clockwise)
    side = 1 if int(first(tags, "73", 1)) else -1
    cx, cy, a, b = first(tags, "10"), first(tags, "20"), first(tags, "50"), first(tags, "51")
    if b <= a:
        b += 360.0
    steps = max(1, math.ceil((b - a) / 15.0))
    turns = [math.radians(side * (a + (b - a) * k / steps)) for k in range(steps + 1)]
    if kind == "2":
        r = first(tags, "40")
        return [(cx + r * math.cos(t), cy + r * math.sin(t)) for t in turns]
    if kind == "3":
        mx, my, ratio = first(tags, "11"), first(tags, "21"), first(tags, "40", 1.0)
        return [(cx + mx * math.cos(t) - my * ratio * math.sin(t), cy + my * math.cos(t) + mx * ratio * math.sin(t)) for t in turns]
    return None


def loops_of(tags):
    """The outlines of a hatch, each a list of points; none when one of them cannot be read."""
    start = next((k for k, (code, _) in enumerate(tags) if code == "91"), None)
    if start is None:
        return []
    paths = []
    for code, value in tags[start + 1:]:
        if code in ("75", "97"):
            # the boundary objects of a path, or the end of the paths
            if code == "75":
                break
            continue
        if code == "92":
            paths.append((int(value), []))
        elif paths:
            paths[-1][1].append((code, value))
    out = []
    for flag, path in paths:
        if flag & 2:
            points = list(zip(every(path, "10"), every(path, "20")))
            if any(abs(b) > 1e-9 for b in every(path, "42")):
                return []
        else:
            edges, points = [], []
            for tag in path:
                if tag[0] == "72":
                    edges.append([tag])
                elif edges:
                    edges[-1].append(tag)
            for e in edges:
                more = edge(e)
                if more is None:
                    return []
                if points and math.dist(points[-1], more[-1]) < math.dist(points[-1], more[0]):
                    more.reverse()
                points.extend(more)
        out.append(points)
    return out


def within(p, outline):
    """Whether point p lies within an outline."""
    inside = False
    for k in range(len(outline)):
        a, b = outline[k - 1], outline[k]
        if (a[1] > p[1]) != (b[1] > p[1]) and p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]:
            inside = not inside
    return inside


def pattern_of(tags):
    """The lines a hatch's pattern is made of: (angle, base point, step to the next, dashes)."""
    start = next((k for k, (code, _) in enumerate(tags) if code == "78"), None)
    out = []
    for code, value in tags[start + 1:] if start is not None else []:
        if code == "53":
            out.append([float(value), [0.0, 0.0], [0.0, 0.0], []])
        elif out and code in ("43", "44"):
            out[-1][1][int(code) - 43] = float(value)
        elif out and code in ("45", "46"):
            out[-1][2][int(code) - 45] = float(value)
        elif out and code == "49":
            out[-1][3].append(float(value))
        elif code in ("98", "47"):
            break
    return out


def strokes_of(tags):
    """What a hatch in a pattern draws, as lines of two points; none for one that cannot be read or
    draws too many."""
    loops = [loop for loop in loops_of(tags) if len(loop) > 2]
    out = []
    for turn, base, step, dashes in pattern_of(tags) if loops else []:
        d = (math.cos(math.radians(turn)), math.sin(math.radians(turn)))
        n = (-d[1], d[0])
        apart = step[0] * n[0] + step[1] * n[1]
        if abs(apart) < 1e-6:
            return []
        ways = [((p[0] - base[0]) * n[0] + (p[1] - base[1]) * n[1]) / apart for loop in loops for p in loop]
        first_line, last_line = math.ceil(min(ways)), math.floor(max(ways))
        if last_line - first_line > HATCH_MOST:
            return []
        for k in range(first_line, last_line + 1):
            o = (base[0] + k * step[0], base[1] + k * step[1])
            # where the line crosses the outlines: within from the first to the second, and so on
            cuts = []
            for loop in loops:
                for j in range(len(loop)):
                    (ax, ay), (bx, by) = loop[j - 1], loop[j]
                    a = (ax - o[0]) * n[0] + (ay - o[1]) * n[1]
                    b = (bx - o[0]) * n[0] + (by - o[1]) * n[1]
                    if (a > 0) != (b > 0):
                        s = a / (a - b)
                        cuts.append((ax + (bx - ax) * s - o[0]) * d[0] + (ay + (by - ay) * s - o[1]) * d[1])
            cuts.sort()
            for lo, hi in zip(cuts[::2], cuts[1::2]):
                for a, b in dashed(lo, hi, dashes):
                    if b - a > 0.05:
                        out.append([(o[0] + d[0] * a, o[1] + d[1] * a), (o[0] + d[0] * b, o[1] + d[1] * b)])
            if len(out) > HATCH_MOST:
                return []
    return out


def dashed(lo, hi, dashes):
    """The drawn parts from lo to hi of a line whose dashes (below 0 a gap) start at 0."""
    period = sum(abs(v) for v in dashes)
    if period < 1e-6:
        return [(lo, hi)]
    if (hi - lo) / period > HATCH_MOST:
        return []
    out, at = [], math.floor(lo / period) * period
    while at < hi:
        for v in dashes:
            if v > 0 and at + v > lo and at < hi:
                out.append((max(at, lo), min(at + v, hi)))
            at += abs(v)
    return out


def fills_of(tags):
    """The faces a hatch fills in one tone; none for a pattern. A hole is joined to the outline
    round it by a seam, there and back over the same line."""
    if next((v for c, v in tags if c == "2"), "") != "SOLID":
        return []
    loops = [loop[:-1] if loop[0] == loop[-1] else loop for loop in loops_of(tags) if len(loop) > 2]
    loops = [loop for loop in loops if len(loop) > 2]
    round_it = [[j for j, b in enumerate(loops) if j != k and wholly_within(a, b)] for k, a in enumerate(loops)]
    faces = []
    for k, outer in enumerate(loops):
        if len(round_it[k]) % 2:
            continue
        holes = [loops[j] for j in range(len(loops)) if k in round_it[j] and len(round_it[j]) == len(round_it[k]) + 1]
        while holes:
            seam = min((s for n, hole in enumerate(holes) if (s := seam_of(outer, hole, holes, n))), default=None)
            if seam is None:
                return []
            _, n, i, j = seam
            hole = holes.pop(n)
            hole = hole[j:] + hole[: j + 1]
            if (area(outer) > 0) == (area(hole) > 0):
                hole.reverse()
            outer = outer[: i + 1] + hole + outer[i:]
        faces.append(outer)
    return faces


def area(points):
    """Twice the area of an outline, above 0 anticlockwise."""
    return sum(points[k - 1][0] * points[k][1] - points[k][0] * points[k - 1][1] for k in range(len(points)))


def wholly_within(a, b):
    """Whether outline a lies within outline b: most of its points do (one may lie on b)."""
    return 2 * sum(within(p, b) for p in a) > len(a) and abs(area(a)) < abs(area(b))


def crosses(p, q, a, b):
    """Whether the lines p-q and a-b run through each other, their ends left out."""
    side = lambda u, v, w: (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0])
    return side(p, q, a) * side(p, q, b) < 0 and side(a, b, p) * side(a, b, q) < 0


def seam_of(outer, hole, holes, n):
    """The shortest line from a point of the outline to one of hole n that runs through nothing:
    (its length, n, the place of the point of the outline, that of the hole)."""
    pairs = sorted((math.dist(p, q), i, j) for i, p in enumerate(outer) for j, q in enumerate(hole))
    for length, i, j in pairs[:200]:
        if not any(crosses(outer[i], hole[j], loop[m - 1], loop[m]) for loop in [outer, *holes] for m in range(len(loop))):
            return (length, n, i, j)
    return None


def shapes(blocks, items, fills, strokes, missed, depth=0):
    """The runs of points and the arcs of a list of entities, inserts followed. The faces filled
    in one tone go to `fills`, the lines of the other hatches to `strokes`, and the hatches that
    cannot be taken to `missed`."""
    runs, arcs = [], []
    # the older kind of polyline: its points follow it as entities of their own
    older = None
    for kind, tags in items:
        if kind == "POLYLINE":
            # (a mesh is no line)
            older = ([], [], int(first(tags, "70", 0))) if not int(first(tags, "70", 0)) & (16 | 64) else None
        elif kind == "VERTEX" and older:
            # (a point that only frames a curve is not on it)
            if not int(first(tags, "70", 0)) & 16:
                older[0].append((first(tags, "10"), first(tags, "20")))
                older[1].append(first(tags, "42"))
        elif kind == "SEQEND" and older:
            outline(older[0], older[1], older[2] & 1, runs, arcs)
            older = None
        elif kind == "HATCH":
            faces = fills_of(tags)
            fills.extend(faces)
            drawn = [] if next((v for c, v in tags if c == "2"), "") == "SOLID" else strokes_of(tags)
            strokes.extend(drawn)
            if not faces and not drawn:
                missed.append(kind)
        elif kind == "LINE":
            runs.append([(first(tags, "10"), first(tags, "20")), (first(tags, "11"), first(tags, "21"))])
        elif kind == "ARC":
            arcs.append((first(tags, "10"), first(tags, "20"), first(tags, "40"), first(tags, "50"), first(tags, "51")))
        elif kind == "CIRCLE":
            arcs.append((first(tags, "10"), first(tags, "20"), first(tags, "40"), 0.0, 360.0))
        elif kind == "LWPOLYLINE":
            xs, ys = every(tags, "10"), every(tags, "20")
            points = list(zip(xs, ys))
            bulges, at = [0.0] * len(points), -1
            for code, value in tags:
                if code == "10":
                    at += 1
                elif code == "42" and at >= 0:
                    bulges[at] = float(value)
            outline(points, bulges, int(first(tags, "70", 0)) & 1, runs, arcs)
        elif kind == "SPLINE":
            xs, ys = every(tags, "11") or every(tags, "10"), every(tags, "21") or every(tags, "20")
            if len(xs) > 1:
                runs.append(list(zip(xs, ys)))
        elif kind == "ELLIPSE":
            cx, cy, mx, my, ratio = first(tags, "10"), first(tags, "20"), first(tags, "11"), first(tags, "21"), first(tags, "40", 1.0)
            a0, a1 = first(tags, "41", 0.0), first(tags, "42", 2 * math.pi)
            major, turn = math.hypot(mx, my), math.atan2(my, mx)
            steps = 24
            run = []
            for k in range(steps + 1):
                t = a0 + (a1 - a0) * k / steps
                x, y = major * math.cos(t), major * ratio * math.sin(t)
                run.append((cx + x * math.cos(turn) - y * math.sin(turn), cy + x * math.sin(turn) + y * math.cos(turn)))
            runs.append(run)
        elif kind == "INSERT" and depth < 4:
            name = next((v for c, v in tags if c == "2"), None)
            if name not in blocks:
                continue
            ox, oy = first(tags, "10"), first(tags, "20")
            sx, sy, turn = first(tags, "41", 1.0), first(tags, "42", 1.0), math.radians(first(tags, "50", 0.0))
            inner_fills, inner_strokes = [], []
            inner_runs, inner_arcs = shapes(blocks, blocks[name], inner_fills, inner_strokes, missed, depth + 1)
            def place(p):
                x, y = p[0] * sx, p[1] * sy
                return (ox + x * math.cos(turn) - y * math.sin(turn), oy + x * math.sin(turn) + y * math.cos(turn))
            runs.extend([place(p) for p in run] for run in inner_runs)
            fills.extend([place(p) for p in face] for face in inner_fills)
            strokes.extend([place(p) for p in line] for line in inner_strokes)
            for cx, cy, r, a, b in inner_arcs:
                # (an arc keeps its shape under one scale only; a mirrored one swaps its ends)
                if abs(abs(sx) - abs(sy)) > 1e-9:
                    continue
                c = place((cx, cy))
                a, b = (a, b) if sx * sy > 0 else (180 - b, 180 - a) if sx < 0 else (-b, -a)
                arcs.append((c[0], c[1], r * abs(sx), a + math.degrees(turn), b + math.degrees(turn)))
    return runs, arcs


def tidy(value: float):
    """A tenth of a millimetre, a whole number written as one."""
    value = round(value, 1)
    return int(value) if value == int(value) else value


def face_of(points, x0, y0):
    """The outline of a filled face from the drawing's corner, no point twice in a row and not
    closed; none for one without a size."""
    face = []
    for p in points:
        q = [tidy(p[0] - x0), tidy(p[1] - y0)]
        if not face or face[-1] != q:
            face.append(q)
    while len(face) > 1 and face[0] == face[-1]:
        face.pop()
    size = sum(face[k - 1][0] * face[k][1] - face[k][0] * face[k - 1][1] for k in range(len(face)))
    return [v for q in face for v in q] if len(face) > 2 and abs(size) > 0.1 else None


def angle(value: float, radius: float):
    """Degrees, as fine as keeps the end of an arc of this radius within a tenth of a millimetre."""
    value = round(value % 360, 1 if radius < 100 else 2 if radius < 1000 else 3) % 360
    return int(value) if value == int(value) else value


def chained(lines):
    """Runs joined where one ends where the next begins, so a drawn outline is one run."""
    out = []
    for line in lines:
        if out and out[-1][-2:] == line[:2]:
            out[-1].extend(line[2:])
        else:
            out.append(list(line))
    return out


def main() -> None:
    root, commit = Path(sys.argv[1]), sys.argv[2]
    most = int(sys.argv[3]) if len(sys.argv) > 3 else 4000
    catalogue = json.loads(Path(CATALOGUE).read_text(encoding="utf-8"))
    drawings, left_out, empty, same, there, missed = {}, [], [], {}, {}, []
    for series in catalogue["series"]:
        for c in series["components"]:
            path = root / "DXF Library" / "components" / MAKER / series["name"] / c["dxf"]
            blocks, top = blocks_and_inserts(path)
            fills, strokes = [], []
            runs, arcs = shapes(blocks, top, fills, strokes, missed)
            if not runs and not arcs:
                empty.append(c["id"])
                continue
            xs = [p[0] for run in runs for p in run] + [a[0] - a[2] for a in arcs]
            ys = [p[1] for run in runs for p in run] + [a[1] - a[2] for a in arcs]
            x0, y0 = min(xs), min(ys)
            lines = chained([[tidy(v) for p in run for v in (p[0] - x0, p[1] - y0)] for run in runs])
            # (an arc of less than a twentieth of a millimetre is nothing to draw)
            rounds = [[tidy(a[0] - x0), tidy(a[1] - y0), tidy(a[2]), angle(a[3], a[2]), angle(a[4], a[2]) or 360] for a in arcs if tidy(a[2]) > 0]
            if sum(len(line) for line in lines) + 5 * len(rounds) > most:
                left_out.append(c["id"])
                continue
            drawing = {"lines": lines, "arcs": rounds} if rounds else {"lines": lines}
            hatched = [[tidy(v) for p in line for v in (p[0] - x0, p[1] - y0)] for line in strokes]
            if hatched := [line for line in hatched if line[:2] != line[2:]]:
                drawing["hatch"] = hatched
            if faces := [face for run in fills if (face := face_of(run, x0, y0))]:
                drawing["fills"] = faces
            earlier = there.setdefault(json.dumps(drawing), c["id"])
            if earlier == c["id"]:
                drawings[c["id"]] = drawing
            else:
                same[c["id"]] = earlier
    out = {
        "source": f"Project Ocondat of the OpenAEC Foundation (github.com/OpenAEC-Foundation/project-ocondat), commit {commit}: DXF Library/components/{MAKER}",
        "licence": catalogue["licence"],
        "units": "millimetres; a line is x, y, x, y, ...; an arc is centre x, centre y, radius, from and to in degrees anticlockwise; a hatch is its lines; a fill is the outline of a face in one tone, x, y, x, y, ...",
        "most": most,
        "left_out": len(left_out),
        "empty": len(empty),
        "hatches_left_out": len(missed),
        "same": same,
        "drawings": drawings,
    }
    text = json.dumps(out, ensure_ascii=False, separators=(",", ":"))
    # one drawing a line, so a change of Ocondat shows as the lines that changed
    text = text.replace('"drawings":{', '"drawings":{\n').replace('},"gen-', '},\n"gen-')
    Path(OUT).write_text(text + "\n", encoding="utf-8")
    print(f"{len(drawings)} drawings, {len(same)} the same as one of them, {len(left_out)} left out (more than {most} numbers), {len(empty)} empty, {len(missed)} hatches left out, {len(text) // 1024} kB")


if __name__ == "__main__":
    main()
