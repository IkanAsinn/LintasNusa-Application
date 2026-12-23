"""What trucks have and cars do not: a frame, things that hang on it, and a cargo
body of planks, sheet metal and cloth with pictures on it.

Axes are those of the designs in carkit.py. The mesh "Cargo" is drawn by
godot/shaders/car_cargo.gdshader, which reads what a surface is from its first
UV: u runs from 0 to 4 within a kind, and each kind starts 4 further on.
"""

import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from PIL import ImageFont
from scipy.ndimage import distance_transform_edt, map_coordinates

from carkit import BLACK, CHROME, DARK, GREY, RUBBER, mirrored
from sdf import box, capsule, cylinder, minus, smooth_max, union

PLAIN, ART, WOOD, PAINTED_WOOD, CLOTH = range(5)
# Roughness 0 takes the paint of the garage.
PAINT = 0.0
FRAME = (0.040, 0.040, 0.043)
GALVANISED = (0.36, 0.37, 0.38)
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"


def part_of(area, u0=0.0, u1=1.0, sheet=2048):
    """Pixels (left, top, right, bottom) of art.webp as shares of the sheet."""
    a, b, c, d = (v / sheet for v in area)
    return (a + (c - a) * u0, b, a + (c - a) * u1, d)


# --- Flat parts -------------------------------------------------------------------


def slab(part, center, half, color=(1, 1, 1), rough=0.6, metal=0.0, bevel=0.004, kind=PLAIN, turn=0.0, picture=None, seed=0):
    """A board or beam with bevelled edges, 44 triangles. `turn` is about x.
    picture = (axis, sign, corner, across, up, sheet): this face shows the part of
    the pictures that starts at `corner` (metres) on `sheet` (u0, v0, u1, v1)."""
    center, half = np.array(center, float), np.array(half, float)
    bevel = min(bevel, 0.45 * half.min())
    points, normals, uvs, index = [], [], [], {}
    long = int(np.argmax(half))
    rng = np.random.default_rng(seed + int(abs(center @ (7919, 1543, 389)) * 1000) % 100003)
    shift = rng.random(2) * (3.2, 5.0)
    faces = []
    for axis in range(3):
        a, b = [i for i in range(3) if i != axis]
        for sign in (-1, 1):
            corners = []
            for sa, sb in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                p = np.zeros(3)
                p[axis], p[a], p[b] = sign * half[axis], sa * (half[a] - bevel), sb * (half[b] - bevel)
                s = [0, 0, 0]
                s[axis], s[a], s[b] = sign, sa, sb
                index[(axis, *s)] = len(points)
                corners.append(len(points))
                points.append(p)
                n = np.zeros(3)
                n[axis] = sign
                normals.append(n)
                if picture and (picture[0] != axis or picture[1] == sign):
                    # The edges go on with it; only the back is plain.
                    _, _, corner, across, up, (u0, v0, u1, v1) = picture
                    q = center + p - corner
                    # The exporter turns v upside down.
                    uvs.append((4 * ART + u0 + (u1 - u0) * (q @ across) / (np.dot(across, across)), 1 - (v1 + (v0 - v1) * (q @ up) / np.dot(up, up))))
                elif kind in (WOOD, PAINTED_WOOD):
                    # Along the grain is v; two metres to a repeat.
                    other = b if a == long else a
                    along = p[long] if axis != long else p[a]
                    side = p[other] if axis != long else p[b]
                    uvs.append((4 * kind + 0.4 + shift[0] + side / 2.0, shift[1] + along / 2.0))
                else:
                    uvs.append((4 * (PLAIN if picture else kind), 0.0))
            faces += [(corners[0], corners[1], corners[2]), (corners[0], corners[2], corners[3])]
    for axis in range(3):
        a, b = [i for i in range(3) if i != axis]
        for sa in (-1, 1):
            for sb in (-1, 1):
                s = {}
                for end in (-1, 1):
                    t = [0, 0, 0]
                    t[axis], t[a], t[b] = end, sa, sb
                    s[end] = (index[(a, *t)], index[(b, *t)])
                faces += [(s[-1][0], s[-1][1], s[1][1]), (s[-1][0], s[1][1], s[1][0])]
    for sx in (-1, 1):
        for sy in (-1, 1):
            for sz in (-1, 1):
                faces.append(tuple(index[(axis, sx, sy, sz)] for axis in range(3)))
    raw(part, points, faces, normals, color, rough, metal, uvs, center, turn)


def raw(part, points, faces, normals, color, rough, metal, uvs, center=(0, 0, 0), turn=0.0):
    p, n, t = np.array(points, float), np.array(normals, float), np.array(faces)
    if turn:
        c, s = np.cos(turn), np.sin(turn)
        m = np.array([[1, 0, 0], [0, c, -s], [0, s, c]])
        p, n = p @ m.T, n @ m.T
    across = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
    flipped = (across * n[t].mean(1)).sum(1) < 0
    t[flipped] = t[flipped][:, ::-1]
    part.raw(p + np.array(center, float), t, n, color, rough, metal, uv=uvs)


def both(part, center, half, *args, **options):
    """The same board on the right and the left."""
    x, h, z = center
    for s in (-1, 1):
        slab(part, (s * x, h, z), half, *args, **options)


def pillow(part, center, half, color, turn=0.0, seed=0, kind=CLOTH, rough=0.9):
    """A full sack: soft corners, flat below, a little different every time."""
    rng = np.random.default_rng(seed)
    a, b = np.meshgrid(np.linspace(0, 2 * np.pi, 15)[:-1], np.linspace(-np.pi / 2, np.pi / 2, 9), indexing="ij")
    power = lambda v, e: np.sign(v) * np.abs(v) ** e
    wave = 1 + 0.05 * np.sin(3 * a + rng.random() * 6) * np.cos(2 * b)
    x = power(np.cos(a), 0.45) * power(np.cos(b), 0.38) * wave
    z = power(np.sin(a), 0.45) * power(np.cos(b), 0.38) * wave
    # Thin at the corners, thick in the middle.
    h = power(np.sin(b), 0.75) * (1 - 0.28 * (x * z) ** 2)
    p = np.stack([x, h, z], -1) * half
    c, s = np.cos(turn), np.sin(turn)
    p = np.stack([c * p[..., 0] + s * p[..., 2], p[..., 1], -s * p[..., 0] + c * p[..., 2]], -1)
    grid(part, p + np.array(center), color, rough, kind=kind, closed=True)


def grid(part, p, color, rough, metal=0.0, kind=PLAIN, closed=False, repeat=1.0, up=None):
    """A sheet through a grid of points with smooth normals. `closed` joins the
    first and last row; `up` is a direction the normals should have."""
    n, m = p.shape[:2]
    rows = n if closed else n - 1
    q = np.concatenate([p[-1:], p, p[:1]]) if closed else np.concatenate([2 * p[:1] - p[1:2], p, 2 * p[-1:] - p[-2:-1]])
    du = q[2:] - q[:-2]
    w = np.concatenate([2 * p[:, :1] - p[:, 1:2], p, 2 * p[:, -1:] - p[:, -2:-1]], 1)
    normal = np.cross(du, w[:, 2:] - w[:, :-2])
    size = np.linalg.norm(normal, axis=-1, keepdims=True)
    normal = np.where(size > 1e-9, normal / np.maximum(size, 1e-9), 0)
    middle = p.reshape(-1, 3).mean(0)
    away = np.broadcast_to(up, p.shape) if up is not None else p - middle
    if (normal * away).sum() < 0:
        normal = -normal
    # The poles of a sack have no direction of their own.
    lost = size[..., 0] <= 1e-9
    normal[lost] = (away / np.maximum(np.linalg.norm(away, axis=-1, keepdims=True), 1e-9))[lost]
    at = lambda i, j: (i % n) * m + j
    faces = [f for i in range(rows) for j in range(m - 1) for f in ((at(i, j), at(i + 1, j), at(i + 1, j + 1)), (at(i, j), at(i + 1, j + 1), at(i, j + 1)))]
    flat = p.reshape(-1, 3)
    uv = np.stack([np.full(len(flat), 4.0 * kind + 1.0), flat[:, 2] * repeat], 1)
    raw(part, flat, faces, normal.reshape(-1, 3), color, rough, metal, uv)


def rope(part, points, r=0.008, color=(0.45, 0.36, 0.20), rough=0.9, sides=6, kind=CLOTH):
    """A rope or bent pipe through points."""
    points = np.array(points, float)
    way = np.gradient(points, axis=0)
    way /= np.linalg.norm(way, axis=1, keepdims=True)
    side = np.cross(way, np.where(np.abs(way[:, 1:2]) > 0.9, (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)))
    side /= np.linalg.norm(side, axis=1, keepdims=True)
    other = np.cross(way, side)
    turns = np.linspace(0, 2 * np.pi, sides + 1)[:-1]
    ring = np.stack([points + r * (np.cos(a) * side + np.sin(a) * other) for a in turns])
    n, m = ring.shape[:2]
    normals = (ring - points) / r
    faces = [f for i in range(n) for j in range(m - 1) for f in ((i * m + j, (i + 1) % n * m + j, (i + 1) % n * m + j + 1), (i * m + j, (i + 1) % n * m + j + 1, i * m + j + 1))]
    raw(part, ring.reshape(-1, 3), faces, normals.reshape(-1, 3), color, rough, 0.0, np.tile((4.0 * kind + 1.0, 0.0), (n * m, 1)))


def shade(part, rays=40, reach=1.6, start=0.012, least=0.18):
    """Bakes how much of the sky each corner sees into the alpha of its colour:
    shadow maps leave the inside of a cargo bed far too bright."""
    p, n = np.concatenate(part.points), np.concatenate(part.normals)
    tree = BVHTree.FromPolygons(p.tolist(), np.concatenate(part.faces).tolist(), epsilon=0.0)
    k = np.arange(rays) + 0.5
    r, turn = np.sqrt(k / rays), k * np.pi * (3 - np.sqrt(5))
    fan = np.stack([r * np.cos(turn), r * np.sin(turn), np.sqrt(1 - r * r)], 1)
    side = np.cross(n, np.where(np.abs(n[:, :1]) > 0.8, (0.0, 1.0, 0.0), (1.0, 0.0, 0.0)))
    side /= np.maximum(np.linalg.norm(side, axis=1, keepdims=True), 1e-9)
    other = np.cross(n, side)
    seen = np.zeros(len(p))
    for i, (point, normal) in enumerate(zip(p, n)):
        from_here = Vector(point + normal * start)
        ways = fan @ np.stack([side[i], other[i], normal])
        seen[i] = sum(tree.ray_cast(from_here, Vector(w), reach)[0] is None for w in ways) / rays
    at = 0
    for i, colors in enumerate(part.colors):
        colors = np.array(colors)
        colors[:, 3] = least + (1 - least) * seen[at : at + len(colors)]
        at += len(colors)
        part.colors[i] = colors


# --- Letters ----------------------------------------------------------------------


def letters(text, center, height, thick, sign=-1, font=FONT):
    """Raised letters on the front (sign -1) or the back, with their bounds."""
    size = 200
    face = ImageFont.truetype(font, size)
    mask = face.getmask(text)
    w, h = mask.size
    inside = np.pad(np.array(mask).reshape(h, w) > 127, 30)
    cap = height / h
    d = (distance_transform_edt(~inside) - distance_transform_edt(inside)) * cap
    x, y, z = center

    def f(p):
        # Seen from in front, the right of the car is on the left.
        u = (p[:, 0] - x) * sign
        col = u / cap + inside.shape[1] / 2
        row = inside.shape[0] / 2 - (p[:, 1] - y) / cap
        flat = map_coordinates(d, [row, col], order=1, mode="nearest")
        return smooth_max(flat, np.abs(p[:, 2] - z) - thick, 0.004)

    reach = w * cap / 2 + 0.02
    return f, (x - reach, y - height / 2 - 0.02, z - thick - 0.01), (x + reach, y + height / 2 + 0.02, z + thick + 0.01)


# --- Chassis ----------------------------------------------------------------------


def frame(o, x, low, high, front, back, steps):
    """Two rails and what joins them."""
    middle, tall = (low + high) / 2, (high - low) / 2
    both(o, (x, middle, (front + back) / 2), (0.004, tall, (back - front) / 2), FRAME, 0.6)
    for h in (low + 0.004, high - 0.004):
        both(o, (x - 0.032, h, (front + back) / 2), (0.034, 0.004, (back - front) / 2), FRAME, 0.6)
    for z in steps:
        slab(o, (0, middle, z), (x, tall * 0.62, 0.03), FRAME, 0.65)


def leaves(o, x, z, axle_h, length, frame_h, count=6, wide=0.035, over=True):
    """A pack of leaf springs with its shackles; above or below the axle."""
    side = 1 if over else -1
    for i in range(count):
        half = length / 2 * (1 - 0.13 * i)
        zs = np.linspace(-half, half, 9)
        # Bent upwards at the ends.
        hs = axle_h + side * 0.055 + (count - i) * 0.0125 + 0.075 * (zs / (length / 2)) ** 2
        for s in (-1, 1):
            corner = [np.stack([np.full(9, s * x + sx * wide), hs + sh * 0.0055, z + zs], 1) for sx, sh in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            grid(o, np.stack(corner), (0.055, 0.050, 0.047), 0.7, 0.3, closed=True)
    for end in (-1, 1):
        both(o, (x, (axle_h + 0.17 + frame_h) / 2, z + end * length / 2), (wide + 0.012, max((frame_h - axle_h - 0.10) / 2, 0.03), 0.028), FRAME, 0.6)
    for end in (-1, 1):
        for s in (-1, 1):
            both(o, (x + s * wide, axle_h + side * 0.055 + 0.03, z + end * 0.055), (0.010, 0.10, 0.010), FRAME, 0.6)


def rear_axle(o, z, h, half, size=1.0, shaft_from=None, shaft_h=None):
    """Beam with the bowl of the differential, and the shaft that drives it."""
    beam = capsule((-half, h, z), (half, h, z), 0.062 * size)
    bowl = lambda p: (np.linalg.norm((p - (0, h, z)) / (0.19 * size, 0.185 * size, 0.15 * size), axis=1) - 1) * 0.15 * size
    nose = capsule((0, h, z - 0.05), (0, h + 0.02, z - 0.27 * size), 0.085 * size, 0.055 * size)
    r = 0.22 * size
    o.add(union(beam, bowl, nose, r=0.03), (-half - 0.06, h - r, z - 0.36 * size), (half + 0.06, h + r, z + r), 0.017 * size, 1500, (0.050, 0.048, 0.046), 0.7, 0.2)
    if shaft_from is not None:
        a, b = (0, shaft_h, shaft_from), (0, h + 0.02, z - 0.26 * size)
        pipe = union(capsule(a, b, 0.040 * size), cylinder((0, h + 0.02, z - 0.28 * size), 2, 0.060 * size, 0.02))
        o.add(pipe, (-0.1, min(a[1], b[1]) - 0.1, shaft_from - 0.05), (0.1, max(a[1], b[1]) + 0.1, z - 0.2 * size), 0.014, 500, (0.09, 0.085, 0.08), 0.6, 0.5)


def tank(o, center, half, r=0.07, color=GALVANISED, straps=2):
    """Fuel tank with a cap and the straps that hold it."""
    x, h, z = center
    a, b, c = half
    o.add(box(center, half, r), (x - a - 0.02, h - b - 0.02, z - c - 0.02), (x + a + 0.02, h + b + 0.02, z + c + 0.02), 0.018, 900, color, 0.42, 0.75)
    for i in range(straps):
        at = z + c * (0.55 if i else -0.55)

        def strap(p, at=at):
            q = np.abs(p[:, :2] - (x, h)) - (a - r, b - r)
            rim = np.hypot(*np.maximum(q, 0).T) + np.minimum(q.max(1), 0) - r
            return np.maximum(np.abs(rim - 0.001) - 0.006, np.abs(p[:, 2] - at) - 0.022)

        o.add(strap, (x - a - 0.02, h - b - 0.02, at - 0.03), (x + a + 0.02, h + b + 0.02, at + 0.03), 0.009, 700, BLACK, 0.7)
    side = np.sign(x)
    o.add(cylinder((x + side * a * 0.55, h + b + 0.02, z - c * 0.72), 1, 0.045, 0.03, 0.008), (x - a, h + b - 0.02, z - c), (x + a, h + b + 0.06, z), 0.007, 350, BLACK, 0.5)


def crate(o, center, half, color=DARK, rough=0.55):
    """Box with a lid and a latch: batteries or tools."""
    x, h, z = center
    a, b, c = half
    slab(o, center, half, color, rough, bevel=0.012)
    slab(o, (x, h + b * 0.55, z), (a + 0.006, 0.012, c + 0.006), color, rough, bevel=0.005)
    slab(o, (x + np.sign(x) * (a + 0.008), h + b * 0.45, z), (0.008, 0.035, 0.03), GREY, 0.4, 0.8)


def spare(o, z, h, r, half, rim_r):
    """Spare wheel lying under the frame."""
    tyre = cylinder((0, h, z), 1, r, half, min(0.035, half * 0.4))
    ring = lambda p: smooth_max(tyre(p), rim_r - np.hypot(p[:, 0], p[:, 2] - z), 0.01)
    o.add(ring, (-r - 0.02, h - half - 0.02, z - r - 0.02), (r + 0.02, h + half + 0.02, z + r + 0.02), 0.020, 1500, RUBBER, 0.88)
    plate = cylinder((0, h, z), 1, rim_r, half * 0.3)
    o.add(plate, (-rim_r - 0.02, h - half, z - rim_r - 0.02), (rim_r + 0.02, h + half, z + rim_r + 0.02), 0.022, 300, (0.40, 0.40, 0.39), 0.5, 0.35)


def lamp_boxes(part, z, h, xs, half):
    """Black boxes for rear_lamps, which has the same arguments."""
    a, b = half
    both(part, ((xs[0] + xs[2]) / 2, h, z), ((xs[2] - xs[0]) / 2 + a + 0.014, b + 0.014, 0.030), BLACK, 0.5, bevel=0.006)


def rear_lamps(z, h, xs, half):
    """What lights up under the end of the bed: from the middle outwards reverse,
    turn, and tail below brake."""
    a, b = half

    def lamp(x, up=0.0, tall=b):
        shape = mirrored(box((x, h + up, z + 0.034), (a, tall, 0.014), 0.008))
        return shape, (-x - a - 0.01, h + up - tall - 0.01, z + 0.01), (x + a + 0.01, h + up + tall + 0.01, z + 0.06), 0.0065, 700

    white, amber, red = xs
    return {"LampReverse": lamp(white), "LampTurnRear": lamp(amber), "LampTail": lamp(red, -b * 0.52, b * 0.44), "LampBrake": lamp(red, b * 0.52, b * 0.44)}
