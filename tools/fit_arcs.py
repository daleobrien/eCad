"""Fit smooth arcs to a stroke font's short straight pieces.

``fit(points)`` takes a polyline and gives back ``(x, y, sweep)`` vertices:
``sweep`` is the angle in radians the piece leaving that vertex turns through,
anticlockwise positive, and 0 for a straight one.

A stroke is cut at its sharp corners, which stay as they are.  Between them
the cheapest way along is searched for: from vertex to vertex by a straight
piece or by two arcs that meet smoothly (a biarc), passing no further than
``TOLERANCE`` from the vertices skipped.  Pieces join in the same direction,
except where two long straight ones meet.
"""

from __future__ import annotations

import math

# Lengths are in font units: 9 to a capital's height.
TOLERANCE = 0.22
"""Furthest a fitted curve passes from the font's own line, either way."""
CORNER = math.radians(56)
"""A turn sharper than this is a corner."""
LONG = 2.5
"""Two straight pieces this long meet in a corner, however slight."""
PIECE_COST = 0.35
KINK_COST = 8.0
BEND_COST = 0.3
"""For how hard a piece bends: its sweep squared over its length."""
UNEVEN_COST = 0.5
"""For two arcs that meet with different radii, by the square of the ratio's
logarithm: a tight arc beside a flat one looks like a corner cut off."""
STEADY = 1.4
"""A piece this long, or level or upright, is one a curve may run into; the
directions of shorter ones only come from the font's grid."""
MISS_COST = 1.0
"""For each vertex passed at ``TOLERANCE``; less the nearer it is."""
STRAIGHT_COST = 1.0
"""For bending an upright or level piece, by how far it passes 1.2 long: a
letter's sides stay straight, where a bracket's slanting pieces needn't."""

Point = tuple[float, float]
Vertex = tuple[float, float, float]


def _wrap(angle: float) -> float:
    return math.remainder(angle, math.tau)


def _direction(a: Point, b: Point) -> float:
    return math.atan2(b[1] - a[1], b[0] - a[0])


def arc_points(a: Point, b: Point, sweep: float, step: float = 0.1) -> list[Point]:
    """Points along the arc from ``a`` to ``b``, without ``a``."""
    if abs(sweep) < 1e-9:
        return [b]
    k = 0.5 / math.tan(sweep / 2)
    cx = (a[0] + b[0]) / 2 - (b[1] - a[1]) * k
    cy = (a[1] + b[1]) / 2 + (b[0] - a[0]) * k
    steps = max(1, math.ceil(abs(sweep) / step))
    rx, ry = a[0] - cx, a[1] - cy
    out = []
    for i in range(1, steps):
        c, s = math.cos(sweep * i / steps), math.sin(sweep * i / steps)
        out.append((cx + rx * c - ry * s, cy + rx * s + ry * c))
    return out + [b]


def _to_segment(p: Point, a: Point, b: Point) -> float:
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = dx * dx + dy * dy
    t = 0.0 if length == 0 else ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length
    t = min(1.0, max(0.0, t))
    return math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)


def to_line(p: Point, line: list[Point]) -> float:
    return min(_to_segment(p, a, b) for a, b in zip(line, line[1:]))


def _biarc(a: Point, ta: float, b: Point, tb: float) -> list[Vertex] | None:
    """Arcs leaving ``a`` in direction ``ta`` and reaching ``b`` in ``tb``."""
    vx, vy = b[0] - a[0], b[1] - a[1]
    chord = math.atan2(vy, vx)
    first, last = _wrap(chord - ta), _wrap(tb - chord)
    if abs(first) > math.pi / 2 or abs(last) > math.pi / 2:
        return None
    if abs(first - last) < 1e-6:
        return [(*a, first + last)]
    ax, ay, bx, by = math.cos(ta), math.sin(ta), math.cos(tb), math.sin(tb)
    along = vx * (ax + bx) + vy * (ay + by)
    apart = 2 * (1 - (ax * bx + ay * by))
    square = vx * vx + vy * vy
    if apart < 1e-9:
        if along <= 1e-9:
            return None
        d = square / (2 * along)
    else:
        d = (math.sqrt(along * along + apart * square) - along) / apart
    middle = (
        (a[0] + b[0] + d * (ax - bx)) / 2,
        (a[1] + b[1] + d * (ay - by)) / 2,
    )
    return [
        (*a, 2 * _wrap(_direction(a, middle) - ta)),
        (*middle, 2 * _wrap(tb - _direction(middle, b))),
    ]


def _error(pieces: list[Vertex], line: list[Point], turns: tuple[bool, bool]) -> float | None:
    """How badly ``pieces`` follow ``line``, or None where they stray."""
    left, right = turns
    slack = math.radians(1)
    for _, _, sweep in pieces:
        if (sweep > slack and not left) or (sweep < -slack and not right):
            return None
    drawn = [line[0]]
    ends = [p[:2] for p in pieces[1:]] + [line[-1]]
    for (x, y, sweep), end in zip(pieces, ends):
        drawn += arc_points((x, y), end, sweep)
    if any(to_line(p, line) > TOLERANCE for p in drawn[1:-1]):
        return None
    total = 0.0
    for p in line[1:-1]:
        off = to_line(p, drawn)
        if off > TOLERANCE:
            return None
        total += MISS_COST * (off / TOLERANCE) ** 2
    return total


def _bending(pieces: list[Vertex], end: Point) -> float:
    ends = [p[:2] for p in pieces[1:]] + [end]
    total = 0.0
    curves = []
    for (x, y, sweep), to in zip(pieces, ends):
        half = abs(sweep) / 2
        # Straight, near enough: a curve of a hundred capitals' radius.
        curve = max(2 * math.sin(half) / max(math.dist((x, y), to), 1e-9), 1e-3)
        curves.append(curve)
        total += BEND_COST * abs(sweep) * curve
    for a, b in zip(curves, curves[1:]):
        total += UNEVEN_COST * math.log(a / b) ** 2
    return total


def _between(before: float, after: float, steady: tuple[bool, bool]) -> list[float]:
    """Directions a smooth curve may pass a vertex in; ``steady`` says which
    of the pieces before and after may be run into."""
    turn = _wrap(after - before)
    out = [before + turn / 2]
    out += [way for way, keep in zip((before, after), steady) if keep]
    for k in range(4):
        part = _wrap(k * math.pi / 2 - before)
        if turn and 0 < part / turn < 1:
            out.append(before + part)
    return out


def _fit_run(points: list[Point], closed: bool) -> list[Vertex]:
    """Fits a run with no sharp corner inside; ``closed`` has none at its
    ends either.  Gives no vertex for the last point."""
    n = len(points)
    if n == 2:
        return [(*points[0], 0.0)]
    way = [_direction(a, b) for a, b in zip(points, points[1:])]
    size = [math.dist(a, b) for a, b in zip(points, points[1:])]
    square = [
        s if abs(a[0] - b[0]) < 1e-9 or abs(a[1] - b[1]) < 1e-9 else 0.0
        for s, a, b in zip(size, points, points[1:])
    ]
    turn = [0.0] + [_wrap(b - a) for a, b in zip(way, way[1:])] + [0.0]
    steady = [s >= STEADY or q > 0 for s, q in zip(size, square)]
    if closed:
        ends = _between(way[-1], way[0], (steady[-1], steady[0]))
        passing = [ends]
    else:
        # A curve's end carries on turning as it did at the next vertex.
        passing = [[way[0], way[0] - turn[1] / 2]]
    passing += [
        _between(way[i - 1], way[i], (steady[i - 1], steady[i])) for i in range(1, n - 1)
    ]
    passing.append(ends if closed else [way[-1], way[-1] + turn[n - 2] / 2])

    # The ways from i to j, whatever comes before: (i, a, j, b) -> cost, pieces.
    steps: dict[int, list[tuple[int, int, int, float, list[Vertex]]]] = {}
    for i in range(n - 1):
        steps[i] = []
        for j in range(i + 1, n):
            line = points[i : j + 1]
            found = False
            for a, ta in enumerate(passing[i]):
                for b, tb in enumerate(passing[j]):
                    inner = [_wrap(way[i] - ta), *turn[i + 1 : j], _wrap(tb - way[j - 1])]
                    turns = (any(t > 1e-6 for t in inner), any(t < -1e-6 for t in inner))
                    pieces = _biarc(points[i], ta, points[j], tb)
                    if pieces is None:
                        continue
                    error = _error(pieces, line, turns)
                    if error is None:
                        continue
                    found = True
                    # Bending what the font has straight costs by its length.
                    bent = 0.0
                    if any(abs(p[2]) > 1e-6 for p in pieces):
                        bent = STRAIGHT_COST * sum(
                            max(0.0, s - 1.2) ** 2 for s in square[i:j]
                        )
                        bent += _bending(pieces, points[j])
                    cost = error + bent + PIECE_COST * len(pieces)
                    steps[i].append((a, j, b, cost, pieces))
            if not found and j > i + 2:
                break

    def search(start: int | None) -> tuple[float, list[Vertex]] | None:
        best: list[list[tuple[float, list[Vertex]] | None]] = [
            [None] * len(p) for p in passing
        ]
        for a in range(len(passing[0])):
            if start is None or a == start:
                best[0][a] = (0.0, [])
        for i in range(n - 1):
            here = [b for b in best[i] if b is not None]
            if not here:
                continue
            if i > 0:
                cheapest = min(here, key=lambda b: b[0])
                kink = 0.0 if min(size[i - 1], size[i]) >= LONG else KINK_COST
                for a, b in enumerate(best[i]):
                    if b is None or b[0] > cheapest[0] + kink:
                        best[i][a] = (cheapest[0] + kink, cheapest[1])
            for a, j, b, cost, pieces in steps[i]:
                so_far = best[i][a]
                if so_far is None:
                    continue
                total = so_far[0] + cost
                old = best[j][b]
                if old is None or total < old[0] - 1e-9:
                    best[j][b] = (total, so_far[1] + pieces)
        last = [
            b
            for k, b in enumerate(best[-1])
            if b is not None and (start is None or k == start)
        ]
        return min(last, key=lambda b: b[0]) if last else None

    if closed:
        ways = [w for a in range(len(passing[0])) if (w := search(a)) is not None]
        found = min(ways, key=lambda w: w[0]) if ways else None
    else:
        found = search(None)
    if found is None:
        return [(*p, 0.0) for p in points[:-1]]
    return found[1]


def fit(points: list[Point]) -> list[Vertex]:
    # A point given twice in a row has no direction to go.
    points = [p for i, p in enumerate(points) if i == 0 or p != points[i - 1]]
    if len(points) < 3:
        return [(*p, 0.0) for p in points]

    def sharp(a: Point, b: Point, c: Point) -> bool:
        return abs(_wrap(_direction(b, c) - _direction(a, b))) > CORNER

    n = len(points)
    corners = [i for i in range(1, n - 1) if sharp(*points[i - 1 : i + 2])]
    closed = points[0] == points[-1] and not sharp(points[-2], points[0], points[1])
    if closed and corners:
        # Start at a corner, so the curve through the old start is whole.
        k = corners[0]
        points = points[k:-1] + points[: k + 1]
        corners = [i for i in range(1, n - 1) if sharp(*points[i - 1 : i + 2])]
        closed = False
    cuts = [0, *corners, n - 1]
    out: list[Vertex] = []
    for a, b in zip(cuts, cuts[1:]):
        out += _fit_run(points[a : b + 1], closed)
    return out + [(*points[-1], 0.0)]
